//! Small icons, drawn from shapes so that they do not depend on a font.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Select,
    Circle,
    Slider,
    Spinner,
    Play,
    Pause,
    /// Three lines, for a hidden panel.
    Lines,
    Closed,
    Open,
    Difficulty,
    Audio,
    Image,
    File,
    Warning,
    Error,
    /// A list with a tick, for AiMod.
    Check,
    /// An arrow out of a box.
    Export,
    Folder,
    Volume,
    Star,
    Grid,
    /// Two circles with a distance between them.
    Spacing,
}

impl Icon {
    /// Draws the icon in the middle of a square of 16 points.
    pub fn paint(self, painter: &Painter, centre: Pos2, colour: Color32) {
        let at = |x: f32, y: f32| centre + vec2(x, y);
        let thin = Stroke::new(1.2, colour);
        let fill = |points: Vec<Pos2>| Shape::convex_polygon(points, colour, Stroke::NONE);
        match self {
            Self::Select => {
                painter.add(fill(vec![at(-4.0, -7.0), at(5.5, 2.0), at(-4.0, 6.0)]));
                painter.line_segment([at(0.0, 2.0), at(2.5, 7.5)], Stroke::new(2.0, colour));
            }
            Self::Circle => drop(painter.circle_stroke(centre, 6.0, Stroke::new(1.8, colour))),
            Self::Slider => {
                painter.line_segment([at(-3.0, 3.0), at(5.0, -3.5)], Stroke::new(6.0, colour));
                painter.circle_filled(at(5.0, -3.5), 3.0, colour);
                let inside = crate::layout::colours(painter.ctx()).field;
                painter.circle(at(-4.0, 3.5), 3.4, inside, Stroke::new(1.6, colour));
            }
            Self::Spinner => {
                painter.circle_stroke(centre, 7.0, thin);
                painter.circle_stroke(centre, 3.8, thin);
                painter.circle_filled(centre, 1.4, colour);
            }
            Self::Play => drop(painter.add(fill(vec![at(-3.5, -5.0), at(5.0, 0.0), at(-3.5, 5.0)]))),
            Self::Pause => {
                for x in [-2.5, 2.5] {
                    painter.rect_filled(Rect::from_center_size(at(x, 0.0), vec2(3.0, 10.0)), 0.0, colour);
                }
            }
            Self::Lines => {
                for y in [-4.0, 0.0, 4.0] {
                    painter.hline(centre.x - 5.0..=centre.x + 5.0, centre.y + y, thin);
                }
            }
            Self::Closed => drop(painter.add(fill(vec![at(-2.0, -3.5), at(3.0, 0.0), at(-2.0, 3.5)]))),
            Self::Open => drop(painter.add(fill(vec![at(-3.5, -2.0), at(3.5, -2.0), at(0.0, 3.0)]))),
            Self::Difficulty => drop(painter.circle_stroke(centre, 3.8, thin)),
            Self::Audio => {
                painter.circle_filled(at(-2.0, 3.5), 2.2, colour);
                painter.line_segment([at(-0.2, 3.5), at(-0.2, -5.0)], thin);
                painter.line_segment([at(-0.2, -5.0), at(3.5, -3.0)], thin);
            }
            Self::Image => {
                let frame = Rect::from_center_size(centre, vec2(11.0, 9.0));
                painter.rect_stroke(frame, 1.0, thin, StrokeKind::Inside);
                painter.add(fill(vec![at(-4.0, 3.5), at(-0.5, -1.0), at(4.0, 3.5)]));
            }
            Self::File => {
                let frame = Rect::from_center_size(centre, vec2(8.0, 10.0));
                painter.rect_stroke(frame, 1.0, thin, StrokeKind::Inside);
                painter.hline(centre.x - 2.0..=centre.x + 2.0, centre.y - 1.0, thin);
                painter.hline(centre.x - 2.0..=centre.x + 2.0, centre.y + 2.0, thin);
            }
            Self::Warning => {
                painter.add(fill(vec![at(0.0, -5.0), at(5.5, 4.5), at(-5.5, 4.5)]));
                painter.line_segment([at(0.0, -1.5), at(0.0, 1.5)], Stroke::new(1.4, Color32::BLACK));
                painter.circle_filled(at(0.0, 3.2), 0.8, Color32::BLACK);
            }
            Self::Check => {
                let frame = Rect::from_center_size(centre, vec2(11.0, 13.0));
                painter.rect_stroke(frame, 1.5, thin, StrokeKind::Inside);
                painter.rect_filled(Rect::from_center_size(at(0.0, -6.0), vec2(5.0, 3.0)), 1.0, colour);
                painter.line(vec![at(-2.8, 0.8), at(-0.8, 3.0), at(3.0, -2.0)], Stroke::new(1.5, colour));
            }
            Self::Export => {
                painter.line(vec![at(-3.0, -1.5), at(-6.0, -1.5), at(-6.0, 6.0), at(6.0, 6.0)], thin);
                painter.line(vec![at(6.0, 6.0), at(6.0, -1.5), at(3.0, -1.5)], thin);
                painter.line_segment([at(0.0, 2.5), at(0.0, -6.0)], Stroke::new(1.4, colour));
                painter.line(vec![at(-2.8, -3.6), at(0.0, -6.6), at(2.8, -3.6)], Stroke::new(1.4, colour));
            }
            Self::Folder => {
                let outline =
                    [(-6.5, 5.0), (-6.5, -4.5), (-2.0, -4.5), (-0.5, -2.8), (6.5, -2.8), (6.5, 5.0)];
                let outline = outline.iter().map(|&(x, y)| at(x, y)).collect();
                painter.add(Shape::closed_line(outline, thin));
            }
            Self::Volume => {
                painter.rect_filled(Rect::from_min_max(at(-6.0, -2.0), at(-3.0, 2.0)), 0.0, colour);
                painter.add(fill(vec![at(-3.5, -2.0), at(0.0, -5.0), at(0.0, 5.0), at(-3.5, 2.0)]));
                for radius in [3.0_f32, 5.8] {
                    let arc = (-4..=4).map(|i| i as f32 * 0.2);
                    let arc = arc.map(|a| at(radius * a.cos(), radius * a.sin())).collect();
                    painter.line(arc, thin);
                }
            }
            Self::Star => {
                let tip = |i: i32, radius: f32| {
                    let angle = (i as f32 * 36.0 - 90.0).to_radians();
                    at(radius * angle.cos(), radius * angle.sin() + 0.5)
                };
                // A star is not convex, so it is made of five kites.
                for i in (0..10).step_by(2) {
                    painter.add(fill(vec![
                        centre + vec2(0.0, 0.5),
                        tip(i - 1, 3.0),
                        tip(i, 6.5),
                        tip(i + 1, 3.0),
                    ]));
                }
            }
            Self::Grid => {
                for i in [-5.0, 0.0, 5.0] {
                    painter.vline(centre.x + i, centre.y - 5.0..=centre.y + 5.0, thin);
                    painter.hline(centre.x - 5.0..=centre.x + 5.0, centre.y + i, thin);
                }
            }
            Self::Spacing => {
                for x in [-5.0, 5.0] {
                    painter.circle_stroke(at(x, 0.0), 2.6, thin);
                }
                painter.hline(centre.x - 1.5..=centre.x + 1.5, centre.y, thin);
            }
            Self::Error => drop(painter.circle_filled(centre, 4.5, colour)),
        }
    }
}
