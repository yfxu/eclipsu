//! Older versions of each difficulty. They are kept in
//! `~/.local/share/osu-stable-editor/history`, outside the songs folder, so that they never
//! end up in a package. Each difficulty has a folder there with these files:
//!
//! - `about`: the path of its `.osu` file and its id on the osu! website.
//! - `index`: one line for each version.
//! - `1.z`, `2.z` and so on: the content of the versions, compressed.

use crate::layout;
use egui::{FontId, RichText, Sense, Ui, pos2, vec2};
use osu_core::beatmap::Beatmap;
use osu_core::editor::{Changes, Editor};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The oldest versions without a name are removed when there are more.
const MOST: usize = 1000;
const ROW: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Saved,
    /// Another program wrote it, or it is from before the first save.
    Outside,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    number: u32,
    /// In seconds since 1970.
    time: u64,
    source: Source,
    hash: u64,
    /// Given by the user, or empty.
    pub name: String,
    /// What changed since the version before.
    pub summary: String,
}

impl Version {
    fn read(line: &str) -> Option<Self> {
        let mut fields = line.splitn(6, '\t');
        Some(Self {
            number: fields.next()?.parse().ok()?,
            time: fields.next()?.parse().ok()?,
            source: if fields.next()? == "saved" { Source::Saved } else { Source::Outside },
            hash: u64::from_str_radix(fields.next()?, 16).ok()?,
            name: fields.next()?.into(),
            summary: fields.next()?.into(),
        })
    }

    fn line(&self) -> String {
        let source = if self.source == Source::Saved { "saved" } else { "outside" };
        let Self { number, time, hash, name, summary, .. } = self;
        format!("{number}\t{time}\t{source}\t{hash:016x}\t{name}\t{summary}\n")
    }

    fn written(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(self.time)
    }
}

/// FNV-1a. Unlike the standard library's, it stays the same in later versions.
pub fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

fn write_safely(file: &Path, data: &[u8]) -> io::Result<()> {
    let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temporary, data)?;
    std::fs::rename(&temporary, file)
}

/// The versions of one difficulty.
#[derive(Debug)]
pub struct Log {
    folder: PathBuf,
    /// The oldest first.
    pub versions: Vec<Version>,
}

/// Where the versions of all difficulties are.
pub fn folder() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let data = data.or_else(|| Some(std::env::home_dir()?.join(".local/share")));
    data.map(|d| d.join("osu-stable-editor/history"))
}

struct About {
    folder: PathBuf,
    path: PathBuf,
    /// `BeatmapID`, or 0 if the map was never uploaded.
    id: i64,
}

fn beatmap_id(content: &[u8]) -> i64 {
    let map = Beatmap::parse(content).ok();
    map.and_then(|m| m.get("Metadata", "BeatmapID")?.trim().parse().ok()).unwrap_or(0)
}

impl About {
    fn read(folder: PathBuf) -> Option<Self> {
        let text = std::fs::read_to_string(folder.join("about")).ok()?;
        let (id, path) = text.trim_end_matches('\n').split_once('\t')?;
        Some(Self { path: path.into(), id: id.parse().ok()?, folder })
    }

    fn write(&self) -> io::Result<()> {
        let path = self.path.to_str().filter(|p| !p.contains('\n')).ok_or(io::ErrorKind::InvalidFilename)?;
        write_safely(&self.folder.join("about"), format!("{}\t{path}\n", self.id).as_bytes())
    }
}

impl Log {
    fn read(folder: PathBuf) -> Self {
        let text = std::fs::read_to_string(folder.join("index")).unwrap_or_default();
        Self { folder, versions: text.lines().filter_map(Version::read).collect() }
    }

    /// Finds the versions of a difficulty. If its file was renamed by another program, they
    /// are recognised by their content, their id on the website or the name of the file.
    pub fn find(root: &Path, path: &Path, content: &[u8]) -> Option<Self> {
        let folders = std::fs::read_dir(root).ok()?.flatten();
        let all: Vec<About> = folders.filter_map(|f| About::read(f.path())).collect();
        if let Some(about) = all.iter().find(|a| a.path == path) {
            return Some(Self::read(about.folder.clone()));
        }
        // A file that is still there has its own versions. This one is a copy.
        let gone: Vec<&About> = all.iter().filter(|a| !a.path.exists()).collect();
        let (same, id) = (hash(content), beatmap_id(content));
        let is_same =
            |a: &&&About| Self::read(a.folder.clone()).versions.last().is_some_and(|v| v.hash == same);
        let found =
            gone.iter().find(is_same).or_else(|| gone.iter().find(|a| id > 0 && a.id == id)).or_else(
                || gone.iter().find(|a| a.path.file_name() == path.file_name() && (a.id <= 0 || id <= 0)),
            )?;
        let about = About { path: path.into(), id: id.max(found.id), folder: found.folder.clone() };
        about.write().ok()?;
        Some(Self::read(about.folder))
    }

