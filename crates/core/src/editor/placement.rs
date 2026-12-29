//! Creating new objects.

use super::{Editor, Hitsound, hitsounds};
use crate::beatmap::path::SliderPath;
use crate::beatmap::{CurveType, HitObject, Kind, Point, Slider, timing};

/// The curve type stable picks for a new slider with these control points.
pub fn curve_for(head: Point, points: &[Point]) -> CurveType {
    let has_red_point = points.windows(2).any(|w| w[0] == w[1]) || points.first() == Some(&head);
    match points.len() {
        0 | 1 => CurveType::Linear,
        2 if !has_red_point => CurveType::Perfect,
        _ => CurveType::Bezier,
    }
}

impl Editor {
    /// The current time as an object time, on the nearest beat tick.
    pub fn placement_time(&self) -> i32 {
        timing::to_object_time(timing::snap(&self.map.timing_points, self.time, self.divisor))
    }

    pub fn place_circle(&mut self, pos: Point, new_combo: bool) {
        self.place(pos, self.placement_time(), Kind::Circle, new_combo);
    }

    /// Adds a spinner. Returns false if it would have no duration.
    pub fn place_spinner(&mut self, start: i32, end: i32) -> bool {
        if end <= start {
            return false;
        }
        self.place(Point::new(256, 192), start, Kind::Spinner { end }, true);
        true
    }

    /// The longest length on the beat grid that fits the drawn curve, if any.
    pub fn snapped_length(&self, natural: f64, time: i32) -> Option<f64> {
        let tick = self.length_of_ticks(1, time)?;
        // Allow for rounding when the curve ends exactly on a tick.
        let ticks = ((natural + 0.01) / tick).floor();
        if ticks >= 1.0 { self.length_of_ticks(ticks as u32, time) } else { None }
    }

    /// The length of a slider lasting this many beat snap ticks.
    pub(super) fn length_of_ticks(&self, ticks: u32, time: i32) -> Option<f64> {
        let sm = self.difficulty.slider_multiplier;
        let per_beat = timing::pixels_per_beat(&self.map.timing_points, f64::from(time), sm);
        let length = per_beat * f64::from(ticks) / f64::from(self.divisor);
        (length.is_finite() && length > 0.0).then_some(length)
    }

    /// A slider as it would be placed now, or `None` if it is shorter than one tick.
    pub fn draft_slider(&self, head: Point, points: &[Point], time: i32) -> Option<Slider> {
        let curve = curve_for(head, points);
        let natural = SliderPath::unfitted(head, curve, points, self.map.version).natural_length;
        Some(Slider {
            curve,
            points: points.to_vec(),
            slides: 1,
            length: self.snapped_length(natural, time)?,
            edge_sounds: vec![],
            edge_sets: vec![],
        })
    }

    pub fn place_slider(&mut self, head: Point, points: &[Point], time: i32, new_combo: bool) -> bool {
        let Some(slider) = self.draft_slider(head, points, time) else { return false };
        self.place(head, time, Kind::Slider(Box::new(slider)), new_combo);
        true
    }

    fn place(&mut self, pos: Point, time: i32, kind: Kind, new_combo: bool) {
        let mut object = HitObject::new(self.map.new_id(), pos, time, kind);
        object.new_combo = new_combo;
        if self.next_hitsound != Hitsound::default() {
            hitsounds::change(&mut object, None, |h| *h = self.next_hitsound);
        }
        self.clear_selection();
        self.insert(vec![object]);
    }
}
