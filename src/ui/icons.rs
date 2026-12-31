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
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    /// Two circles, one of them new.
    Clone,
    SelectAll,
    Delete,
    /// Two arrows in opposite directions.
    Reverse,
    FlipHorizontally,
    FlipVertically,
    QuarterRight,
    QuarterLeft,
    /// An angle.
    Rotate,
    Scale,
    Polygon,
    Stream,
    AddBreak,
    RemoveBreak,
    ResetBreaks,
    NewDifficulty,
    NewMap,
    /// Two sliders that meet.
    Merge,
    /// A line with a bump.
    Tumour,
    Pen,
    /// A clock.
    History,
    /// Timing lines of different heights.
    Timing,
    /// A globe.
    Website,
}

impl Icon {
    /// Draws the icon in the middle of a square of 16 points.
    pub fn paint(self, painter: &Painter, centre: Pos2, colour: Color32) {
        let at = |x: f32, y: f32| centre + vec2(x, y);
        let thin = Stroke::new(1.2, colour);
        let fill = |points: Vec<Pos2>| Shape::convex_polygon(points, colour, Stroke::NONE);
        let bold = Stroke::new(1.5, colour);
        // A plus or a minus.
        let sign = |middle: Pos2, plus: bool| {
            painter.hline(middle.x - 3.0..=middle.x + 3.0, middle.y, bold);
            if plus {
                painter.vline(middle.x, middle.y - 3.0..=middle.y + 3.0, bold);
            }
        };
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
            Self::Undo | Self::Redo => {
                let side = if self == Self::Undo { 1.0 } else { -1.0 };
                // Back along the top, around the end and out at the bottom.
                let bend = (-9..=9).map(|i| (i as f32 * 10.0).to_radians());
                let bend = bend.map(|a| at(side * (2.0 + 3.5 * a.cos()), 1.0 + 3.5 * a.sin()));
                let start = std::iter::once(at(side * -5.0, -2.5));
                painter.line(start.chain(bend).chain([at(side * -2.0, 4.5)]).collect(), bold);
                painter.line(vec![at(side * -2.2, -5.5), at(side * -5.4, -2.5), at(side * -2.2, 0.5)], bold);
            }
            Self::Cut => {
                painter.line_segment([at(-3.0, -6.5), at(2.4, 2.6)], bold);
                painter.line_segment([at(3.0, -6.5), at(-2.4, 2.6)], bold);
                for x in [-3.4, 3.4] {
                    painter.circle_stroke(at(x, 4.4), 2.1, thin);
                }
            }
            Self::Copy => {
                let front = Rect::from_min_max(at(-2.5, -2.5), at(5.5, 6.5));
                painter.rect_stroke(front, 1.0, thin, StrokeKind::Inside);
                let back = [(-4.0, 3.5), (-5.0, 3.5), (-5.0, -6.0), (3.0, -6.0), (3.0, -4.5)];
                painter.line(back.iter().map(|&(x, y)| at(x, y)).collect(), thin);
            }
            Self::Paste => {
                let board = Rect::from_center_size(at(0.0, 0.5), vec2(11.0, 12.5));
                painter.rect_stroke(board, 1.5, thin, StrokeKind::Inside);
                painter.rect_filled(Rect::from_center_size(at(0.0, -5.5), vec2(5.0, 3.0)), 1.0, colour);
                for y in [-0.5, 3.0] {
                    painter.hline(centre.x - 2.5..=centre.x + 2.5, centre.y + y, thin);
                }
            }
            Self::Clone => {
                painter.circle_stroke(at(-2.2, 2.0), 4.0, thin);
                painter.circle_filled(at(2.6, -2.4), 4.0, colour);
            }
            Self::SelectAll => {
                // A dashed frame around everything.
                for i in [-6.0, -1.5, 3.0] {
                    for side in [-6.0, 6.0] {
                        painter.hline(centre.x + i..=centre.x + i + 3.0, centre.y + side, thin);
                        painter.vline(centre.x + side, centre.y + i..=centre.y + i + 3.0, thin);
                    }
                }
                painter.rect_filled(Rect::from_center_size(centre, vec2(6.0, 6.0)), 1.0, colour);
            }
            Self::Delete => {
                painter.line(vec![at(-4.2, -3.0), at(-3.4, 6.2), at(3.4, 6.2), at(4.2, -3.0)], thin);
                painter.hline(centre.x - 5.8..=centre.x + 5.8, centre.y - 3.6, thin);
                painter.line(vec![at(-2.0, -3.8), at(-2.0, -5.8), at(2.0, -5.8), at(2.0, -3.8)], thin);
                for x in [-1.4, 1.4] {
                    painter.vline(centre.x + x, centre.y - 1.0..=centre.y + 4.0, thin);
                }
            }
            Self::Reverse => {
                for side in [-1.0, 1.0] {
                    let y = side * 3.0;
                    painter.line_segment([at(-6.0 * side, y), at(5.5 * side, y)], bold);
                    let tip = [(2.6, -2.6), (5.8, 0.0), (2.6, 2.6)];
                    painter.line(tip.iter().map(|&(x, dy)| at(x * side, y + dy)).collect(), bold);
                }
            }
            Self::FlipHorizontally => {
                painter.vline(centre.x, centre.y - 6.5..=centre.y + 6.5, thin);
                painter.add(fill(vec![at(-2.2, -4.5), at(-2.2, 4.5), at(-7.0, 4.5)]));
                painter.add(Shape::closed_line(vec![at(2.4, -4.0), at(2.4, 4.0), at(6.6, 4.0)], thin));
            }
            Self::FlipVertically => {
                painter.hline(centre.x - 6.5..=centre.x + 6.5, centre.y, thin);
                painter.add(fill(vec![at(-4.5, -2.2), at(-4.5, -7.0), at(4.5, -2.2)]));
                painter.add(Shape::closed_line(vec![at(-4.0, 2.4), at(4.0, 2.4), at(-4.0, 6.6)], thin));
            }
            Self::QuarterRight | Self::QuarterLeft => {
                let side = if self == Self::QuarterRight { 1.0 } else { -1.0 };
                let square = Rect::from_center_size(at(-side * 2.2, 3.0), vec2(6.5, 6.5));
                painter.rect_stroke(square, 0.5, thin, StrokeKind::Inside);
                let arc = (0..=9).map(|i| (-90.0 + i as f32 * 9.0_f32).to_radians());
                let arc = arc.map(|a| at(side * (-1.5 + 6.5 * a.cos()), 1.0 + 6.5 * a.sin()));
                painter.line(arc.collect(), bold);
                painter.line(vec![at(side * 2.2, -1.6), at(side * 4.9, 1.6), at(side * 7.2, -1.8)], bold);
            }
            Self::Rotate => {
                painter.line(vec![at(4.5, -5.5), at(-5.5, 5.0), at(6.5, 5.0)], bold);
                let arc = (0..=6).map(|i| (-46.0 + i as f32 * 7.7_f32).to_radians());
                painter.line(arc.map(|a| at(-5.5 + 7.5 * a.cos(), 5.0 + 7.5 * a.sin())).collect(), thin);
            }
            Self::Scale => {
                painter.rect_filled(Rect::from_min_max(at(-6.0, 1.5), at(-1.5, 6.0)), 0.5, colour);
                painter.line(vec![at(-6.0, -1.0), at(-6.0, -6.0), at(6.0, -6.0), at(6.0, 6.0)], thin);
                painter.line_segment([at(6.0, 6.0), at(1.0, 6.0)], thin);
                painter.line_segment([at(-0.5, 0.5), at(3.3, -3.3)], thin);
                painter.line(vec![at(0.3, -3.3), at(3.3, -3.3), at(3.3, -0.3)], thin);
            }
            Self::Polygon => {
                for i in 0..5 {
                    let angle = (i as f32 * 72.0 - 90.0).to_radians();
                    painter.circle_filled(at(5.4 * angle.cos(), 5.4 * angle.sin() + 0.4), 1.9, colour);
                }
            }
            Self::Stream => {
                for (x, y) in [(-6.0, 4.2), (-3.2, 0.2), (1.0, -2.4), (5.8, -3.2)] {
                    painter.circle_filled(at(x, y), 1.9, colour);
                }
            }
            Self::AddBreak | Self::RemoveBreak | Self::ResetBreaks => {
                // Two objects with a gap between them.
                for x in [-6.0, -2.0] {
                    painter.rect_filled(Rect::from_center_size(at(x, -1.0), vec2(2.2, 9.0)), 0.5, colour);
                }
                match self {
                    Self::ResetBreaks => {
                        let arc = (0..=10).map(|i| (-60.0 + i as f32 * 28.0_f32).to_radians());
                        painter
                            .line(arc.map(|a| at(4.2 + 2.8 * a.cos(), 2.8 + 2.8 * a.sin())).collect(), thin);
                        painter.add(fill(vec![at(3.6, -1.8), at(7.2, -1.2), at(5.4, 1.8)]));
                    }
                    _ => sign(at(4.2, 2.8), self == Self::AddBreak),
                }
            }
            Self::Merge => {
                painter.line(vec![at(-7.0, 4.0), at(0.0, -1.0), at(7.0, 4.0)], Stroke::new(3.0, colour));
                painter.circle_filled(at(0.0, -1.0), 3.4, colour);
                painter.vline(centre.x, centre.y - 7.0..=centre.y - 5.0, thin);
            }
            Self::Tumour => {
                let outline = [(-7.0, 3.5), (-3.0, 3.5), (0.0, -5.0), (3.0, 3.5), (7.0, 3.5)];
                painter.line(outline.iter().map(|&(x, y)| at(x, y)).collect(), Stroke::new(1.8, colour));
            }
            Self::Pen => {
                let outline = [(-6.0, 6.0), (-5.0, 2.0), (3.0, -6.0), (6.0, -3.0), (-2.0, 5.0)];
                painter.add(Shape::closed_line(outline.iter().map(|&(x, y)| at(x, y)).collect(), thin));
                painter.line_segment([at(1.0, -4.0), at(4.0, -1.0)], thin);
            }
            Self::History => {
                painter.circle_stroke(centre, 6.0, thin);
                painter.line(vec![at(0.0, -3.6), at(0.0, 0.4), at(2.8, 2.0)], bold);
            }
            Self::Website => {
                painter.circle_stroke(centre, 6.0, thin);
                painter.add(egui::epaint::EllipseShape::stroke(centre, egui::vec2(2.6, 6.0), thin));
                painter.hline(centre.x - 6.0..=centre.x + 6.0, centre.y, thin);
            }
            Self::Timing => {
                for (x, top) in [(-6.0, -6.0), (-2.0, 1.0), (2.0, -2.0), (6.0, 1.0)] {
                    painter.vline(centre.x + x, centre.y + top..=centre.y + 6.0, bold);
                }
            }
            Self::NewDifficulty => {
                let ring = (0..=20).map(|i| (20.0 + i as f32 * 13.0_f32 + 60.0).to_radians());
                painter.line(ring.map(|a| at(-1.2 + 5.2 * a.cos(), -1.2 + 5.2 * a.sin())).collect(), thin);
                sign(at(4.0, 4.0), true);
            }
            Self::NewMap => {
                let outline =
                    [(1.0, 4.5), (-7.0, 4.5), (-7.0, -5.0), (-2.5, -5.0), (-1.0, -3.3), (5.5, -3.3)];
                let outline = outline.into_iter().chain([(5.5, 0.5)]);
                painter.line(outline.map(|(x, y)| at(x, y)).collect(), thin);
                sign(at(4.5, 4.0), true);
            }
        }
    }
}
