//! Copying and pasting objects, and the timestamps shared with other programs.
//!
//! The system clipboard only gets a timestamp such as `01:26:101 (1,2,3) - `, where
//! the numbers are combo numbers. It cannot describe sliders or hitsounds, so the
//! complete objects are kept in [`Copied`].

use super::Editor;
use crate::beatmap::colours::Combo;
use crate::beatmap::{HitObject, Kind, ObjectId, TimingPoint, timing};
use std::path::PathBuf;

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
    /// The difficulty that they are from.
    path: PathBuf,
    /// Its red lines.
    beats: Beats,
    /// How many pixels a slider travels in a beat, for each object.
    velocities: Vec<f64>,
}

/// Red lines with the number of beats before each of them.
#[derive(Clone, Debug, Default)]
struct Beats(Vec<(TimingPoint, f64)>);

impl Beats {
    fn new(points: &[TimingPoint]) -> Self {
        let mut lines: Vec<(TimingPoint, f64)> = vec![];
        for p in points.iter().filter(|p| p.is_usable_red()) {
            let beat = lines.last().map_or(0.0, |(before, beat)| {
                let length = before.beat_length.max(1.0);
                beat + on_tick((p.time - before.time) / length, length)
            });
            lines.push((p.clone(), beat));
        }
        Self(lines)
    }

    fn is_same(&self, o: &Self) -> bool {
        // Their volume and sounds do not matter.
        let same = |a: &TimingPoint, b: &TimingPoint| a.time == b.time && a.beat_length == b.beat_length;
        self.0.len() == o.0.len() && self.0.iter().zip(&o.0).all(|(a, b)| same(&a.0, &b.0))
    }

    /// The beat of an object, counted from the first red line.
    fn at(&self, time: f64) -> f64 {
        // Objects are cut to whole milliseconds, so they can be just before their line.
        let after = self.0.partition_point(|(p, _)| p.time <= time + 1.0);
        let Some((p, beat)) = self.0.get(after.saturating_sub(1)) else { return 0.0 };
        let length = p.beat_length.max(1.0);
        beat + on_tick((time - p.time) / length, length)
    }

    fn time(&self, beat: f64) -> f64 {
        let after = self.0.partition_point(|(_, start)| *start <= beat + 1e-6);
        let Some((p, start)) = self.0.get(after.saturating_sub(1)) else { return 0.0 };
        p.time + (beat - start) * p.beat_length.max(1.0)
    }
}

