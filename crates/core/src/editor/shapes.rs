//! Building sliders from others: merging several into one, and growing tumours on one. Both work
//! on the slider's curve as Bezier segments, which are joined at red points.

use super::hitsounds::{of_edge, of_object};
use super::sliders::all_points;
use super::transform::visible_points;
use super::undo::Edit;
use super::velocity::Wanted;
use super::{Editor, Preview, VELOCITY_RANGE};
use crate::beatmap::path::{SliderPath, Vec2, arc};
use crate::beatmap::{CurveType, HitObject, Point};
use std::collections::BTreeSet;

/// How far the end of a slider may be from the next one to be merged, in osu! pixels.
const ALIGNED: f32 = 5.0;

/// The control points of one Bezier curve.
type Segment = Vec<Vec2>;

/// The part of a slider that is played, without its repeats.
fn segments(o: &HitObject, version: i32) -> Vec<Segment> {
    let Some(s) = o.slider() else { return vec![] };
    if s.curve == CurveType::Catmull {
        // Cut here, because its control points cannot describe a part of it.
        let p: Vec<Vec2> = all_points(o).into_iter().map(Vec2::from).collect();
        let track = Track::new((0..p.len() - 1).map(|i| catmull_segment(&p, i)).collect());
        if track.length() <= s.length + 1.0 {
            return extended(track.segments, o, version);
        }
        let mut out = vec![];
        track.cut(0.0, s.length, &mut out);
        return out;
    }
    extended(visible_segments(o, version), o, version)
}

/// Adds the straight line at the end of a slider that is longer than its curve.
fn extended(mut segments: Vec<Segment>, o: &HitObject, version: i32) -> Vec<Segment> {
    let Some(s) = o.slider() else { return segments };
    let natural = SliderPath::unfitted(o.pos, s.curve, &s.points, version).natural_length;
    let end = SliderPath::new(o.pos, s, version).end();
    if s.length > natural + 1.0
        && let Some(&last) = segments.last().and_then(|s| s.last())
    {
        segments.push(vec![last, end]);
    }
    segments
}

fn visible_segments(o: &HitObject, version: i32) -> Vec<Segment> {
    let Some(s) = o.slider() else { return vec![] };
    let p: Vec<Vec2> = visible_points(o, version).into_iter().map(Vec2::from).collect();
    let lines = || p.windows(2).map(<[Vec2]>::to_vec).collect();
    match s.curve {
        _ if p.len() < 3 => lines(),
        CurveType::Linear | CurveType::Catmull => lines(),
        CurveType::Perfect if p.len() == 3 => arc_segments(p[0], p[1], p[2]).unwrap_or_else(lines),
        CurveType::Perfect | CurveType::Bezier => {
            let (mut out, mut start) = (vec![], 0);
            for i in 1..p.len() {
                let is_red = i + 2 < p.len() && i > start && p[i] == p[i + 1];
                if is_red || i + 1 == p.len() {
                    out.push(p[start..=i].to_vec());
                    start = i + 1;
                }
            }
            out.retain(|s| s.len() > 1);
            out
        }
    }
}

fn catmull_segment(p: &[Vec2], i: usize) -> Segment {
    let (from, to) = (p[i], p[i + 1]);
    let before = if i > 0 { p[i - 1] } else { from };
    let after = p.get(i + 2).copied().unwrap_or(to + (to - from));
    vec![from, from + (to - before) * (1.0 / 6.0), to - (after - from) * (1.0 / 6.0), to]
}

/// An arc as curves of at most a quarter circle each, which are too close to see a difference.
fn arc_segments(a: Vec2, b: Vec2, c: Vec2) -> Option<Vec<Segment>> {
    let arc = arc(a, b, c)?;
    let sweep = arc.end - arc.start;
    let count = (sweep.abs() / std::f64::consts::FRAC_PI_2 - 1e-3).ceil().max(1.0);
    let step = sweep / count;
    let handle = (4.0 / 3.0 * (step / 4.0).tan()) as f32 * arc.radius;
    let at = |angle: f64| {
        let (sin, cos) = angle.sin_cos();
        let out = Vec2::new(cos as f32, sin as f32);
        (arc.centre + out * arc.radius, Vec2::new(-out.y, out.x) * handle)
    };
    let mut out: Vec<Segment> = (0..count as usize)
        .map(|i| {
            let angle = arc.start + step * i as f64;
            let ((from, along), (to, along_end)) = (at(angle), at(angle + step));
            vec![from, from + along, to - along_end, to]
        })
        .collect();
    // Without the rounding of the angles.
    out.first_mut()?[0] = a;
    *out.last_mut()?.last_mut()? = c;
    Some(out)
}

