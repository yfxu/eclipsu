//! Pens to draw on the playfield with, for guides and ideas. A drawing belongs to its tab, never to
//! the map, and is gone when the tab is closed.

use egui::{Color32, Painter, Pos2, Shape, Stroke, Ui, vec2};
use osu_core::beatmap::path::{Vec2, segment_distance};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pen {
    /// The mouse edits the map as always.
    Off,
    #[default]
    Brush,
    Line,
    /// A line that is bent afterwards.
    Curve,
}

/// Something that was drawn, in osu! pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub points: Vec<Vec2>,
    colour: Color32,
    width: f32,
}

/// What is being drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    None,
    /// The button is held. The last of the drawings is the one that changes.
    Drawing,
    /// Both ends of a curve are there, and the mouse bends it until the next click.
    Bending(Vec2, Vec2),
}

pub struct Pens {
    /// Whether the window with the pens is open. The drawings stay when it is closed.
    pub open: bool,
    pen: Pen,
    colour: Color32,
    width: f32,
    drawings: Vec<Drawn>,
    step: Step,
}

const COLOURS: [Color32; 6] = [
    Color32::from_rgb(255, 70, 70),
    Color32::from_rgb(255, 210, 60),
    Color32::from_rgb(80, 220, 100),
    Color32::from_rgb(70, 170, 255),
    Color32::WHITE,
    Color32::BLACK,
];

impl Default for Pens {
    fn default() -> Self {
        Self {
            open: false,
            pen: Pen::default(),
            colour: COLOURS[0],
            width: 4.0,
            drawings: vec![],
            step: Step::None,
        }
    }
}

/// A curve from `a` to `b` that goes through `middle` halfway.
fn bent(a: Vec2, middle: Vec2, b: Vec2) -> Vec<Vec2> {
    const STEPS: usize = 40;
    let control = middle * 2.0 - (a + b) * 0.5;
    let at = |t: f32| a * ((1.0 - t) * (1.0 - t)) + control * (2.0 * t * (1.0 - t)) + b * (t * t);
    (0..=STEPS).map(|i| at(i as f32 / STEPS as f32)).collect()
}

