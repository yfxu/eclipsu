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
                painter.circle(at(-4.0, 3.5), 3.4, Color32::BLACK, Stroke::new(1.6, colour));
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
            Self::Error => drop(painter.circle_filled(centre, 4.5, colour)),
        }
    }
}
