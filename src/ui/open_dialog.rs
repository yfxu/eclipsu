//! A small file browser for packages, songs and images. Built in, so it works without a
//! desktop portal under tiling window managers.

use super::new_map_dialog::is_song;
use crate::folders::{self, home, songs};
use crate::import::is_package;
use std::cmp::Reverse;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// For a new beatmap.
    Song,
    /// For the background.
    Image,
    /// An `.osz` file.
    Package,
    /// The folder with all maps.
    SongsFolder,
}

/// The two parts of the dialog. Tab switches between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Search,
    List,
}

pub struct OpenDialog {
    pub kind: Kind,
    /// The one that gets the keys.
    section: Section,
    folder: PathBuf,
    filter: String,
    entries: Vec<Entry>,
    /// The marked one among those that are shown. Enter opens it, from both sections.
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

/// Whether a file looks like an image that stable can show.
pub fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["jpg", "jpeg", "png"].iter().any(|s| e.eq_ignore_ascii_case(s)))
}

/// What the pressed keys do in the dialog.
struct Keys {
    up: usize,
    down: usize,
    /// Leaves the folder.
    out: bool,
    /// Goes into the marked folder.
    into: bool,
    open: bool,
}

impl Keys {
    /// The search keeps all keys of a text field.
    fn take(input: &mut egui::InputState, section: &mut Section) -> Self {
        use egui::{Key, Modifiers};
        let tabs = input.count_and_consume_key(Modifiers::SHIFT, Key::Tab)
            + input.count_and_consume_key(Modifiers::NONE, Key::Tab);
        if tabs % 2 == 1 {
            *section = if *section == Section::List { Section::Search } else { Section::List };
        }
        let in_list = *section == Section::List;
        let mut count = |key| if in_list { input.count_and_consume_key(Modifiers::NONE, key) } else { 0 };
        let (up, down) = (count(Key::ArrowUp), count(Key::ArrowDown));
        let out = count(Key::ArrowLeft) + count(Key::Backspace) > 0;
        let into = count(Key::ArrowRight) > 0;
        let open = input.count_and_consume_key(Modifiers::NONE, Key::Enter) > 0;
        Self { up, down, out, into, open }
    }
}

impl OpenDialog {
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

    /// Chooses an `.osz` file, starting in the folder for downloads.
    pub fn package() -> Self {
        let downloads = home().join("Downloads");
        Self::at(Kind::Package, if downloads.is_dir() { downloads } else { home() })
    }

    /// Chooses the songs folder, starting in the one that is used now.
    pub fn songs() -> Self {
        Self::at(Kind::SongsFolder, songs())
    }

