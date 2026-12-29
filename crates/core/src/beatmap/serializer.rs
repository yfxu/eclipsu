//! [`Beatmap`] to `.osu` text.

use super::Beatmap;

impl Beatmap {
    pub fn serialize(&self) -> String {
        let eol = if self.style.crlf { "\r\n" } else { "\n" };
        let mut out = String::with_capacity(4096 + self.objects.len() * 48);
        if self.style.bom {
            out.push('\u{feff}');
        }
        let mut push = |line: &str| {
            out.push_str(line);
            out.push_str(eol);
        };
        self.preamble.iter().for_each(|l| push(l));

        let (mut wrote_timing, mut wrote_objects) = (false, false);
        for section in &self.sections {
            push(&section.header);
            match section.name() {
                "TimingPoints" if !wrote_timing => {
                    self.timing_points.iter().for_each(|p| push(&p.to_line()));
                    wrote_timing = true;
                }
                "HitObjects" if !wrote_objects => {
                    self.objects.iter().for_each(|o| push(&o.to_line()));
                    wrote_objects = true;
                }
                _ => {}
            }
            section.lines.iter().for_each(|l| push(l));
        }
        if !wrote_timing && !self.timing_points.is_empty() {
            push("");
            push("[TimingPoints]");
            self.timing_points.iter().for_each(|p| push(&p.to_line()));
        }
        if !wrote_objects && !self.objects.is_empty() {
            push("");
            push("[HitObjects]");
            self.objects.iter().for_each(|o| push(&o.to_line()));
        }
        if !self.style.final_newline {
            out.truncate(out.len() - eol.len());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "osu file format v14\r\n\r\n[General]\r\nMode: 0\r\nFutureKey: kept\r\n\r\n\
        [Difficulty]\r\nCircleSize:4\r\n\r\n[Mystery]\r\nanything, at all\r\n\r\n\
        [TimingPoints]\r\n0,500,4,2,1,60,1,0\r\n100,NaN,4,2,1,60,0,0\r\n\r\n\r\n\
        [HitObjects]\r\n10,20,100,5,0,0:0:0:0:\r\nnonsense\r\n";

    #[test]
    fn keeps_unknown_content() {
        let map = Beatmap::parse(MAP.as_bytes()).unwrap();
        assert_eq!(map.serialize(), MAP);
        assert_eq!(map.unparsed_entries, 1);
    }

    #[test]
    fn keeps_bom_line_endings_and_missing_final_newline() {
        let text = format!("\u{feff}{}", MAP.replace("\r\n", "\n").trim_end());
        assert_eq!(Beatmap::parse(text.as_bytes()).unwrap().serialize(), text);
    }

    #[test]
    fn setting_a_key_changes_only_that_line() {
        let mut map = Beatmap::parse(MAP.as_bytes()).unwrap();
        map.set("General", "Mode", "3");
        map.set("Difficulty", "ApproachRate", "9");
        let expected =
            MAP.replace("Mode: 0", "Mode: 3").replace("CircleSize:4", "CircleSize:4\r\nApproachRate:9");
        assert_eq!(map.serialize(), expected);
    }

    #[test]
    fn rejects_unusable_files() {
        use crate::beatmap::ParseError;
        assert_eq!(Beatmap::parse(b"hello").unwrap_err(), ParseError::MissingHeader);
        assert_eq!(Beatmap::parse(b"").unwrap_err(), ParseError::MissingHeader);
        assert_eq!(Beatmap::parse(b"osu file format v14\n\xff").unwrap_err(), ParseError::NotUtf8);
    }
}
