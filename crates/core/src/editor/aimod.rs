//! Checks for common mistakes, after stable's AiMod. The messages are those on the osu!
//! wiki's AiMod page that apply to osu!standard and have a clear rule. Where the wiki gives no
//! exact limit, docs/COMPATIBILITY.md says what was assumed.

use super::hitsounds::edge_count;
use super::{Derived, Editor, timestamp};
use crate::beatmap::path::Vec2;
use crate::beatmap::{Beatmap, HitObject, ObjectId, TimingPoint, timing};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Compose,
    Design,
    Timing,
    Meta,
    Mapset,
}

impl Tab {
    pub const ALL: [Self; 5] = [Self::Compose, Self::Design, Self::Timing, Self::Meta, Self::Mapset];

    pub fn name(self) -> &'static str {
        match self {
            Self::Compose => "Compose",
            Self::Design => "Design",
            Self::Timing => "Timing",
            Self::Meta => "Meta",
            Self::Mapset => "Mapset",
        }
    }
}

macro_rules! checks {
    ($($name:ident $id:literal $tab:ident $error:literal $about:literal;)*) => {
        /// A kind of message, which can be hidden.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Check { $($name),* }

        impl Check {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            /// A name for the settings file, which never changes.
            pub fn id(self) -> &'static str {
                match self { $(Self::$name => $id),* }
            }

            pub fn tab(self) -> Tab {
                match self { $(Self::$name => Tab::$tab),* }
            }

            /// Whether stable shows it as an error and not only as a warning.
            pub fn is_error(self) -> bool {
                match self { $(Self::$name => $error),* }
            }

            /// What this kind is about, for the list of hidden ones.
            pub fn about(self) -> &'static str {
                match self { $(Self::$name => $about),* }
            }
        }
    };
}

checks! {
    SameTime "same_time" Compose true "Objects at the same time";
    TooClose "too_close" Compose true "Objects less than 10 ms apart";
    Unsnapped "unsnapped" Compose false "Objects that are not snapped";
    EndUnsnapped "end_unsnapped" Compose false "Ends that are not snapped";
    Offscreen "offscreen" Compose false "Objects that are offscreen";
    EndOffscreen "end_offscreen" Compose false "Ends that are offscreen";
    SpacingShort "spacing_short" Compose false "Objects too close for distance snap";
    SpacingLong "spacing_long" Compose false "Objects too far for distance snap";
    SpinnerCombo "spinner_combo" Compose false "Spinners without new combo";
    SpinnerLate "spinner_late" Compose true "Spinners that appear after later objects";
    NoHitsounds "no_hitsounds" Compose true "No hitsounds";
    NoBackground "no_background" Design true "No background image";
    MissingFile "missing_file" Design true "Missing files";
    LargeBackground "large_background" Design false "Background image that is too large";
    SameLine "same_line" Timing false "Timing lines at the same time";
    AllQuiet "all_quiet" Timing true "All timing lines below 5% volume";
    SomeQuiet "some_quiet" Timing false "Some timing lines below 5% volume";
    KiaiShort "kiai_short" Timing false "Kiai shorter than 15 seconds";
    KiaiLong "kiai_long" Timing false "Too much kiai";
    KiaiUnsnapped "kiai_unsnapped" Timing false "Kiai that does not start on the beat";
    KiaiEndUnsnapped "kiai_end_unsnapped" Timing false "Kiai that does not end on the beat";
    KiaiEndless "kiai_endless" Timing false "Kiai without an end";
    NoPreview "no_preview" Timing false "No preview point";
    MapLong "map_long" Timing false "Map longer than 6 minutes";
    MapShort "map_short" Timing false "Map shorter than 45 seconds";
    SongLong "song_long" Timing false "Song much longer than the map";
    BitrateHigh "bitrate_high" Timing false "Audio bitrate above 192 kbps";
    BitrateLow "bitrate_low" Timing false "Audio bitrate below 128 kbps";
    StackLeniency "stack_leniency" Meta false "Unusual stack leniency";
    RomanisedArtist "romanised_artist" Meta false "Romanised artist with other characters";
    RomanisedTitle "romanised_title" Meta false "Romanised title with other characters";
    DrainShort "drain_short" Meta true "Drain time below 30 seconds";
    DiffersUnicodeArtist "differs_unicode_artist" Mapset false "Different artists";
    DiffersArtist "differs_artist" Mapset false "Different romanised artists";
    DiffersUnicodeTitle "differs_unicode_title" Mapset false "Different titles";
    DiffersTitle "differs_title" Mapset false "Different romanised titles";
    DiffersSource "differs_source" Mapset false "Different sources";
    DiffersTags "differs_tags" Mapset false "Different tags";
    DiffersTiming "differs_timing" Mapset false "Different red lines";
    DiffersAudio "differs_audio" Mapset false "Different audio files";
    DiffersLeadIn "differs_lead_in" Mapset false "Different audio lead-ins";
    DiffersCountdown "differs_countdown" Mapset false "Different countdowns";
    DiffersLetterbox "differs_letterbox" Mapset false "Different letterbox settings";
    DiffersPreview "differs_preview" Mapset false "Different preview points";
    PackageLarge "package_large" Mapset false "Package too large to upload";
    OneDifficulty "one_difficulty" Mapset false "Only one difficulty";
    NoEasy "no_easy" Mapset false "No Easy or Normal difficulty";
    NoHard "no_hard" Mapset false "Insane without Hard";
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub check: Check,
    pub text: String,
    /// Where to go. `None` if it is about the whole map.
    pub time: Option<f64>,
    pub objects: Vec<ObjectId>,
    /// The timestamp to show, or `General`.
    pub place: String,
}

