//! Changing the slider velocity of single sliders. All others keep theirs: green lines are added
//! where they would otherwise change.

use super::points::{KIAI, insert};
use super::undo::{Edit, TimingEdit};
use super::{Editor, Preview, VELOCITY_RANGE};
use crate::beatmap::{HitObject, ObjectId, Slider, TimingPoint, timing};
use std::collections::BTreeMap;

/// The id of a new line until it is added to the map.
const NEW: u32 = u32::MAX;

/// The slider velocities that sliders at some times should have, as the beat length of a green line.
pub(super) type Wanted = BTreeMap<i32, f64>;

/// The green line that sets the velocity at a time, by its place in the list.
fn green_at(points: &[TimingPoint], time: f64) -> Option<usize> {
    let end = points.partition_point(|p| p.time <= time);
    let last = points[..end].last()?.time;
    let mut same_time = (0..end).rev().take_while(|&i| points[i].time == last);
    same_time.find(|&i| !points[i].uninherited && points[i].beat_length < 0.0)
}

fn beat_length_at(points: &[TimingPoint], time: i32) -> f64 {
    green_at(points, f64::from(time)).map_or(-100.0, |i| points[i].beat_length)
}

/// As the game reads it. See [`timing::velocity_divisor`].
fn divisor(beat_length: f64) -> f64 {
    f64::from((-beat_length as f32).clamp(10.0, 1000.0)) / 100.0
}

fn velocity(beat_length: f64) -> f64 {
    // Without the digits that dividing twice adds.
    (-100.0 / beat_length * 1e6).round() / 1e6
}

/// Makes the green line at a time have this beat length, or adds one that is otherwise like what is
/// in effect there.
fn set(points: &mut Vec<TimingPoint>, time: i32, beat_length: f64) {
    let time = f64::from(time);
    // Object times are cut to whole milliseconds, so its line can be a little earlier.
    if let Some(i) = green_at(points, time).filter(|&i| points[i].time > time - 1.0) {
        points[i].beat_length = beat_length;
        return;
    }
    let reached = points.partition_point(|p| p.time <= time);
    let Some(mut new) = points.get(reached.saturating_sub(1)).cloned() else { return };
    (new.id, new.time, new.uninherited, new.beat_length) = (NEW, time, false, beat_length);
    new.effects &= KIAI;
    insert(points, new);
}

impl Editor {
    /// The slider velocity at a time, as a multiplier.
    pub fn velocity_at(&self, time: i32) -> f64 {
        velocity(beat_length_at(&self.map.timing_points, time))
    }

    fn lines_for(&self, wanted: &Wanted) -> Vec<TimingPoint> {
        let old = &self.map.timing_points;
        let mut points = old.clone();
        let Some(&first) = wanted.keys().next() else { return points };
        let sliders = self.map.objects.iter().filter(|o| o.is_slider() && o.time >= first);
        let mut all: Wanted = sliders.map(|o| (o.time, beat_length_at(old, o.time))).collect();
        all.extend(wanted);
        // In order, because each line changes what comes after it.
        for (time, beat_length) in all {
            if divisor(beat_length_at(&points, time)) != divisor(beat_length) {
                set(&mut points, time, beat_length);
            }
        }
        points
    }

    /// Changes objects and velocities as one undo step. Returns whether anything changed.
    pub(super) fn change_with_velocities(&mut self, objects: Vec<HitObject>, wanted: &Wanted) -> bool {
        let mut points = self.lines_for(wanted);
        for p in points.iter_mut().filter(|p| p.id == NEW) {
            p.id = self.map.new_id().0;
        }
        let timing = TimingEdit::between(&self.map.timing_points, &points);
        let mut edit = Edit { timing, ..Edit::default() };
        let mut updated = vec![];
        for new in objects {
            let Some(i) = self.map.index_of(new.id) else { continue };
            if !new.same_data(&self.map.objects[i]) {
                edit.removed.push((i, self.map.objects[i].clone()));
                updated.push(new);
            }
        }
        if updated.is_empty() && edit.timing.is_none() {
            return false;
        }
        edit.removed.sort_by_key(|(i, _)| *i);
        self.commit(edit, updated);
        true
    }

    fn duration_with(&self, s: &Slider, time: i32, beat_length: f64) -> f64 {
        let beat = self.beat_at(time);
        let per_beat = 100.0 * self.difficulty.slider_multiplier / divisor(beat_length);
        s.length * f64::from(s.slides.max(1)) / per_beat * beat
    }

