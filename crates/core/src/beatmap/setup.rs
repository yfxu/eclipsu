//! The settings of stable's song setup window.

use super::colours::Rgb;
use super::numbers::format;
use super::{Beatmap, Section};

pub const MAX_COLOURS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub artist: String,
    pub romanised_artist: String,
    pub title: String,
    pub romanised_title: String,
    pub creator: String,
    /// Name of the difficulty.
    pub version: String,
    pub source: String,
    pub tags: String,

    pub hp: f64,
    pub cs: f64,
    pub ar: f64,
    pub od: f64,
    pub slider_multiplier: f64,
    pub tick_rate: f64,
    pub stack_leniency: f64,

    /// `None` uses the default colours.
    pub colours: Option<Vec<Rgb>>,

    /// 0 is off, then normal, half and double speed.
    pub countdown: i32,
    pub widescreen: bool,
    pub letterbox: bool,
    pub epilepsy_warning: bool,
}

/// The section names in the order stable writes them.
const ORDER: [&str; 8] =
    ["General", "Editor", "Metadata", "Difficulty", "Events", "TimingPoints", "Colours", "HitObjects"];

impl Beatmap {
    /// Adds an empty section where stable expects it and returns its index.
    pub(super) fn add_section(&mut self, name: &str) -> usize {
        let rank = |name: &str| ORDER.iter().position(|o| *o == name);
        let own = rank(name);
        let at = own
            .and_then(|own| self.sections.iter().position(|s| rank(s.name()).is_some_and(|r| r > own)))
            .unwrap_or(self.sections.len());
        // The empty line separates it from the next section.
        let lines = if at < self.sections.len() { vec![String::new()] } else { vec![] };
        self.sections.insert(at, Section { header: format!("[{name}]"), lines });
        at
    }

    /// A copy without objects and timing points.
    pub(crate) fn only_settings(&self) -> Self {
        Self {
            version: self.version,
            style: self.style.clone(),
            preamble: vec![],
            sections: self.sections.clone(),
            timing_points: vec![],
            objects: vec![],
            unparsed_entries: 0,
            next_id: 0,
        }
    }

    /// Replaces, adds or removes a section.
    pub(crate) fn replace_section(&mut self, name: &str, new: Option<Section>) {
        let found = self.sections.iter().position(|s| s.name() == name);
        match (found, new) {
            (Some(i), Some(new)) => self.sections[i] = new,
            (Some(i), None) => drop(self.sections.remove(i)),
            (None, Some(new)) => {
                let i = self.add_section(name);
                self.sections[i] = new;
            }
            (None, None) => {}
        }
    }

    /// Removes a key. A section that this leaves empty is removed as well.
    pub(crate) fn remove(&mut self, section: &str, key: &str) {
        let Some(i) = self.sections.iter().position(|s| s.name() == section) else { return };
        let lines = &mut self.sections[i].lines;
        let before = lines.len();
        lines.retain(|l| l.split_once(':').is_none_or(|(k, _)| k.trim() != key));
        if lines.len() < before && lines.iter().all(|l| l.trim().is_empty()) {
            self.sections.remove(i);
        }
    }

