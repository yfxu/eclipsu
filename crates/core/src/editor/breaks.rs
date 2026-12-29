//! Breaks: times without objects, in which the player can rest.

use super::Editor;
use super::undo::{Edit, SectionEdit};
use crate::beatmap::{HitObject, timing};

/// From the end of an object to the break after it, in milliseconds.
const GAP: f64 = 200.0;
/// Stable's shortest break, in milliseconds.
const SHORTEST: f64 = 650.0;

const NO_ROOM: &str = "There is no room for a break here.";

/// Start and end in milliseconds.
pub type Break = (f64, f64);

impl Editor {
    /// The longest break that fits between the objects around `time`.
    fn room(&self, time: f64) -> Option<Break> {
        let before = self.objects().filter(|(o, _)| f64::from(o.time) <= time).map(|(_, d)| d.end_time);
        let after = self.map.objects.iter().map(|o| f64::from(o.time)).find(|&t| t > time)?;
        let last_end = before.reduce(f64::max)?;
        let (from, to) = (last_end + GAP, (after - self.difficulty.preempt()).floor());
        (to - from >= SHORTEST).then_some((from, to))
    }

    /// Adds a break that fills the gap at the current time.
    pub fn add_break(&mut self) -> Result<(), &'static str> {
        let (from, to) = self.room(self.time).ok_or(NO_ROOM)?;
        let mut breaks = self.map.breaks();
        if breaks.iter().any(|b| b.0 < to && b.1 > from) {
            return Err("There already is a break here.");
        }
        breaks.push((from, to));
        breaks.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.set_breaks(&breaks);
        Ok(())
    }

    /// Removes the break at the current time.
    pub fn remove_break(&mut self) -> Result<(), &'static str> {
        let mut breaks = self.map.breaks();
        let at = breaks.iter().position(|b| (b.0..=b.1).contains(&self.time));
        breaks.remove(at.ok_or("There is no break at the current time.")?);
        self.set_breaks(&breaks);
        Ok(())
    }

    /// Makes every break fill the gap it is in. Breaks without enough room are left alone.
    pub fn reset_breaks(&mut self) -> bool {
        let mut breaks = self.map.breaks();
        for b in &mut breaks {
            *b = self.room((b.0 + b.1) / 2.0).unwrap_or(*b);
        }
        // Two breaks may have been in one gap.
        breaks.dedup();
        self.set_breaks(&breaks)
    }

    /// Where a break would be with its start or end moved to `time`.
    pub fn drag_break(&self, index: usize, is_end: bool, time: f64, snap: bool) -> Option<Break> {
        let (from, to) = *self.map.breaks().get(index)?;
        // Breaks closer to the objects than usual stay possible.
        let (low, high) = self.room((from + to) / 2.0).unwrap_or((from, to));
        let (low, high) = (low.min(from), high.max(to));
        let time = if snap { timing::snap(&self.map.timing_points, time, self.divisor) } else { time };
        let time = f64::from(timing::to_object_time(time));
        let shortest = SHORTEST.min(to - from);
        Some(if is_end {
            (from, time.clamp(from + shortest, high.max(from + shortest)))
        } else {
            (time.clamp(low.min(to - shortest), to - shortest), to)
        })
    }

    pub fn change_break(&mut self, index: usize, new: Break) -> bool {
        let mut breaks = self.map.breaks();
        let Some(b) = breaks.get_mut(index) else { return false };
        *b = new;
        self.set_breaks(&breaks)
    }

    fn set_breaks(&mut self, breaks: &[Break]) -> bool {
        let settings = self.break_edit(breaks);
        if settings.is_empty() {
            return false;
        }
        self.commit(Edit { settings, ..Edit::default() }, vec![]);
        true
    }

    fn break_edit(&self, breaks: &[Break]) -> Vec<SectionEdit> {
        let mut changed = self.map.only_settings();
        changed.set_breaks(breaks);
        SectionEdit::between(&self.map, &changed, &["Events"])
    }

    /// The change that takes breaks out of the way of objects that were just added or moved.
    pub(super) fn make_room(&self, added: &[(usize, HitObject)]) -> Vec<SectionEdit> {
        let old = self.map.breaks();
        if old.is_empty() || added.is_empty() {
            return vec![];
        }
        let preempt = self.difficulty.preempt();
        let spans: Vec<(f64, f64)> =
            added.iter().map(|(_, o)| (f64::from(o.time), self.end_time(o))).collect();
        let keep = |&(mut from, mut to): &Break| {
            for &(start, end) in &spans {
                if start < to && end > from {
                    // The longer part stays.
                    let (before, after) = ((start - preempt).floor(), end + GAP);
                    if before - from >= to - after { to = before } else { from = after }
                }
            }
            Some((from, to))
        };
        let new: Vec<Break> =
            old.iter().filter_map(|b| keep(b).filter(|new| new == b || new.1 - new.0 >= SHORTEST)).collect();
        if new == old { vec![] } else { self.break_edit(&new) }
    }

    /// Makes the song preview in stable's menu start at the current time.
    pub fn set_preview_point(&mut self) -> bool {
        let mut changed = self.map.only_settings();
        changed.set("General", "PreviewTime", &(self.time.floor() as i32).to_string());
        let settings = SectionEdit::between(&self.map, &changed, &["General"]);
        if settings.is_empty() {
            return false;
        }
        self.commit(Edit { settings, ..Edit::default() }, vec![]);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::{Beatmap, Point};

    /// AR 9 objects appear 600 ms early. The slider ends at 1300.
    const MAP: &str = "osu file format v14\n\n[General]\nPreviewTime: -1\n\n[Events]\n\
//Background and Video events\n0,0,\"bg.jpg\",0,0\n//Break Periods\n//Storyboard Layer 0 (Background)\n\n\
[Difficulty]\nApproachRate:9\nSliderMultiplier:1\n\n[TimingPoints]\n0,300,4,2,1,60,1,0\n\n[HitObjects]\n\
100,100,1000,2,0,L|200:100,1,100\n100,100,9000,1,0\n100,100,9300,1,0\n";

    fn editor() -> Editor {
        Editor::new(Beatmap::parse(MAP.as_bytes()).unwrap(), "unused".into())
    }

    #[test]
    fn breaks_fill_the_gap_and_can_be_undone() {
        let mut e = editor();
        e.time = 5000.0;
        e.add_break().unwrap();
        assert_eq!(e.map.breaks(), [(1500.0, 8400.0)]);
        assert_eq!(e.map.serialize(), MAP.replace("Periods\n", "Periods\n2,1500,8400\n"));
        assert!(e.add_break().is_err());
        for time in [500.0, 9100.0, 9900.0] {
            e.time = time;
            assert_eq!(e.add_break(), Err(NO_ROOM), "{time}");
            assert!(e.remove_break().is_err());
        }
        e.undo();
        assert_eq!(e.map.serialize(), MAP);
        e.redo();
        e.time = 5000.0;
        e.remove_break().unwrap();
        assert_eq!(e.map.serialize(), MAP);
    }

    #[test]
    fn dragged_breaks_stay_between_the_objects() {
        let mut e = editor();
        e.time = 5000.0;
        e.add_break().unwrap();
        assert_eq!(e.drag_break(0, false, 3010.0, true), Some((3000.0, 8400.0)));
        assert_eq!(e.drag_break(0, false, 3010.0, false), Some((3010.0, 8400.0)));
        assert_eq!(e.drag_break(0, false, 0.0, true), Some((1500.0, 8400.0)));
        assert_eq!(e.drag_break(0, true, 20000.0, true), Some((1500.0, 8400.0)));
        assert_eq!(e.drag_break(0, true, 0.0, true), Some((1500.0, 2150.0)));
        assert!(e.change_break(0, (3000.0, 6000.0)));
        assert!(e.reset_breaks());
        assert_eq!(e.map.breaks(), [(1500.0, 8400.0)]);
        assert!(!e.reset_breaks());
    }

    #[test]
    fn objects_push_breaks_away_in_the_same_undo_step() {
        let mut e = editor();
        e.time = 5000.0;
        e.add_break().unwrap();
        let before = e.map.serialize();
        e.time = 3000.0;
        e.place_circle(Point::new(1, 1), false);
        assert_eq!(e.map.breaks(), [(3200.0, 8400.0)]);
        e.undo();
        assert_eq!(e.map.serialize(), before);
        e.time = 7500.0;
        e.place_circle(Point::new(1, 1), false);
        assert_eq!(e.map.breaks(), [(1500.0, 6900.0)]);
        e.time = 4200.0;
        e.place_circle(Point::new(1, 1), false);
        e.time = 5400.0;
        e.place_circle(Point::new(1, 1), false);
        assert_eq!(e.map.breaks(), [(5600.0, 6900.0)]);
        e.time = 6300.0;
        e.place_circle(Point::new(1, 1), false);
        assert_eq!(e.map.breaks(), [], "nothing long enough is left");
    }

    #[test]
    fn sets_the_preview_point() {
        let mut e = editor();
        e.time = 1234.5;
        assert!(e.set_preview_point());
        assert!(!e.set_preview_point());
        assert_eq!(e.map.serialize(), MAP.replace("PreviewTime: -1", "PreviewTime: 1234"));
        e.undo();
        assert_eq!(e.map.serialize(), MAP);
    }
}
