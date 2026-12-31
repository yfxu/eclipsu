//! Application state and the main window.

use crate::aimod::AiMod;
use crate::export;
use crate::feedback::{Feedback, Heard};
use crate::folders;
use crate::history;
use crate::import::{self, Imported, is_package};
use crate::input::{self, Action, Keys, Tool, Typing, Wheel, quarter_turn};
use crate::layout::{self, Drawn};
use crate::links;
use crate::recovery::{self, Found};
use crate::rendering::background::Background;
use crate::rendering::playfield::{Ghost, Scene, View};
use crate::rendering::skin::Skin;
use crate::rendering::sliders::{Shadow, SliderRenderer};
use crate::rendering::storyboard::Storyboards;
use crate::rendering::timeline::Timeline;
use crate::rendering::waveform::SongWave;
use crate::rendering::{SELECTED, colour};
use crate::session;
use crate::settings::{PanelTab, Settings};
use crate::sounds::SoundLibrary;
use crate::ui::{
    Popup,
    difficulties::{self, Difficulties},
    explorer::{self, Explorer},
    file_view::FileView,
    generate_window::{self, GenerateWindow},
    new_map_dialog::{self, NewMapDialog, is_song},
    open_dialog::{self, OpenDialog, is_image},
    pens::Pens,
    seek_bar,
    settings_window::SettingsWindow,
    setup_window::{self, SetupWindow},
    speed_bar,
    timing_table::{self, TimingPanel},
    timing_window::{Request, TimingWindow},
    transform_window::{self, TransformWindow},
    tumour_window::{self, TumourWindow},
};
use egui::{Color32, Pos2, Rect, Sense, Stroke, StrokeKind};
use osu_audio::Player;
use osu_core::beatmap::path::{SliderPath, Vec2};
use osu_core::beatmap::{CurveType, HitObject, ObjectId, Point, timing};
use osu_core::editor::{
    Addition, Break, Copied, DIVISORS, Edges, Editor, GRID_SIZES, Generate, Mod, Mods, NewMap, Part,
    Previews, SPACING_RANGE, SampleSet, SaveError, Saved, Stretched, Timestamp, Transform, curve_for,
    is_outside, timestamp,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

mod panels;
mod status;
mod tabs;
use tabs::{MapTab, TabId, TabRequest, Tabs, difficulty_names};

/// What the mouse is currently dragging.
#[derive(Clone, Copy)]
enum Drag {
    None,
    /// Moving the selection. `anchor` is the head of the object under the cursor.
    Move {
        grabbed: Vec2,
        anchor: Point,
        delta: (i32, i32),
    },
    Box {
        from: Vec2,
    },
    TimelineMove {
        grabbed: f64,
        anchor: i32,
        delta: i32,
    },
    TimelineBox {
        from: f64,
    },
    /// Moving the start or end of a break.
    Break {
        index: usize,
        is_end: bool,
        grabbed: f64,
        old: Break,
        new: Break,
    },
    /// Moving a control point of the active slider. The result is in `App::preview`.
    Anchor {
        index: usize,
        grabbed: Vec2,
        anchor: Point,
        to: Point,
        /// Whether the slider may end between two beat snap ticks.
        free: bool,
    },
    /// Moving the end of an object on the timeline. The result is in `App::preview`.
    TimelineEnd {
        id: ObjectId,
        grabbed: f64,
        end: f64,
    },
}

impl Drag {
    fn has_preview(self) -> bool {
        matches!(self, Self::Anchor { .. } | Self::TimelineEnd { .. })
    }
}

/// An object that needs more input before it can be placed.
enum Draft {
    None,
    Slider { head: Point, points: Vec<Point>, time: i32 },
    Spinner { start: i32 },
}

/// Something that would lose unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    CloseTab(TabId),
    Quit,
}

/// A window whose changes have to be applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Staged {
    Timing,
    Setup,
}

enum Dialog {
    None,
    Open(OpenDialog),
    NewMap(Box<NewMapDialog>),
    NewDifficulty {
        name: String,
        copy_objects: bool,
        /// Names of the difficulties in the folder, in lower case.
        taken: Vec<String>,
    },
    Unsaved(Next),
    /// Unsaved changes to the open map were left behind.
    Recover(Box<Found>),
    /// A window has changes that were not applied. Holds what to do after it is closed.
    Staged(Staged, Option<Next>),
    /// The file changed on disk. Holds what to do after saving anyway.
    Overwrite(Option<Next>),
}

/// The effect of a button in a dialog, run once the dialog is no longer borrowed.
type Apply = Box<dyn FnOnce(&mut App)>;

/// Work in the background: gives its result, and its thread.
type Job<T> = (mpsc::Receiver<T>, JoinHandle<()>);

pub struct App {
    tabs: Tabs,
    /// The map of the active tab. It is kept here and not in `tabs`, so that its parts can be
    /// borrowed next to the rest of the app. Empty if the active tab is no map.
    tab: MapTab,
    /// What to do with the tabs at the end of this frame. Fields can then still take in what
    /// was being typed.
    tab_request: Option<TabRequest>,
    /// Maps with changes from before a crash that were not offered yet.
    left_behind: Vec<PathBuf>,
    /// Where unsaved changes are copied to. `None` turns it off, in tests.
    recovery_folder: Option<PathBuf>,
    /// Where the open tabs are remembered. `None` in tests.
    session_file: Option<PathBuf>,
    /// `None` only in tests, which have no OpenGL context.
    sliders: Option<SliderRenderer>,
    copied: Copied,
    /// The song of the active tab, unless it could not be opened.
    player: Option<Player>,
    song: Option<PathBuf>,
    /// Made when a map of its folder is first played.
    sounds: Option<SoundLibrary>,
    /// The `Editor::revision` whose hitsounds the player has.
    sounds_revision: Option<u64>,
    /// The open popup of a value in the status bar.
    quick: Option<status::Quick>,
    /// Playback speed in percent.
    speed: i32,
    /// The mods that maps are shown with, in all tabs. Never saved.
    mods: Mods,
    /// The editor's time as last set by the player. If it differs, something else
    /// moved the time and the player has to follow.
    heard: f64,
    /// When playback is due to show its next frame, if it saves power.
    next_frame: Option<Instant>,
    grid_snap: bool,
    distance_snap: bool,
    locked: bool,
    /// Timeline points per millisecond.
    zoom: f32,
    wheel: Wheel,
    keys: Keys,
    dialog: Dialog,
    background: Background,
    /// Empty unless it is turned on.
    storyboards: Storyboards,
    wave: SongWave,
    /// `None` for the look of this editor.
    skin: Option<Skin>,
    /// Receives clicked timestamps. `None` in tests, or if it could not be started.
    links: Option<links::Listener>,
    feedback: Feedback,
    /// Gives the result of an export that is running, and its thread.
    export: Option<Job<String>>,
    /// The same for an import.
    import: Option<Job<Result<Imported, String>>>,
    settings: Settings,
    settings_window: SettingsWindow,
    /// Whether the front window should be closed at the end of this frame. Its fields can
    /// then still take in what was being typed.
    closes_popup: bool,
    explorer: Explorer,
    difficulties: Difficulties,
    /// A file to open at the end of this frame, whether to keep its tab, and whether to show
    /// a map as text.
    explorer_request: Option<(PathBuf, bool, bool)>,
    aimod: AiMod,
    history: history::Panel,
    /// Where versions are kept. `None` in tests.
    history_folder: Option<PathBuf>,
    /// Where the regions of the window were last drawn.
    drawn: Drawn,
    /// Shown in the status bar for a while.
    message: String,
    notice: Notice,
    chips: status::Chips,
    /// Shown across the playfield after saving.
    banner: Option<Banner>,
    quitting: bool,
    /// Where the views were last drawn.
    playfield_area: Rect,
    timeline_area: Rect,
    seek_area: Rect,
}

const LOCKED: &str = "The notes are locked. Press L to unlock them.";
const STAGED_FIRST: &str = "Apply or close the changes in the timing window first.";

/// Mouse movement up to this many points is still a click.
const CLICK_DISTANCE: f32 = 4.0;

const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.03..=2.0;

impl App {
    pub fn new(cc: &eframe::CreationContext, path: Option<&Path>) -> Result<Self, String> {
        layout::apply_theme(&cc.egui_ctx);
        // Ctrl with + and - would otherwise scale the interface.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let gl = cc.gl.as_ref().ok_or("OpenGL is not available")?;
        let mut app = Self::with_renderer(Some(SliderRenderer::new(gl)?));
        app.settings = Settings::load();
        folders::choose_songs(&app.settings.songs_folder);
        app.recovery_folder = recovery::folder();
        app.session_file = session::file();
        app.history_folder = history::folder();
        app.links = links::Listener::start(&cc.egui_ctx);
        app.feedback.start();
        app.choose_skin();
        app.explorer = Explorer::new(folders::find_songs());
        app.restore_tabs(path, &cc.egui_ctx);
        // Otherwise maps are chosen in the explorer.
        if app.tabs.is_empty() && folders::find_songs().is_none() {
            app.dialog = Dialog::Open(OpenDialog::songs());
        }
        Ok(app)
    }

    fn with_renderer(sliders: Option<SliderRenderer>) -> Self {
        Self {
            tabs: Tabs::default(),
            tab: MapTab::default(),
            tab_request: None,
            left_behind: vec![],
            recovery_folder: None,
            session_file: None,
            sliders,
            copied: Copied::default(),
            player: None,
            song: None,
            sounds: None,
            sounds_revision: None,
            quick: None,
            speed: 100,
            mods: Mods::default(),
            heard: 0.0,
            next_frame: None,
            grid_snap: true,
            distance_snap: false,
            locked: false,
            zoom: 0.25,
            wheel: Wheel::default(),
            keys: Keys::default(),
            dialog: Dialog::None,
            background: Background::default(),
            storyboards: Storyboards::default(),
            wave: SongWave::default(),
            skin: None,
            links: None,
            feedback: Feedback::default(),
            export: None,
            import: None,
            settings: Settings::default(),
            settings_window: SettingsWindow::default(),
            closes_popup: false,
            explorer: Explorer::default(),
            difficulties: Difficulties::default(),
            explorer_request: None,
            aimod: AiMod::default(),
            history: history::Panel::default(),
            history_folder: None,
            drawn: Drawn::default(),
            message: String::new(),
            notice: Notice::default(),
            chips: status::Chips::default(),
            banner: None,
            quitting: false,
            playfield_area: Rect::ZERO,
            timeline_area: Rect::ZERO,
            seek_area: Rect::ZERO,
        }
    }

    // --- Files ---

    /// Asks for the names of a map for this song.
    fn ask_for_names(&mut self, song: &Path) {
        match NewMapDialog::new(song, folders::find_songs(), &self.settings.creator) {
            Ok(dialog) => self.dialog = Dialog::NewMap(Box::new(dialog)),
            Err(e) => {
                self.dialog = Dialog::None;
                self.message = e;
            }
        }
    }

    /// Creates a map for a new song and opens it.
    fn create_map(&mut self, new: &NewMap, songs: &Path, ctx: &egui::Context) {
        self.dialog = Dialog::None;
        match new.create(songs) {
            Ok(path) => {
                let remembered = self.settings.remember_creator(&new.creator);
                self.explorer.refresh();
                self.open_file(&path, true, ctx);
                if self.message.is_empty() {
                    self.message = match remembered {
                        Ok(()) => {
                            let hint = self.settings.keys.hint("the timing window", &Action::TimingWindow);
                            format!("Created. Add a red line in {hint} to set the BPM.")
                        }
                        Err(e) => e,
                    };
                }
            }
            Err(e) => self.message = e,
        }
    }

    /// Creates a difficulty from the open one as it is now, and opens it in a new tab.
    fn create(&mut self, name: &str, copy_objects: bool, ctx: &egui::Context) {
        self.dialog = Dialog::None;
        let Some(editor) = &self.tab.editor else { return };
        match editor.create_difficulty(name, copy_objects) {
            Ok(path) => {
                self.files_changed();
                self.open_file(&path, true, ctx);
                if self.message.is_empty() {
                    self.message = format!("Created {}.", name.trim());
                }
            }
            Err(e) => self.message = e,
        }
    }