    fn beat_at(&self, time: i32) -> f64 {
        timing::grid_at(&self.map.timing_points, f64::from(time)).map_or(500.0, |g| g.beat_length)
    }

    /// The beat length of a green line with which a slider lasts this long, or the closest that is
    /// possible.
    pub(super) fn beat_length_for(&self, s: &Slider, time: i32, duration: f64) -> f64 {
        let normal = self.duration_with(s, time, -100.0);
        let (slowest, fastest) = (*VELOCITY_RANGE.start(), *VELOCITY_RANGE.end());
        let beat_length = -100.0 / (normal / duration).clamp(slowest, fastest);
        // Rounding can end it a millisecond early, because the game cuts the rest off.
        let is_short = self.duration_with(s, time, beat_length).floor() < duration.floor();
        if is_short { beat_length * (1.0 + 1e-6) } else { beat_length }
    }

    /// A slider that keeps its shape but ends near `time`, on a beat snap tick with `snap`.
    pub fn stretched(&self, id: ObjectId, time: f64, snap: bool) -> Option<Stretched> {
        let o = &self.map.objects[self.map.index_of(id)?];
        let (s, points) = (o.slider()?, &self.map.timing_points);
        let start = f64::from(o.time);
        let duration = if snap {
            // Counted from the tick of its start, which was cut to a whole millisecond.
            let tick = timing::snap(points, start, self.divisor);
            let start = if (tick - start).abs() < 1.0 { tick } else { start };
            let next = timing::step(points, start, self.divisor, 1);
            timing::snap(points, time, self.divisor).max(next) - start
        } else {
            time.round() - start
        };
        let mut preview = self.preview(o.clone())?;
        let mut beat_length = self.beat_length_for(s, o.time, duration.max(1.0));
        let end = start + self.duration_with(s, o.time, beat_length).floor();
        if end == preview.derived.end_time {
            // Back where it was, so nothing changes, not even by rounding.
            beat_length = beat_length_at(points, o.time);
        }
        preview.derived.end_time = end;
        Some(Stretched { velocity: velocity(beat_length), preview, beat_length })
    }

    /// Applies it as one undo step. Returns whether anything changed.
    pub fn stretch(&mut self, to: &Stretched) -> bool {
        self.change_with_velocities(vec![], &Wanted::from([(to.preview.object.time, to.beat_length)]))
    }

    /// Changes the velocity of the selected sliders by `step`, or with nothing selected the one at
    /// `time`. The sliders keep their duration, so they get longer or shorter. Returns the new
    /// velocity of the first one.
    pub fn change_velocity(&mut self, step: f64, time: i32) -> Result<f64, &'static str> {
        if !self.map.timing_points.iter().any(TimingPoint::is_usable_red) {
            return Err("Add a red line first. Green lines continue its beats.");
        }
        let times: Vec<i32> = if self.selection.is_empty() {
            vec![time]
        } else {
            self.selected_objects().filter(|o| o.is_slider()).map(|o| o.time).collect()
        };
        let Some(&first) = times.first() else { return Err("Select sliders to change their velocity.") };
        let points = &self.map.timing_points;
        let changed = |time: i32| {
            let new = velocity(beat_length_at(points, time)) + step;
            -100.0 / ((new * 1e6).round() / 1e6).clamp(*VELOCITY_RANGE.start(), *VELOCITY_RANGE.end())
        };
        let wanted: Wanted = times.into_iter().map(|t| (t, changed(t))).collect();
        let sliders = self.map.objects.iter().filter(|o| o.is_slider()).filter_map(|o| {
            let new = divisor(*wanted.get(&o.time)?);
            let mut o = o.clone();
            let ratio = divisor(beat_length_at(points, o.time)) / new;
            o.slider_mut()?.length *= ratio;
            Some(o)
        });
        let sliders = sliders.collect();
        if self.change_with_velocities(sliders, &wanted) {
            Ok(self.velocity_at(first))
        } else {
            Err("Slider velocities go from 0.1x to 10x.")
        }
    }
}

/// A slider with another duration but the same shape, which is not applied yet.
#[derive(Clone, Debug)]
pub struct Stretched {
    pub preview: Preview,
    /// Its new slider velocity.
    pub velocity: f64,
    beat_length: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Beatmap;

