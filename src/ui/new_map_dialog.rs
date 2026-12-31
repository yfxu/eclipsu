//! Asks for the names of a map for a new song.

use osu_core::editor::{NewMap, is_romanised};
use std::path::{Path, PathBuf};

pub struct NewMapDialog {
    pub map: NewMap,
    /// `None` if it was not found.
    pub songs: Option<PathBuf>,
}

pub enum Request {
    Create,
    Cancel,
}

/// Whether a file looks like a song that stable can use.
pub fn is_song(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["mp3", "ogg", "wav"].iter().any(|s| e.eq_ignore_ascii_case(s)))
}

impl NewMapDialog {
    /// Fills in what the song's tags say. Fails if the song cannot be played.
    pub fn new(audio: &Path, songs: Option<PathBuf>, creator: &str) -> Result<Self, String> {
        let tags = osu_audio::decode::Decoder::open(audio)
            .map_err(|e| format!("This song cannot be played: {e}"))?
            .tags();
        let map = NewMap {
            audio: audio.to_path_buf(),
            artist: tags.artist,
            title: tags.title,
            creator: creator.into(),
            version: "Normal".into(),
            ..NewMap::default()
        };
        Ok(Self { map, songs })
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<Request> {
        ui.heading("New beatmapset");
        ui.set_width(440.0);
        let map = &mut self.map;
        let file = map.audio.file_name().unwrap_or_default().to_string_lossy();
        ui.add(egui::Label::new(egui::RichText::new(file).weak()).truncate());
        egui::Grid::new("new map").num_columns(2).show(ui, |ui| {
            let mut row = |name: &str, value: &mut String| {
                ui.label(name);
                ui.add(egui::TextEdit::singleline(value).desired_width(300.0));
                ui.end_row();
            };
            row("Artist", &mut map.artist);
            if !is_romanised(&map.artist) {
                row("Romanised artist", &mut map.romanised_artist);
            }
            row("Title", &mut map.title);
            if !is_romanised(&map.title) {
                row("Romanised title", &mut map.romanised_title);
            }
            row("Creator", &mut map.creator);
            row("Difficulty", &mut map.version);
        });
        let problem = match &self.songs {
            Some(_) => map.problem(),
            None => Some("The songs folder was not found. Choose it under Settings → Folders."),
        };
        ui.label(problem.unwrap_or("The song is copied to a new folder in your songs folder."));
        let mut request = None;
        ui.horizontal(|ui| {
            if ui.add_enabled(problem.is_none(), egui::Button::new("Create")).clicked() {
                request = Some(Request::Create);
            } else if ui.button("Cancel").clicked() {
                request = Some(Request::Cancel);
            }
        });
        request
    }
}