/// What the checks need to know about the files of the map.
#[derive(Default)]
pub struct Facts {
    /// Files that the map names but that do not exist.
    pub missing: Vec<String>,
    pub background_size: Option<(u32, u32)>,
    /// In kbps. `None` for songs that are no MP3.
    pub bitrate: Option<f64>,
    pub song_length: Option<f64>,
    /// The other difficulties in the folder.
    pub others: Vec<Beatmap>,
    /// Size of all files in bytes.
    pub folder_size: u64,
}

/// Those in stable. This editor also has 1/24 and 1/32.
const DIVISORS: [u32; 5] = [16, 12, 9, 7, 5];
/// The screen in 4:3, in osu! pixels.
const SCREEN: (Vec2, Vec2) = (Vec2::new(-64.0, -56.0), Vec2::new(576.0, 424.0));
/// How long before its start a spinner appears, in milliseconds.
const SPINNER_FADE_IN: f64 = 400.0;
/// How far a distance may be from the snapped one.
const SPACING_TOLERANCE: f32 = 0.1;
/// The same in osu! pixels, for short distances. Positions are whole pixels.
const SPACING_PIXELS: f32 = 3.0;

fn is_on_tick(reds: &[TimingPoint], time: f64) -> bool {
    // Times are cut to whole milliseconds, so the tick is up to 1 ms later. Another one is
    // allowed in both directions, because pasting and other programs round differently.
    let near = |tick: f64| (tick - time - 0.5).abs() <= 1.5;
    // A time just before a red line can belong to it.
    [time, time + 1.5].into_iter().filter_map(|t| timing::grid_at(reds, t)).any(|g| {
        near(g.end)
            || DIVISORS.iter().any(|&d| {
                let step = g.beat_length / f64::from(d);
                near(g.offset + ((time + 0.5 - g.offset) / step).round() * step)
            })
    })
}

/// Start and end of every kiai section. The end is `None` if it never stops.
fn kiai_sections(points: &[TimingPoint]) -> Vec<(f64, Option<f64>)> {
    let mut sections: Vec<(f64, Option<f64>)> = vec![];
    for (i, p) in points.iter().enumerate() {
        // Of several lines at the same time, the last one counts.
        if points.get(i + 1).is_some_and(|next| next.time == p.time) {
            continue;
        }
        let is_on = sections.last().is_some_and(|s| s.1.is_none());
        match (is_on, p.is_kiai()) {
            (false, true) => sections.push((p.time, None)),
            (true, false) => sections.last_mut().into_iter().for_each(|s| s.1 = Some(p.time)),
            _ => {}
        }
    }
    sections
}

struct Messages(Vec<Message>);

impl Messages {
    fn general(&mut self, check: Check, text: impl Into<String>) {
        let place = "General".into();
        self.0.push(Message { check, text: text.into(), time: None, objects: vec![], place });
    }

    fn at(&mut self, check: Check, time: f64, text: &str) {
        let place = format!("{} -", timestamp(time));
        self.0.push(Message { check, text: text.into(), time: Some(time), objects: vec![], place });
    }