    fn create(root: &Path, path: &Path, content: &[u8]) -> io::Result<Self> {
        let name = hash(path.as_os_str().as_encoded_bytes());
        let mut folder = root.join(format!("{name:016x}"));
        let mut more = 1;
        while folder.exists() {
            more += 1;
            folder = root.join(format!("{name:016x}-{more}"));
        }
        std::fs::create_dir_all(&folder)?;
        About { path: path.into(), id: beatmap_id(content), folder: folder.clone() }.write()?;
        Ok(Self { folder, versions: vec![] })
    }

    fn file(&self, number: u32) -> PathBuf {
        self.folder.join(format!("{number}.z"))
    }

    pub fn content(&self, version: &Version) -> Result<Beatmap, String> {
        let read = || -> io::Result<Vec<u8>> {
            let mut data = vec![];
            flate2::read::DeflateDecoder::new(std::fs::File::open(self.file(version.number))?)
                .read_to_end(&mut data)?;
            Ok(data)
        };
        let data = read().map_err(|e| format!("This version cannot be read: {e}"))?;
        if hash(&data) != version.hash {
            return Err("This version is damaged.".into());
        }
        Beatmap::parse(&data).map_err(|_| "This version is damaged.".into())
    }

    /// Adds a version, unless it is the same as the last one.
    fn add(&mut self, content: &[u8], source: Source) -> io::Result<()> {
        let last = self.versions.last();
        if last.is_some_and(|v| v.hash == hash(content)) {
            return Ok(());
        }
        let summary = match last.map(|v| self.content(v)) {
            None => "First version".into(),
            Some(Ok(old)) => {
                Beatmap::parse(content).map(|new| Changes::between(&old, &new).summary()).unwrap_or_default()
            }
            Some(Err(_)) => String::new(),
        };
        let number = self.versions.iter().map(|v| v.number).max().unwrap_or(0) + 1;
        let level = flate2::Compression::default();
        let mut packed = flate2::write::DeflateEncoder::new(vec![], level);
        packed.write_all(content)?;
        write_safely(&self.file(number), &packed.finish()?)?;
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |t| t.as_secs());
        let name = String::new();
        self.versions.push(Version { number, time, source, hash: hash(content), name, summary });
        self.remove_old(MOST);
        self.write()
    }

    fn remove_old(&mut self, most: usize) {
        let unnamed = self.versions.iter().filter(|v| v.name.is_empty()).count();
        let mut extra = unnamed.saturating_sub(most);
        let folder = self.folder.clone();
        self.versions.retain(|v| {
            if extra == 0 || !v.name.is_empty() {
                return true;
            }
            extra -= 1;
            // The index decides what exists. A file that stays only takes a little space.
            let _ = std::fs::remove_file(folder.join(format!("{}.z", v.number)));
            false
        });
    }

    fn write(&self) -> io::Result<()> {
        let text: String = self.versions.iter().map(Version::line).collect();
        write_safely(&self.folder.join("index"), text.as_bytes())
    }

    fn rename(&mut self, number: u32, name: &str) -> io::Result<()> {
        // Another window may have added versions.
        self.versions = Self::read(self.folder.clone()).versions;
        if let Some(version) = self.versions.iter_mut().find(|v| v.number == number) {
            version.name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        self.write()
    }
}

/// Adds what a save wrote to `path`. `before` is what the file at `old_path` had before,
/// which is a version of its own if this editor did not write it.
pub fn record(root: &Path, old_path: &Path, before: Option<&[u8]>, path: &Path) -> Result<(), String> {
    let write = || -> io::Result<()> {
        let content = std::fs::read(path)?;
        let known = before.unwrap_or(&content);
        let found = Log::find(root, old_path, known);
        let mut log = match found {
            Some(log) => log,
            None => Log::create(root, old_path, known)?,
        };
        if let Some(before) = before {
            log.add(before, Source::Outside)?;
        }
        if old_path != path {
            About { path: path.into(), id: beatmap_id(&content), folder: log.folder.clone() }.write()?;
        }
        log.add(&content, Source::Saved)
    };
    write().map_err(|e| format!("Saved, but not added to the version history: {e}"))
}

