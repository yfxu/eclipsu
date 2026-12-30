//! Choosing the colours of combos, known as colour hax.
//!
//! The file only says how many colours a new combo skips. So as in stable, all combos after a
//! changed one shift along with it.

use super::Editor;
use crate::beatmap::ObjectId;
use crate::beatmap::colours::Rgb;
use std::collections::HashMap;

impl Editor {
    /// The colours that combos go through: those of the map, or else of the skin.
    pub fn combo_colours(&self) -> &[Rgb] {
        let use_skin = !self.has_own_colours && !self.skin_colours.is_empty();
        if use_skin { &self.skin_colours } else { &self.colours }
    }

    /// Whether the map itself has combo colours. Otherwise players see those of their skin.
    pub fn has_own_colours(&self) -> bool {
        self.has_own_colours
    }

    /// The colour that all selected objects share, as a place in [`Self::combo_colours`].
    pub fn selected_colour(&self) -> Option<usize> {
        let count = self.combo_colours().len();
        let objects = self.objects().filter(|(o, _)| self.selection.contains(&o.id) && !o.is_spinner());
        let mut colours = objects.map(|(_, d)| d.combo.colour as usize % count);
        let first = colours.next()?;
        colours.all(|c| c == first).then_some(first)
    }

    /// The colour of a new combo at the current time, if none is chosen.
    pub fn following_colour(&self) -> usize {
        (self.colour_before(self.placement_time()) + 1) % self.combo_colours().len()
    }

    /// Gives the combos of the selected objects a colour. Those after them shift.
    pub fn set_combo_colour(&mut self, colour: usize) -> bool {
        let count = self.combo_colours().len();
        // The first object of each combo, and whether one of the combo is selected.
        let mut combos: Vec<(ObjectId, u8, bool)> = vec![];
        for (o, d) in self.objects().filter(|(o, _)| !o.is_spinner()) {
            if d.combo.number == 1 {
                combos.push((o.id, o.colour_skip, false));
            }
            if let Some(combo) = combos.last_mut() {
                combo.2 |= self.selection.contains(&o.id);
            }
        }
        let mut skips = HashMap::new();
        let mut current = 0;
        for (id, skip, is_selected) in combos {
            let next = (current + 1 + usize::from(skip)) % count;
            current = if is_selected && next != colour % count {
                skips.insert(id, skip_between(current, colour, count));
                colour % count
            } else {
                next
            };
        }
        self.edit_where(
            |o| skips.contains_key(&o.id),
            // The first object and those after spinners start one without saying so.
            |o| (o.new_combo, o.colour_skip) = (true, skips[&o.id]),
        )
    }

    /// Takes the colour chosen for the next combo, as the number of colours to skip.
    pub(super) fn take_skip(&mut self, time: i32) -> u8 {
        let count = self.combo_colours().len();
        let colour = self.next_colour.take();
        colour.map_or(0, |c| skip_between(self.colour_before(time), c, count))
    }

    /// The colour of the last object before a time. One that starts at the same time would be
    /// replaced.
    fn colour_before(&self, time: i32) -> usize {
        let before = self.map.objects.partition_point(|o| o.time < time.saturating_sub(1));
        let colour = before.checked_sub(1).map_or(0, |i| self.derived[i].combo.colour);
        colour as usize % self.combo_colours().len()
    }
}

/// How many colours to skip to get from one to another. There are at most 8.
fn skip_between(from: usize, to: usize, count: usize) -> u8 {
    ((to + 2 * count - from % count - 1) % count) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Beatmap;

    /// The default colours are 4.
    fn editor() -> Editor {
        let text = "osu file format v14\n[TimingPoints]\n0,400,4,2,1,60,1,0\n[HitObjects]\n\
            0,0,0,1,0\n0,0,400,1,0\n0,0,800,5,0\n0,0,1200,1,0\n0,0,1600,5,0\n0,0,2000,12,0,2400\n0,0,2800,1,0\n";
        Editor::new(Beatmap::parse(text.as_bytes()).unwrap(), "x.osu".into())
    }

    fn colours(e: &Editor) -> Vec<u32> {
        e.objects().filter(|(o, _)| !o.is_spinner()).map(|(_, d)| d.combo.colour % 4).collect()
    }

    #[test]
    fn a_chosen_colour_shifts_the_combos_after_it() {
        let mut e = editor();
        assert_eq!(colours(&e), [1, 1, 2, 2, 3, 0]);
        // Any object stands for its combo, and gets no new combo itself.
        e.select_only(e.map().objects[3].id);
        assert_eq!(e.selected_colour(), Some(2));
        assert!(e.set_combo_colour(0));
        assert_eq!(colours(&e), [1, 1, 0, 0, 1, 2]);
        assert_eq!(e.selected_colour(), Some(0));
        assert!(!e.map().objects[3].new_combo);
        assert!(!e.set_combo_colour(0), "it has that colour");
        e.undo();
        assert_eq!(colours(&e), [1, 1, 2, 2, 3, 0]);
        // The first one, and one after a spinner, start a combo without saying so.
        for (object, colour, expected) in [(0, 3, [3, 3, 0, 0, 1, 2]), (6, 2, [1, 1, 2, 2, 3, 2])] {
            e.select_only(e.map().objects[object].id);
            assert!(e.set_combo_colour(colour));
            assert_eq!(colours(&e), expected);
            assert!(e.map().objects[object].new_combo);
            e.undo();
        }
        e.select_all();
        assert_eq!(e.selected_colour(), None);
        for colour in 0..4 {
            assert!(e.set_combo_colour(colour));
            assert_eq!(colours(&e), [colour as u32; 6]);
        }
    }

    #[test]
    fn the_next_combo_can_have_a_chosen_colour() {
        for colour in 0..4 {
            let mut e = editor();
            e.time = 3200.0;
            assert_eq!(e.following_colour(), 1);
            e.next_colour = Some(colour);
            e.place_circle(crate::beatmap::Point::new(5, 5), true);
            assert_eq!(colours(&e)[6], colour as u32);
            assert_eq!(e.next_colour, None, "only once");
            // Another one in its place gets the same colour.
            e.next_colour = Some(colour);
            e.place_circle(crate::beatmap::Point::new(9, 9), true);
            assert_eq!((colours(&e)[6], colours(&e).len()), (colour as u32, 7));
        }
    }
}
