//! `.osu` text to [`Beatmap`].

use super::{Beatmap, FileStyle, HitObject, ObjectId, Section, TimingPoint};
use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    /// Saving would corrupt such a file, so it is refused.
    NotUtf8,
    MissingHeader,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::NotUtf8 => "the file is not valid UTF-8 text",
            Self::MissingHeader => "the file does not start with \"osu file format\"",
        })
    }
}

impl std::error::Error for ParseError {}

impl Beatmap {
    pub fn parse(bytes: &[u8]) -> Result<Self, ParseError> {
        let text = std::str::from_utf8(bytes).map_err(|_| ParseError::NotUtf8)?;
        let (bom, text) = match text.strip_prefix('\u{feff}') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let style = FileStyle { bom, crlf: text.contains("\r\n"), final_newline: text.ends_with('\n') };
        let version = text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .and_then(|l| l.strip_prefix("osu file format v")?.trim().parse().ok())
            .ok_or(ParseError::MissingHeader)?;

        let mut map = Self {
            version,
            style,
            preamble: vec![],
            sections: vec![],
            timing_points: vec![],
            objects: vec![],
            unparsed_entries: 0,
            next_id: 0,
        };
        for line in text.lines() {
            map.read_line(line);
        }
        // Stable sorts on load. Both sorts keep the file order of simultaneous entries.
        map.timing_points.sort_by(|a, b| a.time.total_cmp(&b.time));
        map.objects.sort_by_key(|o| o.time);
        Ok(map)
    }

    fn read_line(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            self.sections.push(Section { header: line.to_string(), lines: vec![] });
            return;
        }
        let Some(section) = self.sections.last_mut() else {
            self.preamble.push(line.to_string());
            return;
        };
        let is_entry = !trimmed.is_empty() && !trimmed.starts_with("//");
        let parsed = match section.name() {
            "TimingPoints" if is_entry => TimingPoint::parse(line, self.next_id)
                .map(|p| {
                    self.next_id += 1;
                    self.timing_points.push(p);
                })
                .is_some(),
            "HitObjects" if is_entry => HitObject::parse(line, ObjectId(self.next_id))
                .map(|o| {
                    self.next_id += 1;
                    self.objects.push(o);
                })
                .is_some(),
            _ => {
                section.lines.push(line.to_string());
                return;
            }
        };
        if !parsed {
            section.lines.push(line.to_string());
            self.unparsed_entries += 1;
        }
    }
}