/// Finds the versions of a difficulty and adds what another program wrote since the last one.
pub fn look_up(root: &Path, path: &Path) -> Option<Log> {
    let content = std::fs::read(path).ok()?;
    let mut log = Log::find(root, path, &content)?;
    // If it cannot be added now, it is added before the next save.
    let _ = log.add(&content, Source::Outside);
    Some(log)
}

/// For example `5 min ago`.
pub fn ago(time: SystemTime) -> String {
    match time.elapsed().map_or(0, |t| t.as_secs() / 60) {
        0 => "less than a minute ago".into(),
        age @ 1..120 => format!("{age} min ago"),
        age @ 120..2880 => format!("{} hours ago", age / 60),
        age => format!("{} days ago", age / 1440),
    }
}

/// The list of versions in the lower panel.
#[derive(Default)]
pub struct Panel {
    /// The map whose versions are listed. `None` if they have to be read again.
    of: Option<PathBuf>,
    log: Option<Log>,
    selected: Option<u32>,
    name: String,
    /// What changed since the selected version, for a revision of the map.
    since: Option<(u32, u64, String)>,
}

impl Panel {
    /// Reads the versions again when they are next shown.
    pub fn look_again(&mut self) {
        self.of = None;
    }

    /// Shows the versions. Returns the one to restore.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        root: Option<&Path>,
        editor: &Editor,
    ) -> Result<Option<Beatmap>, String> {
        if self.of.as_deref() != Some(editor.path()) {
            let selected = self.selected.take().filter(|_| self.of.is_none());
            *self = Self {
                of: Some(editor.path().into()),
                selected,
                name: std::mem::take(&mut self.name),
                ..Self::default()
            };
            self.log = root.and_then(|root| look_up(root, editor.path()));
        }
        let Some(log) = self.log.as_mut().filter(|l| !l.versions.is_empty()) else {
            ui.weak("No versions yet. Every save of this difficulty adds one.");
            return Ok(None);
        };
        let mut result = Ok(None);
        let selected = self.selected.and_then(|n| log.versions.iter().find(|v| v.number == n)).cloned();
        ui.horizontal(|ui| {
            ui.set_min_height(22.0);
            let Some(version) = &selected else {
                ui.weak(
                    "Choose a version to compare it with the map as it is now, to name or to restore it.",
                );
                return;
            };
            if ui.button("Restore").on_hover_text("One undo step").clicked() {
                result = log.content(version).map(Some);
            }
            let field = egui::TextEdit::singleline(&mut self.name).hint_text("Name").desired_width(150.0);
            if ui.add(field).lost_focus() && self.name.trim() != version.name {
                let named = log.rename(version.number, &self.name);
                if let Err(e) = named {
                    result = Err(format!("The name was not saved: {e}"));
                }
            }
            let key = (version.number, editor.revision());
            if self.since.as_ref().is_none_or(|s| (s.0, s.1) != key) {
                let text = match log.content(version) {
                    Ok(old) => Changes::between(&old, editor.map()).summary(),
                    Err(e) => e,
                };
                self.since = Some((key.0, key.1, text));
            }
            let since = self.since.as_ref().map_or("", |s| &s.2);
            ui.add(egui::Label::new(format!("Since then: {since}")).truncate());
        });
        ui.spacing_mut().item_spacing.y = 0.0;
        let area = egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("history");
        let mut clicked = None;
        area.show_rows(ui, ROW, log.versions.len(), |ui, rows| {
            // The latest is on top.
            for version in log.versions.iter().rev().skip(rows.start).take(rows.len()) {
                if show_version(ui, version, self.selected == Some(version.number)).clicked() {
                    clicked = Some((version.number, version.name.clone()));
                }
            }
        });
        if let Some((number, name)) = clicked {
            (self.selected, self.name) = (Some(number), name);
            ui.ctx().request_repaint();
        }
        result
    }

    #[cfg(test)]
    pub fn log(&self) -> Option<&Log> {
        self.log.as_ref()
    }
}

