//! A small file browser for `.osu` files, songs and images. Built in, so it works without a
//! desktop portal under tiling window managers.

use super::new_map_dialog::is_song;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Beatmap,
    /// For a new beatmap.
    Song,
    /// For the background.
    Image,
}

pub struct OpenDialog {
    pub kind: Kind,
    folder: PathBuf,
    filter: String,
    entries: Vec<Entry>,
    /// The marked one among those that are shown. The arrow keys and Tab move it, and Enter opens it.
    /// The keyboard focus stays in the filter, so that nothing else can look chosen.
    marked: usize,
    /// Whether the marked one has to be scrolled into view.
    reveal: bool,
    error: Option<String>,
}

struct Entry {
    name: String,
    path: PathBuf,
    is_folder: bool,
}

/// Where stable keeps its songs, if it can be found.
pub fn find_songs_folder() -> Option<PathBuf> {
    let home = home();
    let known = [".local/share/osu-wine/osu!/Songs", ".osu/Songs"].map(|p| home.join(p));
    let custom = std::env::var_os("OSU_SONGS_DIR").map(PathBuf::from);
    custom.into_iter().chain(known).find(|p| p.is_dir())
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Where stable keeps its songs, or the home folder.
pub fn songs_folder() -> PathBuf {
    find_songs_folder().unwrap_or_else(home)
}

/// Whether a file looks like an image that stable can show.
pub fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["jpg", "jpeg", "png"].iter().any(|s| e.eq_ignore_ascii_case(s)))
}

impl OpenDialog {
    /// Starts in the folder of the open map, or in the songs folder.
    pub fn new(current: Option<&Path>) -> Self {
        let folder = current.and_then(Path::parent).map_or_else(songs_folder, Path::to_path_buf);
        let mut dialog = Self::at(Kind::Beatmap, folder);
        if let Some(path) = current {
            dialog.mark(path);
        }
        dialog
    }

    /// Starts in the songs folder, with the folder of the open map marked.
    pub fn in_songs(current: Option<&Path>) -> Self {
        let mut dialog = Self::at(Kind::Beatmap, songs_folder());
        if let Some(folder) = current.and_then(Path::parent) {
            dialog.mark(folder);
        }
        dialog
    }

    /// The folder whose files are listed.
    #[cfg(test)]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Chooses a song, starting in the folder for music.
    pub fn song() -> Self {
        let music = home().join("Music");
        Self::at(Kind::Song, if music.is_dir() { music } else { home() })
    }

    /// Chooses an image, starting in the folder for pictures.
    pub fn image() -> Self {
        let pictures = home().join("Pictures");
        Self::at(Kind::Image, if pictures.is_dir() { pictures } else { home() })
    }

    fn at(kind: Kind, folder: PathBuf) -> Self {
        let (filter, entries) = (String::new(), vec![]);
        let mut dialog = Self { kind, folder, filter, entries, marked: 0, reveal: true, error: None };
        dialog.refresh();
        dialog
    }

    fn enter(&mut self, folder: PathBuf) {
        let before = std::mem::replace(&mut self.folder, folder);
        self.filter.clear();
        self.refresh();
        // After going up, this is the folder it came from.
        self.mark(&before);
    }

    /// Marks an entry, or the first one. The filter has to be empty.
    fn mark(&mut self, path: &Path) {
        self.marked = self.entries.iter().position(|e| e.path == path).unwrap_or(0);
        self.reveal = true;
    }

