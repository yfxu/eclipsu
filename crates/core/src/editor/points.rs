//! Adding, changing and deleting timing points.

use super::undo::{Edit, TimingEdit};
use super::{Editor, SampleSet};
use crate::beatmap::{HitObject, Kind, TimingPoint, timing};
use std::collections::{BTreeSet, HashMap};

pub(super) const KIAI: i32 = 1;
const OMIT_BAR_LINE: i32 = 8;

pub const VOLUME_RANGE: std::ops::RangeInclusive<i32> = 5..=100;
pub const VELOCITY_RANGE: std::ops::RangeInclusive<f64> = 0.1..=10.0;
pub const BPM_RANGE: std::ops::RangeInclusive<f64> = 1.0..=10_000.0;

/// A change to the selected points of a [`TimingDraft`]. Those it does not apply to are skipped,
/// for example inherited points when setting the BPM.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointChange {
    /// Moves by this many milliseconds.
    Shift(i32),
    /// Moves to this time.
    MoveTo(f64),
    Bpm(f64),
    Meter(i32),
    /// Slider velocity multiplier.
    Velocity(f64),
    SampleSet(SampleSet),
    SampleIndex(i32),
    Volume(i32),
    Kiai(bool),
    OmitBarLine(bool),
}

/// What happens to the objects when a [`TimingDraft`] is applied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObjectOptions {
    /// Keep objects and green lines on the same beats.
    pub scale: bool,
    /// Move objects to the nearest beat snap tick.
    pub snap: bool,
    /// Change slider lengths to whole beat snap ticks.
    pub resnap_lengths: bool,
}

impl PointChange {
    fn apply(self, p: &mut TimingPoint) {
        let flag = |p: &mut TimingPoint, flag: i32, on| {
            p.effects = if on { p.effects | flag } else { p.effects & !flag };
        };
        match self {
            Self::Shift(by) => p.time += f64::from(by),
            Self::MoveTo(time) => p.time = time,
            Self::Bpm(bpm) if p.uninherited => {
                p.beat_length = 60_000.0 / bpm.clamp(*BPM_RANGE.start(), *BPM_RANGE.end());
            }
            Self::Meter(meter) if p.uninherited => p.meter = meter.max(1),
            Self::Velocity(v) if !p.uninherited => {
                p.beat_length = -100.0 / v.clamp(*VELOCITY_RANGE.start(), *VELOCITY_RANGE.end());
            }
            Self::SampleSet(set) => p.sample_set = set.number(),
            Self::SampleIndex(index) => p.sample_index = index.max(0),
            Self::Volume(v) => p.volume = v.clamp(*VOLUME_RANGE.start(), *VOLUME_RANGE.end()),
            Self::Kiai(on) => flag(p, KIAI, on),
            Self::OmitBarLine(on) if p.uninherited => flag(p, OMIT_BAR_LINE, on),
            _ => {}
        }
    }
}

/// Puts a point where it belongs. At the same time, red lines come before green ones,
/// as in files saved by stable.
pub(super) fn insert(points: &mut Vec<TimingPoint>, new: TimingPoint) {
    let before =
        |p: &TimingPoint| p.time < new.time || (p.time == new.time && (p.uninherited || !new.uninherited));
    let at = points.partition_point(before);
    points.insert(at, new);
}

/// The red line whose beats an object follows.
fn section_of(points: &[TimingPoint], time: i32) -> Option<&TimingPoint> {
    // Object times are truncated, so a line may be a fraction later than its object.
    let reached = |p: &&TimingPoint| p.time < f64::from(time) + 1.0;
    let mut reds = points.iter().filter(|p| p.is_usable_red()).peekable();
    let first = reds.peek().copied();
    reds.take_while(reached).last().or(first)
}

/// How many beats after a red line an object is. Undoes the truncation of object times
/// if the object is on a common beat snap.
fn beats_after(red: &TimingPoint, time: i32) -> f64 {
    let raw = (f64::from(time) - red.time) / red.beat_length;
    for divisor in [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 5.0, 7.0, 9.0, 12.0, 16.0] {
        let beats = (raw * divisor - 1e-6).ceil() / divisor;
        if timing::to_object_time(red.time + beats * red.beat_length) == time {
            return beats;
        }
    }
    raw
}