/// Both parts of a curve, cut at `t` from 0 to 1.
fn split(segment: &[Vec2], t: f32) -> (Segment, Segment) {
    let mut p = segment.to_vec();
    let (mut left, mut right) = (vec![p[0]], vec![p[p.len() - 1]]);
    while p.len() > 1 {
        p = p.windows(2).map(|w| w[0] + (w[1] - w[0]) * t).collect();
        left.push(p[0]);
        right.push(p[p.len() - 1]);
    }
    right.reverse();
    (left, right)
}

fn point_on(segment: &[Vec2], t: f32) -> Vec2 {
    split(segment, t).1[0]
}

/// A curve with fewer control points where many are not needed, such as in a short part of a long
/// curve.
fn simplify(segment: Segment, depth: u32, out: &mut Vec<Segment>) {
    const CLOSE: f32 = 0.5;
    let n = segment.len();
    if n <= 4 || depth == 0 {
        out.push(segment);
        return;
    }
    // The same ends and directions there.
    let k = (n - 1) as f32 / 3.0;
    let (from, to) = (segment[0], segment[n - 1]);
    let simple = vec![from, from + (segment[1] - from) * k, to + (segment[n - 2] - to) * k, to];
    let is_close =
        (1..8).map(|i| i as f32 / 8.0).all(|t| point_on(&segment, t).distance(point_on(&simple, t)) <= CLOSE);
    if is_close {
        out.push(simple);
        return;
    }
    let (left, right) = split(&segment, 0.5);
    simplify(left, depth - 1, out);
    simplify(right, depth - 1, out);
}

/// Curves with the distance along them, to find and cut out parts.
struct Track {
    segments: Vec<Segment>,
    /// For each one, the distance from the very start at evenly spaced `t`.
    distances: Vec<Vec<f64>>,
}

impl Track {
    fn new(segments: Vec<Segment>) -> Self {
        let mut total = 0.0;
        let measure = |s: &Segment| {
            let outline: f32 = s.windows(2).map(|w| w[0].distance(w[1])).sum();
            let steps = if s.len() == 2 { 1 } else { (outline / 3.0).clamp(8.0, 300.0) as usize };
            let mut last = s[0];
            let mut distances = vec![total];
            for i in 1..=steps {
                let at = point_on(s, i as f32 / steps as f32);
                total += f64::from(at.distance(last));
                distances.push(total);
                last = at;
            }
            distances
        };
        let distances = segments.iter().map(measure).collect();
        Self { segments, distances }
    }

    fn length(&self) -> f64 {
        self.distances.last().and_then(|d| d.last()).copied().unwrap_or(0.0)
    }

    /// Where a distance is in a segment, from 0 to 1.
    fn place(distances: &[f64], at: f64) -> f32 {
        let i = distances.partition_point(|&d| d < at);
        if i == 0 {
            return 0.0;
        }
        let Some(&next) = distances.get(i) else { return 1.0 };
        let (last, steps) = (distances[i - 1], (distances.len() - 1) as f64);
        ((i as f64 - 1.0 + (at - last) / (next - last)) / steps) as f32
    }

    fn point(&self, at: f64) -> Vec2 {
        let i = self.distances.iter().position(|d| d.last().is_some_and(|&end| at <= end));
        let i = i.unwrap_or(self.segments.len() - 1);
        point_on(&self.segments[i], Self::place(&self.distances[i], at))
    }