    fn about(&mut self, check: Check, objects: &[(&HitObject, &Derived)], text: &str) {
        let time = f64::from(objects[0].0.time);
        let numbers: Vec<String> = objects.iter().map(|(_, d)| d.combo.number.max(1).to_string()).collect();
        let place = format!("{} ({}) -", timestamp(time), numbers.join(","));
        let objects = objects.iter().map(|(o, _)| o.id).collect();
        self.0.push(Message { check, text: text.into(), time: Some(time), objects, place });
    }
}

impl Editor {
    /// Runs all checks. Distance snap is only checked if `spacing` is set, as in stable.
    pub fn check(&self, facts: &Facts, spacing: bool) -> Vec<Message> {
        let mut out = Messages(vec![]);
        self.check_objects(&mut out, spacing);
        self.check_design(&mut out, facts);
        self.check_timing(&mut out, facts);
        self.check_meta(&mut out);
        self.check_mapset(&mut out, facts);
        out.0
    }

    fn check_objects(&self, out: &mut Messages, spacing: bool) {
        // Only these matter for the beat. Large maps have thousands of green lines.
        let usable = self.map.timing_points.iter().filter(|p| p.is_usable_red());
        let reds: Vec<TimingPoint> = usable.cloned().collect();
        let radius = self.difficulty.visible_radius();
        let preempt = self.difficulty.preempt();
        let offscreen = |p: Vec2, d: &Derived| {
            let p = p + Vec2::new(d.stack_offset, d.stack_offset);
            let (low, high) = SCREEN;
            p.x - radius < low.x || p.y - radius < low.y || p.x + radius > high.x || p.y + radius > high.y
        };
        let objects: Vec<(&HitObject, &Derived)> = self.objects().collect();
        for (i, &(o, d)) in objects.iter().enumerate() {
            let this = [(o, d)];
            let start = f64::from(o.time);
            if let Some(&next) = objects.get(i + 1) {
                let pair = [(o, d), next];
                if next.0.time == o.time {
                    out.about(Check::SameTime, &pair, "These two objects exist at the same point in time!");
                } else if f64::from(next.0.time) - d.end_time < 10.0 {
                    out.about(Check::TooClose, &pair, "These two objects are less than 10 ms apart!");
                }
                if spacing {
                    self.check_spacing(out, i + 1, next);
                }
            }
            if !reds.is_empty() {
                if !is_on_tick(&reds, start) {
                    out.about(Check::Unsnapped, &this, "Object isn't snapped!");
                }
                let end = self.slider_duration(o).map_or(d.end_time, |duration| start + duration);
                if d.end_time > start && !is_on_tick(&reds, end) {
                    out.about(Check::EndUnsnapped, &this, "Object's end is not snapped!");
                }
            }
            if o.is_spinner() {
                if !o.new_combo {
                    out.about(Check::SpinnerCombo, &this, "Spinners must have a new combo.");
                }
                let appears = start - SPINNER_FADE_IN;
                if objects.get(i + 1).is_some_and(|n| f64::from(n.0.time) - preempt < appears) {
                    let text = "This spinner appears onscreen later than objects which follow it.";
                    out.about(Check::SpinnerLate, &this, text);
                }
                continue;
            }
            if offscreen(o.pos.into(), d) {
                out.about(Check::Offscreen, &this, "Object is offscreen!");
            }
            if d.path.as_ref().is_some_and(|p| offscreen(p.end(), d)) {
                out.about(Check::EndOffscreen, &this, "Object's end is offscreen!");
            }
        }
        const ADDITIONS: i32 = 2 | 4 | 8;
        let is_hitsounded = |o: &HitObject| {
            let edges = o.slider().is_some_and(|s| {
                s.edge_sounds.iter().take(edge_count(s)).any(|sounds| sounds & ADDITIONS != 0)
            });
            o.hitsound & ADDITIONS != 0 || edges
        };
        if !self.map.objects.is_empty() && !self.map.objects.iter().any(is_hitsounded) {
            let text = "There are no hitsounds on any objects. Hitsounds are required for rankable beatmaps.";
            out.general(Check::NoHitsounds, text);
        }
    }

