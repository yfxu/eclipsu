//! The "Timing and control points" window. Its changes are staged in a draft until they
//! are applied.

use super::STAGED;
use super::field::Field;
use crate::input::Action;
use crate::keymap::Keymap;
use crate::rendering::SELECTED;
use egui::{Align2, Color32, FontId, Rect, Sense, Ui, pos2, vec2};
use osu_core::beatmap::TimingPoint;
use osu_core::editor::{
    BPM_RANGE, Editor, ObjectOptions, PointChange, SampleSet, TimingDraft, VELOCITY_RANGE, VOLUME_RANGE,
    timestamp,
};

const ROW: f32 = 20.0;
const FORM_WIDTH: f32 = 210.0;
const LIST_WIDTH: f32 = 350.0;
const LIST_HEIGHT: f32 = 340.0;
/// Left edges of the columns.
const COLUMNS: [(f32, &str); 6] =
    [(18.0, "Offset"), (96.0, "BPM"), (164.0, "Meter"), (208.0, "Sample"), (260.0, "Vol."), (302.0, "Kiai")];

pub const RED: Color32 = Color32::from_rgb(255, 80, 80);
pub const GREEN: Color32 = Color32::from_rgb(90, 210, 90);

#[derive(Default)]
pub struct TimingWindow {
    pub open: bool,
    /// Whether the last click was in this window, so that keys such as Delete are meant
    /// for its list.
    pub focused: bool,
    options: ObjectOptions,
    /// Exists while the window is open.
    draft: Option<TimingDraft>,
    /// The row that Shift+click selects from.
    anchor: Option<u32>,
    /// A row to scroll to.
    reveal: Option<u32>,
}

/// What the user asked for, run by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Add { red: bool },
    Delete,
    Apply,
    Close,
}

impl TimingWindow {
    /// Whether there are changes that closing the window would lose.
    pub fn is_staged(&self) -> bool {
        self.draft.as_ref().is_some_and(TimingDraft::is_staged)
    }

    /// The staged points, for shortcuts that are meant for this window.
    pub fn focused_draft(&mut self) -> Option<&mut TimingDraft> {
        self.draft.as_mut().filter(|_| self.open && self.focused)
    }

    pub fn draft(&mut self) -> Option<&mut TimingDraft> {
        self.draft.as_mut().filter(|_| self.open)
    }

    /// Closes the window without applying anything.
    pub fn close(&mut self) {
        (self.open, self.draft) = (false, None);
    }

    /// Returns whether the map changed.
    pub fn apply(&mut self, editor: &mut Editor) -> bool {
        let Some(draft) = &mut self.draft else { return false };
        let changed = editor.apply_timing(draft, self.options);
        draft.reset(editor);
        changed
    }

    /// Opens the window with the point in effect selected, unless others already are.
    pub fn open(&mut self, editor: &Editor) {
        (self.open, self.focused) = (true, true);
        let draft = self.draft.get_or_insert_with(|| TimingDraft::new(editor));
        if draft.selection().is_empty() {
            let current = draft.current(editor.time).or(draft.points().first()).map(|p| p.id);
            draft.select(current);
        }
        self.reveal_selection();
    }

    fn reveal_selection(&mut self) {
        self.reveal = self.draft.as_ref().and_then(|d| Some(d.selected().next()?.id));
        self.anchor = self.reveal;
    }

