//! Undo history. Each step stores only what it touched.

use crate::beatmap::{Beatmap, HitObject, Section, TimingPoint};
use std::collections::VecDeque;

const LIMIT: usize = 1000;

/// A change to the object list. Indices are ascending and refer to the list
/// before the change (`removed`) and after it (`inserted`), so undoing restores
/// the exact order, even among simultaneous objects.
#[derive(Clone, Debug, Default)]
pub struct Edit {
    pub removed: Vec<(usize, HitObject)>,
    pub inserted: Vec<(usize, HitObject)>,
    pub timing: Option<TimingEdit>,
    pub settings: Vec<SectionEdit>,
}

/// A change to a section with settings, before and after. `None` where the section does not
/// exist. Sections are found by name, because saving may add others.
#[derive(Clone, Debug)]
pub struct SectionEdit {
    name: String,
    before: Option<Section>,
    after: Option<Section>,
}

impl SectionEdit {
    /// The differences between the settings of two states of a map.
    pub fn between(before: &Beatmap, after: &Beatmap, names: &[&str]) -> Vec<Self> {
        let edit = |name: &&str| Self {
            name: name.to_string(),
            before: before.section(name).cloned(),
            after: after.section(name).cloned(),
        };
        let lines = |s: &Option<Section>| s.as_ref().map(|s| s.lines.clone());
        names.iter().map(edit).filter(|e| lines(&e.before) != lines(&e.after)).collect()
    }

    pub fn apply(&self, map: &mut Beatmap) {
        map.replace_section(&self.name, self.after.clone());
    }

    fn revert(&self, map: &mut Beatmap) {
        map.replace_section(&self.name, self.before.clone());
    }
}

/// A change to the timing points: those from `at` on were replaced.
#[derive(Clone, Debug)]
pub struct TimingEdit {
    at: usize,
    removed: Vec<TimingPoint>,
    inserted: Vec<TimingPoint>,
}

impl TimingEdit {
    /// Keeps only the part that differs, because maps can have thousands of points.
    pub fn between(old: &[TimingPoint], new: &[TimingPoint]) -> Option<Self> {
        let same = |(a, b): &(&TimingPoint, &TimingPoint)| a.id == b.id && a.same_data(b);
        let at = old.iter().zip(new).take_while(same).count();
        let (old, new) = (&old[at..], &new[at..]);
        let after = old.iter().rev().zip(new.iter().rev()).take_while(same).count();
        let (removed, inserted) = (old[..old.len() - after].to_vec(), new[..new.len() - after].to_vec());
        (!removed.is_empty() || !inserted.is_empty()).then_some(Self { at, removed, inserted })
    }

    pub fn apply(&self, points: &mut Vec<TimingPoint>) {
        points.splice(self.at..self.at + self.removed.len(), self.inserted.iter().cloned());
    }

    fn revert(&self, points: &mut Vec<TimingPoint>) {
        points.splice(self.at..self.at + self.inserted.len(), self.removed.iter().cloned());
    }
}

#[derive(Default)]
pub struct History {
    done: VecDeque<(u64, Edit)>,
    undone: Vec<(u64, Edit)>,
    last_id: u64,
    /// State before the oldest remembered edit.
    base: u64,
    saved: u64,
}

fn swap(objects: &mut Vec<HitObject>, out: &[(usize, HitObject)], back: &[(usize, HitObject)]) {
    for (i, _) in out.iter().rev() {
        objects.remove(*i);
    }
    for (i, o) in back {
        objects.insert(*i, o.clone());
    }
}

impl History {
    pub fn push(&mut self, edit: Edit) {
        self.last_id += 1;
        self.done.push_back((self.last_id, edit));
        self.undone.clear();
        if self.done.len() > LIMIT
            && let Some((id, _)) = self.done.pop_front()
        {
            self.base = id;
        }
    }

    /// The edit that undo or redo would run on.
    pub fn next(&self, redo: bool) -> Option<&Edit> {
        if redo { self.undone.last() } else { self.done.back() }.map(|(_, edit)| edit)
    }

    /// Reverts the latest edit and returns it.
    pub fn undo(&mut self, map: &mut Beatmap) -> Option<Edit> {
        let (id, edit) = self.done.pop_back()?;
        swap(&mut map.objects, &edit.inserted, &edit.removed);
        if let Some(timing) = &edit.timing {
            timing.revert(&mut map.timing_points);
        }
        // Backwards, because one edit can change a section twice.
        edit.settings.iter().rev().for_each(|s| s.revert(map));
        self.undone.push((id, edit.clone()));
        Some(edit)
    }

    pub fn redo(&mut self, map: &mut Beatmap) -> Option<Edit> {
        let (id, edit) = self.undone.pop()?;
        swap(&mut map.objects, &edit.removed, &edit.inserted);
        if let Some(timing) = &edit.timing {
            timing.apply(&mut map.timing_points);
        }
        edit.settings.iter().for_each(|s| s.apply(map));
        self.done.push_back((id, edit.clone()));
        Some(edit)
    }

    fn state(&self) -> u64 {
        self.done.back().map_or(self.base, |(id, _)| *id)
    }

    pub fn is_dirty(&self) -> bool {
        self.state() != self.saved
    }

    /// Makes the current state count as unsaved, whatever is undone.
    pub fn mark_unsaved(&mut self) {
        self.saved = u64::MAX;
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.state();
    }
}
