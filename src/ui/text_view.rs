//! Tabs for text files, which can be edited here.

use super::syntax::{self, Section};
use crate::layout::{self, Colours};
use egui::text::LayoutJob;
use egui::{FontId, Galley, TextFormat, Ui, vec2};
use osu_core::editor::{SaveError, write_safely};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

/// Text files that are larger are not opened. The largest storyboards have about 20 MB.
const MAX_TEXT: u64 = 64 << 20;
/// Larger ones are only shown, because typing in them would be slow. The largest maps have
/// about 0.5 MB.
const MAX_EDITED: usize = 2 << 20;
/// About how much memory the steps for undo of one text may use.
const MAX_UNDO: usize = 32 << 20;

pub struct TextView {
    id: egui::Id,
    file: PathBuf,
    modified: Option<SystemTime>,
    /// With `\n` at the ends of lines, if it can be edited.
    text: String,
    is_coloured: bool,
    content: Content,
    /// The user chose to lose the changes, in a question that is not finished yet.
    pub abandoned: bool,
}

enum Content {
    Edited(Edited),
    Shown(Shown),
}

/// Text that can be edited.
struct Edited {
    /// The text as it is in the file.
    saved: String,
    is_dirty: bool,
    has_mark: bool,
    is_windows: bool,
    lines: usize,
    /// Whether it was not shown yet.
    is_new: bool,
    layout: Lines,
}

/// Text that is only shown, of which only the lines in view are looked at.
struct Shown {
    why: &'static str,
    lines: Vec<Range<usize>>,
    /// Characters in the longest line.
    longest: usize,
    /// The lines at which sections start, if this kind of file is coloured.
    sections: Vec<(usize, Section)>,
}

