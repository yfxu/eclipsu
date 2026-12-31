//! The bar at the bottom: settings of the editor on the left, which can be changed there, and
//! what the timing lines say at the current time on the right.

use super::*;
use crate::feedback::Heard;
use crate::layout;
use crate::ui::icons::Icon;
use crate::ui::{entry, timing_table};
use egui::{Align, FontId, Id, Key, Layout, Modifiers, RichText, vec2};
use osu_core::editor::{BPM_RANGE, PointChange, VELOCITY_RANGE, VOLUME_RANGE};

const FONT: f32 = 12.5;
const HEIGHT: f32 = 20.0;
/// Numbers of custom sample sets, as in the timing window.
const CUSTOM_SETS: std::ops::RangeInclusive<i32> = 0..=9999;
const KIAI: Color32 = Color32::from_rgb(0xff, 0xd2, 0x3c);

/// Lights up the values on the left after they were changed by a key or the wheel.
#[derive(Default)]
pub struct Chips {
    tab: Option<TabId>,
    /// What was shown last: beat snap, grid size and distance spacing.
    seen: [f64; 3],
    /// When each was changed, in egui's time.
    changed: [Option<f64>; 3],
}

impl Chips {
    fn values(editor: &Editor) -> [f64; 3] {
        [f64::from(editor.divisor), f64::from(editor.grid_size), editor.spacing()]
    }

    /// Returns which values were changed.
    fn follow(&mut self, tab: Option<TabId>, editor: &Editor, now: f64) -> [bool; 3] {
        let values = Self::values(editor);
        if self.tab != tab {
            *self = Self { tab, seen: values, changed: [None; 3] };
        }
        let is_new = [0, 1, 2].map(|i| values[i] != self.seen[i]);
        for (changed, _) in self.changed.iter_mut().zip(is_new).filter(|(_, is_new)| *is_new) {
            *changed = Some(now);
        }
        self.seen = values;
        is_new
    }

    /// What each value sounds like, and where it is in its range, from 0 to 1.
    fn sounds(editor: &Editor) -> [(Heard, f32); 3] {
        let place = |i: Option<usize>, count: usize| i.unwrap_or(0) as f32 / (count - 1) as f32;
        let divisor = DIVISORS.iter().position(|&d| d == editor.divisor);
        let grid = GRID_SIZES.iter().position(|&g| g == editor.grid_size);
        // Each doubling sounds the same.
        let (low, high) = (SPACING_RANGE.start().ln(), SPACING_RANGE.end().ln());
        [
            (Heard::BeatSnap, place(divisor, DIVISORS.len())),
            (Heard::GridSize, place(grid, GRID_SIZES.len())),
            (Heard::Spacing, ((editor.spacing().ln() - low) / (high - low)) as f32),
        ]
    }

    /// How strongly a value is lit, from 0 to 1.
    pub fn light(&self, index: usize, ctx: &egui::Context) -> f32 {
        const SHOWN: f64 = 0.7;
        const FADE: f64 = 0.4;
        let Some(since) = self.changed[index] else { return 0.0 };
        let left = since + SHOWN - ctx.input(|i| i.time);
        let light = (1.0 + left / FADE).clamp(0.0, 1.0) as f32;
        if light > 0.0 {
            // Frames are only needed while it changes.
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0)));
        }
        light
    }
}

/// A value of the timing lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Velocity,
    Bpm,
    Meter,
    SampleSet,
    Volume,
    Kiai,
}

