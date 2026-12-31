//! The table of timing lines, in the timing window and in the lower panel. A double click on a
//! value lets the user type another one.

use super::{STAGED, entry};
use crate::input::Action;
use crate::keymap::Keymap;
use crate::rendering::SELECTED;
use egui::{Align2, Color32, FontId, Key, Rect, Sense, Ui, pos2, vec2};
use osu_core::beatmap::TimingPoint;
use osu_core::editor::{
    BPM_RANGE, Editor, PointChange, SampleSet, Timestamp, VELOCITY_RANGE, VOLUME_RANGE, timestamp,
};
use std::collections::BTreeSet;

const ROW: f32 = 20.0;
pub const WIDTH: f32 = 350.0;
/// Where the dots end. A click there goes to the line.
const DOTS: f32 = 18.0;

pub const RED: Color32 = Color32::from_rgb(255, 80, 80);
pub const GREEN: Color32 = Color32::from_rgb(90, 210, 90);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Offset,
    /// Of red lines the BPM, of green ones the slider velocity.
    Speed,
    Meter,
    Sample,
    Volume,
    Kiai,
}

/// The columns and their left edges.
const COLUMNS: [(f32, Column); 6] = [
    (DOTS, Column::Offset),
    (96.0, Column::Speed),
    (164.0, Column::Meter),
    (208.0, Column::Sample),
    (260.0, Column::Volume),
    (302.0, Column::Kiai),
];

impl Column {
    fn name(self) -> &'static str {
        match self {
            Self::Offset => "Offset",
            Self::Speed => "BPM",
            Self::Meter => "Meter",
            Self::Sample => "Sample",
            Self::Volume => "Vol.",
            Self::Kiai => "Kiai",
        }
    }

    /// The column at a distance from the left, and where it is.
    fn at(x: f32) -> Option<(Self, f32, f32)> {
        let i = COLUMNS.iter().rposition(|(left, _)| *left <= x)?;
        let end = COLUMNS.get(i + 1).map_or(WIDTH, |c| c.0);
        Some((COLUMNS[i].1, COLUMNS[i].0, end))
    }

    /// What is shown for a line.
    fn text(self, p: &TimingPoint) -> String {
        match self {
            Self::Offset => timestamp(p.time),
            Self::Speed if p.uninherited => format!("{:.3}", 60_000.0 / p.beat_length),
            Self::Speed => format!("x{:.2}", velocity(p)),
            Self::Meter if p.uninherited => format!("{}/4", p.meter),
            Self::Meter => String::new(),
            Self::Sample => {
                let set = SampleSet::from_number(p.sample_set).map_or("–", |s| match s {
                    SampleSet::Normal => "N",
                    SampleSet::Soft => "S",
                    SampleSet::Drum => "D",
                });
                if p.sample_index > 0 { format!("{set}:C{}", p.sample_index) } else { set.into() }
            }
            Self::Volume => format!("{}%", p.volume),
            Self::Kiai => if p.is_kiai() { "★" } else { "" }.into(),
        }
    }

    /// What the field starts with. `None` if there is nothing to type.
    fn typed(self, p: &TimingPoint) -> Option<String> {
        let digits = |n: f64| ((n * 1000.0).round() / 1000.0).to_string();
        Some(match self {
            Self::Offset => digits(p.time),
            Self::Speed if p.uninherited => digits(60_000.0 / p.beat_length),
            Self::Speed => digits(velocity(p)),
            Self::Meter if p.uninherited => p.meter.to_string(),
            Self::Meter | Self::Kiai => return None,
            Self::Sample => self.text(p),
            Self::Volume => p.volume.to_string(),
        })
    }

    fn parse(self, p: &TimingPoint, text: &str) -> Result<Vec<PointChange>, String> {
        const LAST: f64 = 1e8;
        Ok(vec![match self {
            Self::Offset => PointChange::MoveTo(match Timestamp::parse(text) {
                Some(to) if text.contains(':') => f64::from(to.time),
                _ => entry::number(text, "ms", -LAST..=LAST)?,
            }),
            Self::Speed if p.uninherited => PointChange::Bpm(entry::number(text, "BPM", BPM_RANGE)?),
            Self::Speed => PointChange::Velocity(entry::number(
                text.trim().trim_start_matches('x'),
                "x",
                VELOCITY_RANGE,
            )?),
            Self::Meter => PointChange::Meter(entry::whole(text, "/4", 1..=99)?),
            Self::Sample => {
                let (set, index) = parse_sample(text)
                    .ok_or("Enter N, S or D, and the number of a custom set if there is one, as in S:C2.")?;
                return Ok(vec![PointChange::SampleSet(set), PointChange::SampleIndex(index)]);
            }
            Self::Volume => PointChange::Volume(entry::whole(text, "%", VOLUME_RANGE)?),
            Self::Kiai => PointChange::Kiai(!p.is_kiai()),
        }])
    }
}