/// Marks the text as UTF-8 at its start, as some programs do.
const MARK: char = '\u{feff}';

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
        let extension = path.extension().unwrap_or_default();
        let is_coloured = ["osu", "osb"].iter().any(|e| extension.eq_ignore_ascii_case(e));
        let (text, content) = match String::from_utf8(bytes) {
            Ok(text) if text.len() <= MAX_EDITED => {
                let (text, edited) = Edited::new(&text);
                (text, Content::Edited(edited))
            }
            Ok(text) => {
                let shown = Shown::new(&text, "It is too large to be edited here.");
                (text, Content::Shown(shown))
            }
            Err(e) => {
                let text = String::from_utf8_lossy(e.as_bytes()).into_owned();
                // Saving would change what cannot be read.
                let shown = Shown::new(&text, "It is not UTF-8, so it cannot be edited here.");
                (text, Content::Shown(shown))
            }
        };
        static LAST: AtomicU64 = AtomicU64::new(0);
        let id = egui::Id::unique(("text view", LAST.fetch_add(1, Ordering::Relaxed)));
        let (file, modified) = (path.into(), about.modified().ok());
        Ok(Self { id, file, modified, text, is_coloured, content, abandoned: false })
    }

    pub fn path(&self) -> &Path {
        &self.file
    }

    /// Follows a file that got another name.
    pub fn set_path(&mut self, path: &Path) {
        self.file = path.into();
    }

    pub fn is_dirty(&self) -> bool {
        matches!(&self.content, Content::Edited(e) if e.is_dirty)
    }

    /// Whether keys are typed into the text.
    pub fn has_focus(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.has_focus(self.id))
    }

    /// Frees what egui keeps about it, such as the steps for undo.
    pub fn forget(&self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(self.id));
    }

    /// Reads the file again if it changed. If that fails, or there are changes, the text stays.
    pub fn refresh(&mut self) {
        let modified = modified(&self.file);
        if modified.is_some()
            && modified != self.modified
            && !self.is_dirty()
            && let Ok(new) = Self::open(&self.file)
        {
            *self = Self { id: self.id, ..new };
        }
    }

    /// Returns `false` if the text cannot be edited.
    pub fn save(&mut self, overwrite_outside_changes: bool) -> Result<bool, SaveError> {
        let Content::Edited(edited) = &mut self.content else { return Ok(false) };
        if !overwrite_outside_changes && modified(&self.file) != self.modified {
            return Err(SaveError::ChangedOnDisk);
        }
        write_safely(&self.file, edited.bytes(&self.text).as_bytes())?;
        self.modified = modified(&self.file);
        edited.saved.clone_from(&self.text);
        (edited.is_dirty, self.abandoned) = (false, false);
        Ok(true)
    }

    pub fn show(&mut self, ui: &mut Ui) {
        match &mut self.content {
            Content::Edited(edited) => {
                if edited.show(ui, self.id, &mut self.text, self.is_coloured) {
                    self.abandoned = false;
                }
            }
            Content::Shown(shown) => shown.show(ui, &self.text, self.is_coloured),
        }
    }

    #[cfg(test)]
    pub fn line(&self, i: usize) -> &str {
        self.text.lines().nth(i).unwrap()
    }

    #[cfg(test)]
    pub fn id(&self) -> egui::Id {
        self.id
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn font() -> FontId {
    FontId::monospace(13.0)
}

/// The height of a line and the width of a character.
fn sizes(ui: &Ui) -> (f32, f32) {
    let font = font();
    ui.fonts_mut(|f| (f.row_height(&font), f.glyph_width(&font, '0')))
}

fn append(theme: &Colours, job: &mut LayoutJob, section: Section, line: &str, is_coloured: bool) {
    if !is_coloured {
        job.append(line, 0.0, TextFormat::simple(font(), theme.text));
        return;
    }
    for (range, colour) in syntax::colours(theme, section, line) {
        job.append(&line[range], 0.0, TextFormat::simple(font(), colour));
    }
}

/// The lines of a text, laid out one by one. egui would do all of them again after each change,
/// which takes too long for large maps.
#[derive(Default)]
struct Lines {
    text: String,
    lines: Vec<Line>,
    joined: Option<Arc<Galley>>,
    /// egui makes this one again when it drops all images of letters. Then all lines are invalid.
    probe: Option<Arc<Galley>>,
}

struct Line {
    galley: Arc<Galley>,
    section: Section,
    /// The section for which it has colours. Lines only get them once they are in view.
    coloured: Option<Section>,
}

impl Lines {
    /// Lays out what changed in the text.
    fn follow(&mut self, ui: &Ui, text: &str) {
        // Another theme has another text colour, so it gives another probe too.
        let theme = layout::colours(ui.ctx());
        let probe = ui.fonts_mut(|f| f.layout_no_wrap("probe".into(), font(), theme.text));
        if self.probe.as_ref().is_none_or(|p| !Arc::ptr_eq(p, &probe)) {
            *self = Self { probe: Some(probe), ..Self::default() };
        } else if self.joined.is_some() && self.text == text {
            return;
        }
        let old: Vec<&str> = if self.lines.is_empty() { vec![] } else { self.text.split('\n').collect() };
        let new: Vec<&str> = text.split('\n').collect();
        let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let ends = old[start..].iter().rev().zip(new[start..].iter().rev());
        let end = ends.take_while(|(a, b)| a == b).count();
        let changed = new[start..new.len() - end].iter().map(|line| {
            let job = LayoutJob::single_section((*line).into(), TextFormat::simple(font(), theme.text));
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            Line { galley, section: Section::Start, coloured: None }
        });
        self.lines.splice(start..old.len() - end, changed);
        let mut section = Section::Start;
        for (line, text) in self.lines.iter_mut().zip(&new) {
            section = Section::starting(text).unwrap_or(section);
            line.section = section;
        }
        self.text = text.into();
        self.joined = None;
    }

    /// The whole text, with colours for these lines.
    fn galley(&mut self, ui: &Ui, in_view: Range<usize>) -> Arc<Galley> {
        let theme = layout::colours(ui.ctx());
        let texts = self.text.split('\n');
        for (line, text) in self.lines.iter_mut().zip(texts).skip(in_view.start).take(in_view.len()) {
            if line.coloured != Some(line.section) {
                let mut job = LayoutJob::default();
                append(theme, &mut job, line.section, text, true);
                line.galley = ui.fonts_mut(|f| f.layout_job(job));
                line.coloured = Some(line.section);
                self.joined = None;
            }
        }
        let join = || {
            let format = TextFormat::simple(font(), theme.text);
            let job = Arc::new(LayoutJob::single_section(self.text.clone(), format));
            let lines: Vec<_> = self.lines.iter().map(|l| l.galley.clone()).collect();
            Arc::new(Galley::concat(job, &lines, ui.ctx().pixels_per_point()))
        };
        self.joined.get_or_insert_with(join).clone()
    }
}

impl Edited {
    /// Also returns the text without what the text field could not show.
    fn new(text: &str) -> (String, Self) {
        let has_mark = text.starts_with(MARK);
        let text = text.trim_start_matches(MARK);
        // Rarely both are used, and then the more frequent one wins.
        let windows = text.matches("\r\n").count();
        let is_windows = windows * 2 > text.matches('\n').count();
        let text = text.replace("\r\n", "\n");
        let lines = text.matches('\n').count() + 1;
        let saved = text.clone();
        (
            text,
            Self {
                saved,
                is_dirty: false,
                has_mark,
                is_windows,
                lines,
                is_new: true,
                layout: Lines::default(),
            },
        )
    }

    /// What the file gets.
    fn bytes(&self, text: &str) -> String {
        // Pasted text can have the ends of Windows.
        let text = text.replace("\r\n", "\n");
        let text = if self.is_windows { text.replace('\n', "\r\n") } else { text };
        if self.has_mark { format!("{MARK}{text}") } else { text }
    }

    /// Returns whether the text was changed.
    fn show(&mut self, ui: &mut Ui, id: egui::Id, text: &mut String, is_coloured: bool) -> bool {
        if std::mem::take(&mut self.is_new) {
            // Each step is a copy of the whole text. This also forgets the steps from before the
            // file was read again.
            let max_undos = (MAX_UNDO / text.len().max(1)).clamp(10, 100);
            let settings = egui::util::undoer::Settings { max_undos, ..Default::default() };
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state.set_undoer(egui::util::undoer::Undoer::with_settings(settings));
            state.store(ui.ctx(), id);
        }
        let (row, letter) = sizes(ui);
        let digits = self.lines.to_string().len();
        let whole = ui.available_rect_before_wrap();
        // The numbers are beside the part that scrolls, so that they stay in view.
        let (numbers, room) = whole.split_left_right_at_x(whole.left() + (digits + 3) as f32 * letter);
        let layout = &mut self.layout;
        let output = ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
            let area = egui::ScrollArea::both().auto_shrink([false, false]).id_salt(id);
            let shown = area.show_viewport(ui, |ui, view| {
                // A few more, because the view moves along with the text cursor.
                let first = (view.top() / row - 5.0).max(0.0) as usize;
                let in_view = first..first + (view.height() / row) as usize + 10;
                let in_view = if is_coloured { in_view } else { 0..0 };
                let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _: f32| {
                    layout.follow(ui, text.as_str());
                    layout.galley(ui, in_view.clone())
                };
                egui::TextEdit::multiline(text)
                    .id(id)
                    .font(font())
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY)
                    // A click below the text goes to its end.
                    .desired_rows((room.height() / row) as usize)
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(ui)
            });
            shown.inner
        });
        let output = output.inner;
        let painter = ui.painter_at(numbers);
        let y = |r: &egui::epaint::text::PlacedRow| output.galley_pos.y + r.pos.y;
        let first = output.galley.rows.partition_point(|r| y(r) + row < numbers.top());
        let in_view = output.galley.rows.iter().enumerate().skip(first);
        for (i, r) in in_view.take_while(|(_, r)| y(r) < numbers.bottom()) {
            let at = egui::pos2(numbers.right() - 1.5 * letter, y(r));
            painter.text(at, egui::Align2::RIGHT_TOP, i + 1, font(), layout::colours(ui.ctx()).dim);
        }
        let changed = output.response.changed();
        if changed {
            self.is_dirty = *text != self.saved;
            self.lines = text.matches('\n').count() + 1;
        }
        changed
    }
}

