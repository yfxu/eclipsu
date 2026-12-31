//! Editing existing sliders and spinners.
//!
//! Drags are shown before they are applied, so each change is first computed as a
//! [`Preview`]. Control points are numbered from 0, which is the slider's head.

use super::hitsounds::{Hitsound, of_object};
use super::{Derived, Editor, FAR, curve_for};
use crate::beatmap::path::{SliderPath, Vec2, segment_distance};
use crate::beatmap::{CurveType, HitObject, Kind, ObjectId, Point, Slider, timing};
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

/// Stable refuses to load sliders with more slides than this.
const MAX_SLIDES: i32 = 9000;

/// A changed object that has not been applied yet.
#[derive(Clone, Debug)]
pub struct Preview {
    pub object: HitObject,
    pub derived: Derived,
}

/// Changed objects that have not been applied yet.
#[derive(Clone, Debug, Default)]
pub struct Previews(HashMap<ObjectId, Preview>);

impl From<Vec<Preview>> for Previews {
    fn from(previews: Vec<Preview>) -> Self {
        Self(previews.into_iter().map(|p| (p.object.id, p)).collect())
    }
}

impl From<Preview> for Previews {
    fn from(preview: Preview) -> Self {
        vec![preview].into()
    }
}

impl Previews {
    pub fn get(&self, id: ObjectId) -> Option<&Preview> {
        self.0.get(&id)
    }
    pub fn iter(&self) -> impl Iterator<Item = &Preview> {
        self.0.values()
    }
}

/// The head followed by the slider's control points.
pub(super) fn all_points(o: &HitObject) -> Vec<Point> {
    let rest = o.slider().map_or(&[][..], |s| &s.points);
    std::iter::once(o.pos).chain(rest.iter().copied()).collect()
}

/// The run of equal points containing `index`. Longer than one for red points.
fn group(points: &[Point], index: usize) -> Range<usize> {
    let same = |i: &usize| points[*i] == points[index];
    let start = (0..index).rev().take_while(same).last().unwrap_or(index);
    let end = (index..points.len()).take_while(same).last().unwrap_or(index) + 1;
    start..end
}

/// The control point of an object that is the closest to a position, if it is within `reach`.
fn point_at(o: &HitObject, d: &Derived, at: Vec2, reach: f32) -> Option<usize> {
    let at = at - d.shown_offset;
    let points = all_points(o);
    let distances = points.iter().map(|&p| at.distance(Vec2::from(p))).enumerate();
    let (i, distance) = distances.min_by(|(_, a), (_, b)| a.total_cmp(b))?;
    (distance <= reach).then_some(i)
}

impl Editor {
    /// The selected slider, if it is the only selected object and is visible.
    /// Only this slider shows control points.
    pub fn active_slider(&self) -> Option<(&HitObject, &Derived)> {
        let id = *self.selection.first().filter(|_| self.selection.len() == 1)?;
        let i = self.map.index_of(id)?;
        let (o, d) = (&self.map.objects[i], &self.derived[i]);
        (o.is_slider() && self.opacity(o, d).is_some()).then_some((o, d))
    }

    /// The control point of the active slider within `reach` of a position. The one
    /// at the head is number 0.
    pub fn pick_anchor(&self, at: Vec2, reach: f32) -> Option<usize> {
        let (o, d) = self.active_slider()?;
        point_at(o, d, at, reach)
    }

    /// The slider under the mouse, which shows its control points even if it is not the only selected object.
    /// `last` was the one before. It stays until the mouse leaves the area with its points,
    /// because they can be outside of the slider.
    pub fn hovered_slider(&self, at: Vec2, last: Option<ObjectId>) -> Option<ObjectId> {
        let picked = self.pick(at);
        let id = picked.or(last)?;
        let i = self.map.index_of(id)?;
        let (o, d) = (&self.map.objects[i], &self.derived[i]);
        if !o.is_slider() || self.opacity(o, d).is_none() {
            return None;
        }
        let near = |points: &[Point]| {
            let radius = self.shown.radius();
            let (x, y) = (at.x - d.shown_offset.x, at.y - d.shown_offset.y);
            let within = |v: f32, all: &dyn Fn(&Point) -> i32| {
                let (low, high) = (points.iter().map(all).min(), points.iter().map(all).max());
                low.is_some_and(|l| v >= l as f32 - radius) && high.is_some_and(|h| v <= h as f32 + radius)
            };
            within(x, &|p| p.x) && within(y, &|p| p.y)
        };
        (picked.is_some() || near(&all_points(o))).then_some(id)
    }

    /// Whether a control point of a slider other than its head is within `reach` of a position.
    pub fn has_point_at(&self, id: ObjectId, at: Vec2, reach: f32) -> bool {
        let place = self.map.index_of(id);
        place.and_then(|i| point_at(&self.map.objects[i], &self.derived[i], at, reach)).is_some_and(|i| i > 0)
    }

