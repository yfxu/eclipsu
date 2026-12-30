//! Shows a map as with some of the game's mods. This never changes the map: it has its own
//! difficulty for what is seen, and positions are turned over only on the way to the screen.

use super::{Derived, Editor};
use crate::beatmap::{Difficulty, HitObject};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mod {
    Easy,
    HardRock,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub easy: bool,
    pub hard_rock: bool,
    pub hidden: bool,
}

impl Mods {
    pub fn has(self, which: Mod) -> bool {
        match which {
            Mod::Easy => self.easy,
            Mod::HardRock => self.hard_rock,
            Mod::Hidden => self.hidden,
        }
    }

    /// Turns one on or off. As in the game, Easy and Hard Rock exclude each other.
    pub fn toggle(&mut self, which: Mod) {
        match which {
            Mod::Easy => (self.easy, self.hard_rock) = (!self.easy, false),
            Mod::HardRock => (self.easy, self.hard_rock) = (false, !self.hard_rock),
            Mod::Hidden => self.hidden = !self.hidden,
        }
    }

    /// The difficulty that is seen. HP and OD would change too, but nothing shows them.
    pub(super) fn apply(self, difficulty: Difficulty) -> Difficulty {
        let Difficulty { cs, ar, .. } = difficulty;
        let (cs, ar) = match self {
            Self { hard_rock: true, .. } => ((cs * 1.3).min(10.0), (ar * 1.4).min(10.0)),
            Self { easy: true, .. } => (cs * 0.5, ar * 0.5),
            _ => (cs, ar),
        };
        Difficulty { cs, ar, ..difficulty }
    }
}

impl Editor {
    pub fn mods(&self) -> Mods {
        self.mods
    }

    pub fn set_mods(&mut self, mods: Mods) {
        if self.mods != mods {
            self.mods = mods;
            // Stacks depend on the sizes and times that are shown.
            self.derive(&[]);
        }
    }

    /// The difficulty with mods, for everything that is seen or clicked.
    pub fn shown_difficulty(&self) -> &Difficulty {
        &self.shown
    }

    /// Whether the playfield is upside down, as with Hard Rock.
    pub fn is_flipped(&self) -> bool {
        self.mods.hard_rock
    }

