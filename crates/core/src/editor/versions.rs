//! Comparing two states of a map, and going back to an older one.

use super::undo::{Edit, SectionEdit, TimingEdit};
use super::{Edges, Editor};
use crate::beatmap::{Beatmap, HitObject, Kind, TimingPoint};
use std::collections::BTreeMap;

/// What differs between two states of a map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Circles, sliders and spinners.
    pub added: [usize; 3],
    pub removed: [usize; 3],
    /// To another place, time or both.
    pub moved: usize,
    /// In another way than their place, such as their hitsounds or shape.
    pub changed: usize,
    pub lines: usize,
    pub settings: usize,
}

const NAMES: [&str; 3] = ["circle", "slider", "spinner"];

fn kind(o: &HitObject) -> usize {
    match o.kind {
        Kind::Circle => 0,
        Kind::Slider(_) => 1,
        Kind::Spinner { .. } | Kind::Hold { .. } => 2,
    }
}

/// Whether two objects are the same apart from their place and time.
fn is_moved(a: &HitObject, b: &HitObject) -> bool {
    let mut a = a.clone();
    a.translate(b.pos.x - a.pos.x, b.pos.y - a.pos.y);
    a.shift_time(b.time - a.time);
    a.same_data(b)
}

/// Takes the pairs out of both lists that `same` accepts and that have the same key. The
/// lists are in time order, and the first ones that fit belong together.
fn pair<K: Ord>(
    old: &mut Vec<&HitObject>,
    new: &mut Vec<&HitObject>,
    key: impl Fn(&HitObject) -> K,
    same: impl Fn(&HitObject, &HitObject) -> bool,
) -> usize {
    let mut waiting: BTreeMap<K, Vec<usize>> = BTreeMap::new();
    old.iter().enumerate().for_each(|(i, o)| waiting.entry(key(o)).or_default().push(i));
    let mut taken = vec![false; old.len()];
    let before = new.len();
    new.retain(|n| {
        let Some(candidates) = waiting.get_mut(&key(n)) else { return true };
        // Looking at a few is enough. All circles can have the same key.
        let Some(at) = candidates.iter().take(50).position(|&i| same(old[i], n)) else { return true };
        taken[candidates.remove(at)] = true;
        false
    });
    let mut taken = taken.into_iter();
    old.retain(|_| !taken.next().unwrap_or(false));
    before - new.len()
}