impl Value {
    fn name(self) -> &'static str {
        match self {
            Self::Velocity => "Slider velocity",
            Self::Bpm => "BPM",
            Self::Meter => "Beats per measure",
            Self::SampleSet => "Sample set",
            Self::Volume => "Hitsound volume",
            Self::Kiai => "Kiai time",
        }
    }

    /// How far − and + go.
    fn step(self) -> f64 {
        match self {
            Self::Velocity => 0.1,
            Self::Volume => 5.0,
            _ => 1.0,
        }
    }

    /// Red lines are only added in the timing window, because they start a new beat.
    fn can_be_added(self) -> bool {
        !matches!(self, Self::Bpm | Self::Meter)
    }

    fn parse(self, text: &str) -> Result<Vec<PointChange>, String> {
        Ok(vec![match self {
            Self::Velocity => PointChange::Velocity(entry::number(text, "x", VELOCITY_RANGE)?),
            Self::Bpm => PointChange::Bpm(entry::number(text, "BPM", BPM_RANGE)?),
            Self::Meter => PointChange::Meter(entry::whole(text, "/4", 1..=99)?),
            Self::Volume => PointChange::Volume(entry::whole(text, "%", VOLUME_RANGE)?),
            Self::SampleSet => {
                let (set, number) = text.split_once(' ').unwrap_or((text, "0"));
                let set = match set {
                    "Normal" => SampleSet::Normal,
                    "Soft" => SampleSet::Soft,
                    "Drum" => SampleSet::Drum,
                    _ => return Err("Choose a sample set.".into()),
                };
                let number = entry::whole(number, "", CUSTOM_SETS)?;
                return Ok(vec![PointChange::SampleSet(set), PointChange::SampleIndex(number)]);
            }
            Self::Kiai => PointChange::Kiai(text == "On"),
        }])
    }

    /// Any change of this value, to find the line that decides it.
    fn kind(self) -> PointChange {
        match self {
            Self::Velocity => PointChange::Velocity(1.0),
            Self::Bpm => PointChange::Bpm(1.0),
            Self::Meter => PointChange::Meter(1),
            Self::SampleSet => PointChange::SampleSet(SampleSet::Normal),
            Self::Volume => PointChange::Volume(100),
            Self::Kiai => PointChange::Kiai(true),
        }
    }

    /// What is in effect at a time. A sample set is followed by its number.
    fn at(self, editor: &Editor, time: f64) -> String {
        let points = &editor.map().timing_points;
        let line = editor.line_for(self.kind(), time);
        let digits = |n: f64, unit: f64| format!("{}", (n * unit).round() / unit);
        match self {
            Self::Velocity => {
                let velocity = 1.0 / timing::velocity_divisor(points, time).max(0.001);
                digits(velocity, 1000.0)
            }
            Self::Bpm => line.map_or("–".into(), |p| digits(60_000.0 / p.beat_length, 1000.0)),
            Self::Meter => line.map_or(4, |p| p.meter).to_string(),
            Self::SampleSet => {
                let set = line.and_then(|p| SampleSet::from_number(p.sample_set));
                let name = match set.unwrap_or(editor.default_sample_set()) {
                    SampleSet::Normal => "Normal",
                    SampleSet::Soft => "Soft",
                    SampleSet::Drum => "Drum",
                };
                format!("{name} {}", line.map_or(0, |p| p.sample_index))
            }
            Self::Volume => line.map_or(100, |p| p.volume).to_string(),
            Self::Kiai => if line.is_some_and(|p| p.is_kiai()) { "On" } else { "Off" }.into(),
        }
    }
}

/// The open popup of a value.
pub struct Quick {
    value: Value,
    text: String,
    /// What was in effect when it was opened.
    before: String,
    time: i32,
    /// Whether its field got the keys.
    is_focused: bool,
}

/// What was chosen in the popup.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Chosen {
    Nothing,
    Change,
    Add,
    /// Opens the timing window.
    Window,
}

impl App {
    pub(super) fn status(&mut self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        let (mut left, mut right) = (area.left(), area.right());
        if self.tab.editor.is_some() {
            left = self.attributes(ui, area);
            right = self.timing_values(ui, area);
        }
        self.details(ui, area.with_min_x(left).with_max_x(right));
    }

