//! Tabs for files that are no maps: images, sound and text. They are only shown.

use super::new_map_dialog::is_song;
use super::open_dialog::is_image;
use super::syntax::{self, Section};
use crate::layout::{ACCENT, DIM, SUNKEN, TEXT};
use crate::rendering::background::Background;
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use osu_audio::waveform::{self, Waveform};
use osu_audio::{Player, Volume};
use osu_core::editor::timestamp;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::SystemTime;

/// Text files that are larger are not opened. The largest storyboards have about 20 MB.
const MAX_TEXT: u64 = 64 << 20;

pub enum FileView {
    Image(ImageView),
    Text(TextView),
    Audio(Box<AudioView>),
}

pub fn is_map(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("osu"))
}

impl FileView {
    pub fn open(path: &Path) -> Result<Self, String> {
        Ok(if is_image(path) {
            Self::Image(ImageView { file: path.into(), ..ImageView::default() })
        } else if is_song(path) {
            Self::Audio(Box::new(AudioView::new(path)))
        } else {
            Self::Text(TextView::open(path)?)
        })
    }

    pub fn show(&mut self, ui: &mut Ui, volume: Volume) {
        match self {
            Self::Image(view) => view.show(ui),
            Self::Text(view) => view.show(ui),
            Self::Audio(view) => view.show(ui, volume),
        }
    }

    /// Frees what is quickly read again.
    pub fn hide(&mut self) {
        match self {
            Self::Image(view) => view.image = Background::default(),
            Self::Text(_) => {}
            Self::Audio(view) => view.stop(),
        }
    }

    /// Position in milliseconds.
    pub fn time(&self) -> f64 {
        if let Self::Audio(view) = self { view.time } else { 0.0 }
    }

    pub fn audio(&mut self) -> Option<&mut AudioView> {
        if let Self::Audio(view) = self { Some(view) } else { None }
    }
}

fn note(ui: &Ui, area: Rect, text: &str) {
    ui.painter().text(area.center(), Align2::CENTER_CENTER, text, FontId::proportional(15.0), Color32::GRAY);
}

// --- Images ---

#[derive(Default)]
pub struct ImageView {
    file: PathBuf,
    image: Background,
    error: Option<String>,
}

impl ImageView {
    fn show(&mut self, ui: &mut Ui) {
        if let Err(e) = self.image.update(ui.ctx(), Some(&self.file)) {
            self.error = Some(e);
        }
        let area = ui.available_rect_before_wrap();
        if let Some(e) = &self.error {
            note(ui, area, &format!("The image cannot be shown: {e}"));
        }
        let Some((texture, (width, height))) = self.image.image() else { return };
        let bottom = area.bottom() - 28.0;
        let room = area.with_max_y(bottom).shrink(12.0);
        // Never larger than its own pixels.
        let size = vec2(width as f32, height as f32) / ui.ctx().pixels_per_point();
        let scale = (room.width() / size.x).min(room.height() / size.y).clamp(0.001, 1.0);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let shown = Rect::from_center_size(room.center(), size * scale);
        ui.painter().image(texture, shown, whole, Color32::WHITE);
        let text = format!("{width} x {height} pixels, shown at {:.0}%", scale * 100.0);
        let font = FontId::proportional(12.5);
        ui.painter().text(pos2(area.center().x, bottom + 12.0), Align2::CENTER_CENTER, text, font, DIM);
    }
}

// --- Text ---

pub struct TextView {
    file: PathBuf,
    modified: Option<SystemTime>,
    text: String,
    lines: Vec<Range<usize>>,
    /// Characters in the longest line.
    longest: usize,
    /// The lines at which sections start, if this kind of file is coloured.
    sections: Option<Vec<(usize, Section)>>,
}