    /// Compares the distance to the object before with that of distance snap. As in stable,
    /// this is not done between combos.
    fn check_spacing(&self, out: &mut Messages, index: usize, this: (&HitObject, &Derived)) {
        let (o, d) = this;
        if o.is_spinner() || d.combo.number <= 1 {
            return;
        }
        let Some((from, expected)) = self.snapped_from(index - 1, o.time) else { return };
        let actual = Vec2::from(o.pos).distance(from);
        let allowed = (expected * SPACING_TOLERANCE).max(SPACING_PIXELS);
        if actual < expected - allowed {
            out.about(Check::SpacingShort, &[this], "This object is too close to the previous object.");
        } else if actual > expected + allowed {
            out.about(Check::SpacingLong, &[this], "This object is too far from the previous object.");
        }
    }

    fn check_design(&self, out: &mut Messages, facts: &Facts) {
        if self.map.background().is_none() {
            out.general(Check::NoBackground, "Your beatmap has no background image.");
        }
        for name in &facts.missing {
            out.general(Check::MissingFile, format!("File missing: {name}"));
        }
        if facts.background_size.is_some_and(|(w, h)| w > 2560 || h > 1440) {
            out.general(Check::LargeBackground, "Background image is larger than 2560x1440.");
        }
    }

    /// From the start of the first object to the end of the last one.
    fn played(&self) -> Option<(f64, f64)> {
        let first = f64::from(self.map.objects.first()?.time);
        Some((first, self.derived.iter().map(|d| d.end_time).fold(first, f64::max)))
    }

    fn check_timing(&self, out: &mut Messages, facts: &Facts) {
        let points = &self.map.timing_points;
        let (first, last) = self.played().unwrap_or((0.0, 0.0));
        let length = last - first;
        if length > 6.0 * 60_000.0 {
            let text = "This beatmap is over 6 minutes long. Consider shortening it if it's not a \
                        marathon-style map.";
            out.general(Check::MapLong, text);
        } else if length < 45_000.0 {
            let text = "Your beatmap is shorter than 45 seconds. Consider making it longer.";
            out.general(Check::MapShort, text);
        }
        if let Some(kbps) = facts.bitrate {
            // The value is calculated from the size, which includes a little more than sound.
            if kbps > 192.0 * 1.02 {
                let text = "Audio bitrate is higher than 192 kbps. Consider recompressing to CBR 192 kbps or \
                            VBR ~1.0.";
                out.general(Check::BitrateHigh, text);
            } else if kbps < 128.0 * 0.98 {
                let text = "Audio bitrate is lower than 128 kbps. Consider finding a better quality source.";
                out.general(Check::BitrateLow, text);
            }
        }
        if length > 0.0 && facts.song_length.is_some_and(|song| last < song * 0.8) {
            let text = "The mp3 you are using is a lot longer than the part which is mapped. Consider \
                        cropping it to reduce filesize.";
            out.general(Check::SongLong, text);
        }
        if self.map.get_f64("General", "PreviewTime").is_none_or(|t| t < 0.0) {
            let text = "A preview point for this map is not set. Consider setting one from the Timing menu.";
            out.general(Check::NoPreview, text);
        }

        for (i, p) in points.iter().enumerate() {
            let same = |other: &&TimingPoint| other.time == p.time && other.uninherited == p.uninherited;
            // Said once for each group.
            let before = points[..i].iter().rev().take_while(|o| o.time == p.time).filter(same).count();
            if before == 1 {
                out.at(Check::SameLine, p.time, "Two timing points exist at the same time!");
            }
        }
        let quiet = points.iter().filter(|p| p.volume < 5).count();
        if quiet > 0 && quiet == points.len() {
            out.general(Check::AllQuiet, "All timing sections have a volume below 5%.");
        } else if quiet > 0 {
            let text = format!("{quiet} out of {} timing sections have a volume below 5%.", points.len());
            out.general(Check::SomeQuiet, text);
        }

        let reds: Vec<TimingPoint> = points.iter().filter(|p| p.is_usable_red()).cloned().collect();
        let sections = kiai_sections(points);
        let mut total = 0.0;
        for &(from, to) in &sections {
            if !reds.is_empty() && !is_on_tick(&reds, from) {
                out.at(Check::KiaiUnsnapped, from, "Kiai isn't snapped!");
            }
            total += (to.unwrap_or(last).min(last) - from.max(first)).max(0.0);
            let Some(to) = to else {
                out.at(Check::KiaiEndless, from, "Kiai needs an end time point.");
                continue;
            };
            if !reds.is_empty() && !is_on_tick(&reds, to) {
                out.at(Check::KiaiEndUnsnapped, to, "Kiai's end isn't snapped!");
            }
            if to - from < 15_000.0 {
                out.at(Check::KiaiShort, from, "Kiai time is toggled on for less than 15 seconds.");
            }
        }
        let is_tv_size =
            self.map.get("Metadata", "Title").is_some_and(|t| t.to_lowercase().contains("tv size"));
        if is_tv_size && total * 2.0 > length {
            let text = "More than 1/2 of the TV Size map is Kiai time. Consider reducing this.";
            out.general(Check::KiaiLong, text);
        } else if !is_tv_size && total * 3.0 > length {
            out.general(Check::KiaiLong, "More than 1/3 of the map is Kiai time. Consider reducing this.");
        }
    }