    /// Beat snap, grid and distance spacing. Returns where they end.
    fn attributes(&mut self, ui: &mut egui::Ui, area: Rect) -> f32 {
        let keys = &self.settings.keys;
        let divisor_hint = keys.hint_all("Beat snap divisor", &[4, 6, 8].map(Action::SetDivisor));
        let grid_hint = keys.hint("Grid size in osu! pixels", &Action::CycleGrid);
        let Some(editor) = &mut self.tab.editor else { return area.left() };
        let is_new = self.chips.follow(self.tabs.active().map(|t| t.id), editor, ui.input(|i| i.time));
        for ((what, place), _) in Chips::sounds(editor).into_iter().zip(is_new).filter(|(_, is_new)| *is_new)
        {
            self.feedback.play(what, place, self.settings.feedback_volume());
        }
        let light = [0, 1, 2].map(|i| self.chips.light(i, ui.ctx()));
        let layout = Layout::left_to_right(Align::Center);
        let shown = ui.scope_builder(egui::UiBuilder::new().max_rect(area).layout(layout), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let left = ui.cursor().left();
            let behind = ui.painter().add(egui::Shape::Noop);
            let id = Id::unique("beat snap");
            match entry::step_button(ui, id, false, "Coarser beat snap (Ctrl+wheel)") {
                0 => {}
                step => editor.step_divisor(step),
            }
            let text = format!("1/{}", editor.divisor);
            if let Some(divisor) = list(ui, id, &text, 34.0, &divisor_hint, &DIVISORS, |d| {
                (format!("1/{d}"), *d == editor.divisor)
            }) {
                editor.divisor = divisor;
            }
            match entry::step_button(ui, id, true, "Finer beat snap (Ctrl+wheel)") {
                0 => {}
                step => editor.step_divisor(step),
            }
            light_up(ui, behind, left, light[0]);
            separator(ui);

            let left = ui.cursor().left();
            let behind = ui.painter().add(egui::Shape::Noop);
            let id = Id::unique("grid size");
            let place = GRID_SIZES.iter().position(|&g| g == editor.grid_size).unwrap_or(0);
            icon(ui, Icon::Grid, layout::colours(ui.ctx()).text);
            let mut step = entry::step_button(ui, id, false, "Finer grid");
            let text = editor.grid_size.to_string();
            let hint = &grid_hint;
            let chosen =
                list(ui, id, &text, 26.0, hint, &GRID_SIZES, |g| (g.to_string(), *g == editor.grid_size));
            step += entry::step_button(ui, id, true, "Coarser grid");
            let stepped = place.checked_add_signed(step as isize).and_then(|i| GRID_SIZES.get(i));
            editor.grid_size = chosen.or(stepped.copied()).unwrap_or(editor.grid_size);
            light_up(ui, behind, left, light[1]);
            separator(ui);

            let left = ui.cursor().left();
            let behind = ui.painter().add(egui::Shape::Noop);
            let id = Id::unique("distance spacing");
            let hint = "0.1x. Shift: 0.01x (Alt+wheel over the playfield)";
            icon(ui, Icon::Spacing, layout::colours(ui.ctx()).text);
            let mut step = entry::step_button(ui, id, false, hint);
            let text = format!("{:.2}x", editor.spacing());
            let range = SPACING_RANGE;
            let hint = "Distance spacing. Click to type it";
            let parse = |text: &str| entry::number(text, "x", range.clone());
            let typed = entry::show(ui, id, (&text, layout::colours(ui.ctx()).text), 46.0, hint, parse);
            step += entry::step_button(ui, id, true, "0.1x. Shift: 0.01x (Alt+wheel over the playfield)");
            if let Some(spacing) = typed {
                editor.set_spacing(spacing);
            } else if step != 0 {
                let size = if ui.input(|i| i.modifiers.shift) { 0.01 } else { 0.1 };
                editor.set_spacing(editor.spacing() + f64::from(step) * size);
            }
            light_up(ui, behind, left, light[2]);
            separator(ui);
            ui.min_rect().right()
        });
        // What was changed in the bar itself does not need to light up.
        self.chips.seen = Chips::values(editor);
        shown.inner
    }

    /// The values of the timing lines at the current time. Returns where they start.
    fn timing_values(&mut self, ui: &mut egui::Ui, area: Rect) -> f32 {
        let Some(editor) = &self.tab.editor else { return area.right() };
        let time = editor.time;
        let is_kiai = Value::Kiai.at(editor, time) == "On";
        let two = |v: Value| v.at(editor, time).parse::<f64>().map_or("–".into(), |n| format!("{n:.2}"));
        let bpm = Value::Bpm.at(editor, time).parse::<f64>();
        let bpm = bpm.map_or("–".into(), |n| ((n * 100.0).round() / 100.0).to_string());
        let sounds = Value::SampleSet.at(editor, time);
        let sounds = sounds.strip_suffix(" 0").unwrap_or(&sounds).to_string();
        // From right to left. The widths are constant, so that nothing moves during playback.
        let values = [
            (Value::Kiai, Some(Icon::Star), String::new(), 24.0),
            (Value::Volume, Some(Icon::Volume), format!("{}%", Value::Volume.at(editor, time)), 56.0),
            (Value::SampleSet, Some(Icon::Audio), sounds, 78.0),
            (Value::Meter, None, format!("{}/4", Value::Meter.at(editor, time)), 34.0),
            (Value::Bpm, None, format!("{bpm} BPM"), 82.0),
            (Value::Velocity, None, format!("SV {}x", two(Value::Velocity)), 68.0),
        ];
        let layout = Layout::right_to_left(Align::Center);
        let mut chosen = Chosen::Nothing;
        let start = ui.scope_builder(egui::UiBuilder::new().max_rect(area).layout(layout), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (value, symbol, text, width) in values {
                let colour = match (value, is_kiai) {
                    (Value::Kiai, true) => layout::colours(ui.ctx()).legible(KIAI),
                    (Value::Kiai, false) => layout::colours(ui.ctx()).dim.gamma_multiply(0.6),
                    _ => layout::colours(ui.ctx()).text,
                };
                let id = Id::unique(value);
                let response = labelled(ui, id, symbol, &text, width, colour);
                let state = if value != Value::Kiai {
                    ""
                } else if is_kiai {
                    ": on"
                } else {
                    ": off"
                };
                let response = response.on_hover_text(format!("{}{state}. Click to change", value.name()));
                chosen = match self.value_popup(&response, value) {
                    Chosen::Nothing => chosen,
                    new => new,
                };
            }
            ui.min_rect().left()
        });
        match chosen {
            Chosen::Nothing => {}
            Chosen::Window => self.run(Action::TimingWindow, ui.ctx()),
            Chosen::Change => self.finish_quick(false),
            Chosen::Add => self.finish_quick(true),
        }
        start.inner - 10.0
    }

    fn value_popup(&mut self, button: &egui::Response, value: Value) -> Chosen {
        let popup = egui::Popup::from_toggle_button_response(button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let is_playing = self.is_playing();
        // `show` counts the click only later.
        if popup.is_open() == button.clicked() {
            if self.quick.as_ref().is_some_and(|q| q.value == value) {
                self.quick = None;
            }
            return Chosen::Nothing;
        }
        let window_key = self.settings.keys.text(&Action::TimingWindow);
        let Some(editor) = &self.tab.editor else { return Chosen::Nothing };
        let new_state = |time: i32| {
            let text = value.at(editor, f64::from(time));
            Quick { value, before: text.clone(), text, time, is_focused: false }
        };
        let is_new = self.quick.as_ref().is_none_or(|q| q.value != value);
        let now = timing::to_object_time(editor.time);
        let quick = match self.quick.take() {
            Some(quick) if !is_new => self.quick.insert(quick),
            // A running song would never stop at a beat by itself.
            _ => self.quick.insert(new_state(if is_playing { editor.placement_time() } else { now })),
        };
        // Follows when the user seeks, but not a running song.
        if !is_playing && quick.time != now {
            if quick.text == quick.before {
                *quick = new_state(now);
            } else {
                quick.time = now;
            }
        }
        let shown = popup.show(|ui| {
            let chosen = show_quick(ui, quick, editor, &window_key);
            if chosen != Chosen::Nothing {
                ui.close();
            }
            chosen
        });
        shown.map_or(Chosen::Nothing, |s| s.inner)
    }

    fn finish_quick(&mut self, new: bool) {
        let (Some(quick), Some(editor)) = (self.quick.take(), &mut self.tab.editor) else { return };
        if self.tab.timing.is_staged() {
            self.message = "Apply or close the changes in the timing window first.".into();
            return;
        }
        // Only what is new, so that a line can go on using the map's sample set.
        let before = quick.value.parse(&quick.before).unwrap_or_default();
        let mut changes = quick.value.parse(&quick.text).unwrap_or_default();
        changes.retain(|c| quick.text != quick.before && !before.contains(c));
        let time = f64::from(quick.time);
        let result = editor.change_line(quick.value.kind(), &changes, time, new);
        self.message = match result {
            Err(e) => e.into(),
            Ok(()) if new => format!("Added a green line at {}.", timestamp(time)),
            Ok(()) => String::new(),
        };
    }

    /// The position of the mouse, the selection and the last message, in the room that is left.
    fn details(&self, ui: &egui::Ui, area: Rect) {
        let painter = ui.painter();
        let layout_text = |text: &str, colour: Color32, width: f32| {
            let mut job =
                egui::text::LayoutJob::simple_singleline(text.into(), FontId::proportional(FONT), colour);
            job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
            painter.layout_job(job)
        };
        let draw = |galley: Arc<egui::Galley>, x: f32| {
            let at = egui::pos2(x, area.center().y - galley.size().y / 2.0);
            painter.galley(at, galley, layout::colours(ui.ctx()).text);
        };
        let mut left = area.left();
        let c = layout::colours(ui.ctx());
        let strong = ui.visuals().strong_text_color();
        let message = layout_text(&self.notice.text, strong, area.width());
        if let Some(editor) = &self.tab.editor {
            let pointer = ui.input(|i| i.pointer.latest_pos()).filter(|p| self.playfield_area.contains(*p));
            let at = pointer.map(|p| View::fit(self.playfield_area).flipped(self.mods.hard_rock).to_osu(p));
            let at = at.map_or(String::new(), |p| format!("{:.0}, {:.0}", p.x, p.y));
            let (selection, tint) = self.selection_text(editor);
            // A message is more important than the values.
            let reserved = if self.notice.text.is_empty() { 0.0 } else { message.size().x + 16.0 };
            let end = area.right() - reserved;
            // The position changes all the time, so its room is constant.
            for (text, colour, width) in
                [(&at, c.text, 62.0), (&selection, tint.map_or(c.text, |t| c.legible(t)), 0.0)]
            {
                if end - left < 20.0 {
                    break;
                }
                let galley = layout_text(text, colour, end - left);
                let used = galley.size().x.max(width);
                draw(galley, left);
                left += used + 14.0;
            }
        }
        // In the middle of the window if there is room.
        let width = message.size().x;
        let middle = ui.max_rect().center().x - width / 2.0;
        let x = middle.min(area.right() - width).max(left.min(area.right() - width));
        let at = egui::pos2(x, area.center().y - message.size().y / 2.0);
        painter
            .add(egui::epaint::TextShape::new(at, message, strong).with_opacity_factor(self.notice.opacity));
    }
}