    pub(crate) fn at(kind: Kind, folder: PathBuf) -> Self {
        let mut dialog = Self {
            kind,
            section: Section::List,
            folder,
            filter: String::new(),
            entries: vec![],
            marked: 0,
            reveal: true,
            error: None,
        };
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
        if self.folder.as_os_str().is_empty() {
            let drives = folders::drives().into_iter();
            let entry = |path: PathBuf| Entry { name: path.display().to_string(), path, is_folder: true };
            self.entries.extend(drives.map(entry));
            return;
        }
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
                Kind::Song => is_song(&path),
                Kind::Image => is_image(&path),
                Kind::Package => is_package(&path),
                Kind::SongsFolder => false,
            };
            if !name.starts_with('.') && (is_folder || fits) {
                self.entries.push(Entry { name, path, is_folder });
            }
        }
        self.entries.sort_by_key(|e| (!e.is_folder, e.name.to_lowercase()));
        if self.kind == Kind::Package {
            // The last download is most likely the one.
            let modified = |e: &Entry| std::fs::metadata(&e.path).and_then(|m| m.modified()).ok();
            self.entries.sort_by_cached_key(|e| (e.is_folder, (!e.is_folder).then(|| Reverse(modified(e)))));
        }
    }

    /// Returns the chosen file, if one was clicked.
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        let mut chosen = None;
        let mut enter = None;
        ui.set_width(560.0_f32.min(ui.ctx().content_rect().width() - 40.0));
        ui.heading(match self.kind {
            Kind::Song => "Choose the song for a new beatmap",
            Kind::Image => "Choose a background image",
            Kind::Package => "Import a beatmap",
            Kind::SongsFolder => "Choose your songs folder",
        });
        if self.kind == Kind::SongsFolder {
            ui.weak("The folder where osu! keeps its beatmaps. It is called Songs, in the folder of osu!.");
        }
        ui.horizontal(|ui| {
            if ui.button("Up").clicked() {
                enter = folders::above(&self.folder);
            }
            if self.kind == Kind::SongsFolder {
                let button = egui::Button::new("Use this folder");
                if ui.add_enabled(!self.folder.as_os_str().is_empty(), button).clicked() {
                    chosen = Some(self.folder.clone());
                }
            } else if ui.button("Songs").clicked() {
                enter = Some(songs());
            }
            ui.add(egui::Label::new(self.folder.to_string_lossy()).truncate());
        });
        // Before the text field, which would use some of them.
        let keys = ui.input_mut(|i| Keys::take(i, &mut self.section));
        if keys.out {
            enter = folders::above(&self.folder);
        }
        let (search_id, list_id) = (ui.scope_id().with("search"), ui.scope_id().with("list"));
        let focus = if self.section == Section::Search { search_id } else { list_id };
        // Nothing else in the dialog can have it, so that it is always clear where the keys go.
        if !ui.memory(|m| m.has_focus(focus)) {
            ui.memory_mut(|m| m.request_focus(focus));
        }
        let filter = ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .id(search_id)
                .hint_text("Search")
                .desired_width(f32::INFINITY)
                // Tab is handled above.
                .lock_focus(true),
        );
        if filter.is_pointer_button_down_on() {
            self.section = Section::Search;
        }
        if filter.changed() {
            (self.marked, self.reveal) = (0, true);
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let filter = self.filter.to_lowercase();
        let shown: Vec<&Entry> =
            self.entries.iter().filter(|e| e.name.to_lowercase().contains(&filter)).collect();
        if shown.is_empty() && self.error.is_none() {
            ui.weak(match self.kind {
                Kind::Song => "No folders or songs (.mp3, .ogg, .wav) here.",
                Kind::Image => "No folders or images (.jpg, .png) here.",
                Kind::Package => "No folders or .osz files here.",
                Kind::SongsFolder => "No folders here.",
            });
        }
        let last = shown.len().saturating_sub(1);
        self.reveal |= keys.up + keys.down > 0;
        self.marked = (self.marked + keys.down).min(last).saturating_sub(keys.up);
        if let Some(entry) = shown.get(self.marked).filter(|e| keys.open || keys.into && e.is_folder) {
            let target = Some(entry.path.clone());
            if entry.is_folder {
                enter = target
            } else {
                chosen = target
            }
            // After a search, the arrow keys choose among what is in the folder.
            self.section = Section::List;
        }
        let (marked, reveal) = (self.marked, std::mem::take(&mut self.reveal));
        // Not limited by the available height: that is what the last dialog needed, which can
        // have been a small one.
        const MARGIN: f32 = 60.0;
        let (screen, above) = (ui.ctx().content_rect().height(), ui.cursor().top() - ui.max_rect().top());
        let height = (screen * 0.6).min(screen - above - MARGIN).max(120.0);
        // As high as the buttons are. Otherwise the list scrolls to the wrong place.
        let text = ui.text_style_height(&egui::TextStyle::Button);
        let row = (text + 2.0 * ui.spacing().button_padding.y).max(ui.spacing().interact_size.y).ceil();
        let area = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), height));
        // It has the focus of the whole list. The rows are in front of it.
        if ui.interact(area, list_id, egui::Sense::click()).clicked() {
            self.section = Section::List;
        }
        let all =
            egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false };
        ui.memory_mut(|m| m.set_focus_lock_filter(list_id, all));
        let list = ui
            .scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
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
                            // At once, to keep up with a key that is held.
                            ui.scroll_to_rect_animation(place, None, egui::style::ScrollAnimation::none());
                        }
                        for (i, entry) in shown[rows.clone()].iter().enumerate() {
                            let label =
                                if entry.is_folder { format!("{}/", entry.name) } else { entry.name.clone() };
                            let button = egui::Button::selectable(rows.start + i == marked, label);
                            if ui.add(button.truncate().min_size(egui::vec2(0.0, row))).clicked() {
                                let target = Some(entry.path.clone());
                                if entry.is_folder {
                                    enter = target
                                } else {
                                    chosen = target
                                }
                                self.section = Section::List;
                            }
                        }
                    },
                )
            })
            .inner;
        if self.section == Section::List {
            let stroke = ui.visuals().selection.stroke;
            ui.painter().rect_stroke(list.inner_rect.expand(2.0), 4.0, stroke, egui::StrokeKind::Outside);
        }
        if let Some(folder) = enter {
            self.enter(folder);
        }
        chosen
    }
}