/// Reads `S:C2`, and also `soft 2` or `s2`.
fn parse_sample(text: &str) -> Option<(SampleSet, i32)> {
    let text = text.trim().to_lowercase();
    let names = [
        ("normal", SampleSet::Normal),
        ("soft", SampleSet::Soft),
        ("drum", SampleSet::Drum),
        ("n", SampleSet::Normal),
        ("s", SampleSet::Soft),
        ("d", SampleSet::Drum),
    ];
    let (rest, set) = names.iter().find_map(|(name, set)| Some((text.strip_prefix(name)?, *set)))?;
    let index = rest.trim_start_matches([':', ' ']).trim_start_matches('c');
    let index = if rest.is_empty() { 0 } else { index.parse().ok()? };
    (0..=9999).contains(&index).then_some((set, index))
}

pub fn velocity(p: &TimingPoint) -> f64 {
    if p.beat_length < 0.0 { (-100.0 / p.beat_length).clamp(0.1, 10.0) } else { 1.0 }
}

/// A value that is being typed.
struct Edit {
    line: u32,
    column: Column,
    text: String,
}

/// What the user did. Lines are named by their ids.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Click(u32),
    /// Goes to the time of a line.
    GoTo(f64),
    Change(u32, Vec<PointChange>),
}

#[derive(Default)]
pub struct TimingTable {
    edit: Option<Edit>,
    /// A line to scroll to.
    pub reveal: Option<u32>,
}

