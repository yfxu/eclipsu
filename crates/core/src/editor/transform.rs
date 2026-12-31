//! Flipping, rotating, scaling and reversing the selection.

use super::hitsounds::of_object;
use super::sliders::{all_points, set_slides};
use super::{DIVISORS, Editor, PLAYFIELD, Preview, Previews};
use crate::beatmap::path::{SliderPath, Vec2};
use crate::beatmap::{CurveType, HitObject, ObjectId, Point, timing};
use std::collections::HashMap;

/// What stays in place when rotating or scaling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    Playfield,
    Selection,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform {
    FlipHorizontally,
    FlipVertically,
    /// Clockwise, in degrees.
    Rotate {
        degrees: f64,
        origin: Origin,
    },
    Scale {
        x: f64,
        y: f64,
        origin: Origin,
    },
}

impl Editor {
    /// The selection after a change of its positions. Spinners are left out. As in stable,
    /// objects can end up outside the playfield.
    pub fn transformed(&self, transform: Transform) -> Previews {
        let centre = (f64::from(PLAYFIELD.x) / 2.0, f64::from(PLAYFIELD.y) / 2.0);
        let (origin, [a, b, c, d]) = match transform {
            Transform::FlipHorizontally => (Origin::Playfield, [-1.0, 0.0, 0.0, 1.0]),
            Transform::FlipVertically => (Origin::Playfield, [1.0, 0.0, 0.0, -1.0]),
            Transform::Rotate { degrees, origin } => {
                // Quarter turns have to be exact, or halves would round either way.
                let exact = |v: f64| if (v - v.round()).abs() < 1e-12 { v.round() } else { v };
                // Clockwise on the screen is the other way in a map that is shown upside down.
                let degrees = if self.is_flipped() { -degrees } else { degrees };
                let (sin, cos) = degrees.to_radians().sin_cos();
                (origin, [exact(cos), -exact(sin), exact(sin), exact(cos)])
            }
            Transform::Scale { x, y, origin } => (origin, [x, 0.0, 0.0, y]),
        };
        let (cx, cy) = match origin {
            Origin::Playfield => centre,
            Origin::Selection => self.selection_centre().unwrap_or(centre),
        };
        let apply = |p: Point| {
            let (x, y) = (f64::from(p.x) - cx, f64::from(p.y) - cy);
            Point::new((cx + a * x + b * y).round() as i32, (cy + c * x + d * y).round() as i32)
        };
        let mut objects: Vec<HitObject> = vec![];
        for old in self.selected_objects().filter(|o| !o.is_spinner()) {
            let mut o = old.clone();
            o.pos = apply(o.pos);
            if let Some(s) = o.slider_mut() {
                s.points.iter_mut().for_each(|p| *p = apply(*p));
            }
            if matches!(transform, Transform::Scale { .. }) {
                self.scale_length(&mut o, old);
            }
            objects.push(o);
        }
        self.previews(objects)
    }

    /// Transforms the selection as one undo step. Returns whether anything changed.
    pub fn transform(&mut self, transform: Transform) -> bool {
        let previews = self.transformed(transform);
        self.apply(previews)
    }

    /// The centre of the smallest box around the heads and ends of the selected objects.
    fn selection_centre(&self) -> Option<(f64, f64)> {
        let selected = self.objects().filter(|(o, _)| self.selection.contains(&o.id) && !o.is_spinner());
        let mut points = selected.flat_map(|(o, d)| {
            let head = Vec2::from(o.pos);
            [head, d.path.as_ref().map_or(head, |p| p.end())]
        });
        let first = points.next()?;
        let (min, max) = points.fold((first, first), |(min, max), p| {
            (Vec2::new(min.x.min(p.x), min.y.min(p.y)), Vec2::new(max.x.max(p.x), max.y.max(p.y)))
        });
        Some((f64::from(min.x + max.x) / 2.0, f64::from(min.y + max.y) / 2.0))
    }

