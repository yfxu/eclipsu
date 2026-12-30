//! Distance snap: keeping the distance between objects proportional to the time between
//! them.

use super::{Editor, FAR, PLAYFIELD};
use crate::beatmap::path::Vec2;
use crate::beatmap::{Beatmap, Point, timing};

/// The spacing multipliers that stable's slider allows.
pub const SPACING_RANGE: std::ops::RangeInclusive<f64> = 0.1..=6.0;

/// The spacing multiplier saved in a map. Values outside of stable's range are kept.
pub(super) fn saved_spacing(map: &Beatmap) -> f64 {
    map.get_f64("Editor", "DistanceSpacing").filter(|s| *s > 0.0).unwrap_or(1.0)
}

pub fn is_outside(p: Point) -> bool {
    !(0..=PLAYFIELD.x).contains(&p.x) || !(0..=PLAYFIELD.y).contains(&p.y)
}

impl Editor {
    pub fn spacing(&self) -> f64 {
        self.spacing
    }

    /// Sets the spacing multiplier, to two digits and within stable's range.
    pub fn set_spacing(&mut self, spacing: f64) {
        self.spacing =
            ((spacing * 100.0).round() / 100.0).clamp(*SPACING_RANGE.start(), *SPACING_RANGE.end());
    }

    /// Where an object ends, and how far from there distance snap puts the next one at `time`.
    /// `None` if there is nothing to measure from.
    pub(super) fn snapped_from(&self, index: usize, time: i32) -> Option<(Vec2, f32)> {
        let (before, derived) = (&self.map.objects[index], &self.derived[index]);
        let elapsed = f64::from(time) - derived.end_time;
        if before.is_spinner() || elapsed <= 0.0 {
            return None;
        }
        let from = match (&derived.path, before.slider()) {
            (Some(path), Some(s)) if s.slides.max(1) % 2 == 1 => path.end(),
            _ => Vec2::from(before.pos),
        };
        // Unlike what the osu! wiki says, green lines count (see `tests/corpus.rs`).
        // In stable the one at the new object decides.
        let velocity_time = if self.spacing_from_previous { before.time } else { time };
        let points = &self.map.timing_points;
        let beats = elapsed / timing::grid_at(points, f64::from(time))?.beat_length;
        let per_beat =
            timing::pixels_per_beat(points, f64::from(velocity_time), self.difficulty.slider_multiplier);
        let distance = (per_beat * beats * self.spacing) as f32;
        Some((from, distance))
    }

    /// The point in the direction of `at` that has the snapped distance from the end of the
    /// object before `time`. It may lie outside the playfield. `None` if there is nothing to
    /// measure from: no earlier object, a spinner, or one that has not ended yet.
    pub fn snap_distance(&self, at: Vec2, time: i32) -> Option<Point> {
        let i = self.map.objects.partition_point(|o| o.time < time).checked_sub(1)?;
        let (from, distance) = self.snapped_from(i, time)?;
        let away = at - from;
        let length = away.length();
        let (x, y) = if length > 0.0 { (away.x / length, away.y / length) } else { (1.0, 0.0) };
        let axis = |from: f32, direction: f32| (from + direction * distance).round().clamp(-FAR, FAR) as i32;
        Some(Point::new(axis(from.x, x), axis(from.y, y)))
    }

    /// Where the first selected object would go if the selection was dragged by `moved` with
    /// distance snap, relative to where it is now. The other objects keep their places
    /// relative to it.
    pub fn snap_drag(&self, moved: Vec2) -> Option<(i32, i32)> {
        let first = self.selected_objects().find(|o| !o.is_spinner())?;
        let to = self.snap_distance(Vec2::from(first.pos) + moved, first.time)?;
        Some((to.x - first.pos.x, to.y - first.pos.y))
    }

    /// Whether a move would put a selected head or slider end outside the playfield.
    pub fn moves_outside(&self, dx: i32, dy: i32) -> bool {
        self.selected_ends().any(|p| is_outside(Point::new(p.x + dx, p.y + dy)))
    }
}