    /// Beats of 400 ms, and 100 pixels per beat. The sliders last one beat each.
    fn editor() -> Editor {
        let map = "osu file format v14\n\n[Editor]\nBeatDivisor: 4\n\n[Difficulty]\nSliderMultiplier:1\n\n\
            [TimingPoints]\n0,400,4,2,1,60,1,1\n4000,-50,4,1,0,50,0,0\n\n[HitObjects]\n\
            0,0,800,2,0,L|100:0,1,100\n0,0,1600,2,0,L|100:0,1,100\n0,0,2400,2,0,L|100:0,1,100\n\
            0,0,4000,2,0,L|200:0,1,200\n";
        Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), "map.osu".into())
    }

    fn green(e: &Editor) -> Vec<String> {
        e.map().timing_points.iter().filter(|p| !p.uninherited).map(|p| p.to_line()).collect()
    }

    fn ends(e: &Editor) -> Vec<f64> {
        e.objects().map(|(_, d)| d.end_time).collect()
    }

    fn select(e: &mut Editor, places: &[usize]) {
        e.clear_selection();
        let ids: Vec<ObjectId> = places.iter().map(|&i| e.map().objects[i].id).collect();
        ids.into_iter().for_each(|id| e.toggle_selected(id));
    }

    #[test]
    fn stretching_changes_only_one_slider() {
        let mut e = editor();
        let id = e.map().objects[1].id;
        let before = e.map().serialize();
        let to = e.stretched(id, 2190.0, true).unwrap();
        assert_eq!(to.preview.derived.end_time, 2200.0);
        assert!((to.velocity - 0.666667).abs() < 1e-5);
        assert!(e.stretch(&to));
        assert_eq!(ends(&e), [1200.0, 2200.0, 2800.0, 4400.0]);
        // The line for the slider, and the one with which the next one keeps its velocity.
        assert_eq!(green(&e).len(), 3);
        assert!(green(&e)[0].starts_with("1600,-15") && green(&e)[1] == "2400,-100,4,2,1,60,0,1");
        assert_eq!(e.map().objects[1].slider().unwrap().length, 100.0);
        // The same lines are used again.
        let to = e.stretched(id, 1800.0, true).unwrap();
        assert!(e.stretch(&to));
        assert_eq!((ends(&e)[1], green(&e)[0].as_str()), (1800.0, "1600,-50,4,2,1,60,0,1"));
        assert_eq!(green(&e).len(), 3);
        let same = e.stretched(id, 1810.0, true).unwrap();
        assert!(!e.stretch(&same), "nothing changed");
        assert!(e.undo() && e.undo());
        assert_eq!(e.map().serialize(), before);
    }

    #[test]
    fn stretching_can_ignore_the_beat_and_stops_at_the_limits() {
        let e = editor();
        let id = e.map().objects[1].id;
        for ms in [137, 333, 999, 1234] {
            let to = e.stretched(id, 1600.0 + f64::from(ms), false).unwrap();
            assert_eq!(to.preview.derived.end_time, 1600.0 + f64::from(ms));
        }
        let to = |time| e.stretched(id, time, true).unwrap();
        assert_eq!((to(1e6).velocity, to(1e6).preview.derived.end_time), (0.1, 5600.0));
        assert_eq!(to(0.0).preview.derived.end_time, 1700.0, "at least one tick");
    }

    #[test]
    fn velocity_steps_keep_the_duration() {
        let mut e = editor();
        select(&mut e, &[0, 1]);
        assert_eq!(e.change_velocity(0.01, 0), Ok(1.01));
        assert_eq!(e.change_velocity(0.1, 0), Ok(1.11));
        assert_eq!(ends(&e), [1200.0, 2000.0, 2800.0, 4400.0]);
        let length = |e: &Editor, i: usize| e.map().objects[i].slider().unwrap().length;
        assert!((length(&e, 0) - 111.0).abs() < 1e-4 && length(&e, 2) == 100.0);
        // Both follow one line, and the third has its own.
        assert_eq!(green(&e).len(), 3);
        assert_eq!((e.velocity_at(800), e.velocity_at(2400), e.velocity_at(4000)), (1.11, 1.0, 2.0));
        // With nothing selected, the line at the time is changed or added.
        e.clear_selection();
        assert_eq!(e.change_velocity(-0.1, 4000), Ok(1.9));
        assert!((length(&e, 3) - 190.0).abs() < 1e-4);
        assert_eq!(e.change_velocity(0.5, 6000), Ok(2.4));
        assert_eq!(green(&e).last().unwrap(), "6000,-41.6666666666667,4,1,0,50,0,0");
        assert_eq!(e.change_velocity(20.0, 6000), Ok(10.0));
        assert!(e.change_velocity(1.0, 6000).is_err());
    }
}
