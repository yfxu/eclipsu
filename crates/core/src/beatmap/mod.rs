//! In-memory beatmap model.
//!
//! Hit objects and timing points are fully typed. Every other section keeps its
//! original lines and is read through typed accessors, so data this program does
//! not understand (storyboards, unknown keys, comments) survives a save.

pub mod colours;
pub mod difficulty;
pub mod numbers;
pub mod objects;
pub mod parser;
pub mod path;
pub mod serializer;
pub mod setup;
pub mod stacking;
pub mod timing;

pub use difficulty::Difficulty;
pub use objects::{CurveType, HitObject, Kind, ObjectId, Point, SampleInfo, Slider};
pub use parser::ParseError;
pub use setup::Setup;
pub use timing::TimingPoint;

/// Byte-level properties of the source file, reproduced on save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStyle {
    pub bom: bool,
    pub crlf: bool,
    pub final_newline: bool,
}

#[derive(Clone, Debug)]
pub struct Section {
    /// Header line as written, e.g. `[General]`.
    pub header: String,
    /// All lines, except in `[TimingPoints]` and `[HitObjects]`, where this only
    /// holds lines that are not list entries (blank lines, comments, bad data).
    pub lines: Vec<String>,
}

impl Section {
    pub fn name(&self) -> &str {
        self.header.trim().trim_start_matches('[').trim_end_matches(']')
    }
}

#[derive(Clone, Debug)]
pub struct Beatmap {
    pub version: i32,
    pub style: FileStyle,
    /// Lines before the first section, including the version line.
    pub preamble: Vec<String>,
    pub sections: Vec<Section>,
    pub timing_points: Vec<TimingPoint>,
    /// Always sorted by start time.
    pub objects: Vec<HitObject>,
    /// Entries that could not be understood. They are kept and saved verbatim.
    pub unparsed_entries: usize,
    next_id: u32,
}