/// Moves a number of beats to the tick that it was cut or rounded from, if there is one.
fn on_tick(beats: f64, beat_length: f64) -> f64 {
    let ticks = super::DIVISORS.iter().map(|&d| (beats * f64::from(d)).round() / f64::from(d));
    // Up to 1 ms is lost by cutting, and some programs round instead.
    let near = |t: &f64| (-0.6..=1.1).contains(&((t - beats) * beat_length));
    let distance = |t: &f64| (t - beats).abs();
    ticks.filter(near).min_by(|a, b| distance(a).total_cmp(&distance(b))).unwrap_or(beats)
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
        let points = &self.map.timing_points;
        let velocity = |o: &HitObject| {
            timing::pixels_per_beat(points, f64::from(o.time), self.difficulty.slider_multiplier)
        };
        let velocities = objects.iter().map(velocity).collect();
        Copied { text, objects, path: self.path.clone(), beats: Beats::new(points), velocities }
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

    /// Pastes with the first object at `time`. Within a map and between maps with the same
    /// red lines this keeps the milliseconds, and between others the beats. Returns how many
    /// sliders then last another number of beats, because the slider velocity differs, or
    /// `None` if nothing was copied.
    pub fn paste_copied(&mut self, copied: &Copied, time: i32) -> Option<usize> {
        let first = copied.objects.first()?.time;
        let beats = Beats::new(&self.map.timing_points);
        let is_same = copied.path == self.path || copied.beats.is_same(&beats);
        if is_same || beats.0.is_empty() || copied.beats.0.is_empty() {
            self.paste(&copied.objects, time);
            return Some(0);
        }
        let from = copied.beats.at(f64::from(first));
        let to = beats.at(f64::from(time));
        let new_time = |old: i32| {
            if old == first {
                return time;
            }
            timing::to_object_time(beats.time(to + copied.beats.at(f64::from(old)) - from))
        };
        let mut objects = copied.objects.clone();
        for o in &mut objects {
            o.shift_time(new_time(o.time).saturating_sub(o.time));
        }
        for (o, old) in objects.iter_mut().zip(&copied.objects) {
            if let (Kind::Spinner { end }, Kind::Spinner { end: old }) = (&mut o.kind, &old.kind) {
                *end = new_time(*old).max(o.time + 1);
            }
        }
        let points = &self.map.timing_points;
        let multiplier = self.difficulty.slider_multiplier;
        let differs = |(o, old): &(&HitObject, &f64)| {
            let new = timing::pixels_per_beat(points, f64::from(o.time), multiplier);
            o.is_slider() && (new / *old - 1.0).abs() > 0.001
        };
        let count = objects.iter().zip(&copied.velocities).filter(differs).count();
        self.paste(&objects, time);
        Some(count)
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

    fn editor(name: &str, multiplier: f64, points: &str, objects: &str) -> Editor {
        let map = format!(
            "osu file format v14\n[Difficulty]\nSliderMultiplier:{multiplier}\n[TimingPoints]\n{points}\n\
             [HitObjects]\n{objects}"
        );
        Editor::new(crate::beatmap::Beatmap::parse(map.as_bytes()).unwrap(), name.into())
    }

    #[test]
    fn pasting_into_another_map_keeps_the_beats() {
        // 200 BPM with 1/4 and 1/3, where 1/3 of 300 ms is 100 and 1/4 is 75.
        let objects = "1,1,1001,1,0\n1,1,1076,1,0\n1,1,1101,1,0\n1,1,1301,2,0,L|51:1,1,50\n\
                       1,1,1601,12,0,2201\n";
        let mut from = editor("a", 1.0, "1001,300,4,2,1,60,1,0", objects);
        from.select_all();
        let copied = from.copy();
        // 180 BPM, with ticks that are no whole milliseconds.
        let mut to = editor("b", 1.0, "500,333.333333333333,4,2,1,60,1,0", "");
        assert_eq!(to.paste_copied(&copied, 500), Some(0));
        let lines: Vec<String> = to.map.objects.iter().map(HitObject::to_line).collect();
        let times = |e: &Editor| e.map.objects.iter().map(|o| o.time).collect::<Vec<_>>();
        assert_eq!(times(&to), [500, 583, 611, 833, 1166]);
        assert!(lines[3].ends_with("L|51:1,1,50"), "sliders keep their length: {}", lines[3]);
        assert!(lines[4].contains(",1833"), "{}", lines[4]);
        // Pasting at a time that was cut goes on from the exact tick.
        to.undo();
        to.paste_copied(&copied, 833);
        assert_eq!(times(&to), [833, 916, 944, 1166, 1500]);
        // And back again.
        to.select_all();
        let mut back = editor("c", 1.0, "1001,300,4,2,1,60,1,0", "");
        back.paste_copied(&to.copy(), 1001);
        assert_eq!(times(&back), times(&from));

        // With the same lines, or in the same map, milliseconds count.
        let odd = "1,1,1001,1,0\n1,1,1050,1,0\n";
        let mut from = editor("a", 1.0, "1001,300,4,2,1,60,1,0", odd);
        from.select_all();
        let copied = from.copy();
        let mut same = editor("d", 2.0, "1001,300,4,2,1,60,1,0\n1001,-50,4,2,1,60,0,0", "");
        same.paste_copied(&copied, 2001);
        assert_eq!(times(&same), [2001, 2050]);
        assert_eq!(same.paste_copied(&Copied::default(), 0), None);
    }

    #[test]
    fn beats_go_on_over_several_red_lines() {
        // The BPM doubles after 4 beats, and the second line is a little early.
        let from = "0,400,4,2,1,60,1,0\n1599,200,4,2,1,60,1,0";
        let mut from = editor("a", 1.0, from, "1,1,1200,1,0\n1,1,1599,1,0\n1,1,1799,1,0\n1,1,1849,1,0\n");
        from.select_all();
        let mut to = editor("b", 1.0, "0,1000,4,2,1,60,1,0\n2000,500,4,2,1,60,1,0", "");
        to.paste_copied(&from.copy(), 1000);
        let times: Vec<i32> = to.map.objects.iter().map(|o| o.time).collect();
        assert_eq!(times, [1000, 2000, 2500, 2625]);
    }

    #[test]
    fn tells_how_many_sliders_do_not_fit() {
        let slider = "1,1,0,2,0,L|51:1,1,50\n1,1,400,1,0\n";
        let mut from = editor("a", 1.0, "0,400,4,2,1,60,1,0", slider);
        from.select_all();
        let copied = from.copy();
        let other = |multiplier, points: &str| editor("b", multiplier, points, "").paste_copied(&copied, 0);
        assert_eq!(other(2.0, "0,300,4,2,1,60,1,0"), Some(1));
        assert_eq!(other(2.0, "0,300,4,2,1,60,1,0\n0,-200,4,2,1,60,0,0"), Some(0));
    }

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
