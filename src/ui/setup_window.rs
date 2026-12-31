//! The song setup window. Its changes are staged until they are applied.

use super::STAGED;
use super::field::Field;
use egui::{Ui, vec2};
use osu_core::beatmap::Setup;
use osu_core::beatmap::colours::DEFAULT;
use osu_core::beatmap::setup::MAX_COLOURS;
use osu_core::editor::Editor;

const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 250.0;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    General,
    Difficulty,
    Colours,
    Design,
}

/// Settings being edited, and what they were in the map.
struct Draft {
    base: Setup,
    setup: Setup,
}

#[derive(Default)]
pub struct SetupWindow {
    pub open: bool,
    tab: Tab,
    draft: Option<Draft>,
    resnap_lengths: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Apply,
    Close,
}

impl SetupWindow {
    /// Whether there are changes that closing the window would lose.
    pub fn is_staged(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| d.setup != d.base)
    }

    /// Closes the window without applying anything.
    pub fn close(&mut self) {
        (self.open, self.draft) = (false, None);
    }

    /// Returns whether the map changed.
    pub fn apply(&mut self, editor: &mut Editor) -> bool {
        let Some(draft) = self.draft.take() else { return false };
        editor.apply_setup(&draft.base, &draft.setup, self.resnap_lengths)
    }

    /// What is staged, or the map's own setup.
    fn take_draft(&mut self, editor: &Editor) -> Draft {
        let staged = self.is_staged();
        self.draft.take().filter(|_| staged).unwrap_or_else(|| {
            let base = editor.map().setup();
            Draft { setup: base.clone(), base }
        })
    }

    pub fn show(&mut self, ctx: &egui::Context, editor: &Editor, corner: egui::Pos2) -> Option<Request> {
        let mut draft = self.take_draft(editor);
        let mut open = true;
        let window =
            egui::Window::new("Song setup").id(super::Popup::Setup.id()).open(&mut open).default_pos(corner);
        let shown = window.collapsible(false).resizable(false).show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.horizontal(|ui| self.show_tabs(ui));
            ui.separator();
            // The same height for all tabs, so that the buttons stay in place.
            ui.allocate_ui(vec2(WIDTH, HEIGHT), |ui| {
                ui.set_min_height(HEIGHT);
                self.show_fields(ui, &mut draft.setup, editor);
            });
            ui.separator();
            ui.horizontal(|ui| finish_buttons(ui, &draft)).inner
        });
        self.draft = Some(draft);
        if open { shown?.inner? } else { Some(Request::Close) }
    }

    /// Shows the same in the lower panel, side by side because there is little height.
    pub fn show_attached(&mut self, ui: &mut Ui, editor: &Editor) -> Option<Request> {
        let mut draft = self.take_draft(editor);
        let mut request = None;
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(90.0);
                self.show_tabs(ui);
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(WIDTH + 12.0);
                let area = egui::ScrollArea::vertical().id_salt(self.tab as u8).auto_shrink([false, false]);
                area.max_height(height).show(ui, |ui| self.show_fields(ui, &mut draft.setup, editor));
            });
            ui.separator();
            ui.vertical(|ui| request = finish_buttons(ui, &draft));
        });
        self.draft = Some(draft);
        request
    }

    fn show_tabs(&mut self, ui: &mut Ui) {
        for (tab, name) in [
            (Tab::General, "General"),
            (Tab::Difficulty, "Difficulty"),
            (Tab::Colours, "Colours"),
            (Tab::Design, "Design"),
        ] {
            ui.selectable_value(&mut self.tab, tab, name);
        }
    }

    fn show_fields(&mut self, ui: &mut Ui, setup: &mut Setup, editor: &Editor) {
        egui::Grid::new(self.tab as u8).num_columns(2).show(ui, |ui| match self.tab {
            Tab::General => general(ui, setup),
            Tab::Difficulty => difficulty(ui, setup, &mut self.resnap_lengths, editor.divisor),
            Tab::Colours => colours(ui, setup),
            Tab::Design => design(ui, setup),
        });
    }
}

fn finish_buttons(ui: &mut Ui, draft: &Draft) -> Option<Request> {
    let mut request = None;
    // Always enabled: a click on it also ends typing in a field, which may be the first change.
    for (name, value) in [("Apply", Request::Apply), ("Close", Request::Close)] {
        if ui.add(egui::Button::new(name).min_size(vec2(80.0, 26.0))).clicked() {
            request = Some(value);
        }
    }
    if draft.setup != draft.base {
        ui.colored_label(crate::layout::colours(ui.ctx()).legible(STAGED), "Changes are staged.");
    }
    request
}