    /// Gives a scaled slider the longest length on the beat grid that fits its new curve.
    fn scale_length(&self, new: &mut HitObject, old: &HitObject) {
        let version = self.map.version;
        let natural = |o: &HitObject| {
            let s = o.slider()?;
            Some(SliderPath::unfitted(o.pos, s.curve, &s.points, version).natural_length)
        };
        let (Some(before), Some(after)) = (natural(old), natural(new)) else { return };
        let time = new.time;
        let Some(s) = new.slider_mut().filter(|s| old.slider().is_some_and(|o| o.points != s.points)) else {
            return;
        };
        let length = s.length * after / before;
        let tick = self.length_of_ticks(1, time);
        // Points are rounded to whole pixels, which must not cost a tick.
        let margin = tick.unwrap_or(0.0) * 0.02;
        if length.is_finite() {
            s.length = self.snapped_length(length + margin, time).or(tick).unwrap_or(length);
        }
    }

    /// Reverses the order of the selection in time, and the direction of its sliders. The
    /// hitsounds of a single slider stay at their times if `reverse_keeps_sounds` is set.
    pub fn reverse_selection(&mut self) -> bool {
        let selected = || self.objects().filter(|(o, _)| self.selection.contains(&o.id));
        let Some(start) = selected().next().map(|(o, _)| f64::from(o.time)) else { return false };
        let end = selected().map(|(_, d)| d.end_time).fold(start, f64::max);
        // New combos stay at the same places in the pattern.
        let combos: Vec<(bool, u8)> = selected().map(|(o, _)| (o.new_combo, o.colour_skip)).collect();
        let keep_sounds = self.reverse_keeps_sounds && combos.len() == 1;
        let mut objects: Vec<HitObject> = selected()
            .map(|(o, d)| {
                let mut new = o.clone();
                new.shift_time(self.on_beat(start + end - d.end_time) - o.time);
                reverse_slider(&mut new, self.map.version, keep_sounds);
                new
            })
            .collect();
        objects.sort_by_key(|o| o.time);
        for (o, (new_combo, colour_skip)) in objects.iter_mut().zip(combos) {
            (o.new_combo, o.colour_skip) = (new_combo, colour_skip);
        }
        let mut objects: HashMap<ObjectId, HitObject> = objects.into_iter().map(|o| (o.id, o)).collect();
        self.edit_selection(|o| {
            if let Some(new) = objects.remove(&o.id) {
                *o = new;
            }
        })
    }

    /// Object times are cut to whole milliseconds, so a mirrored one can be 1 ms off its
    /// beat. This puts it back.
    pub(super) fn on_beat(&self, time: f64) -> i32 {
        let ticks =
            DIVISORS.iter().map(|&d| timing::to_object_time(timing::snap(&self.map.timing_points, time, d)));
        let near = |t: &i32| (f64::from(*t) - time).abs() <= 1.5;
        ticks.into_iter().find(near).unwrap_or(time.round() as i32)
    }

    fn previews(&self, objects: Vec<HitObject>) -> Previews {
        objects.into_iter().filter_map(|o| self.preview(o)).collect::<Vec<Preview>>().into()
    }
}

fn reverse_slider(o: &mut HitObject, version: i32, keep_sounds: bool) {
    let whole = of_object(o);
    let Some(s) = o.slider_mut() else { return };
    if !keep_sounds {
        set_slides(s, s.slides.max(1), whole);
        s.edge_sounds.reverse();
        s.edge_sets.reverse();
    }
    // With an even number of slides it ends where it starts.
    if s.slides % 2 == 1 {
        let mut points = visible_points(o, version);
        points.reverse();
        o.pos = points[0];
        if let Some(s) = o.slider_mut() {
            s.points = points.split_off(1);
        }
    }
}

