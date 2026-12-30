//! Colours for the text of `.osu` files and storyboards. It follows the osu! wiki's page about
//! the file format.

use super::timing_window::{GREEN, RED};
use crate::layout::Colours;
use egui::Color32;
use std::ops::Range;

const HEADER: Color32 = Color32::from_rgb(0xff, 0x7a, 0xb8);
const KEY: Color32 = Color32::from_rgb(0x8c, 0xc8, 0xff);
const NUMBER: Color32 = Color32::from_rgb(0xb8, 0xd8, 0x9c);
const STRING: Color32 = Color32::from_rgb(0xe0, 0xa8, 0x80);
const COMMENT: Color32 = Color32::from_rgb(0x6c, 0x92, 0x60);
/// Times in milliseconds.
const TIME: Color32 = Color32::from_rgb(0xff, 0xd8, 0x70);
/// Places on the playfield.
const POSITION: Color32 = Color32::from_rgb(0x78, 0xd8, 0xd0);
/// Types and other flags.
const TYPE: Color32 = Color32::from_rgb(0xd0, 0x9c, 0xf0);
/// Hitsounds, sample sets and volumes.
const SOUND: Color32 = Color32::from_rgb(0xf0, 0x9c, 0x9c);

/// Longer lines stay plain, or drawing them would be slow.
const LONGEST: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// Before the first section.
    Start,
    Pairs,
    Metadata,
    Events,
    TimingPoints,
    Colours,
    HitObjects,
}

impl Section {
    /// The section that a line such as `[General]` starts.
    pub fn starting(line: &str) -> Option<Self> {
        let name = line.trim_end().strip_prefix('[')?.strip_suffix(']')?;
        Some(match name {
            "Metadata" => Self::Metadata,
            "Events" => Self::Events,
            "TimingPoints" => Self::TimingPoints,
            "Colours" => Self::Colours,
            "HitObjects" => Self::HitObjects,
            _ => Self::Pairs,
        })
    }
}

pub type Piece = (Range<usize>, Color32);

/// The coloured pieces of a line, in order and without gaps.
pub fn colours(theme: &Colours, section: Section, line: &str) -> Vec<Piece> {
    let whole = |colour| vec![(0..line.len(), theme.legible(colour))];
    if line.is_empty() || line.len() > LONGEST {
        return whole(theme.text);
    }
    if line.trim_start().starts_with("//") {
        return whole(COMMENT);
    }
    if Section::starting(line).is_some() {
        return whole(HEADER);
    }
    let found = match section {
        Section::Start => return whole(HEADER),
        Section::Pairs | Section::Metadata | Section::Colours => pair(theme, section, line),
        Section::Events => event(line),
        Section::TimingPoints => timing_point(line),
        Section::HitObjects => hit_object(line),
    };
    // Whatever is left is punctuation.
    let (mut pieces, mut end): (Vec<Piece>, _) = (vec![], 0);
    for (range, colour) in found.into_iter().filter(|f| !f.0.is_empty()) {
        if range.start > end {
            pieces.push((end..range.start, theme.dim));
        }
        end = range.end;
        pieces.push((range, theme.legible(colour)));
    }
    if end < line.len() {
        pieces.push((end..line.len(), theme.dim));
    }
    pieces
}

/// The places of the parts between commas. Those in quotes are left whole.
fn fields(line: &str, from: usize) -> Vec<Range<usize>> {
    let (mut fields, mut start, mut quoted) = (vec![], from, false);
    for (i, c) in line.bytes().enumerate().skip(from) {
        match c {
            b'"' => quoted = !quoted,
            b',' if !quoted => {
                fields.push(start..i);
                start = i + 1;
            }
            _ => {}
        }
    }
    fields.push(start..line.len());
    fields
}

fn is_number(text: &str) -> bool {
    text.trim().parse::<f64>().is_ok()
}