fn general(ui: &mut Ui, s: &mut Setup) {
    name(ui, "Artist", &mut s.artist, &mut s.romanised_artist);
    name(ui, "Title", &mut s.title, &mut s.romanised_title);
    for (label, value) in [
        ("Beatmap creator", &mut s.creator),
        ("Difficulty name", &mut s.version),
        ("Source", &mut s.source),
        ("Tags", &mut s.tags),
    ] {
        ui.label(label);
        text(ui, value, true);
        ui.end_row();
    }
}

fn text(ui: &mut Ui, value: &mut String, enabled: bool) -> bool {
    ui.add_enabled(enabled, egui::TextEdit::singleline(value).desired_width(290.0)).changed()
}

/// A name and its romanised form, which only differs if the name needs it.
fn name(ui: &mut Ui, label: &str, original: &mut String, romanised: &mut String) {
    ui.label(label);
    if text(ui, original, true) && original.is_ascii() {
        romanised.clone_from(original);
    }
    ui.end_row();
    ui.label(format!("Romanised {}", label.to_lowercase()));
    // Also possible if the map already has two different names.
    if text(ui, romanised, !original.is_ascii() || original != romanised) {
        romanised.retain(|c| c.is_ascii());
    }
    ui.end_row();
}

fn number(ui: &mut Ui, label: &str, hint: &str, value: &mut f64, field: Field) {
    ui.label(label).on_hover_text(hint);
    if let Some(new) = field.show(ui, label, *value, false) {
        *value = new;
    }
    ui.end_row();
}

fn difficulty(ui: &mut Ui, s: &mut Setup, resnap_lengths: &mut bool, divisor: u32) {
    let field = || Field { range: 0.0..=10.0, decimals: 1, suffix: "", speed: 0.05 };
    number(ui, "HP drain rate", "HP", &mut s.hp, field());
    number(ui, "Circle size", "CS. Stable's editor allows 2 to 7.", &mut s.cs, field());
    number(ui, "Approach rate", "AR", &mut s.ar, field());
    number(ui, "Overall difficulty", "OD", &mut s.od, field());
    let velocity = Field { range: 0.4..=3.6, decimals: 2, suffix: "", speed: 0.01 };
    let hint = "Base slider velocity, in hundreds of osu! pixels per beat.";
    number(ui, "Slider velocity", hint, &mut s.slider_multiplier, velocity);
    let ticks = Field { range: 0.5..=8.0, decimals: 2, suffix: "", speed: 0.05 };
    number(ui, "Slider tick rate", "Slider ticks per beat", &mut s.tick_rate, ticks);
    let leniency = Field { range: 0.0..=1.0, decimals: 1, suffix: "", speed: 0.01 };
    let hint = "How far apart in time objects in one place are still stacked.";
    number(ui, "Stack leniency", hint, &mut s.stack_leniency, leniency);
    ui.label("");
    ui.checkbox(resnap_lengths, format!("Snap slider lengths to 1/{divisor} when applying"))
        .on_hover_text("Only if the slider velocity changes. Otherwise sliders keep their length.");
    ui.end_row();
}

fn colours(ui: &mut Ui, s: &mut Setup) {
    let mut custom = s.colours.is_some();
    ui.label("Custom colours");
    if ui.checkbox(&mut custom, "").changed() {
        s.colours = custom.then(|| DEFAULT.to_vec());
    }
    ui.end_row();
    let Some(colours) = &mut s.colours else {
        ui.label("");
        ui.weak("The player's skin decides the colours.");
        ui.end_row();
        return;
    };
    for (i, colour) in colours.iter_mut().enumerate() {
        ui.label(format!("Combo {}", i + 1));
        ui.color_edit_button_srgb(colour);
        ui.end_row();
    }
    ui.label("");
    ui.horizontal(|ui| {
        let add = ui.add_enabled(colours.len() < MAX_COLOURS, egui::Button::new("Add colour"));
        if add.clicked() {
            colours.push([255, 255, 255]);
        }
        // Stable does not allow a single colour.
        let remove = ui.add_enabled(colours.len() > 2, egui::Button::new("Remove last"));
        if remove.clicked() {
            colours.pop();
        }
    });
    ui.end_row();
}

fn design(ui: &mut Ui, s: &mut Setup) {
    ui.label("Countdown");
    let names = ["Off", "Normal", "Half speed", "Double speed"];
    let current = usize::try_from(s.countdown).ok().and_then(|i| names.get(i)).unwrap_or(&"Unknown");
    egui::ComboBox::from_id_salt("countdown").selected_text(*current).show_ui(ui, |ui| {
        for (i, name) in (0..).zip(names) {
            ui.selectable_value(&mut s.countdown, i, name);
        }
    });
    ui.end_row();
    for (label, value) in [
        ("Widescreen support", &mut s.widescreen),
        ("Letterbox during breaks", &mut s.letterbox),
        ("Epilepsy warning", &mut s.epilepsy_warning),
    ] {
        ui.label(label);
        ui.checkbox(value, "");
        ui.end_row();
    }
}