/// Control points, with the head, of only the part of the curve that is played.
pub(super) fn visible_points(o: &HitObject, version: i32) -> Vec<Point> {
    let (head, all) = (o.pos, all_points(o));
    let Some(s) = o.slider() else { return all };
    let length_of = |curve, points: &[Point]| {
        SliderPath::unfitted(points[0], curve, &points[1..], version).natural_length
    };
    if s.length <= 0.0 || length_of(s.curve, &all) - s.length < 1.0 {
        return all;
    }
    let path = SliderPath::new(head, s, version);
    let round = |x: f64, y: f64| Point::new(x.round() as i32, y.round() as i32);
    let at = |v: Vec2| round(f64::from(v.x), f64::from(v.y));
    match s.curve {
        CurveType::Perfect if all.len() == 3 => {
            vec![head, at(path.position_at(path.length() / 2.0)), at(path.end())]
        }
        // For Catmull curves this is only close to the same shape.
        CurveType::Linear | CurveType::Catmull => {
            let before_end = |n: &usize| *n == 1 || length_of(s.curve, &all[..*n]) < s.length;
            let kept = (1..all.len()).take_while(before_end).last().unwrap_or(1);
            all[..kept].iter().copied().chain([at(path.end())]).collect()
        }
        CurveType::Bezier | CurveType::Perfect => {
            let (mut start, mut left) = (0, s.length);
            for i in 1..all.len() {
                // Curves are joined at red points, except in old formats.
                let joined = version > 6 && i + 2 < all.len() && i > start && all[i] == all[i + 1];
                if !joined && i + 1 < all.len() {
                    continue;
                }
                let length = length_of(CurveType::Bezier, &all[start..=i]);
                if left < length {
                    let cut = cut_bezier(&all[start..=i], left / length);
                    let cut = cut.into_iter().map(|(x, y)| round(x, y));
                    return all[..start].iter().copied().chain(cut).collect();
                }
                left -= length;
                start = i + 1;
            }
            all
        }
    }
}

