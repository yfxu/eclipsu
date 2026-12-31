//! Timestamps such as `osu://edit/00:12:034%20(1,2)` that are clicked in other programs.
//!
//! The desktop starts this program with `--open-link` and the link. That copy hands a
//! timestamp to the running editor through a socket. Every other link goes to the program that
//! handled `osu://` before, and so does every link while no editor is running.

use osu_core::editor::Timestamp;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

pub const ARGUMENT: &str = "--open-link";
/// Longer links are no timestamps.
const LONGEST: usize = 1024;
const TIMEOUT: Duration = Duration::from_secs(1);
const SCHEME: &str = "x-scheme-handler/osu";
const DESKTOP_FILE: &str = "eclipsu-links.desktop";
/// From before the program was renamed.
const OLD_DESKTOP_FILE: &str = "osu-stable-editor-links.desktop";

/// The timestamp in a link, with its `%20` and the like resolved.
fn timestamp_in(link: &str) -> Option<String> {
    let rest = link.trim();
    let start = rest.get(..11).filter(|s| s.eq_ignore_ascii_case("osu://edit/"))?;
    let rest = &rest[start.len()..];
    if link.len() > LONGEST {
        return None;
    }
    let mut bytes = vec![];
    let mut left = rest.bytes();
    while let Some(b) = left.next() {
        bytes.push(if b == b'%' {
            let digits = [left.next()?, left.next()?];
            u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
        } else {
            b
        });
    }
    let text = String::from_utf8(bytes).ok()?;
    let is_plain = !text.chars().any(char::is_control);
    (is_plain && Timestamp::parse(&text).is_some()).then_some(text)
}

// --- The running editor ---

fn socket() -> Option<PathBuf> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute())?;
    Some(folder.join("eclipsu.sock"))
}

/// Receives links. The editor that was started or used last gets them.
pub struct Listener {
    path: PathBuf,
    /// Tells this editor's socket from that of another one.
    inode: u64,
    received: Receiver<Timestamp>,
}

impl Listener {
    pub fn start(ctx: &egui::Context) -> Option<Self> {
        let ctx = ctx.clone();
        Self::at(&socket()?, move || ctx.request_repaint())
    }

