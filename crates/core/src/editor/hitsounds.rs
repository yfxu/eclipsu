//! Changing hitsounds of whole objects and of single slider edges.

use super::{Editor, SampleSet};
use crate::beatmap::path::Vec2;
use crate::beatmap::{HitObject, Slider};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Addition {
    Whistle,
    Finish,
    Clap,
}

impl Addition {
    /// The flag used in `.osu` files.
    pub(super) const fn flag(self) -> i32 {
        match self {
            Self::Whistle => 2,
            Self::Finish => 4,
            Self::Clap => 8,
        }
    }
}

/// Selected edges of a slider. Edges are numbered from 0, the head. Then come the
/// repeats and the end, so even ones are at the head and odd ones at the tail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edges {
    One(usize),
    /// All edges at the head, for sliders that return there.
    AtHead,
    AtTail,
}

impl Edges {
    pub fn contains(self, edge: usize) -> bool {
        match self {
            Self::One(one) => one == edge,
            Self::AtHead => edge.is_multiple_of(2),
            Self::AtTail => !edge.is_multiple_of(2),
        }
    }
}

/// Which sounds a sample set applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Normal,
    Additions,
}

/// The hitsound of an object, or of one edge of a slider, as stored in the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hitsound {
    pub sounds: i32,
    /// 0 is automatic.
    pub normal_set: i32,
    pub addition_set: i32,
}

impl Hitsound {
    pub fn has(&self, addition: Addition) -> bool {
        self.sounds & addition.flag() != 0
    }

    fn set_addition(&mut self, addition: Addition, on: bool) {
        if on {
            self.sounds |= addition.flag();
        } else {
            self.sounds &= !addition.flag();
        }
    }

    pub fn sample_set(&self, part: Part) -> i32 {
        match part {
            Part::Normal => self.normal_set,
            Part::Additions => self.addition_set,
        }
    }

    fn set_sample_set(&mut self, part: Part, set: Option<SampleSet>) {
        let number = set.map_or(0, SampleSet::number);
        match part {
            Part::Normal => self.normal_set = number,
            Part::Additions => self.addition_set = number,
        }
    }
}

/// The hitsound of an object as a whole. For sliders this is the body.
pub(super) fn of_object(o: &HitObject) -> Hitsound {
    let (normal_set, addition_set) = o.sample.as_ref().map_or((0, 0), |s| (s.normal_set, s.addition_set));
    Hitsound { sounds: o.hitsound, normal_set, addition_set }
}

/// The hitsound of an edge. Edges that the file leaves out sound like the object.
pub(super) fn of_edge(s: &Slider, edge: usize, object: Hitsound) -> Hitsound {
    let sounds = s.edge_sounds.get(edge).copied().unwrap_or(object.sounds);
    let sets = s.edge_sets.get(edge).copied();
    let (normal_set, addition_set) = sets.unwrap_or((object.normal_set, object.addition_set));
    Hitsound { sounds, normal_set, addition_set }
}

pub(super) fn edge_count(s: &Slider) -> usize {
    s.slides.max(1) as usize + 1
}

/// Changes the hitsound of an object with all its edges, or of only some edges.
pub(super) fn change(o: &mut HitObject, only: Option<Edges>, change: impl Fn(&mut Hitsound)) {
    let object = of_object(o);
    if let Some(s) = o.slider_mut() {
        // Written out for every edge, because the object's own hitsound may change.
        for i in 0..edge_count(s) {
            let mut h = of_edge(s, i, object);
            if only.is_none_or(|e| e.contains(i)) {
                change(&mut h);
            }
            put(&mut s.edge_sounds, i, h.sounds);
            put(&mut s.edge_sets, i, (h.normal_set, h.addition_set));
        }
    }
    // The file has no place for edge sets without this field.
    let sample = o.sample.get_or_insert_default();
    if only.is_none() {
        let mut h = object;
        change(&mut h);
        o.hitsound = h.sounds;
        (sample.normal_set, sample.addition_set) = (h.normal_set, h.addition_set);
    }
}

fn put<T>(list: &mut Vec<T>, i: usize, value: T) {
    match list.get_mut(i) {
        Some(old) => *old = value,
        None => list.push(value),
    }
}

impl Editor {
    /// The selected edges of the selected slider, or `None` if all of it is selected.
    pub fn selected_edges(&self) -> Option<Edges> {
        let (id, selected) = self.edges.filter(|_| self.selection.len() == 1)?;
        let slider = self.map.objects[self.map.index_of(id)?].slider()?;
        // Repeats may have been removed since.
        let exists = (0..edge_count(slider)).any(|e| selected.contains(e));
        (exists && self.selection.contains(&id)).then_some(selected)
    }

    /// Selects edges of the only selected slider, or the whole slider again.
    pub fn select_edges(&mut self, edges: Option<Edges>) {
        let id = self.selection.first().copied().filter(|_| self.selection.len() == 1);
        self.edges = id.zip(edges);
    }

