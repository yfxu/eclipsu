//! Hit objects and their `.osu` line format.

use super::numbers::{float, format, int};
use std::fmt::Write;

/// Identifies an object within a session. Not saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId(pub u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
    pub fn offset(self, dx: i32, dy: i32) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveType {
    Linear,
    Bezier,
    Perfect,
    Catmull,
}

impl CurveType {
    fn letter(self) -> char {
        match self {
            Self::Linear => 'L',
            Self::Bezier => 'B',
            Self::Perfect => 'P',
            Self::Catmull => 'C',
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SampleInfo {
    pub normal_set: i32,
    pub addition_set: i32,
    pub index: i32,
    pub volume: i32,
    pub filename: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    pub curve: CurveType,
    /// Control points after the head. Coordinates are absolute.
    pub points: Vec<Point>,
    /// Number of spans: 1 means no repeat.
    pub slides: i32,
    pub length: f64,
    /// One per edge (`slides + 1`), or empty when the file omits them.
    pub edge_sounds: Vec<i32>,
    /// `(normal, addition)` set per edge, or empty when the file omits them.
    pub edge_sets: Vec<(i32, i32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Circle,
    Slider(Box<Slider>),
    Spinner {
        end: i32,
    },
    /// osu!mania only. Parsed so that such files survive a round trip.
    Hold {
        end: i32,
    },
}

#[derive(Clone, Debug)]
pub struct HitObject {
    pub id: ObjectId,
    pub pos: Point,
    pub time: i32,
    pub new_combo: bool,
    /// Extra combo colours to skip (0-7), known as colour hax.
    pub colour_skip: u8,
    pub hitsound: i32,
    pub kind: Kind,
    /// `None` when the file omits the field.
    pub sample: Option<SampleInfo>,
    /// Original line, kept only when it differs from our own formatting.
    pub(super) raw: Option<Box<str>>,
}

impl HitObject {
    pub fn new(id: ObjectId, pos: Point, time: i32, kind: Kind) -> Self {
        // Stable omits the sample field on sliders without custom samples.
        let sample = (!matches!(kind, Kind::Slider(_))).then(SampleInfo::default);
        Self { id, pos, time, new_combo: false, colour_skip: 0, hitsound: 0, kind, sample, raw: None }
    }

    pub fn is_slider(&self) -> bool {
        matches!(self.kind, Kind::Slider(_))
    }

    pub fn is_spinner(&self) -> bool {
        matches!(self.kind, Kind::Spinner { .. })
    }

    pub fn slider(&self) -> Option<&Slider> {
        match &self.kind {
            Kind::Slider(s) => Some(s),
            _ => None,
        }
    }

    pub fn slider_mut(&mut self) -> Option<&mut Slider> {
        match &mut self.kind {
            Kind::Slider(s) => Some(s),
            _ => None,
        }
    }

    /// Moves the object, including slider control points.
    pub fn translate(&mut self, dx: i32, dy: i32) {
        self.pos = self.pos.offset(dx, dy);
        if let Kind::Slider(s) = &mut self.kind {
            for p in &mut s.points {
                *p = p.offset(dx, dy);
            }
        }
    }

    pub fn shift_time(&mut self, delta: i32) {
        self.time = self.time.saturating_add(delta);
        if let Kind::Spinner { end } | Kind::Hold { end } = &mut self.kind {
            *end = end.saturating_add(delta);
        }
    }

    /// Compares saved data, ignoring the session id and original text.
    pub fn same_data(&self, o: &Self) -> bool {
        self.pos == o.pos
            && self.time == o.time
            && self.new_combo == o.new_combo
            && self.colour_skip == o.colour_skip
            && self.hitsound == o.hitsound
            && self.kind == o.kind
            && self.sample == o.sample
    }

    pub(super) fn parse(line: &str, id: ObjectId) -> Option<Self> {
        let mut object = Self::parse_fields(line, id)?;
        if object.canonical() != line {
            object.raw = Some(line.into());
        }
        Some(object)
    }

    fn parse_fields(line: &str, id: ObjectId) -> Option<Self> {
        let f: Vec<&str> = line.split(',').collect();
        if f.len() < 4 {
            return None;
        }
        let pos = Point::new(int(f[0])?, int(f[1])?);
        let time = int(f[2])?;
        let flags = int(f[3])?;
        let hitsound = f.get(4).map_or(Some(0), |s| int(s))?;
        let sample;
        // The flag order matches stable: circle, slider, spinner, hold.
        let kind = if flags & 1 != 0 {
            sample = f.get(5).and_then(|s| parse_sample(s));
            Kind::Circle
        } else if flags & 2 != 0 {
            sample = f.get(10).and_then(|s| parse_sample(s));
            Kind::Slider(Box::new(parse_slider(&f)?))
        } else if flags & 8 != 0 {
            sample = f.get(6).and_then(|s| parse_sample(s));
            Kind::Spinner { end: int(f.get(5)?)? }
        } else if flags & 128 != 0 {
            let (end, rest) = f.get(5)?.split_once(':').unwrap_or((f[5], ""));
            sample = parse_sample(rest);
            Kind::Hold { end: int(end)? }
        } else {
            return None;
        };
        Some(Self {
            id,
            pos,
            time,
            new_combo: flags & 4 != 0,
            colour_skip: ((flags >> 4) & 7) as u8,
            hitsound,
            kind,
            sample,
            raw: None,
        })
    }

    /// The line to save. Untouched objects reproduce their original text exactly.
    pub fn to_line(&self) -> String {
        if let Some(raw) = &self.raw
            && Self::parse_fields(raw, self.id).is_some_and(|o| o.same_data(self))
        {
            return raw.to_string();
        }
        self.canonical()
    }

    fn canonical(&self) -> String {
        let bit = match self.kind {
            Kind::Circle => 1,
            Kind::Slider(_) => 2,
            Kind::Spinner { .. } => 8,
            Kind::Hold { .. } => 128,
        };
        let flags = bit | (self.new_combo as i32) << 2 | (self.colour_skip as i32 & 7) << 4;
        let mut s = format!("{},{},{},{},{}", self.pos.x, self.pos.y, self.time, flags, self.hitsound);
        // Writing to a String cannot fail, so results are ignored below.
        match &self.kind {
            Kind::Circle => {}
            Kind::Spinner { end } | Kind::Hold { end } => {
                let _ = write!(s, ",{end}");
            }
            Kind::Slider(slider) => {
                write_slider(&mut s, slider, self.hitsound, self.sample.as_ref());
            }
        }
        if let Some(sample) = &self.sample {
            s.push(if matches!(self.kind, Kind::Hold { .. }) { ':' } else { ',' });
            let SampleInfo { normal_set, addition_set, index, volume, filename } = sample;
            let _ = write!(s, "{normal_set}:{addition_set}:{index}:{volume}:{filename}");
        }
        s
    }
}

fn parse_sample(s: &str) -> Option<SampleInfo> {
    let mut parts = s.splitn(5, ':');
    let normal_set = int(parts.next()?)?;
    let mut next = || parts.next().and_then(int).unwrap_or(0);
    let (addition_set, index, volume) = (next(), next(), next());
    let filename = parts.next().unwrap_or("").to_string();
    Some(SampleInfo { normal_set, addition_set, index, volume, filename })
}

fn parse_slider(f: &[&str]) -> Option<Slider> {
    let mut curve = CurveType::Catmull;
    let mut points = Vec::new();
    for part in f.get(5)?.split('|') {
        if let Some((x, y)) = part.split_once(':') {
            points.push(Point::new(int(x)?, int(y)?));
        } else {
            curve = match part.trim() {
                "L" => CurveType::Linear,
                "B" => CurveType::Bezier,
                "P" => CurveType::Perfect,
                "C" => CurveType::Catmull,
                _ => return None,
            };
        }
    }
    let slides = f.get(6).map_or(Some(1), |s| int(s))?;
    let length = f.get(7).map_or(Some(0.0), |s| float(s)).filter(|l| l.is_finite())?;
    let edge_sounds = match f.get(8) {
        Some(s) if !s.is_empty() => s.split('|').map(int).collect::<Option<_>>()?,
        _ => vec![],
    };
    let edge_sets = match f.get(9) {
        Some(s) if !s.is_empty() => s
            .split('|')
            .map(|e| {
                let (n, a) = e.split_once(':')?;
                Some((int(n)?, int(a)?))
            })
            .collect::<Option<_>>()?,
        _ => vec![],
    };
    Some(Slider { curve, points, slides, length, edge_sounds, edge_sets })
}

fn write_slider(s: &mut String, slider: &Slider, hitsound: i32, sample: Option<&SampleInfo>) {
    s.push(',');
    s.push(slider.curve.letter());
    for p in &slider.points {
        let _ = write!(s, "|{}:{}", p.x, p.y);
    }
    let _ = write!(s, ",{},{}", slider.slides, format(slider.length));
    if slider.edge_sounds.is_empty() && slider.edge_sets.is_empty() && sample.is_none() {
        return;
    }
    // Later fields are positional, so missing edges have to be written. They sound like
    // the slider itself.
    let edges = slider.slides.max(1) as usize + 1;
    let sounds = slider.edge_sounds.len().max(if slider.edge_sounds.is_empty() { edges } else { 0 });
    for i in 0..sounds {
        let sep = if i == 0 { ',' } else { '|' };
        let _ = write!(s, "{sep}{}", slider.edge_sounds.get(i).unwrap_or(&hitsound));
    }
    if slider.edge_sets.is_empty() && sample.is_none() {
        return;
    }
    let own_sets = sample.map_or((0, 0), |s| (s.normal_set, s.addition_set));
    let sets = if slider.edge_sets.is_empty() { edges } else { slider.edge_sets.len() };
    for i in 0..sets {
        let sep = if i == 0 { ',' } else { '|' };
        let (n, a) = slider.edge_sets.get(i).unwrap_or(&own_sets);
        let _ = write!(s, "{sep}{n}:{a}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> HitObject {
        HitObject::parse(line, ObjectId(0)).unwrap()
    }

    #[test]
    fn canonical_lines_need_no_raw_copy() {
        for line in [
            "109,211,6587,1,2,3:2:0:0:",
            "256,192,11200,8,12,12000,3:0:0:80:",
            "27,48,1382,6,0,P|70:34|168:19,2,135,2|2|2,3:2|3:2|3:2,0:0:0:0:",
            "10,20,300,2,0,L|50:20,1,40",
            "10,20,300,117,0,0:0:0:0:hit.wav",
            "64,192,500,128,0,900:0:0:0:0:",
        ] {
            let o = parse(line);
            assert!(o.raw.is_none(), "{line} -> {}", o.canonical());
            assert_eq!(o.to_line(), line);
        }
    }

    #[test]
    fn odd_lines_survive_until_edited() {
        let line = "100.7,50,1000,2,0,B|120:50.5,1,30.0000000000000012";
        let mut o = parse(line);
        assert_eq!(o.to_line(), line);
        o.translate(1, 0);
        assert_eq!(o.to_line(), "101,50,1000,2,0,B|121:50,1,30");
        o.translate(-1, 0);
        assert_eq!(o.to_line(), line);
    }

    #[test]
    fn edges_that_were_left_out_keep_their_sound() {
        let mut o = parse("10,20,300,2,8,L|50:20,1,40,,,3:2:0:0:");
        o.translate(1, 0);
        assert_eq!(o.to_line(), "11,20,300,2,8,L|51:20,1,40,8|8,3:2|3:2,3:2:0:0:");
    }

    #[test]
    fn spinner_moves_as_a_whole_in_time() {
        let mut o = parse("256,192,1000,12,0,2000,0:0:0:0:");
        o.shift_time(500);
        assert_eq!(o.to_line(), "256,192,1500,12,0,2500,0:0:0:0:");
    }

    #[test]
    fn rejects_garbage() {
        for line in ["", "// comment", "1,2,3", "a,b,c,1,0", "1,2,3,0,0", "1,2,3,2,0", "1,2,3,8,0"] {
            assert!(HitObject::parse(line, ObjectId(0)).is_none(), "{line}");
        }
    }
}
