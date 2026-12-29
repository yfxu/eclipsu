//! The dialogs for rotating and scaling by any amount. The result is shown right away.

use egui::{Ui, vec2};
use osu_core::beatmap::ObjectId;
use osu_core::editor::{Editor, Origin, Previews, Transform, is_outside};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rotate,
    Scale,
}

/// Everything the result depends on.
#[derive(Clone, PartialEq)]
struct Input {
    transform: Transform,
    revision: u64,
    divisor: u32,
    selection: BTreeSet<ObjectId>,
}

pub struct TransformWindow {
    pub kind: Kind,
    degrees: f64,
    scale: f64,
    /// Whether scaling changes the width and the height.
    axes: (bool, bool),
    origin: Origin,
    result: Option<(Input, Previews)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Apply,
    Close,
}

impl TransformWindow {
    pub fn new(kind: Kind) -> Self {
        let origin = Origin::default();
        Self { kind, degrees: 0.0, scale: 1.0, axes: (true, true), origin, result: None }
    }

    pub fn transform(&self) -> Transform {
        let origin = self.origin;
        let scale = |on| if on { self.scale } else { 1.0 };
        match self.kind {
            Kind::Rotate => Transform::Rotate { degrees: self.degrees, origin },
            Kind::Scale => Transform::Scale { x: scale(self.axes.0), y: scale(self.axes.1), origin },
        }
    }

    /// The selection as it would become.
    pub fn previews(&self) -> Option<&Previews> {
        self.result.as_ref().map(|(_, previews)| previews)
    }

    /// Brings the result up to date.
    pub fn update(&mut self, editor: &Editor) {
        let input = Input {
            transform: self.transform(),
            revision: editor.revision(),
            divisor: editor.divisor,
            selection: editor.selection().clone(),
        };
        if self.result.as_ref().is_none_or(|(old, _)| *old != input) {
            let previews = editor.transformed(input.transform);
            self.result = Some((input, previews));
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, editor: &Editor, corner: egui::Pos2) -> Option<Request> {
        let mut open = true;
        let title = match self.kind {
            Kind::Rotate => "Rotate by",
            Kind::Scale => "Scale by",
        };
        let window =
            egui::Window::new(title).id(super::Popup::Transform.id()).open(&mut open).default_pos(corner);
        let shown = window.collapsible(false).resizable(false).show(ctx, |ui| self.contents(ui, editor));
        if open { shown?.inner? } else { Some(Request::Close) }
    }

    fn contents(&mut self, ui: &mut Ui, editor: &Editor) -> Option<Request> {
        ui.spacing_mut().slider_width = 200.0;
        match self.kind {
            Kind::Rotate => {
                ui.add(egui::Slider::new(&mut self.degrees, -180.0..=180.0).max_decimals(1).suffix("°"))
                    .on_hover_text("Clockwise. Negative angles turn anticlockwise.");
            }
            Kind::Scale => {
                // Typing can go further than the slider.
                let slider = egui::Slider::new(&mut self.scale, 0.1..=2.0).max_decimals(3).suffix("x");
                ui.add(slider.clamping(egui::SliderClamping::Never));
                self.scale = self.scale.clamp(0.01, 10.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.axes.0, "Width");
                    ui.checkbox(&mut self.axes.1, "Height");
                });
            }
        }
        ui.horizontal(|ui| {
            ui.label("Around the centre of the");
            ui.radio_value(&mut self.origin, Origin::Playfield, "playfield");
            ui.radio_value(&mut self.origin, Origin::Selection, "selection");
        });
        self.update(editor);
        let outside = self.previews().is_some_and(|p| p.iter().any(|p| is_outside(p.object.pos)));
        ui.label(match editor.selection().is_empty() {
            true => "Nothing is selected.",
            false if outside => "Some objects are outside the playfield.",
            false => "",
        });
        let mut request = None;
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("OK").min_size(vec2(80.0, 26.0))).clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                request = Some(Request::Apply);
            }
            if ui.add(egui::Button::new("Cancel").min_size(vec2(80.0, 26.0))).clicked() {
                request = Some(Request::Close);
            }
        });
        request
    }
}