fn pair(theme: &Colours, section: Section, line: &str) -> Vec<Piece> {
    let Some(colon) = line.find(':') else { return vec![(0..line.len(), theme.text)] };
    let key = line[..colon].trim();
    let value = &line[colon + 1..];
    let mut pieces = vec![(0..colon, KEY)];
    let is_text = section == Section::Metadata && !matches!(key, "BeatmapID" | "BeatmapSetID");
    if section == Section::Colours {
        let mut parts = value.split(',').map(|p| p.trim().parse::<u8>().ok());
        let rgb = (parts.next().flatten(), parts.next().flatten(), parts.next().flatten());
        let colour = match rgb {
            (Some(r), Some(g), Some(b)) if theme.is_dark => readable(Color32::from_rgb(r, g, b)),
            (Some(r), Some(g), Some(b)) => Color32::from_rgb(r, g, b),
            _ => theme.text,
        };
        pieces.push((colon + 1..line.len(), colour));
    } else if !is_text && value.split(',').all(is_number) {
        let colour = if matches!(key, "Bookmarks" | "PreviewTime") { TIME } else { NUMBER };
        // Without colouring the commas, because there may be hundreds.
        pieces.push((colon + 1..line.len(), colour));
    } else {
        pieces.push((colon + 1..line.len(), STRING));
    }
    pieces
}

/// The colour itself, or a lighter one if it could hardly be read.
fn readable(c: Color32) -> Color32 {
    let brightness = (0.3 * f32::from(c.r()) + 0.59 * f32::from(c.g()) + 0.11 * f32::from(c.b())) / 255.0;
    c.lerp_to_gamma(Color32::WHITE, ((0.4 - brightness) / (1.0 - brightness)).max(0.0))
}

fn event(line: &str) -> Vec<Piece> {
    // Commands of a storyboard are indented.
    let indent = line.len() - line.trim_start_matches([' ', '_']).len();
    let fields = fields(line, indent);
    let kind = line[fields[0].clone()].trim();
    let is_time = |i: usize| match (indent > 0, kind) {
        // Loops have only a start.
        (true, "L") => i == 1,
        (true, _) => i == 2 || i == 3,
        (false, "2" | "Break") => i > 0,
        (false, "0" | "1" | "Background" | "Video" | "Sample") => i == 1,
        _ => false,
    };
    let colour = |i: usize, text: &str| match i {
        0 => TYPE,
        _ if text.starts_with('"') => STRING,
        _ if is_number(text) => {
            if is_time(i) {
                TIME
            } else {
                NUMBER
            }
        }
        _ => KEY,
    };
    fields.iter().enumerate().map(|(i, r)| (r.clone(), colour(i, line[r.clone()].trim()))).collect()
}

fn timing_point(line: &str) -> Vec<Piece> {
    let fields = fields(line, 0);
    let text = |i: usize| fields.get(i).map(|r| line[r.clone()].trim());
    let is_red = match text(6) {
        Some(flag) => flag == "1",
        None => !text(1).is_some_and(|b| b.starts_with('-')),
    };
    let line_colour = if is_red { RED } else { GREEN };
    let colours = [TIME, line_colour, NUMBER, SOUND, SOUND, SOUND, line_colour, TYPE];
    fields.iter().cloned().zip(colours).collect()
}