impl TextView {
    pub fn open(path: &Path) -> Result<Self, String> {
        let explain = |e: std::io::Error| format!("This file cannot be read: {e}");
        let about = std::fs::metadata(path).map_err(explain)?;
        if !about.is_file() {
            return Err("This is no file.".into());
        }
        if about.len() > MAX_TEXT {
            return Err("This file is too large to be shown as text.".into());
        }
        let bytes = std::fs::read(path).map_err(explain)?;
        if bytes.iter().take(8000).any(|&b| b == 0) {
            return Err("This kind of file cannot be shown.".into());
        }
        let text = String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into());
        let (mut lines, mut start) = (vec![], 0);
        for line in text.split_inclusive('\n') {
            lines.push(start..start + line.trim_end_matches(['\n', '\r']).len());
            start += line.len();
        }
        let longest = lines.iter().map(|l| text[l.clone()].chars().count()).max().unwrap_or(0);
        let extension = path.extension().unwrap_or_default();
        let is_coloured = ["osu", "osb"].iter().any(|e| extension.eq_ignore_ascii_case(e));
        let sections = is_coloured.then(|| {
            let starts = lines.iter().map(|l| Section::starting(&text[l.clone()]));
            starts.enumerate().filter_map(|(i, s)| Some((i, s?))).collect()
        });
        Ok(Self { file: path.into(), modified: about.modified().ok(), text, lines, longest, sections })
    }

    /// Reads the file again if it changed. If that fails, the old text stays.
    pub fn refresh(&mut self) {
        let modified = std::fs::metadata(&self.file).and_then(|m| m.modified()).ok();
        if modified.is_some()
            && modified != self.modified
            && let Ok(new) = Self::open(&self.file)
        {
            *self = new;
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let font = FontId::monospace(13.0);
        let (row, letter) = ui.fonts_mut(|f| (f.row_height(&font).ceil(), f.glyph_width(&font, '0')));
        let digits = self.lines.len().max(1).to_string().len();
        ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
        let area = egui::ScrollArea::both().auto_shrink([false, false]).id_salt("text");
        area.show_rows(ui, row, self.lines.len(), |ui, rows| {
            // As wide as the longest line, so that the width does not depend on what is in view.
            ui.set_min_width((self.longest + digits + 4) as f32 * letter);
            for i in rows {
                ui.horizontal(|ui| {
                    ui.set_min_height(row);
                    let number = egui::RichText::new(format!(" {:>digits$}", i + 1)).font(font.clone());
                    ui.add(egui::Label::new(number.color(DIM)).selectable(false));
                    ui.add(egui::Label::new(self.job(i, &font)).extend());
                });
            }
        });
    }

    /// A line with its colours.
    fn job(&self, i: usize, font: &FontId) -> egui::text::LayoutJob {
        let line = &self.text[self.lines[i].clone()];
        let format = |colour| egui::TextFormat::simple(font.clone(), colour);
        let Some(sections) = &self.sections else {
            return egui::text::LayoutJob::single_section(line.into(), format(TEXT));
        };
        let before = sections.partition_point(|s| s.0 <= i);
        let section = before.checked_sub(1).map_or(Section::Start, |s| sections[s].1);
        let mut job = egui::text::LayoutJob::default();
        for (range, colour) in syntax::colours(section, line) {
            job.append(&line[range], 0.0, format(colour));
        }
        job
    }

    #[cfg(test)]
    pub fn line(&self, i: usize) -> &str {
        &self.text[self.lines[i].clone()]
    }
}

// --- Audio ---

pub struct AudioView {
    file: PathBuf,
    player: Option<Player>,
    pub time: f64,
    wave: Option<Result<Waveform, String>>,
    reading: Option<Receiver<Result<Waveform, String>>>,
    cancelled: Arc<AtomicBool>,
    error: Option<String>,
}

impl Drop for AudioView {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl AudioView {
    fn new(path: &Path) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        Self { file: path.into(), player: None, time: 0.0, wave: None, reading: None, cancelled, error: None }
    }

    fn length(&self) -> f64 {
        let decoded = self.wave.as_ref().and_then(|w| w.as_ref().ok()).map(|w| w.length);
        decoded.or_else(|| self.player.as_ref().and_then(Player::length)).unwrap_or(0.0)
    }

    pub fn is_playing(&self) -> bool {
        self.player.as_ref().is_some_and(Player::is_playing)
    }

    /// Stops the sound and closes the file.
    fn stop(&mut self) {
        if let Some(player) = self.player.take()
            && player.is_playing()
        {
            self.time = player.position();
        }
    }

    pub fn seek(&mut self, time: f64) {
        self.time = time.clamp(0.0, self.length().max(0.0));
        if self.is_playing() {
            self.play();
        }
    }

    pub fn toggle(&mut self) {
        if self.is_playing() {
            if let Some(player) = &mut self.player {
                self.time = player.position();
                player.pause();
            }
        } else {
            self.play();
        }
    }

    fn play(&mut self) {
        if self.length() > 0.0 && self.time >= self.length() - 1.0 {
            self.time = 0.0;
        }
        if let Some(player) = &mut self.player
            && let Err(e) = player.play(self.time, 1.0)
        {
            player.pause();
            self.error = Some(format!("Cannot play sound: {e}"));
        }
    }

    /// Reads the waveform once. It is kept while the tab is open.
    fn follow(&mut self, ctx: &egui::Context) {
        if self.wave.is_none() && self.reading.is_none() {
            let (sender, receiver) = channel();
            self.reading = Some(receiver);
            let (file, cancelled, ctx) = (self.file.clone(), self.cancelled.clone(), ctx.clone());
            std::thread::spawn(move || {
                if sender.send(waveform::read(&file, &cancelled)).is_ok() {
                    ctx.request_repaint();
                }
            });
        }
        let result = self.reading.as_ref().map(|r| r.try_recv());
        match result {
            Some(Ok(wave)) => (self.wave, self.reading) = (Some(wave), None),
            Some(Err(TryRecvError::Disconnected)) => {
                (self.wave, self.reading) = (Some(Err("it is damaged".into())), None);
            }
            _ => {}
        }
        if let Some(player) = self.player.as_mut().filter(|p| p.is_playing()) {
            self.time = player.position();
            if let Some(e) = player.take_error() {
                self.error = Some(format!("Playback stopped: {e}"));
                player.pause();
            } else if player.has_ended() {
                player.pause();
            } else {
                ctx.request_repaint();
            }
        }
    }

