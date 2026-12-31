//! Packs a map's folder into an `.osz` file, which osu! can import.

use osu_core::beatmap::Beatmap;
use osu_core::editor::safe_name;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

/// Stable's folder for exports, next to the songs folder. A package inside the songs folder
/// would be imported.
fn exports_folder(map_folder: &Path, songs: Option<&Path>) -> PathBuf {
    let parent = map_folder.parent().unwrap_or(map_folder);
    let is_songs =
        songs == Some(parent) || parent.file_name().is_some_and(|n| n.eq_ignore_ascii_case("songs"));
    let songs = if is_songs { Some(parent) } else { songs };
    songs.and_then(Path::parent).map_or_else(|| parent.join("Exports"), |p| p.join("Exports"))
}

/// Where the package of a map goes.
pub fn target(map: &Beatmap, path: &Path, songs: Option<&Path>) -> Result<PathBuf, String> {
    let path = std::path::absolute(path).map_err(|e| format!("Not exported: {e}"))?;
    let folder = path.parent().ok_or("Not exported: the map has no folder")?;
    let get = |key| map.get("Metadata", key).unwrap_or("");
    let name = safe_name(&format!("{} - {}", get("Artist"), get("Title")));
    Ok(exports_folder(folder, songs).join(format!("{name}.osz")))
}

/// Packs all files of `folder`. An older package at `target` is replaced once the new one is
/// complete.
pub fn export(folder: &Path, target: &Path) -> Result<(), String> {
    let failed = |e: io::Error| format!("Not exported: {e}");
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let temporary = target.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    let result = pack(folder, &temporary).and_then(|()| osu_core::editor::replace(&temporary, target));
    if result.is_err() {
        // Only our own half-written file; nothing to do if that fails too.
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(failed)
}

fn pack(folder: &Path, to: &Path) -> io::Result<()> {
    let mut files = vec![];
    collect(folder, "", &mut files)?;
    files.sort();
    let mut zip = ZipWriter::new(File::create(to)?);
    for (name, path) in files {
        // These are compressed already.
        let packed = ["mp3", "ogg", "jpg", "jpeg", "png", "mp4", "avi", "flv"];
        let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let method = if packed.contains(&extension.as_str()) {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        zip.start_file(name, SimpleFileOptions::default().compression_method(method))?;
        io::copy(&mut File::open(path)?, &mut zip)?;
    }
    zip.finish()?.sync_all()
}

/// All files that belong in the package, with their names inside it.
pub fn files(folder: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut files = vec![];
    collect(folder, "", &mut files)?;
    Ok(files)
}

fn collect(folder: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        // Hidden files include those that are being saved. The others are made by Windows.
        let lower = name.to_lowercase();
        if name.starts_with('.') || ["thumbs.db", "desktop.ini"].contains(&lower.as_str()) {
            continue;
        }
        // Links to folders are left out, because they can lead in circles.
        if entry.file_type()?.is_dir() {
            collect(&path, &format!("{prefix}{name}/"), files)?;
        } else if path.is_file() && !lower.ends_with(".osz") {
            files.push((format!("{prefix}{name}"), path));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn packages_go_next_to_the_songs_folder() {
        let folder = |map: &str, songs: Option<&str>| exports_folder(Path::new(map), songs.map(Path::new));
        assert_eq!(folder("/osu/Songs/a", None), Path::new("/osu/Exports"));
        assert_eq!(folder("/osu/maps/a", Some("/osu/maps")), Path::new("/osu/Exports"));
        assert_eq!(folder("/work/a", Some("/osu/Songs")), Path::new("/osu/Exports"));
        assert_eq!(folder("/work/a", None), Path::new("/work/Exports"));
    }

    #[test]
    fn packs_every_file_of_the_map() {
        let root = std::env::temp_dir().join(format!("osu-export-{}", std::process::id()));
        let folder = root.join("Songs/歌 map");
        std::fs::create_dir_all(folder.join("sb")).unwrap();
        let expected = [("a.osu", "a".repeat(5000)), ("sb/絵.png", "image".into()), ("song.mp3", "x".into())];
        for (name, data) in &expected {
            std::fs::write(folder.join(name), data).unwrap();
        }
        for name in [".a.osu.1.tmp", "Thumbs.db", "old.osz"] {
            std::fs::write(folder.join(name), "no").unwrap();
        }
        let map = Beatmap::parse(b"osu file format v14\n\n[Metadata]\nTitle:What?\nArtist:Me\n").unwrap();
        let to = target(&map, &folder.join("a.osu"), None).unwrap();
        assert_eq!(to, root.join("Exports/Me - What.osz"));
        // The second time replaces the first package.
        for _ in 0..2 {
            export(&folder, &to).unwrap();
            let mut zip = zip::ZipArchive::new(File::open(&to).unwrap()).unwrap();
            assert_eq!(zip.len(), expected.len());
            for (i, (name, data)) in expected.iter().enumerate() {
                let mut file = zip.by_index(i).unwrap();
                let mut text = String::new();
                file.read_to_string(&mut text).unwrap();
                assert_eq!((file.name().unwrap().as_ref(), &text), (*name, data));
            }
            assert_eq!(std::fs::read_dir(root.join("Exports")).unwrap().count(), 1);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