    fn check_meta(&self, out: &mut Messages) {
        // Written with one digit, but read as a number that is slightly off.
        if !(0.299..=0.901).contains(&self.map.stack_leniency()) {
            let text = "Stack leniency is larger than 0.9 or smaller than 0.3.";
            out.general(Check::StackLeniency, text);
        }
        for (key, check, text) in [
            ("Artist", Check::RomanisedArtist, "Romanised artist contains unicode."),
            ("Title", Check::RomanisedTitle, "Romanised title contains unicode."),
        ] {
            if self.map.get("Metadata", key).is_some_and(|v| !v.is_ascii()) {
                out.general(check, text);
            }
        }
        let breaks: f64 = self.map.breaks().iter().map(|b| (b.1 - b.0).max(0.0)).sum();
        let drain = self.played().map_or(0.0, |(first, last)| last - first - breaks);
        if drain < 30_000.0 {
            out.general(Check::DrainShort, "Drain time should be over 30 seconds.");
        }
    }

    fn check_mapset(&self, out: &mut Messages, facts: &Facts) {
        let name = |map: &Beatmap| map.get("Metadata", "Version").unwrap_or("").to_string();
        let (own, own_reds) = (self.map.setup(), red_lines(&self.map));
        let general = |map: &Beatmap, key: &str, default: &str| {
            map.get("General", key).filter(|v| !v.is_empty()).unwrap_or(default).to_lowercase()
        };
        for other in &facts.others {
            let theirs = other.setup();
            let differs = |key, default| general(&self.map, key, default) != general(other, key, default);
            for (differs, check, what) in [
                (own.artist != theirs.artist, Check::DiffersUnicodeArtist, "Unicode artist conflicts"),
                (own.romanised_artist != theirs.romanised_artist, Check::DiffersArtist, "Artist conflicts"),
                (own.title != theirs.title, Check::DiffersUnicodeTitle, "Unicode title conflicts"),
                (own.romanised_title != theirs.romanised_title, Check::DiffersTitle, "Title conflicts"),
                (own.source != theirs.source, Check::DiffersSource, "Source conflicts"),
                (own.tags != theirs.tags, Check::DiffersTags, "Tags conflict"),
                (own_reds != red_lines(other), Check::DiffersTiming, "Uninherited timing points conflict"),
                (differs("AudioFilename", ""), Check::DiffersAudio, "Audio file conflicts"),
                (differs("AudioLeadIn", "0"), Check::DiffersLeadIn, "Audio lead-in conflicts"),
                (own.countdown != theirs.countdown, Check::DiffersCountdown, "Countdown conflicts"),
                (own.letterbox != theirs.letterbox, Check::DiffersLetterbox, "Letterbox in breaks conflicts"),
                (differs("PreviewTime", "-1"), Check::DiffersPreview, "Audio preview time conflicts"),
            ] {
                if differs {
                    out.general(check, format!("{what} with {} diff.", name(other)));
                }
            }
        }

        const MB: u64 = 1024 * 1024;
        let minutes = self.played().map_or(0.0, |(first, last)| (last - first) / 60_000.0);
        let allowed = ((5.0 + 10.0 * minutes) * MB as f64).min(100.0 * MB as f64) as u64;
        if facts.folder_size > allowed {
            let text = format!("Beatmap exceeds allowed upload size ({}kb allowed)", allowed / 1024);
            out.general(Check::PackageLarge, text);
        }

        let mut names: Vec<String> =
            facts.others.iter().filter(|m| m.mode() == 0).map(|m| name(m).to_lowercase()).collect();
        names.push(name(&self.map).to_lowercase());
        let has = |word: &str| names.iter().any(|n| n.contains(word));
        if names.len() < 2 {
            out.general(Check::OneDifficulty, "This mapset needs at least 2 standard diffs.");
        }
        if !has("easy") && !has("normal") {
            out.general(Check::NoEasy, "This mapset needs at least 1 Easy/Normal diff.");
        }
        if has("insane") && !has("hard") {
            out.general(Check::NoHard, "This mapset cannot have an Insane diff without a Hard diff.");
        }
    }
}