    fn show(&mut self, ui: &mut Ui, volume: Volume) {
        if self.player.is_none() && self.error.is_none() {
            match Player::open(&self.file) {
                Ok(player) => self.player = Some(player),
                Err(e) => self.error = Some(format!("This file cannot be played: {e}")),
            }
        }
        if let Some(player) = &mut self.player {
            player.set_volume(volume);
        }
        self.follow(ui.ctx());
        let area = ui.available_rect_before_wrap();
        let height = (area.height() - 100.0).clamp(40.0, 220.0);
        let wave = Rect::from_center_size(area.center() - vec2(0.0, 20.0), vec2(area.width() - 32.0, height));
        let response = ui.interact(wave, ui.scope_id().with("wave"), Sense::click_and_drag());
        let length = self.length();
        if (response.clicked() || response.dragged())
            && let Some(at) = response.interact_pointer_pos()
        {
            self.seek(f64::from((at.x - wave.left()) / wave.width()) * length);
        }
        let painter = ui.painter_at(wave);
        painter.rect_filled(wave, 0.0, SUNKEN);
        match &self.wave {
            Some(Ok(w)) => paint_wave(&painter, wave, w, self.time),
            Some(Err(e)) => note(ui, wave, &format!("The waveform cannot be shown: {e}")),
            None => note(ui, wave, "Reading the waveform…"),
        }
        let x = wave.left() + (self.time / length.max(1.0)) as f32 * wave.width();
        painter.vline(x, wave.y_range(), Stroke::new(2.0, Color32::WHITE));

        let below = Rect::from_min_size(wave.left_bottom() + vec2(0.0, 12.0), vec2(wave.width(), 26.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(below), |ui| {
            ui.horizontal(|ui| {
                let name = if self.is_playing() { "Pause" } else { "Play" };
                let button = egui::Button::new(name).min_size(vec2(60.0, 0.0));
                if ui.add_enabled(self.player.is_some(), button).on_hover_text("Space or C").clicked() {
                    self.toggle();
                }
                let text = format!("{} / {}", timestamp(self.time), timestamp(length));
                ui.label(egui::RichText::new(text).monospace());
                if let Some(e) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
        });
    }

    #[cfg(test)]
    pub fn has_wave(&self) -> bool {
        self.wave.is_some()
    }
}

/// Draws one line for each point of the width, whatever the length of the file.
fn paint_wave(painter: &egui::Painter, area: Rect, wave: &Waveform, time: f64) {
    let columns = area.width().max(1.0) as usize;
    let played = (time / wave.length.max(1.0) * columns as f64) as usize;
    let mut mesh = egui::Mesh::default();
    for column in 0..columns {
        let part = |c: usize| c * wave.parts.len() / columns;
        let (from, to) = (part(column), part(column + 1).max(part(column) + 1).min(wave.parts.len()));
        let (low, high) = wave.parts[from.min(to - 1)..to]
            .iter()
            .fold((0.0_f32, 0.0_f32), |a, b| (a.0.min(b.0), a.1.max(b.1)));
        let y = |v: f32| area.center().y - v.clamp(-1.0, 1.0) * area.height() / 2.0;
        let x = area.left() + column as f32;
        let line = Rect::from_min_max(pos2(x, y(high) - 0.5), pos2(x + 1.0, y(low) + 0.5));
        mesh.add_colored_rect(line, if column < played { ACCENT } else { Color32::from_gray(110) });
    }
    painter.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_split_into_lines_and_other_data_is_refused() {
        let file = std::env::temp_dir().join(format!("osu-text-{}.txt", std::process::id()));
        std::fs::write(&file, "a\r\n\u{6b4c}bc\n\nlast").unwrap();
        let mut view = TextView::open(&file).unwrap();
        assert_eq!(view.lines.len(), 4);
        assert_eq!((view.line(0), view.line(1), view.line(2), view.line(3)), ("a", "\u{6b4c}bc", "", "last"));
        assert_eq!(view.longest, 4);
        std::fs::write(&file, b"\x00\x01").unwrap();
        assert!(TextView::open(&file).is_err());
        view.refresh();
        assert_eq!(view.line(0), "a");
        std::fs::write(&file, b"caf\xe9").unwrap();
        assert_eq!(TextView::open(&file).unwrap().line(0), "caf\u{fffd}");
        std::fs::remove_file(&file).unwrap();
        assert!(TextView::open(&std::env::temp_dir()).is_err());
    }
}
