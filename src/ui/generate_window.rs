//! The dialogs for making a polygon of circles, and for turning a slider into a stream.
//! The playfield shows the circles right away.

use egui::{Slider, SliderClamping, Ui, vec2};
use osu_core::editor::{Editor, Generate, SPACING_RANGE, is_outside};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Polygon,
    Stream,
}

pub struct GenerateWindow {
    kind: Kind,
    corners: u32,
    degrees: f64,
    spacing: f64,
    by_count: bool,
    /// `None` until it is changed. Then it has one circle on every beat snap tick.
    count: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Apply,
    Close,
}

impl GenerateWindow {
    pub fn new(kind: Kind, editor: &Editor) -> Self {
        Self { kind, corners: 3, degrees: 0.0, spacing: editor.spacing(), by_count: true, count: None }
    }

    pub fn what(&self, editor: &Editor) -> Generate {
        match self.kind {
            Kind::Polygon => {
                Generate::Polygon { corners: self.corners, spacing: self.spacing, degrees: self.degrees }
            }
            Kind::Stream if self.by_count => Generate::StreamByCount(self.count(editor)),
            Kind::Stream => Generate::StreamBySpacing(self.spacing),
        }
    }

    fn count(&self, editor: &Editor) -> u32 {
        let (usual, most) = editor.stream_counts().unwrap_or((2, 2));
        self.count.unwrap_or(usual).clamp(2, most)
    }

    pub fn show(&mut self, ctx: &egui::Context, editor: &Editor, corner: egui::Pos2) -> Option<Request> {
        let mut open = true;
        let title = match self.kind {
            Kind::Polygon => "Create polygon circles",
            Kind::Stream => "Convert slider to stream",
        };
        let window =
            egui::Window::new(title).id(super::Popup::Generate.id()).open(&mut open).default_pos(corner);
        let shown = window.collapsible(false).resizable(false).show(ctx, |ui| self.contents(ui, editor));
        if open { shown?.inner? } else { Some(Request::Close) }
    }

    fn contents(&mut self, ui: &mut Ui, editor: &Editor) -> Option<Request> {
        ui.spacing_mut().slider_width = 200.0;
        match self.kind {
            Kind::Polygon => {
                egui::Grid::new("polygon").show(ui, |ui| {
                    ui.label("Points");
                    // Typing can go further than the slider.
                    ui.add(Slider::new(&mut self.corners, 3..=12).clamping(SliderClamping::Never));
                    self.corners = self.corners.clamp(2, 100);
                    ui.end_row();
                    ui.label("Distance snap");
                    self.spacing(ui);
                    ui.end_row();
                    ui.label("Offset angle");
                    ui.add(Slider::new(&mut self.degrees, -180.0..=180.0).max_decimals(1).suffix("°"));
                    ui.end_row();
                });
            }
            Kind::Stream => {
                egui::Grid::new("stream").show(ui, |ui| {
                    ui.radio_value(&mut self.by_count, true, "By object count");
                    let (_, most) = editor.stream_counts().unwrap_or((2, 2));
                    let mut count = self.count(editor);
                    if ui.add_enabled(self.by_count, Slider::new(&mut count, 2..=most)).changed() {
                        self.count = Some(count);
                    }
                    ui.end_row();
                    ui.radio_value(&mut self.by_count, false, "By distance snap");
                    ui.add_enabled_ui(!self.by_count, |ui| self.spacing(ui));
                    ui.end_row();
                });
            }
        }
        let circles = editor.generated(self.what(editor));
        ui.label(match self.kind {
            Kind::Stream if editor.stream_slider().is_none() => "Select one slider.".into(),
            _ if circles.iter().any(|c| is_outside(c.pos)) => {
                "Some circles are outside the playfield.".into()
            }
            _ => format!("{} circles", circles.len()),
        });
        let mut request = None;
        ui.horizontal(|ui| {
            let button = egui::Button::new("OK").min_size(vec2(80.0, 26.0));
            if ui.add_enabled(!circles.is_empty(), button).clicked()
                || (!circles.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                request = Some(Request::Apply);
            }
            if ui.add(egui::Button::new("Cancel").min_size(vec2(80.0, 26.0))).clicked() {
                request = Some(Request::Close);
            }
        });
        request
    }

    fn spacing(&mut self, ui: &mut Ui) {
        ui.add(Slider::new(&mut self.spacing, SPACING_RANGE).max_decimals(2).suffix("x"));
    }
}