/// Colours what was drawn since `left`, behind it.
fn light_up(ui: &egui::Ui, behind: egui::layers::ShapeIdx, left: f32, light: f32) {
    if light > 0.0 {
        let y = ui.max_rect().center().y;
        let rect = Rect::from_x_y_ranges(left..=ui.cursor().left(), y - 11.0..=y + 11.0);
        let colour = layout::colours(ui.ctx()).accent.gamma_multiply(0.6 * light);
        ui.painter().set(behind, egui::Shape::rect_filled(rect, 4.0, colour));
    }
}

fn separator(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(13.0, HEIGHT), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.shrink(3.0).y_range(),
        Stroke::new(1.0, layout::colours(ui.ctx()).line),
    );
}

fn icon(ui: &mut egui::Ui, icon: Icon, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, HEIGHT), Sense::hover());
    icon.paint(ui.painter(), rect.center(), colour);
}

/// A button with an icon, a text or both.
fn labelled(
    ui: &mut egui::Ui,
    id: Id,
    symbol: Option<Icon>,
    text: &str,
    width: f32,
    colour: Color32,
) -> egui::Response {
    let (rect, response) = entry::flat(ui, id, vec2(width, HEIGHT));
    let galley = ui.painter().layout_no_wrap(text.into(), FontId::proportional(FONT), colour);
    let room = if symbol.is_some() { if text.is_empty() { 16.0 } else { 18.0 } } else { 0.0 };
    let left = rect.center().x - (room + galley.size().x) / 2.0;
    if let Some(symbol) = symbol {
        symbol.paint(ui.painter(), egui::pos2(left + 8.0, rect.center().y), colour);
    }
    let at = egui::pos2(left + room, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, colour);
    response
}