/// Edited timing points that the map does not have yet. [`Editor::apply_timing`]
/// applies them.
pub struct TimingDraft {
    /// The map's points when the draft was made.
    base: Vec<TimingPoint>,
    points: Vec<TimingPoint>,
    /// Ids of the selected points.
    selection: BTreeSet<u32>,
    /// Earlier and undone states of `points`.
    done: Vec<Vec<TimingPoint>>,
    undone: Vec<Vec<TimingPoint>>,
    default_set: SampleSet,
}

fn same_points(a: &[TimingPoint], b: &[TimingPoint]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id && a.same_data(b))
}

impl TimingDraft {
    pub fn new(editor: &Editor) -> Self {
        let points = editor.map.timing_points.clone();
        Self {
            base: points.clone(),
            points,
            selection: BTreeSet::new(),
            done: vec![],
            undone: vec![],
            default_set: editor.default_sample_set(),
        }
    }

    /// Whether there are changes to apply.
    pub fn is_staged(&self) -> bool {
        !same_points(&self.base, &self.points)
    }

    /// Follows the map if it was changed and nothing is staged.
    pub fn follow(&mut self, editor: &Editor) {
        if !same_points(&self.base, &editor.map.timing_points) && !self.is_staged() {
            self.reset(editor);
        }
    }

    /// Drops all staged changes.
    pub fn reset(&mut self, editor: &Editor) {
        let selection = std::mem::take(&mut self.selection);
        *self = Self::new(editor);
        self.select(selection);
    }

    pub fn points(&self) -> &[TimingPoint] {
        &self.points
    }

    /// Whether a point is new or differs from the map.
    pub fn is_changed(&self, p: &TimingPoint) -> bool {
        self.base.iter().find(|b| b.id == p.id).is_none_or(|b| !b.same_data(p))
    }

    pub fn selected(&self) -> impl Iterator<Item = &TimingPoint> {
        self.points.iter().filter(|p| self.selection.contains(&p.id))
    }

    pub fn selection(&self) -> &BTreeSet<u32> {
        &self.selection
    }

    pub fn select(&mut self, ids: impl IntoIterator<Item = u32>) {
        self.selection = ids.into_iter().filter(|id| self.points.iter().any(|p| p.id == *id)).collect();
    }

    pub fn select_all(&mut self) {
        self.selection = self.points.iter().map(|p| p.id).collect();
    }

    /// The timing point in effect at a time.
    pub fn current(&self, time: f64) -> Option<&TimingPoint> {
        self.points.iter().take_while(|p| p.time <= time).last()
    }

    fn replace(&mut self, points: Vec<TimingPoint>) {
        self.done.push(std::mem::replace(&mut self.points, points));
        self.undone.clear();
    }

    /// Reverts the latest change that is not applied yet.
    pub fn undo(&mut self) -> bool {
        let Some(points) = self.done.pop() else { return false };
        self.undone.push(std::mem::replace(&mut self.points, points));
        self.select(self.selection.clone());
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(points) = self.undone.pop() else { return false };
        self.done.push(std::mem::replace(&mut self.points, points));
        self.select(self.selection.clone());
        true
    }