/// The control points of the first part of a Bezier curve, up to a share of its length.
fn cut_bezier(points: &[Point], share: f64) -> Vec<(f64, f64)> {
    const STEPS: usize = 256;
    let split = |t: f64| {
        let mut p: Vec<(f64, f64)> = points.iter().map(|p| (f64::from(p.x), f64::from(p.y))).collect();
        let mut left = vec![p[0]];
        while p.len() > 1 {
            p = p
                .windows(2)
                .map(|w| (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t))
                .collect();
            left.push(p[0]);
        }
        left
    };
    let time = |step: usize| step as f64 / STEPS as f64;
    let ends: Vec<(f64, f64)> = (0..=STEPS).map(|i| split(time(i))[points.len() - 1]).collect();
    let mut distances = vec![0.0];
    for w in ends.windows(2) {
        distances.push(distances[distances.len() - 1] + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
    }
    let wanted = share * distances[STEPS];
    let i = distances.partition_point(|&d| d < wanted).clamp(1, STEPS);
    let step = distances[i] - distances[i - 1];
    let rest = if step > 0.0 { (wanted - distances[i - 1]) / step } else { 0.0 };
    split((i as f64 - 1.0 + rest) / STEPS as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Beatmap;

    fn editor(objects: &str) -> Editor {
        let map = format!(
            "osu file format v14\n\n[Difficulty]\nSliderMultiplier:1\n\n[TimingPoints]\n0,400,4,2,1,60,1,0\n\n\
             [HitObjects]\n{objects}\n"
        );
        let mut e = Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), "x".into());
        e.select_all();
        e
    }

    fn lines(e: &Editor) -> Vec<String> {
        e.map().objects.iter().map(|o| o.to_line()).collect()
    }

    #[test]
    fn flips_and_quarter_turns_undo_themselves() {
        let start = ["100,50,400,1,0,0:0:0:0:", "300,300,800,2,0,P|350:250|400:301,1,100"];
        let mut e = editor(&(start.join("\n") + "\n256,192,2000,12,0,2400,0:0:0:0:"));
        assert!(e.transform(Transform::FlipHorizontally));
        assert_eq!(lines(&e)[0], "412,50,400,1,0,0:0:0:0:");
        assert_eq!(lines(&e)[1], "212,300,800,2,0,P|162:250|112:301,1,100");
        e.transform(Transform::FlipHorizontally);
        e.transform(Transform::FlipVertically);
        assert_eq!(lines(&e)[0], "100,334,400,1,0,0:0:0:0:");
        e.transform(Transform::FlipVertically);
        assert_eq!(lines(&e)[..2], start);
        let origin = Origin::Playfield;
        e.transform(Transform::Rotate { degrees: 90.0, origin });
        assert_eq!(lines(&e)[0], "398,36,400,1,0,0:0:0:0:", "the top left goes to the top right");
        e.transform(Transform::Rotate { degrees: -90.0, origin });
        assert_eq!(lines(&e)[..2], start);
        assert_eq!(lines(&e)[2], "256,192,2000,12,0,2400,0:0:0:0:", "spinners stay");
    }

    #[test]
    fn turned_objects_may_leave_the_playfield() {
        let mut e = editor("0,192,400,1,0,0:0:0:0:\n100,192,800,1,0,0:0:0:0:");
        e.transform(Transform::Rotate { degrees: 90.0, origin: Origin::Playfield });
        assert_eq!(lines(&e), ["256,-64,400,1,0,0:0:0:0:", "256,36,800,1,0,0:0:0:0:"]);
    }

    #[test]
    fn scaling_keeps_sliders_on_the_beat() {
        let mut e = editor("100,100,400,1,0,0:0:0:0:\n200,100,800,2,0,L|300:100,1,100");
        let scale = |x, y| Transform::Scale { x, y, origin: Origin::Selection };
        e.transform(scale(1.5, 1.0));
        assert_eq!(lines(&e), ["50,100,400,1,0,0:0:0:0:", "200,100,800,2,0,L|350:100,1,150"]);
        e.undo();
        e.transform(scale(1.1, 1.0));
        assert_eq!(lines(&e)[1], "200,100,800,2,0,L|310:100,1,100", "110 is not on the beat");
        e.undo();
        assert!(!e.transform(scale(1.0, 5.0)), "nothing differs in height");
    }

    #[test]
    fn reversing_mirrors_times_and_hitsounds() {
        let start = [
            "0,0,400,5,2,0:0:0:0:",
            "100,100,600,2,0,L|200:100,1,100,2|8,1:0|2:0,0:0:0:0:",
            "200,200,1200,1,0,0:0:0:0:",
        ];
        let mut e = editor(&start.join("\n"));
        assert!(e.reverse_selection());
        let expected = [
            "200,200,400,5,0,0:0:0:0:",
            "200,100,600,2,0,L|100:100,1,100,8|2,2:0|1:0,0:0:0:0:",
            "0,0,1200,1,2,0:0:0:0:",
        ];
        assert_eq!(lines(&e), expected);
        assert_eq!(e.selection().len(), 3);
        e.reverse_selection();
        assert_eq!(lines(&e), start);
        // A repeat ends at its head.
        let mut e = editor("100,100,600,2,0,L|200:100,2,100,2|0|8,1:0|0:0|2:0,0:0:0:0:");
        e.reverse_selection();
        assert_eq!(lines(&e), ["100,100,600,2,0,L|200:100,2,100,8|0|2,2:0|0:0|1:0,0:0:0:0:"]);
    }

    #[test]
    fn a_single_slider_can_keep_its_hitsounds() {
        let slider = |points: &str| format!("{points},1,100,2|8,1:0|2:0,0:0:0:0:");
        let mut e = editor(&slider("100,100,600,2,0,L|200:100"));
        e.reverse_keeps_sounds = true;
        e.reverse_selection();
        assert_eq!(lines(&e), [slider("200,100,600,2,0,L|100:100")]);
        // With several objects, the whole pattern turns around.
        let circle = "0,0,400,1,4,0:0:0:0:";
        let mut e = editor(&format!("{circle}\n{}", slider("100,100,600,2,0,L|200:100")));
        e.reverse_keeps_sounds = true;
        e.reverse_selection();
        assert!(lines(&e)[0].contains(",8|2,"), "{:?}", lines(&e));
    }

    #[test]
    fn reversed_sliders_stay_where_they_were() {
        // All of them are cut before their last control point.
        for curve in [
            "L|200:100|200:300,1,150",
            "L|200:100,1,50",
            "P|150:50|200:100,1,100",
            "B|150:20|250:180|300:100,1,150",
            "B|200:100|200:100|250:200|300:100,1,150",
            "B|200:100|200:100|250:200|300:100,1,50",
        ] {
            let mut e = editor(&format!("100,100,400,2,0,{curve}"));
            let path = |e: &Editor| e.objects().next().and_then(|(_, d)| d.path.clone()).unwrap();
            let before = path(&e);
            e.reverse_selection();
            let after = path(&e);
            assert!((before.length() - after.length()).abs() < 0.1, "{curve}");
            for i in 0..=20 {
                let at = before.length() * i as f32 / 20.0;
                let off = before.position_at(at).distance(after.position_at(after.length() - at));
                assert!(off < 1.6, "{curve}: {off} px off at {at}: {:?}", lines(&e));
            }
        }
    }
}
