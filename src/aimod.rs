//! Runs AiMod's checks a moment after each change, and shows what they found. What the checks
//! need from the disk is read by a thread.

use crate::layout::DIM;
use crate::settings::Settings;
use crate::ui::icons::Icon;
use egui::{Color32, RichText, Sense, Ui, pos2, vec2};
use osu_core::beatmap::Beatmap;
use osu_core::editor::aimod::{Check, Facts, Message, Tab, named_files};
use osu_core::editor::{Editor, find_file};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// How long nothing has to change before the map is checked again, in seconds.
const DELAY: f64 = 1.5;
const ROW: f32 = 20.0;

/// What the facts were read for. If it changes, they are read again.
#[derive(Clone, Debug, Default, PartialEq)]
struct Wanted {
    map: PathBuf,
    files: Vec<String>,
    song: Option<PathBuf>,
    background: Option<PathBuf>,
    song_length: Option<f64>,
    /// See `AiMod::look_again`.
    round: u64,
}

#[derive(Default)]
pub struct AiMod {
    messages: Vec<Message>,
    facts: Facts,
    wanted: Wanted,
    reading: Option<Receiver<Facts>>,
    /// The map and its revision that were last seen, and whether distances were checked.
    seen: Option<(PathBuf, u64, bool)>,
    /// When to check again.
    due: Option<f64>,
    round: u64,
    /// Only messages of this tab are shown.
    tab: Option<Tab>,
}

impl AiMod {
    /// The files may have changed, because something was saved or another window was used.
    pub fn look_again(&mut self) {
        self.round += 1;
        self.seen = None;
    }

    /// Call every frame. Does nothing unless the map changed.
    pub fn follow(&mut self, editor: Option<&Editor>, settings: &Settings, ctx: &egui::Context) {
        let Some(editor) = editor else {
            (self.messages, self.seen, self.due) = (vec![], None, None);
            return;
        };
        let now = ctx.input(|i| i.time);
        let (revision, spacing) = (editor.revision(), settings.check_spacing);
        let is_seen = |s: &(PathBuf, u64, bool)| s.0 == editor.path() && s.1 == revision && s.2 == spacing;
        if !self.seen.as_ref().is_some_and(is_seen) {
            let same_map = self.seen.as_ref().is_some_and(|s| s.0 == editor.path() && s.2 == spacing);
            if self.wanted.map != editor.path() {
                self.messages.clear();
            }
            self.seen = Some((editor.path().into(), revision, spacing));
            let delay = if same_map { DELAY } else { 0.0 };
            self.due = Some(now + delay);
            if delay > 0.0 {
                ctx.request_repaint_after_secs(delay as f32);
            }
        }
        let mut check = false;
        if self.due.is_some_and(|due| now >= due - 0.001) {
            self.due = None;
            check = true;
            self.read_facts(editor, ctx);
        }
        if let Some(reading) = &self.reading {
            match reading.try_recv() {
                Err(TryRecvError::Empty) => check = false,
                Ok(facts) => {
                    (self.facts, self.reading, check) = (facts, None, true);
                    ctx.request_repaint();
                }
                Err(TryRecvError::Disconnected) => (self.reading, check) = (None, true),
            }
        }
        if check {
            self.messages = editor.check(&self.facts, spacing);
            // The panels were already drawn in this frame.
            ctx.request_repaint();
        }
    }

