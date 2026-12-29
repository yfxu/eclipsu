//! Copying and pasting objects, and the timestamps shared with other programs.
//!
//! The system clipboard only gets a timestamp such as `01:26:101 (1,2,3) - `, where
//! the numbers are combo numbers. It cannot describe sliders or hitsounds, so the
//! complete objects are kept in [`Copied`].

use super::Editor;
use crate::beatmap::colours::Combo;
use crate::beatmap::{HitObject, ObjectId, timing};

/// Formats a time the way stable shows it: `mm:ss:mmm`.
pub fn timestamp(time: f64) -> String {
    let ms = time.max(0.0).floor() as u64;
    format!("{:02}:{:02}:{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// Objects copied from any difficulty.
#[derive(Clone, Debug, Default)]
pub struct Copied {
    /// What was put on the system clipboard with them.
    pub text: String,
    /// In time order. Empty if only a time was copied.
    pub objects: Vec<HitObject>,
}

/// A position in a map, as shared in modding posts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timestamp {
    pub time: i32,
    pub combo_numbers: Vec<u32>,
}

impl Timestamp {
    /// Reads `mm:ss:mmm`, optionally followed by `(1,2,3)`. Text after it is ignored.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix("osu://edit/").unwrap_or(text).replace("%20", " ");
        let time_end = text.find(|c: char| !c.is_ascii_digit() && c != ':').unwrap_or(text.len());
        let (time, rest) = text.split_at(time_end);
        let mut parts = time.split(':');
        let mut field = |digits: std::ops::RangeInclusive<usize>| {
            parts.next().filter(|p| digits.contains(&p.len()))?.parse::<i32>().ok()
        };
        let (minutes, seconds, ms) = (field(1..=4)?, field(2..=2)?, field(3..=3)?);
        if parts.next().is_some() || seconds >= 60 {
            return None;
        }
        let list = rest.trim_start().strip_prefix('(').and_then(|r| r.split_once(')'));
        // Lists in another form, such as osu!mania's, still give a usable time.
        let numbers = list.and_then(|(l, _)| l.split(',').map(|n| n.trim().parse().ok()).collect());
        let time = (minutes * 60 + seconds) * 1000 + ms;
        Some(Self { time, combo_numbers: numbers.unwrap_or_default() })
    }
}

/// Spinners show no number. Stable counts them as the only object of their combo.
fn label(combo: Combo) -> u32 {
    combo.number.max(1)
}

impl Editor {
    /// Copies the selection, or only the current time if nothing is selected.
    pub fn copy(&self) -> Copied {
        let selected = || self.objects().filter(|(o, _)| self.selection.contains(&o.id));
        let objects: Vec<HitObject> = selected().map(|(o, _)| o.clone()).collect();
        let text = match objects.first() {
            Some(first) => {
                let numbers: Vec<String> = selected().map(|(_, d)| label(d.combo).to_string()).collect();
                format!("{} ({}) - ", timestamp(f64::from(first.time)), numbers.join(","))
            }
            None => format!("{} - ", timestamp(self.time)),
        };
        Copied { text, objects }
    }

    /// Adds copies of `objects` with the first one at `time`, and selects them. As in stable,
    /// they replace objects that start at the same times.
    /// Distances in time stay the same to the millisecond.
    pub fn paste(&mut self, objects: &[HitObject], time: i32) -> bool {
        let Some(first) = objects.iter().map(|o| o.time).min() else { return false };
        let new: Vec<HitObject> = objects
            .iter()
            .map(|o| {
                let mut o = o.clone();
                o.id = self.map.new_id();
                o.shift_time(time.saturating_sub(first));
                o
            })
            .collect();
        let ids: Vec<ObjectId> = new.iter().map(|o| o.id).collect();
        self.insert_replacing(new);
        self.selection = ids.into_iter().collect();
        true
    }

    /// Pastes the selection one measure and one tick after its last object ends, and
    /// goes there. The extra tick is what stable was seen to do.
    pub fn clone_selection(&mut self) -> bool {
        let objects = self.copy().objects;
        let ends = self.objects().filter(|(o, _)| self.selection.contains(&o.id)).map(|(_, d)| d.end_time);
        let Some(end) = ends.reduce(f64::max) else { return false };
        let points = &self.map.timing_points;
        let measure =
            timing::grid_at(points, end).map_or(2000.0, |g| g.beat_length * f64::from(g.meter.max(1)));
        let time = timing::to_object_time(timing::step(points, end + measure, self.divisor, 1));
        self.paste(&objects, time);
        self.seek(f64::from(time));
        true
    }

    /// Seeks to a timestamp and selects its objects. Returns how many were found.
    pub fn go_to(&mut self, to: &Timestamp) -> usize {
        self.seek(f64::from(to.time));
        let mut following = self.objects().skip_while(|(o, _)| o.time < to.time);
        let found: Vec<ObjectId> = to
            .combo_numbers
            .iter()
            .map_while(|&n| following.find(|(_, d)| label(d.combo) == n))
            .map(|(o, _)| o.id)
            .collect();
        drop(following);
        let count = found.len();
        self.selection = found.into_iter().collect();
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_times() {
        assert_eq!(timestamp(86_101.0), "01:26:101");
        assert_eq!(timestamp(-5.0), "00:00:000");
        assert_eq!(timestamp(6_000_000.9), "100:00:000");
    }

    #[test]
    fn reads_timestamps() {
        let ok = |text: &str, time, numbers: &[u32]| {
            let expected = Timestamp { time, combo_numbers: numbers.to_vec() };
            assert_eq!(Timestamp::parse(text), Some(expected), "{text}");
        };
        ok("01:26:101 (1,2,3) - ", 86_101, &[1, 2, 3]);
        ok("01:20:000", 80_000, &[]);
        ok("  100:00:034 - too loud (1)\nmore", 6_000_034, &[]);
        ok("osu://edit/00:12:034%20(5,6)", 12_034, &[5, 6]);
        ok("01:00:000 (60000|0,60000|3)", 60_000, &[]);
        for text in ["", "hello", "1:2:3", "01:60:000", "01:26", "01:26:101:5", "99999999999:00:000", "é(1)"]
        {
            assert_eq!(Timestamp::parse(text), None, "{text}");
        }
    }
}