    pub fn add(&mut self, editor: &mut Editor, red: bool) -> Result<(), &'static str> {
        self.open(editor);
        let result = self.draft.as_mut().map_or(Ok(()), |d| d.add(editor, red));
        self.reveal_selection();
        result
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        editor: &mut Editor,
        corner: egui::Pos2,
        keys: &Keymap,
    ) -> Option<Request> {
        let mut draft = self.draft.take().unwrap_or_else(|| TimingDraft::new(editor));
        draft.follow(editor);
        let mut open = true;
        let window = egui::Window::new("Timing and control points")
            .id(super::Popup::Timing.id())
            .open(&mut open)
            .default_pos(corner);
        let shown = window.collapsible(false).resizable(false).show(ctx, |ui| {
            let mut request = None;
            // A fixed height, or the vertical separator would grow with the window.
            let size = vec2(FORM_WIDTH + LIST_WIDTH + 20.0, LIST_HEIGHT + ROW + 40.0);
            ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(FORM_WIDTH);
                    self.form(ui, &mut draft, editor);
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(LIST_WIDTH);
                    self.list(ui, &mut draft, editor);
                    let theme = crate::layout::colours(ui.ctx());
                    let plain = ui.visuals().text_color();
                    ui.horizontal(|ui| {
                        let mut button = |name: &str, colour, action, value| {
                            let text = egui::RichText::new(name).color(theme.legible(colour));
                            if ui.button(text).on_hover_text(keys.hint(name, &action)).clicked() {
                                request = Some(value);
                            }
                        };
                        button("Add red line", RED, Action::AddTimingPoint(true), Request::Add { red: true });
                        button(
                            "Add green line",
                            GREEN,
                            Action::AddTimingPoint(false),
                            Request::Add { red: false },
                        );
                        button("Delete", plain, Action::Delete, Request::Delete);
                    });
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                // Always enabled: a click on it also ends typing in a field, which may be
                // the first change.
                if ui.add(egui::Button::new("Apply").min_size(vec2(80.0, 26.0))).clicked() {
                    request = Some(Request::Apply);
                }
                if ui.add(egui::Button::new("Close").min_size(vec2(80.0, 26.0))).clicked() {
                    request = Some(Request::Close);
                }
                if draft.is_staged() {
                    ui.colored_label(
                        crate::layout::colours(ui.ctx()).legible(STAGED),
                        "Changes are staged. Apply them to change the map.",
                    );
                }
            });
            request
        });
        self.draft = Some(draft);
        let shown = shown?;
        ctx.input(|i| {
            if i.pointer.any_pressed()
                && let Some(at) = i.pointer.interact_pos()
            {
                self.focused = shown.response.rect.contains(at);
            }
        });
        if open { shown.inner? } else { Some(Request::Close) }
    }

    // --- List ---

    fn list(&mut self, ui: &mut Ui, draft: &mut TimingDraft, editor: &mut Editor) {
        let (header, _) = ui.allocate_exact_size(vec2(LIST_WIDTH, ROW), Sense::hover());
        for (x, name) in COLUMNS {
            text(ui, header, x, name, ui.visuals().weak_text_color());
        }
        let points = draft.points();
        let current = draft.current(editor.time).map(|p| p.id);
        let mut area = egui::ScrollArea::vertical().auto_shrink(false).max_height(LIST_HEIGHT);
        if let Some(i) = self.reveal.take().and_then(|id| points.iter().position(|p| p.id == id)) {
            area = area.vertical_scroll_offset((i as f32 * ROW - LIST_HEIGHT / 2.0).max(0.0));
        }
        let mut clicked = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            area.show_rows(ui, ROW, points.len(), |ui, rows| {
                for i in rows {
                    let p = &points[i];
                    let (rect, response) = ui.allocate_exact_size(vec2(LIST_WIDTH, ROW), Sense::click());
                    if draft.selection().contains(&p.id) {
                        ui.painter().rect_filled(rect, 2.0, SELECTED.gamma_multiply(0.35));
                    } else if response.hovered() {
                        ui.painter().rect_filled(rect, 2.0, crate::layout::colours(ui.ctx()).veil(12));
                    }
                    paint_row(ui, rect, p, current == Some(p.id), draft.is_changed(p));
                    if response.clicked() {
                        clicked = Some((i, response.double_clicked()));
                    }
                }
            });
        });
        if let Some((i, double)) = clicked {
            self.click(ui, draft, i);
            if double {
                editor.seek(draft.points()[i].time);
            }
        }
    }

    /// Selects like most lists do: Ctrl adds or removes a row, Shift selects up to it.
    fn click(&mut self, ui: &Ui, draft: &mut TimingDraft, row: usize) {
        let modifiers = ui.input(|i| i.modifiers);
        let points = draft.points();
        let id = points[row].id;
        let anchor = self.anchor.and_then(|a| points.iter().position(|p| p.id == a));
        let selection = match anchor {
            Some(from) if modifiers.shift => {
                points[from.min(row)..=from.max(row)].iter().map(|p| p.id).collect()
            }
            _ if modifiers.ctrl => {
                let mut selection = draft.selection().clone();
                if !selection.remove(&id) {
                    selection.insert(id);
                }
                selection
            }
            _ => [id].into(),
        };
        if !modifiers.shift || anchor.is_none() {
            self.anchor = Some(id);
        }
        draft.select(selection);
    }

    // --- Form ---

    fn form(&mut self, ui: &mut Ui, draft: &mut TimingDraft, editor: &Editor) {
        let selected: Vec<TimingPoint> = draft.selected().cloned().collect();
        let Some(first) = selected.first() else {
            ui.weak("Select lines in the list to change them.");
            return;
        };
        let red = selected.iter().find(|p| p.uninherited);
        let green = selected.iter().find(|p| !p.uninherited);
        let mut change = None;
        ui.label(match selected.len() {
            1 if red.is_some() => "Red line".to_string(),
            1 => "Green line".to_string(),
            n => format!("{n} lines selected"),
        });
        egui::Grid::new("point").num_columns(2).show(ui, |ui| {
            ui.label("Offset");
            ui.horizontal(|ui| {
                let field = Field { range: -1e9..=1e9, decimals: 0, suffix: " ms", speed: 0.5 };
                // With several lines this moves all of them by the same distance.
                let typed = field.show(ui, "offset", first.time, false).map(|t| t - first.time);
                let by = typed.or_else(|| steps(ui, [1.0, 2.0, 10.0], "ms"));
                change = change.or(by.map(|by| PointChange::Shift(by.round() as i32)));
            });
            ui.end_row();
            if let Some(p) = red {
                let mixed = selected.iter().any(|q| q.uninherited && q.beat_length != p.beat_length);
                let bpm = 60_000.0 / p.beat_length;
                ui.label("BPM");
                ui.horizontal(|ui| {
                    let field = Field { range: BPM_RANGE, decimals: 3, suffix: "", speed: 0.1 };
                    let typed = field.show(ui, "bpm", bpm, mixed);
                    let stepped = steps(ui, [0.25, 1.0, 5.0], "BPM").map(|by| bpm + by);
                    change = change.or(typed.or(stepped).map(PointChange::Bpm));
                });
                ui.end_row();
                let mixed = selected.iter().any(|q| q.uninherited && q.meter != p.meter);
                ui.label("Meter");
                let field = Field { range: 1.0..=99.0, decimals: 0, suffix: " / 4", speed: 0.05 };
                let meter = field.show(ui, "meter", f64::from(p.meter), mixed);
                change = change.or(meter.map(|m| PointChange::Meter(m as i32)));
                ui.end_row();
            }
            if let Some(p) = green {
                let mixed = selected.iter().any(|q| !q.uninherited && q.beat_length != p.beat_length);
                ui.label("Velocity");
                let field = Field { range: VELOCITY_RANGE, decimals: 3, suffix: "x", speed: 0.01 };
                let velocity = field.show(ui, "velocity", velocity(p), mixed);
                change = change.or(velocity.map(PointChange::Velocity));
                ui.end_row();
            }
            let mixed = |get: fn(&TimingPoint) -> i32| selected.iter().any(|q| get(q) != get(first));

            ui.label("Sample set");
            let set = SampleSet::from_number(first.sample_set).filter(|_| !mixed(|p| p.sample_set));
            let name = match set {
                Some(SampleSet::Normal) => "Normal",
                Some(SampleSet::Soft) => "Soft",
                Some(SampleSet::Drum) => "Drum",
                None if mixed(|p| p.sample_set) => "Mixed",
                None => "Default",
            };
            egui::ComboBox::from_id_salt("sample set").selected_text(name).width(90.0).show_ui(ui, |ui| {
                for (name, value) in
                    [("Normal", SampleSet::Normal), ("Soft", SampleSet::Soft), ("Drum", SampleSet::Drum)]
                {
                    if ui.selectable_label(set == Some(value), name).clicked() {
                        change = Some(PointChange::SampleSet(value));
                    }
                }
            });
            ui.end_row();

            ui.label("Custom set").on_hover_text("0 plays the default sounds instead of the map's own.");
            let field = Field { range: 0.0..=9999.0, decimals: 0, suffix: "", speed: 0.05 };
            let index = field.show(ui, "index", f64::from(first.sample_index), mixed(|p| p.sample_index));
            change = change.or(index.map(|i| PointChange::SampleIndex(i as i32)));
            ui.end_row();

            ui.label("Volume");
            let range = f64::from(*VOLUME_RANGE.start())..=f64::from(*VOLUME_RANGE.end());
            let field = Field { range, decimals: 0, suffix: "%", speed: 0.3 };
            let volume = field.show(ui, "volume", f64::from(first.volume), mixed(|p| p.volume));
            change = change.or(volume.map(|v| PointChange::Volume(v as i32)));
            ui.end_row();
        });
        let kiai: Vec<bool> = selected.iter().map(TimingPoint::is_kiai).collect();
        change = change.or(checkbox(ui, "Kiai time", &kiai).map(PointChange::Kiai));
        let omitted: Vec<bool> =
            selected.iter().filter(|p| p.uninherited).map(TimingPoint::omits_bar_line).collect();
        if !omitted.is_empty() {
            change = change.or(checkbox(ui, "Omit first bar line", &omitted).map(PointChange::OmitBarLine));
        }
        let use_time = ui.add_enabled(selected.len() == 1, egui::Button::new("Use current time"));
        if use_time.clicked() {
            change = Some(PointChange::Shift((editor.time - first.time).floor() as i32));
        }

        ui.separator();
        ui.weak("When applying changes:");
        ui.checkbox(&mut self.options.scale, "Keep objects on their beats")
            .on_hover_text("Objects and green lines move along with the red line before them.");
        ui.checkbox(&mut self.options.snap, format!("Snap objects to 1/{}", editor.divisor))
            .on_hover_text("Only objects after a red line whose offset or BPM changed.");
        ui.checkbox(&mut self.options.resnap_lengths, format!("Snap slider lengths to 1/{}", editor.divisor))
            .on_hover_text("Only sliders whose velocity changed.");

        if let Some(change) = change
            && draft.change(change)
        {
            // Sorting may have moved it out of view.
            self.reveal = matches!(change, PointChange::Shift(_)).then_some(first.id);
            ui.ctx().request_repaint();
        }
    }
}