    /// The opacity of an object's circles, and that of the body of a slider. They differ only
    /// with Hidden. `None` if the object is not shown at this time.
    pub fn opacities(&self, o: &HitObject, d: &Derived) -> Option<(f32, f32)> {
        let all = self.opacity(o, d)?;
        if !self.mods.hidden || o.is_spinner() {
            return Some((all, all));
        }
        let preempt = self.shown.preempt();
        // Shown for a moment, and then gone before the hit.
        let (fade_in, fade_out) = (preempt * 0.4, preempt * 0.3);
        let since = self.time - (f64::from(o.time) - preempt);
        let shown = (since / fade_in).clamp(0.0, 1.0);
        let fading = (since - fade_in).max(0.0);
        let circle = shown * (1.0 - fading / fade_out).max(0.0);
        // Bodies go slowly, until the end of the slider.
        let left = 1.0 - (fading / (d.end_time - f64::from(o.time) + preempt - fade_in)).min(1.0);
        Some((circle as f32, (shown * left * left) as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::path::Vec2;
    use crate::beatmap::{Beatmap, Point};
    use crate::editor::{Origin, Transform};

    /// A stack of two circles and a slider of 400 ms, with AR 5 and so 1200 ms before each.
    fn editor() -> Editor {
        let text = "osu file format v14\n[General]\nStackLeniency:0.7\n[Difficulty]\nCircleSize:4\nApproachRate:5\n\
            SliderMultiplier:1\n[TimingPoints]\n0,400,4,2,1,60,1,0\n[HitObjects]\n\
            100,100,2000,1,0,0:0:0:0:\n100,100,2200,1,0,0:0:0:0:\n200,50,4000,2,0,L|300:50,1,100\n";
        Editor::new(Beatmap::parse(text.as_bytes()).unwrap(), "x.osu".into())
    }

    fn with(which: Mod) -> Editor {
        let mut e = editor();
        let mut mods = Mods::default();
        mods.toggle(which);
        e.set_mods(mods);
        e
    }

    #[test]
    fn mods_change_only_what_is_shown() {
        let shown = |e: &Editor| (e.shown_difficulty().cs, e.shown_difficulty().ar);
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1e-9;
        assert!(near(shown(&with(Mod::HardRock)), (5.2, 7.0)));
        assert!(near(shown(&with(Mod::Easy)), (2.0, 2.5)));
        let high = Difficulty { cs: 9.0, ar: 9.0, ..*editor().difficulty() };
        let high = Mods { hard_rock: true, ..Mods::default() }.apply(high);
        assert_eq!((high.cs, high.ar), (10.0, 10.0));
        let mut mods = Mods::default();
        mods.toggle(Mod::Easy);
        mods.toggle(Mod::HardRock);
        assert!(mods.has(Mod::HardRock) && !mods.has(Mod::Easy));
        for which in [Mod::Easy, Mod::HardRock, Mod::Hidden] {
            let (plain, e) = (editor(), with(which));
            assert_eq!(e.difficulty(), plain.difficulty());
            assert_eq!(e.map().serialize(), plain.map().serialize());
            assert!(!e.is_dirty());
            let offsets = |e: &Editor| e.objects().map(|(_, d)| d.stack_offset).collect::<Vec<_>>();
            assert_eq!(offsets(&e), offsets(&plain), "AiMod still sees the map's own stacks");
        }
    }

    #[test]
    fn stacks_lean_the_same_way_on_a_flipped_screen() {
        let first = |e: &Editor| e.objects().next().unwrap().1.shown_offset;
        let (plain, flipped) = (first(&editor()), first(&with(Mod::HardRock)));
        assert!(plain.x < 0.0 && plain.y == plain.x);
        // Up on the screen is down in the map.
        assert!(flipped.x < 0.0 && flipped.y == -flipped.x);
        assert!(flipped.x > plain.x, "smaller circles are closer together");
        let mut e = with(Mod::HardRock);
        e.seek(2000.0);
        let radius = e.shown_difficulty().radius();
        let edge = Vec2::new(100.0, 100.0) + flipped + Vec2::new(0.0, radius - 0.5);
        assert_eq!(e.pick(edge), Some(e.map().objects[0].id));
        assert_eq!(e.pick(edge + Vec2::new(0.0, 1.0)), None);
    }

    #[test]
    fn hidden_objects_fade_out_before_their_time() {
        let mut e = with(Mod::Hidden);
        let mut at = |i: usize, time: f64| {
            e.time = time;
            let (o, d) = e.objects().nth(i).unwrap();
            e.opacities(o, d).map(|(circle, body)| ((circle * 100.0).round(), (body * 100.0).round()))
        };
        assert_eq!(at(0, 799.0), None);
        assert_eq!(at(0, 1040.0).unwrap().0, 50.0);
        assert_eq!(at(0, 1280.0).unwrap().0, 100.0);
        assert_eq!(at(0, 1460.0).unwrap().0, 50.0);
        assert_eq!(at(0, 1640.0).unwrap().0, 0.0);
        // The body takes until the end, 720 + 400 ms.
        assert_eq!(at(2, 3280.0), Some((100.0, 100.0)));
        assert_eq!(at(2, 3840.0), Some((0.0, 25.0)));
        assert_eq!(at(2, 4400.0), Some((0.0, 0.0)));
        // It can still be clicked, or it could not be edited at its own time.
        e.time = 2000.0;
        assert!(e.pick(Vec2::new(100.0, 100.0)).is_some());
    }

    #[test]
    fn turning_follows_the_screen() {
        let mut e = with(Mod::HardRock);
        e.select_only(e.map().objects[0].id);
        let clockwise = Transform::Rotate { degrees: 90.0, origin: Origin::Playfield };
        e.transform(clockwise);
        let mut plain = editor();
        plain.select_only(plain.map().objects[0].id);
        plain.transform(Transform::Rotate { degrees: -90.0, origin: Origin::Playfield });
        assert_eq!(e.map().objects[0].pos, plain.map().objects[0].pos);
        assert_ne!(e.map().objects[0].pos, Point::new(100, 100));
    }
}
