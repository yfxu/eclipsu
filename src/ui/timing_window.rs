//! The "Timing and control points" window. Its changes are staged in a draft until they
//! are applied.

use super::STAGED;
use super::field::Field;
use super::timing_table::{Event, GREEN, RED, TimingTable, WIDTH as LIST_WIDTH, velocity};
use crate::input::Action;
use crate::keymap::Keymap;
use egui::{Ui, vec2};
use osu_core::beatmap::TimingPoint;
use osu_core::editor::{
    BPM_RANGE, Editor, ObjectOptions, PointChange, SampleSet, TimingDraft, VELOCITY_RANGE, VOLUME_RANGE,
};

const FORM_WIDTH: f32 = 210.0;
const LIST_HEIGHT: f32 = 340.0;
/// The table with its header.
const TABLE_HEIGHT: f32 = LIST_HEIGHT + 24.0;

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
    table: TimingTable,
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

    /// Whether a value is being typed in the table.
    pub fn is_editing(&self) -> bool {
        self.table.is_editing()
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
        self.table.reveal = self.draft.as_ref().and_then(|d| Some(d.selected().next()?.id));
        self.anchor = self.table.reveal;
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
            let size = vec2(FORM_WIDTH + LIST_WIDTH + 20.0, TABLE_HEIGHT + 36.0);
            ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(FORM_WIDTH);
                    self.form(ui, &mut draft, editor);
                    if !draft.selection().is_empty() {
                        ui.separator();
                        self.options(ui, editor);
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(LIST_WIDTH);
                    self.list(ui, &mut draft, editor, TABLE_HEIGHT);
                    ui.horizontal(|ui| {
                        line_buttons(ui, keys, &mut request);
                        self.current_button(ui, &mut draft, editor);
                    });
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                finish_buttons(ui, &mut request);
                staged_note(ui, &draft);
            });
            request
        });
        self.draft = Some(draft);
        let shown = shown?;
        self.follow_clicks(ctx, shown.response.rect);
        if open { shown.inner? } else { Some(Request::Close) }
    }

    /// Shows the same in the lower panel, side by side because there is little height.
    pub fn show_attached(&mut self, ui: &mut Ui, editor: &mut Editor, keys: &Keymap) -> Option<Request> {
        let mut draft = self.draft.take().unwrap_or_else(|| TimingDraft::new(editor));
        draft.follow(editor);
        let mut request = None;
        let area = ui.max_rect();
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(LIST_WIDTH);
                self.list(ui, &mut draft, editor, height);
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(FORM_WIDTH + 12.0);
                let form = egui::ScrollArea::vertical().id_salt("attached form").auto_shrink([false, false]);
                form.max_height(height).show(ui, |ui| self.form(ui, &mut draft, editor));
            });
            ui.separator();
            ui.vertical(|ui| {
                let rest = egui::ScrollArea::both().id_salt("attached options").auto_shrink([false, false]);
                rest.max_height(height).show(ui, |ui| {
                    ui.horizontal(|ui| finish_buttons(ui, &mut request));
                    ui.horizontal(|ui| {
                        line_buttons(ui, keys, &mut request);
                        self.current_button(ui, &mut draft, editor);
                    });
                    staged_note(ui, &draft);
                    self.options(ui, editor);
                });
            });
        });
        self.draft = Some(draft);
        self.follow_clicks(ui.ctx(), area);
        request
    }

    fn current_button(&mut self, ui: &mut Ui, draft: &mut TimingDraft, editor: &Editor) {
        if super::timing_table::current_button(ui)
            && let Some(id) = draft.current(editor.time).or(draft.points().first()).map(|p| p.id)
        {
            draft.select([id]);
            (self.table.reveal, self.anchor) = (Some(id), Some(id));
            // The table was already drawn in this frame.
            ui.ctx().request_repaint();
        }
    }

    fn follow_clicks(&mut self, ctx: &egui::Context, area: egui::Rect) {
        ctx.input(|i| {
            if i.pointer.any_pressed()
                && let Some(at) = i.pointer.interact_pos()
            {
                self.focused = area.contains(at);
            }
        });
    }

    // --- List ---

    fn list(&mut self, ui: &mut Ui, draft: &mut TimingDraft, editor: &mut Editor, height: f32) {
        let current = draft.current(editor.time).map(|p| p.id);
        let is_changed = |p: &TimingPoint| draft.is_changed(p);
        for event in self.table.show(ui, height, draft.points(), draft.selection(), current, is_changed) {
            match event {
                Event::Click(line) => self.click(ui, draft, line),
                Event::GoTo(time) => editor.seek(time),
                Event::Change(line, changes) => {
                    let moves = changes.iter().any(|c| matches!(c, PointChange::MoveTo(_)));
                    if draft.change_point(line, &changes) && moves {
                        // Sorting may have moved it out of view.
                        self.table.reveal = Some(line);
                    }
                }
            }
            ui.ctx().request_repaint();
        }
    }

    /// Selects like most lists do: Ctrl adds or removes a row, Shift selects up to it.
    fn click(&mut self, ui: &Ui, draft: &mut TimingDraft, id: u32) {
        let modifiers = ui.input(crate::input::held);
        let points = draft.points();
        let Some(row) = points.iter().position(|p| p.id == id) else { return };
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

        if let Some(change) = change
            && draft.change(change)
        {
            // Sorting may have moved it out of view.
            self.table.reveal = matches!(change, PointChange::Shift(_)).then_some(first.id);
            ui.ctx().request_repaint();
        }
    }

    /// What happens to the objects.
    fn options(&mut self, ui: &mut Ui, editor: &Editor) {
        ui.weak("When applying changes:");
        ui.checkbox(&mut self.options.scale, "Keep objects on their beats")
            .on_hover_text("Objects and green lines move along with the red line before them.");
        ui.checkbox(&mut self.options.snap, format!("Snap objects to 1/{}", editor.divisor))
            .on_hover_text("Only objects after a red line whose offset or BPM changed.");
        ui.checkbox(&mut self.options.resnap_lengths, format!("Snap slider lengths to 1/{}", editor.divisor))
            .on_hover_text("Only sliders whose velocity changed.");
    }
}

