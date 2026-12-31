//! Where this editor keeps its own files, and where osu! keeps its songs, on each system.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

const NAME: &str = "eclipsu";
/// The name of this program until the end of 2026.
const OLD_NAME: &str = "osu-stable-editor";

/// For the settings.
pub fn config() -> Option<PathBuf> {
    own("XDG_CONFIG_HOME", ".config")
}

/// For the version history.
pub fn data() -> Option<PathBuf> {
    own("XDG_DATA_HOME", ".local/share")
}

/// For what should survive a restart but is no setting.
pub fn state() -> Option<PathBuf> {
    own("XDG_STATE_HOME", ".local/state")
}

/// The variables are those of Linux, but count on every system. Windows and macOS have one folder
/// for everything.
fn own(variable: &str, linux: &str) -> Option<PathBuf> {
    let set = std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute());
    let folder = set.or_else(|| {
        if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else if cfg!(target_os = "macos") {
            Some(std::env::home_dir()?.join("Library/Application Support"))
        } else {
            Some(std::env::home_dir()?.join(linux))
        }
    })?;
    // The old one is used until it can be moved, so that nothing seems lost.
    let (new, old) = (folder.join(NAME), folder.join(OLD_NAME));
    Some(if !new.exists() && old.is_dir() { old } else { new })
}

/// Moves the folders from before the program was renamed. Not while another editor runs, which would
/// go on writing to the old ones. Returns whether they are all moved.
pub fn follow_rename() -> bool {
    !is_another_running() && [config(), data(), state()].iter().flatten().all(|folder| rename(folder))
}

fn rename(folder: &Path) -> bool {
    // It only has the old name if there is no new one.
    let is_new = !folder.ends_with(OLD_NAME);
    is_new || std::fs::rename(folder, folder.with_file_name(NAME)).is_ok()
}

/// Whether a process name of Linux, which has at most 15 letters, is that of this program.
#[cfg(target_os = "linux")]
pub fn is_editor(process: &str) -> bool {
    let is = |name: &str| process.trim_end() == &name[..name.len().min(15)];
    is(NAME) || is(OLD_NAME)
}

#[cfg(target_os = "linux")]
fn is_another_running() -> bool {
    let processes = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    // Other names there, such as `self`, are no processes of their own.
    let id = |p: &std::fs::DirEntry| p.file_name().to_str()?.parse::<u32>().ok();
    let mut others = processes.filter(|p| id(p).is_some_and(|id| id != std::process::id()));
    others.any(|p| std::fs::read_to_string(p.path().join("comm")).is_ok_and(|name| is_editor(&name)))
}

/// Elsewhere, no version with the old name was ever given out.
#[cfg(not(target_os = "linux"))]
fn is_another_running() -> bool {
    false
}

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// The folder around another one. On Windows, a drive is in the list of drives, which is an empty
/// path.
pub fn above(folder: &Path) -> Option<PathBuf> {
    let above = folder.parent().map(Path::to_path_buf);
    above.or_else(|| (cfg!(windows) && !folder.as_os_str().is_empty()).then(PathBuf::new))
}

/// The drives of Windows.
pub fn drives() -> Vec<PathBuf> {
    ('A'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\"))).filter(|p| p.is_dir()).collect()
}

/// Opens a folder in the file manager, or a web page in the browser.
pub fn open(what: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut command = std::process::Command::new(program);
    command.arg(what);
    crate::start(command)
}

// --- osu! ---

/// The songs folder from the settings.
static CHOSEN: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Uses the songs folder from the settings, or if it is empty, the one that is found. Returns
/// whether that is another choice than before.
pub fn choose_songs(folder: &str) -> bool {
    let folder = Some(folder.trim()).filter(|f| !f.is_empty()).map(PathBuf::from);
    let mut chosen = CHOSEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    std::mem::replace(&mut *chosen, folder.clone()) != folder
}

/// Where stable keeps its songs, if it can be found.
pub fn find_songs() -> Option<PathBuf> {
    let chosen = CHOSEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let set = std::env::var_os("OSU_SONGS_DIR").map(PathBuf::from);
    let first = chosen.into_iter().chain(set).find(|p| p.is_dir());
    first.or_else(|| games().iter().find_map(|game| songs_of(game)))
}

/// Where stable keeps its songs, or the home folder.
pub fn songs() -> PathBuf {
    find_songs().unwrap_or_else(home)
}

/// Where stable is usually installed.
pub fn games() -> Vec<PathBuf> {
    let home = home();
    if cfg!(windows) {
        let within = |name: &str| std::env::var_os(name).map(|f| PathBuf::from(f).join("osu!"));
        let found = ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|n| within(n));
        return found.chain([PathBuf::from("C:\\osu!")]).collect();
    }
    if cfg!(target_os = "macos") {
        let app = "Applications/osu!.app/Contents/Resources/drive_c/osu!";
        return vec![Path::new("/").join(app), home.join(app)];
    }
    // osu-winello writes down where it was told to install it.
    let winello = std::fs::read_to_string(home.join(".local/share/osuconfig/osupath")).ok();
    let winello = winello.map(|p| PathBuf::from(p.trim())).filter(|p| p.is_absolute());
    winello.into_iter().chain([home.join(".local/share/osu-wine/osu!"), home.join(".osu")]).collect()
}