    /// Adds a point at the editor's time and selects it. It copies what is in effect
    /// there, so that a new green line changes nothing at first.
    pub fn add(&mut self, editor: &mut Editor, uninherited: bool) -> Result<(), &'static str> {
        self.add_at(editor, f64::from(timing::to_object_time(editor.time)), uninherited)
    }

    fn add_at(&mut self, editor: &mut Editor, time: f64, uninherited: bool) -> Result<(), &'static str> {
        let points = &self.points;
        if let Some(p) = points.iter().find(|p| p.time == time && p.uninherited == uninherited) {
            self.selection = BTreeSet::from([p.id]);
            return Err("There already is such a line at this time. It is now selected.");
        }
        let red = section_of(points, time as i32);
        if !uninherited && red.is_none() {
            return Err("Add a red line first. Green lines continue its beats.");
        }
        let mut new = match self.current(time).or(points.first()) {
            Some(p) => p.clone(),
            None => {
                let mut p = TimingPoint::new(time, 500.0, true);
                p.sample_set = self.default_set.number();
                p
            }
        };
        let velocity = Some(new.beat_length).filter(|b| !new.uninherited && b.is_finite() && *b < 0.0);
        new.beat_length =
            if uninherited { red.map_or(500.0, |r| r.beat_length) } else { velocity.unwrap_or(-100.0) };
        new.meter = red.map_or(4, |r| r.meter);
        (new.time, new.uninherited) = (time, uninherited);
        new.effects &= KIAI;
        new.id = editor.map.new_id().0;
        self.selection = BTreeSet::from([new.id]);
        let mut points = points.clone();
        insert(&mut points, new);
        self.replace(points);
        Ok(())
    }

    /// Deletes the selected points, but never the last red line.
    pub fn delete(&mut self) -> Result<(), &'static str> {
        let selection = self.selection.clone();
        self.delete_ids(&selection)
    }

    fn delete_ids(&mut self, ids: &BTreeSet<u32>) -> Result<(), &'static str> {
        let mut points = self.points.clone();
        points.retain(|p| !ids.contains(&p.id));
        if points.len() == self.points.len() {
            return Ok(());
        }
        let has_red = |points: &[TimingPoint]| points.iter().any(TimingPoint::is_usable_red);
        if has_red(&self.points) && !has_red(&points) {
            return Err("A map needs at least one red line, so it was not deleted.");
        }
        self.replace(points);
        self.select(self.selection.clone());
        Ok(())
    }

    /// Deletes the point in effect at a time.
    pub fn delete_current(&mut self, time: f64) -> Result<(), &'static str> {
        let Some(id) = self.current(time).map(|p| p.id) else { return Ok(()) };
        if self.points.iter().find(|p| p.uninherited).is_some_and(|p| p.id == id) {
            return Err("The first red line can only be deleted in the list of the timing window.");
        }
        self.delete_ids(&BTreeSet::from([id]))
    }

    /// Changes the selected points. Returns whether anything changed.
    pub fn change(&mut self, change: PointChange) -> bool {
        let selection = self.selection.clone();
        self.change_ids(&selection, &[change])
    }

    /// Changes one point in one step, whether it is selected or not.
    pub fn change_point(&mut self, id: u32, changes: &[PointChange]) -> bool {
        self.change_ids(&BTreeSet::from([id]), changes)
    }

    fn change_ids(&mut self, ids: &BTreeSet<u32>, changes: &[PointChange]) -> bool {
        let mut changed = vec![];
        for p in self.points.iter().filter(|p| ids.contains(&p.id)) {
            let mut new = p.clone();
            changes.iter().for_each(|c| c.apply(&mut new));
            if !new.same_data(p) {
                changed.push(new);
            }
        }
        if changed.is_empty() {
            return false;
        }
        let points = with_changed(&self.points, changed);
        self.replace(points);
        true
    }
}

/// Replaces points by changed ones with the same id, and sorts those in again.
fn with_changed(points: &[TimingPoint], changed: Vec<TimingPoint>) -> Vec<TimingPoint> {
    let ids: BTreeSet<u32> = changed.iter().map(|p| p.id).collect();
    let mut points: Vec<_> = points.iter().filter(|p| !ids.contains(&p.id)).cloned().collect();
    for p in changed {
        insert(&mut points, p);
    }
    points
}