    fn at(path: &Path, wake: impl Fn() + Send + 'static) -> Option<Self> {
        // One is left behind after a crash, or belongs to an editor that was used before.
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path).ok()?;
        let inode = std::fs::metadata(path).ok()?.ino();
        let (sender, received) = channel();
        // It sleeps until a link arrives.
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Some(to) = receive(stream) {
                    if sender.send(to).is_err() {
                        break;
                    }
                    wake();
                }
            }
        });
        Some(Self { path: path.into(), inode, received })
    }

    pub fn is_own(&self) -> bool {
        std::fs::metadata(&self.path).is_ok_and(|m| m.ino() == self.inode)
    }

    pub fn next(&self) -> Option<Timestamp> {
        self.received.try_iter().last()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if self.is_own() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn receive(mut stream: UnixStream) -> Option<Timestamp> {
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    let mut text = String::new();
    (&stream).take(LONGEST as u64).read_to_string(&mut text).ok()?;
    let to = Timestamp::parse(&text)?;
    let _ = stream.write_all(b"ok");
    Some(to)
}

fn send(path: &Path, text: &str) -> bool {
    let hand_over = || -> std::io::Result<bool> {
        let mut stream = UnixStream::connect(path)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.write_all(text.as_bytes())?;
        stream.shutdown(std::net::Shutdown::Write)?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        Ok(answer == "ok")
    };
    hand_over().unwrap_or(false)
}

/// Runs instead of the editor when a link was clicked. Returns the exit code.
pub fn open(link: &str) -> i32 {
    if let (Some(text), Some(socket)) = (timestamp_in(link), socket())
        && send(&socket, &text)
    {
        return 0;
    }
    let previous = System::new().and_then(|s| Some((s.previous()?, s)));
    let Some(mut command) = previous.and_then(|(id, system)| system.command(&id, link)) else {
        eprintln!("No program for this link was found.");
        return 1;
    };
    eprintln!("The link cannot be opened: {}", command.exec());
    1
}

// --- Installing ---

/// The folders that the desktop reads.
pub struct System {
    data: PathBuf,
    /// More folders with programs, less important ones last.
    shared: Vec<PathBuf>,
}

impl System {
    pub fn new() -> Option<Self> {
        let home = std::env::home_dir()?;
        let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        let shared = std::env::var_os("XDG_DATA_DIRS").filter(|d| !d.is_empty());
        let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        Some(Self {
            data: data.unwrap_or_else(|| home.join(".local/share")),
            shared: std::env::split_paths(&shared).collect(),
        })
    }

    fn desktop_file(&self) -> PathBuf {
        self.data.join("applications").join(DESKTOP_FILE)
    }

    /// Remembers which program handled the links before.
    fn previous_file() -> Option<PathBuf> {
        Some(crate::folders::data()?.join("previous-link-handler"))
    }

    fn previous(&self) -> Option<String> {
        let id = std::fs::read_to_string(Self::previous_file()?).ok()?.trim().to_string();
        is_id(&id).then_some(id)
    }

    /// Whether clicked links come to this editor.
    pub fn is_installed(&self) -> bool {
        self.desktop_file().is_file() && current().as_deref() == Some(DESKTOP_FILE)
    }

    pub fn install(&self) -> Result<(), String> {
        let program = std::env::current_exe().map_err(|e| e.to_string())?;
        let program = program.to_str().ok_or("the path of this program has unusual characters")?;
        let before =
            current().filter(|id| ![DESKTOP_FILE, OLD_DESKTOP_FILE].contains(&id.as_str()) && is_id(id));
        let write = |file: PathBuf, text: String| -> std::io::Result<()> {
            std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
            std::fs::write(file, text)
        };
        let explain = |e: std::io::Error| e.to_string();
        if let Some(id) = &before {
            let file = Self::previous_file().ok_or("there is no home folder")?;
            write(file, id.clone()).map_err(explain)?;
        }
        write(self.desktop_file(), desktop_entry(program)).map_err(explain)?;
        choose(DESKTOP_FILE).inspect_err(|_| {
            // Everything goes back to how it was. The first error is the one to show.
            if let Some(id) = &before {
                let _ = choose(id);
            }
            let _ = std::fs::remove_file(self.desktop_file());
        })
    }

    /// Takes over the links from the program with the old name, if it had them.
    pub fn follow_rename(&self) {
        let old = self.data.join("applications").join(OLD_DESKTOP_FILE);
        if old.is_file() && current().as_deref() == Some(OLD_DESKTOP_FILE) {
            match self.install() {
                Ok(()) => drop(std::fs::remove_file(old)),
                Err(e) => eprintln!("Clicked links still go to the old program: {e}"),
            }
        }
    }

    /// Gives the links back to the program that had them before.
    pub fn undo(&self) -> Result<(), String> {
        if let Some(id) = self.previous() {
            choose(&id)?;
        }
        std::fs::remove_file(self.desktop_file()).map_err(|e| e.to_string())
    }

    /// The command that another program's desktop file has for a link.
    fn command(&self, id: &str, link: &str) -> Option<Command> {
        if [DESKTOP_FILE, OLD_DESKTOP_FILE].contains(&id) {
            return None;
        }
        let folders = std::iter::once(&self.data).chain(&self.shared);
        let text =
            folders.filter_map(|f| std::fs::read_to_string(f.join("applications").join(id)).ok()).next()?;
        let mut parts = arguments(&text, link)?.into_iter();
        let mut command = Command::new(parts.next()?);
        command.args(parts);
        Some(command)
    }
}

/// Whether this is the name of a desktop file and no path.
fn is_id(id: &str) -> bool {
    id.ends_with(".desktop") && !id.contains('/') && !id.contains(char::is_whitespace)
}

/// The desktop file that handles the links now.
fn current() -> Option<String> {
    let output = Command::new("xdg-mime").args(["query", "default", SCHEME]).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string()).filter(|id| !id.is_empty())
}

fn choose(id: &str) -> Result<(), String> {
    let status = Command::new("xdg-mime").args(["default", id, SCHEME]).status();
    if !status.map_err(|e| format!("xdg-mime: {e}"))?.success() || current().as_deref() != Some(id) {
        return Err("the desktop did not accept the change".into());
    }
    Ok(())
}

fn desktop_entry(program: &str) -> String {
    // Quoted as the standard asks for, where the file itself also resolves backslashes.
    let mut quoted = String::new();
    for c in program.chars() {
        match c {
            '\\' => quoted += "\\\\\\\\",
            '"' | '`' | '$' => {
                quoted += "\\\\";
                quoted.push(c);
            }
            '%' => quoted += "%%",
            _ => quoted.push(c),
        }
    }
    // Without a large desktop environment, `xdg-mime` ignores programs in quotation marks.
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-+".contains(c);
    if !program.chars().all(is_plain) {
        quoted = format!("\"{quoted}\"");
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=eclipsu (links)\nExec={quoted} {ARGUMENT} %u\n\
         MimeType={SCHEME};\nNoDisplay=true\nStartupNotify=false\n"
    )
}

