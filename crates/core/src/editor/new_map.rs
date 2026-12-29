//! Making a map for a new song.

use super::file::is_taken;
use crate::beatmap::{Beatmap, Setup};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The settings of a new map in stable, without names.
const TEMPLATE: &str = "osu file format v14

[General]
AudioFilename: audio.mp3
AudioLeadIn: 0
PreviewTime: -1
Countdown: 0
SampleSet: Normal
StackLeniency: 0.7
Mode: 0
LetterboxInBreaks: 0
WidescreenStoryboard: 0

[Editor]
DistanceSpacing: 1
BeatDivisor: 4
GridSize: 32
TimelineZoom: 1

[Metadata]
Title:
TitleUnicode:
Artist:
ArtistUnicode:
Creator:
Version:
Source:
Tags:
BeatmapID:0
BeatmapSetID:-1

[Difficulty]
HPDrainRate:5
CircleSize:5
OverallDifficulty:5
ApproachRate:5
SliderMultiplier:1.4
SliderTickRate:1

[Events]
//Background and Video events
//Break Periods
//Storyboard Layer 0 (Background)
//Storyboard Layer 1 (Fail)
//Storyboard Layer 2 (Pass)
//Storyboard Layer 3 (Foreground)
//Storyboard Layer 4 (Overlay)
//Storyboard Sound Samples

[TimingPoints]


[HitObjects]
";

/// A song and the names for its first difficulty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewMap {
    pub audio: PathBuf,
    pub artist: String,
    /// Only used if the name above has letters that are not ASCII.
    pub romanised_artist: String,
    pub title: String,
    pub romanised_title: String,
    pub creator: String,
    /// Name of the difficulty.
    pub version: String,
}

/// Whether a name can be used as its own romanised form.
pub fn is_romanised(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii() && !c.is_ascii_control())
}

impl NewMap {
    /// What is still missing or wrong, if anything.
    pub fn problem(&self) -> Option<&'static str> {
        let romanised = |name: &str, romanised: &str| {
            is_romanised(name) || (!romanised.trim().is_empty() && is_romanised(romanised))
        };
        if self.artist.trim().is_empty() || self.title.trim().is_empty() {
            Some("Enter the artist and the title.")
        } else if !romanised(&self.artist, &self.romanised_artist)
            || !romanised(&self.title, &self.romanised_title)
        {
            Some("Enter the romanised names, in plain letters.")
        } else if self.creator.trim().is_empty() {
            Some("Enter the creator, which is your name in osu!.")
        } else if self.version.trim().is_empty() {
            Some("Enter a name for the difficulty.")
        } else {
            None
        }
    }

    /// Makes a folder in `songs` with a copy of the song and a blank difficulty without
    /// timing. Returns the difficulty's file.
    pub fn create(&self, songs: &Path) -> Result<PathBuf, String> {
        if let Some(problem) = self.problem() {
            return Err(problem.into());
        }
        let failed = |e: io::Error| format!("The beatmap was not created: {e}");
        let mut map = Beatmap::parse(TEMPLATE.replace('\n', "\r\n").as_bytes())
            .map_err(|e| format!("The beatmap was not created: {e}"))?;
        let romanised = |name: &String, other: &String| if is_romanised(name) { name } else { other }.clone();
        let old = map.setup();
        let names = Setup {
            artist: self.artist.clone(),
            romanised_artist: romanised(&self.artist, &self.romanised_artist),
            title: self.title.clone(),
            romanised_title: romanised(&self.title, &self.romanised_title),
            creator: self.creator.clone(),
            version: self.version.clone(),
            ..old.clone()
        };
        map.change_setup(&old, &names);
        let extension = self.audio.extension().map(|e| e.to_string_lossy().to_lowercase());
        let audio = format!("audio.{}", extension.as_deref().unwrap_or("mp3"));
        map.set("General", "AudioFilename", &audio);

        let get = |key| map.get("Metadata", key).unwrap_or("");
        let folder = free_folder(songs, &format!("{} - {}", get("Artist"), get("Title"))).map_err(failed)?;
        let (audio, file) = (folder.join(audio), folder.join(map.file_name()));
        let write = || {
            fs::copy(&self.audio, &audio)?;
            let mut out = OpenOptions::new().write(true).create_new(true).open(&file)?;
            out.write_all(map.serialize().as_bytes())?;
            out.sync_all()
        };
        if let Err(e) = write() {
            // Only what was made just now. The folder goes only if nothing else is in it.
            let _ = fs::remove_file(&file);
            let _ = fs::remove_file(&audio);
            let _ = fs::remove_dir(&folder);
            return Err(failed(e));
        }
        Ok(file)
    }
}