fn hit_object(line: &str) -> Vec<Piece> {
    const SLIDER: i32 = 2;
    const SPINNER: i32 = 8;
    const HOLD: i32 = 128;
    let fields = fields(line, 0);
    let kind = fields.get(3).and_then(|r| line[r.clone()].trim().parse::<i32>().ok()).unwrap_or(0);
    let mut pieces: Vec<Piece> =
        fields.iter().cloned().zip([POSITION, POSITION, TIME, TYPE, SOUND]).collect();
    for (i, range) in fields.iter().enumerate().skip(5) {
        let start = range.start;
        // Both parts of a field that is split in two.
        let mut split = |at: Option<usize>, first, second| {
            let at = at.map_or(range.end, |at| start + at);
            pieces.push((start..at, first));
            pieces.push(((at + 1).min(range.end)..range.end, second));
        };
        let text = &line[range.clone()];
        if kind & SLIDER != 0 && i < 10 {
            match i {
                5 => split(text.find('|'), TYPE, POSITION),
                6 | 7 => pieces.push((range.clone(), NUMBER)),
                _ => pieces.push((range.clone(), SOUND)),
            }
        } else if kind & SPINNER != 0 && i == 5 {
            pieces.push((range.clone(), TIME));
        } else if kind & HOLD != 0 && i == 5 {
            split(text.find(':'), TIME, SOUND);
        } else {
            // The name of a sound file comes after four numbers.
            split(text.match_indices(':').nth(3).map(|m| m.0), SOUND, STRING);
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::DARK;

    fn pieces(section: Section, line: &str) -> Vec<(&str, Color32)> {
        let pieces = colours(&DARK, section, line);
        let mut end = 0;
        for (range, _) in &pieces {
            assert_eq!(range.start, end, "gap or overlap in {line:?}");
            end = range.end;
        }
        assert_eq!(end, line.len(), "{line:?}");
        // Without the punctuation.
        pieces.into_iter().filter(|p| p.1 != DARK.dim).map(|(r, c)| (&line[r], c)).collect()
    }

    #[test]
    fn colours_what_the_fields_mean() {
        use Section::*;
        assert_eq!(Section::starting("[HitObjects] "), Some(HitObjects));
        assert_eq!(Section::starting("[Difficulty]"), Some(Pairs));
        assert_eq!(pieces(Start, "osu file format v14"), [("osu file format v14", HEADER)]);
        assert_eq!(pieces(Pairs, "Mode: 0"), [("Mode", KEY), (" 0", NUMBER)]);
        assert_eq!(pieces(Pairs, "SampleSet: Soft"), [("SampleSet", KEY), (" Soft", STRING)]);
        assert_eq!(pieces(Metadata, "Title:Re: 5"), [("Title", KEY), ("Re: 5", STRING)]);
        assert_eq!(pieces(Metadata, "Title:7"), [("Title", KEY), ("7", STRING)]);
        assert_eq!(pieces(Events, "//Break Periods"), [("//Break Periods", COMMENT)]);
        assert_eq!(pieces(Events, "2,100,200"), [("2", TYPE), ("100", TIME), ("200", TIME)]);
        let background = pieces(Events, "0,0,\"a,b.jpg\",0,5");
        assert_eq!(background[2..], [("\"a,b.jpg\"", STRING), ("0", NUMBER), ("5", NUMBER)]);
        assert_eq!(pieces(Events, " F,0,100,,0,1")[2], ("100", TIME));
        let orange = Color32::from_rgb(255, 128, 0);
        assert_eq!(pieces(Colours, "Combo1 : 255,128,0")[1], (" 255,128,0", orange));
        assert_ne!(pieces(Colours, "Combo2 : 0,0,0")[1].1, Color32::BLACK, "it can be read");
        assert_eq!(pieces(TimingPoints, "0,400,4,2,1,60,1,0")[1], ("400", RED));
        assert_eq!(pieces(TimingPoints, "10,-50,4,2,1,60,0,0")[1], ("-50", GREEN));
        assert_eq!(pieces(TimingPoints, "10,-50")[1], ("-50", GREEN));
    }

    #[test]
    fn colours_hit_objects_by_type() {
        let show = |line| pieces(Section::HitObjects, line)[3..].to_vec();
        let circle = show("256,192,11000,21,2,0:0:0:0:a.wav");
        assert_eq!(circle, [("21", TYPE), ("2", SOUND), ("0:0:0:0", SOUND), ("a.wav", STRING)]);
        assert_eq!(show("256,192,11200,8,12,12000,3:0:0:80:")[2], ("12000", TIME));
        assert_eq!(show("1,192,11200,128,0,12000:0:0:0:0:")[2..], [("12000", TIME), ("0:0:0:0:", SOUND)]);
        let slider = show("100,100,12600,6,1,B|200:200|250:200,2,310.123,2|1|2,0:0|0:0|0:2,0:0:0:0:");
        assert_eq!(slider[2..4], [("B", TYPE), ("200:200|250:200", POSITION)]);
        assert_eq!(slider[4..7], [("2", NUMBER), ("310.123", NUMBER), ("2|1|2", SOUND)]);
    }

    #[test]
    fn broken_lines_are_shown_whole() {
        let sections = [Section::Pairs, Section::Metadata, Section::Events, Section::TimingPoints];
        for section in sections.into_iter().chain([Section::Colours, Section::HitObjects]) {
            for line in ["", ",", "a", ":", "1,2,3,2,", "1,2,3,2,0,|", "ü,\"ü,ü", "1,1,1,128,0,:", " ,,"] {
                pieces(section, line);
            }
        }
    }
}