    fn read_facts(&mut self, editor: &Editor, ctx: &egui::Context) {
        let wanted = Wanted {
            map: editor.path().into(),
            files: named_files(editor.map()),
            song: editor.song_path(),
            background: editor.background_path(),
            song_length: editor.song_length,
            round: self.round,
        };
        if wanted == self.wanted {
            return;
        }
        self.wanted = wanted.clone();
        let (sender, receiver) = channel();
        // Replaces one that is still running, whose result nobody needs any more.
        self.reading = Some(receiver);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if sender.send(read(&wanted)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn shown<'a>(&'a self, settings: &'a Settings) -> impl Iterator<Item = &'a Message> {
        self.messages.iter().filter(|m| !settings.hidden_checks.iter().any(|h| h == m.check.id()))
    }

    /// How many messages there are, and whether one of them is an error.
    pub fn count(&self, settings: &Settings) -> (usize, bool) {
        self.shown(settings).fold((0, false), |(n, error), m| (n + 1, error || m.check.is_error()))
    }

    /// Shows the messages. Returns the one that was clicked.
    pub fn show(&mut self, ui: &mut Ui, settings: &mut Settings) -> Result<Option<Message>, String> {
        let mut clicked = None;
        let mut changed = false;
        ui.horizontal(|ui| {
            let count = |tab: Option<Tab>| {
                self.shown(settings).filter(|m| tab.is_none_or(|t| m.check.tab() == t)).count()
            };
            let mut chosen = self.tab;
            for tab in std::iter::once(None).chain(Tab::ALL.map(Some)) {
                let name = format!("{} {}", tab.map_or("All", Tab::name), count(tab));
                ui.selectable_value(&mut chosen, tab, name);
            }
            self.tab = chosen;
            ui.separator();
            let spacing = ui.checkbox(&mut settings.check_spacing, "Check distance snap");
            changed |= spacing.on_hover_text("Only useful for maps made with one spacing").changed();
            let hidden = settings.hidden_checks.len();
            if hidden > 0 {
                let name =
                    if hidden == 1 { "1 kind hidden".into() } else { format!("{hidden} kinds hidden") };
                ui.menu_button(name, |ui| {
                    ui.weak("Click one to show it again.");
                    let known =
                        Check::ALL.iter().filter(|c| settings.hidden_checks.iter().any(|h| h == c.id()));
                    let again = known.copied().filter(|c| ui.button(c.about()).clicked()).last();
                    if ui.button("Show all").clicked() {
                        settings.hidden_checks.clear();
                        changed = true;
                    }
                    if let Some(check) = again {
                        settings.hidden_checks.retain(|h| h != check.id());
                        changed = true;
                    }
                });
            }
        });
        let tab = self.tab;
        let shown: Vec<&Message> =
            self.shown(settings).filter(|m| tab.is_none_or(|t| m.check.tab() == t)).collect();
        if shown.is_empty() {
            ui.weak(if self.reading.is_some() || self.due.is_some() {
                "Checking…"
            } else {
                "Nothing found."
            });
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut hide = None;
        let area = egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("aimod");
        area.show_rows(ui, ROW, shown.len(), |ui, rows| {
            for message in &shown[rows] {
                let response = show_message(ui, message);
                if response.clicked() {
                    clicked = Some((*message).clone());
                }
                response.context_menu(|ui| {
                    ui.weak(message.check.about());
                    if ui.button("Hide this kind of message").clicked() {
                        hide = Some(message.check);
                        ui.close();
                    }
                });
            }
        });
        if let Some(check) = hide {
            settings.hidden_checks.push(check.id().into());
            changed = true;
        }
        if changed {
            settings.save_or_explain()?;
        }
        Ok(clicked)
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.reading.is_some() || self.due.is_some() || self.seen.is_none()
    }

    #[cfg(test)]
    pub fn found(&self) -> Vec<Check> {
        self.messages.iter().map(|m| m.check).collect()
    }
}

fn show_message(ui: &mut Ui, message: &Message) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    // No clip area of its own: each one is sent to the graphics chip separately.
    let painter = ui.painter().clone();
    if response.hovered() {
        painter.rect_filled(rect, 0.0, Color32::from_gray(0x26));
    }
    let (icon, colour) = if message.check.is_error() {
        (Icon::Error, ui.visuals().error_fg_color)
    } else {
        (Icon::Warning, ui.visuals().warn_fg_color)
    };
    icon.paint(&painter, pos2(rect.left() + 10.0, rect.center().y), colour);
    let mut x = rect.left() + 24.0;
    let link = if message.time.is_some() { ui.visuals().hyperlink_color } else { DIM };
    let strong = ui.visuals().text_color();
    for (text, colour, width) in [(&message.place, link, 170.0), (&message.text, strong, f32::INFINITY)] {
        let font = egui::FontId::proportional(13.0);
        let mut job = egui::text::LayoutJob::simple_singleline(text.clone(), font, colour);
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - x).clamp(1.0, width));
        let galley = painter.layout_job(job);
        let next = x + galley.size().x.max(110.0) + 10.0;
        painter.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, colour);
        x = next;
    }
    if message.time.is_some() { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}