impl TimingTable {
    pub fn is_editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Shows the lines. `current` is the one in effect, and `is_changed` says which ones have staged
    /// changes.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        height: f32,
        points: &[TimingPoint],
        selection: &BTreeSet<u32>,
        current: Option<u32>,
        is_changed: impl Fn(&TimingPoint) -> bool,
    ) -> Vec<Event> {
        let mut events = vec![];
        let (header, _) = ui.allocate_exact_size(vec2(WIDTH, ROW), Sense::hover());
        for (x, column) in COLUMNS {
            text(ui, header, x, column.name(), ui.visuals().weak_text_color());
        }
        if self.edit.as_ref().is_some_and(|e| points.iter().all(|p| p.id != e.line)) {
            self.edit = None;
        }
        // A new field gets the keys only in the next frame.
        let edited_line = self.edit.as_ref().map(|e| e.line);
        let field_id = ui.scope_id().with("timing value");
        let height = (height - ROW - ui.spacing().item_spacing.y).max(ROW);
        let mut area = egui::ScrollArea::vertical().auto_shrink(false).max_height(height);
        area = area.min_scrolled_height(ROW).id_salt("timing lines");
        if let Some(i) = self.reveal.take().and_then(|id| points.iter().position(|p| p.id == id)) {
            area = area.vertical_scroll_offset((i as f32 * ROW - height / 2.0).max(0.0));
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            area.show_rows(ui, ROW, points.len(), |ui, rows| {
                for p in &points[rows] {
                    let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, ROW), Sense::click());
                    if selection.contains(&p.id) {
                        ui.painter().rect_filled(rect, 2.0, SELECTED.gamma_multiply(0.35));
                    } else if response.hovered() {
                        ui.painter().rect_filled(rect, 2.0, crate::layout::colours(ui.ctx()).veil(12));
                    }
                    let edited = self.edit.as_ref().filter(|e| e.line == p.id).map(|e| e.column);
                    paint_row(ui, rect, p, current == Some(p.id), is_changed(p), edited);
                    let x =
                        response.interact_pointer_pos().or(response.hover_pos()).map(|at| at.x - rect.left());
                    let on_dot = x.is_some_and(|x| x < DOTS);
                    if on_dot && response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if response.clicked() {
                        events.push(if on_dot { Event::GoTo(p.time) } else { Event::Click(p.id) });
                    }
                    let modifiers = ui.input(crate::input::held);
                    if response.double_clicked()
                        && !modifiers.any()
                        && let Some((column, ..)) = x.filter(|_| !on_dot).and_then(Column::at)
                    {
                        if column == Column::Kiai {
                            events.push(Event::Change(p.id, column.parse(p, "").unwrap_or_default()));
                        } else if let Some(text) = column.typed(p) {
                            entry::focus(ui.ctx(), field_id, &text);
                            self.edit = Some(Edit { line: p.id, column, text });
                            ui.ctx().request_repaint();
                        }
                    }
                    if on_dot {
                        response.on_hover_text("Go to this line");
                    } else {
                        // Only after a while, because the mouse is often here.
                        response.on_hover_text("Double click a value to change it");
                    }
                    if edited_line == Some(p.id) {
                        self.show_field(ui, field_id, rect, p, &mut events);
                    }
                }
            });
        });
        events
    }

    /// `Enter` or a click elsewhere takes the value, and `Esc` keeps the old one.
    fn show_field(&mut self, ui: &mut Ui, id: egui::Id, row: Rect, p: &TimingPoint, events: &mut Vec<Event>) {
        let Some(mut edit) = self.edit.take() else { return };
        let left = COLUMNS.iter().find(|c| c.1 == edit.column).map_or(0.0, |c| c.0);
        let (_, left, end) = Column::at(left).unwrap_or((edit.column, 0.0, WIDTH));
        let place = Rect::from_x_y_ranges(row.left() + left - 3.0..=row.left() + end - 5.0, row.y_range());
        let field = egui::TextEdit::singleline(&mut edit.text)
            .id(id)
            .font(FontId::proportional(13.0))
            .margin(vec2(2.0, 2.0));
        let field = ui.put(place, field);
        let result = edit.column.parse(p, &edit.text);
        if let Err(reason) = &result {
            entry::mark_wrong(ui, &field);
            field.show_tooltip_text(reason);
        }
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if enter && result.is_err() {
            entry::focus(ui.ctx(), id, &edit.text);
        } else if field.lost_focus() || !field.has_focus() {
            ui.ctx().request_repaint();
            // Without a change, digits that are not shown must not be lost.
            let is_new = edit.column.typed(p).as_deref() != Some(edit.text.as_str());
            if let Ok(changes) = result
                && field.lost_focus()
                && !escape
                && is_new
            {
                events.push(Event::Change(p.id, changes));
            }
            return;
        }
        self.edit = Some(edit);
    }
}

fn text(ui: &Ui, row: Rect, x: f32, text: impl ToString, colour: Color32) {
    let at = pos2(row.left() + x, row.center().y);
    ui.painter().text(at, Align2::LEFT_CENTER, text, FontId::proportional(13.0), colour);
}

/// Leaves out the value that is being typed.
fn paint_row(ui: &Ui, row: Rect, p: &TimingPoint, current: bool, staged: bool, edited: Option<Column>) {
    let c = crate::layout::colours(ui.ctx());
    let normal = if staged {
        c.legible(STAGED)
    } else if current {
        c.strong
    } else {
        ui.visuals().text_color()
    };
    let dot = pos2(row.left() + 9.0, row.center().y);
    ui.painter().circle_filled(dot, 4.0, if p.uninherited { RED } else { GREEN });
    if current {
        ui.painter().circle_stroke(dot, 6.5, egui::Stroke::new(1.5, c.strong));
    }
    for (x, column) in COLUMNS.into_iter().filter(|(_, column)| edited != Some(*column)) {
        text(ui, row, x, column.text(p), normal);
    }
}

/// Returns whether the table should show the line in effect.
pub fn current_button(ui: &mut Ui) -> bool {
    let hint = "Selects the line in effect at the current time, and scrolls to it";
    ui.button("Show current").on_hover_text(hint).clicked()
}

/// What the panel asks the app for.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Why something was not done.
    Explain(&'static str),
    /// Opens the timing window.
    Window,
}

/// The timing lines in the lower panel. Unlike in the window, changes are applied at once.
#[derive(Default)]
pub struct TimingPanel {
    table: TimingTable,
    selected: Option<u32>,
    /// Whether the line in effect was scrolled to when the panel was first shown.
    is_revealed: bool,
}

impl TimingPanel {
    pub fn is_editing(&self) -> bool {
        self.table.is_editing()
    }