/// Makes a new folder, with a number after its name if that is taken.
fn free_folder(songs: &Path, name: &str) -> io::Result<PathBuf> {
    let allowed = |c: &char| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c);
    let name: String = name.chars().filter(allowed).collect();
    // Windows does not allow these at the end.
    let name = name.trim().trim_end_matches(['.', ' ']);
    let mut number = 1;
    loop {
        let folder = songs.join(if number == 1 { name.to_string() } else { format!("{name} ({number})") });
        if !is_taken(&folder, None)? {
            // Fails instead of using a folder that another program made just now.
            return fs::create_dir(&folder).map(|()| folder);
        }
        number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;

    fn songs(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("osu-new-map-{test}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("My Song.MP3"), b"sound").unwrap();
        folder
    }

    fn new(songs: &Path) -> NewMap {
        NewMap {
            audio: songs.join("My Song.MP3"),
            artist: "What?".into(),
            title: "\u{6b4c} 1".into(),
            romanised_title: "Uta 1.".into(),
            creator: "me".into(),
            version: "Easy".into(),
            ..NewMap::default()
        }
    }

    #[test]
    fn makes_a_folder_with_the_song_and_a_blank_difficulty() {
        let songs = songs("makes");
        let path = new(&songs).create(&songs).unwrap();
        assert_eq!(path, songs.join("What - Uta 1/What - Uta 1. (me) [Easy].osu"));
        assert_eq!(fs::read(path.with_file_name("audio.mp3")).unwrap(), b"sound");
        assert!(songs.join("My Song.MP3").exists(), "the original stays");
        let mut e = Editor::open(&path).unwrap();
        let setup = e.map().setup();
        assert_eq!((setup.title.as_str(), setup.romanised_title.as_str()), ("\u{6b4c} 1", "Uta 1."));
        assert_eq!((setup.artist.as_str(), setup.romanised_artist.as_str()), ("What?", "What?"));
        assert_eq!(e.song_path(), Some(path.with_file_name("audio.mp3")));
        assert!(e.map().objects.is_empty() && e.map().timing_points.is_empty());
        // Saving changes nothing by itself.
        let before = fs::read(&path).unwrap();
        e.save(false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), before);
        // A second one gets its own folder.
        let second = new(&songs).create(&songs).unwrap();
        assert_eq!(second.parent().unwrap(), songs.join("What - Uta 1 (2)"));
        fs::remove_dir_all(&songs).unwrap();
    }

    #[test]
    fn leaves_nothing_behind_if_it_fails() {
        let songs = songs("fails");
        let missing = NewMap { audio: songs.join("missing.mp3"), ..new(&songs) };
        assert!(missing.create(&songs).is_err());
        let unnamed = NewMap { creator: " ".into(), ..new(&songs) };
        assert!(unnamed.create(&songs).is_err());
        let not_romanised = NewMap { romanised_title: String::new(), ..new(&songs) };
        assert!(not_romanised.create(&songs).is_err());
        assert_eq!(fs::read_dir(&songs).unwrap().count(), 1);
        fs::remove_dir_all(&songs).unwrap();
    }
}