    fn save(&mut self, overwrite: bool, next: Option<Next>, ctx: &egui::Context) {
        if self.tabs.active_text().is_some() {
            self.save_text(overwrite, next, ctx);
            return;
        }
        let staged = self.tab.staged().is_some();
        let Some(editor) = &mut self.tab.editor else { return };
        self.dialog = Dialog::None;
        let old_path = editor.path().to_path_buf();
        // Another program may have written it.
        let before = self.history_folder.as_ref().and_then(|_| std::fs::read(&old_path).ok());
        match editor.save(overwrite) {
            Ok(saved) => {
                let path = editor.path().to_path_buf();
                self.message = if staged { "Saved, without the staged changes." } else { "Saved." }.into();
                match saved {
                    Saved::SameName => {}
                    Saved::Renamed => {
                        self.tabs.rename_text(&old_path, &path);
                        self.save_session();
                    }
                    Saved::NotRenamed(why) => {
                        self.message = format!("Saved, but the file keeps its old name: {why}");
                    }
                }
                if let Some(folder) = &self.history_folder
                    && let Err(e) = history::record(folder, &old_path, before.as_deref(), &path)
                {
                    self.message = e;
                }
                self.show_banner(ctx);
                self.files_changed();
                self.update_title(ctx);
                if let Some(next) = next {
                    self.request(next, ctx);
                }
            }
            Err(SaveError::ChangedOnDisk) => self.dialog = Dialog::Overwrite(next),
            Err(e) => {
                self.cancel_dialog();
                self.message = format!("Not saved: {e}");
                self.show_banner(ctx);
            }
        }
    }

    /// Shows the message about saving across the playfield.
    fn show_banner(&mut self, ctx: &egui::Context) {
        let (text, seconds) = match self.message.as_str() {
            "Saved." => ("Beatmap saved".into(), 1.0),
            other => (other.to_string(), 4.0),
        };
        self.banner = Some(Banner { text, until: ctx.input(|i| i.time) + seconds });
    }

    /// Looks at the files again that are shown or checked.
    fn files_changed(&mut self) {
        self.explorer.refresh();
        self.difficulties.refresh();
        self.storyboards.look_again();
        self.aimod.look_again();
        self.history.look_again();
    }

    /// Takes over a songs folder that was chosen.
    fn use_songs(&mut self, folder: &Path) {
        self.dialog = Dialog::None;
        self.settings.songs_folder = folders::songs_in(folder).to_string_lossy().into_owned();
        self.save_settings();
        self.follow_songs();
        self.choose_skin();
    }

    /// Shows the maps of the songs folder in the settings.
    fn follow_songs(&mut self) {
        if folders::choose_songs(&self.settings.songs_folder) {
            self.explorer = Explorer::new(folders::find_songs());
        }
    }

    /// Uses the skin from the settings.
    fn choose_skin(&mut self) {
        let folder = self.settings.skin_folder(&self.settings.skin);
        if self.skin.as_ref().map(Skin::folder) != folder.as_deref() {
            self.skin = folder.and_then(|f| Skin::open(&f));
        }
        if let Some(editor) = &mut self.tab.editor {
            editor.skin_colours = self.skin.as_ref().map_or(vec![], |s| s.combo_colours().to_vec());
        }
    }

    /// Jumps to a timestamp that was clicked in another program.
    fn follow_link(&mut self, ctx: &egui::Context) {
        let Some(to) = self.links.as_ref().and_then(links::Listener::next) else { return };
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.message = if matches!(self.dialog, Dialog::None) {
            // What was being dragged may be another object then.
            (self.tab.drag, self.tab.preview) = (Drag::None, None);
            self.go_to(&to)
        } else {
            "Answer the question first, then click the link again.".into()
        };
    }

    /// Goes to a timestamp in the active tab. Returns what to tell the user.
    fn go_to(&mut self, to: &Timestamp) -> String {
        let Some(editor) = &mut self.tab.editor else {
            return "Open a map first, then click the link again.".into();
        };
        let found = editor.go_to(to);
        let time = timestamp(f64::from(to.time));
        match to.combo_numbers.len() {
            0 => format!("Went to {time}."),
            n => format!("Went to {time} and selected {found} of {n} objects."),
        }
    }

    fn history_panel(&mut self, ui: &mut egui::Ui) {
        let Some(editor) = &self.tab.editor else { return };
        match self.history.show(ui, self.history_folder.as_deref(), editor) {
            Ok(None) => {}
            Ok(Some(_)) if self.tab.staged().is_some() => {
                self.message = "Apply or discard the changes in the open windows first.".into();
            }
            Ok(Some(version)) => {
                let restored = self.tab.editor.as_mut().is_some_and(|e| e.restore(&version));
                let text =
                    if restored { "Restored. Undo goes back." } else { "The map is already like this." };
                self.message = text.into();
                self.update_title(ui.ctx());
                ui.ctx().request_repaint();
            }
            Err(e) => self.message = e,
        }
    }

    /// Packs the map in the background, because large ones take a while.
    fn start_export(&mut self, ctx: &egui::Context) {
        let Some(editor) = &self.tab.editor else { return };
        if self.export.is_some() {
            self.message = "The last export is still running.".into();
            return;
        }
        if self.tab.staged().is_some() || editor.is_dirty() {
            self.message = "Save first. The package has the files as they are on disk.".into();
            return;
        }
        let target = match export::target(editor.map(), editor.path(), folders::find_songs().as_deref()) {
            Ok(target) => target,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        let folder = editor.path().parent().unwrap_or(Path::new(".")).to_path_buf();
        let (send, result) = mpsc::channel();
        let ctx = ctx.clone();
        let thread = std::thread::spawn(move || {
            let message = match export::export(&folder, &target) {
                Ok(()) => format!("Exported to {}", target.display()),
                Err(e) => e,
            };
            // Nobody is left to tell if the window was closed.
            let _ = send.send(message);
            ctx.request_repaint();
        });
        self.message = "Exporting…".into();
        self.export = Some((result, thread));
    }

    fn follow_export(&mut self) {
        let Some((result, _)) = &self.export else { return };
        match result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Ok(message) => self.message = message,
            Err(mpsc::TryRecvError::Disconnected) => self.message = "Not exported.".into(),
        }
        self.export = None;
    }

    /// Unpacks a downloaded map into the songs folder in the background.
    fn start_import(&mut self, package: &Path, ctx: &egui::Context) {
        if self.import.is_some() {
            self.message = "The last import is still running.".into();
            return;
        }
        let Some(songs) = self.explorer.root().map(Path::to_path_buf).or_else(folders::find_songs) else {
            self.message = "The songs folder was not found. Choose it under Settings → Folders.".into();
            return;
        };
        let (send, result) = mpsc::channel();
        let (package, ctx) = (package.to_path_buf(), ctx.clone());
        let thread = std::thread::spawn(move || {
            // Nobody is left to tell if the window was closed.
            let _ = send.send(import::import(&package, &songs));
            ctx.request_repaint();
        });
        self.message = "Importing…".into();
        self.import = Some((result, thread));
    }

    fn follow_import(&mut self, ctx: &egui::Context) {
        let Some((result, _)) = &self.import else { return };
        let result = match result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Ok(result) => result,
            Err(mpsc::TryRecvError::Disconnected) => Err("Not imported.".into()),
        };
        self.import = None;
        let imported = match result {
            Ok(imported) => imported,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        self.files_changed();
        self.message.clear();
        self.open_file(&imported.map, true, ctx);
        if self.message.is_empty() {
            let folder = imported.map.parent().and_then(Path::file_name).unwrap_or_default();
            let folder = folder.to_string_lossy();
            self.message = if imported.was_there {
                format!("“{folder}” was in the songs folder already. Nothing in it was changed.")
            } else {
                format!("Imported “{folder}”.")
            };
        }
    }

    fn set_background(&mut self, image: &Path) {
        self.dialog = Dialog::None;
        self.message = match &mut self.tab.editor {
            Some(editor) => match editor.set_background(image) {
                Ok(()) => "Changed the background of this difficulty.".into(),
                Err(e) => e,
            },
            None => "Open a beatmap first, then drop its background image.".into(),
        };
    }

    /// Finds the background's file again after its name in the map changed.
    fn follow_background(&mut self) {
        let Some(editor) = &self.tab.editor else { return };
        let name = editor.map().background();
        if self.tab.background_name.as_deref() != name {
            self.tab.background_name = name.map(str::to_string);
            self.tab.background_file = editor.background_path();
        }
    }

    /// Reads the storyboard if it is turned on.
    fn follow_storyboard(&mut self, ctx: &egui::Context) {
        let editor = self.tab.editor.as_ref().filter(|_| self.settings.storyboard);
        let Some(editor) = editor else {
            if self.storyboards.board().is_some_and(|b| !b.sounds.is_empty()) {
                self.sounds_revision = None;
            }
            self.storyboards.close();
            return;
        };
        if self.storyboards.follow(ctx, editor.map(), editor.path(), editor.revision()) {
            // It can have sounds.
            self.sounds_revision = None;
        }
    }

    /// Reads the waveform of the song if it is turned on.
    fn follow_wave(&mut self, ctx: &egui::Context) {
        let has_song = self.player.is_some() && self.tab.editor.is_some() && self.settings.waveform;
        let song = self.song.as_deref().filter(|_| has_song);
        if let Err(e) = self.wave.follow(ctx, song) {
            self.message = format!("The waveform cannot be shown: {e}");
        }
    }