/// A value that opens a list to choose another one. `row` gives the text of each, and whether
/// it is the current one.
fn list<T: Copy>(
    ui: &mut egui::Ui,
    id: Id,
    text: &str,
    width: f32,
    hint: &str,
    values: &[T],
    row: impl Fn(&T) -> (String, bool),
) -> Option<T> {
    let button =
        labelled(ui, id.with("list"), None, text, width, layout::colours(ui.ctx()).text).on_hover_text(hint);
    let shown = egui::Popup::menu(&button).show(|ui| {
        let mut chosen = None;
        for value in values {
            let (text, is_current) = row(value);
            if ui.selectable_label(is_current, text).clicked() {
                chosen = Some(*value);
                ui.close();
            }
        }
        chosen
    });
    shown?.inner
}

/// The number of the custom sample set.
fn show_number(ui: &mut egui::Ui, number: &mut String) {
    let row = ui.horizontal(|ui| {
        ui.label("Custom set");
        let id = Id::unique("custom set");
        let mut step = entry::step_button(ui, id, false, "1");
        let edit = egui::TextEdit::singleline(number).id(id).desired_width(40.0);
        let field = ui.add(edit.align(egui::Align2::CENTER_CENTER));
        let current = entry::whole(number, "", CUSTOM_SETS);
        if current.is_err() {
            entry::mark_wrong(ui, &field);
        }
        step += entry::step_button(ui, id, true, "1");
        if let Ok(n) = current
            && step != 0
        {
            *number = (n + step).clamp(*CUSTOM_SETS.start(), *CUSTOM_SETS.end()).to_string();
        }
        let meaning = match number.trim() {
            "0" => "osu! default",
            "1" => "the map's files",
            _ => "with this number",
        };
        ui.label(RichText::new(meaning).weak());
    });
    row.response.on_hover_text(
        "Which hitsound files are used:\n0: the default ones, not the map's\n1: those like soft-hitclap.wav\n2 and up: those like soft-hitclap2.wav",
    );
}

