//! Remembers the open tabs, so that they come back at the next start. They are kept in
//! `~/.local/state/eclipsu/session`, one line per tab.

use std::path::{Path, PathBuf};

const HEADER: &str = "eclipsu session 1";
/// From before the program was renamed.
const OLD_HEADER: &str = "osu-stable-editor session 1";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub active: bool,
    pub preview: bool,
    /// Whether a difficulty is shown as text.
    pub as_text: bool,
    /// Position in the song in milliseconds.
    pub time: f64,
    /// What the tab says before its file is read.
    pub name: String,
    pub song: String,
}

pub fn file() -> Option<PathBuf> {
    Some(crate::folders::state()?.join("session"))
}

/// The tabs whose files still exist.
pub fn load(file: &Path) -> Vec<Entry> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut lines = text.lines();
    if !lines.next().is_some_and(|l| [HEADER, OLD_HEADER].contains(&l)) {
        return vec![];
    }
    lines.filter_map(read).filter(|e| e.path.is_file()).collect()
}

fn read(line: &str) -> Option<Entry> {
    let mut fields = line.splitn(5, '\t');
    let flags = fields.next()?;
    let time = fields.next()?.parse().ok().filter(|t: &f64| t.is_finite())?;
    let (name, song) = (fields.next()?.into(), fields.next()?.into());
    let path = PathBuf::from(fields.next()?);
    let has = |flag| flags.contains(flag);
    Some(Entry { path, active: has('a'), preview: has('p'), as_text: has('t'), time, name, song })
}

pub fn save(file: &Path, entries: &[Entry]) -> std::io::Result<()> {
    let mut text = format!("{HEADER}\n");
    for e in entries {
        // Unusual names would break the format. Such a tab is not restored.
        let Some(path) = e.path.to_str().filter(|p| !p.contains(['\n', '\r'])) else { continue };
        let flags = [(e.active, 'a'), (e.preview, 'p'), (e.as_text, 't')];
        let flags: String = flags.iter().filter(|f| f.0).map(|f| f.1).collect();
        let plain = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        text += &format!("{flags}-\t{:.0}\t{}\t{}\t{path}\n", e.time, plain(&e.name), plain(&e.song));
    }
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temporary, text)?;
    osu_core::editor::replace(&temporary, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_are_remembered_unless_their_file_is_gone() {
        let folder = std::env::temp_dir().join(format!("osu-session-{}", std::process::id()));
        let file = folder.join("state/session");
        // Windows has no such names.
        let name = if cfg!(windows) { "a b.osu" } else { "a\tb.osu" };
        assert_eq!(load(&file), []);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(name), "").unwrap();
        let there = Entry {
            path: folder.join(name),
            active: true,
            time: 1234.0,
            name: "Hard".into(),
            ..Entry::default()
        };
        let gone = Entry { path: folder.join("c.osu"), preview: true, ..Entry::default() };
        save(&file, &[gone, there.clone()]).unwrap();
        assert_eq!(load(&file), [there]);
        std::fs::write(&file, "something else").unwrap();
        assert_eq!(load(&file), []);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