    /// The position of a control point of the active slider.
    pub fn anchor(&self, index: usize) -> Option<Point> {
        all_points(self.active_slider()?.0).get(index).copied()
    }

    /// The active slider with one control point moved. Both halves of a red point move.
    /// The head has to stay where objects may be. With `free`, the slider ends at its last
    /// control point and not on a beat snap tick.
    pub fn move_anchor(&self, index: usize, to: Point, free: bool) -> Option<Preview> {
        self.change_points(free, |points| {
            let group = group(points, index);
            let to = if group.start == 0 { self.clamp_position(to) } else { to };
            if points[index] == to {
                return false;
            }
            points[group].fill(to);
            true
        })
    }

    /// Turns a white control point red, a red one into a Catmull point, and that one white
    /// again. The ends of a slider join no segments, so they do not change.
    ///
    /// Files have one curve type per slider, so a Catmull point makes the whole slider a
    /// Catmull curve. Its other red points come back when it stops being one.
    pub fn cycle_anchor(&mut self, index: usize) -> bool {
        let Some((o, _)) = self.active_slider() else { return false };
        let (id, was_catmull) = (o.id, o.slider().is_some_and(|s| s.curve == CurveType::Catmull));
        let mut points = all_points(o);
        let Some(&at) = points.get(index) else { return false };
        let group = group(&points, index);
        if group.start == 0 || group.end == points.len() {
            return false;
        }
        let mut reds = None;
        let mut curve = None;
        if was_catmull {
            points.drain(group.start + 1..group.end);
            let known = self.catmull_reds.as_ref().filter(|(of, _)| *of == id);
            for i in (1..points.len() - 1).rev() {
                let is_single = points[i] != points[i - 1] && points[i] != points[i + 1];
                if is_single && points[i] != at && known.is_some_and(|(_, reds)| reds.contains(&points[i])) {
                    points.insert(i, points[i]);
                }
            }
            curve = Some(curve_for(points[0], &points[1..]));
        } else if group.len() > 1 {
            let doubled = points.windows(2).filter(|w| w[0] == w[1] && w[0] != at).map(|w| w[0]);
            reds = Some((id, doubled.collect()));
            // Catmull curves make a small loop at repeated points.
            points.dedup();
            curve = Some(CurveType::Catmull);
        } else {
            points.insert(index, at);
        }
        let changed = self.with_points(points, curve, false).is_some_and(|p| self.apply(p));
        if changed && reds.is_some() {
            self.catmull_reds = reds;
        }
        changed
    }

    /// Removes a white control point, or turns a red one white. Returns false if the
    /// slider has no other point left, or nothing changed.
    pub fn remove_anchor(&mut self, index: usize) -> bool {
        let preview = self.change_points(false, |points| {
            let group = group(points, index);
            if group.start == 0 {
                return false;
            }
            if group.len() > 1 {
                points.drain(group.start + 1..group.end);
            } else if points.len() > 2 {
                points.remove(index);
            } else {
                return false;
            }
            true
        });
        preview.is_some_and(|p| self.apply(p))
    }