impl Editor {
    /// Applies a draft as one undo step. Returns whether anything changed.
    pub fn apply_timing(&mut self, draft: &TimingDraft, options: ObjectOptions) -> bool {
        let old = &self.map.timing_points;
        let mut points = draft.points.clone();
        if same_points(old, &points) {
            return false;
        }
        let new_by_id: HashMap<u32, &TimingPoint> = draft.points.iter().map(|p| (p.id, p)).collect();
        // The red line that a time belongs to and its new state, if its beats moved.
        let moved_red = |time: i32| {
            let from = section_of(old, time)?;
            let to = *new_by_id.get(&from.id)?;
            let same = from.time == to.time && from.beat_length == to.beat_length;
            (!same && to.is_usable_red()).then_some((from, to))
        };
        let scaled = |time: i32| match moved_red(time) {
            Some((from, to)) if options.scale => {
                timing::to_object_time(to.time + beats_after(from, time) * to.beat_length)
            }
            _ => time,
        };
        if options.scale {
            // Green lines that were moved by hand stay there.
            let along = old.iter().filter(|p| !p.uninherited).filter_map(|p| {
                let mut new = (*new_by_id.get(&p.id).filter(|new| new.time == p.time)?).clone();
                let time = timing::to_object_time(p.time);
                let to = scaled(time);
                new.time = f64::from(to);
                (to != time).then_some(new)
            });
            points = with_changed(&points, along.collect());
        }

        let mut edit = Edit::default();
        let mut updated = vec![];
        let beats = |points: &[TimingPoint], time| section_of(points, time).map(|r| (r.time, r.beat_length));
        let move_time = |time: i32| {
            let to = scaled(time);
            if options.snap && beats(old, time) != beats(&points, to) {
                timing::to_object_time(timing::snap(&points, f64::from(to), self.divisor))
            } else {
                to
            }
        };
        for (i, o) in self.map.objects.iter().enumerate() {
            let mut new = o.clone();
            new.time = move_time(o.time);
            if let Kind::Spinner { end } | Kind::Hold { end } = &mut new.kind {
                *end = move_time(*end).max(new.time);
            }
            if options.resnap_lengths {
                self.resnap_length(&mut new, o, &points, self.difficulty.slider_multiplier);
            }
            if !new.same_data(o) {
                edit.removed.push((i, o.clone()));
                updated.push(new);
            }
        }
        edit.timing = TimingEdit::between(old, &points);
        self.commit(edit, updated);
        true
    }

    /// The line that decides what `change` changes at a time. For the velocity it is a green
    /// one, for the BPM and meter a red one. `None` if there is none.
    pub fn line_for(&self, change: PointChange, time: f64) -> Option<&TimingPoint> {
        let points = &self.map.timing_points;
        let reached = &points[..points.partition_point(|p| p.time <= time)];
        let last = reached.last();
        match change {
            PointChange::Velocity(_) => {
                let same_time = |p: &&TimingPoint| last.is_some_and(|l| l.time == p.time);
                reached.iter().rev().take_while(same_time).find(|p| !p.uninherited)
            }
            PointChange::Bpm(_) | PointChange::Meter(_) => {
                let mut reds = points.iter().filter(|p| p.is_usable_red());
                reached.iter().rfind(|p| p.is_usable_red()).or(reds.next())
            }
            _ => last.or(points.first()),
        }
    }