/// The songs folder of an installed game. Its settings can name another one, for example on a
/// second drive.
fn songs_of(game: &Path) -> Option<PathBuf> {
    let files = std::fs::read_dir(game).ok()?.flatten();
    let is_settings = |name: &str| name.starts_with("osu!.") && name.ends_with(".cfg");
    let settings = files.filter(|f| f.file_name().to_str().is_some_and(is_settings));
    let named = settings.filter_map(|f| {
        let text = std::fs::read(f.path()).ok()?;
        let text = String::from_utf8_lossy(&text);
        let value =
            |l: &str| Some(l.strip_prefix("BeatmapDirectory")?.trim().strip_prefix('=')?.trim().into());
        let name: String = text.lines().find_map(value).filter(|v: &String| !v.is_empty())?;
        Some(game.join(name))
    });
    named.chain([game.join("Songs")]).find(|p| p.is_dir())
}

/// The songs folder that is meant by a chosen one. The folder of the game is close enough.
pub fn songs_in(folder: &Path) -> PathBuf {
    let is_game = folder.join("osu!.exe").is_file();
    songs_of(folder).filter(|_| is_game).unwrap_or_else(|| folder.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_with_the_old_name_are_moved() {
        let base = std::env::temp_dir().join(format!("osu-rename-{}", std::process::id()));
        let (old, new) = (base.join(OLD_NAME), base.join(NAME));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.conf"), "x").unwrap();
        assert!(rename(&old));
        assert_eq!(std::fs::read(new.join("settings.conf")).unwrap(), b"x");
        assert!(!old.exists() && rename(&new) && new.exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn editors_are_known_by_both_names() {
        assert!(is_editor("eclipsu\n") && is_editor("osu-stable-edit\n"));
        assert!(!is_editor("eclipse\n") && !is_editor("osu!\n"));
    }

    #[test]
    fn the_songs_of_a_game_are_found() {
        let root = std::env::temp_dir().join(format!("osu-folders-{}", std::process::id()));
        let (game, other) = (root.join("osu!"), root.join("Other drive"));
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        assert_eq!(songs_of(&game), None);
        assert_eq!(songs_in(&game), game);
        std::fs::create_dir_all(game.join("Songs")).unwrap();
        assert_eq!(songs_of(&game), Some(game.join("Songs")));
        assert_eq!(songs_in(&game), game, "it may be any folder with this name in it");
        std::fs::write(game.join("osu!.exe"), "").unwrap();
        assert_eq!(songs_in(&game), game.join("Songs"));
        // Names that do not exist here, such as those from Wine, do not count.
        let config = game.join("osu!.someone.cfg");
        std::fs::write(&config, "BeatmapDirectory = Q:\\nowhere\r\n").unwrap();
        assert_eq!(songs_of(&game), Some(game.join("Songs")));
        let text = format!("Volume = 5\r\nBeatmapDirectory = {}\r\n", other.display());
        std::fs::write(&config, text).unwrap();
        assert_eq!(songs_of(&game), Some(other));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn every_folder_has_one_above_up_to_the_top() {
        let mut folder = std::env::temp_dir();
        for _ in 0..50 {
            match above(&folder) {
                Some(next) => folder = next,
                None => break,
            }
        }
        assert_eq!(above(&folder), None);
        assert_eq!(folder.as_os_str().is_empty(), cfg!(windows));
        assert_eq!(drives().is_empty(), !cfg!(windows));
    }
}