impl Shown {
    fn new(text: &str, why: &'static str) -> Self {
        let (mut lines, mut start) = (vec![], 0);
        for line in text.split_inclusive('\n') {
            lines.push(start..start + line.trim_end_matches(['\n', '\r']).len());
            start += line.len();
        }
        let longest = lines.iter().map(|l| text[l.clone()].chars().count()).max().unwrap_or(0);
        let starts = lines.iter().map(|l| Section::starting(&text[l.clone()]));
        let sections = starts.enumerate().filter_map(|(i, s)| Some((i, s?))).collect();
        Self { why, lines, longest, sections }
    }

    fn show(&self, ui: &mut Ui, text: &str, is_coloured: bool) {
        ui.weak(format!("This file can only be read. {}", self.why));
        let (row, letter) = sizes(ui);
        let row = row.ceil();
        let digits = self.lines.len().max(1).to_string().len();
        ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
        let area = egui::ScrollArea::both().auto_shrink([false, false]).id_salt("text");
        area.show_rows(ui, row, self.lines.len(), |ui, rows| {
            // As wide as the longest line, so that the width does not depend on what is in view.
            ui.set_min_width((self.longest + digits + 4) as f32 * letter);
            for i in rows {
                ui.horizontal(|ui| {
                    ui.set_min_height(row);
                    let theme = layout::colours(ui.ctx());
                    let number = egui::RichText::new(format!(" {:>digits$}", i + 1)).font(font());
                    ui.add(egui::Label::new(number.color(theme.dim)).selectable(false));
                    let before = self.sections.partition_point(|s| s.0 <= i);
                    let section = before.checked_sub(1).map_or(Section::Start, |s| self.sections[s].1);
                    let mut job = LayoutJob::default();
                    append(theme, &mut job, section, &text[self.lines[i].clone()], is_coloured);
                    ui.add(egui::Label::new(job).extend());
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_and_other_data_is_refused() {
        let file = std::env::temp_dir().join(format!("osu-text-{}.txt", std::process::id()));
        std::fs::write(&file, "a\r\n\u{6b4c}bc\n\nlast").unwrap();
        let mut view = TextView::open(&file).unwrap();
        assert_eq!((view.line(0), view.line(1), view.line(2), view.line(3)), ("a", "\u{6b4c}bc", "", "last"));
        std::fs::write(&file, b"\x00\x01").unwrap();
        assert!(TextView::open(&file).is_err());
        view.refresh();
        assert_eq!(view.line(0), "a");
        std::fs::write(&file, b"caf\xe9\n\nx").unwrap();
        let view = TextView::open(&file).unwrap();
        assert_eq!(view.line(0), "caf\u{fffd}");
        assert!(matches!(&view.content, Content::Shown(s) if s.lines.len() == 3 && s.longest == 4));
        std::fs::remove_file(&file).unwrap();
        assert!(TextView::open(&std::env::temp_dir()).is_err());
    }

    #[test]
    fn saving_keeps_the_ends_of_lines_and_the_mark() {
        for text in ["a\r\nb\r\n", "a\nb", "\u{feff}a\r\n\r\nb", "", "\n"] {
            let (shown, edited) = Edited::new(text);
            assert!(!shown.contains(['\r', MARK]), "{text:?}");
            assert_eq!(edited.bytes(&shown), text);
        }
        assert_eq!(Edited::new("a\r\n").1.bytes("a\nb\r\n"), "a\r\nb\r\n", "pasted");
    }

    #[test]
    fn only_changed_lines_are_laid_out_again() {
        let ctx = egui::Context::default();
        let map = "v14\n\n[General]\nMode: 0\n[HitObjects]\n1,2,3,1,0\n// end\n";
        let texts =
            [map, &map.replace("[General]", "[Metadata]"), "", "\n", "a\n\n\u{6b4c}", "a\n\n\nb", map];
        let mut lines = Lines::default();
        for (i, text) in texts.into_iter().enumerate() {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let first = lines.lines.first().map(|l| l.galley.clone());
                lines.follow(ui, text);
                let galley = lines.galley(ui, 0..100);
                assert_eq!(galley.text(), text);
                let whole = ui.fonts_mut(|f| f.layout_no_wrap(text.into(), font(), layout::DARK.text));
                assert_eq!(galley.rows.len(), whole.rows.len(), "{text:?}");
                assert_eq!(galley.size().y, whole.size().y, "{text:?}");
                assert_eq!(galley.end(), whole.end());
                for (line, text) in lines.lines.iter().zip(text.split('\n')) {
                    assert_eq!(line.galley.text(), text);
                    assert_eq!(line.coloured, Some(line.section));
                }
                if i == 1 {
                    assert!(Arc::ptr_eq(&first.unwrap(), &lines.lines[0].galley));
                    assert_eq!(lines.lines[3].section, Section::Metadata);
                }
            });
            output.textures_delta.clear();
        }
    }
}