    /// `is_staged` says whether the timing window has changes that are not applied.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        editor: &mut Editor,
        is_staged: bool,
        keys: &Keymap,
    ) -> Option<Request> {
        const WAIT: Request = Request::Explain("Apply or close the changes in the timing window first.");
        let mut request = None;
        let current =
            editor.map().timing_points.iter().take_while(|p| p.time <= editor.time).last().map(|p| p.id);
        if !std::mem::replace(&mut self.is_revealed, true) {
            self.table.reveal = current;
        }
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            let events = ui.vertical(|ui| {
                ui.set_width(WIDTH);
                let points = &editor.map().timing_points;
                self.table.show(ui, height, points, &self.selected.into_iter().collect(), current, |_| false)
            });
            for event in events.inner {
                match event {
                    Event::Click(line) => self.selected = Some(line),
                    Event::GoTo(time) => editor.seek(time),
                    Event::Change(..) if is_staged => request = Some(WAIT),
                    Event::Change(line, changes) => {
                        editor.change_point(line, &changes);
                    }
                }
                // The timeline was already drawn in this frame.
                ui.ctx().request_repaint();
            }
            ui.separator();
            ui.vertical(|ui| {
                if current_button(ui) {
                    (self.selected, self.table.reveal) = (current, current);
                    ui.ctx().request_repaint();
                }
                let theme = crate::layout::colours(ui.ctx());
                let mut button = |name: &str, colour, hint: &str, is_enabled| {
                    let text = egui::RichText::new(name).color(theme.legible(colour));
                    ui.add_enabled(is_enabled, egui::Button::new(text)).on_hover_text(hint).clicked()
                };
                let hint = "At the current time, with everything as it is there";
                let mut result = Ok(());
                for (name, colour, is_red) in [("Add red line", RED, true), ("Add green line", GREEN, false)]
                {
                    if button(name, colour, hint, true) {
                        if is_staged {
                            request = Some(WAIT);
                        } else {
                            result = editor.add_line(is_red).map(|line| {
                                (self.selected, self.table.reveal) = (Some(line), Some(line));
                            });
                        }
                    }
                }
                let plain = theme.text;
                if button("Delete line", plain, "Deletes the selected line", self.selected.is_some())
                    && let Some(line) = self.selected
                {
                    if is_staged {
                        request = Some(WAIT);
                    } else {
                        result = editor.delete_point(line);
                        if result.is_ok() {
                            self.selected = None;
                        }
                    }
                }
                let hint =
                    keys.hint("Change several lines at once, and move objects along", &Action::TimingWindow);
                if button("All options…", plain, &hint, true) {
                    request = Some(Request::Window);
                }
                if let Err(why) = result {
                    request = Some(Request::Explain(why));
                }
            });
        });
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_can_be_typed_in_several_ways() {
        let red = TimingPoint::new(1000.0, 400.0, true);
        let green = TimingPoint::new(1000.0, -100.0, false);
        let read = |column: Column, p: &TimingPoint, text: &str| column.parse(p, text);
        assert_eq!(read(Column::Offset, &red, "1234.5"), Ok(vec![PointChange::MoveTo(1234.5)]));
        assert_eq!(read(Column::Offset, &red, "01:02:003 - "), Ok(vec![PointChange::MoveTo(62_003.0)]));
        assert_eq!(read(Column::Speed, &red, "180,5"), Ok(vec![PointChange::Bpm(180.5)]));
        assert_eq!(read(Column::Speed, &green, "x1.5"), Ok(vec![PointChange::Velocity(1.5)]));
        assert!(read(Column::Speed, &green, "180").is_err());
        assert_eq!(read(Column::Meter, &red, "3/4"), Ok(vec![PointChange::Meter(3)]));
        assert_eq!(Column::Meter.typed(&green), None);
        assert!(read(Column::Volume, &green, "101").is_err());
        for (text, set, index) in [
            ("S:C2", SampleSet::Soft, 2),
            ("s", SampleSet::Soft, 0),
            ("Drum 12", SampleSet::Drum, 12),
            ("n3", SampleSet::Normal, 3),
        ] {
            assert_eq!(parse_sample(text), Some((set, index)), "{text}");
        }
        for text in ["", "–", "x2", "S:C", "S:C-1", "soft2x"] {
            assert_eq!(parse_sample(text), None, "{text}");
        }
    }
}