impl Beatmap {
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name() == name)
    }

    /// Reads the value of a `Key: value` line.
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.section(section)?.lines.iter().find_map(|line| {
            let (k, v) = line.split_once(':')?;
            (k.trim() == key).then_some(v.trim())
        })
    }

    pub fn get_f64(&self, section: &str, key: &str) -> Option<f64> {
        self.get(section, key)?.parse().ok().filter(|v: &f64| v.is_finite())
    }

    /// Sets a key, preserving how the line's separator was written.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let index = match self.sections.iter().position(|s| s.name() == section) {
            Some(i) => i,
            None => self.add_section(section),
        };
        let lines = &mut self.sections[index].lines;
        for line in lines.iter_mut() {
            if let Some((k, v)) = line.split_once(':')
                && k.trim() == key
            {
                let gap = &v[..v.len() - v.trim_start().len()];
                *line = format!("{k}:{gap}{value}");
                return;
            }
        }
        // Stable writes `Key: v` in General/Editor, `Key : v` in Colours, `Key:v` elsewhere.
        let sep = match section {
            "General" | "Editor" => ": ",
            "Colours" => " : ",
            _ => ":",
        };
        let at = lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |i| i + 1);
        lines.insert(at, format!("{key}{sep}{value}"));
    }

    /// Like `set`, but a new line goes to the top of its section.
    pub(crate) fn set_first(&mut self, section: &str, key: &str, value: &str) {
        let is_new = self.get(section, key).is_none();
        self.set(section, key, value);
        if is_new && let Some(s) = self.sections.iter_mut().find(|s| s.name() == section) {
            let added = s.lines.iter().rposition(|l| !l.trim().is_empty()).unwrap_or(0);
            s.lines[..=added].rotate_right(1);
        }
    }

    /// Removes all objects, and the breaks between them.
    pub(crate) fn clear_objects(&mut self) {
        self.objects.clear();
        for section in &mut self.sections {
            match section.name() {
                "Events" => section.lines.retain(|l| !is_break(l)),
                // Objects that could not be read.
                "HitObjects" => section.lines.retain(|l| l.trim().is_empty()),
                _ => {}
            }
        }
    }

    /// Start and end of every break, in milliseconds.
    pub fn breaks(&self) -> Vec<(f64, f64)> {
        self.section("Events").map_or(vec![], |s| s.lines.iter().filter_map(|l| read_break(l)).collect())
    }

    /// Replaces the breaks. Those that stay keep their lines.
    pub(crate) fn set_breaks(&mut self, breaks: &[(f64, f64)]) {
        let lines = self.events();
        let first = lines.iter().position(|l| is_break(l));
        let mut old: Vec<String> = lines.extract_if(.., |l| is_break(l)).collect();
        old.retain(|l| read_break(l).is_none_or(|b| breaks.contains(&b)));
        let unreadable: Vec<String> = old.extract_if(.., |l| read_break(l).is_none()).collect();
        let at = first
            .or_else(|| lines.iter().position(|l| l.trim() == "//Break Periods").map(|i| i + 1))
            .unwrap_or_else(|| lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |i| i + 1));
        let new = breaks.iter().map(|b| {
            let kept = old.iter().find(|l| read_break(l) == Some(*b)).cloned();
            kept.unwrap_or_else(|| format!("2,{},{}", b.0 as i64, b.1 as i64))
        });
        let new: Vec<String> = new.chain(unreadable).collect();
        lines.splice(at..at, new);
    }

    /// Replaces or adds the background image.
    pub(crate) fn set_background(&mut self, name: &str) {
        let lines = self.events();
        let line = format!("0,0,\"{name}\",0,0");
        if let Some(i) = lines.iter().position(|l| background_name(l).is_some()) {
            lines[i] = line;
            return;
        }
        let comment = lines.iter().position(|l| l.trim() == "//Background and Video events");
        lines.insert(comment.map_or(0, |i| i + 1), line);
    }

    fn events(&mut self) -> &mut Vec<String> {
        let index = match self.sections.iter().position(|s| s.name() == "Events") {
            Some(i) => i,
            None => self.add_section("Events"),
        };
        &mut self.sections[index].lines
    }

    /// The name of the background image.
    pub fn background(&self) -> Option<&str> {
        let names = self.section("Events")?.lines.iter().filter_map(|l| background_name(l));
        names.into_iter().find(|name| !name.is_empty())
    }

    pub fn mode(&self) -> i32 {
        self.get("General", "Mode").and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    pub fn stack_leniency(&self) -> f32 {
        self.get_f64("General", "StackLeniency").unwrap_or(0.7) as f32
    }

    pub fn difficulty(&self) -> Difficulty {
        Difficulty::read(self)
    }

    /// Issues an id for a new object. Ids are never reused and never saved.
    pub fn new_id(&mut self) -> ObjectId {
        let id = ObjectId(self.next_id);
        self.next_id += 1;
        id
    }

    pub fn index_of(&self, id: ObjectId) -> Option<usize> {
        self.objects.iter().position(|o| o.id == id)
    }
}

fn is_break(line: &str) -> bool {
    matches!(line.split(',').next().map(str::trim), Some("2" | "Break"))
}

fn read_break(line: &str) -> Option<(f64, f64)> {
    let mut times = line.split(',').skip(1).map(|t| t.trim().parse().ok().filter(|t: &f64| t.is_finite()));
    is_break(line).then_some((times.next()??, times.next()??))
}

fn background_name(line: &str) -> Option<&str> {
    let mut fields = line.splitn(3, ',');
    if !matches!(fields.next()?.trim(), "0" | "Background") {
        return None;
    }
    let name = fields.nth(1)?.trim();
    // Names in quotes can have commas.
    match name.strip_prefix('"') {
        Some(rest) => rest.split('"').next(),
        None => name.split(',').next().map(str::trim),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_background_image() {
        let background = |events: &str| {
            let map =
                Beatmap::parse(format!("osu file format v14\n\n[Events]\n{events}\n").as_bytes()).unwrap();
            map.background().map(str::to_string)
        };
        let video = "//Background and Video events\nVideo,0,\"a.avi\"\n";
        assert_eq!(background(&format!("{video}0,0,\"my, bg.jpg\",0,-50")).as_deref(), Some("my, bg.jpg"));
        assert_eq!(background("Background,0,bg.png , 0,0").as_deref(), Some("bg.png"));
        assert_eq!(background("0,0,\"\",0,0"), None);
        assert_eq!(background("2,100,200\nSample,1,0,\"x.wav\""), None);
    }
}