    fn refresh(&mut self) {
        self.entries.clear();
        self.error = None;
        let list = match std::fs::read_dir(&self.folder) {
            Ok(list) => list,
            Err(e) => {
                self.error = Some(format!("Cannot read this folder: {e}"));
                return;
            }
        };
        for entry in list.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_folder = path.is_dir();
            let fits = match self.kind {
                Kind::Beatmap => path.extension().is_some_and(|e| e == "osu"),
                Kind::Song => is_song(&path),
                Kind::Image => is_image(&path),
            };
            if !name.starts_with('.') && (is_folder || fits) {
                self.entries.push(Entry { name, path, is_folder });
            }
        }
        self.entries.sort_by_key(|e| (!e.is_folder, e.name.to_lowercase()));
    }

    /// Returns the chosen file, if one was clicked.
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        let mut chosen = None;
        let mut enter = None;
        ui.set_width(560.0_f32.min(ui.ctx().content_rect().width() - 40.0));
        ui.heading(match self.kind {
            Kind::Beatmap => "Open beatmap",
            Kind::Song => "Choose the song for a new beatmap",
            Kind::Image => "Choose a background image",
        });
        ui.horizontal(|ui| {
            if ui.button("Up").clicked() {
                enter = self.folder.parent().map(Path::to_path_buf);
            }
            if ui.button("Songs").clicked() {
                enter = Some(songs_folder());
            }
            ui.add(egui::Label::new(self.folder.to_string_lossy()).truncate());
        });
        // Before the text field, which would use them to move its cursor.
        let is_empty = self.filter.is_empty();
        let (up, down, open, back) = ui.input_mut(|i| {
            // First, because the one without Shift would match it too.
            let back_tab = i.count_and_consume_key(egui::Modifiers::SHIFT, egui::Key::Tab);
            let mut count = |key| i.count_and_consume_key(egui::Modifiers::NONE, key);
            let up = count(egui::Key::ArrowUp) + back_tab;
            let down = count(egui::Key::ArrowDown) + count(egui::Key::Tab);
            let open = count(egui::Key::Enter) > 0;
            (up, down, open, is_empty && count(egui::Key::Backspace) > 0)
        });
        if back {
            enter = self.folder.parent().map(Path::to_path_buf);
        }
        let filter = ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Filter")
                .desired_width(f32::INFINITY)
                // Tab does not leave it.
                .lock_focus(true),
        );
        if filter.changed() {
            (self.marked, self.reveal) = (0, true);
        }
        if !filter.has_focus() {
            filter.request_focus();
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let filter = self.filter.to_lowercase();
        let shown: Vec<&Entry> =
            self.entries.iter().filter(|e| e.name.to_lowercase().contains(&filter)).collect();
        if shown.is_empty() && self.error.is_none() {
            ui.weak(match self.kind {
                Kind::Beatmap => "No folders or .osu files here.",
                Kind::Song => "No folders or songs (.mp3, .ogg, .wav) here.",
                Kind::Image => "No folders or images (.jpg, .png) here.",
            });
        }
        let last = shown.len().saturating_sub(1);
        self.reveal |= up + down > 0;
        self.marked = (self.marked + down).min(last).saturating_sub(up);
        if let Some(entry) = shown.get(self.marked).filter(|_| open) {
            let target = Some(entry.path.clone());
            if entry.is_folder { enter = target } else { chosen = target }
        }
        let (marked, reveal) = (self.marked, std::mem::take(&mut self.reveal));
        let height = (ui.ctx().content_rect().height() * 0.6).max(120.0);
        let row = ui.text_style_height(&egui::TextStyle::Button);
        egui::ScrollArea::vertical().max_height(height).auto_shrink([false, false]).show_rows(
            ui,
            row,
            shown.len(),
            |ui, rows| {
                if reveal {
                    // It may be outside the rows that are drawn.
                    let step = row + ui.spacing().item_spacing.y;
                    let top = ui.max_rect().top() + (marked as f32 - rows.start as f32) * step;
                    let place = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=top + row);
                    ui.scroll_to_rect(place, None);
                }
                for (i, entry) in shown[rows.clone()].iter().enumerate() {
                    let label = if entry.is_folder { format!("{}/", entry.name) } else { entry.name.clone() };
                    if ui.add(egui::Button::selectable(rows.start + i == marked, label).truncate()).clicked()
                    {
                        let target = Some(entry.path.clone());
                        if entry.is_folder { enter = target } else { chosen = target }
                    }
                }
            },
        );
        if let Some(folder) = enter {
            self.enter(folder);
        }
        chosen
    }
}
