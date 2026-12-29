//! Keeps a copy of unsaved changes, in case the editor or the system stops without warning.
//! The copies are in `~/.local/state/osu-stable-editor/recovery` and never in the songs folder.

use osu_core::editor::Editor;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HEADER: &str = "osu-stable-editor recovery 1";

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
        if line()? != HEADER {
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
    pub fn new() -> Self {
        let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        let state = state.or_else(|| Some(std::env::home_dir()?.join(".local/state")));
        Self { folder: state.map(|s| s.join("osu-stable-editor/recovery")), ..Self::default() }
    }

    #[cfg(test)]
    pub fn at(folder: PathBuf) -> Self {
        Self { folder: Some(folder), ..Self::default() }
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
        // Each running editor has its own files, even for the same map.
        let file = folder.join(format!("{:016x}-{}.osu", hash(name), std::process::id()));
        let temporary = file.with_extension("tmp");
        std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, &file)).map_err(failed)?;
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

    /// The latest changes left behind for a difficulty, or for any if `path` is `None`.
    pub fn find(&self, path: Option<&Path>) -> Option<Found> {
        let path = path.map(|p| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
        let files = std::fs::read_dir(self.folder.as_ref()?).ok()?.flatten().map(|f| f.path());
        files
            .filter(|f| f.extension().is_some_and(|e| e == "osu") && self.own.as_ref() != Some(f))
            .filter(|f| !is_in_use(f))
            .filter_map(Found::read)
            .filter(|f| path.as_ref().map_or_else(|| f.path.is_file(), |p| *p == f.path))
            .max_by_key(|f| f.written)
    }
}

/// Whether the editor that wrote a file is still running. Its process number is in the name.
fn is_in_use(file: &Path) -> bool {
    let pid = file.file_stem().and_then(|s| s.to_str()?.rsplit_once('-')?.1.parse::<u32>().ok());
    let Some(pid) = pid.filter(|p| *p != std::process::id()) else { return false };
    // After a restart, the number may belong to another program.
    let name = |pid: String| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok();
    name(pid.to_string()).is_some_and(|n| Some(n) == name("self".into()))
}

/// FNV-1a. Unlike the standard library's, it is the same in every version.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}