    /// The file name stable gives this difficulty.
    pub fn file_name(&self) -> String {
        let get = |key| self.get("Metadata", key).unwrap_or("");
        let (artist, title) = (get("Artist"), get("Title"));
        let name = format!("{artist} - {title} ({}) [{}].osu", get("Creator"), get("Version"));
        // Not allowed in names on Windows.
        name.chars().filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c)).collect()
    }

    pub fn setup(&self) -> Setup {
        let text = |key| self.get("Metadata", key).unwrap_or("").to_string();
        let unicode = |key, fallback| {
            // Old formats have only the romanised name.
            Some(text(key)).filter(|t| !t.is_empty()).unwrap_or_else(|| text(fallback))
        };
        let general = |key| self.get("General", key).and_then(|v| v.parse::<i32>().ok());
        let on = |key| general(key).is_some_and(|v| v != 0);
        let d = self.difficulty();
        Setup {
            artist: unicode("ArtistUnicode", "Artist"),
            romanised_artist: text("Artist"),
            title: unicode("TitleUnicode", "Title"),
            romanised_title: text("Title"),
            creator: text("Creator"),
            version: text("Version"),
            source: text("Source"),
            tags: text("Tags"),
            hp: d.hp,
            cs: d.cs,
            ar: d.ar,
            od: d.od,
            slider_multiplier: d.slider_multiplier,
            tick_rate: d.tick_rate,
            stack_leniency: self.get_f64("General", "StackLeniency").unwrap_or(0.7),
            colours: self.custom_colours(),
            countdown: general("Countdown").unwrap_or(1),
            widescreen: on("WidescreenStoryboard"),
            letterbox: on("LetterboxInBreaks"),
            epilepsy_warning: on("EpilepsyWarning"),
        }
    }

    /// Writes the settings that differ between `old` and `new`. All other lines stay as
    /// they are.
    pub(crate) fn change_setup(&mut self, old: &Setup, new: &Setup) {
        let texts = [
            ("ArtistUnicode", &old.artist, &new.artist),
            ("Artist", &old.romanised_artist, &new.romanised_artist),
            ("TitleUnicode", &old.title, &new.title),
            ("Title", &old.romanised_title, &new.romanised_title),
            ("Creator", &old.creator, &new.creator),
            ("Version", &old.version, &new.version),
            ("Source", &old.source, &new.source),
            ("Tags", &old.tags, &new.tags),
        ];
        for (key, _, value) in texts.into_iter().filter(|(_, old, new)| old != new) {
            // A line break would end the value and start another line in the file.
            let value = value.split(['\r', '\n']).collect::<Vec<_>>().join(" ");
            self.set("Metadata", key, value.trim());
        }
        let numbers = [
            ("Difficulty", "HPDrainRate", old.hp, new.hp),
            ("Difficulty", "CircleSize", old.cs, new.cs),
            ("Difficulty", "OverallDifficulty", old.od, new.od),
            ("Difficulty", "ApproachRate", old.ar, new.ar),
            ("Difficulty", "SliderMultiplier", old.slider_multiplier, new.slider_multiplier),
            ("Difficulty", "SliderTickRate", old.tick_rate, new.tick_rate),
            ("General", "StackLeniency", old.stack_leniency, new.stack_leniency),
        ];
        let ar = self.difficulty().ar;
        for (section, key, _, value) in numbers.into_iter().filter(|(_, _, old, new)| old != new) {
            self.set(section, key, &format(value));
        }
        if old.ar == new.ar && self.difficulty().ar != ar {
            // Old formats use the overall difficulty for it, which must not change it.
            self.set("Difficulty", "ApproachRate", &format(ar));
        }
        let flags = [
            ("Countdown", old.countdown, new.countdown),
            ("WidescreenStoryboard", old.widescreen.into(), new.widescreen.into()),
            ("LetterboxInBreaks", old.letterbox.into(), new.letterbox.into()),
            ("EpilepsyWarning", old.epilepsy_warning.into(), new.epilepsy_warning.into()),
        ];
        for (key, _, value) in flags.into_iter().filter(|(_, old, new)| old != new) {
            self.set("General", key, &value.to_string());
        }
        if old.colours != new.colours {
            let colours = new.colours.as_deref().unwrap_or_default();
            for i in 0..MAX_COLOURS {
                let key = format!("Combo{}", i + 1);
                match colours.get(i) {
                    Some([r, g, b]) => self.set("Colours", &key, &format!("{r},{g},{b}")),
                    None => self.remove("Colours", &key),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "osu file format v14\r\n\r\n[General]\r\nStackLeniency: 0.70\r\nMode: 0\r\n\r\n\
        [Metadata]\r\nTitle:Song\r\nTitleUnicode:\u{6b4c}\r\nArtist:A\r\nArtistUnicode:A\r\nCreator:me\r\n\
        Version:Hard\r\nSource:\r\nTags:x y\r\nBeatmapID:5\r\n\r\n[Difficulty]\r\nHPDrainRate:5\r\n\
        CircleSize:4\r\nOverallDifficulty:7.0\r\nApproachRate:9\r\nSliderMultiplier:1.79999995231628\r\n\
        SliderTickRate:1\r\n\r\n[TimingPoints]\r\n0,500,4,2,1,60,1,0\r\n\r\n\r\n[HitObjects]\r\n\
        10,20,100,5,0,0:0:0:0:\r\n";

    fn changed(map: &str, by: impl FnOnce(&mut Setup)) -> String {
        let mut map = Beatmap::parse(map.as_bytes()).unwrap();
        let old = map.setup();
        let mut new = old.clone();
        by(&mut new);
        map.change_setup(&old, &new);
        assert_eq!(map.setup(), new, "reads back what was written");
        map.serialize()
    }

    #[test]
    fn only_changed_lines_are_written() {
        assert_eq!(changed(MAP, |_| {}), MAP);
        let got = changed(MAP, |s| {
            s.version = "Insane".into();
            s.cs = 4.2;
            s.source = "Game: The Song".into();
            s.epilepsy_warning = true;
        });
        let expected = MAP
            .replace("Version:Hard", "Version:Insane")
            .replace("CircleSize:4", "CircleSize:4.2")
            .replace("Source:", "Source:Game: The Song")
            .replace("Mode: 0", "Mode: 0\r\nEpilepsyWarning: 1");
        assert_eq!(got, expected);
    }

    #[test]
    fn colours_get_their_section_and_lose_it_again() {
        let colours = Some(vec![[255, 0, 1], [2, 3, 4]]);
        let with = changed(MAP, |s| s.colours = colours);
        let section = "[Colours]\r\nCombo1 : 255,0,1\r\nCombo2 : 2,3,4\r\n\r\n[HitObjects]";
        assert_eq!(with, MAP.replace("[HitObjects]", section));
        assert_eq!(changed(&with, |s| s.colours = None), MAP);
        // Other colours are kept.
        let border = with.replace("Combo1", "SliderBorder : 1,1,1\r\nCombo1");
        let without = changed(&border, |s| s.colours = None);
        assert!(without.contains("[Colours]\r\nSliderBorder : 1,1,1\r\n\r\n[HitObjects]"), "{without}");
    }

    #[test]
    fn line_breaks_cannot_add_lines() {
        let mut map = Beatmap::parse(MAP.as_bytes()).unwrap();
        let old = map.setup();
        let new = Setup { tags: "a\r\n[HitObjects]\nb".into(), ..old.clone() };
        map.change_setup(&old, &new);
        assert_eq!(map.setup().tags, "a  [HitObjects] b");
        assert_eq!(map.sections.len(), 5);
    }

    #[test]
    fn overall_difficulty_leaves_the_approach_rate_of_old_maps_alone() {
        let old = MAP.replace("ApproachRate:9\r\n", "");
        let got = changed(&old, |s| s.od = 3.0);
        assert!(got.contains("OverallDifficulty:3\r\n") && got.contains("ApproachRate:7\r\n"), "{got}");
    }
}