fn show_version(ui: &mut Ui, version: &Version, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    // No clip area of its own: each one is sent to the graphics chip separately.
    let painter = ui.painter().clone();
    let c = layout::colours(ui.ctx());
    if selected {
        painter.rect_filled(rect, 0.0, c.active);
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, c.grey(0x26));
    }
    let source = match (version.source, version.number) {
        (Source::Saved, _) => "Saved",
        // What the file had before the first save.
        (_, 1) => "Original",
        _ => "Changed elsewhere",
    };
    let strong = ui.visuals().strong_text_color();
    let text = ui.visuals().text_color();
    let quiet = if selected { text } else { c.dim };
    let mut x = rect.left() + 6.0;
    let age = ago(version.written());
    for (part, colour, width) in [
        (age.as_str(), quiet, 150.0),
        (source, quiet, 120.0),
        (&version.name, strong, 0.0),
        (&version.summary, text, 0.0),
    ] {
        if part.is_empty() {
            continue;
        }
        let mut job =
            egui::text::LayoutJob::simple_singleline(part.into(), FontId::proportional(13.0), colour);
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - x).max(1.0));
        let galley = painter.layout_job(job);
        let next = x + (galley.size().x + 12.0).max(width);
        painter.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, colour);
        x = next;
    }
    response.on_hover_text(RichText::new(&version.summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str =
        "osu file format v14\n\n[Metadata]\nVersion:Hard\nBeatmapID:7\n\n[HitObjects]\n1,1,1,1,0\n";

    fn summaries(log: &Log) -> Vec<(Source, &str)> {
        log.versions.iter().map(|v| (v.source, v.summary.as_str())).collect()
    }

    #[test]
    fn keeps_versions_from_here_and_elsewhere() {
        let folder = std::env::temp_dir().join(format!("osu-history-{}", std::process::id()));
        let (root, map) = (folder.join("history"), folder.join("Song/map.osu"));
        std::fs::create_dir_all(map.parent().unwrap()).unwrap();
        let save = |old: &Path, new: &Path, text: &str| {
            let before = std::fs::read(old).ok();
            std::fs::write(new, text).unwrap();
            if old != new && old.exists() {
                std::fs::remove_file(old).unwrap();
            }
            record(&root, old, before.as_deref(), new).unwrap();
        };
        std::fs::write(&map, MAP).unwrap();
        assert!(look_up(&root, &map).is_none(), "looking at a map adds nothing");
        let two = format!("{MAP}2,2,2,1,0\n");
        save(&map, &map, &two);
        save(&map, &map, &two);
        let log = look_up(&root, &map).unwrap();
        assert_eq!(
            summaries(&log),
            [(Source::Outside, "First version"), (Source::Saved, "1 circle added")],
            "saving the same again adds nothing"
        );
        assert_eq!(log.content(&log.versions[0]).unwrap().serialize(), MAP);

        // Stable changes it, then it is saved here under another name.
        std::fs::write(&map, two.replace("2,2,2", "9,9,2")).unwrap();
        let renamed = folder.join("Song/new.osu");
        save(&map, &renamed, &two);
        let mut log = look_up(&root, &renamed).unwrap();
        assert_eq!(
            summaries(&log)[2..],
            [(Source::Outside, "1 object moved"), (Source::Saved, "1 object moved")]
        );
        log.rename(2, " my\tname ").unwrap();
        assert_eq!(look_up(&root, &renamed).unwrap().versions[1].name, "my name");

        // The folder is renamed by another program, and the file is changed too.
        std::fs::rename(folder.join("Song"), folder.join("Other")).unwrap();
        let moved = folder.join("Other/new.osu");
        std::fs::write(&moved, MAP).unwrap();
        let log = look_up(&root, &moved).unwrap();
        assert_eq!(log.versions.len(), 5);
        // A copy of a map that is still there starts its own history.
        std::fs::copy(&moved, folder.join("Other/copy.osu")).unwrap();
        assert!(look_up(&root, &folder.join("Other/copy.osu")).is_none());

        let mut log = log;
        log.remove_old(2);
        assert_eq!(log.versions.iter().map(|v| v.number).collect::<Vec<_>>(), [2, 4, 5], "named ones stay");
        assert!(!log.file(1).exists() && log.file(2).exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