    /// Changes the line in effect at a time, or with `new` adds a green line there first, all
    /// as one undo step. Without `changes` the new line only repeats what is in effect.
    pub fn change_line(
        &mut self,
        kind: PointChange,
        changes: &[PointChange],
        time: f64,
        new: bool,
    ) -> Result<(), &'static str> {
        let mut draft = TimingDraft::new(self);
        if new {
            draft.add_at(self, time, false)?;
        } else {
            let line = self.line_for(kind, time).ok_or("There is no such line at this time yet.")?;
            draft.select([line.id]);
        }
        for change in changes {
            draft.change(*change);
        }
        self.apply_timing(&draft, ObjectOptions::default());
        Ok(())
    }

    /// Changes one point as one undo step, and leaves the objects as they are. Returns whether
    /// anything changed.
    pub fn change_point(&mut self, id: u32, changes: &[PointChange]) -> bool {
        let mut draft = TimingDraft::new(self);
        draft.change_point(id, changes) && self.apply_timing(&draft, ObjectOptions::default())
    }

    /// Adds a red or green line at the current time as one undo step, and returns its id.
    pub fn add_line(&mut self, uninherited: bool) -> Result<u32, &'static str> {
        let mut draft = TimingDraft::new(self);
        draft.add(self, uninherited)?;
        self.apply_timing(&draft, ObjectOptions::default());
        draft.selection().first().copied().ok_or("The line was not added.")
    }

    /// Deletes one point as one undo step, but never the last red line.
    pub fn delete_point(&mut self, id: u32) -> Result<(), &'static str> {
        let mut draft = TimingDraft::new(self);
        draft.delete_ids(&BTreeSet::from([id]))?;
        self.apply_timing(&draft, ObjectOptions::default());
        Ok(())
    }

    /// Deletes the point in effect at the current time.
    pub fn delete_current_point(&mut self) -> Result<(), &'static str> {
        let mut draft = TimingDraft::new(self);
        draft.delete_current(self.time)?;
        self.apply_timing(&draft, ObjectOptions::default());
        Ok(())
    }

    /// Fits a slider's length to the beat snap if its velocity changed.
    pub(super) fn resnap_length(
        &self,
        new: &mut HitObject,
        old: &HitObject,
        points: &[TimingPoint],
        multiplier: f64,
    ) {
        let sm = self.difficulty.slider_multiplier;
        let before = timing::pixels_per_beat(&self.map.timing_points, f64::from(old.time), sm);
        let per_beat = timing::pixels_per_beat(points, f64::from(new.time), multiplier);
        let divisor = f64::from(self.divisor);
        if let Some(s) = new.slider_mut().filter(|_| before != per_beat) {
            let ticks = (s.length / per_beat * divisor).round().max(1.0);
            let length = per_beat * ticks / divisor;
            if length.is_finite() && length > 0.0 {
                s.length = length;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Beatmap;

    const NONE: ObjectOptions = ObjectOptions { scale: false, snap: false, resnap_lengths: false };

    fn editor(points: &str, objects: &str) -> Editor {
        let map = format!(
            "osu file format v14\n[General]\nSampleSet: Soft\n[Difficulty]\nSliderMultiplier:1\n\
             [TimingPoints]\n{points}\n[HitObjects]\n{objects}\n"
        );
        let mut e = Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), "x".into());
        e.song_length = Some(100_000.0);
        e
    }

    fn points(e: &Editor) -> Vec<String> {
        e.map().timing_points.iter().map(TimingPoint::to_line).collect()
    }

    fn times(e: &Editor) -> Vec<i32> {
        e.map().objects.iter().map(|o| o.time).collect()
    }

    fn draft(e: &Editor, selected: &[usize]) -> TimingDraft {
        let mut d = TimingDraft::new(e);
        d.select(selected.iter().map(|&i| e.map().timing_points[i].id));
        d
    }

    #[test]
    fn one_value_is_changed_in_the_line_in_effect_or_in_a_new_one() {
        let mut e = editor("0,500,4,2,1,60,1,1\n1000,-50,4,2,1,60,0,1\n2000,400,3,2,1,60,1,0", "");
        let velocity = PointChange::Velocity(1.5);
        let time = |e: &Editor, change, at| e.line_for(change, at).map(|p| p.time);
        assert_eq!(time(&e, velocity, 1500.0), Some(1000.0));
        assert_eq!(time(&e, velocity, 500.0), None, "red lines have no velocity");
        assert_eq!(time(&e, velocity, 2000.0), None, "a red line ends the green one");
        assert_eq!(time(&e, PointChange::Bpm(1.0), 1500.0), Some(0.0));
        assert_eq!(time(&e, PointChange::Volume(1), -5.0), Some(0.0));

        assert!(e.change_line(velocity, &[velocity], 500.0, false).is_err());
        e.change_line(velocity, &[PointChange::Velocity(4.0)], 1500.0, false).unwrap();
        assert_eq!(points(&e)[1], "1000,-25,4,2,1,60,0,1");
        e.change_line(velocity, &[velocity], 1500.0, true).unwrap();
        assert_eq!(points(&e)[2], "1500,-66.6666666666667,4,2,1,60,0,1", "the rest is copied");
        assert!(e.change_line(velocity, &[velocity], 1500.0, true).is_err(), "there is one already");
        assert!(e.undo(), "one step for adding and changing it");
        assert_eq!(points(&e).len(), 3);
        let volume = PointChange::Volume(30);
        e.change_line(volume, &[volume], 2500.0, false).unwrap();
        assert_eq!(points(&e)[2], "2000,400,3,2,1,30,1,0");
        let sounds = [PointChange::SampleSet(SampleSet::Drum), PointChange::SampleIndex(4)];
        e.change_line(sounds[0], &sounds, 2500.0, false).unwrap();
        assert_eq!(points(&e)[2], "2000,400,3,3,4,30,1,0");
        assert!(e.undo(), "one step for both");
        assert_eq!(points(&e)[2], "2000,400,3,2,1,30,1,0");
    }

    /// Changes one point and applies that.
    fn change(e: &mut Editor, index: usize, change: PointChange, options: ObjectOptions) {
        let mut d = draft(e, &[index]);
        assert!(d.change(change));
        assert!(e.apply_timing(&d, options));
    }

    #[test]
    fn new_lines_copy_what_is_in_effect() {
        let start = ["0,400,3,2,1,60,1,8", "1000,-50,4,3,2,40,0,1"];
        let mut e = editor(&start.join("\n"), "");
        let mut d = TimingDraft::new(&e);
        e.seek(2000.7);
        d.add(&mut e, false).unwrap();
        e.seek(3000.0);
        d.add(&mut e, true).unwrap();
        d.add(&mut e, false).unwrap();
        assert!(d.add(&mut e, true).is_err(), "already there");
        assert!(d.selected().count() == 1 && d.selected().all(|p| p.uninherited));
        assert_eq!(points(&e), start, "not applied yet");
        assert!(d.is_staged() && !e.is_dirty());
        assert!(e.apply_timing(&d, NONE));
        assert_eq!(
            points(&e)[2..],
            ["2000,-50,3,3,2,40,0,1", "3000,400,3,3,2,40,1,1", "3000,-100,3,3,2,40,0,1"]
        );
        e.undo();
        assert_eq!(points(&e), start, "one step");
        assert!(!e.is_dirty());
        e.redo();
        assert_eq!(points(&e).len(), 5);
    }

    #[test]
    fn a_map_without_timing_gets_its_first_line() {
        let mut e = editor("", "");
        let mut d = TimingDraft::new(&e);
        assert!(d.add(&mut e, false).is_err());
        e.seek(120.0);
        d.add(&mut e, true).unwrap();
        assert!(d.delete().is_err());
        assert!(d.delete_current(e.time).is_err());
        e.apply_timing(&d, NONE);
        assert_eq!(points(&e), ["120,500,4,2,0,100,1,0"]);
    }

    #[test]
    fn changes_apply_only_where_they_make_sense() {
        let mut e = editor("0,400,4,2,1,60,1,8\n1000,-100,4,2,1,60,0,0", "");
        let mut d = draft(&e, &[0, 1]);
        for change in [
            PointChange::Bpm(180.0),
            PointChange::Velocity(1.25),
            PointChange::Meter(3),
            PointChange::SampleSet(SampleSet::Drum),
            PointChange::SampleIndex(2),
            PointChange::Volume(1),
            PointChange::Kiai(true),
        ] {
            assert!(d.change(change), "{change:?}");
            assert!(!d.change(change), "{change:?} twice");
        }
        e.apply_timing(&d, NONE);
        assert_eq!(points(&e), ["0,333.333333333333,3,3,2,5,1,9", "1000,-80,4,3,2,5,0,1"]);
    }

    #[test]
    fn staged_changes_can_be_undone_and_dropped() {
        let mut e = editor("0,400,4,2,1,60,1,0\n500,-50,4,2,1,60,0,0", "");
        let mut d = draft(&e, &[1]);
        d.change(PointChange::Volume(30));
        d.delete().unwrap();
        assert!(d.undo() && d.is_changed(&d.points()[1]) && !d.is_changed(&d.points()[0]));
        assert!(d.undo() && !d.is_staged() && !d.undo());
        assert!(d.redo() && d.is_staged());
        // The map changes meanwhile. Staged changes win, and otherwise the draft follows.
        change(&mut e, 0, PointChange::Volume(80), NONE);
        d.follow(&e);
        assert_eq!(d.points()[0].volume, 60);
        d.reset(&e);
        assert!(!d.is_staged());
        e.undo();
        d.follow(&e);
        assert_eq!(d.points()[0].volume, 60);
        assert!(!e.apply_timing(&d, NONE), "nothing to apply");
    }

    #[test]
    fn moved_lines_are_sorted_and_stay_selected() {
        let e = editor("0,400,4,2,1,60,1,0\n500,-50,4,2,1,60,0,0\n1000,300,4,2,1,60,1,0", "");
        let mut d = draft(&e, &[1]);
        d.change(PointChange::Shift(500));
        let kinds = |d: &TimingDraft| d.points().iter().map(|p| p.uninherited).collect::<Vec<_>>();
        assert_eq!(kinds(&d), [true, true, false]);
        d.change(PointChange::Shift(1));
        assert_eq!(d.selected().next().unwrap().time, 1001.0);
    }

    #[test]
    fn objects_only_move_when_asked() {
        // 170 BPM: beats are truncated to 0, 352, 705, 1058. The last one is off the beat.
        let reds = "0,352.941176470588,4,2,1,60,1,0\n700,-50,4,2,1,60,0,0\n4000,500,4,2,1,60,1,0";
        let objects = "9,9,0,1,0\n9,9,352,1,0\n9,9,705,1,0\n9,9,1058,8,0,1411\n9,9,1500,1,0\n9,9,4500,1,0";
        let mut e = editor(reds, objects);
        let scale = ObjectOptions { scale: true, ..NONE };
        change(&mut e, 0, PointChange::Bpm(120.0), NONE);
        assert_eq!(times(&e), [0, 352, 705, 1058, 1500, 4500]);
        e.undo();
        change(&mut e, 0, PointChange::Bpm(120.0), scale);
        assert_eq!(times(&e), [0, 500, 1000, 1500, 2125, 4500]);
        assert!(matches!(e.map().objects[3].kind, Kind::Spinner { end: 2000 }));
        assert_eq!(e.map().timing_points[1].time, 991.0, "green lines move along");
        change(&mut e, 0, PointChange::Shift(-20), scale);
        assert_eq!(times(&e), [-20, 480, 980, 1480, 2105, 4500]);
        e.undo();
        e.undo();
        assert_eq!(times(&e), [0, 352, 705, 1058, 1500, 4500], "one step each");
        assert!(!e.is_dirty());
        change(&mut e, 0, PointChange::Shift(10), ObjectOptions { snap: true, ..NONE });
        assert_eq!(times(&e)[..3], [10, 362, 715]);
    }

    #[test]
    fn several_staged_changes_move_objects_once() {
        let mut e = editor("0,400,4,2,1,60,1,0\n400,-50,4,2,1,60,0,0", "9,9,800,1,0\n9,9,1200,1,0");
        let mut d = draft(&e, &[0]);
        d.change(PointChange::Bpm(120.0));
        d.change(PointChange::Shift(100));
        d.change(PointChange::Shift(-50));
        d.select([e.map().timing_points[1].id]);
        d.change(PointChange::Volume(20));
        e.apply_timing(&d, ObjectOptions { scale: true, ..NONE });
        assert_eq!(times(&e), [1050, 1550]);
        assert_eq!(points(&e), ["50,500,4,2,1,60,1,0", "550,-50,4,2,1,20,0,0"]);
    }

    #[test]
    fn slider_lengths_follow_the_velocity_when_asked() {
        let mut e = editor("0,400,4,2,1,60,1,0\n0,-100,4,2,1,60,0,0", "0,0,400,2,0,L|100:0,1,100");
        let end = |e: &Editor| e.objects().next().unwrap().1.end_time;
        change(&mut e, 1, PointChange::Velocity(1.5), NONE);
        assert_eq!(end(&e), 666.0);
        e.undo();
        change(&mut e, 1, PointChange::Velocity(1.5), ObjectOptions { resnap_lengths: true, ..NONE });
        // 150 px per beat, so 100 px become 112.5 px, which are 3/4 beat.
        assert_eq!(e.map().objects[0].slider().unwrap().length.round(), 113.0);
        assert_eq!(end(&e), 700.0);
    }

    #[test]
    fn deletes_the_current_line_but_not_the_first_red_one() {
        let mut e = editor("0,400,4,2,1,60,1,0\n500,-50,4,2,1,60,0,0", "");
        e.seek(700.0);
        e.delete_current_point().unwrap();
        assert_eq!(points(&e).len(), 1);
        assert!(e.delete_current_point().is_err());
    }
}