/// The button that opens the panel, with the number of messages.
pub fn button_text((count, error): (usize, bool), ui: &Ui) -> RichText {
    let text = RichText::new(if count > 0 { format!("AiMod {count}") } else { "AiMod".into() });
    if error { text.color(ui.visuals().error_fg_color) } else { text }
}

fn read(wanted: &Wanted) -> Facts {
    let Some(folder) = wanted.map.parent() else { return Facts::default() };
    let missing = wanted.files.iter().filter(|name| find_file(folder, name).is_none()).cloned().collect();
    let size =
        |path: &Path| image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok();
    let files = crate::export::files(folder).unwrap_or_default();
    let is_other = |p: &&PathBuf| {
        p.parent() == Some(folder)
            && **p != wanted.map
            && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("osu"))
    };
    let others = files.iter().map(|f| &f.1).filter(is_other);
    Facts {
        missing,
        background_size: wanted.background.as_deref().and_then(size),
        bitrate: wanted.song.as_deref().zip(wanted.song_length).and_then(|(song, ms)| bitrate(song, ms)),
        song_length: wanted.song_length,
        others: others.filter_map(|p| Beatmap::parse(&std::fs::read(p).ok()?).ok()).collect(),
        folder_size: files.iter().filter_map(|f| std::fs::metadata(&f.1).ok()).map(|m| m.len()).sum(),
    }
}

/// The average bitrate of an MP3 in kbps, from the size of its sound.
fn bitrate(song: &Path, length: f64) -> Option<f64> {
    use std::io::Read;
    if !song.extension()?.eq_ignore_ascii_case("mp3") || length < 1000.0 {
        return None;
    }
    let mut file = std::fs::File::open(song).ok()?;
    let mut size = file.metadata().ok()?.len();
    let mut head = [0; 10];
    // Names and cover images come first. Their size has 7 bits in each byte.
    if file.read_exact(&mut head).is_ok() && head.starts_with(b"ID3") {
        let tags = head[6..].iter().fold(0, |n, &b| n << 7 | u64::from(b & 127));
        size = size.saturating_sub(tags + 10);
    }
    Some(size as f64 * 8.0 / length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_checks_need_from_the_folder() {
        let folder = std::env::temp_dir().join(format!("osu-aimod-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.osu"), "osu file format v14\n").unwrap();
        std::fs::write(folder.join("b.osu"), "osu file format v14\n[Metadata]\nVersion:B\n").unwrap();
        // 20,000 bytes of sound in a second, after 130 bytes of tags.
        let song = [b"ID3\x03\0\0\0\0\x01\x02", &vec![0; 20_130][..]].concat();
        std::fs::write(folder.join("Song.mp3"), &song).unwrap();
        image::RgbImage::new(30, 20).save(folder.join("bg.png")).unwrap();
        let facts = read(&Wanted {
            map: folder.join("a.osu"),
            files: vec!["song.mp3".into(), "gone.wav".into()],
            song: Some(folder.join("Song.mp3")),
            background: Some(folder.join("bg.png")),
            song_length: Some(1000.0),
            round: 0,
        });
        assert_eq!(facts.missing, ["gone.wav"]);
        assert_eq!(facts.background_size, Some((30, 20)));
        assert!((facts.bitrate.unwrap() - 160.0).abs() < 0.1, "{:?}", facts.bitrate);
        assert_eq!(facts.others.len(), 1);
        assert!(facts.folder_size > song.len() as u64);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