fn line_buttons(ui: &mut Ui, keys: &Keymap, request: &mut Option<Request>) {
    let theme = crate::layout::colours(ui.ctx());
    let plain = ui.visuals().text_color();
    let (red, green) = (Request::Add { red: true }, Request::Add { red: false });
    for (name, colour, action, value) in [
        ("Add red line", RED, Action::AddTimingPoint(true), red),
        ("Add green line", GREEN, Action::AddTimingPoint(false), green),
        ("Delete", plain, Action::Delete, Request::Delete),
    ] {
        let text = egui::RichText::new(name).color(theme.legible(colour));
        if ui.button(text).on_hover_text(keys.hint(name, &action)).clicked() {
            *request = Some(value);
        }
    }
}

/// Always enabled: a click on Apply also ends typing in a field, which may be the first change.
fn finish_buttons(ui: &mut Ui, request: &mut Option<Request>) {
    for (name, value) in [("Apply", Request::Apply), ("Close", Request::Close)] {
        if ui.add(egui::Button::new(name).min_size(vec2(80.0, 26.0))).clicked() {
            *request = Some(value);
        }
    }
}

fn staged_note(ui: &mut Ui, draft: &TimingDraft) {
    if draft.is_staged() {
        let colour = crate::layout::colours(ui.ctx()).legible(STAGED);
        ui.colored_label(colour, "Changes are staged. Apply them to change the map.");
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
    let modifiers = ui.input(crate::input::held);
    let size = if modifiers.ctrl {
        fine
    } else if modifiers.shift {
        coarse
    } else {
        normal
    };
    pressed.map(|sign| sign * size)
}