    /// Adds the part between two distances to `out`.
    fn cut(&self, from: f64, to: f64, out: &mut Vec<Segment>) {
        const SHORTEST: f64 = 0.5;
        for (segment, distances) in self.segments.iter().zip(&self.distances) {
            let (start, end) = (distances[0], distances[distances.len() - 1]);
            if to.min(end) - from.max(start) < SHORTEST {
                continue;
            }
            if from <= start && to >= end {
                out.push(segment.clone());
                continue;
            }
            let (a, b) = (Self::place(distances, from), Self::place(distances, to));
            let first = split(segment, b).0;
            simplify(split(&first, if b > 0.0 { a / b } else { 0.0 }).1, 6, out);
        }
    }
}

/// The control points for these curves, in whole pixels and with red points between them.
fn joined(segments: &[Segment]) -> Vec<Point> {
    let mut points: Vec<Point> = vec![];
    for segment in segments {
        let mut rounded: Vec<Point> =
            segment.iter().map(|p| Point::new(p.x.round() as i32, p.y.round() as i32)).collect();
        if let Some(&last) = points.last() {
            rounded[0] = last;
        }
        // Equal neighbours would be red points.
        rounded.dedup();
        if rounded.len() > 1 {
            points.extend(rounded);
        }
    }
    points
}

/// Gives an object the shape of these control points. Returns the length of the whole curve.
fn reshape(o: &mut HitObject, mut points: Vec<Point>, version: i32) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    let rest = points.split_off(1);
    o.pos = points[0];
    let head = o.pos;
    let s = o.slider_mut()?;
    s.curve = if rest.len() == 1 { CurveType::Linear } else { CurveType::Bezier };
    s.points = rest;
    Some(SliderPath::unfitted(head, s.curve, &s.points, version).natural_length)
}

/// Old formats know no red points.
const OLD_FORMAT: i32 = 6;

