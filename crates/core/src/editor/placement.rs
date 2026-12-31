//! Creating new objects.

use super::undo::Edit;
use super::{Editor, Hitsound, hitsounds};
use crate::beatmap::path::SliderPath;
use crate::beatmap::{CurveType, HitObject, Kind, Point, Slider, timing};
use std::collections::BTreeSet;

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

    /// The length of a slider with this curve. With `free` it is all of the curve, and otherwise
    /// what fits the beat grid.
    pub(super) fn drawn_length(&self, natural: f64, time: i32, free: bool) -> Option<f64> {
        let whole = Some(natural).filter(|n| free && *n >= 1.0);
        whole.or_else(|| self.snapped_length(natural, time))
    }

    /// The length of a slider lasting this many beat snap ticks.
    pub(super) fn length_of_ticks(&self, ticks: u32, time: i32) -> Option<f64> {
        let sm = self.difficulty.slider_multiplier;
        let per_beat = timing::pixels_per_beat(&self.map.timing_points, f64::from(time), sm);
        let length = per_beat * f64::from(ticks) / f64::from(self.divisor);
        (length.is_finite() && length > 0.0).then_some(length)
    }

    /// A slider as it would be placed now, or `None` if it is too short. With `free`,
    /// it ends at its last control point and not on a beat snap tick.
    pub fn draft_slider(&self, head: Point, points: &[Point], time: i32, free: bool) -> Option<Slider> {
        let curve = curve_for(head, points);
        let natural = SliderPath::unfitted(head, curve, points, self.map.version).natural_length;
        Some(Slider {
            curve,
            points: points.to_vec(),
            slides: 1,
            length: self.drawn_length(natural, time, free)?,
            edge_sounds: vec![],
            edge_sets: vec![],
        })
    }

    /// When that slider would end. The same as its start if it is too short to be placed.
    pub fn draft_end(&self, head: Point, points: &[Point], time: i32, free: bool) -> f64 {
        let slider = self.draft_slider(head, points, time, free).filter(|_| !points.is_empty());
        let duration = slider.and_then(|s| self.duration_at(&s, time));
        f64::from(time) + duration.unwrap_or(0.0).floor()
    }

    /// Adds a slider that ends on a beat snap tick. Returns false if it would be too short.
    pub fn place_slider(&mut self, head: Point, points: &[Point], time: i32, new_combo: bool) -> bool {
        let slider = self.draft_slider(head, points, time, false);
        slider.is_some_and(|slider| self.place_drawn(head, slider, time, new_combo))
    }

    /// Adds a slider made by [`Self::draft_slider`].
    pub fn place_drawn(&mut self, head: Point, slider: Slider, time: i32, new_combo: bool) -> bool {
        self.place(head, time, Kind::Slider(Box::new(slider)), new_combo);
        true
    }

    /// Adds an object. As in stable, it replaces one that starts at the same time.
    fn place(&mut self, pos: Point, time: i32, kind: Kind, new_combo: bool) {
        let mut object = HitObject::new(self.map.new_id(), pos, time, kind);
        object.new_combo = new_combo;
        if new_combo && !object.is_spinner() {
            object.colour_skip = self.take_skip(time);
        }
        if self.next_hitsound != Hitsound::default() {
            hitsounds::change(&mut object, None, |h| *h = self.next_hitsound);
        }
        self.clear_selection();
        self.insert_replacing(vec![object]);
    }

    /// Adds objects in place of those that start at the same times.
    pub(super) fn insert_replacing(&mut self, objects: Vec<HitObject>) {
        let times: BTreeSet<i32> = objects.iter().map(|o| o.time).collect();
        // Times are whole milliseconds, so an object on the same tick can be 1 ms off.
        let same_time =
            |o: &HitObject| times.range(o.time.saturating_sub(1)..=o.time.saturating_add(1)).next().is_some();
        let old = self.map.objects.iter().enumerate().filter(|(_, o)| same_time(o));
        let removed = old.map(|(i, o)| (i, o.clone())).collect();
        self.commit(Edit { removed, ..Edit::default() }, objects);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_objects_replace_those_that_start_at_their_times() {
        // A copied pair 200 ms apart lands on a circle and 1 ms beside one. The slider from 1800
        // to 2200 and the circle between the two do not start at either time.
        let text = "osu file format v14\n\n[Difficulty]\nSliderMultiplier:1\n\n\
[TimingPoints]\n0,400,4,2,1,60,1,0\n\n[HitObjects]\n1,1,1000,5,0\n2,2,1200,1,0\n\
3,3,1800,2,0,L|103:3,1,100\n4,4,2000,1,0\n5,5,2100,1,0\n6,6,2201,1,0\n";
        let mut e = Editor::new(Beatmap::parse(text.as_bytes()).unwrap(), "unused".into());
        e.select_in_time(1000.0, 1200.0, false);
        let copied = e.copy().objects;
        assert!(e.paste(&copied, 2000));
        let found: Vec<_> = e.map.objects.iter().map(|o| (o.time, o.pos.x)).collect();
        assert_eq!(found, [(1000, 1), (1200, 2), (1800, 3), (2000, 1), (2100, 5), (2200, 2)]);
        assert_eq!(e.selection().len(), 2);
        assert!(e.undo());
        assert_eq!(e.map.serialize(), text, "one undo step brings the old objects back");
    }
    use crate::beatmap::Beatmap;

    #[test]
    fn a_new_object_replaces_those_that_start_at_its_time() {
        // A slider from 1000 to 1400, a circle 1 ms before a tick, and one on the next tick.
        let text = "osu file format v14\n\n[Editor]\nBeatDivisor: 4\n\n[Difficulty]\nSliderMultiplier:1\n\n\
[TimingPoints]\n0,400,4,2,1,60,1,0\n\n[HitObjects]\n1,1,1000,6,0,L|101:1,1,100\n2,2,1499,1,0\n3,3,1600,1,0\n";
        let mut e = Editor::new(Beatmap::parse(text.as_bytes()).unwrap(), "unused".into());
        let times = |e: &Editor| e.map.objects.iter().map(|o| (o.time, o.pos.x)).collect::<Vec<_>>();
        e.time = 1500.0;
        e.place_circle(Point::new(9, 9), false);
        assert_eq!(times(&e), [(1000, 1), (1500, 9), (1600, 3)]);
        assert!(e.undo());
        assert_eq!(e.map.serialize(), text, "one undo step brings the old object back");
        // During a slider, but not at its start.
        e.time = 1200.0;
        e.place_circle(Point::new(9, 9), false);
        assert_eq!(times(&e), [(1000, 1), (1200, 9), (1499, 2), (1600, 3)]);
        assert!(e.place_slider(Point::new(8, 8), &[Point::new(108, 8)], 1000, false));
        assert!(e.place_spinner(1600, 2000));
        assert_eq!(times(&e), [(1000, 8), (1200, 9), (1499, 2), (1600, 256)]);
    }
}