impl Changes {
    pub fn between(old: &Beatmap, new: &Beatmap) -> Self {
        let mut changes = Self::default();
        let (mut a, mut b): (Vec<_>, Vec<_>) = (old.objects.iter().collect(), new.objects.iter().collect());
        pair(&mut a, &mut b, |o| o.time, HitObject::same_data);
        changes.moved += pair(&mut a, &mut b, |o| (o.time, kind(o)), is_moved);
        changes.changed += pair(&mut a, &mut b, |o| (o.time, kind(o)), |_, _| true);
        // In another order, only the time changed.
        changes.moved += pair(&mut a, &mut b, |o| (kind(o), o.pos.x, o.pos.y), is_moved);
        a.iter().for_each(|o| changes.removed[kind(o)] += 1);
        b.iter().for_each(|o| changes.added[kind(o)] += 1);

        let lines = |map: &Beatmap| map.timing_points.iter().map(TimingPoint::to_line).collect::<Vec<_>>();
        changes.lines = different(&lines(old), &lines(new));
        // Saving always writes the first one, and the others are no part of the map.
        let is_setting = |l: &&String| {
            let key = l.split(':').next().unwrap_or("").trim();
            !l.trim().is_empty() && !["BeatDivisor", "GridSize", "TimelineZoom"].contains(&key)
        };
        let settings = |map: &Beatmap| {
            let all =
                map.sections.iter().flat_map(|s| s.lines.iter().filter(is_setting).map(|l| (s.name(), l)));
            all.map(|(section, line)| format!("{section} {}", line.trim())).collect::<Vec<_>>()
        };
        changes.settings = different(&settings(old), &settings(new));
        changes
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// For example `3 objects moved, 1 slider added`.
    pub fn summary(&self) -> String {
        let count = |n: usize, name: &str| format!("{n} {name}{}", if n == 1 { "" } else { "s" });
        let mut parts = vec![];
        for (n, what) in [(self.moved, "moved"), (self.changed, "changed")] {
            if n > 0 {
                parts.push(format!("{} {what}", count(n, "object")));
            }
        }
        for (list, what) in [(&self.added, "added"), (&self.removed, "removed")] {
            for (&n, name) in list.iter().zip(NAMES).filter(|(n, _)| **n > 0) {
                parts.push(format!("{} {what}", count(n, name)));
            }
        }
        for (n, name) in [(self.lines, "timing line"), (self.settings, "setting")] {
            if n > 0 {
                parts.push(format!("{} changed", count(n, name)));
            }
        }
        if parts.is_empty() { "No changes".into() } else { parts.join(", ") }
    }
}

/// How many lines differ, whatever their order. A changed line counts once.
fn different(old: &[String], new: &[String]) -> usize {
    let mut counts: BTreeMap<&str, i64> = BTreeMap::new();
    old.iter().for_each(|l| *counts.entry(l).or_default() -= 1);
    new.iter().for_each(|l| *counts.entry(l).or_default() += 1);
    let sum = |sign: i64| counts.values().map(|c| (c * sign).max(0)).sum::<i64>();
    sum(1).max(sum(-1)) as usize
}

impl Editor {
    /// Makes the map the same as another state of it, as one undo step. Returns whether
    /// anything changed. The file format stays as it is.
    pub fn restore(&mut self, to: &Beatmap) -> bool {
        // Objects at one time are replaced together, so that their order is right.
        let mut times: BTreeMap<i32, [Vec<&HitObject>; 2]> = BTreeMap::new();
        self.map.objects.iter().for_each(|o| times.entry(o.time).or_default()[0].push(o));
        to.objects.iter().for_each(|o| times.entry(o.time).or_default()[1].push(o));
        times.retain(|_, [old, new]| {
            old.len() != new.len() || old.iter().zip(new.iter()).any(|(a, b)| !a.same_data(b))
        });
        let mut new: Vec<HitObject> =
            times.values().flat_map(|[_, new]| new.iter().copied().cloned()).collect();
        let is_replaced = |(_, o): &(usize, &HitObject)| times.contains_key(&o.time);
        let removed = self.map.objects.iter().enumerate().filter(is_replaced);
        let removed: Vec<_> = removed.map(|(i, o)| (i, o.clone())).collect();
        for o in &mut new {
            o.id = self.map.new_id();
        }

        // Lines that stay keep their ids, so that only the rest is stored.
        let old_lines = &self.map.timing_points;
        let shared = old_lines.iter().zip(&to.timing_points).take_while(|(a, b)| a.same_data(b)).count();
        let (old_rest, new_rest) = (&old_lines[shared..], &to.timing_points[shared..]);
        let end =
            old_rest.iter().rev().zip(new_rest.iter().rev()).take_while(|(a, b)| a.same_data(b)).count();
        let (kept, tail) = (old_lines[..shared].to_vec(), old_rest[old_rest.len() - end..].to_vec());
        let mut points = kept;
        for p in &new_rest[..new_rest.len() - end] {
            let mut p = p.clone();
            p.id = self.map.new_id().0;
            points.push(p);
        }
        points.extend(tail);
        let timing = TimingEdit::between(&self.map.timing_points, &points);

        let mut names: Vec<&str> = self.map.sections.iter().chain(&to.sections).map(|s| s.name()).collect();
        names.sort_unstable();
        names.dedup();
        let settings = SectionEdit::between(&self.map, to, &names);
        if removed.is_empty() && new.is_empty() && timing.is_none() && settings.is_empty() {
            return false;
        }
        // The breaks are part of what is restored.
        self.commit_as_is(Edit { removed, timing, settings, ..Edit::default() }, new);
        self.edges = None::<(_, Edges)>;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "osu file format v14\n\n[General]\nMode: 0\n\n[Metadata]\nVersion:Hard\n\n\
        [Events]\n2,1400,8000\n\n[TimingPoints]\n0,400,4,2,1,60,1,0\n800,-50,4,2,1,60,0,0\n\n[HitObjects]\n\
        1,1,800,5,0,0:0:0:0:\n2,2,1200,1,0,0:0:0:0:\n3,3,1200,1,0,0:0:0:0:\n9,9,9000,2,0,L|99:9,1,90\n";

    fn parse(text: &str) -> Beatmap {
        Beatmap::parse(text.as_bytes()).unwrap()
    }

    #[test]
    fn describes_changes() {
        let check = |from: &str, to: &str, expected: &str| {
            assert!(MAP.contains(from));
            let changed = MAP.replacen(from, to, 1);
            assert_eq!(Changes::between(&parse(MAP), &parse(&changed)).summary(), expected);
        };
        check("", "", "No changes");
        check("1,1,800", "50,1,800", "1 object moved");
        check("1,1,800", "1,1,700", "1 object moved");
        check("9,9,9000,2,0,L|99:9", "10,10,9000,2,0,L|100:10", "1 object moved");
        check("1,1,800,5,0", "1,1,800,5,2", "1 object changed");
        check("L|99:9,1,90", "L|99:9,2,90", "1 object changed");
        check("1,1,800,5,0,0:0:0:0:\n", "", "1 circle removed");
        check(
            "[HitObjects]\n",
            "[HitObjects]\n5,5,1,1,0\n5,5,9,2,0,L|9:9,1,9\n",
            "1 circle added, 1 slider added",
        );
        check("800,-50", "800,-75", "1 timing line changed");
        check("Hard", "Insane", "1 setting changed");
        check("0,400,4", "0,300,4", "1 timing line changed");
    }

    #[test]
    fn restores_a_version_in_one_step() {
        let other = MAP
            .replace("3,3,1200", "4,4,1200")
            .replace("9,9,9000", "9,9,5000")
            .replace("0,400,4", "0,300,4")
            .replace("Hard\n", "Insane\nTags:x\n")
            .replace("1,1,800,5,0,0:0:0:0:\n", "");
        for (from, to) in [(MAP, other.as_str()), (&other, MAP)] {
            let mut e = Editor::new(parse(from), "unused".into());
            assert!(!e.restore(&parse(from)) && !e.is_dirty());
            assert!(e.restore(&parse(to)));
            assert_eq!(e.map().serialize(), to, "also a break that an object is in");
            assert!(e.undo());
            assert_eq!(e.map().serialize(), from);
            assert!(!e.is_dirty() && e.redo());
            assert_eq!(e.map().serialize(), to);
            // Ids stay unique.
            let mut ids: Vec<u32> = e.map().objects.iter().map(|o| o.id.0).collect();
            ids.extend(e.map().timing_points.iter().map(|p| p.id));
            let count = ids.len();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), count);
        }
    }
}
