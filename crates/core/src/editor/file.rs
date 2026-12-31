//! Opening and saving.

use super::Editor;
use super::distance::saved_spacing;
use crate::beatmap::numbers::format;
use crate::beatmap::{Beatmap, Setup};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug)]
pub enum SaveError {
    /// Another program wrote the file since it was opened.
    ChangedOnDisk,
    Io(io::Error),
}

/// What happened to the name of a file that was saved.
#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    SameName,
    Renamed,
    /// The metadata asks for another name, but the file could not be renamed.
    NotRenamed(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::ChangedOnDisk => f.write_str("the file was changed by another program"),
            Self::Io(e) => e.fmt(f),
        }
    }
}

impl From<io::Error> for SaveError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Editor {
    pub fn open(path: &Path) -> Result<Self, String> {
        // Read the time first, so a write during loading is noticed when saving.
        let disk_time = modified(path);
        let bytes = fs::read(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
        let map = Beatmap::parse(&bytes).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
        if map.mode() != 0 {
            return Err(format!("{} is not an osu!standard map", path.display()));
        }
        let mut editor = Self::new(map, path.to_path_buf());
        editor.disk_time = disk_time;
        Ok(editor)
    }

    /// Opens unsaved changes that were kept in another place. `disk_time` is when the file at
    /// `path` was last written as far as the changes know, so that saving notices if another
    /// program has changed it since.
    pub fn recover(path: &Path, data: &[u8], disk_time: Option<SystemTime>) -> Result<Self, String> {
        let map = Beatmap::parse(data).map_err(|e| format!("The changes cannot be read: {e}"))?;
        let mut editor = Self::new(map, path.to_path_buf());
        // The changes may include new names, for which saving has to rename the file.
        if let Ok(saved) = Self::open(path) {
            editor.file_name = saved.file_name;
        }
        editor.disk_time = disk_time;
        editor.history.mark_unsaved();
        Ok(editor)
    }

    /// When the file was last written, as far as this editor knows.
    pub fn disk_time(&self) -> Option<SystemTime> {
        self.disk_time
    }

    /// Saves atomically: the old file stays intact if anything goes wrong. Like stable,
    /// renames the file if the names in its metadata were changed.
    pub fn save(&mut self, overwrite_outside_changes: bool) -> Result<Saved, SaveError> {
        if !overwrite_outside_changes && modified(&self.path) != self.disk_time {
            return Err(SaveError::ChangedOnDisk);
        }
        self.store_editor_settings();
        write_safely(&self.path, self.map.serialize().as_bytes())?;
        self.disk_time = modified(&self.path);
        self.history.mark_saved();
        Ok(self.rename())
    }

    fn rename(&mut self) -> Saved {
        let name = self.map.file_name();
        if name == self.file_name {
            return Saved::SameName;
        }
        let path = self.path.with_file_name(&name);
        if path != self.path {
            match is_taken(&path, Some(&self.path)) {
                Ok(false) => {}
                Ok(true) => return Saved::NotRenamed(format!("{name} already exists")),
                Err(e) => return Saved::NotRenamed(e.to_string()),
            }
            if let Err(e) = replace(&self.path, &path) {
                return Saved::NotRenamed(e.to_string());
            }
            self.path = path;
        }
        self.file_name = name;
        Saved::Renamed
    }

    fn store_editor_settings(&mut self) {
        for (key, value) in
            [("BeatDivisor", i64::from(self.divisor)), ("GridSize", i64::from(self.grid_size))]
        {
            if self.map.get_f64("Editor", key).is_none_or(|old| old != value as f64) {
                self.map.set("Editor", key, &value.to_string());
            }
        }
        if saved_spacing(&self.map) != self.spacing {
            self.map.set("Editor", "DistanceSpacing", &format(self.spacing));
        }
    }
}

/// Leaves out what Windows does not allow in names of files.
pub fn safe_name(name: &str) -> String {
    let allowed = |c: &char| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c);
    let name: String = name.chars().filter(allowed).collect();
    // Not allowed at the end.
    name.trim().trim_end_matches(['.', ' ']).to_string()
}

/// Whether a file other than `own` has this name. Windows also sees names that differ
/// only in case as the same file.
pub(super) fn is_taken(path: &Path, own: Option<&Path>) -> io::Result<bool> {
    let lower = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let same = |other: &Path| Some(other) != own && lower(other) == lower(path);
    Ok(fs::read_dir(folder)?.any(|f| f.is_ok_and(|f| same(&f.path()))))
}