    /// The edges of the active slider that are at a playfield position.
    pub fn edges_at(&self, at: Vec2) -> Option<Edges> {
        let (o, d) = self.active_slider()?;
        let at = at - Vec2::new(d.stack_offset, d.stack_offset);
        let to_head = at.distance(Vec2::from(o.pos));
        let to_tail = at.distance(d.path.as_ref()?.end());
        if to_head.min(to_tail) > self.difficulty.radius() {
            return None;
        }
        let edges = if to_tail < to_head { Edges::AtTail } else { Edges::AtHead };
        // The same value as from the timeline, if there is only one edge.
        let mut there = (0..edge_count(o.slider()?)).filter(|&e| edges.contains(e));
        match (there.next(), there.next()) {
            (Some(one), None) => Some(Edges::One(one)),
            _ => Some(edges),
        }
    }

    /// The hitsounds that a change now would affect: those of the selection, or those
    /// of the next object if nothing is selected.
    pub fn current_hitsounds(&self) -> Vec<Hitsound> {
        if self.selection.is_empty() {
            return vec![self.next_hitsound];
        }
        let selected = self.selected_edges();
        let mut out = vec![];
        for o in self.selected_objects() {
            let object = of_object(o);
            // Bodies are left out: in most maps they differ from the edges.
            match o.slider() {
                Some(s) => out.extend(
                    (0..edge_count(s))
                        .filter(|&i| selected.is_none_or(|e| e.contains(i)))
                        .map(|i| of_edge(s, i, object)),
                ),
                None => out.push(object),
            }
        }
        out
    }

    /// Removes the addition if everything selected has it, and adds it otherwise.
    pub fn toggle_addition(&mut self, addition: Addition) -> bool {
        let on = self.current_hitsounds().iter().any(|h| !h.has(addition));
        self.change_hitsounds(|h| h.set_addition(addition, on))
    }

    /// Sets the sample set. `None` is automatic.
    pub fn set_sample_set(&mut self, part: Part, set: Option<SampleSet>) -> bool {
        self.change_hitsounds(|h| h.set_sample_set(part, set))
    }

    fn change_hitsounds(&mut self, by: impl Fn(&mut Hitsound)) -> bool {
        if self.selection.is_empty() {
            by(&mut self.next_hitsound);
            return true;
        }
        let edges = self.selected_edges();
        self.edit_selection(|o| {
            // An object that already sounds like this keeps its line in the file.
            let mut changed = o.clone();
            change(&mut changed, edges, &by);
            if sounds_of(&changed) != sounds_of(o) {
                *o = changed;
            }
        })
    }
}