    /// Adds a control point between the two whose connecting line is closest. Beside a corner
    /// two lines are equally close, and the one that gets less longer is used. Returns its index.
    pub fn add_anchor(&mut self, at: Vec2, to_grid: bool) -> Option<usize> {
        let (o, d) = self.active_slider()?;
        let at = at - d.shown_offset;
        let points = all_points(o);
        let distance = |w: &[Point]| {
            let (a, b) = (Vec2::from(w[0]), Vec2::from(w[1]));
            // Rounded, so that equal distances compare as equal.
            let distance = (segment_distance(at, a, b).0 * 16.0).round();
            // The two halves of a red point have to stay together.
            (w[0] == w[1], distance, at.distance(a) + at.distance(b) - a.distance(b))
        };
        let order = |a: &(bool, f32, f32), b: &(bool, f32, f32)| {
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2))
        };
        let (before, _) = points.windows(2).map(distance).enumerate().min_by(|(_, a), (_, b)| order(a, b))?;
        // On top of a neighbour it would make a red point instead of a new one.
        let free = |p: &Point| ![points[before], points[before + 1]].contains(p);
        let new = [to_grid, false].map(|grid| self.snap_anchor(at, grid)).into_iter().find(free)?;
        let preview = self.change_points(false, |points| {
            points.insert(before + 1, new);
            true
        })?;
        self.apply(preview).then_some(before + 1)
    }

    /// Like `snap_position`, but control points may lie outside the playfield.
    pub fn snap_anchor(&self, at: Vec2, to_grid: bool) -> Point {
        let grid = if to_grid { self.grid_size as f32 } else { 1.0 };
        let axis = |v: f32| ((v / grid).round() * grid).clamp(-FAR, FAR) as i32;
        Point::new(axis(at.x), axis(at.y))
    }

    /// Edits the active slider's points, then picks its curve type and length again
    /// as if it had just been drawn. With `free`, the length is that of the whole curve.
    fn change_points(&self, free: bool, change: impl FnOnce(&mut Vec<Point>) -> bool) -> Option<Preview> {
        let mut points = all_points(self.active_slider()?.0);
        if change(&mut points) { self.with_points(points, None, free) } else { None }
    }

    /// The active slider with these points and this curve type, or the one that suits them.
    fn with_points(&self, mut points: Vec<Point>, curve: Option<CurveType>, free: bool) -> Option<Preview> {
        let mut object = self.active_slider()?.0.clone();
        let head = points[0];
        object.pos = head;
        let Kind::Slider(s) = &mut object.kind else { return None };
        let old = s.points.len();
        s.points = points.split_off(1);
        s.curve = match s.curve {
            _ if curve.is_some() => curve?,
            // Old types that new sliders never get. Changing them would change the shape.
            CurveType::Catmull => CurveType::Catmull,
            CurveType::Linear if old > 1 => CurveType::Linear,
            // Old maps have Bezier curves that would be a perfect curve today.
            CurveType::Bezier if s.points.len() == old => CurveType::Bezier,
            _ => curve_for(head, &s.points),
        };
        let natural = SliderPath::unfitted(head, s.curve, &s.points, self.map.version).natural_length;
        s.length = self
            .drawn_length(natural, object.time, free)
            .or_else(|| self.length_of_ticks(1, object.time))
            .unwrap_or(s.length);
        self.preview(object)
    }

    /// The slider with a tail dragged to `time` by adding or removing repeats, or the
    /// spinner ending at `time`.
    pub fn drag_end(&self, id: ObjectId, time: f64) -> Option<Preview> {
        let i = self.map.index_of(id)?;
        let mut object = self.map.objects[i].clone();
        let start = f64::from(object.time);
        let whole = of_object(&object);
        match &mut object.kind {
            Kind::Spinner { end } => {
                let points = &self.map.timing_points;
                let snapped = timing::to_object_time(timing::snap(points, time, self.divisor));
                if snapped > object.time {
                    *end = snapped;
                }
            }
            Kind::Slider(s) => {
                let span = (self.derived[i].end_time - start) / f64::from(s.slides.max(1));
                if span >= 1.0 {
                    let slides = ((time - start) / span).round().clamp(1.0, f64::from(MAX_SLIDES));
                    set_slides(s, slides as i32, whole);
                }
            }
            _ => return None,
        }
        self.preview(object)
    }

    /// The slider with its length changed so that it ends near `time`, in whole ticks.
    pub fn drag_length(&self, id: ObjectId, time: f64) -> Option<Preview> {
        let mut object = self.map.objects[self.map.index_of(id)?].clone();
        let start = object.time;
        let Kind::Slider(s) = &mut object.kind else { return None };
        let beat =
            timing::grid_at(&self.map.timing_points, f64::from(start)).map_or(500.0, |g| g.beat_length);
        let span = (time - f64::from(start)) / f64::from(s.slides.max(1));
        let ticks = (span / beat * f64::from(self.divisor)).round().clamp(1.0, 1e6);
        s.length = self.length_of_ticks(ticks as u32, start)?;
        self.preview(object)
    }

    pub(super) fn preview(&self, object: HitObject) -> Option<Preview> {
        let i = self.map.index_of(object.id)?;
        let (old, mut derived) = (&self.map.objects[i], self.derived[i].clone());
        let shape = |s: &Slider| (s.curve, s.points.clone(), s.length);
        if object.pos != old.pos || object.slider().map(shape) != old.slider().map(shape) {
            derived.path =
                object.slider().map(|s| Arc::new(SliderPath::new(object.pos, s, self.map.version)));
        }
        derived.end_time = self.end_time(&object);
        Some(Preview { object, derived })
    }

    /// Applies previews as one undo step. Returns whether anything changed.
    pub fn apply(&mut self, previews: impl Into<Previews>) -> bool {
        let mut previews = previews.into().0;
        let ids: BTreeSet<ObjectId> = previews.keys().copied().collect();
        self.edit_where(
            |o| ids.contains(&o.id),
            |o| {
                if let Some(preview) = previews.remove(&o.id) {
                    *o = preview.object;
                }
            },
        )
    }
}

/// Changes the number of slides, keeping one hitsound per edge.
pub(super) fn set_slides(s: &mut Slider, slides: i32, whole: Hitsound) {
    s.slides = slides;
    let edges = slides as usize + 1;
    // Empty lists already mean "the same for every edge".
    if !s.edge_sounds.is_empty() {
        s.edge_sounds.resize(edges, whole.sounds);
    }
    if !s.edge_sets.is_empty() {
        s.edge_sets.resize(edges, (whole.normal_set, whole.addition_set));
    }
}