/// Splits the command of a desktop file into its arguments, and puts the link into it.
fn arguments(desktop_file: &str, link: &str) -> Option<Vec<String>> {
    let mut lines = desktop_file.lines().map(str::trim);
    lines.find(|l| *l == "[Desktop Entry]")?;
    let exec = lines.take_while(|l| !l.starts_with('[')).find_map(|l| {
        let (key, value) = l.split_once('=')?;
        (key.trim() == "Exec").then(|| value.trim())
    })?;
    // The file's own escapes come first.
    let mut value = String::new();
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match if c == '\\' { chars.next() } else { None } {
            None => value.push(c),
            Some('s') => value.push(' '),
            Some('\\') => value.push('\\'),
            Some(other) => value.extend(['\\', other]),
        }
    }
    let (mut parts, mut part, mut quoted) = (vec![], None::<String>, false);
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                part.get_or_insert_default();
            }
            '\\' if quoted => part.get_or_insert_default().push(chars.next()?),
            ' ' | '\t' if !quoted => parts.extend(part.take()),
            _ => part.get_or_insert_default().push(c),
        }
    }
    parts.extend(part);
    let mut out = vec![];
    for part in parts {
        match part.as_str() {
            "%u" | "%U" | "%f" | "%F" => out.push(link.to_string()),
            // The icon, name and place of the file, which no program needs.
            "%i" | "%c" | "%k" => {}
            _ => out.push(part.replace("%u", link).replace("%%", "%")),
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_timestamps_are_accepted() {
        assert_eq!(timestamp_in("osu://edit/00:12:034%20(5,6)").unwrap(), "00:12:034 (5,6)");
        assert_eq!(timestamp_in("OSU://edit/00:12:034%20%285%2C6%29%20-").unwrap(), "00:12:034 (5,6) -");
        for link in [
            "osu://b/123",
            "osu://edit/",
            "osu://edit/../../x",
            "osu://edit/hello",
            "https://edit/00:12:034",
            "osu://edit/00:12:034%",
            "osu://edit/00:12:034%zz",
            "osu://edit/00:12:034%0a--help",
            "\u{6b4c}\u{6b4c}\u{6b4c}\u{6b4c}",
        ] {
            assert_eq!(timestamp_in(link), None, "{link}");
        }
        assert_eq!(timestamp_in(&format!("osu://edit/00:12:034 {}", "1".repeat(LONGEST))), None);
    }

    #[test]
    fn the_last_editor_gets_the_links() {
        let path = std::env::temp_dir().join(format!("osu-links-{}.sock", std::process::id()));
        assert!(!send(&path, "00:12:034"), "nobody listens");
        let (woken, wait) = channel();
        let first = Listener::at(&path, move || woken.send(()).unwrap()).unwrap();
        assert!(send(&path, "00:12:034 (1)"));
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(first.next(), Timestamp::parse("00:12:034 (1)"));
        assert!(!send(&path, "rm -rf"));
        assert_eq!(first.next(), None);

        let second = Listener::at(&path, || {}).unwrap();
        assert!(!first.is_own() && second.is_own());
        drop(first);
        assert!(send(&path, "00:00:001"), "closing the first one does not stop the second");
        drop(second);
        assert!(!path.exists());
    }

    #[test]
    fn other_links_go_to_the_program_from_before() {
        let run = |exec: &str| {
            let file = format!("[Desktop Entry]\nName=x\nExec={exec}\n[Desktop Action a]\nExec=wrong\n");
            arguments(&file, "osu://b/1 2;$(x)")
        };
        let parts = |list: &[&str]| Some(list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let link = "osu://b/1 2;$(x)";
        assert_eq!(run("/bin/osu-wine --osuhandler %u"), parts(&["/bin/osu-wine", "--osuhandler", link]));
        assert_eq!(run("\"/a b/c\" --x=%u %i 5%%"), parts(&["/a b/c", &format!("--x={link}"), "5%"]));
        assert_eq!(run(""), None);
        // What is written for this program is read as the same path.
        for program in ["/usr/bin/editor", "/a b/$x`\"\\/100%"] {
            let expected = parts(&[program, ARGUMENT, link]);
            assert_eq!(arguments(&desktop_entry(program), link), expected);
        }
        assert!(desktop_entry("/usr/bin/editor").contains("\nExec=/usr/bin/editor --open-link %u\n"));
        assert!(is_id("a-b.desktop") && !is_id("../a.desktop") && !is_id(""));
    }
}