fn sounds_of(o: &HitObject) -> Vec<Hitsound> {
    let object = of_object(o);
    let on_edges =
        o.slider().into_iter().flat_map(|s| (0..edge_count(s)).map(move |i| of_edge(s, i, object)));
    std::iter::once(object).chain(on_edges).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::{Beatmap, Point};

    fn editor(objects: &str) -> Editor {
        let map = format!(
            "osu file format v14\n[Difficulty]\nSliderMultiplier:1\n[TimingPoints]\n0,400,4,2,1,60,1,0\n\
             [HitObjects]\n{objects}\n"
        );
        Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), "x".into())
    }

    fn lines(e: &Editor) -> Vec<String> {
        e.map().objects.iter().map(HitObject::to_line).collect()
    }

    #[test]
    fn additions_are_added_until_everything_has_them() {
        let start = "1,1,0,1,2,0:0:0:0:\n1,1,500,1,8,0:0:3:40:a.wav\n256,192,900,12,0,1500,0:0:0:0:";
        let mut e = editor(start);
        e.select_all();
        assert!(e.toggle_addition(Addition::Whistle));
        assert_eq!(
            lines(&e),
            ["1,1,0,1,2,0:0:0:0:", "1,1,500,1,10,0:0:3:40:a.wav", "256,192,900,12,2,1500,0:0:0:0:"]
        );
        e.toggle_addition(Addition::Whistle);
        assert_eq!(lines(&e)[0], "1,1,0,1,0,0:0:0:0:");
        e.undo();
        e.undo();
        assert_eq!(lines(&e).join("\n"), start);
    }

    #[test]
    fn whole_sliders_change_with_all_edges() {
        let mut e = editor("0,0,1000,2,0,L|100:0,2,100");
        e.select_all();
        e.toggle_addition(Addition::Clap);
        assert_eq!(lines(&e), ["0,0,1000,2,8,L|100:0,2,100,8|8|8,0:0|0:0|0:0,0:0:0:0:"]);
        e.set_sample_set(Part::Normal, Some(SampleSet::Drum));
        e.set_sample_set(Part::Additions, Some(SampleSet::Soft));
        assert_eq!(lines(&e), ["0,0,1000,2,8,L|100:0,2,100,8|8|8,3:2|3:2|3:2,3:2:0:0:"]);
        e.set_sample_set(Part::Normal, None);
        assert_eq!(lines(&e), ["0,0,1000,2,8,L|100:0,2,100,8|8|8,0:2|0:2|0:2,0:2:0:0:"]);
    }

    #[test]
    fn one_edge_changes_alone() {
        // Without a list, all edges have the whistle, and the others have to keep it.
        let mut e = editor("0,0,1000,2,2,L|100:0,2,100");
        e.select_all();
        e.select_edges(Some(Edges::One(1)));
        assert_eq!(e.selected_edges(), Some(Edges::One(1)));
        e.toggle_addition(Addition::Whistle);
        e.toggle_addition(Addition::Finish);
        e.set_sample_set(Part::Additions, Some(SampleSet::Drum));
        assert_eq!(lines(&e), ["0,0,1000,2,2,L|100:0,2,100,2|4|2,0:0|0:3|0:0,0:0:0:0:"]);
        assert_eq!(e.current_hitsounds(), [Hitsound { sounds: 4, normal_set: 0, addition_set: 3 }]);
        e.select_all();
        assert_eq!(e.selected_edges(), None, "selecting again selects the whole slider");
    }

    #[test]
    fn all_edges_in_one_place_change_together() {
        // Edges 0 and 2 are at the head, 1 and 3 at the tail.
        let mut e = editor("0,0,1000,2,0,L|200:0,3,200");
        e.select_all();
        let at = |e: &Editor, x| e.edges_at(Vec2::new(x, 3.0));
        assert_eq!(
            [at(&e, 0.0), at(&e, 200.0), at(&e, 100.0)],
            [Some(Edges::AtHead), Some(Edges::AtTail), None]
        );
        e.select_edges(Some(Edges::AtTail));
        e.toggle_addition(Addition::Clap);
        e.select_edges(Some(Edges::AtHead));
        e.set_sample_set(Part::Normal, Some(SampleSet::Drum));
        assert_eq!(lines(&e), ["0,0,1000,2,0,L|200:0,3,200,0|8|0|8,3:0|0:0|3:0|0:0,0:0:0:0:"]);
        assert_eq!(e.current_hitsounds().len(), 2);
        // One of them already has it, so the other one gets it too.
        e.select_edges(Some(Edges::One(2)));
        e.toggle_addition(Addition::Whistle);
        e.select_edges(Some(Edges::AtHead));
        e.toggle_addition(Addition::Whistle);
        assert_eq!(lines(&e), ["0,0,1000,2,0,L|200:0,3,200,2|8|2|8,3:0|0:0|3:0|0:0,0:0:0:0:"]);
    }

    #[test]
    fn with_one_repeat_the_tail_is_a_single_edge() {
        let mut e = editor("0,0,1000,2,0,L|200:0,2,200");
        e.select_all();
        assert_eq!(e.edges_at(Vec2::new(0.0, 0.0)), Some(Edges::AtHead));
        assert_eq!(e.edges_at(Vec2::new(200.0, 0.0)), Some(Edges::One(1)));
    }

    #[test]
    fn the_body_does_not_decide_whether_an_addition_is_on() {
        let mut e = editor("0,0,1000,2,0,L|100:0,1,100,2|2,0:0|0:0,0:0:0:0:");
        e.select_all();
        e.toggle_addition(Addition::Whistle);
        assert_eq!(lines(&e), ["0,0,1000,2,0,L|100:0,1,100,0|0,0:0|0:0,0:0:0:0:"]);
    }

    #[test]
    fn unchanged_sounds_leave_the_file_alone() {
        let mut e = editor("0,0,1000,2,0,L|100:0,2,100\n5,5,2000,1,0");
        e.select_all();
        assert!(!e.set_sample_set(Part::Normal, None));
        assert!(!e.is_dirty());
        // An edge that a slider does not have.
        e.select_only(e.map().objects[0].id);
        e.select_edges(Some(Edges::One(3)));
        assert_eq!(e.selected_edges(), None);
    }

    #[test]
    fn new_objects_get_the_chosen_hitsound() {
        let mut e = editor("");
        e.toggle_addition(Addition::Finish);
        e.set_sample_set(Part::Normal, Some(SampleSet::Soft));
        e.place_circle(Point::new(5, 5), false);
        e.seek(1000.0);
        e.place_slider(Point::new(0, 0), &[Point::new(100, 0)], 1000, false);
        assert_eq!(lines(&e), ["5,5,0,1,4,2:0:0:0:", "0,0,1000,2,4,L|100:0,1,100,4|4,2:0|2:0,2:0:0:0:"]);
        assert!(e.current_hitsounds()[0].has(Addition::Finish), "stays on for the next object");
    }
}