/// The files that a map needs, without those of its storyboard and video.
pub fn named_files(map: &Beatmap) -> Vec<String> {
    let samples = map.objects.iter().filter_map(|o| Some(o.sample.as_ref()?.filename.trim()));
    let song = map.get("General", "AudioFilename");
    let all = song.into_iter().chain(map.background()).chain(samples).filter(|n| !n.is_empty());
    all.map(str::to_string).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

fn red_lines(map: &Beatmap) -> Vec<(u64, u64, i32)> {
    let reds = map.timing_points.iter().filter(|p| p.uninherited);
    reds.map(|p| (p.time.to_bits(), p.beat_length.to_bits(), p.meter)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "osu file format v14\n\n[General]\nPreviewTime: 5\nStackLeniency: 0.7\n\n\
        [Metadata]\nTitle:T\nArtist:A\nVersion:Normal\n\n[Difficulty]\nCircleSize:4\nApproachRate:9\n\
        SliderMultiplier:1\n\n[Events]\n0,0,\"bg.png\",0,0\n\n[TimingPoints]\n0,400,4,2,1,60,1,0\n";

    fn found(start: &str, objects: &str, facts: &Facts, spacing: bool) -> Vec<(Check, String)> {
        let map = Beatmap::parse(format!("{start}\n[HitObjects]\n{objects}").as_bytes()).unwrap();
        let messages = Editor::new(map, "unused".into()).check(facts, spacing);
        messages.into_iter().map(|m| (m.check, m.place)).collect()
    }

    fn compose(objects: &str, spacing: bool) -> Vec<(Check, String)> {
        let mut all = found(START, objects, &Facts::default(), spacing);
        all.retain(|(c, _)| c.tab() == Tab::Compose);
        all
    }

    #[test]
    fn checks_objects() {
        let one = |line: &str, check, place: &str| {
            // A hitsounded circle long before, so that only the rest has something to say.
            let got = compose(&format!("256,192,0,5,2\n{line}"), false);
            assert_eq!(got, [(check, place.to_string())], "{line}");
        };
        assert_eq!(compose("256,192,0,5,2\n256,192,400,1,0\n256,192,533,1,0\n256,192,625,1,0", false), []);
        one("1,99,800,1,0\n99,99,800,1,0", Check::SameTime, "00:00:800 (2,3) -");
        // The slider ends when the circle starts.
        one("9,99,800,2,0,L|109:99,1,100\n99,99,1200,1,0", Check::TooClose, "00:00:800 (2,3) -");
        one("99,99,812,1,0", Check::Unsnapped, "00:00:812 (2) -");
        one("9,99,800,2,0,L|109:99,1,95", Check::EndUnsnapped, "00:00:800 (2) -");
        one("256,-40,800,1,0", Check::Offscreen, "00:00:800 (2) -");
        one("256,350,800,2,0,L|256:450,1,100", Check::EndOffscreen, "00:00:800 (2) -");
        one("256,192,800,8,0,2000", Check::SpinnerCombo, "00:00:800 (1) -");
        one("256,192,800,12,0,850\n9,99,900,1,0", Check::SpinnerLate, "00:00:800 (1) -");
        assert_eq!(compose("1,99,800,5,0", false), [(Check::NoHitsounds, "General".into())]);
        // The end of a slider can have the only hitsound.
        assert_eq!(compose("9,99,800,6,0,L|109:99,1,100,0|8", false), []);
    }

    #[test]
    fn checks_distance_snap_only_if_asked_and_within_combos() {
        // One beat is 100 pixels.
        let objects = "100,100,0,5,2\n205,100,400,1,0\n255,100,800,1,0\n100,300,1200,1,0\n400,300,1600,5,0";
        assert_eq!(compose(objects, false), []);
        let places = [(Check::SpacingShort, "00:00:800 (3) -"), (Check::SpacingLong, "00:01:200 (4) -")];
        assert_eq!(compose(objects, true), places.map(|(c, p)| (c, p.to_string())));
    }

    #[test]
    fn checks_the_rest() {
        // A full minute, with an object on every beat.
        let objects: String =
            (0..=150).map(|n| format!("{},192,{},1,2\n", 100 + n % 2 * 200, n * 400)).collect();
        let checks = |start: &str, facts: Facts| -> Vec<Check> {
            found(start, &objects, &facts, false).into_iter().map(|(c, _)| c).collect()
        };
        let set = |other: &str| Facts {
            others: vec![Beatmap::parse(other.as_bytes()).unwrap()],
            song_length: Some(61_000.0),
            bitrate: Some(192.3),
            background_size: Some((1920, 1080)),
            ..Facts::default()
        };
        let hard = START.replace("Version:Normal", "Version:Hard");
        assert_eq!(checks(START, set(&hard)), []);
        for (from, to, check) in [
            ("Title:T", "Title:T\u{e9}", Check::RomanisedTitle),
            ("Leniency: 0.7", "Leniency: 1", Check::StackLeniency),
            ("PreviewTime: 5", "PreviewTime: -1", Check::NoPreview),
            ("1,60,1,0\n", "1,60,1,0\n0,-50,4,2,1,60,0,0\n0,-75,4,2,1,60,0,0\n", Check::SameLine),
            ("1,60,1,0\n", "1,4,1,0\n", Check::AllQuiet),
            ("1,60,1,0\n", "1,60,1,0\n9,-50,4,2,1,4,0,0\n", Check::SomeQuiet),
            ("1,60,1,0\n", "1,60,1,0\n4000,-50,4,2,1,9,0,1\n8000,-50,4,2,1,9,0,0\n", Check::KiaiShort),
            ("1,60,1,0\n", "1,60,1,0\n4000,-50,4,2,1,9,0,1\n40000,-50,4,2,1,9,0,0\n", Check::KiaiLong),
            ("1,60,1,0\n", "1,60,1,0\n4013,-50,4,2,1,9,0,1\n20000,-50,4,2,1,9,0,0\n", Check::KiaiUnsnapped),
            ("1,60,1,0\n", "1,60,1,0\n50000,-50,4,2,1,9,0,1\n", Check::KiaiEndless),
            ("0,0,\"bg.png\",0,0\n", "", Check::NoBackground),
        ] {
            let changed = |map: &str| {
                let new = map.replace(from, to);
                assert_ne!(map, new);
                new
            };
            assert_eq!(checks(&changed(START), set(&changed(&hard))), [check], "{to}");
        }
        for (from, to, check) in [
            ("Artist:A", "Artist:B", Check::DiffersArtist),
            ("0,400,", "0,401,", Check::DiffersTiming),
            ("PreviewTime: 5", "PreviewTime: 6", Check::DiffersPreview),
            ("Version:Hard", "Version:Insane", Check::NoHard),
        ] {
            let got = checks(START, set(&hard.replace(from, to)));
            assert!(got.contains(&check), "{to}: {got:?}");
        }
        let facts = |change: fn(&mut Facts)| {
            let mut facts = set(&hard);
            change(&mut facts);
            facts
        };
        assert_eq!(checks(START, facts(|f| f.bitrate = Some(320.0))), [Check::BitrateHigh]);
        assert_eq!(checks(START, facts(|f| f.bitrate = Some(96.0))), [Check::BitrateLow]);
        assert_eq!(checks(START, facts(|f| f.song_length = Some(90_000.0))), [Check::SongLong]);
        assert_eq!(checks(START, facts(|f| f.background_size = Some((2561, 9)))), [Check::LargeBackground]);
        assert_eq!(checks(START, facts(|f| f.missing = vec!["a".into()])), [Check::MissingFile]);
        assert_eq!(checks(START, facts(|f| f.folder_size = 16 << 20)), [Check::PackageLarge]);
        assert_eq!(checks(START, facts(|f| f.others.clear())), [Check::OneDifficulty]);
        // An empty map is no reason to panic.
        found("osu file format v14\n", "", &Facts::default(), true);
    }

    #[test]
    fn names_are_unique() {
        let mut ids: Vec<&str> = Check::ALL.iter().map(|c| c.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Check::ALL.len());
    }
}