    fn update_title(&self, ctx: &egui::Context) {
        let other = self.tabs.active().map_or("eclipsu", |t| &t.name).to_string();
        let title = self.tab.editor.as_ref().map_or(other, |e| {
            let get = |key| e.map().get("Metadata", key).unwrap_or("");
            format!("{} - {} [{}]", get("Artist"), get("Title"), get("Version"))
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    // --- Actions ---

    /// Runs the action of a key. All that a held key changes until it is released is one undo step.
    fn run_key(&mut self, action: Action, is_held: bool, ctx: &egui::Context) {
        let newest = |app: &Self| app.tab.editor.as_ref().map(Editor::newest_step);
        let before = newest(self);
        self.run(action, ctx);
        let after = newest(self);
        let first = self.tab.held_step.filter(|_| is_held);
        if after == before {
            self.tab.held_step = first;
            return;
        }
        if let (Some(first), Some(editor)) = (first, &mut self.tab.editor) {
            editor.join_step(first);
        }
        self.tab.held_step = after;
    }

    /// The page of the open difficulty on the osu! website, if it was uploaded.
    fn web_page(&self) -> Option<String> {
        let id = self.tab.editor.as_ref()?.beatmap_id()?;
        Some(format!("https://osu.ppy.sh/beatmaps/{id}"))
    }

    fn run(&mut self, action: Action, ctx: &egui::Context) {
        // The action may change the object that a preview was made from.
        if self.tab.drag.has_preview() {
            self.tab.drag = Drag::None;
        }
        if let Action::SwitchTab(by) = action {
            // The fields of open windows apply what was typed before the tab changes.
            ctx.memory_mut(|m| m.stop_text_input());
            self.tab_request = self.tabs.beside(by).map(TabRequest::Activate);
            return;
        }
        match &action {
            Action::CloseTab => {
                ctx.memory_mut(|m| m.stop_text_input());
                self.tab_request = self.tabs.active().map(|t| TabRequest::Close(t.id));
                return;
            }
            Action::Settings => {
                self.settings_window.open = !self.settings_window.open;
                return;
            }
            Action::Import => {
                self.dialog = Dialog::Open(OpenDialog::package());
                return;
            }
            Action::Mod(which) => {
                self.mods.toggle(*which);
                // It started at a place that may be somewhere else now.
                self.tab.drag = Drag::None;
                ctx.request_repaint();
                return;
            }
            Action::Explorer => return self.toggle_explorer(),
            Action::SearchSongs => return self.search_songs(ctx),
            Action::Difficulties => return self.choose_difficulty(ctx),
            Action::AiMod => return self.toggle_panel(PanelTab::AiMod),
            Action::History => return self.toggle_panel(PanelTab::History),
            Action::TimingLines => return self.toggle_panel(PanelTab::Timing),
            Action::ShowFolder => {
                if let Some(path) = self.tabs.active().map(|t| t.path.clone()) {
                    self.show_folder(&path);
                }
                return;
            }
            Action::ShowWebsite => {
                self.message = match self.web_page().map(crate::folders::open) {
                    Some(Ok(())) => String::new(),
                    Some(Err(e)) => format!("Could not open the browser: {e}"),
                    None => "This difficulty has no beatmap ID, so it has no page.".into(),
                };
                return;
            }
            Action::ShowText => {
                self.explorer_request = self.tabs.active().map(|t| (t.path.clone(), true, true));
                return;
            }
            Action::ChangeVolume(percent) => {
                let saved = self.settings.change_master(*percent);
                self.message = format!("Volume {}%", self.settings.master);
                self.apply_volume(saved.map(|()| true));
                return;
            }
            _ => {}
        }
        if let Some(audio) = self.tabs.active_file().and_then(FileView::audio) {
            const STEP: f64 = 1000.0;
            match action {
                Action::TogglePlay => audio.toggle(),
                Action::PlayFromStart | Action::JumpToStart => audio.seek(0.0),
                Action::JumpToEnd => audio.seek(f64::INFINITY),
                Action::SeekTicks(n) => audio.seek(audio.time + f64::from(n) * STEP),
                _ => {}
            }
            if action == Action::PlayFromStart && !audio.is_playing() {
                audio.toggle();
            }
            ctx.request_repaint();
            return;
        }
        if action == Action::NewMap {
            self.dialog = Dialog::Open(OpenDialog::song());
            return;
        }
        if action == Action::Save {
            self.save(false, None, ctx);
            return;
        }
        if action == Action::Cancel {
            // An open menu or list is closed by egui.
            if egui::Popup::is_any_open(ctx) {
                return;
            }
            // Only what is being typed is given up.
            if self.tab.timing.is_editing() || self.tab.timing_panel.is_editing() {
                return;
            }
            if matches!(self.tab.draft, Draft::None) && self.has_popup() {
                self.closes_popup = true;
                return;
            }
        }
        let shown_panel = self.shown_panel();
        let is_hidden = |tab| self.settings.attach_windows && shown_panel != Some(tab);
        let hidden_timing = is_hidden(PanelTab::Timing);
        let hidden_setup = is_hidden(PanelTab::Setup);
        let Some(editor) = &mut self.tab.editor else { return };
        match action {
            Action::Difficulties
            | Action::Import
            | Action::Settings
            | Action::SearchSongs
            | Action::NewMap
            | Action::Save
            | Action::SwitchTab(_)
            | Action::CloseTab
            | Action::Mod(_)
            | Action::Explorer
            | Action::AiMod
            | Action::History
            | Action::TimingLines
            | Action::ShowFolder
            | Action::ShowWebsite
            | Action::ShowText
            | Action::ChangeVolume(_) => {}
            Action::Export => self.start_export(ctx),
            Action::SetBackground => self.dialog = Dialog::Open(OpenDialog::image()),
            Action::AddBreak => {
                let result = editor.add_break();
                self.report(result);
            }
            Action::RemoveBreak => {
                let result = editor.remove_break();
                self.report(result);
            }
            Action::ResetBreaks => {
                self.message = match editor.reset_breaks() {
                    true => String::new(),
                    false => "All breaks fill their gaps already.".into(),
                };
            }
            Action::SetPreviewPoint => {
                editor.set_preview_point();
                self.message = "The song's preview starts here.".into();
            }
            Action::NewDifficulty => {
                let taken = difficulty_names(editor.path());
                self.dialog = Dialog::NewDifficulty { name: String::new(), copy_objects: false, taken };
            }
            Action::SelectAll | Action::Delete | Action::Undo | Action::Redo
                if self.tab.timing.focused_draft().is_some_and(|d| {
                    // With nothing staged, undo is about changes that were applied.
                    d.is_staged() || !matches!(action, Action::Undo)
                }) =>
            {
                let Some(draft) = self.tab.timing.focused_draft() else { return };
                let mut result = Ok(());
                match action {
                    Action::SelectAll => draft.select_all(),
                    Action::Delete => result = draft.delete(),
                    Action::Undo => drop(draft.undo()),
                    // The draft has nothing to redo after it was applied.
                    _ if !draft.redo() && !draft.is_staged() => drop(editor.redo()),
                    _ => {}
                }
                self.report(result);
            }
            Action::Undo | Action::Redo
                if self.tab.timing.is_staged() && editor.undo_changes_timing(action == Action::Redo) =>
            {
                self.message = "Apply or discard the staged timing changes first.".into();
            }
            Action::Undo | Action::Redo => {
                if action == Action::Undo {
                    editor.undo();
                } else {
                    editor.redo();
                }
                // It shows the name of the difficulty, which song setup can change.
                self.update_title(ctx);
            }
            Action::TimingWindow => {
                if self.tab.timing.open && !hidden_timing {
                    self.close_window(Staged::Timing);
                } else {
                    self.tab.timing.open(editor);
                    self.show_attached(PanelTab::Timing);
                }
            }
            Action::SetupWindow => {
                if self.tab.setup.open && !hidden_setup {
                    self.close_window(Staged::Setup);
                } else {
                    self.tab.setup.open = true;
                    self.show_attached(PanelTab::Setup);
                }
            }
            Action::AddTimingPoint(red) => {
                let result = self.tab.timing.add(editor, red);
                self.show_attached(PanelTab::Timing);
                self.report(result);
            }
            Action::DeleteTimingPoint => {
                let result = match self.tab.timing.draft() {
                    Some(draft) => draft.delete_current(editor.time),
                    None => editor.delete_current_point(),
                };
                self.report(result);
            }
            Action::AddBookmark => {
                self.message = match editor.add_bookmark() {
                    true => String::new(),
                    false => "There already is a bookmark here.".into(),
                };
            }
            Action::RemoveBookmark => {
                self.message = match editor.remove_bookmark() {
                    true => String::new(),
                    false => "There is no bookmark within 2 seconds.".into(),
                };
            }
            Action::SelectAll => editor.select_all(),
            Action::Copy => self.copy(ctx),
            Action::Cut => {
                self.copy(ctx);
                if let Some(editor) = &mut self.tab.editor {
                    editor.delete_selection();
                }
            }
            Action::Paste(text) => self.paste(&text),
            Action::Clone => drop(editor.clone_selection()),
            Action::Delete => editor.delete_selection(),
            Action::Reverse => {
                if self.can_transform()
                    && let Some(editor) = &mut self.tab.editor
                {
                    editor.reverse_selection();
                }
            }
            Action::Transform(transform) => self.transform(transform),
            Action::TransformBy(kind) => {
                if self.can_transform() {
                    self.tab.transform = Some(TransformWindow::new(kind));
                    (self.tab.generate, self.tab.tumours) = (None, None);
                }
            }
            Action::MergeSliders => {
                if self.can_transform()
                    && let Some(editor) = &mut self.tab.editor
                {
                    let result = editor.merge_sliders();
                    self.report(result);
                }
            }
            Action::Tumours => {
                if self.can_transform() {
                    (self.tab.transform, self.tab.generate) = (None, None);
                    self.tab.tumours = Some(TumourWindow::default());
                }
            }
            Action::Pens => self.tab.pens.toggle(),
            Action::ChangeVelocity(hundredths) => {
                if self.tab.timing.is_staged() {
                    self.message = STAGED_FIRST.into();
                    return;
                }
                if self.locked && !editor.selection().is_empty() {
                    self.message = LOCKED.into();
                    return;
                }
                let time = match self.tab.draft {
                    Draft::Slider { time, .. } => time,
                    _ => editor.placement_time(),
                };
                self.message = match editor.change_velocity(f64::from(hundredths) / 100.0, time) {
                    Ok(velocity) => format!("Slider velocity {velocity:.2}x"),
                    Err(why) => why.into(),
                };
            }
            Action::Generate(kind) => {
                if kind == generate_window::Kind::Stream {
                    if !self.can_transform() {
                        return;
                    }
                    if self.tab.editor.as_ref().is_none_or(|e| e.stream_slider().is_none()) {
                        self.message = "Select one slider first.".into();
                        return;
                    }
                }
                (self.tab.transform, self.tab.tumours) = (None, None);
                self.tab.generate = self.tab.editor.as_ref().map(|e| GenerateWindow::new(kind, e));
            }
            Action::Cancel => {
                if matches!(self.tab.draft, Draft::None) {
                    editor.clear_selection();
                }
                self.tab.draft = Draft::None;
                self.tab.drag = Drag::None;
            }
            Action::Tool(tool) => {
                self.tab.tool = tool;
                self.tab.draft = Draft::None;
                self.tab.drag = Drag::None;
            }
            Action::NewCombo => {
                if editor.selection().is_empty() {
                    toggle_next_combo(&mut self.tab.new_combo, editor);
                } else {
                    editor.toggle_new_combo();
                }
            }
            Action::ComboColour(colour) => {
                if !editor.selection().is_empty() {
                    editor.set_combo_colour(colour);
                } else if editor.next_colour == Some(colour) {
                    // A second click takes it back.
                    (self.tab.new_combo, editor.next_colour) = (false, None);
                } else {
                    (self.tab.new_combo, editor.next_colour) = (true, Some(colour));
                }
            }
            Action::NextComboColour => {
                let count = editor.combo_colours().len();
                if !editor.selection().is_empty() {
                    let next = editor.selected_colour().map_or(0, |c| (c + 1) % count);
                    editor.set_combo_colour(next);
                } else {
                    // The first press only starts a new combo, with the colour it has anyway.
                    let now = if self.tab.new_combo { 1 } else { 0 };
                    let colour = editor.next_colour.unwrap_or(editor.following_colour());
                    (self.tab.new_combo, editor.next_colour) = (true, Some((colour + now) % count));
                }
            }
            Action::Addition(addition) => {
                editor.toggle_addition(addition);
                self.play_addition(addition);
            }
            Action::SampleSet(part, set) => drop(editor.set_sample_set(part, set)),
            Action::GridSnap => self.grid_snap = !self.grid_snap,
            Action::DistanceSnap => self.distance_snap = !self.distance_snap,
            Action::CycleGrid => {
                let i = GRID_SIZES.iter().position(|&g| g == editor.grid_size).unwrap_or(0);
                editor.grid_size = GRID_SIZES[(i + 1) % GRID_SIZES.len()];
            }
            Action::SetGrid(size) => editor.grid_size = size,
            Action::LockNotes => self.locked = !self.locked,
            Action::SetDivisor(divisor) => editor.divisor = divisor,
            Action::JumpToStart => {
                let first = editor.map().objects.first().map_or(0.0, |o| f64::from(o.time));
                // Pressing it again at the first object goes to the start of the song.
                editor.seek(if (editor.time - first).abs() < 1.0 { 0.0 } else { first });
            }
            Action::JumpToEnd => {
                let last = editor.map().objects.last().map_or(editor.length(), |o| f64::from(o.time));
                // Pressing it again at the last object goes to the end of the song.
                editor.seek(if (editor.time - last).abs() < 1.0 { editor.length() } else { last });
            }
            Action::SeekTicks(n) => editor.seek_ticks(n),
            Action::SeekTimingPoint(n) => editor.seek_timing_point(n),
            Action::NudgeOrBookmark(x, y) => {
                if editor.selection().is_empty() {
                    if x != 0 {
                        editor.seek_bookmark(x);
                    } else {
                        self.set_speed(self.speed - y * 25);
                    }
                } else if !self.locked {
                    // Up is up on the screen.
                    editor.move_selection(x, if self.mods.hard_rock { -y } else { y });
                }
            }
            Action::TogglePlay => {
                if self.is_playing() {
                    self.pause();
                } else {
                    self.play();
                }
            }
            Action::PlayFromStart => {
                editor.seek(0.0);
                self.play();
            }
            Action::ChangeSpeed(percent) => self.set_speed(self.speed + percent),
            Action::NudgeTime(n) => {
                if !self.locked {
                    editor.nudge_selection_time(n);
                }
            }
        }
    }

    /// Changes that are shown but not applied yet.
    fn previews(&self) -> Option<&Previews> {
        if self.tab.drag.has_preview() {
            return self.tab.preview.as_ref();
        }
        // While the selection is dragged, it is not where the result would be.
        let dragging = !matches!(self.tab.drag, Drag::None | Drag::Box { .. } | Drag::TimelineBox { .. });
        if dragging {
            return None;
        }
        let tumours = self.tab.tumours.as_ref().and_then(TumourWindow::previews);
        tumours.or_else(|| self.tab.transform.as_ref()?.previews())
    }

    /// Whether objects are selected and may be moved. Says why if not.
    fn can_transform(&mut self) -> bool {
        let empty = self.tab.editor.as_ref().is_none_or(|e| e.selection().is_empty());
        self.message = match (empty, self.locked) {
            (true, _) => "Select some objects first.",
            (_, true) => LOCKED,
            _ => "",
        }
        .into();
        !empty && !self.locked
    }

    fn transform(&mut self, transform: Transform) {
        if !self.can_transform() {
            return;
        }
        let Some(editor) = &mut self.tab.editor else { return };
        editor.transform(transform);
        if editor.selected_objects().any(|o| is_outside(o.pos)) {
            self.message = "Some of the objects are outside the playfield.".into();
        }
    }

    fn show_transform(&mut self, ctx: &egui::Context) {
        let (Some(editor), Some(window)) = (&self.tab.editor, &mut self.tab.transform) else { return };
        let corner = self.playfield_area.min + egui::vec2(8.0, 8.0);
        match window.show(ctx, editor, corner) {
            Some(transform_window::Request::Apply) => {
                let transform = window.transform();
                self.tab.transform = None;
                self.transform(transform);
            }
            Some(transform_window::Request::Close) => self.tab.transform = None,
            None => {}
        }
    }

    fn show_tumours(&mut self, ctx: &egui::Context) {
        let (Some(editor), Some(window)) = (&mut self.tab.editor, &mut self.tab.tumours) else { return };
        let corner = self.playfield_area.min + egui::vec2(8.0, 8.0);
        match window.show(ctx, editor, corner) {
            Some(tumour_window::Request::Apply(grown)) => {
                if self.locked {
                    self.message = LOCKED.into();
                } else if grown.velocity().is_some() && self.tab.timing.is_staged() {
                    self.message = STAGED_FIRST.into();
                    return;
                } else {
                    editor.grow(&grown);
                }
                self.tab.tumours = None;
                ctx.request_repaint();
            }
            Some(tumour_window::Request::Close) => self.tab.tumours = None,
            None => {}
        }
    }

    fn show_generate(&mut self, ctx: &egui::Context) {
        let (Some(editor), Some(window)) = (&mut self.tab.editor, &mut self.tab.generate) else { return };
        let corner = self.playfield_area.min + egui::vec2(8.0, 8.0);
        match window.show(ctx, editor, corner) {
            Some(generate_window::Request::Apply) => {
                let what = window.what(editor);
                let makes_polygon = matches!(what, Generate::Polygon { .. });
                if !makes_polygon && self.locked {
                    self.message = LOCKED.into();
                } else if editor.generate(what, makes_polygon && self.tab.new_combo) {
                    self.tab.new_combo &= !makes_polygon;
                }
                self.tab.generate = None;
                // The playfield was already drawn in this frame.
                ctx.request_repaint();
            }
            Some(generate_window::Request::Close) => self.tab.generate = None,
            None => {}
        }
    }

    fn report(&mut self, result: Result<(), &str>) {
        self.message = result.err().unwrap_or_default().into();
    }

    // --- Playback ---

    fn is_playing(&self) -> bool {
        self.player.as_ref().is_some_and(Player::is_playing)
    }

    fn play(&mut self) {
        let Some(editor) = &self.tab.editor else { return };
        let Some(player) = &mut self.player else {
            self.message = "The song of this beatmap cannot be played.".into();
            return;
        };
        self.heard = editor.time;
        if !player.is_playing() {
            // Also finds files that were added or changed since.
            self.sounds_revision = None;
            self.send_sounds();
        }
        let (Some(editor), Some(player)) = (&self.tab.editor, &mut self.player) else { return };
        if let Err(e) = player.play(editor.time, f64::from(self.speed) / 100.0) {
            player.pause();
            self.message = format!("Cannot play sound: {e}");
        }
    }

    /// Gives the player the hitsounds of the map as it is now.
    fn send_sounds(&mut self) {
        let Some(revision) = self.tab.editor.as_ref().map(Editor::revision) else { return };
        if self.player.is_none() || self.sounds_revision == Some(revision) {
            return;
        }
        self.open_sounds();
        let (Some(editor), Some(library)) = (&self.tab.editor, &mut self.sounds) else { return };
        let mut sounds = library.resolve(editor.hit_sounds());
        if let Some(board) = self.storyboards.board().filter(|b| !b.sounds.is_empty()) {
            sounds.extend(library.storyboard(&board.sounds));
            sounds.sort_by(|a, b| a.time.total_cmp(&b.time));
        }
        if let Some(player) = &mut self.player {
            player.set_sounds(sounds);
        }
        self.sounds_revision = Some(revision);
    }

    /// Plays a whistle, finish or clap that was just added.
    fn play_addition(&mut self, addition: Addition) {
        if !self.settings.play_additions {
            return;
        }
        let Some(sound) = self.tab.editor.as_ref().and_then(|e| e.addition_sound(addition)) else { return };
        self.open_sounds();
        let Some(library) = &mut self.sounds else { return };
        for sound in library.resolve(vec![sound]) {
            self.feedback.play_sample(sound.sample, sound.volume * self.settings.volume().effects);
        }
    }

    /// Finds the sounds for the folder of the map.
    fn open_sounds(&mut self) {
        let Some(folder) = self.tab.editor.as_ref().and_then(|e| e.path().parent()) else { return };
        let library = match self.sounds.take() {
            Some(library) if library.map_folder() == folder => library,
            _ => {
                let library = SoundLibrary::new(folder, &folders::songs());
                if !library.has_built_in() {
                    self.message = "osu! was not found, so only this map's own hitsounds are played.".into();
                }
                library
            }
        };
        let library = self.sounds.insert(library);
        library.set_skin(self.settings.skin_folder(&self.settings.hitsound_skin));
    }

    /// Uses the volumes after `Settings` changed them.
    fn apply_volume(&mut self, changed: Result<bool, String>) {
        if let Err(e) = changed {
            self.message = e;
        } else if changed == Ok(false) {
            return;
        }
        if let Some(player) = &mut self.player {
            player.set_volume(self.settings.volume());
        }
    }

    fn pause(&mut self) {
        if let Some(player) = &mut self.player {
            player.pause();
        }
    }

    fn set_speed(&mut self, percent: i32) {
        self.speed = percent.clamp(*speed_bar::RANGE.start(), *speed_bar::RANGE.end());
        if self.is_playing() {
            self.play();
        }
    }

    /// Moves the editor along with the song.
    fn follow_song(&mut self, ctx: &egui::Context) {
        let (Some(editor), Some(player)) = (&mut self.tab.editor, &mut self.player) else { return };
        if !player.is_playing() {
            self.next_frame = None;
            return;
        }
        if let Some(e) = player.take_error() {
            self.message = format!("Playback stopped: {e}");
            player.pause();
            return;
        }
        editor.seek(player.position());
        self.heard = editor.time;
        if player.has_ended() {
            player.pause();
        } else if self.settings.slow_playback {
            ctx.request_repaint_after(until_next_frame(&mut self.next_frame, Instant::now()));
        } else {
            ctx.request_repaint();
        }
    }

    /// Makes the song follow if something else moved the editor's time.
    fn follow_editor(&mut self) {
        if !self.is_playing() {
            return;
        }
        // Does nothing unless the map was changed.
        self.send_sounds();
        if self.tab.editor.as_ref().is_some_and(|e| e.time != self.heard) {
            self.play();
        }
    }

    fn copy(&mut self, ctx: &egui::Context) {
        let Some(editor) = &self.tab.editor else { return };
        self.copied = editor.copy();
        ctx.copy_text(self.copied.text.clone());
        self.message = match self.copied.objects.len() {
            0 => "Copied the current time.".into(),
            1 => "Copied 1 object.".into(),
            n => format!("Copied {n} objects."),
        };
    }

    /// Pastes the copied objects, unless `text` is a timestamp copied since then from
    /// somewhere else. A timestamp has too little information to create objects from,
    /// so it is used to find the objects it refers to.
    fn paste(&mut self, text: &str) {
        let Some(editor) = &mut self.tab.editor else { return };
        let other = Timestamp::parse(text).filter(|_| text.trim() != self.copied.text.trim());
        if other.is_none()
            && let Some(unfitting) = editor.paste_copied(&self.copied, editor.placement_time())
        {
            self.message = match unfitting {
                0 => String::new(),
                1 => "1 slider has another length in beats here, because the slider velocity differs.".into(),
                n => format!(
                    "{n} sliders have another length in beats here, because the slider velocity differs."
                ),
            };
            return;
        }
        self.message = match other.or_else(|| Timestamp::parse(text)) {
            Some(to) => self.go_to(&to),
            None => "There is nothing to paste.".into(),
        };
    }

    // --- Playfield ---

    fn playfield(&mut self, ui: &mut egui::Ui) {
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.playfield_area = area;
        let Some(editor) = &mut self.tab.editor else { return };
        editor.set_mods(self.mods);
        let view = View::fit(area).flipped(editor.is_flipped());
        let (pointer, modifiers) = ui.input(|i| (i.pointer.clone(), input::held(i)));
        let hover = response.contains_pointer().then(|| pointer.latest_pos()).flatten();
        let to_grid = self.grid_snap != modifiers.shift;
        let by_distance = self.distance_snap != modifiers.alt;
        if hover.is_some() && modifiers.alt {
            let step = if modifiers.shift { 0.01 } else { 0.1 };
            let steps = self.wheel.steps(ui.ctx());
            if steps != 0 {
                editor.set_spacing(editor.spacing() - f64::from(steps) * step);
                // The panels were already drawn in this frame.
                ui.ctx().request_repaint();
            }
        }
        let is_drawing = self.tab.pens.is_drawing();
        if is_drawing {
            let pixel = 1.0 / view.scale;
            // Every movement counts, because there can be several in one frame.
            let mut is_down = self.tab.pens.is_held();
            for event in ui.input(|i| i.events.clone()) {
                match event {
                    egui::Event::PointerMoved(p) => {
                        self.tab.pens.draw(view.to_osu(p), false, is_down, false, pixel);
                    }
                    egui::Event::PointerButton { pos, button, pressed, .. } => {
                        let starts = pressed && hover.is_some();
                        let left = button == egui::PointerButton::Primary;
                        let remove = starts && button == egui::PointerButton::Secondary;
                        is_down = if left { starts } else { is_down };
                        self.tab.pens.draw(view.to_osu(pos), starts && left, is_down, remove, pixel);
                    }
                    _ => {}
                }
            }
            if !pointer.primary_down() {
                self.tab.pens.release(pixel);
            }
            if hover.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
        }
        // The pens take the mouse, and everything below sees none.
        let hover = hover.filter(|_| !is_drawing);
        let mut snaps_outside = false;
        // Presses only count over the playfield; a drag may leave it.
        let pressed = hover.filter(|_| pointer.primary_pressed()).map(|p| view.to_osu(p));
        let right_pressed = hover.filter(|_| pointer.secondary_pressed()).map(|p| view.to_osu(p));
        let cursor = pointer.latest_pos().map(|p| view.to_osu(p));

        if self.tab.tool == Tool::Select {
            // A little around the square counts too, so that small ones can be hit.
            let reach = self.settings.node_size as f32 / 2.0 + 4.0;
            let anchor_at = |editor: &Editor, at| editor.pick_anchor(at, reach / view.scale);
            let mut pressed_anchor = pressed.and_then(|at| anchor_at(editor, at));
            // Points of a slider that is not selected can be dragged at once. Its head cannot,
            // because that is where whole sliders are usually grabbed.
            let mut is_new = false;
            if pressed.is_some() {
                self.tab.pressed_point = None;
            }
            if let (Some(at), Some(id), None) = (pressed, self.tab.hovered, pressed_anchor)
                && !modifiers.ctrl
                && !modifiers.shift
                && !self.locked
                && editor.has_point_at(id, at, reach / view.scale)
            {
                self.tab.range_start = Some(id);
                if editor.selection().contains(&id) {
                    // A click keeps the other objects selected.
                    self.tab.pressed_point = Some((at, id));
                } else {
                    editor.select_only(id);
                    is_new = true;
                    pressed_anchor = anchor_at(editor, at);
                }
            }
            if pressed.is_some() {
                self.tab.anchor_presses =
                    if pressed_anchor.is_some() { self.tab.anchor_presses + 1 } else { 0 };
                self.tab.preview = None;
            }
            // The head and usually the end of a slider have a control point in their middle.
            let on_slider = |e: &Editor, o: &HitObject, at| match pressed_anchor {
                Some(index) => o.slider().is_some_and(|s| index == 0 || index == s.points.len()),
                None => e.pick(at) == Some(o.id),
            };
            if let Some(at) = pressed
                && !modifiers.ctrl
                // The first click selects the slider, the next one an edge.
                && !is_new
                && editor.active_slider().is_some_and(|(o, _)| on_slider(editor, o, at))
            {
                let edges = editor.edges_at(at);
                // As on the timeline, clicking them again selects the whole slider.
                let edges = edges.filter(|_| edges != editor.selected_edges());
                self.tab.pressed_edges = Some((view.to_screen(at), edges));
            }
            if let (Some(at), Some(index)) = (pressed, pressed_anchor) {
                self.tab.drag = Drag::None;
                if self.locked {
                } else if modifiers.ctrl {
                    cycle_anchor(editor, index, &mut self.message);
                } else if let Some(anchor) = editor.anchor(index) {
                    self.tab.drag = Drag::Anchor { index, grabbed: at, anchor, to: anchor, free: false };
                }
            } else if let Some(at) = pressed
                && modifiers.ctrl
                && !self.locked
                // Anywhere but on another object, which is added to the selection instead.
                && editor.active_slider().is_some_and(|(o, _)| editor.pick(at).is_none_or(|id| id == o.id))
            {
                // The new point can be dragged right away.
                self.tab.drag =
                    match editor.add_anchor(at, to_grid).and_then(|i| Some((i, editor.anchor(i)?))) {
                        Some((index, anchor)) => {
                            Drag::Anchor { index, grabbed: at, anchor, to: anchor, free: false }
                        }
                        None => Drag::None,
                    };
            } else if pressed.is_some() && self.tab.pressed_point.is_some() {
                self.tab.drag = Drag::None;
            } else if let Some(at) = pressed {
                let hit = editor.pick(at);
                if let Some(id) = hit.filter(|_| modifiers.shift) {
                    // A single selected slider is already handled above.
                    self.tab.pressed_range =
                        self.tab.pressed_edges.is_none().then_some((view.to_screen(at), id));
                } else if let Some(id) = hit {
                    self.tab.range_start = Some(id);
                    if modifiers.ctrl {
                        editor.toggle_selected(id);
                    } else if !editor.selection().contains(&id) {
                        editor.select_only(id);
                    }
                }
                let anchor = hit
                    .filter(|id| editor.selection().contains(id) || (modifiers.shift && !modifiers.ctrl))
                    .and_then(|id| editor.map().index_of(id))
                    .map(|i| editor.map().objects[i].pos);
                self.tab.drag = match anchor {
                    Some(anchor) if !self.locked => Drag::Move { grabbed: at, anchor, delta: (0, 0) },
                    Some(_) => Drag::None,
                    None if hit.is_some() => Drag::None,
                    None => Drag::Box { from: at },
                };
            }
            if let (Some((from, id)), Some(at)) = (self.tab.pressed_point, cursor)
                && (at - from).length() * view.scale > CLICK_DISTANCE
            {
                self.tab.pressed_point = None;
                if editor.has_point_at(id, from, reach / view.scale) {
                    editor.select_only(id);
                    if let Some(index) = anchor_at(editor, from)
                        && let Some(anchor) = editor.anchor(index)
                    {
                        self.tab.drag =
                            Drag::Anchor { index, grabbed: from, anchor, to: anchor, free: false };
                    }
                }
            }
            if pointer.primary_released() {
                self.tab.pressed_point = None;
            }
            if let (Drag::Move { grabbed, .. }, Some(at)) = (self.tab.drag, cursor)
                && (at - grabbed).length() * view.scale > CLICK_DISTANCE
                && let Some((_, id)) = self.tab.pressed_range.take()
                && !editor.selection().contains(&id)
            {
                editor.select_only(id);
            }
            if let (Drag::Move { grabbed, anchor, delta }, Some(at)) = (&mut self.tab.drag, cursor) {
                let moved = at - *grabbed;
                // Ignore tiny movements, or a click could shift an off-grid object.
                if *delta != (0, 0) || moved.length() * view.scale > CLICK_DISTANCE {
                    let snapped = if by_distance { editor.snap_drag(moved) } else { None };
                    snaps_outside = snapped.is_some_and(|(x, y)| editor.moves_outside(x, y));
                    let (x, y) = snapped.or_else(|| editor.snap_drag_to_object(moved)).unwrap_or_else(|| {
                        let target = editor.snap_position(Vec2::from(*anchor) + moved, to_grid);
                        (target.x - anchor.x, target.y - anchor.y)
                    });
                    *delta = editor.clamp_move(x, y);
                }
            }
            if let (Drag::Anchor { index, grabbed, anchor, to, free }, Some(at)) =
                (&mut self.tab.drag, cursor)
            {
                let moved = at - *grabbed;
                if to != anchor || moved.length() * view.scale > CLICK_DISTANCE {
                    let target = editor.snap_anchor(Vec2::from(*anchor) + moved, to_grid);
                    if target != *to || *free != modifiers.alt {
                        (*to, *free) = (target, modifiers.alt);
                        // Back at the start means no change, not even to the length.
                        self.tab.preview = if target == *anchor {
                            None
                        } else {
                            editor.move_anchor(*index, target, *free).map(Previews::from)
                        };
                        // The timeline was already drawn in this frame.
                        ui.ctx().request_repaint();
                    }
                }
            }
            if pointer.primary_released() {
                match (self.tab.drag, cursor) {
                    (Drag::Anchor { .. }, _) => {
                        if let Some(preview) = self.tab.preview.take() {
                            editor.apply(preview);
                        }
                        self.tab.drag = Drag::None;
                    }
                    (Drag::Move { delta, .. }, _) => {
                        editor.move_selection(delta.0, delta.1);
                        self.tab.drag = Drag::None;
                    }
                    (Drag::Box { from }, Some(to)) => {
                        editor.select_in_area(from, to, modifiers.ctrl);
                        self.tab.drag = Drag::None;
                    }
                    _ => {}
                }
            }
            if let Some(index) = cursor.and_then(|at| anchor_at(editor, at))
                && response.double_clicked()
                && !is_drawing
                && self.tab.anchor_presses >= 2
                && !modifiers.ctrl
                && !self.locked
            {
                cycle_anchor(editor, index, &mut self.message);
            }
            if let Some(at) = right_pressed {
                self.tab.drag = Drag::None;
                // The head has no point of its own that could be removed.
                let anchor = anchor_at(editor, at).filter(|&i| i > 0);
                // Removing the only point besides the head deletes the slider.
                let handled = anchor.is_some_and(|i| self.locked || editor.remove_anchor(i));
                if let Some(id) = editor.pick(at).filter(|_| !handled) {
                    editor.delete(id);
                }
            }
        } else {
            let left = pressed
                .map(|at| placed_at(editor, self.tab.tool, &self.tab.draft, at, to_grid, by_distance).0);
            let right = right_pressed
                .map(|at| placed_at(editor, self.tab.tool, &self.tab.draft, at, to_grid, by_distance).0);
            place(
                editor,
                self.tab.tool,
                &mut self.tab.draft,
                &mut self.tab.new_combo,
                (left, right),
                modifiers.alt,
                &mut self.message,
            );
        }

        let ghost = hover
            .filter(|_| self.tab.tool != Tool::Select)
            .map(|p| placed_at(editor, self.tab.tool, &self.tab.draft, view.to_osu(p), to_grid, by_distance))
            .and_then(|(at, outside)| {
                snaps_outside = outside;
                ghost(editor, self.tab.tool, &self.tab.draft, at, modifiers.alt)
            });
        let draft_times = if let Draft::Slider { head, points, time } = &self.tab.draft {
            // Outside of the playfield, only the points that are already there count.
            let points = ghost.as_ref().map_or(points, |g| &g.points);
            Some((f64::from(*time), editor.draft_end(*head, points, *time, modifiers.alt)))
        } else {
            None
        };
        if self.tab.draft_times != draft_times {
            self.tab.draft_times = draft_times;
            // The timeline was already drawn in this frame.
            ui.ctx().request_repaint();
        }
        let mut ghosts: Vec<Ghost> = ghost.into_iter().collect();
        if let Some(window) = &self.tab.generate {
            let circles = editor.generated(window.what(editor));
            ghosts.extend(circles.iter().map(|c| Ghost { head: c.pos, points: vec![], path: None }));
        }
        if self.tab.snaps_outside != snaps_outside {
            self.tab.snaps_outside = snaps_outside;
            // The button that shows it was already drawn in this frame.
            ui.ctx().request_repaint();
        }
        self.tab.hovered = match (hover, self.tab.drag) {
            (Some(at), Drag::None) if self.tab.tool == Tool::Select => {
                editor.hovered_slider(view.to_osu(at), self.tab.hovered)
            }
            _ => None,
        };
        let drag = if let Drag::Move { delta, .. } = self.tab.drag { delta } else { (0, 0) };
        let painter = ui.painter_at(area);
        let file = self.tab.background_file.as_deref().filter(|_| self.settings.show_background);
        if !self.settings.show_background {
            self.background.retain(|_| false);
        }
        if let Err(e) = self.background.update(ui.ctx(), file) {
            self.message = format!("The background image cannot be shown: {e}");
        }
        let brightness = self.settings.background_brightness as f32 / 100.0;
        let opacity = self.settings.background_opacity as f32 / 100.0;
        // Never upside down, like the background.
        let storyboard = self.tab.editor.as_ref().and_then(|editor| {
            let (image, place) = (editor.map().background(), (view.origin, view.scale));
            self.storyboards.frame(ui.ctx(), editor.time, image, place, (brightness, opacity))
        });
        let background = &self.background;
        let previews = self.previews();
        let Some(editor) = &self.tab.editor else { return };
        let sliders = self.sliders.as_ref();
        let skin = self.skin.as_ref();
        let (slider_look, blur) = (self.settings.slider_look, self.settings.slider_blur as f32);
        let scene = Scene {
            editor,
            sliders,
            area,
            view,
            background,
            storyboard: storyboard.as_ref(),
            brightness,
            background_opacity: opacity,
            drag,
            previews,
            skin,
            slider_look,
            blur,
            node_size: self.settings.node_size as f32,
            glass_brightness: self.settings.glass_brightness as f32 / 100.0,
            glass_colour: self.settings.glass_colour as f32 / 100.0,
            shadow: Shadow {
                blur: self.settings.shadow_blur as f32,
                opacity: self.settings.shadow_opacity as f32 / 100.0,
            },
            follow_circle: self.settings.follow_circle,
            follow_points: self.settings.follow_points,
            hovered: self.tab.hovered,
        };
        scene.paint(&painter, &ghosts);
        self.tab.pens.paint(&painter, |p| view.to_screen(p), view.scale);
        if let (Drag::Box { from }, Some(to)) = (self.tab.drag, cursor) {
            selection_box(&painter, Rect::from_two_pos(view.to_screen(from), view.to_screen(to)));
        }
        if self.banner.as_ref().is_some_and(|b| !b.paint(&painter, area)) {
            self.banner = None;
        }
    }

    /// Selects the pressed slider edges if the press was a click and not a drag.
    fn finish_click(&mut self, ctx: &egui::Context) {
        let pointer = ctx.input(|i| i.pointer.clone());
        if !pointer.primary_released() {
            return;
        }
        if let Some((from, edges)) = self.tab.pressed_edges.take()
            && let Some(editor) = &mut self.tab.editor
            && pointer.latest_pos().is_some_and(|to| to.distance(from) <= CLICK_DISTANCE)
        {
            editor.select_edges(edges);
            // Everything was already drawn in this frame.
            ctx.request_repaint();
        }
        if let Some((from, id)) = self.tab.pressed_range.take()
            && let Some(editor) = &mut self.tab.editor
            && pointer.latest_pos().is_some_and(|to| to.distance(from) <= CLICK_DISTANCE)
        {
            // The selection can have changed elsewhere since the last click.
            let selected = |id: &ObjectId| editor.selection().contains(id);
            let first = || editor.selected_objects().next().map(|o| o.id);
            let start = self.tab.range_start.filter(selected).or_else(first).unwrap_or(id);
            self.tab.range_start = Some(start);
            editor.select_range(start, id, ctx.input(|i| input::held(i).ctrl));
            ctx.request_repaint();
        }
    }

    // --- Timeline ---

    fn timeline(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        let (area, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.timeline_area = area;
        let Some(editor) = &mut self.tab.editor else { return };
        let (pointer, modifiers) = ui.input(|i| (i.pointer.clone(), input::held(i)));
        let hover: Option<Pos2> = response.contains_pointer().then(|| pointer.latest_pos()).flatten();
        let zoom = self.zoom;
        let cursor =
            pointer.latest_pos().map(|p| Timeline { editor, area, zoom, drag: 0, previews: None }.time(p.x));
        let pick = |editor: &Editor, p| Timeline { editor, area, zoom, drag: 0, previews: None }.pick(p);

        if let (Some(at), Some(time), true) = (hover, cursor, pointer.primary_pressed()) {
            if let Some(id) = pick(editor, at) {
                // The first click selects the slider, the next one an edge.
                if !modifiers.ctrl && editor.selection().len() == 1 && editor.selection().contains(&id) {
                    let edge = Timeline { editor, area, zoom, drag: 0, previews: None }
                        .edge_at(id, at)
                        .map(Edges::One);
                    // Clicking the selected edge again goes back to the whole slider.
                    self.tab.pressed_edges = Some((at, edge.filter(|_| edge != editor.selected_edges())));
                } else if modifiers.shift {
                    self.tab.pressed_range = Some((at, id));
                }
                if !modifiers.shift {
                    self.tab.range_start = Some(id);
                    if modifiers.ctrl {
                        editor.toggle_selected(id);
                    } else if !editor.selection().contains(&id) {
                        editor.select_only(id);
                    }
                }
                if let Some(i) = editor.map().index_of(id)
                    && (editor.selection().contains(&id) || (modifiers.shift && !modifiers.ctrl))
                    && !self.locked
                {
                    (self.tab.preview, self.tab.stretched) = (None, None);
                    let timeline = Timeline { editor, area, zoom, drag: 0, previews: None };
                    self.tab.drag = if timeline.is_on_end(id, at) {
                        let end = editor.objects().nth(i).map_or(time, |(_, d)| d.end_time);
                        Drag::TimelineEnd { id, grabbed: time, end }
                    } else {
                        let anchor = editor.map().objects[i].time;
                        Drag::TimelineMove { grabbed: time, anchor, delta: 0 }
                    };
                }
            } else if let Some((index, is_end)) =
                (Timeline { editor, area, zoom, drag: 0, previews: None }).break_edge_at(at)
                && let Some(&old) = editor.map().breaks().get(index)
            {
                self.tab.drag = Drag::Break { index, is_end, grabbed: time, old, new: old };
            } else {
                self.tab.drag = Drag::TimelineBox { from: time };
            }
        }
        if let (Drag::TimelineMove { grabbed, .. } | Drag::TimelineEnd { grabbed, .. }, Some(time)) =
            (self.tab.drag, cursor)
            && ((time - grabbed) as f32 * zoom).abs() > CLICK_DISTANCE
            && let Some((_, id)) = self.tab.pressed_range.take()
            && !editor.selection().contains(&id)
        {
            editor.select_only(id);
        }
        if let (Drag::TimelineMove { grabbed, anchor, delta }, Some(time)) = (&mut self.tab.drag, cursor) {
            let moved = time - *grabbed;
            if *delta != 0 || (moved as f32 * zoom).abs() > CLICK_DISTANCE {
                let target = f64::from(*anchor) + moved;
                let points = &editor.map().timing_points;
                let snapped =
                    if modifiers.shift { target } else { timing::snap(points, target, editor.divisor) };
                *delta = timing::to_object_time(snapped) - *anchor;
            }
        }
        if let (Drag::TimelineEnd { id, grabbed, end }, Some(time)) = (self.tab.drag, cursor) {
            let moved = time - grabbed;
            if self.tab.preview.is_some() || (moved as f32 * zoom).abs() > CLICK_DISTANCE {
                let to = end + moved;
                self.tab.stretched = if modifiers.alt && self.tab.timing.is_staged() {
                    self.message = STAGED_FIRST.into();
                    None
                } else {
                    // `Shift` leaves the beat, as for whole objects.
                    editor.stretched(id, to, !modifiers.shift).filter(|_| modifiers.alt)
                };
                self.tab.preview = if let Some(stretched) = &self.tab.stretched {
                    self.message = format!("Slider velocity {:.2}x", stretched.velocity);
                    Some(stretched.preview.clone().into())
                } else {
                    let length = if modifiers.shift { editor.drag_length(id, to) } else { None };
                    length.or_else(|| editor.drag_end(id, to)).map(Previews::from)
                };
            }
        }
        if let (Drag::Break { index, is_end, grabbed, old, new }, Some(time)) = (&mut self.tab.drag, cursor) {
            let moved = time - *grabbed;
            if new != old || (moved as f32 * zoom).abs() > CLICK_DISTANCE {
                let edge = if *is_end { old.1 } else { old.0 };
                *new = editor.drag_break(*index, *is_end, edge + moved, !modifiers.shift).unwrap_or(*old);
            }
        }
        if pointer.primary_released() {
            match (self.tab.drag, cursor) {
                (Drag::Break { index, old, new, .. }, _) => {
                    if new != old {
                        editor.change_break(index, new);
                    }
                    self.tab.drag = Drag::None;
                }
                (Drag::TimelineEnd { .. }, _) => {
                    let preview = self.tab.preview.take();
                    if let Some(stretched) = self.tab.stretched.take() {
                        editor.stretch(&stretched);
                    } else if let Some(preview) = preview {
                        editor.apply(preview);
                    }
                    self.tab.drag = Drag::None;
                }
                (Drag::TimelineMove { delta, .. }, _) => {
                    editor.shift_selection_time(delta);
                    self.tab.drag = Drag::None;
                }
                (Drag::TimelineBox { from }, Some(to)) => {
                    editor.select_in_time(from, to, modifiers.ctrl);
                    self.tab.drag = Drag::None;
                }
                _ => {}
            }
        }
        if let (Some(at), true) = (hover, pointer.secondary_pressed())
            && let Some(id) = pick(editor, at)
        {
            self.tab.drag = Drag::None;
            editor.delete(id);
        }

        let drag = if let Drag::TimelineMove { delta, .. } = self.tab.drag { delta } else { 0 };
        let previews = self.previews();
        let Some(editor) = &self.tab.editor else { return };
        let timeline = Timeline { editor, area, zoom, drag, previews };
        let painter = ui.painter_at(area);
        let dragged =
            if let Drag::Break { index, new, .. } = self.tab.drag { Some((index, new)) } else { None };
        let offset = f64::from(self.settings.song_offset);
        let wave = self.wave.shown().map(|wave| (wave, offset));
        timeline.paint(&painter, dragged, self.tab.draft_times, wave);
        // Objects are in front of breaks, so they get the click.
        let on_edge = |at| timeline.pick(at).is_none() && timeline.break_edge_at(at).is_some();
        if dragged.is_some() || (matches!(self.tab.drag, Drag::None) && hover.is_some_and(on_edge)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let on_end = |at| timeline.pick(at).is_some_and(|id| timeline.is_on_end(id, at));
        let can_drag = matches!(self.tab.drag, Drag::None) && !self.locked && hover.is_some_and(on_end);
        if can_drag || matches!(self.tab.drag, Drag::TimelineEnd { .. }) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if let (Drag::TimelineBox { from }, Some(to)) = (self.tab.drag, cursor) {
            let (a, b) = (timeline.x(from), timeline.x(to));
            selection_box(&painter, Rect::from_x_y_ranges(a.min(b)..=a.max(b), area.y_range()));
        }

        let steps = if hover.is_some() && modifiers.alt { self.wheel.steps(ui.ctx()) } else { 0 };
        self.zoom_timeline(-steps);
    }

    fn zoom_timeline(&mut self, steps: i32) {
        self.zoom = (self.zoom * 1.2f32.powi(steps)).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
    }

    fn handle_wheel(&mut self, ctx: &egui::Context) {
        let (modifiers, pointer) = ctx.input(|i| (input::held(i), i.pointer.latest_pos()));
        // Windows and menus scroll what is in them, or nothing.
        let layer = pointer.and_then(|at| ctx.layer_id_at(at));
        let is_covered = layer.is_some_and(|l| l.order != egui::Order::Background);
        if modifiers.alt || is_covered || self.is_wheel_taken(pointer) {
            return;
        }
        let steps = self.wheel.steps(ctx);
        let is_playing = self.is_playing();
        let Some(editor) = self.tab.editor.as_mut().filter(|_| steps != 0) else { return };
        if modifiers.ctrl {
            editor.step_divisor(-steps);
        } else {
            editor.seek_ticks(input::wheel_ticks(steps, modifiers.shift, is_playing, self.settings.rewind));
        }
    }

    // --- Windows ---

    /// Settings that stable does not have. The rest of the editor stays usable, so that
    /// a change can be heard while the song plays.
    fn show_settings(&mut self, ctx: &egui::Context) {
        // Over the playfield, so that it does not hide the timeline.
        let corner = self.playfield_area.min + egui::vec2(8.0, 8.0);
        let before = self.settings.feedback;
        let shown = self.settings_window.show(ctx, &mut self.settings, corner);
        if self.settings.feedback != before {
            // To hear how loud it is.
            self.feedback.play(Heard::BeatSnap, 0.5, self.settings.feedback_volume());
        }
        if let Some(message) = shown.message {
            self.message = message;
        }
        if shown.choose_songs {
            self.dialog = Dialog::Open(OpenDialog::songs());
        }
        if !shown.changed {
            return;
        }
        self.follow_songs();
        self.choose_skin();
        let Some(editor) = &mut self.tab.editor else { return };
        self.settings.apply(editor);
        // Another skin may have been chosen for the hitsounds.
        self.sounds_revision = None;
        // The playfield was already drawn in this frame.
        ctx.request_repaint();
        let offset = f64::from(self.settings.song_offset);
        let Some(player) = self.player.as_mut().filter(|p| p.offset != offset) else { return };
        player.offset = offset;
        editor.song_length = player.length();
        if self.is_playing() {
            self.play();
        }
    }

    fn show_timing(&mut self, ctx: &egui::Context) {
        let is_window = self.tab.timing.open && !self.settings.attach_windows;
        let Some(editor) = self.tab.editor.as_mut().filter(|_| is_window) else { return };
        let revision = editor.revision();
        let corner = self.playfield_area.min + egui::vec2(8.0, 8.0);
        let request = self.tab.timing.show(ctx, editor, corner, &self.settings.keys);
        self.finish_timing(request, revision, ctx);
    }

    /// Does what the timing window asked for. `revision` is that of the map before.
    fn finish_timing(&mut self, request: Option<Request>, revision: u64, ctx: &egui::Context) {
        let Some(editor) = &mut self.tab.editor else { return };
        match request {
            Some(Request::Add { red }) => {
                let result = self.tab.timing.add(editor, red);
                self.report(result);
            }
            Some(Request::Delete) => {
                let result = self.tab.timing.draft().map_or(Ok(()), |d| d.delete());
                self.report(result);
            }
            Some(Request::Apply) => self.apply_staged(Staged::Timing, ctx),
            Some(Request::Close) => self.close_window(Staged::Timing),
            None => {}
        }
        if self.tab.editor.as_ref().is_some_and(|e| e.revision() != revision) {
            // The timelines were already drawn in this frame.
            ctx.request_repaint();
        }
    }

    fn show_setup(&mut self, ctx: &egui::Context) {
        let is_window = self.tab.setup.open && !self.settings.attach_windows;
        let Some(editor) = self.tab.editor.as_ref().filter(|_| is_window) else { return };
        let corner = self.playfield_area.min + egui::vec2(32.0, 32.0);
        let request = self.tab.setup.show(ctx, editor, corner);
        self.finish_setup(request, ctx);
    }

    fn finish_setup(&mut self, request: Option<setup_window::Request>, ctx: &egui::Context) {
        match request {
            Some(setup_window::Request::Apply) => self.apply_staged(Staged::Setup, ctx),
            Some(setup_window::Request::Close) => self.close_window(Staged::Setup),
            None => {}
        }
    }

    fn apply_staged(&mut self, window: Staged, ctx: &egui::Context) {
        let Some(editor) = &mut self.tab.editor else { return };
        let (changed, message) = match window {
            Staged::Timing => (self.tab.timing.apply(editor), "Applied the timing changes."),
            Staged::Setup => (self.tab.setup.apply(editor), "Applied the song setup."),
        };
        self.message = if changed { message } else { "" }.into();
        self.update_title(ctx);
        // Everything else was already drawn in this frame.
        ctx.request_repaint();
    }

    fn popups(&self) -> impl Iterator<Item = Popup> {
        let are_windows = !self.settings.attach_windows;
        let all = [
            (Popup::Settings, self.settings_window.open),
            (Popup::Timing, self.tab.timing.open && are_windows),
            (Popup::Setup, self.tab.setup.open && are_windows),
            (Popup::Transform, self.tab.transform.is_some()),
            (Popup::Generate, self.tab.generate.is_some()),
            (Popup::Tumours, self.tab.tumours.is_some()),
            (Popup::Pens, self.tab.pens.open),
        ];
        all.into_iter().filter(|(_, open)| *open).map(|(popup, _)| popup)
    }

    fn has_popup(&self) -> bool {
        self.popups().next().is_some()
    }

    /// Closes the window in front of the others, asking first if it would lose changes.
    fn close_front_popup(&mut self, ctx: &egui::Context) {
        let order: Vec<egui::Id> = ctx.memory(|m| m.layer_ids().map(|l| l.id).collect());
        let place = |popup: &Popup| order.iter().position(|id| *id == popup.id());
        match self.popups().max_by_key(place) {
            Some(Popup::Settings) => self.settings_window.open = false,
            Some(Popup::Timing) => self.close_window(Staged::Timing),
            Some(Popup::Setup) => self.close_window(Staged::Setup),
            Some(Popup::Transform) => self.tab.transform = None,
            Some(Popup::Generate) => self.tab.generate = None,
            Some(Popup::Tumours) => self.tab.tumours = None,
            Some(Popup::Pens) => self.tab.pens.open = false,
            None => {}
        }
        // The windows were already drawn in this frame.
        ctx.request_repaint();
    }

    /// Closes a window, asking first if it would lose changes.
    fn close_window(&mut self, window: Staged) {
        let staged = match window {
            Staged::Timing => self.tab.timing.is_staged(),
            Staged::Setup => self.tab.setup.is_staged(),
        };
        if staged {
            self.dialog = Dialog::Staged(window, None);
        } else {
            self.discard(window);
        }
    }

    fn discard(&mut self, window: Staged) {
        match window {
            Staged::Timing => self.tab.timing.close(),
            Staged::Setup => self.tab.setup.close(),
        }
        let tab = if window == Staged::Timing { PanelTab::Timing } else { PanelTab::Setup };
        if self.settings.attach_windows && self.shown_panel() == Some(tab) {
            self.settings.panel_open = false;
            self.save_settings();
        }
    }

    /// Continues after the question about staged changes was answered.
    fn finish_staged(&mut self, window: Staged, next: Option<Next>, ctx: &egui::Context) {
        self.dialog = Dialog::None;
        self.discard(window);
        if let Some(next) = next {
            self.request(next, ctx);
        }
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let mut result: Option<Apply> = None;
        let map_name = self.map_name();
        let modal = egui::Modal::new(egui::Id::unique("dialog"));
        let response = match &mut self.dialog {
            Dialog::None => return,
            Dialog::Open(dialog) => modal.show(ctx, |ui| {
                if let Some(path) = dialog.show(ui) {
                    let ctx = ctx.clone();
                    result = Some(match dialog.kind {
                        open_dialog::Kind::Song => Box::new(move |app| app.ask_for_names(&path)),
                        open_dialog::Kind::Package => Box::new(move |app| {
                            app.dialog = Dialog::None;
                            app.start_import(&path, &ctx);
                        }),
                        open_dialog::Kind::SongsFolder => Box::new(move |app| app.use_songs(&path)),
                        open_dialog::Kind::Image => Box::new(move |app| app.set_background(&path)),
                    });
                }
            }),
            Dialog::NewMap(dialog) => modal.show(ctx, |ui| match (dialog.show(ui), &dialog.songs) {
                (Some(new_map_dialog::Request::Create), Some(songs)) => {
                    let (map, songs, ctx) = (dialog.map.clone(), songs.clone(), ctx.clone());
                    result = Some(Box::new(move |app| app.create_map(&map, &songs, &ctx)));
                }
                (Some(_), _) => result = Some(Box::new(|app| app.dialog = Dialog::None)),
                (None, _) => {}
            }),
            Dialog::NewDifficulty { name, copy_objects, taken } => modal.show(ctx, |ui| {
                ui.heading("New difficulty");
                let field = ui.add(egui::TextEdit::singleline(name).hint_text("Name").desired_width(280.0));
                let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !field.has_focus() && !entered && ui.memory(|m| m.focused().is_none()) {
                    field.request_focus();
                }
                ui.radio_value(copy_objects, false, "Blank, with the timing and song setup of this one");
                ui.radio_value(copy_objects, true, "Copy of this one, with all objects");
                let trimmed = name.trim();
                let taken = taken.contains(&trimmed.to_lowercase());
                let usable = !trimmed.is_empty() && !taken;
                ui.horizontal(|ui| {
                    if ui.add_enabled(usable, egui::Button::new("Create")).clicked() || (entered && usable) {
                        let (name, copy, ctx) = (trimmed.to_string(), *copy_objects, ctx.clone());
                        result = Some(Box::new(move |app| app.create(&name, copy, &ctx)));
                    } else if ui.button("Cancel").clicked() {
                        result = Some(Box::new(|app| app.dialog = Dialog::None));
                    }
                    if taken {
                        ui.weak("This name is already used.");
                    }
                });
            }),
            Dialog::Unsaved(next) => modal.show(ctx, |ui| {
                ui.heading("Save your changes first?");
                ui.label(&map_name);
                ui.horizontal(|ui| {
                    let (save, discard) = (*next, *next);
                    let ctx = ctx.clone();
                    if ui.button("Save").clicked() {
                        result = Some(Box::new(move |app| app.save(false, Some(save), &ctx)));
                    } else if ui.button("Discard changes").clicked() {
                        result = Some(Box::new(move |app| app.discard_changes(discard, &ctx)));
                    } else if ui.button("Cancel").clicked() {
                        result = Some(Box::new(App::cancel_dialog));
                    }
                });
            }),
            Dialog::Recover(found) => modal.show(ctx, |ui| {
                ui.heading("Restore unsaved changes?");
                ui.label(&map_name);
                let ago = history::ago(found.written);
                ui.label(format!(
                    "The editor stopped before this difficulty was saved. The last changes are from {ago}."
                ));
                ui.horizontal(|ui| {
                    let (found, ctx) = (found.clone(), ctx.clone());
                    if ui.button("Restore").clicked() {
                        result = Some(Box::new(move |app| {
                            app.dialog = Dialog::None;
                            app.recover(&found, &ctx);
                        }));
                    } else if ui.button("Discard changes").clicked() {
                        result = Some(Box::new(move |app| {
                            app.dialog = Dialog::None;
                            app.message = found.discard().err().unwrap_or_default();
                            app.offer_next(&ctx);
                        }));
                    } else if ui.button("Decide later").clicked() {
                        result = Some(Box::new(|app| app.dialog = Dialog::None));
                    }
                });
            }),
            Dialog::Staged(window, next) => modal.show(ctx, |ui| {
                let window = *window;
                let (what, name) = match window {
                    Staged::Timing => ("timing changes", "timing"),
                    Staged::Setup => ("song setup changes", "song setup"),
                };
                ui.heading(format!("Discard the staged {what}?"));
                ui.label(&map_name);
                ui.label(format!(
                    "The {name} window has changes that were not applied. Closing it removes them."
                ));
                ui.horizontal(|ui| {
                    let next = *next;
                    let ctx = ctx.clone();
                    if ui.button("Apply changes").clicked() {
                        result = Some(Box::new(move |app| {
                            app.apply_staged(window, &ctx);
                            app.finish_staged(window, next, &ctx);
                        }));
                    } else if ui.button("Discard changes").clicked() {
                        result = Some(Box::new(move |app| app.finish_staged(window, next, &ctx)));
                    } else if ui.button("Cancel").clicked() {
                        result = Some(Box::new(App::cancel_dialog));
                    }
                });
            }),
            Dialog::Overwrite(next) => modal.show(ctx, |ui| {
                ui.heading("Overwrite the file on disk?");
                ui.label(&map_name);
                ui.label("It was changed in another place since you opened it here.");
                ui.horizontal(|ui| {
                    let next = *next;
                    let ctx = ctx.clone();
                    if ui.button("Overwrite").clicked() {
                        result = Some(Box::new(move |app| app.save(true, next, &ctx)));
                    } else if ui.button("Cancel").clicked() {
                        result = Some(Box::new(App::cancel_dialog));
                    }
                });
            }),
        };
        if let Some(apply) = result {
            apply(self);
        } else if response.should_close() {
            self.cancel_dialog();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.window(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some((_, thread)) = self.export.take() {
            // A failure has already been reported, or there is no window left to do so.
            let _ = thread.join();
        }
        if let Some((_, thread)) = self.import.take() {
            // Otherwise half of the map would be left behind.
            let _ = thread.join();
        }
        self.save_session();
    }
}

impl App {
    /// What the regions around the playfield show, except for the time during playback.
    fn shown_state(&self) -> impl PartialEq + use<> {
        let editor = self.tab.editor.as_ref().map(|e| {
            let first = e.selected_objects().next().map(|o| o.id);
            let shown = (e.revision(), e.selection().len(), first, e.selected_edges());
            (shown, e.time.to_bits(), e.divisor, e.grid_size, e.spacing().to_bits())
        });
        (editor, self.message.clone())
    }

    fn window(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let theme = if self.settings.light_theme { egui::Theme::Light } else { egui::Theme::Dark };
        if ctx.theme() != theme {
            ctx.set_theme(theme);
            // This frame has the old one already.
            ctx.request_repaint();
        }
        if ctx.input(|i| i.events.contains(&egui::Event::WindowFocused(true))) {
            // Another program may have changed them.
            self.files_changed();
            // Links go to the editor that was used last.
            if self.links.as_ref().is_some_and(|l| !l.is_own()) {
                self.links = links::Listener::start(&ctx);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.has_changes() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.cancel_dialog();
            self.request(Next::Quit, &ctx);
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            if is_package(&path) {
                self.start_import(&path, &ctx);
            } else if is_song(&path) {
                self.ask_for_names(&path);
            } else if is_image(&path) {
                self.set_background(&path);
            } else {
                self.open_file(&path, true, &ctx);
            }
        }
        if ctx.input(|i| i.pointer.primary_pressed()) {
            self.tab.pressed_edges = None;
            self.tab.pressed_range = None;
        }
        self.follow_song(&ctx);
        self.follow_export();
        self.follow_import(&ctx);
        self.follow_link(&ctx);
        self.settings_window.take_keys(&ctx, &self.settings);
        self.difficulties.follow(self.tabs.active().map(|t| t.path.as_path()));
        let in_difficulties = difficulties::is_focused(&ctx);
        if in_difficulties && matches!(self.dialog, Dialog::None) {
            let active = self.tabs.active().map(|t| t.path.clone());
            let request = self.difficulties.take_keys(&ctx, active.as_deref());
            self.use_difficulties(request);
        }
        // Keys typed into a field are not shortcuts.
        let typing = if self.tabs.active_text().is_some_and(|t| t.has_focus(&ctx)) {
            Typing::Document
        } else if ctx.egui_wants_keyboard_input() && !in_difficulties {
            Typing::Field
        } else {
            Typing::No
        };
        let actions = self.keys.actions(&ctx, &self.settings.keys, typing);
        if matches!(self.dialog, Dialog::None) {
            let toggles = |app: &Self| [app.grid_snap, app.distance_snap, app.locked];
            for (action, is_held) in actions {
                let before = toggles(self);
                self.run_key(action, is_held, &ctx);
                let after = toggles(self);
                if let Some(i) = (0..after.len()).find(|&i| after[i] != before[i]) {
                    let place = if after[i] { 1.0 } else { 0.0 };
                    self.feedback.play(Heard::Toggle, place, self.settings.feedback_volume());
                }
            }
            self.handle_wheel(&ctx);
        }
        self.follow_background();
        self.follow_storyboard(&ctx);
        self.follow_wave(&ctx);
        let is_busy = self.import.is_some() || self.export.is_some();
        self.notice.follow(&mut self.message, is_busy, &ctx);
        let before = self.shown_state();
        self.regions(ui);
        self.finish_click(&ctx);
        self.show_settings(&ctx);
        self.show_timing(&ctx);
        self.show_setup(&ctx);
        self.show_transform(&ctx);
        self.show_generate(&ctx);
        self.show_tumours(&ctx);
        let corner = self.playfield_area.right_top() + egui::vec2(-8.0, 8.0);
        if self.tab.editor.is_some() {
            self.tab.pens.show(&ctx, corner);
        }
        if std::mem::take(&mut self.closes_popup) {
            self.close_front_popup(&ctx);
        }
        self.show_dialog(&ctx);
        self.finish_tab_request(&ctx);
        if let Some((path, keep, as_text)) = self.explorer_request.take()
            && matches!(self.dialog, Dialog::None)
        {
            // Opening a file takes the keys away from everything, but a look at one keeps them here.
            let in_list = !keep && explorer::is_list_focused(&ctx);
            let in_difficulties = !keep && difficulties::is_focused(&ctx);
            self.open(&path, keep, as_text, &ctx);
            if in_list && matches!(self.dialog, Dialog::None) {
                explorer::focus_list(&ctx);
            }
            if in_difficulties && matches!(self.dialog, Dialog::None) {
                difficulties::focus(&ctx);
            }
            ctx.request_repaint();
        }
        self.follow_editor();
        self.aimod.follow(self.tab.editor.as_ref(), &self.settings, &ctx);
        if self.shown_state() != before {
            // The menu and the bars were drawn before the playfield changed something.
            ctx.request_repaint();
        }
        if let Some(editor) = self.tab.editor.as_ref().filter(|_| !self.quitting)
            && let Err(e) = self.tab.recovery.follow(editor, &ctx)
        {
            self.message = e;
        }
    }
}

/// How long to wait for the next frame of a playback that saves power. Input can cause frames
/// in between, which must not delay the next one.
fn until_next_frame(next: &mut Option<Instant>, now: Instant) -> Duration {
    const INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 30);
    let due = match *next {
        Some(due) if due > now => due,
        // Counted from when it was due, or small delays would add up.
        Some(due) if due + INTERVAL > now => due + INTERVAL,
        _ => now + INTERVAL,
    };
    *next = Some(due);
    due - now
}

/// Hides the message in the status bar after a while.
#[derive(Default)]
struct Notice {
    text: String,
    /// When the text appeared, in egui's time.
    since: f64,
    is_fading: bool,
    opacity: f32,
}

impl Notice {
    /// Call every frame. Clears `message` once its time is over, so that the same one can
    /// appear again. It stays while the work that it is about `is_busy`.
    fn follow(&mut self, message: &mut String, is_busy: bool, ctx: &egui::Context) {
        const SHOWN: f64 = 5.0;
        const FADE: f64 = 0.6;
        let now = ctx.input(|i| i.time);
        if !message.is_empty() {
            if is_busy || self.is_fading || self.text != *message {
                self.text.clone_from(message);
                (self.since, self.is_fading) = (now, false);
            }
            if now - self.since >= SHOWN {
                message.clear();
                self.is_fading = true;
            }
        } else if !self.is_fading {
            // It was cleared earlier, because it no longer applies.
            self.text.clear();
        }
        if self.text.is_empty() {
            return;
        }
        let left = self.since + SHOWN - now;
        self.opacity = (1.0 + left / FADE).clamp(0.0, 1.0) as f32;
        if self.opacity == 0.0 {
            self.text.clear();
        } else {
            // Frames are only needed while it changes.
            ctx.request_repaint_after(Duration::from_secs_f64(left.max(0.0)));
        }
    }
}

struct Banner {
    text: String,
    /// When it starts to fade out, in egui's time.
    until: f64,
}

impl Banner {
    /// Returns `false` once it is gone.
    fn paint(&self, painter: &egui::Painter, area: Rect) -> bool {
        const FADE: f64 = 0.4;
        let ctx = painter.ctx();
        let left = self.until - ctx.input(|i| i.time);
        let opacity = (1.0 + left / FADE).clamp(0.0, 1.0) as f32;
        if opacity == 0.0 {
            return false;
        }
        // Frames are only needed while it changes.
        ctx.request_repaint_after(Duration::from_secs_f64(left.max(0.0)));
        let font = egui::FontId::proportional(26.0);
        let text = painter.layout(self.text.clone(), font, Color32::WHITE, area.width() - 40.0);
        let size = egui::vec2(area.width(), text.size().y + 32.0);
        let rect = Rect::from_center_size(area.center(), size);
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(200).gamma_multiply(opacity));
        let at = rect.center() - text.size() / 2.0;
        painter.galley_with_override_text_color(at, text, Color32::WHITE.gamma_multiply(opacity));
        true
    }
}

fn selection_box(painter: &egui::Painter, rect: Rect) {
    painter.rect(rect, 0.0, SELECTED.gamma_multiply(0.15), Stroke::new(1.0, SELECTED), StrokeKind::Inside);
}

/// Where a click at `at` puts something, and whether distance snap leads out of the
/// playfield there. Distance snap is for objects, not for a slider's control points, which
/// may lie outside the playfield as in stable.
fn placed_at(
    editor: &Editor,
    tool: Tool,
    draft: &Draft,
    at: Vec2,
    to_grid: bool,
    by_distance: bool,
) -> (Point, bool) {
    if matches!(draft, Draft::Slider { .. }) {
        return (editor.snap_anchor(at, to_grid), false);
    }
    let snaps = by_distance && matches!(draft, Draft::None) && tool != Tool::Spinner;
    match editor.snap_distance(at, editor.placement_time()).filter(|_| snaps) {
        Some(p) => (editor.clamp_position(p), is_outside(p)),
        None => {
            let near = if tool == Tool::Spinner { None } else { editor.snap_to_object(at) };
            (near.unwrap_or_else(|| editor.snap_position(at, to_grid)), false)
        }
    }
}

/// Turns the new combo for the next object on or off.
fn toggle_next_combo(new_combo: &mut bool, editor: &mut Editor) {
    *new_combo = !*new_combo;
    editor.next_colour = None;
}

/// Changes the kind of a control point, and says so if that changes the whole slider.
fn cycle_anchor(editor: &mut Editor, index: usize, message: &mut String) {
    let is_catmull = |editor: &Editor| {
        let slider = editor.active_slider().and_then(|(o, _)| o.slider());
        slider.is_some_and(|s| s.curve == CurveType::Catmull)
    };
    let before = is_catmull(editor);
    if editor.cycle_anchor(index) && before != is_catmull(editor) {
        *message = if before {
            "The slider is no longer a Catmull curve.".into()
        } else {
            "The whole slider is a Catmull curve now.".into()
        };
    }
}

/// Handles clicks of a placement tool. As in stable, the right button toggles new
/// combo, or finishes the slider or spinner being placed. With `free`, a slider ends at its
/// last control point.
fn place(
    editor: &mut Editor,
    tool: Tool,
    draft: &mut Draft,
    new_combo: &mut bool,
    (left, right): (Option<Point>, Option<Point>),
    free: bool,
    message: &mut String,
) {
    match (tool, &mut *draft, left, right) {
        (Tool::Circle, _, Some(at), _) => {
            editor.place_circle(at, std::mem::take(new_combo));
        }
        (Tool::Slider, Draft::None, Some(head), _) => {
            *draft = Draft::Slider { head, points: vec![], time: editor.placement_time() };
        }
        (Tool::Slider, Draft::Slider { points, .. }, Some(at), _) => {
            // A third click on the same spot would make a useless triple point.
            if !points.ends_with(&[at, at]) {
                points.push(at);
            }
        }
        (Tool::Slider, Draft::Slider { head, points, time }, None, Some(at)) => {
            if points.last() != Some(&at) {
                points.push(at);
            }
            let slider = editor.draft_slider(*head, points, *time, free);
            if slider.is_some_and(|slider| editor.place_drawn(*head, slider, *time, *new_combo)) {
                *new_combo = false;
                message.clear();
            } else if free {
                *message = "The slider had no length.".into();
            } else {
                *message = "The slider was shorter than one beat snap tick.".into();
            }
            *draft = Draft::None;
        }
        (Tool::Spinner, Draft::None, Some(_), _) => {
            *draft = Draft::Spinner { start: editor.placement_time() };
            *message = "Go to the end of the spinner, then click again.".into();
        }
        (Tool::Spinner, Draft::Spinner { start }, l, r) if l.or(r).is_some() => {
            let start = *start;
            if editor.place_spinner(start, editor.placement_time()) {
                message.clear();
                // A spinner has no colour, so a chosen one waits for the next object.
                *new_combo = editor.next_colour.is_some();
                *draft = Draft::None;
            } else {
                *message = "Go to a later time to end the spinner.".into();
            }
        }
        (_, Draft::None, None, Some(_)) => toggle_next_combo(new_combo, editor),
        _ => {}
    }
}

/// Preview of what a click at `at` would place.
fn ghost(editor: &Editor, tool: Tool, draft: &Draft, at: Point, free: bool) -> Option<Ghost> {
    match draft {
        Draft::Slider { head, points, time } => {
            let mut points = points.clone();
            if points.last() != Some(&at) {
                points.push(at);
            }
            let version = editor.map().version;
            let path = match editor.draft_slider(*head, &points, *time, free) {
                Some(slider) => SliderPath::new(*head, &slider, version),
                None => SliderPath::unfitted(*head, curve_for(*head, &points), &points, version),
            };
            Some(Ghost { head: *head, points, path: Some(Arc::new(path)) })
        }
        Draft::Spinner { .. } => None,
        Draft::None if tool == Tool::Spinner => None,
        Draft::None => Some(Ghost { head: at, points: vec![], path: None }),
    }
}

#[cfg(test)]
mod tests;
