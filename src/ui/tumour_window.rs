//! The dialog that grows tumours on a slider. The playfield shows the result right away.

use egui::{Slider, SliderClamping, Ui, vec2};
use osu_core::beatmap::ObjectId;
use osu_core::editor::{Editor, Grown, Previews, Side, TumourShape, Tumours};
use std::collections::BTreeSet;

/// Everything the result depends on.
#[derive(Clone, PartialEq)]
struct Input {
    what: Tumours,
    revision: u64,
    divisor: u32,
    selection: BTreeSet<ObjectId>,
}

struct Output {
    input: Input,
    result: Result<Grown, &'static str>,
    previews: Option<Previews>,
}

#[derive(Default)]
pub struct TumourWindow {
    what: Tumours,
    output: Option<Output>,
}

pub enum Request {
    Apply(Box<Grown>),
    Close,
}

impl TumourWindow {
    /// The slider as it would become.
    pub fn previews(&self) -> Option<&Previews> {
        self.output.as_ref()?.previews.as_ref()
    }

    /// Brings the result up to date.
    fn update(&mut self, ctx: &egui::Context, editor: &Editor) {
        let input = Input {
            what: self.what,
            revision: editor.revision(),
            divisor: editor.divisor,
            selection: editor.selection().clone(),
        };
        if self.output.as_ref().is_some_and(|o| o.input == input) {
            return;
        }
        let result = editor.grown(&self.what);
        let previews = result.as_ref().ok().map(|g| g.preview.clone().into());
        self.output = Some(Output { input, result, previews });
        // The playfield was already drawn in this frame.
        ctx.request_repaint();
    }

    pub fn show(&mut self, ctx: &egui::Context, editor: &Editor, corner: egui::Pos2) -> Option<Request> {
        let mut open = true;
        let window = egui::Window::new("Slider tumours")
            .id(super::Popup::Tumours.id())
            .open(&mut open)
            .default_pos(corner);
        let shown = window.collapsible(false).resizable(false).show(ctx, |ui| self.contents(ui, editor));
        if open { shown?.inner? } else { Some(Request::Close) }
    }

    fn contents(&mut self, ui: &mut Ui, editor: &Editor) -> Option<Request> {
        ui.spacing_mut().slider_width = 200.0;
        let what = &mut self.what;
        egui::Grid::new("tumours").num_columns(2).show(ui, |ui| {
            ui.label("Shape");
            ui.horizontal(|ui| {
                for (name, shape) in [
                    ("Triangle", TumourShape::Triangle),
                    ("Square", TumourShape::Square),
                    ("Round", TumourShape::Round),
                ] {
                    ui.selectable_value(&mut what.shape, shape, name);
                }
            });
            ui.end_row();
            ui.label("Side").on_hover_text("In the direction in which the slider is played");
            ui.horizontal(|ui| {
                let sides = [("Both", Side::Alternating), ("Left", Side::Left), ("Right", Side::Right)];
                for (name, side) in sides {
                    ui.selectable_value(&mut what.side, side, name);
                }
            });
            ui.end_row();
            // Typing can go further than the sliders.
            ui.label("Count");
            ui.add(Slider::new(&mut what.count, 1..=30).clamping(SliderClamping::Never));
            what.count = what.count.clamp(1, Tumours::MOST);
            ui.end_row();
            for (name, value, most, hint) in [
                ("Height", &mut what.height, 100.0, "How far they stick out, in osu! pixels"),
                ("Width", &mut what.width, 100.0, "How much of the slider each takes, in osu! pixels"),
            ] {
                ui.label(name).on_hover_text(hint);
                ui.add(Slider::new(value, 0.0..=most).max_decimals(1).clamping(SliderClamping::Never));
                *value = value.clamp(0.0, 1000.0);
                ui.end_row();
            }
            for (name, value) in [("From", &mut what.from), ("To", &mut what.to)] {
                ui.label(name).on_hover_text("The part of the slider that has them");
                let mut percent = *value * 100.0;
                if ui.add(Slider::new(&mut percent, 0.0..=100.0).max_decimals(1).suffix("%")).changed() {
                    *value = percent / 100.0;
                }
                ui.end_row();
            }
        });
        ui.checkbox(&mut what.keep_duration, "Keep the duration by raising the slider velocity")
            .on_hover_text(
                "Uses the green line at the slider, or adds one. Other sliders keep their velocity.",
            );
        self.update(ui.ctx(), editor);
        let result = self.output.as_ref().map(|o| &o.result);
        ui.label(match result {
            Some(Ok(grown)) => match (grown.velocity(), grown.preview.object.slider()) {
                (Some(velocity), _) => format!("Slider velocity {velocity:.2}x"),
                (None, Some(s)) => format!("Length {:.1}", s.length),
                _ => String::new(),
            },
            Some(Err(why)) => why.to_string(),
            None => String::new(),
        });
        let grown = result.and_then(|r| r.as_ref().ok());
        let mut request = None;
        ui.horizontal(|ui| {
            let button = egui::Button::new("Apply").min_size(vec2(80.0, 26.0));
            let is_chosen = ui.add_enabled(grown.is_some(), button).clicked();
            if let Some(grown) = grown
                && (is_chosen || ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                request = Some(Request::Apply(Box::new(grown.clone())));
            }
            if ui.add(egui::Button::new("Cancel").min_size(vec2(80.0, 26.0))).clicked() {
                request = Some(Request::Close);
            }
        });
        request
    }
}
