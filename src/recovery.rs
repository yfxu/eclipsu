//! Keeps a copy of unsaved changes, in case the editor or the system stops without warning.
//! The copies are in `~/.local/state/eclipsu/recovery` and never in the songs folder.

use osu_core::editor::Editor;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HEADER: &str = "eclipsu recovery 1";
/// From before the program was renamed.
const OLD_HEADER: &str = "osu-stable-editor recovery 1";

/// How long changes may exist without a copy.
const DELAY: Duration = Duration::from_secs(5);

/// Unsaved changes left behind by an editor that is not running any more.
#[derive(Clone)]
pub struct Found {
    file: PathBuf,
    /// The difficulty that was changed.
    pub path: PathBuf,
    pub written: SystemTime,
    disk_time: Option<SystemTime>,
    data: Vec<u8>,
}

impl Found {
    pub fn open(&self, path: &Path) -> Result<Editor, String> {
        Editor::recover(path, &self.data, self.disk_time)
    }

    pub fn discard(&self) -> Result<(), String> {
        std::fs::remove_file(&self.file).map_err(|e| format!("The old changes were not removed: {e}"))
    }

    fn read(file: PathBuf) -> Option<Self> {
        let data = std::fs::read(&file).ok()?;
        let mut parts = data.splitn(4, |&b| b == b'\n');
        let mut line = || std::str::from_utf8(parts.next()?).ok();
        if ![HEADER, OLD_HEADER].contains(&line()?) {
            return None;
        }
        let path = PathBuf::from(line()?);
        let disk_time = line()?.parse().ok().map(|n| UNIX_EPOCH + Duration::from_nanos(n));
        let written = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?;
        let data = parts.next()?.to_vec();
        Some(Self { file, path, written, disk_time, data })
    }
}

#[derive(Default)]
pub struct Recovery {
    /// `None` turns it off, in tests.
    folder: Option<PathBuf>,
    /// The copy of the changes in the open map.
    own: Option<PathBuf>,
    /// The `Editor::revision` that was copied last.
    copied: Option<u64>,
    /// Since when there are changes without a copy.
    waiting: Option<Instant>,
}

impl Recovery {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self { folder, ..Self::default() }
    }

    /// Copies changes that have no copy yet, because `follow` is not called while a map is
    /// hidden.
    pub fn hide(&mut self, editor: &Editor) -> Result<(), String> {
        if editor.is_dirty() && self.copied != Some(editor.revision()) { self.copy(editor) } else { Ok(()) }
    }

    /// Call every frame. Copies changes after a short time, and removes the copy once they
    /// are saved or undone.
    pub fn follow(&mut self, editor: &Editor, ctx: &egui::Context) -> Result<(), String> {
        if !editor.is_dirty() {
            self.clear();
            return Ok(());
        }
        if self.copied == Some(editor.revision()) {
            return Ok(());
        }
        let waited = self.waiting.get_or_insert_with(Instant::now).elapsed();
        if waited < DELAY {
            // Without input there would be no next frame.
            ctx.request_repaint_after(DELAY - waited);
            return Ok(());
        }
        self.copy(editor)
    }

    /// Copies the changes now.
    pub fn copy(&mut self, editor: &Editor) -> Result<(), String> {
        let Some(folder) = &self.folder else { return Ok(()) };
        // Also after a failure, which would only repeat itself until the next change.
        self.copied = Some(editor.revision());
        self.waiting = None;
        let failed = |e: std::io::Error| format!("Unsaved changes cannot be backed up: {e}");
        let path = std::path::absolute(editor.path()).map_err(failed)?;
        let name = path.to_str().filter(|p| !p.contains('\n'));
        let name = name.ok_or("Unsaved changes cannot be backed up: unusual file name")?;
        let nanos = |t: SystemTime| Some(t.duration_since(UNIX_EPOCH).ok()?.as_nanos().to_string());
        let disk_time = editor.disk_time().and_then(nanos).unwrap_or_default();
        let text = format!("{HEADER}\n{name}\n{disk_time}\n{}", editor.map().serialize());
        std::fs::create_dir_all(folder).map_err(failed)?;
        #[cfg(not(target_os = "linux"))]
        running::show(folder);
        // Each running editor has its own files, even for the same map.
        let file = folder.join(format!("{:016x}-{}.osu", hash(name), std::process::id()));
        let temporary = file.with_extension("tmp");
        std::fs::write(&temporary, text)
            .and_then(|()| osu_core::editor::replace(&temporary, &file))
            .map_err(failed)?;
        if let Some(old) = self.own.replace(file.clone()).filter(|old| *old != file) {
            // The map was renamed, or the changes came from an older copy.
            let _ = std::fs::remove_file(old);
        }
        Ok(())
    }

    /// Forgets the changes of the open map, because they were saved or discarded.
    pub fn clear(&mut self) {
        if let Some(own) = self.own.take() {
            // If it stays, the changes are offered again, which loses nothing.
            let _ = std::fs::remove_file(own);
        }
        self.copied = None;
        self.waiting = None;
    }

    /// Continues with changes that were found, after they were opened in `editor`.
    pub fn adopt(&mut self, found: &Found, editor: &Editor) -> Result<(), String> {
        self.clear();
        self.own = Some(found.file.clone());
        self.copy(editor)
    }

    /// The latest changes left behind for a difficulty.
    pub fn find(&self, path: &Path) -> Option<Found> {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let own = self.own.as_ref();
        left_behind(self.folder.as_deref()?)
            .filter(|f| Some(&f.file) != own && f.path == path)
            .max_by_key(|f| f.written)
    }
}

