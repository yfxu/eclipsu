//! Unpacks an `.osz` file into a new folder in osu!'s songs folder.

use crate::export::files;
use osu_core::editor::safe_name;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

/// More than any real map has. A broken or hostile package must not fill the disk.
const MOST_BYTES: u64 = 4 << 30;

#[derive(Debug, PartialEq)]
pub struct Imported {
    /// The first difficulty.
    pub map: PathBuf,
    /// Whether the folder was already there. Nothing in it was changed then.
    pub was_there: bool,
}

pub fn is_package(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("osz"))
}

/// Unpacks a package and returns a map in it. An existing folder is never written to, because
/// it can have maps that were edited.
pub fn import(package: &Path, songs: &Path) -> Result<Imported, String> {
    let name = safe_name(&package.file_stem().unwrap_or_default().to_string_lossy());
    let name = name.trim_start_matches('.');
    if name.is_empty() {
        return Err("Not imported: the file needs a name.".into());
    }
    let failed = |e: io::Error| format!("Not imported: {e}");
    let existing = std::fs::read_dir(songs).map_err(failed)?.flatten().find(|e| {
        // As on Windows, where osu! usually runs.
        e.file_name().to_string_lossy().to_lowercase() == name.to_lowercase()
    });
    if let Some(folder) = existing {
        let map = first_map(&folder.path());
        let map = map.ok_or_else(|| format!("Not imported: “{name}” exists already, without any maps."))?;
        return Ok(Imported { map, was_there: true });
    }
    // Complete before it gets its name, so that osu! never sees half of it.
    let temporary = songs.join(format!(".{name}.{}.tmp", std::process::id()));
    let target = songs.join(name);
    std::fs::create_dir(&temporary).map_err(failed)?;
    let result = unpack(package, &temporary).and_then(|()| {
        first_map(&temporary).ok_or("there is no .osu file in it")?;
        osu_core::editor::replace(&temporary, &target).map_err(|e| e.to_string())
    });
    if let Err(e) = result {
        // Only our own unfinished folder; nothing to do if that fails too.
        let _ = std::fs::remove_dir_all(&temporary);
        return Err(format!("Not imported: {e}"));
    }
    let map = first_map(&target).ok_or("The imported map is gone.")?;
    Ok(Imported { map, was_there: false })
}

/// The first map in a folder, preferably not in a folder inside it.
fn first_map(folder: &Path) -> Option<PathBuf> {
    let maps = files(folder).ok()?.into_iter().filter(|(name, _)| name.to_lowercase().ends_with(".osu"));
    maps.min_by_key(|(name, _)| (name.matches('/').count(), name.to_lowercase())).map(|(_, path)| path)
}

fn unpack(package: &Path, to: &Path) -> Result<(), String> {
    let file = File::open(package).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("this is not an .osz file ({e})"))?;
    let mut left = MOST_BYTES;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        let path = to.join(inside(&name).ok_or_else(|| format!("“{name}” is not a safe name"))?);
        if entry.is_dir() || name.ends_with('\\') {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        let mut out = File::create(&path).map_err(|e| format!("“{name}”: {e}"))?;
        // The size in the package can be wrong.
        let written = io::copy(&mut entry.take(left + 1), &mut out).map_err(|e| format!("“{name}”: {e}"))?;
        left = left.checked_sub(written).ok_or("it is too large")?;
    }
    Ok(())
}

/// The path of a packed file below the folder. `None` if it would lead out of it.
fn inside(name: &str) -> Option<PathBuf> {
    // Some programs on Windows write the wrong separators.
    let parts: Vec<&str> = name.split(['/', '\\']).filter(|p| !matches!(*p, "" | ".")).collect();
    let is_safe = |p: &&str| *p != ".." && !p.contains(['\0', ':']);
    (!parts.is_empty() && parts.iter().all(is_safe)).then(|| parts.iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::{SimpleFileOptions, ZipWriter};

    fn package(path: &Path, entries: &[(&str, &str)]) {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        for (name, data) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn unpacks_into_a_new_folder_and_never_changes_an_old_one() {
        let root = std::env::temp_dir().join(format!("osu-import-{}", std::process::id()));
        let songs = root.join("Songs");
        std::fs::create_dir_all(&songs).unwrap();
        let osz = root.join("12 Me - 歌.osz");
        package(&osz, &[("b.osu", "b"), ("A.osu", "a"), ("sb\\x.png", "image"), ("0/c.osu", "c")]);
        let map = songs.join("12 Me - 歌/A.osu");
        assert_eq!(import(&osz, &songs), Ok(Imported { map: map.clone(), was_there: false }));
        assert_eq!(std::fs::read_to_string(songs.join("12 Me - 歌/sb/x.png")).unwrap(), "image");

        std::fs::write(&map, "edited").unwrap();
        assert_eq!(import(&osz, &songs), Ok(Imported { map: map.clone(), was_there: true }));
        assert_eq!(std::fs::read_to_string(&map).unwrap(), "edited");

        // Nothing is left of those that fail.
        let bad = root.join("bad.osz");
        for entries in [&[("a.osu", "a"), ("../../evil.txt", "x")][..], &[("song.mp3", "x")]] {
            package(&bad, entries);
            assert!(import(&bad, &songs).is_err());
        }
        std::fs::write(&bad, "no zip").unwrap();
        assert!(import(&bad, &songs).is_err());
        assert_eq!(std::fs::read_dir(&songs).unwrap().count(), 1);
        assert!(!root.join("evil.txt").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unsafe_names_are_refused() {
        assert_eq!(inside("a/./b.osu"), Some("a/b.osu".into()));
        assert_eq!(inside("/etc/x"), Some("etc/x".into()), "stays below the folder");
        for name in ["../x", "a\\..\\..\\x", "C:\\x", "", "/"] {
            assert_eq!(inside(name), None, "{name}");
        }
    }
}
