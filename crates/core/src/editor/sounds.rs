//! Which hitsounds a map plays, and when.

use super::hitsounds::{Addition, edge_count, of_edge, of_object};
use super::{Derived, Editor};
use crate::beatmap::{HitObject, Kind, SampleInfo, Slider, TimingPoint, timing};

/// A timing point this much later still counts for an object, because object times
/// are cut to whole milliseconds and timing points may not be.
const LENIENCY: f64 = 5.0;
/// Stable plays quieter sounds at this volume.
const MIN_VOLUME: i32 = 8;
/// Protects against sliders with absurd values.
const MAX_TICKS: usize = 10_000;

const WHISTLE: i32 = Addition::Whistle.flag();
const FINISH: i32 = Addition::Finish.flag();
const CLAP: i32 = Addition::Clap.flag();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SampleSet {
    Normal,
    Soft,
    Drum,
}

impl SampleSet {
    pub fn from_number(n: i32) -> Option<Self> {
        match n {
            1 => Some(Self::Normal),
            2 => Some(Self::Soft),
            3 => Some(Self::Drum),
            _ => None,
        }
    }

    pub(super) fn number(self) -> i32 {
        match self {
            Self::Normal => 1,
            Self::Soft => 2,
            Self::Drum => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Soft => "soft",
            Self::Drum => "drum",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SampleName {
    /// For example `soft-hitclap3`. Index 0 never uses the map's own sounds.
    Named { set: SampleSet, name: &'static str, index: i32 },
    /// A file in the map's folder.
    File(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct HitSound {
    /// In milliseconds.
    pub time: f64,
    /// Repeats until this time, for sounds of slider bodies.
    pub until: Option<f64>,
    pub sample: SampleName,
    /// From 0 to 1.
    pub volume: f32,
}

/// What an object asks for. Zeros are filled in from the timing point.
#[derive(Clone, Copy, Default)]
struct Wanted {
    sounds: i32,
    normal_set: i32,
    addition_set: i32,
    index: i32,
    volume: i32,
}

/// `Wanted` with the timing point's values filled in.
struct Resolved {
    normal: SampleSet,
    addition: SampleSet,
    index: i32,
    volume: f32,
}

impl Editor {
    /// The set of timing points that do not name one.
    pub fn default_sample_set(&self) -> SampleSet {
        match self.map.get("General", "SampleSet") {
            Some("Soft") => SampleSet::Soft,
            Some("Drum") => SampleSet::Drum,
            _ => SampleSet::Normal,
        }
    }

    /// All hitsounds, in time order.
    pub fn hit_sounds(&self) -> Vec<HitSound> {
        let default = self.default_sample_set();
        let mut builder = Builder { points: &self.map.timing_points, default, out: vec![] };
        for (o, d) in self.objects() {
            let sample = o.sample.clone().unwrap_or_default();
            let wanted = Wanted {
                sounds: o.hitsound,
                normal_set: sample.normal_set,
                addition_set: sample.addition_set,
                index: sample.index,
                volume: sample.volume,
            };
            match &o.kind {
                Kind::Slider(s) => self.slider_sounds(&mut builder, o, d, s, wanted),
                // Spinners sound when they are finished.
                Kind::Spinner { .. } => builder.hit(d.end_time, wanted, &sample),
                _ => builder.hit(f64::from(o.time), wanted, &sample),
            }
        }
        let mut out = builder.out;
        out.sort_by(|a, b| a.time.total_cmp(&b.time));
        out
    }

    /// What an addition sounds like where a change of hitsounds goes now: at the first selected
    /// object or edge that has it, or at the current time if nothing is selected. `None` if
    /// not everything there has it, as after it was removed.
    pub fn addition_sound(&self, addition: Addition) -> Option<HitSound> {
        if !self.current_hitsounds().iter().all(|h| h.has(addition)) {
            return None;
        }
        let sounds = addition.flag();
        let points = &self.map.timing_points;
        let mut builder = Builder { points, default: self.default_sample_set(), out: vec![] };
        if self.selection().is_empty() {
            let h = self.next_hitsound;
            let (normal_set, addition_set) = (h.normal_set, h.addition_set);
            let wanted = Wanted { sounds, normal_set, addition_set, ..Wanted::default() };
            builder.hit(self.time, wanted, &SampleInfo::default());
        } else {
            let (o, d) = self.objects().find(|(o, _)| self.selection().contains(&o.id))?;
            let sample = o.sample.clone().unwrap_or_default();
            let (index, volume) = (sample.index, sample.volume);
            let (start, mut time, mut h) = (f64::from(o.time), d.end_time, of_object(o));
            if let Some(s) = o.slider() {
                let selected = self.selected_edges();
                let edge = (0..edge_count(s)).find(|&e| selected.is_none_or(|s| s.contains(e)))?;
                h = of_edge(s, edge, h);
                time = start + ((d.end_time - start) / f64::from(s.slides.max(1)) * edge as f64).floor();
            } else if !o.is_spinner() {
                time = start;
            }
            let (normal_set, addition_set) = (h.normal_set, h.addition_set);
            let wanted = Wanted { sounds, normal_set, addition_set, index, volume };
            // The edges of sliders do not use a file of their own.
            let own = if o.is_slider() { SampleInfo::default() } else { sample };
            builder.hit(time, wanted, &own);
        }
        // The normal sound comes first, unless a file replaces both.
        builder.out.pop()
    }

    fn slider_sounds(&self, b: &mut Builder, o: &HitObject, d: &Derived, s: &Slider, wanted: Wanted) {
        let start = f64::from(o.time);
        let slides = s.slides.max(1);
        let span = (d.end_time - start) / f64::from(slides);
        for edge in 0..edge_count(s) {
            let h = of_edge(s, edge, of_object(o));
            let (normal_set, addition_set) = (h.normal_set, h.addition_set);
            let at_edge = Wanted { sounds: h.sounds, normal_set, addition_set, ..wanted };
            b.hit(start + (span * edge as f64).floor(), at_edge, &SampleInfo::default());
        }

        let body = b.resolve(start, wanted);
        b.push(start, Some(d.end_time), body.normal, "sliderslide", &body);
        if wanted.sounds & WHISTLE != 0 {
            b.push(start, Some(d.end_time), body.addition, "sliderwhistle", &body);
        }

        let (ticks, velocity) = self.slider_ticks(o, s);
        for slide in 0..slides {
            for &position in &ticks {
                let travelled = if slide % 2 == 0 { position } else { s.length - position };
                let time = start + span * f64::from(slide) + travelled / velocity;
                let at_tick = b.resolve(time, wanted);
                b.push(time, None, at_tick.normal, "slidertick", &at_tick);
            }
        }
    }

    /// The distances of a slider's ticks from its head, and its pixels per millisecond. They
    /// are at the same places on the way back.
    pub fn slider_ticks(&self, o: &HitObject, s: &Slider) -> (Vec<f64>, f64) {
        let start = f64::from(o.time);
        let points = &self.map.timing_points;
        let multiplier = self.difficulty.slider_multiplier;
        let per_beat = timing::pixels_per_beat(points, start, multiplier);
        let beat = timing::grid_at(points, start).map_or(500.0, |g| g.beat_length);
        let rate = self.map.get_f64("Difficulty", "SliderTickRate").filter(|r| *r > 0.0).unwrap_or(1.0);
        // Before v8, slider velocity did not affect the distance between ticks.
        let tick = if self.map.version < 8 { 100.0 * multiplier } else { per_beat } / rate;
        let velocity = per_beat / beat;
        // No tick within the last 10 ms.
        let last = s.length - velocity * 10.0;
        let usable = tick.is_finite() && tick > 0.0 && velocity.is_finite() && velocity > 0.0;
        if !usable || last / tick * f64::from(s.slides.max(1)) > MAX_TICKS as f64 {
            return (vec![], velocity);
        }
        let positions = std::iter::successors(Some(tick), |p| Some(p + tick));
        (positions.take_while(|p| *p < last).collect(), velocity)
    }
}

struct Builder<'a> {
    points: &'a [TimingPoint],
    default: SampleSet,
    out: Vec<HitSound>,
}

impl Builder<'_> {
    fn resolve(&self, time: f64, wanted: Wanted) -> Resolved {
        let after = self.points.partition_point(|p| p.time <= time + LENIENCY);
        // Times before the first point use that point.
        let point = self.points.get(after.saturating_sub(1));
        let from_point = point.and_then(|p| SampleSet::from_number(p.sample_set)).unwrap_or(self.default);
        let normal = SampleSet::from_number(wanted.normal_set).unwrap_or(from_point);
        let or_point = |own: i32, get: fn(&TimingPoint) -> i32, default| {
            if own > 0 { own } else { point.map_or(default, get) }
        };
        let volume = or_point(wanted.volume, |p| p.volume, 100).clamp(MIN_VOLUME, 100);
        Resolved {
            normal,
            addition: SampleSet::from_number(wanted.addition_set).unwrap_or(normal),
            index: or_point(wanted.index, |p| p.sample_index, 0).max(0),
            volume: volume as f32 / 100.0,
        }
    }

    fn push(&mut self, time: f64, until: Option<f64>, set: SampleSet, name: &'static str, r: &Resolved) {
        let sample = SampleName::Named { set, name, index: r.index };
        self.out.push(HitSound { time, until, sample, volume: r.volume });
    }

    fn hit(&mut self, time: f64, wanted: Wanted, sample: &SampleInfo) {
        let r = self.resolve(time, wanted);
        if !sample.filename.is_empty() {
            let sample = SampleName::File(sample.filename.clone());
            self.out.push(HitSound { time, until: None, sample, volume: r.volume });
            return;
        }
        self.push(time, None, r.normal, "hitnormal", &r);
        for (flag, name) in [(WHISTLE, "hitwhistle"), (FINISH, "hitfinish"), (CLAP, "hitclap")] {
            if wanted.sounds & flag != 0 {
                self.push(time, None, r.addition, name, &r);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Beatmap;

    /// One line per sound: time, until, name, volume.
    fn sounds(general: &str, points: &str, objects: &str) -> Vec<String> {
        let map = format!(
            "osu file format v14\n[General]\n{general}\n[Difficulty]\nSliderMultiplier:1\nSliderTickRate:2\n\
             [TimingPoints]\n{points}\n[HitObjects]\n{objects}\n"
        );
        let editor = Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), "x".into());
        let text = |s: HitSound| {
            let name = match s.sample {
                SampleName::Named { set, name, index } => format!("{}-{name}:{index}", set.name()),
                SampleName::File(name) => name,
            };
            let until = s.until.map_or(String::new(), |t| format!("-{t}"));
            format!("{}{until} {name} {:.0}", s.time, s.volume * 100.0)
        };
        editor.hit_sounds().into_iter().map(text).collect()
    }

    #[test]
    fn circles_fill_in_from_the_timing_point() {
        let points = "0,400,4,2,1,60,1,0\n1002.5,-100,4,3,2,3,0,0";
        let objects = "0,0,500,1,10,0:0:0:0:\n0,0,1000,1,2,1:0:0:0:\n0,0,2000,1,4,0:2:5:40:\n0,0,3000,1,4,0:0:0:70:a.wav";
        assert_eq!(
            sounds("SampleSet: Normal", points, objects),
            [
                "500 soft-hitnormal:1 60",
                "500 soft-hitwhistle:1 60",
                "500 soft-hitclap:1 60",
                // Within 5 ms of the green line, whose 3% is played as 8%. The additions
                // follow the object's own normal set.
                "1000 normal-hitnormal:2 8",
                "1000 normal-hitwhistle:2 8",
                "2000 drum-hitnormal:5 40",
                "2000 soft-hitfinish:5 40",
                "3000 a.wav 70",
            ]
        );
        assert_eq!(sounds("SampleSet: Soft", "0,400,4,0,0,100,1,0", "0,0,5,1,0"), ["5 soft-hitnormal:0 100"]);
    }

    #[test]
    fn sliders_sound_at_edges_ticks_and_along_the_body() {
        // 100 px per beat of 400 ms, so 150 px last 600 ms, with a tick every 50 px.
        let slider = "0,0,1000,2,2,L|150:0,2,150,2|0|8,0:0|3:0|0:1,2:0:0:0:";
        assert_eq!(
            sounds("", "0,400,4,1,0,100,1,0", slider),
            [
                "1000 normal-hitnormal:0 100",
                "1000 normal-hitwhistle:0 100",
                "1000-2200 soft-sliderslide:0 100",
                "1000-2200 soft-sliderwhistle:0 100",
                "1200 soft-slidertick:0 100",
                "1400 soft-slidertick:0 100",
                "1600 drum-hitnormal:0 100",
                "1800 soft-slidertick:0 100",
                "2000 soft-slidertick:0 100",
                "2200 normal-hitnormal:0 100",
                "2200 normal-hitclap:0 100",
            ]
        );
    }

    #[test]
    fn edges_without_their_own_sounds_use_the_objects() {
        let slider = "0,0,1000,2,4,L|40:0,1,40";
        let got = sounds("", "0,400,4,1,0,100,1,0", slider);
        assert_eq!(got.iter().filter(|s| s.contains("hitfinish")).count(), 2);
        assert!(!got.iter().any(|s| s.contains("tick")));
    }

    #[test]
    fn spinners_sound_at_their_end() {
        let got = sounds("", "0,400,4,1,0,100,1,0", "256,192,1000,12,8,3000,0:0:0:0:");
        assert_eq!(got, ["3000 normal-hitnormal:0 100", "3000 normal-hitclap:0 100"]);
    }

    #[test]
    fn an_addition_sounds_as_it_does_in_the_map() {
        let map = "osu file format v14\n[Difficulty]\nSliderMultiplier:1\n[TimingPoints]\n0,400,4,2,1,60,1,0\n\
            1400,-100,4,3,2,30,0,0\n[HitObjects]\n1,1,500,1,0,1:0:0:0:\n1,1,600,1,0,0:0:0:45:own.wav\n\
            0,0,1000,2,0,L|100:0,1,100\n";
        let mut e = Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), "x".into());
        let sound = |e: &Editor, a| {
            e.addition_sound(a).map(|s| {
                let name = match s.sample {
                    SampleName::Named { set, name, index } => format!("{}-{name}:{index}", set.name()),
                    SampleName::File(name) => name,
                };
                format!("{name} {:.0}", s.volume * 100.0)
            })
        };
        // For the next object, at the current time.
        assert_eq!(sound(&e, Addition::Clap), None);
        e.toggle_addition(Addition::Clap);
        assert_eq!(sound(&e, Addition::Clap).unwrap(), "soft-hitclap:1 60");
        e.time = 1500.0;
        assert_eq!(sound(&e, Addition::Clap).unwrap(), "drum-hitclap:2 30");
        e.toggle_addition(Addition::Clap);
        assert_eq!(sound(&e, Addition::Clap), None, "it was turned off");

        let ids: Vec<_> = e.map().objects.iter().map(|o| o.id).collect();
        let mut added = |id, edges| {
            e.select_only(id);
            e.select_edges(edges);
            e.toggle_addition(Addition::Whistle);
            sound(&e, Addition::Whistle).unwrap()
        };
        assert_eq!(added(ids[0], None), "normal-hitwhistle:1 60");
        assert_eq!(added(ids[1], None), "own.wav 45");
        assert_eq!(added(ids[2], Some(crate::editor::Edges::One(1))), "drum-hitwhistle:2 30");
    }

    #[test]
    fn absurd_sliders_stay_affordable() {
        let slider = "0,0,1000,2,0,L|1:0,9000,99999999";
        assert!(sounds("", "0,400,4,1,0,100,1,0\n1,-1000,4,1,0,100,0,0", slider).len() < 20_000);
    }
}