fn velocity(p: &TimingPoint) -> f64 {
    if p.beat_length < 0.0 { (-100.0 / p.beat_length).clamp(0.1, 10.0) } else { 1.0 }
}

fn text(ui: &Ui, row: Rect, x: f32, text: impl ToString, colour: Color32) {
    let at = pos2(row.left() + x, row.center().y);
    ui.painter().text(at, Align2::LEFT_CENTER, text, FontId::proportional(13.0), colour);
}

fn paint_row(ui: &Ui, row: Rect, p: &TimingPoint, current: bool, staged: bool) {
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
    let set = SampleSet::from_number(p.sample_set).map_or("–", |s| match s {
        SampleSet::Normal => "N",
        SampleSet::Soft => "S",
        SampleSet::Drum => "D",
    });
    let index = if p.sample_index > 0 { format!(":C{}", p.sample_index) } else { String::new() };
    let (speed, meter) = if p.uninherited {
        (format!("{:.3}", 60_000.0 / p.beat_length), format!("{}/4", p.meter))
    } else {
        (format!("x{:.2}", velocity(p)), String::new())
    };
    let kiai = if p.is_kiai() { "★" } else { "" };
    let time = timestamp(p.time);
    let values = [time, speed, meter, format!("{set}{index}"), format!("{}%", p.volume), kiai.to_string()];
    for ((x, _), value) in COLUMNS.into_iter().zip(values) {
        text(ui, row, x, value, normal);
    }
}

/// A box for a value that several lines may disagree on. Returns the new value.
fn checkbox(ui: &mut Ui, name: &str, values: &[bool]) -> Option<bool> {
    let (all, any) = (values.iter().all(|v| *v), values.iter().any(|v| *v));
    let mut on = all;
    let clicked = ui.add(egui::Checkbox::new(&mut on, name).indeterminate(any && !all)).clicked();
    clicked.then_some(!all)
}

/// Buttons to lower and raise a value by `[with Ctrl, normally, with Shift]`.
fn steps(ui: &mut Ui, [fine, normal, coarse]: [f64; 3], unit: &str) -> Option<f64> {
    let hint = format!("{normal} {unit}. Ctrl: {fine}, Shift: {coarse}");
    let mut pressed = None;
    for (text, sign) in [("−", -1.0), ("+", 1.0)] {
        if ui.small_button(text).on_hover_text(&hint).clicked() {
            pressed = Some(sign);
        }
    }
    let modifiers = ui.input(|i| i.modifiers);
    let size = if modifiers.ctrl {
        fine
    } else if modifiers.shift {
        coarse
    } else {
        normal
    };
    pressed.map(|sign| sign * size)
}