/// The content of a popup.
fn show_quick(ui: &mut egui::Ui, quick: &mut Quick, editor: &Editor, window_key: &str) -> Chosen {
    ui.set_width(250.0);
    let (value, time) = (quick.value, f64::from(quick.time));
    let line = editor.line_for(value.kind(), time);
    let at = timestamp(time);
    ui.strong(value.name());
    let theme = layout::colours(ui.ctx());
    let (colour, text) = match line {
        Some(p) if p.uninherited => {
            (theme.legible(timing_table::RED), format!("From the red line at {}", timestamp(p.time)))
        }
        Some(p) => {
            (theme.legible(timing_table::GREEN), format!("From the green line at {}", timestamp(p.time)))
        }
        None => (theme.dim, "No green line is in effect here".into()),
    };
    ui.label(RichText::new(text).small().color(colour));
    ui.add_space(2.0);

    // Before the field, which would take the key.
    let pressed = |ui: &egui::Ui, m| ui.input_mut(|i| i.consume_key(m, Key::Enter));
    let (adds, enters) = (pressed(ui, Modifiers::SHIFT), pressed(ui, Modifiers::NONE));
    let choices: &[&str] = match value {
        Value::SampleSet => &["Normal", "Soft", "Drum"],
        Value::Kiai => &["On", "Off"],
        _ => &[],
    };
    if choices.is_empty() {
        ui.horizontal(|ui| {
            let id = Id::unique("quick value");
            let mut step = entry::step_button(ui, id, false, &value.step().to_string());
            // At first egui only measures the popup, and its fields cannot take keys.
            if !quick.is_focused && !ui.is_sizing_pass() {
                quick.is_focused = true;
                entry::focus(ui.ctx(), id, &quick.text);
            }
            let edit = egui::TextEdit::singleline(&mut quick.text).id(id).desired_width(70.0);
            let field = ui.add(edit.align(egui::Align2::CENTER_CENTER));
            if value.parse(&quick.text).is_err() {
                entry::mark_wrong(ui, &field);
            }
            step += entry::step_button(ui, id, true, &value.step().to_string());
            ui.label(match value {
                Value::Velocity => "x",
                Value::Bpm => "BPM",
                Value::Meter => "/ 4",
                _ => "%",
            });
            let current = quick.text.trim().replace(',', ".").parse::<f64>();
            if let Ok(n) = current.or(quick.before.parse())
                && step != 0
            {
                let new = ((n + f64::from(step) * value.step()) * 1000.0).round() / 1000.0;
                // Past the end of the range, it stays where it is.
                if value.parse(&new.to_string()).is_ok() {
                    quick.text = new.to_string();
                }
            }
        });
    } else {
        let (chosen, number) = quick.text.split_once(' ').unwrap_or((&quick.text, ""));
        let (mut chosen, mut number) = (chosen.to_string(), number.to_string());
        ui.horizontal(|ui| {
            for choice in choices {
                if ui.selectable_label(chosen == *choice, *choice).clicked() {
                    chosen = (*choice).into();
                }
            }
        });
        if value == Value::SampleSet {
            show_number(ui, &mut number);
            chosen = format!("{chosen} {}", number.trim());
        }
        quick.text = chosen;
    }
    let error = value.parse(&quick.text).err().filter(|_| quick.text != quick.before);
    // Always there, so that the buttons do not move.
    ui.label(RichText::new(error.as_deref().unwrap_or("")).small().color(ui.visuals().error_fg_color));

    let is_free = |p: &osu_core::beatmap::TimingPoint| p.uninherited || p.time != time;
    let can_change = error.is_none() && line.is_some();
    let can_add = error.is_none() && value.can_be_added() && editor.map().timing_points.iter().all(is_free);
    let mut chosen = Chosen::Nothing;
    ui.vertical_centered_justified(|ui| {
        let change = egui::Button::new("Change this line").shortcut_text("Enter");
        let hint = "Changes this line, and so everything up to the next one";
        if ui.add_enabled(can_change, change).on_hover_text(hint).clicked() || (enters && can_change) {
            chosen = Chosen::Change;
        }
        if value.can_be_added() {
            let keys = if can_change { "Shift+Enter" } else { "Enter" };
            let add = egui::Button::new(format!("New line at {at}")).shortcut_text(keys);
            let button = ui.add_enabled(can_add, add);
            let button = button.on_hover_text("Leaves everything before this time as it is");
            let button = button.on_disabled_hover_text("There already is a green line at this time");
            if button.clicked() || (can_add && (adds || (enters && !can_change))) {
                chosen = Chosen::Add;
            }
        }
        let all = egui::Button::new(RichText::new("All timing lines…").weak()).frame(false);
        if ui.add(all.shortcut_text(window_key)).clicked() {
            chosen = Chosen::Window;
        }
    });
    chosen
}