impl Pens {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.step = Step::None;
    }

    /// Whether the mouse draws, and does not edit the map.
    pub fn is_drawing(&self) -> bool {
        self.open && self.pen != Pen::Off
    }

    #[cfg(test)]
    pub fn drawings(&self) -> &[Drawn] {
        &self.drawings
    }

    /// Follows the mouse. `pixel` is the size of a point on the screen in osu! pixels. The right
    /// button removes what is under the mouse.
    pub fn draw(&mut self, at: Vec2, pressed: bool, down: bool, remove: bool, pixel: f32) {
        if remove {
            self.step = Step::None;
            let near = |d: &Drawn| {
                let distance = |w: &[Vec2]| segment_distance(at, w[0], w[1]).0;
                let nearest = d.points.windows(2).map(distance).fold(f32::MAX, f32::min);
                nearest.min(d.points[0].distance(at)) <= d.width / 2.0 + 5.0 * pixel
            };
            if let Some(i) = self.drawings.iter().rposition(near) {
                self.drawings.remove(i);
            }
            return;
        }
        if let Step::Bending(a, b) = self.step {
            if let Some(last) = self.drawings.last_mut() {
                last.points = bent(a, at, b);
            }
            if pressed {
                self.step = Step::None;
            }
            return;
        }
        if pressed {
            self.drawings.push(Drawn { points: vec![at], colour: self.colour, width: self.width });
            self.step = Step::Drawing;
        }
        let Some(last) = self.drawings.last_mut().filter(|_| self.step == Step::Drawing) else { return };
        let (first, end) = (last.points[0], last.points[last.points.len() - 1]);
        if self.pen != Pen::Brush {
            last.points = vec![first, at];
        } else if end.distance(at) >= pixel {
            last.points.push(at);
        }
        if !down {
            self.release(pixel);
        }
    }

    /// Whether the button is held to draw.
    pub fn is_held(&self) -> bool {
        self.step == Step::Drawing
    }

    /// Ends what is drawn when the button is no longer held.
    pub fn release(&mut self, pixel: f32) {
        let Some(last) = self.drawings.last().filter(|_| self.is_held()) else { return };
        let (first, end) = (last.points[0], last.points[last.points.len() - 1]);
        // A click without moving makes a dot, but no curve.
        let is_curve = self.pen == Pen::Curve && first.distance(end) > 3.0 * pixel;
        self.step = if is_curve { Step::Bending(first, end) } else { Step::None };
    }

    pub fn paint(&self, painter: &Painter, to_screen: impl Fn(Vec2) -> Pos2, scale: f32) {
        for d in &self.drawings {
            let points: Vec<Pos2> = d.points.iter().map(|&p| to_screen(p)).collect();
            let width = (d.width * scale).max(1.0);
            // Round ends.
            for at in [points[0], points[points.len() - 1]] {
                painter.circle_filled(at, width / 2.0, d.colour);
            }
            if points.len() > 1 {
                painter.add(Shape::line(points, Stroke::new(width, d.colour)));
            }
        }
    }

    /// Shows the window if it is open. `corner` is where its right upper corner is at first.
    pub fn show(&mut self, ctx: &egui::Context, corner: Pos2) {
        let mut open = self.open;
        let window = egui::Window::new("Draw").id(super::Popup::Pens.id()).open(&mut open);
        let window = window.pivot(egui::Align2::RIGHT_TOP).default_pos(corner);
        window.collapsible(false).resizable(false).show(ctx, |ui| self.contents(ui));
        self.open = open;
    }

    fn contents(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (pen, name, hint) in [
                (Pen::Off, "Edit map", "The mouse edits the map as always. The drawing stays"),
                (Pen::Brush, "Brush", "Draw by hand. The right button removes a line"),
                (Pen::Line, "Line", "Drag from one end to the other"),
                (Pen::Curve, "Curve", "Drag from one end to the other, then bend it and click"),
            ] {
                if ui.selectable_label(self.pen == pen, name).on_hover_text(hint).clicked() {
                    (self.pen, self.step) = (pen, Step::None);
                }
            }
        });
        ui.horizontal(|ui| {
            for colour in COLOURS {
                let (rect, response) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::click());
                let c = crate::layout::colours(ui.ctx());
                ui.painter().circle(rect.center(), 7.0, colour, (1.0, c.dim));
                if self.colour == colour {
                    ui.painter().circle_stroke(rect.center(), 9.5, (1.5, c.strong));
                }
                if response.clicked() {
                    self.colour = colour;
                }
            }
            ui.color_edit_button_srgba(&mut self.colour).on_hover_text("Another colour");
        });
        ui.add(egui::Slider::new(&mut self.width, 1.0..=30.0).max_decimals(0).text("Width"));
        ui.horizontal(|ui| {
            let has_some = !self.drawings.is_empty();
            if ui.add_enabled(has_some, egui::Button::new("Undo")).on_hover_text("The last line").clicked() {
                self.drawings.pop();
                self.step = Step::None;
            }
            if ui.add_enabled(has_some, egui::Button::new("Clear")).clicked() {
                self.drawings.clear();
                self.step = Step::None;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_go_through_the_mouse() {
        let v = Vec2::new;
        let mut pens = Pens { pen: Pen::Curve, ..Pens::default() };
        pens.draw(v(0.0, 0.0), true, true, false, 1.0);
        pens.draw(v(100.0, 0.0), false, false, false, 1.0);
        pens.draw(v(50.0, 40.0), true, true, false, 1.0);
        pens.draw(v(500.0, 400.0), false, false, false, 1.0);
        assert_eq!(pens.drawings.len(), 1);
        let points = &pens.drawings[0].points;
        assert_eq!((points[0], points[20], points[40]), (v(0.0, 0.0), v(50.0, 40.0), v(100.0, 0.0)));
        // The right button only removes what it is on.
        pens.draw(v(50.0, 0.0), false, false, true, 1.0);
        assert_eq!(pens.drawings.len(), 1);
        pens.draw(v(50.0, 38.0), false, false, true, 1.0);
        assert!(pens.drawings.is_empty());
    }
}