impl Editor {
    /// Writes a new difficulty next to this one and returns its file. It has the same
    /// settings and timing, and the same objects if `copy_objects` is set.
    pub fn create_difficulty(&self, name: &str, copy_objects: bool) -> Result<PathBuf, String> {
        let mut map = self.map.clone();
        let old = map.setup();
        map.change_setup(&old, &Setup { version: name.trim().into(), ..old.clone() });
        if map.setup().version.is_empty() {
            return Err("Enter a name for the difficulty.".into());
        }
        // The website would otherwise take it for the difficulty it was made from.
        if map.get("Metadata", "BeatmapID").is_some() {
            map.set("Metadata", "BeatmapID", "0");
        }
        if !copy_objects {
            map.clear_objects();
        }
        let path = self.path.with_file_name(map.file_name());
        let failed = |e: io::Error| format!("The difficulty was not created: {e}");
        if is_taken(&path, None).map_err(failed)? {
            return Err("There already is a difficulty with this name.".into());
        }
        // Never overwrites, even if another program made the file just now.
        let mut file = OpenOptions::new().write(true).create_new(true).open(&path).map_err(failed)?;
        let written = file.write_all(map.serialize().as_bytes()).and_then(|()| file.sync_all());
        if let Err(e) = written {
            // Only our own half-written file; nothing to do if that fails too.
            let _ = fs::remove_file(&path);
            return Err(failed(e));
        }
        Ok(path)
    }
}

/// Replaces a file at once: the old one stays intact if anything goes wrong.
pub fn write_safely(path: &Path, data: &[u8]) -> io::Result<()> {
    // Write through symlinks instead of replacing them.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let temporary = target.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    write_new(&temporary, &target, data).inspect_err(|_| {
        // Only our own half-written file; nothing to do if that fails too.
        let _ = fs::remove_file(&temporary);
    })
}

fn write_new(temporary: &Path, target: &Path, data: &[u8]) -> io::Result<()> {
    let mut file: File = OpenOptions::new().write(true).create(true).truncate(true).open(temporary)?;
    if let Ok(metadata) = fs::metadata(target) {
        file.set_permissions(metadata.permissions())?;
    }
    file.write_all(data)?;
    file.sync_all()?;
    // Windows does not always rename a file that is open.
    drop(file);
    replace(temporary, target)
}

/// Renames a file or folder. Windows refuses for as long as any program reads one of them, such as
/// a virus scanner right after it was written, so this waits a moment for them.
pub fn replace(from: &Path, to: &Path) -> io::Result<()> {
    const TRIES: u32 = 20;
    for _ in 1..TRIES {
        match fs::rename(from, to) {
            Err(e) if cfg!(windows) && is_in_use(&e) => std::thread::sleep(Duration::from_millis(25)),
            result => return result,
        }
    }
    fs::rename(from, to)
}

/// "Access denied", "sharing violation" and "lock violation" of Windows.
fn is_in_use(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

impl Editor {
    /// The song's file. Maps come from Windows, where case does not matter and folders
    /// are separated by backslashes.
    pub fn song_path(&self) -> Option<PathBuf> {
        self.find_file(self.map.get("General", "AudioFilename")?)
    }

    /// The background image's file.
    pub fn background_path(&self) -> Option<PathBuf> {
        self.find_file(self.map.background()?)
    }

    fn find_file(&self, name: &str) -> Option<PathBuf> {
        find_file(self.path.parent()?, name)
    }
}

/// Finds a file that a map in `folder` names.
pub fn find_file(folder: &Path, name: &str) -> Option<PathBuf> {
    let mut path = folder.to_path_buf();
    for part in name.split(['/', '\\']) {
        if matches!(part, "" | "." | "..") {
            return None;
        }
        let exact = path.join(part);
        path = if exact.exists() {
            exact
        } else {
            let mut entries = std::fs::read_dir(&path).ok()?.flatten();
            let same = |n: &std::ffi::OsStr| n.to_string_lossy().to_lowercase() == part.to_lowercase();
            entries.find(|e| same(&e.file_name()))?.path()
        };
    }
    path.is_file().then_some(path)
}