impl Editor {
    /// Makes one slider of the selected ones, from the first to the last. Each has to start where
    /// the one before ends. It gets the velocity of the first one, and starts and ends with the
    /// hitsounds of the first and last one.
    pub fn merge_sliders(&mut self) -> Result<(), &'static str> {
        let places: Vec<usize> = self
            .selection
            .iter()
            .filter_map(|&id| self.map.index_of(id))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let selected: Vec<&HitObject> = places.iter().map(|&i| &self.map.objects[i]).collect();
        if selected.len() < 2 {
            return Err("Select the sliders to merge first.");
        }
        if !selected.iter().all(|o| o.is_slider()) {
            return Err("Only sliders can be merged.");
        }
        if selected.iter().any(|o| o.slider().is_some_and(|s| s.slides > 1)) {
            return Err("Sliders with repeats cannot be merged.");
        }
        if self.map.version <= OLD_FORMAT {
            return Err("This file format is too old for merged sliders.");
        }
        let ends = places.iter().filter_map(|&i| self.derived[i].path.as_ref().map(|p| p.end()));
        let aligned = ends.zip(&selected[1..]).all(|(end, next)| end.distance(next.pos.into()) <= ALIGNED);
        if !aligned {
            return Err("Each slider has to start where the one before it ends.");
        }
        let (first, last) = (selected[0], selected[selected.len() - 1]);
        let mut all: Vec<Segment> = vec![];
        for o in &selected {
            // The head of the next one is where they meet.
            if let Some(end) = all.last_mut().and_then(|s| s.last_mut()) {
                *end = o.pos.into();
            }
            all.extend(segments(o, self.map.version));
        }
        let length: f64 = selected.iter().filter_map(|o| o.slider()).map(|s| s.length).sum();
        let mut new = first.clone();
        let sounds = [(first, 0), (last, 1)]
            .map(|(o, edge)| o.slider().map(|s| of_edge(s, edge, of_object(o))).unwrap_or_default());
        reshape(&mut new, joined(&all), self.map.version).ok_or("These sliders are too short.")?;
        // Points are rounded to whole pixels, which must not cost a tick.
        let margin = self.length_of_ticks(1, new.time).unwrap_or(0.0) * 0.02;
        let length = self.snapped_length(length + margin, new.time).unwrap_or(length);
        new.sample.get_or_insert_default();
        if let Some(s) = new.slider_mut() {
            s.length = length;
            s.edge_sounds = sounds.iter().map(|h| h.sounds).collect();
            s.edge_sets = sounds.iter().map(|h| (h.normal_set, h.addition_set)).collect();
        }
        let id = new.id;
        let removed = places.iter().map(|&i| (i, self.map.objects[i].clone())).collect();
        self.commit(Edit { removed, ..Edit::default() }, vec![new]);
        self.edges = None;
        self.selection = [id].into();
        Ok(())
    }

    /// The selected slider with tumours, or why it cannot have them.
    pub fn grown(&self, what: &Tumours) -> Result<Grown, &'static str> {
        const TOO_FAST: &str = "The slider velocity would have to be above 10x. Use fewer or smaller ones.";
        let o = self.stream_slider().ok_or("Select one slider.")?;
        let old = o.slider().ok_or("Select one slider.")?;
        if self.map.version <= OLD_FORMAT {
            return Err("This file format is too old for tumours.");
        }
        let track = Track::new(segments(o, self.map.version));
        if track.length() < 1.0 {
            return Err("This slider is too short.");
        }
        let mut object = o.clone();
        let points = joined(&what.grow(&track));
        let natural = reshape(&mut object, points, self.map.version).ok_or("This slider is too short.")?;
        let mut velocity = None;
        let length = if what.keep_duration { None } else { self.snapped_length(natural, o.time) };
        if let Some(s) = object.slider_mut() {
            s.length = length.unwrap_or(natural);
        }
        let mut preview = self.preview(object.clone()).ok_or("Select one slider.")?;
        if what.keep_duration {
            let factor = natural / old.length;
            if self.velocity_at(o.time) * factor > *VELOCITY_RANGE.end() {
                return Err(TOO_FAST);
            }
            let duration = self.slider_duration(o).ok_or("This map has no timing.")?;
            let new = object.slider().ok_or("Select one slider.")?;
            velocity = Some(self.beat_length_for(new, o.time, duration));
            preview.derived.end_time = self.end_time(o);
        }
        Ok(Grown { preview, beat_length: velocity })
    }

    /// Applies the tumours as one undo step.
    pub fn grow(&mut self, grown: &Grown) -> bool {
        let object = grown.preview.object.clone();
        let wanted: Wanted = grown.beat_length.map(|b| (object.time, b)).into_iter().collect();
        self.change_with_velocities(vec![object], &wanted)
    }
}

/// A slider with tumours that is not applied yet.
#[derive(Clone, Debug)]
pub struct Grown {
    pub preview: Preview,
    /// Of the green line with which it lasts as long as before.
    beat_length: Option<f64>,
}

impl Grown {
    /// The slider velocity that it needs, if that changes.
    pub fn velocity(&self) -> Option<f64> {
        self.beat_length.map(|b| -100.0 / b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TumourShape {
    Triangle,
    Square,
    Round,
}

/// On which side of the slider they are, seen in the direction in which it is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Alternating,
}

/// Bumps on the body of a slider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tumours {
    pub shape: TumourShape,
    pub side: Side,
    pub count: u32,
    /// How far they stick out, in osu! pixels.
    pub height: f64,
    /// How much of the slider each takes, in osu! pixels. They never overlap.
    pub width: f64,
    /// The part of the slider that has them, from 0 to 1.
    pub from: f64,
    pub to: f64,
    /// Whether the slider velocity changes, so that the slider ends when it did before.
    pub keep_duration: bool,
}

impl Default for Tumours {
    fn default() -> Self {
        Self {
            shape: TumourShape::Triangle,
            side: Side::Alternating,
            count: 5,
            height: 15.0,
            width: 10.0,
            from: 0.0,
            to: 1.0,
            keep_duration: true,
        }
    }
}

impl Tumours {
    pub const MOST: u32 = 200;

