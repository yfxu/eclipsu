//! Making many circles at once: polygons, and streams from sliders.

use super::hitsounds::{Hitsound, of_edge, of_object};
use super::undo::Edit;
use super::{Editor, FAR, PLAYFIELD};
use crate::beatmap::{HitObject, Kind, ObjectId, Point, SampleInfo, timing};

/// Circles closer in time than this are of no use, in milliseconds.
const MIN_GAP: f64 = 10.0;
const MAX_CIRCLES: u32 = 5000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Generate {
    /// A regular polygon around the playfield's centre with a circle on every corner, one
    /// beat snap tick apart, from the current time.
    Polygon {
        corners: u32,
        /// Multiplier for the distance between neighbours, as for distance snap.
        spacing: f64,
        /// Turns it clockwise. At 0 the first corner is at the top.
        degrees: f64,
    },
    /// Replaces the selected slider by this many circles, evenly from its start to its end.
    StreamByCount(u32),
    /// Replaces the selected slider by circles one beat snap tick apart. Unless the spacing
    /// is 1, the stream takes another time than the slider.
    StreamBySpacing(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewCircle {
    pub pos: Point,
    pub time: i32,
    hitsound: Hitsound,
    sample: SampleInfo,
}

impl Editor {
    /// The slider that a stream would replace: the only selected object.
    pub fn stream_slider(&self) -> Option<&HitObject> {
        let mut selected = self.selected_objects();
        selected.next().filter(|o| o.is_slider() && selected.next().is_none())
    }

    /// How many circles replace the selected slider with one on every beat snap tick, and at
    /// most.
    pub fn stream_counts(&self) -> Option<(u32, u32)> {
        let o = self.stream_slider()?;
        let duration = self.slider_duration(o)?;
        let beat = timing::grid_at(&self.map.timing_points, f64::from(o.time))?.beat_length;
        let most = ((duration / MIN_GAP) as u32).saturating_add(1).clamp(2, MAX_CIRCLES);
        let ticks = (duration / beat * f64::from(self.divisor)).round() as u32;
        Some((ticks.saturating_add(1).clamp(2, most), most))
    }

    /// The circles that `generate` would make.
    pub fn generated(&self, what: Generate) -> Vec<NewCircle> {
        match what {
            Generate::Polygon { corners, spacing, degrees } => self.polygon(corners, spacing, degrees),
            Generate::StreamByCount(_) | Generate::StreamBySpacing(_) => {
                self.stream(what).unwrap_or_default()
            }
        }
    }

    /// Adds the circles as one undo step and selects them. A new combo starts at the first
    /// one of a polygon if `new_combo` is set, and of a stream if the slider had one.
    pub fn generate(&mut self, what: Generate, new_combo: bool) -> bool {
        let circles = self.generated(what);
        if circles.is_empty() {
            return false;
        }
        let mut edit = Edit::default();
        let skip = if new_combo { self.take_skip(circles[0].time) } else { 0 };
        let mut combo = (new_combo, skip);
        if !matches!(what, Generate::Polygon { .. }) {
            let Some(i) = self.stream_slider().and_then(|o| self.map.index_of(o.id)) else { return false };
            let slider = self.map.objects[i].clone();
            combo = (slider.new_combo, slider.colour_skip);
            edit.removed.push((i, slider));
        }
        let mut objects = vec![];
        for (i, c) in circles.into_iter().enumerate() {
            let mut o = HitObject::new(self.map.new_id(), c.pos, c.time, Kind::Circle);
            if i == 0 {
                (o.new_combo, o.colour_skip) = combo;
            }
            o.hitsound = c.hitsound.sounds;
            let (normal_set, addition_set) = (c.hitsound.normal_set, c.hitsound.addition_set);
            o.sample = Some(SampleInfo { normal_set, addition_set, ..c.sample });
            objects.push(o);
        }
        let ids: Vec<ObjectId> = objects.iter().map(|o| o.id).collect();
        self.commit(edit, objects);
        self.edges = None;
        self.selection = ids.into_iter().collect();
        true
    }

    fn polygon(&self, corners: u32, spacing: f64, degrees: f64) -> Vec<NewCircle> {
        let points = &self.map.timing_points;
        let start = timing::snap(points, self.time, self.divisor);
        let Some(tick) = self.length_of_ticks(1, timing::to_object_time(start)) else { return vec![] };
        let corners = corners.clamp(2, MAX_CIRCLES);
        let turn = std::f64::consts::TAU / f64::from(corners);
        let radius = tick * spacing / 2.0 / (turn / 2.0).sin();
        // The first one is at the top of the screen.
        let up = if self.is_flipped() { 1.0 } else { -1.0 };
        let mut time = start;
        let mut circles = vec![];
        for i in 0..corners {
            let (sin, cos) = (degrees.to_radians() + turn * f64::from(i)).sin_cos();
            let axis = |centre: i32, v: f64| {
                (f64::from(centre) / 2.0 + v * radius).round().clamp(f64::from(-FAR), f64::from(FAR))
            };
            circles.push(NewCircle {
                pos: Point::new(axis(PLAYFIELD.x, sin) as i32, axis(PLAYFIELD.y, up * cos) as i32),
                time: timing::to_object_time(time),
                hitsound: self.next_hitsound,
                sample: SampleInfo::default(),
            });
            time = timing::step(points, time, self.divisor, 1);
        }
        circles
    }

    fn stream(&self, what: Generate) -> Option<Vec<NewCircle>> {
        let slider = self.stream_slider()?;
        let s = slider.slider()?;
        let path = self.derived[self.map.index_of(slider.id)?].path.as_ref()?;
        let one_way = f64::from(path.length());
        let whole = one_way * f64::from(s.slides.max(1));
        let start = f64::from(slider.time);
        // Where along the slider, and when.
        let places: Vec<(f64, i32)> = match what {
            Generate::Polygon { .. } => return None,
            Generate::StreamByCount(count) => {
                let duration = self.slider_duration(slider)?;
                let last = count.clamp(2, MAX_CIRCLES) - 1;
                let part = |i: u32| f64::from(i) / f64::from(last);
                (0..=last).map(|i| (whole * part(i), self.on_beat(start + duration * part(i)))).collect()
            }
            Generate::StreamBySpacing(spacing) => {
                let step = self.length_of_ticks(1, slider.time)? * spacing;
                if step <= 0.0 {
                    return None;
                }
                let last = ((whole + 0.5) / step).min(f64::from(MAX_CIRCLES)) as u32;
                let mut time = start;
                let mut places = vec![];
                for i in 0..=last {
                    places.push((step * f64::from(i), timing::to_object_time(time)));
                    time = timing::step(&self.map.timing_points, time, self.divisor, 1);
                }
                places
            }
        };
        let body = of_object(slider);
        let circle = |(i, (along, time)): (usize, (f64, i32))| {
            let slides = if one_way > 0.0 { along / one_way } else { 0.0 };
            let within = slides % 2.0;
            let at = path.position_at((one_way * if within > 1.0 { 2.0 - within } else { within }) as f32);
            // Circles on the slider's edges sound like them. The body's additions are for
            // the sliding sound, so the others get only its sample sets.
            let edge = slides.round();
            let on_edge = (slides - edge).abs() * one_way < 0.5;
            NewCircle {
                pos: Point::new(at.x.round() as i32, at.y.round() as i32),
                time: if i == 0 { slider.time } else { time },
                hitsound: if on_edge {
                    of_edge(s, edge as usize, body)
                } else {
                    Hitsound { sounds: 0, ..body }
                },
                sample: slider.sample.clone().unwrap_or_default(),
            }
        };
        Some(places.into_iter().enumerate().map(circle).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Beatmap;

    fn editor(objects: &str) -> Editor {
        let map = format!(
            "osu file format v14\n\n[Editor]\nBeatDivisor: 4\n\n[Difficulty]\nSliderMultiplier:1\n\n\
             [TimingPoints]\n0,400,4,2,1,60,1,0\n\n[HitObjects]\n{objects}\n"
        );
        let mut e = Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), "x".into());
        e.select_all();
        e
    }

    fn lines(e: &Editor) -> Vec<String> {
        e.map().objects.iter().map(|o| o.to_line()).collect()
    }

    #[test]
    fn polygons_have_the_wanted_side_length() {
        let mut e = editor("0,0,400,5,0,0:0:0:0:");
        e.time = 803.0;
        // A square with sides of 25 * 4 px, turned so that they are level.
        assert!(e.generate(Generate::Polygon { corners: 4, spacing: 4.0, degrees: -45.0 }, true));
        let expected = [
            "0,0,400,5,0,0:0:0:0:",
            "206,142,800,5,0,0:0:0:0:",
            "306,142,900,1,0,0:0:0:0:",
            "306,242,1000,1,0,0:0:0:0:",
            "206,242,1100,1,0,0:0:0:0:",
        ];
        assert_eq!(lines(&e), expected);
        assert_eq!(e.selection().len(), 4);
        assert!(e.undo());
        assert_eq!(lines(&e), expected[..1]);
    }

    #[test]
    fn a_stream_follows_the_slider_back_and_forth() {
        let slider = "100,100,400,6,0,L|200:100,2,100,2|0|8,0:0|0:0|0:0,2:0:0:0:";
        let mut e = editor(slider);
        // Two beats.
        assert_eq!(e.stream_counts(), Some((9, 81)));
        assert!(e.generate(Generate::StreamByCount(5), false));
        let expected = [
            "100,100,400,5,2,0:0:0:0:",
            "150,100,600,1,0,2:0:0:0:",
            "200,100,800,1,0,0:0:0:0:",
            "150,100,1000,1,0,2:0:0:0:",
            "100,100,1200,1,8,0:0:0:0:",
        ];
        assert_eq!(lines(&e), expected);
        assert!(e.undo());
        assert_eq!(lines(&e), [slider]);
        assert!(e.redo());
        assert_eq!(lines(&e), expected);
    }

    #[test]
    fn stream_circles_need_not_be_on_the_beat() {
        let mut e = editor("100,100,400,2,0,L|200:100,1,100");
        e.generate(Generate::StreamByCount(4), false);
        let times: Vec<i32> = e.map().objects.iter().map(|o| o.time).collect();
        assert_eq!(times, [400, 533, 666, 800]);
    }

    #[test]
    fn a_stream_by_spacing_keeps_to_the_beat() {
        let mut e = editor("100,100,400,2,0,L|200:100,1,100");
        assert_eq!(e.generated(Generate::StreamBySpacing(1.0)).len(), 5);
        e.generate(Generate::StreamBySpacing(1.6), false);
        let found: Vec<_> = e.map().objects.iter().map(|o| (o.pos.x, o.time)).collect();
        assert_eq!(found, [(100, 400), (140, 500), (180, 600)]);
    }

    #[test]
    fn only_one_selected_slider_becomes_a_stream() {
        for objects in ["0,0,400,1,0,0:0:0:0:", "0,0,400,1,0\n100,100,800,2,0,L|200:100,1,100"] {
            let mut e = editor(objects);
            assert!(!e.generate(Generate::StreamByCount(5), false) && !e.is_dirty());
        }
    }
}
