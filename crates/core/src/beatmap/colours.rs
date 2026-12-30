//! Combo colours and numbering.

use super::{Beatmap, HitObject};

pub type Rgb = [u8; 3];

pub const DEFAULT: [Rgb; 4] = [[255, 192, 0], [0, 202, 0], [18, 124, 255], [242, 24, 57]];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Combo {
    /// Number shown on the object, starting at 1.
    pub number: u32,
    /// Index into the list of combo colours, before wrapping.
    pub colour: u32,
}

impl Beatmap {
    /// The map's combo colours, or stable's defaults when it defines none.
    pub fn combo_colours(&self) -> Vec<Rgb> {
        self.custom_colours().unwrap_or_else(|| DEFAULT.to_vec())
    }

    pub(crate) fn custom_colours(&self) -> Option<Vec<Rgb>> {
        let custom: Vec<Rgb> = (1..=8)
            .filter_map(|i| {
                let mut parts = self.get("Colours", &format!("Combo{i}"))?.split(',');
                let mut next = || parts.next()?.trim().parse().ok();
                Some([next()?, next()?, next()?])
            })
            .collect();
        (!custom.is_empty()).then_some(custom)
    }
}

/// Assigns a combo to every object.
///
/// The colour index starts at 1, so a map's first combo uses `Combo2`, as in
/// stable. Spinners never advance the colour, but always end the combo.
pub fn combos(objects: &[HitObject]) -> Vec<Combo> {
    let mut current = Combo::default();
    let mut start_new = true;
    objects
        .iter()
        .map(|o| {
            if o.is_spinner() {
                start_new = true;
                return Combo { number: 0, ..current };
            }
            if start_new || o.new_combo {
                current.number = 0;
                current.colour += 1 + u32::from(o.colour_skip);
                start_new = false;
            }
            current.number += 1;
            current
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_skips_and_spinners() {
        let text = "osu file format v14\n[HitObjects]\n0,0,0,1,0\n0,0,1,1,0\n0,0,2,5,0\n\
            0,0,3,37,0\n0,0,4,12,0,5\n0,0,6,1,0\n";
        let map = Beatmap::parse(text.as_bytes()).unwrap();
        let got: Vec<_> = combos(&map.objects).iter().map(|c| (c.number, c.colour)).collect();
        assert_eq!(got, [(1, 1), (2, 1), (1, 2), (1, 5), (0, 5), (1, 6)]);
    }

    #[test]
    fn colours_fall_back_to_defaults() {
        let map = Beatmap::parse(b"osu file format v14\n").unwrap();
        assert_eq!(map.combo_colours(), DEFAULT);
        let map = Beatmap::parse(b"osu file format v14\n[Colours]\nCombo1 : 1,2,3\n").unwrap();
        assert_eq!(map.combo_colours(), [[1, 2, 3]]);
    }
}