    fn grow(&self, track: &Track) -> Vec<Segment> {
        let total = track.length();
        let (from, to) = (self.from.min(self.to).clamp(0.0, 1.0), self.to.max(self.from).clamp(0.0, 1.0));
        let count = self.count.clamp(1, Self::MOST);
        let room = (to - from) * total / f64::from(count);
        let half = self.width.clamp(0.0, room) / 2.0;
        let (mut out, mut done) = (vec![], 0.0);
        for i in 0..count {
            let centre = from * total + room * (f64::from(i) + 0.5);
            let (start, end) = (centre - half, centre + half);
            track.cut(done, start, &mut out);
            let (a, b) = (track.point(start), track.point(end));
            // Along the slider, also if they have no width.
            let (before, after) = (track.point((start - 1.0).max(0.0)), track.point((end + 1.0).min(total)));
            let along = if a.distance(b) >= 1.0 { b - a } else { after - before };
            let is_left = match self.side {
                Side::Left => true,
                Side::Right => false,
                Side::Alternating => i % 2 == 0,
            };
            let height = self.height as f32 * if is_left { 1.0 } else { -1.0 } / along.length().max(1e-3);
            let up = Vec2::new(along.y, -along.x) * height;
            match self.shape {
                TumourShape::Triangle => {
                    let tip = (a + b) * 0.5 + up;
                    out.extend([vec![a, tip], vec![tip, b]]);
                }
                TumourShape::Square => {
                    out.extend([vec![a, a + up], vec![a + up, b + up], vec![b + up, b]]);
                }
                // A curve comes three quarters of the way to its middle points.
                TumourShape::Round => out.push(vec![a, a + up * (4.0 / 3.0), b + up * (4.0 / 3.0), b]),
            }
            done = end;
        }
        track.cut(done, total, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Beatmap;

    fn editor(objects: &str) -> Editor {
        let map = format!(
            "osu file format v14\n\n[Editor]\nBeatDivisor: 4\n\n[Difficulty]\nSliderMultiplier:1\n\n\
             [TimingPoints]\n0,400,4,2,1,60,1,0\n\n[HitObjects]\n{objects}\n"
        );
        let mut e = Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), "map.osu".into());
        e.select_all();
        e
    }

    fn lines(e: &Editor) -> Vec<String> {
        e.map().objects.iter().map(HitObject::to_line).collect()
    }

    /// The largest distance of one path from another.
    fn apart(a: &SliderPath, b: &SliderPath) -> f32 {
        a.points.iter().map(|&p| b.distance_to(p)).fold(0.0, f32::max)
    }

    #[test]
    fn straight_sliders_are_merged_with_red_points() {
        let mut e = editor(
            "0,0,0,6,0,L|100:0,1,100,4|2,1:0|0:0,0:0:0:0:\n100,2,400,2,0,L|100:102,1,100,0|8,0:0|2:0,0:0:0:0:",
        );
        let before = lines(&e);
        assert_eq!(e.merge_sliders(), Ok(()));
        assert_eq!(lines(&e), ["0,0,0,6,0,B|100:2|100:2|100:102,1,200,4|8,1:0|2:0,0:0:0:0:"]);
        assert_eq!(e.objects().next().unwrap().1.end_time, 800.0);
        assert_eq!(e.selection().len(), 1);
        assert!(e.undo());
        assert_eq!(lines(&e), before);
    }

    #[test]
    fn merged_curves_keep_their_shape() {
        for (first, second) in [
            ("P|50:50|100:0,1,150", "100,0,800,2,0,B|150:0|150:0|200:50|250:0,1,150"),
            ("L|60:0,1,100", "%,2,0,B|150:50|200:0,1,100"),
            ("C|50:50|100:0,1,100", "%,2,0,P|150:-50|200:0,1,100"),
            ("B|0:80|100:80|100:0,1,75", "%,2,0,L|200:200,1,75"),
        ] {
            let mut e = editor(&format!("0,0,0,2,0,{first}"));
            let end = e.objects().next().unwrap().1.path.as_ref().unwrap().end();
            let head = format!("{},{},1200", end.x.round(), end.y.round());
            e = editor(&format!("0,0,0,2,0,{first}\n{}", second.replace('%', &head)));
            let old: Vec<_> = e.objects().map(|(_, d)| d.path.clone().unwrap()).collect();
            if old[0].end().distance(old[1].points[0]) > ALIGNED {
                assert!(e.merge_sliders().is_err(), "{first}");
                continue;
            }
            assert_eq!(e.merge_sliders(), Ok(()), "{first}");
            let new = e.objects().next().unwrap().1.path.clone().unwrap();
            for o in &old {
                assert!(apart(o, &new) < 2.5, "{first} {second}: {}", apart(o, &new));
            }
        }
    }