/// Where the copies are kept.
pub fn folder() -> Option<PathBuf> {
    Some(crate::folders::state()?.join("recovery"))
}

/// The difficulties with changes that were left behind, the latest first.
pub fn changed_maps(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<Found> = left_behind(folder).filter(|f| f.path.is_file()).collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.written));
    let mut paths: Vec<PathBuf> = vec![];
    for f in found {
        if !paths.contains(&f.path) {
            paths.push(f.path);
        }
    }
    paths
}

/// All copies that do not belong to another running editor.
fn left_behind(folder: &Path) -> impl Iterator<Item = Found> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path());
    files.filter(|f| f.extension().is_some_and(|e| e == "osu") && !is_in_use(f)).filter_map(Found::read)
}

/// Whether the editor that wrote a file is still running. Its process number is in the name.
fn is_in_use(file: &Path) -> bool {
    let pid = file.file_stem().and_then(|s| s.to_str()?.rsplit_once('-')?.1.parse::<u32>().ok());
    let Some(pid) = pid.filter(|p| *p != std::process::id()) else { return false };
    running::is_running(file.parent().unwrap_or(Path::new(".")), pid)
}

#[cfg(target_os = "linux")]
mod running {
    use std::path::Path;

    pub fn is_running(_: &Path, pid: u32) -> bool {
        // After a restart, the number may belong to another program.
        let name = |pid: String| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok();
        let is_own = |n: &String| Some(n) == name("self".into()).as_ref();
        name(pid.to_string()).is_some_and(|n| is_own(&n) || crate::folders::is_editor(&n))
    }
}

/// Other systems have no list of programs as files. There, each editor locks a file with its
/// number for as long as it runs. The system unlocks it, also after a crash.
#[cfg(not(target_os = "linux"))]
mod running {
    use std::collections::HashMap;
    use std::fs::{File, OpenOptions, TryLockError};
    use std::path::{Path, PathBuf};
    use std::sync::{LazyLock, Mutex, PoisonError};

    static LOCKED: LazyLock<Mutex<HashMap<PathBuf, File>>> = LazyLock::new(Mutex::default);

    fn lock_file(folder: &Path, pid: u32) -> PathBuf {
        folder.join(format!("{pid}.lock"))
    }

    pub fn show(folder: &Path) {
        let mut locked = LOCKED.lock().unwrap_or_else(PoisonError::into_inner);
        if !locked.contains_key(folder)
            && let Ok(file) = File::create(lock_file(folder, std::process::id()))
            && file.try_lock().is_ok()
        {
            locked.insert(folder.into(), file);
        }
    }

    pub fn is_running(folder: &Path, pid: u32) -> bool {
        let path = lock_file(folder, pid);
        let Ok(file) = OpenOptions::new().write(true).open(&path) else { return false };
        if matches!(file.try_lock(), Err(TryLockError::WouldBlock)) {
            return true;
        }
        drop(file);
        // Left behind by an editor that is gone.
        let _ = std::fs::remove_file(path);
        false
    }

    #[test]
    fn a_locked_file_belongs_to_a_running_editor() {
        let folder = std::env::temp_dir().join(format!("osu-running-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!is_running(&folder, std::process::id()));
        show(&folder);
        assert!(is_running(&folder, std::process::id()));
        LOCKED.lock().unwrap().remove(&folder);
        assert!(!is_running(&folder, std::process::id()));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

/// FNV-1a. Unlike the standard library's, it is the same in every version.
pub fn hash(text: &str) -> u64 {
    crate::history::hash(text.as_bytes())
}