    #[test]
    fn what_does_not_fit_is_not_merged() {
        for objects in [
            "0,0,0,2,0,L|100:0,1,100",
            "0,0,0,2,0,L|100:0,1,100\n100,0,400,1,0",
            "0,0,0,2,0,L|100:0,1,100\n120,0,400,2,0,L|200:0,1,75",
            "0,0,0,2,0,L|100:0,2,100\n100,0,1200,2,0,L|200:0,1,100",
        ] {
            let mut e = editor(objects);
            assert!(e.merge_sliders().is_err(), "{objects}");
        }
    }

    #[test]
    fn tumours_stick_out_and_keep_the_duration() {
        let mut e = editor("100,100,0,2,0,L|200:100,1,100\n0,0,800,2,0,L|100:0,1,100");
        let first = e.map().objects[0].id;
        e.select_only(first);
        let before = e.map().serialize();
        let what =
            Tumours { count: 2, height: 10.0, width: 20.0, shape: TumourShape::Square, ..Tumours::default() };
        let grown = e.grown(&what).unwrap();
        // Left of a slider to the right is up.
        assert_eq!(
            grown.preview.object.to_line(),
            "100,100,0,2,0,B|115:100|115:100|115:90|115:90|135:90|135:90|135:100|135:100|165:100|165:100|\
             165:110|165:110|185:110|185:110|185:100|185:100|200:100,1,140"
        );
        assert!((grown.velocity().unwrap() - 1.4).abs() < 1e-3);
        assert!(e.grow(&grown));
        let ends: Vec<f64> = e.objects().map(|(_, d)| d.end_time).collect();
        assert_eq!(ends, [400.0, 1200.0]);
        assert_eq!((e.velocity_at(0) * 100.0).round(), 140.0);
        assert_eq!(e.velocity_at(800), 1.0, "others keep their velocity");
        assert!(e.undo());
        assert_eq!(e.map().serialize(), before);

        let longer = e.grown(&Tumours { keep_duration: false, ..what }).unwrap();
        assert_eq!((longer.velocity(), longer.preview.derived.end_time), (None, 500.0));
        let huge = Tumours { count: 100, height: 200.0, ..what };
        assert!(e.grown(&huge).is_err());
        e.select_all();
        assert!(e.grown(&what).is_err());
    }

    #[test]
    fn tumours_leave_the_rest_of_a_curve_where_it_was() {
        for curve in ["P|200:200|300:100,1,300", "B|150:300|250:-100|300:200|400:0|450:300,1,300"] {
            let e = editor(&format!("100,100,0,2,0,{curve}"));
            let old = e.objects().next().unwrap().1.path.clone().unwrap();
            for shape in [TumourShape::Triangle, TumourShape::Square, TumourShape::Round] {
                for (count, width) in [(1, 0.0), (7, 12.0), (60, 50.0)] {
                    let what = Tumours {
                        shape,
                        count,
                        width,
                        from: 0.4,
                        to: 0.9,
                        height: 20.0,
                        ..Tumours::default()
                    };
                    let new = e.grown(&what).unwrap().preview.derived.path.unwrap();
                    let part = |p: &SliderPath, share: f32| p.position_at(old.length() * share);
                    // The first part has none.
                    for i in 0..=39 {
                        let (a, b) = (part(&old, i as f32 / 100.0), part(&new, i as f32 / 100.0));
                        assert!(a.distance(b) < 3.0, "{curve} {what:?} {i}: {a:?} {b:?}");
                    }
                    assert!(old.end().distance(new.end()) < 1.5);
                    let height = apart(&new, &old);
                    assert!((12.0..22.0).contains(&height), "{curve} {what:?}: {height}");
                }
            }
        }
    }
}
