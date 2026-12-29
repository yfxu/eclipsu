//! Application state and the main window.

use crate::export;
use crate::input::{self, Action, Keys, Tool, Wheel, quarter_turn};
use crate::recovery::{Found, Recovery};
use crate::rendering::background::Background;
use crate::rendering::playfield::{Ghost, Scene, View};
use crate::rendering::sliders::SliderRenderer;
use crate::rendering::timeline::Timeline;
use crate::rendering::{SELECTED, colour};
use crate::settings::Settings;
use crate::sounds::SoundLibrary;
use crate::ui::{
    Popup,
    generate_window::{self, GenerateWindow},
    new_map_dialog::{self, NewMapDialog, is_song},
    open_dialog::{self, OpenDialog, find_songs_folder, is_image, songs_folder},
    seek_bar,
    setup_window::{self, SetupWindow},
    timing_window::{Request, TimingWindow},
    transform_window::{self, TransformWindow},
};
use egui::{Color32, Pos2, Rect, Sense, Stroke, StrokeKind};
use osu_audio::Player;
use osu_core::beatmap::path::{SliderPath, Vec2};
use osu_core::beatmap::{HitObject, ObjectId, Point, timing};
use osu_core::editor::{
    Addition, Break, Copied, DIVISORS, Edges, Editor, GRID_SIZES, Generate, NewMap, Part, Previews,
    SPACING_RANGE, SampleSet, SaveError, Saved, Timestamp, Transform, curve_for, is_outside, timestamp,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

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
#[derive(Clone)]
enum Next {
    Open(PathBuf),
    Create {
        name: String,
        copy_objects: bool,
    },
    /// A map for a new song, in this songs folder.
    CreateMap(Box<NewMap>, PathBuf),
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

struct Sibling {
    name: String,
    path: PathBuf,
}

pub struct App {
    editor: Option<Editor>,
    /// Difficulties in the same folder.
    siblings: Vec<Sibling>,
    /// `None` only in tests, which have no OpenGL context.
    sliders: Option<SliderRenderer>,
    tool: Tool,
    draft: Draft,
    drag: Drag,
    /// What the current drag would change, for the drags that say so.
    preview: Option<Previews>,
    /// Control points pressed in a row, to tell a double click on one from a double
    /// click that first selected the slider.
    anchor_presses: u32,
    /// What to select if the button is released in the same place, for a press on the
    /// slider that was already selected: some edges or the whole slider.
    pressed_edges: Option<(Pos2, Option<Edges>)>,
    /// An object that was pressed with `Shift`. A click selects up to it, and a drag moves it.
    pressed_range: Option<(Pos2, ObjectId)>,
    /// Where such a range starts: the object that was last clicked.
    range_start: Option<ObjectId>,
    copied: Copied,
    /// The song of the open beatmap, unless it could not be opened.
    player: Option<Player>,
    song: Option<PathBuf>,
    /// Made when a map of its folder is first played.
    sounds: Option<SoundLibrary>,
    /// The `Editor::revision` whose hitsounds the player has.
    sounds_revision: Option<u64>,
    /// Playback speed in percent.
    speed: i32,
    /// The editor's time as last set by the player. If it differs, something else
    /// moved the time and the player has to follow.
    heard: f64,
    /// When playback is due to show its next frame, if it saves power.
    next_frame: Option<Instant>,
    /// Whether the next placed object starts a combo.
    new_combo: bool,
    grid_snap: bool,
    distance_snap: bool,
    /// Whether distance snap leads out of the playfield at the cursor.
    snaps_outside: bool,
    locked: bool,
    /// Timeline points per millisecond.
    zoom: f32,
    wheel: Wheel,
    keys: Keys,
    dialog: Dialog,
    background: Background,
    /// The open map's background image, even if it is hidden, and its name in the map.
    background_file: Option<PathBuf>,
    background_name: Option<String>,
    recovery: Recovery,
    /// Gives the result of an export that is running, and its thread.
    export: Option<(mpsc::Receiver<String>, JoinHandle<()>)>,
    settings: Settings,
    settings_open: bool,
    timing: TimingWindow,
    setup: SetupWindow,
    transform: Option<TransformWindow>,
    generate: Option<GenerateWindow>,
    /// Whether the front window should be closed at the end of this frame. Its fields can
    /// then still take in what was being typed.
    closes_popup: bool,
    message: String,
    quitting: bool,
    /// Where the views were last drawn.
    playfield_area: Rect,
    timeline_area: Rect,
    seek_area: Rect,
}

/// Mouse movement up to this many points is still a click.
const CLICK_DISTANCE: f32 = 4.0;

const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.03..=2.0;

impl App {
    pub fn new(cc: &eframe::CreationContext, path: Option<&Path>) -> Result<Self, String> {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        // Ctrl with + and - would otherwise scale the interface.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let gl = cc.gl.as_ref().ok_or("OpenGL is not available")?;
        let mut app = Self::with_renderer(Some(SliderRenderer::new(gl)?));
        app.settings = Settings::load();
        app.recovery = Recovery::new();
        let left_behind = app.recovery.find(None).map(|f| f.path);
        match path.or(left_behind.as_deref()) {
            Some(path) => app.load(path),
            None => app.dialog = Dialog::Open(OpenDialog::new(None)),
        }
        app.update_title(&cc.egui_ctx);
        Ok(app)
    }

    fn with_renderer(sliders: Option<SliderRenderer>) -> Self {
        Self {
            editor: None,
            siblings: vec![],
            sliders,
            tool: Tool::Select,
            draft: Draft::None,
            drag: Drag::None,
            preview: None,
            anchor_presses: 0,
            pressed_edges: None,
            pressed_range: None,
            range_start: None,
            copied: Copied::default(),
            player: None,
            song: None,
            sounds: None,
            sounds_revision: None,
            speed: 100,
            heard: 0.0,
            next_frame: None,
            new_combo: false,
            grid_snap: true,
            distance_snap: false,
            snaps_outside: false,
            locked: false,
            zoom: 0.25,
            wheel: Wheel::default(),
            keys: Keys::default(),
            dialog: Dialog::None,
            background: Background::default(),
            background_file: None,
            background_name: None,
            recovery: Recovery::default(),
            export: None,
            settings: Settings::default(),
            settings_open: false,
            timing: TimingWindow::default(),
            setup: SetupWindow::default(),
            transform: None,
            generate: None,
            closes_popup: false,
            message: String::new(),
            quitting: false,
            playfield_area: Rect::ZERO,
            timeline_area: Rect::ZERO,
            seek_area: Rect::ZERO,
        }
    }

    // --- Files ---

    fn load(&mut self, path: &Path) {
        match Editor::open(path) {
            Ok(editor) => {
                // The changes of the map before were saved or discarded.
                self.recovery.clear();
                self.show(editor, path);
                if let Some(found) = self.recovery.find(Some(path)) {
                    self.dialog = Dialog::Recover(Box::new(found));
                }
            }
            Err(e) => self.message = e,
        }
    }

    /// Continues with changes that were left behind.
    fn recover(&mut self, found: &Found) {
        let Some(path) = self.editor.as_ref().map(|e| e.path().to_path_buf()) else { return };
        match found.open(&path) {
            Ok(editor) => {
                let kept = self.recovery.adopt(found, &editor);
                self.show(editor, &path);
                self.message = kept.err().unwrap_or("Restored. Save to keep the changes.".into());
            }
            Err(e) => self.message = e,
        }
    }

    /// Shows a map that was opened.
    fn show(&mut self, mut editor: Editor, path: &Path) {
        // Keep the position when switching between difficulties of one map.
        if let Some(old) = self.editor.as_ref().filter(|old| old.path().parent() == path.parent()) {
            editor.seek(old.time);
        }
        self.message = match editor.map().unparsed_entries {
            0 => String::new(),
            n => format!("{n} lines were not understood. They are kept when saving."),
        };
        self.open_song(&mut editor);
        editor.fade_out = f64::from(self.settings.fade_out);
        editor.clamp_to_playfield = self.settings.clamp_to_playfield;
        editor.spacing_from_previous = self.settings.spacing_from_previous;
        self.pressed_edges = None;
        self.pressed_range = None;
        self.range_start = None;
        self.background_name = None;
        self.editor = Some(editor);
        self.siblings = siblings(path);
        self.timing.reset();
        self.setup.reset();
        self.transform = None;
        self.generate = None;
        self.draft = Draft::None;
        self.drag = Drag::None;
    }

    /// Opens the song of a difficulty. Difficulties often share one, which then keeps
    /// playing.
    fn open_song(&mut self, editor: &mut Editor) {
        let song = editor.song_path();
        if self.player.is_none() || song != self.song {
            self.player = None;
            match song.as_deref().ok_or("the file was not found".to_string()).and_then(Player::open) {
                Ok(player) => self.player = Some(player),
                Err(e) => self.message = format!("The song cannot be played: {e}. {}", self.message),
            }
            self.song = song;
        }
        self.sounds_revision = None;
        if let Some(player) = &mut self.player {
            player.set_volume(self.settings.volume());
            player.offset = f64::from(self.settings.song_offset);
        }
        editor.song_length = self.player.as_ref().and_then(Player::length);
    }

    /// Runs `next`, asking first if it would lose changes.
    fn request(&mut self, next: Next, ctx: &egui::Context) {
        if let Some(window) = self.staged() {
            self.dialog = Dialog::Staged(window, Some(next));
        } else if self.editor.as_ref().is_some_and(Editor::is_dirty) {
            self.dialog = Dialog::Unsaved(next);
        } else {
            self.proceed(next, ctx);
        }
    }

    fn proceed(&mut self, next: Next, ctx: &egui::Context) {
        self.dialog = Dialog::None;
        match next {
            Next::Open(path) => {
                self.load(&path);
                self.update_title(ctx);
            }
            Next::Create { name, copy_objects } => {
                self.create(&name, copy_objects);
                self.update_title(ctx);
            }
            Next::CreateMap(new, songs) => {
                self.create_map(&new, &songs);
                self.update_title(ctx);
            }
            Next::Quit => {
                self.quitting = true;
                self.recovery.clear();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Asks for the names of a map for this song.
    fn ask_for_names(&mut self, song: &Path) {
        match NewMapDialog::new(song, find_songs_folder(), &self.settings.creator) {
            Ok(dialog) => self.dialog = Dialog::NewMap(Box::new(dialog)),
            Err(e) => {
                self.dialog = Dialog::None;
                self.message = e;
            }
        }
    }

    /// Creates a map for a new song and opens it.
    fn create_map(&mut self, new: &NewMap, songs: &Path) {
        match new.create(songs) {
            Ok(path) => {
                let remembered = self.settings.remember_creator(&new.creator);
                self.load(&path);
                if self.message.is_empty() {
                    self.message = match remembered {
                        Ok(()) => "Created. Press F6 and add a red line to set the BPM.".into(),
                        Err(e) => e,
                    };
                }
            }
            Err(e) => self.message = e,
        }
    }

    /// Creates a difficulty and opens it. Changes that were not saved have been discarded
    /// by now, so they must not end up in the new difficulty.
    fn create(&mut self, name: &str, copy_objects: bool) {
        let Some(editor) = &self.editor else { return };
        let saved = if editor.is_dirty() { Some(Editor::open(editor.path())) } else { None };
        let created = match &saved {
            Some(Ok(saved)) => saved.create_difficulty(name, copy_objects),
            Some(Err(e)) => Err(e.clone()),
            None => editor.create_difficulty(name, copy_objects),
        };
        match created {
            Ok(path) => {
                self.load(&path);
                if self.message.is_empty() {
                    self.message = format!("Created {}.", name.trim());
                }
            }
            Err(e) => self.message = e,
        }
    }

    fn save(&mut self, overwrite: bool, next: Option<Next>, ctx: &egui::Context) {
        let staged = self.staged().is_some();
        let Some(editor) = &mut self.editor else { return };
        self.dialog = Dialog::None;
        match editor.save(overwrite) {
            Ok(saved) => {
                self.message = if staged { "Saved, without the staged changes." } else { "Saved." }.into();
                match saved {
                    Saved::SameName => {}
                    Saved::Renamed => self.siblings = siblings(editor.path()),
                    Saved::NotRenamed(why) => {
                        self.message = format!("Saved, but the file keeps its old name: {why}");
                    }
                }
                if let Some(next) = next {
                    self.proceed(next, ctx);
                }
            }
            Err(SaveError::ChangedOnDisk) => self.dialog = Dialog::Overwrite(next),
            Err(e) => self.message = format!("Not saved: {e}"),
        }
    }

    /// Packs the map in the background, because large ones take a while.
    fn start_export(&mut self, ctx: &egui::Context) {
        let Some(editor) = &self.editor else { return };
        if self.export.is_some() {
            self.message = "The last export is still running.".into();
            return;
        }
        if self.staged().is_some() || editor.is_dirty() {
            self.message = "Save first. The package has the files as they are on disk.".into();
            return;
        }
        let target = match export::target(editor.map(), editor.path(), find_songs_folder().as_deref()) {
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

    fn set_background(&mut self, image: &Path) {
        self.dialog = Dialog::None;
        self.message = match &mut self.editor {
            Some(editor) => match editor.set_background(image) {
                Ok(()) => "Changed the background of this difficulty.".into(),
                Err(e) => e,
            },
            None => "Open a beatmap first, then drop its background image.".into(),
        };
    }

    /// Finds the background's file again after its name in the map changed.
    fn follow_background(&mut self) {
        let Some(editor) = &self.editor else { return };
        let name = editor.map().background();
        if self.background_name.as_deref() != name {
            self.background_name = name.map(str::to_string);
            self.background_file = editor.background_path();
        }
    }

    fn update_title(&self, ctx: &egui::Context) {
        let title = self.editor.as_ref().map_or("osu! editor".into(), |e| {
            let get = |key| e.map().get("Metadata", key).unwrap_or("");
            format!("{} - {} [{}]", get("Artist"), get("Title"), get("Version"))
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    // --- Actions ---

    fn run(&mut self, action: Action, ctx: &egui::Context) {
        // The action may change the object that a preview was made from.
        if self.drag.has_preview() {
            self.drag = Drag::None;
        }
        if action == Action::Open {
            self.dialog = Dialog::Open(OpenDialog::new(self.editor.as_ref().map(Editor::path)));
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
            if matches!(self.draft, Draft::None) && self.has_popup() {
                self.closes_popup = true;
                return;
            }
        }
        let Some(editor) = &mut self.editor else { return };
        match action {
            Action::Open | Action::NewMap | Action::Save => {}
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
                self.dialog = Dialog::NewDifficulty { name: String::new(), copy_objects: false };
            }
            Action::SelectAll | Action::Delete | Action::Undo | Action::Redo
                if self.timing.focused_draft().is_some_and(|d| {
                    // With nothing staged, undo is about changes that were applied.
                    d.is_staged() || !matches!(action, Action::Undo)
                }) =>
            {
                let Some(draft) = self.timing.focused_draft() else { return };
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
                if self.timing.is_staged() && editor.undo_changes_timing(action == Action::Redo) =>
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
                if self.timing.open {
                    self.close_window(Staged::Timing);
                } else {
                    self.timing.open(editor);
                }
            }
            Action::SetupWindow => {
                if self.setup.open {
                    self.close_window(Staged::Setup);
                } else {
                    self.setup.open = true;
                }
            }
            Action::AddTimingPoint(red) => {
                let result = self.timing.add(editor, red);
                self.report(result);
            }
            Action::DeleteTimingPoint => {
                let result = match self.timing.draft() {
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
                if let Some(editor) = &mut self.editor {
                    editor.delete_selection();
                }
            }
            Action::Paste(text) => self.paste(&text),
            Action::Clone => drop(editor.clone_selection()),
            Action::Delete => editor.delete_selection(),
            Action::Reverse => {
                if self.can_transform()
                    && let Some(editor) = &mut self.editor
                {
                    editor.reverse_selection();
                }
            }
            Action::Transform(transform) => self.transform(transform),
            Action::TransformBy(kind) => {
                if self.can_transform() {
                    self.transform = Some(TransformWindow::new(kind));
                    self.generate = None;
                }
            }
            Action::Generate(kind) => {
                if kind == generate_window::Kind::Stream {
                    if !self.can_transform() {
                        return;
                    }
                    if self.editor.as_ref().is_none_or(|e| e.stream_slider().is_none()) {
                        self.message = "Select one slider first.".into();
                        return;
                    }
                }
                self.transform = None;
                self.generate = self.editor.as_ref().map(|e| GenerateWindow::new(kind, e));
            }
            Action::Cancel => {
                if matches!(self.draft, Draft::None) {
                    editor.clear_selection();
                }
                self.draft = Draft::None;
                self.drag = Drag::None;
            }
            Action::Tool(tool) => {
                self.tool = tool;
                self.draft = Draft::None;
                self.drag = Drag::None;
            }
            Action::NewCombo => {
                if editor.selection().is_empty() {
                    self.new_combo = !self.new_combo;
                } else {
                    editor.toggle_new_combo();
                }
            }
            Action::Addition(addition) => drop(editor.toggle_addition(addition)),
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
                    editor.move_selection(x, y);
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
            Action::ChangeVolume(percent) => {
                let saved = self.settings.change_master(percent);
                self.message = format!("Volume {}%", self.settings.master);
                self.apply_volume(saved.map(|()| true));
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
        if self.drag.has_preview() {
            return self.preview.as_ref();
        }
        // While the selection is dragged, it is not where the result would be.
        let dragging = !matches!(self.drag, Drag::None | Drag::Box { .. } | Drag::TimelineBox { .. });
        self.transform.as_ref().filter(|_| !dragging)?.previews()
    }

    /// Whether objects are selected and may be moved. Says why if not.
    fn can_transform(&mut self) -> bool {
        let empty = self.editor.as_ref().is_none_or(|e| e.selection().is_empty());
        self.message = match (empty, self.locked) {
            (true, _) => "Select some objects first.",
            (_, true) => "The notes are locked. Press L to unlock them.",
            _ => "",
        }
        .into();
        !empty && !self.locked
    }

    fn transform(&mut self, transform: Transform) {
        if !self.can_transform() {
            return;
        }
        let Some(editor) = &mut self.editor else { return };
        editor.transform(transform);
        if editor.selected_objects().any(|o| is_outside(o.pos)) {
            self.message = "Some of the objects are outside the playfield.".into();
        }
    }

    fn show_transform(&mut self, ctx: &egui::Context) {
        let (Some(editor), Some(window)) = (&self.editor, &mut self.transform) else { return };
        let corner = self.playfield_area.min + egui::vec2(8.0, 8.0);
        match window.show(ctx, editor, corner) {
            Some(transform_window::Request::Apply) => {
                let transform = window.transform();
                self.transform = None;
                self.transform(transform);
            }
            Some(transform_window::Request::Close) => self.transform = None,
            None => {}
        }
    }

    fn show_generate(&mut self, ctx: &egui::Context) {
        let (Some(editor), Some(window)) = (&mut self.editor, &mut self.generate) else { return };
        let corner = self.playfield_area.min + egui::vec2(8.0, 8.0);
        match window.show(ctx, editor, corner) {
            Some(generate_window::Request::Apply) => {
                let what = window.what(editor);
                let makes_polygon = matches!(what, Generate::Polygon { .. });
                if !makes_polygon && self.locked {
                    self.message = "The notes are locked. Press L to unlock them.".into();
                } else if editor.generate(what, makes_polygon && self.new_combo) {
                    self.new_combo &= !makes_polygon;
                }
                self.generate = None;
                // The playfield was already drawn in this frame.
                ctx.request_repaint();
            }
            Some(generate_window::Request::Close) => self.generate = None,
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
        let Some(editor) = &self.editor else { return };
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
        let (Some(editor), Some(player)) = (&self.editor, &mut self.player) else { return };
        if let Err(e) = player.play(editor.time, f64::from(self.speed) / 100.0) {
            player.pause();
            self.message = format!("Cannot play sound: {e}");
        }
    }

    /// Gives the player the hitsounds of the map as it is now.
    fn send_sounds(&mut self) {
        let (Some(editor), Some(player)) = (&self.editor, &mut self.player) else { return };
        let Some(folder) = editor.path().parent() else { return };
        if self.sounds_revision == Some(editor.revision()) {
            return;
        }
        let library = match self.sounds.take() {
            Some(library) if library.map_folder() == folder => library,
            _ => {
                let library = SoundLibrary::new(folder, &songs_folder());
                if !library.has_built_in() {
                    self.message = "osu! was not found, so only this map's own hitsounds are played.".into();
                }
                library
            }
        };
        let library = self.sounds.insert(library);
        library.set_skin(&self.settings.hitsound_skin);
        player.set_sounds(library.resolve(editor.hit_sounds()));
        self.sounds_revision = Some(editor.revision());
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
        self.speed = percent.clamp(25, 200);
        if self.is_playing() {
            self.play();
        }
    }

    /// Moves the editor along with the song.
    fn follow_song(&mut self, ctx: &egui::Context) {
        let (Some(editor), Some(player)) = (&mut self.editor, &mut self.player) else { return };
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
        if self.editor.as_ref().is_some_and(|e| e.time != self.heard) {
            self.play();
        }
    }

    fn copy(&mut self, ctx: &egui::Context) {
        let Some(editor) = &self.editor else { return };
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
        let Some(editor) = &mut self.editor else { return };
        let other = Timestamp::parse(text).filter(|_| text.trim() != self.copied.text.trim());
        if other.is_none() && editor.paste(&self.copied.objects, editor.placement_time()) {
            self.message.clear();
            return;
        }
        self.message = match other.or_else(|| Timestamp::parse(text)) {
            Some(to) => {
                let found = editor.go_to(&to);
                let time = timestamp(f64::from(to.time));
                match to.combo_numbers.len() {
                    0 => format!("Went to {time}."),
                    n => format!("Went to {time} and selected {found} of {n} objects."),
                }
            }
            None => "There is nothing to paste.".into(),
        };
    }

    // --- Playfield ---

    fn playfield(&mut self, ui: &mut egui::Ui) {
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.playfield_area = area;
        let Some(editor) = &mut self.editor else {
            let text = "Press Ctrl+O to open a beatmap";
            ui.painter().text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(18.0),
                Color32::GRAY,
            );
            return;
        };
        let view = View::fit(area);
        let (pointer, modifiers) = ui.input(|i| (i.pointer.clone(), i.modifiers));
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
        let mut snaps_outside = false;
        // Presses only count over the playfield; a drag may leave it.
        let pressed = hover.filter(|_| pointer.primary_pressed()).map(|p| view.to_osu(p));
        let right_pressed = hover.filter(|_| pointer.secondary_pressed()).map(|p| view.to_osu(p));
        let cursor = pointer.latest_pos().map(|p| view.to_osu(p));

        if self.tool == Tool::Select {
            const ANCHOR_REACH: f32 = 8.0;
            let anchor_at = |editor: &Editor, at| editor.pick_anchor(at, ANCHOR_REACH / view.scale);
            let pressed_anchor = pressed.and_then(|at| anchor_at(editor, at));
            if pressed.is_some() {
                self.anchor_presses = if pressed_anchor.is_some() { self.anchor_presses + 1 } else { 0 };
                self.preview = None;
            }
            // The end of a slider usually has a control point in its middle.
            let on_slider = |e: &Editor, o: &HitObject, at| match pressed_anchor {
                Some(index) => o.slider().is_some_and(|s| index == s.points.len()),
                None => e.pick(at) == Some(o.id),
            };
            if let Some(at) = pressed
                && !modifiers.ctrl
                && editor.active_slider().is_some_and(|(o, _)| on_slider(editor, o, at))
            {
                let edges = editor.edges_at(at);
                // As on the timeline, clicking them again selects the whole slider.
                let edges = edges.filter(|_| edges != editor.selected_edges());
                self.pressed_edges = Some((view.to_screen(at), edges));
            }
            if let (Some(at), Some(index)) = (pressed, pressed_anchor) {
                self.drag = Drag::None;
                if self.locked {
                } else if modifiers.ctrl {
                    editor.toggle_red_anchor(index);
                } else if let Some(anchor) = editor.anchor(index) {
                    self.drag = Drag::Anchor { index, grabbed: at, anchor, to: anchor };
                }
            } else if let Some(at) = pressed
                && modifiers.ctrl
                && !self.locked
                && editor.active_slider().is_some_and(|(o, _)| editor.pick(at) == Some(o.id))
            {
                // The new point can be dragged right away.
                self.drag = match editor.add_anchor(at, to_grid).and_then(|i| Some((i, editor.anchor(i)?))) {
                    Some((index, anchor)) => Drag::Anchor { index, grabbed: at, anchor, to: anchor },
                    None => Drag::None,
                };
            } else if let Some(at) = pressed {
                let hit = editor.pick(at);
                if let Some(id) = hit.filter(|_| modifiers.shift) {
                    // A single selected slider is already handled above.
                    self.pressed_range = self.pressed_edges.is_none().then_some((view.to_screen(at), id));
                } else if let Some(id) = hit {
                    self.range_start = Some(id);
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
                self.drag = match anchor {
                    Some(anchor) if !self.locked => Drag::Move { grabbed: at, anchor, delta: (0, 0) },
                    Some(_) => Drag::None,
                    None if hit.is_some() => Drag::None,
                    None => Drag::Box { from: at },
                };
            }
            if let (Drag::Move { grabbed, .. }, Some(at)) = (self.drag, cursor)
                && (at - grabbed).length() * view.scale > CLICK_DISTANCE
                && let Some((_, id)) = self.pressed_range.take()
                && !editor.selection().contains(&id)
            {
                editor.select_only(id);
            }
            if let (Drag::Move { grabbed, anchor, delta }, Some(at)) = (&mut self.drag, cursor) {
                let moved = at - *grabbed;
                // Ignore tiny movements, or a click could shift an off-grid object.
                if *delta != (0, 0) || moved.length() * view.scale > CLICK_DISTANCE {
                    let snapped = if by_distance { editor.snap_drag(moved) } else { None };
                    snaps_outside = snapped.is_some_and(|(x, y)| editor.moves_outside(x, y));
                    let (x, y) = snapped.unwrap_or_else(|| {
                        let target = editor.snap_position(Vec2::from(*anchor) + moved, to_grid);
                        (target.x - anchor.x, target.y - anchor.y)
                    });
                    *delta = editor.clamp_move(x, y);
                }
            }
            if let (Drag::Anchor { index, grabbed, anchor, to }, Some(at)) = (&mut self.drag, cursor) {
                let moved = at - *grabbed;
                if to != anchor || moved.length() * view.scale > CLICK_DISTANCE {
                    let target = editor.snap_anchor(Vec2::from(*anchor) + moved, to_grid);
                    if target != *to {
                        *to = target;
                        // Back at the start means no change, not even to the length.
                        self.preview = if target == *anchor {
                            None
                        } else {
                            editor.move_anchor(*index, target).map(Previews::from)
                        };
                        // The timeline was already drawn in this frame.
                        ui.ctx().request_repaint();
                    }
                }
            }
            if pointer.primary_released() {
                match (self.drag, cursor) {
                    (Drag::Anchor { .. }, _) => {
                        if let Some(preview) = self.preview.take() {
                            editor.apply(preview);
                        }
                        self.drag = Drag::None;
                    }
                    (Drag::Move { delta, .. }, _) => {
                        editor.move_selection(delta.0, delta.1);
                        self.drag = Drag::None;
                    }
                    (Drag::Box { from }, Some(to)) => {
                        editor.select_in_area(from, to, modifiers.ctrl);
                        self.drag = Drag::None;
                    }
                    _ => {}
                }
            }
            if let Some(index) = cursor.and_then(|at| anchor_at(editor, at))
                && response.double_clicked()
                && self.anchor_presses >= 2
                && !modifiers.ctrl
                && !self.locked
            {
                editor.toggle_red_anchor(index);
            }
            if let Some(at) = right_pressed {
                self.drag = Drag::None;
                let anchor = anchor_at(editor, at);
                // Removing the only point besides the head deletes the slider.
                let handled = anchor.is_some_and(|i| self.locked || editor.remove_anchor(i));
                if let Some(id) = editor.pick(at).filter(|_| !handled) {
                    editor.delete(id);
                }
            }
        } else {
            let left =
                pressed.map(|at| placed_at(editor, self.tool, &self.draft, at, to_grid, by_distance).0);
            let right =
                right_pressed.map(|at| placed_at(editor, self.tool, &self.draft, at, to_grid, by_distance).0);
            place(editor, self.tool, &mut self.draft, &mut self.new_combo, left, right, &mut self.message);
        }

        let ghost = hover
            .filter(|_| self.tool != Tool::Select)
            .map(|p| placed_at(editor, self.tool, &self.draft, view.to_osu(p), to_grid, by_distance))
            .and_then(|(at, outside)| {
                snaps_outside = outside;
                ghost(editor, self.tool, &self.draft, at)
            });
        let mut ghosts: Vec<Ghost> = ghost.into_iter().collect();
        if let Some(window) = &self.generate {
            let circles = editor.generated(window.what(editor));
            ghosts.extend(circles.iter().map(|c| Ghost { head: c.pos, points: vec![], path: None }));
        }
        if self.snaps_outside != snaps_outside {
            self.snaps_outside = snaps_outside;
            // The button that shows it was already drawn in this frame.
            ui.ctx().request_repaint();
        }
        let drag = if let Drag::Move { delta, .. } = self.drag { delta } else { (0, 0) };
        let painter = ui.painter_at(area);
        let show_grid = self.grid_snap;
        let file = self.background_file.as_deref().filter(|_| self.settings.show_background);
        if let Err(e) = self.background.update(ui.ctx(), file) {
            self.message = format!("The background image cannot be shown: {e}");
        }
        let brightness = self.settings.background_brightness as f32 / 100.0;
        let background = &self.background;
        let previews = self.previews();
        let Some(editor) = &self.editor else { return };
        let sliders = self.sliders.as_ref();
        Scene { editor, sliders, area, view, show_grid, background, brightness, drag, previews }
            .paint(&painter, &ghosts);
        if let (Drag::Box { from }, Some(to)) = (self.drag, cursor) {
            selection_box(&painter, Rect::from_two_pos(view.to_screen(from), view.to_screen(to)));
        }
    }

    /// Selects the pressed slider edges if the press was a click and not a drag.
    fn finish_click(&mut self, ctx: &egui::Context) {
        let pointer = ctx.input(|i| i.pointer.clone());
        if !pointer.primary_released() {
            return;
        }
        if let Some((from, edges)) = self.pressed_edges.take()
            && let Some(editor) = &mut self.editor
            && pointer.latest_pos().is_some_and(|to| to.distance(from) <= CLICK_DISTANCE)
        {
            editor.select_edges(edges);
            // Everything was already drawn in this frame.
            ctx.request_repaint();
        }
        if let Some((from, id)) = self.pressed_range.take()
            && let Some(editor) = &mut self.editor
            && pointer.latest_pos().is_some_and(|to| to.distance(from) <= CLICK_DISTANCE)
        {
            // The selection can have changed elsewhere since the last click.
            let selected = |id: &ObjectId| editor.selection().contains(id);
            let first = || editor.selected_objects().next().map(|o| o.id);
            let start = self.range_start.filter(selected).or_else(first).unwrap_or(id);
            self.range_start = Some(start);
            editor.select_range(start, id, ctx.input(|i| i.modifiers.ctrl));
            ctx.request_repaint();
        }
    }

    // --- Timeline ---

    fn timeline(&mut self, ui: &mut egui::Ui, width: f32) {
        let size = egui::vec2(width, 64.0);
        let (area, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.timeline_area = area;
        let Some(editor) = &mut self.editor else { return };
        let (pointer, modifiers) = ui.input(|i| (i.pointer.clone(), i.modifiers));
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
                    self.pressed_edges = Some((at, edge.filter(|_| edge != editor.selected_edges())));
                } else if modifiers.shift {
                    self.pressed_range = Some((at, id));
                }
                if !modifiers.shift {
                    self.range_start = Some(id);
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
                    self.preview = None;
                    let timeline = Timeline { editor, area, zoom, drag: 0, previews: None };
                    self.drag = if timeline.is_on_end(id, at) {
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
                self.drag = Drag::Break { index, is_end, grabbed: time, old, new: old };
            } else {
                self.drag = Drag::TimelineBox { from: time };
            }
        }
        if let (Drag::TimelineMove { grabbed, .. } | Drag::TimelineEnd { grabbed, .. }, Some(time)) =
            (self.drag, cursor)
            && ((time - grabbed) as f32 * zoom).abs() > CLICK_DISTANCE
            && let Some((_, id)) = self.pressed_range.take()
            && !editor.selection().contains(&id)
        {
            editor.select_only(id);
        }
        if let (Drag::TimelineMove { grabbed, anchor, delta }, Some(time)) = (&mut self.drag, cursor) {
            let moved = time - *grabbed;
            if *delta != 0 || (moved as f32 * zoom).abs() > CLICK_DISTANCE {
                let target = f64::from(*anchor) + moved;
                let points = &editor.map().timing_points;
                let snapped =
                    if modifiers.shift { target } else { timing::snap(points, target, editor.divisor) };
                *delta = timing::to_object_time(snapped) - *anchor;
            }
        }
        if let (Drag::TimelineEnd { id, grabbed, end }, Some(time)) = (self.drag, cursor) {
            let moved = time - grabbed;
            if self.preview.is_some() || (moved as f32 * zoom).abs() > CLICK_DISTANCE {
                let length = if modifiers.shift { editor.drag_length(id, end + moved) } else { None };
                self.preview = length.or_else(|| editor.drag_end(id, end + moved)).map(Previews::from);
            }
        }
        if let (Drag::Break { index, is_end, grabbed, old, new }, Some(time)) = (&mut self.drag, cursor) {
            let moved = time - *grabbed;
            if new != old || (moved as f32 * zoom).abs() > CLICK_DISTANCE {
                let edge = if *is_end { old.1 } else { old.0 };
                *new = editor.drag_break(*index, *is_end, edge + moved, !modifiers.shift).unwrap_or(*old);
            }
        }
        if pointer.primary_released() {
            match (self.drag, cursor) {
                (Drag::Break { index, old, new, .. }, _) => {
                    if new != old {
                        editor.change_break(index, new);
                    }
                    self.drag = Drag::None;
                }
                (Drag::TimelineEnd { .. }, _) => {
                    if let Some(preview) = self.preview.take() {
                        editor.apply(preview);
                    }
                    self.drag = Drag::None;
                }
                (Drag::TimelineMove { delta, .. }, _) => {
                    editor.shift_selection_time(delta);
                    self.drag = Drag::None;
                }
                (Drag::TimelineBox { from }, Some(to)) => {
                    editor.select_in_time(from, to, modifiers.ctrl);
                    self.drag = Drag::None;
                }
                _ => {}
            }
        }
        if let (Some(at), true) = (hover, pointer.secondary_pressed())
            && let Some(id) = pick(editor, at)
        {
            self.drag = Drag::None;
            editor.delete(id);
        }

        let drag = if let Drag::TimelineMove { delta, .. } = self.drag { delta } else { 0 };
        let previews = self.previews();
        let Some(editor) = &self.editor else { return };
        let timeline = Timeline { editor, area, zoom, drag, previews };
        let painter = ui.painter_at(area);
        let dragged = if let Drag::Break { index, new, .. } = self.drag { Some((index, new)) } else { None };
        timeline.paint(&painter, dragged);
        // Objects are in front of breaks, so they get the click.
        let on_edge = |at| timeline.pick(at).is_none() && timeline.break_edge_at(at).is_some();
        if dragged.is_some() || (matches!(self.drag, Drag::None) && hover.is_some_and(on_edge)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if let (Drag::TimelineBox { from }, Some(to)) = (self.drag, cursor) {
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
        let modifiers = ctx.input(|i| i.modifiers);
        if modifiers.alt {
            return;
        }
        let steps = self.wheel.steps(ctx);
        let Some(editor) = self.editor.as_mut().filter(|_| steps != 0) else { return };
        if modifiers.ctrl {
            editor.step_divisor(-steps);
        } else {
            editor.seek_ticks(steps * if modifiers.shift { input::FAST } else { 1 });
        }
    }

    // --- Panels ---

    fn menu(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let mut paste = false;
        let mut open = None;
        egui::MenuBar::new().ui(ui, |ui| {
            let mut item = |ui: &mut egui::Ui, text: &str, shortcut: &str, value: Action| {
                if ui.add(egui::Button::new(text).shortcut_text(shortcut)).clicked() {
                    action = Some(value);
                    ui.close();
                }
            };
            ui.menu_button("File", |ui| {
                item(ui, "Open…", "Ctrl+O", Action::Open);
                item(ui, "Save", "Ctrl+S", Action::Save);
                ui.separator();
                item(ui, "New beatmap…", "", Action::NewMap);
                item(ui, "New difficulty…", "", Action::NewDifficulty);
                ui.separator();
                item(ui, "Set background image…", "", Action::SetBackground);
                item(ui, "Export as .osz", "", Action::Export);
            });
            ui.menu_button("Edit", |ui| {
                item(ui, "Undo", "Ctrl+Z", Action::Undo);
                item(ui, "Redo", "Ctrl+Y", Action::Redo);
                ui.separator();
                item(ui, "Cut", "Ctrl+X", Action::Cut);
                item(ui, "Copy", "Ctrl+C", Action::Copy);
                if ui.add(egui::Button::new("Paste").shortcut_text("Ctrl+V")).clicked() {
                    paste = true;
                    ui.close();
                }
                item(ui, "Clone", "Ctrl+D", Action::Clone);
                ui.separator();
                item(ui, "Select all", "Ctrl+A", Action::SelectAll);
                item(ui, "Delete", "Delete", Action::Delete);
                ui.separator();
                item(ui, "Reverse selection", "Ctrl+G", Action::Reverse);
                item(ui, "Flip horizontally", "Ctrl+H", Action::Transform(Transform::FlipHorizontally));
                item(ui, "Flip vertically", "Ctrl+J", Action::Transform(Transform::FlipVertically));
                item(ui, "Rotate 90° clockwise", "Ctrl+.", quarter_turn(90.0));
                item(ui, "Rotate 90° anticlockwise", "Ctrl+,", quarter_turn(-90.0));
                let (rotate, scale) = (transform_window::Kind::Rotate, transform_window::Kind::Scale);
                item(ui, "Rotate by…", "Ctrl+Shift+R", Action::TransformBy(rotate));
                item(ui, "Scale by…", "Ctrl+Shift+S", Action::TransformBy(scale));
                ui.separator();
                let (polygon, stream) = (generate_window::Kind::Polygon, generate_window::Kind::Stream);
                item(ui, "Create polygon circles…", "Ctrl+Shift+D", Action::Generate(polygon));
                item(ui, "Convert slider to stream…", "Ctrl+Shift+F", Action::Generate(stream));
                ui.separator();
                item(ui, "Insert break", "", Action::AddBreak);
                item(ui, "Remove break", "", Action::RemoveBreak);
                item(ui, "Reset breaks", "", Action::ResetBreaks);
            });
            ui.menu_button("Difficulty", |ui| {
                let current = self.editor.as_ref().map(Editor::path);
                for s in &self.siblings {
                    let is_current = current == Some(&s.path);
                    // Song setup may have renamed it.
                    let name = self.editor.as_ref().filter(|_| is_current);
                    let name = name.and_then(|e| e.map().get("Metadata", "Version")).unwrap_or(&s.name);
                    if ui.selectable_label(is_current, name).clicked() {
                        open = Some(s.path.clone());
                        ui.close();
                    }
                }
            });
            item(ui, "Song setup", "F4", Action::SetupWindow);
            ui.menu_button("Timing", |ui| {
                item(ui, "Timing and control points", "F6", Action::TimingWindow);
                ui.separator();
                item(ui, "Add red line", "Ctrl+P", Action::AddTimingPoint(true));
                item(ui, "Add green line", "Ctrl+Shift+P", Action::AddTimingPoint(false));
                item(ui, "Delete current line", "Ctrl+I", Action::DeleteTimingPoint);
                ui.separator();
                item(ui, "Add bookmark", "Ctrl+B", Action::AddBookmark);
                item(ui, "Remove nearest bookmark", "Ctrl+Shift+B", Action::RemoveBookmark);
                ui.separator();
                item(ui, "Set preview point", "", Action::SetPreviewPoint);
            });
            if ui.selectable_label(self.settings_open, "Editor settings").clicked() {
                self.settings_open = !self.settings_open;
            }
            if let Some(editor) = &self.editor {
                let get = |key| editor.map().get("Metadata", key).unwrap_or("");
                let dirty = if editor.is_dirty() { " *" } else { "" };
                ui.weak(format!("{} - {} [{}]{dirty}", get("Artist"), get("Title"), get("Version")));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(&self.message));
        });
        if paste {
            self.keys.request_paste(ui.ctx());
        }
        if let Some(action) = action {
            self.run(action, ui.ctx());
        }
        if let Some(path) = open
            && self.editor.as_ref().is_none_or(|e| e.path() != path)
        {
            self.request(Next::Open(path), ui.ctx());
        }
    }

    fn top(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                if ui.small_button("+").on_hover_text("Zoom in (Alt+wheel)").clicked() {
                    self.zoom_timeline(1);
                }
                if ui.small_button("−").on_hover_text("Zoom out (Alt+wheel)").clicked() {
                    self.zoom_timeline(-1);
                }
            });
            const SNAP_WIDTH: f32 = 130.0;
            self.timeline(ui, (ui.available_width() - SNAP_WIDTH).max(50.0));
            let Some(editor) = &mut self.editor else { return };
            ui.vertical(|ui| {
                // As in stable, Alt turns it into the slider for distance snap.
                let modifiers = ui.input(|i| i.modifiers);
                if modifiers.alt {
                    ui.label(format!("Distance {:.2}x", editor.spacing()));
                    let mut spacing = editor.spacing();
                    let slider = egui::Slider::new(&mut spacing, SPACING_RANGE)
                        .show_value(false)
                        // Otherwise showing it would change a value outside the range.
                        .clamping(egui::SliderClamping::Never);
                    if ui.add(slider).changed() {
                        let digits = if modifiers.shift { 100.0 } else { 10.0 };
                        editor.set_spacing((spacing * digits).round() / digits);
                    }
                    return;
                }
                ui.label(format!("Beat snap 1/{}", editor.divisor));
                let mut i = DIVISORS.iter().position(|&d| d == editor.divisor).unwrap_or(3);
                let slider = egui::Slider::new(&mut i, 0..=DIVISORS.len() - 1).show_value(false);
                if ui.add(slider).changed() {
                    editor.divisor = DIVISORS[i];
                }
            });
        });
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        for (tool, name, key) in [
            (Tool::Select, "Select", "1"),
            (Tool::Circle, "Circle", "2"),
            (Tool::Slider, "Slider", "3"),
            (Tool::Spinner, "Spinner", "4"),
        ] {
            if wide_button(ui, self.tool == tool, name, key) {
                self.run(Action::Tool(tool), ui.ctx());
            }
        }
        ui.separator();
        self.sample_set(ui, Part::Normal, "Sampleset", "Shift+Q W E R");
        self.sample_set(ui, Part::Additions, "Additions", "Ctrl+Q W E R");
    }

    fn sample_set(&mut self, ui: &mut egui::Ui, part: Part, name: &str, keys: &str) {
        let Some(editor) = &self.editor else { return };
        let mut sets = editor.current_hitsounds().into_iter().map(|h| h.sample_set(part));
        let first = sets.next().unwrap_or(0);
        let current = sets.all(|s| s == first).then_some(SampleSet::from_number(first));
        let choices = [
            ("Auto", None),
            ("Normal", Some(SampleSet::Normal)),
            ("Soft", Some(SampleSet::Soft)),
            ("Drum", Some(SampleSet::Drum)),
        ];
        let text = choices.iter().find(|(_, set)| current == Some(*set)).map_or("Mixed", |(text, _)| text);
        let mut chosen = None;
        ui.label(name);
        let list = egui::ComboBox::from_id_salt(name).width(ui.available_width()).selected_text(text);
        let shown = list.show_ui(ui, |ui| {
            for (text, set) in choices {
                if ui.selectable_label(current == Some(set), text).clicked() {
                    chosen = Some(set);
                }
            }
        });
        shown.response.on_hover_text(keys);
        if let Some(set) = chosen {
            self.run(Action::SampleSet(part, set), ui.ctx());
        }
    }

    fn toggles(&mut self, ui: &mut egui::Ui) {
        let combo = self.editor.as_ref().map_or(self.new_combo, |e| {
            let mut selected = e.selected_objects().peekable();
            if selected.peek().is_none() { self.new_combo } else { selected.all(|o| o.new_combo) }
        });
        let hitsounds = self.editor.as_ref().map(Editor::current_hitsounds).unwrap_or_default();
        let all = |a| !hitsounds.is_empty() && hitsounds.iter().all(|h| h.has(a));
        for (on, name, key, action) in [
            (combo, "New combo", "Q", Action::NewCombo),
            (all(Addition::Whistle), "Whistle", "W", Action::Addition(Addition::Whistle)),
            (all(Addition::Finish), "Finish", "E", Action::Addition(Addition::Finish)),
            (all(Addition::Clap), "Clap", "R", Action::Addition(Addition::Clap)),
            (self.grid_snap, "Grid snap", "T", Action::GridSnap),
            (self.distance_snap, "Dist. snap", "Y", Action::DistanceSnap),
            (self.locked, "Lock notes", "L", Action::LockNotes),
        ] {
            let warn = self.snaps_outside && action == Action::DistanceSnap;
            let name = egui::RichText::new(name);
            let name = if warn { name.color(ui.visuals().error_fg_color) } else { name };
            if wide_button(ui, on, name, key) {
                self.run(action, ui.ctx());
            }
        }
        let Some(editor) = &self.editor else { return };
        ui.separator();
        ui.label(format!("Grid {}", editor.grid_size));
        ui.label(format!("Distance {:.2}x", editor.spacing()));
        let previews = self.previews();
        let mut selected = editor.selected_objects();
        match (selected.next(), selected.next()) {
            (Some(o), None) => {
                let o = previews.and_then(|p| p.get(o.id)).map_or(o, |p| &p.object);
                ui.label(format!("x {}  y {}", o.pos.x, o.pos.y));
                ui.label(timestamp(f64::from(o.time)));
                if let Some(s) = o.slider() {
                    ui.label(format!("Length {:.1}", s.length));
                    ui.label(format!("Repeats {}", s.slides - 1));
                    match editor.selected_edges() {
                        Some(Edges::AtHead) => drop(ui.label("All at the head selected")),
                        Some(Edges::AtTail) => drop(ui.label("All at the tail selected")),
                        Some(Edges::One(0)) => drop(ui.label("Head selected")),
                        Some(Edges::One(e)) if e == s.slides.max(1) as usize => {
                            drop(ui.label("End selected"))
                        }
                        Some(Edges::One(e)) => drop(ui.label(format!("Repeat {e} selected"))),
                        None => {}
                    }
                }
                if let Some((_, d)) = editor.objects().find(|(other, _)| other.id == o.id) {
                    ui.colored_label(colour(editor.colour(d.combo)), format!("Combo {}", d.combo.number));
                }
            }
            (Some(_), Some(_)) => drop(ui.label(format!("{} selected", editor.selection().len()))),
            _ => {}
        }
    }

    fn bottom(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let mut speed = self.speed;
        let mut volume = Ok(false);
        let playing = self.is_playing();
        let Some(editor) = &mut self.editor else { return };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(timestamp(editor.time)).monospace().size(16.0));
            // Everything here has a constant width, so that the seek bar does not change its size.
            let percent = format!("{:>5.1}%", editor.time / editor.length().max(1.0) * 100.0);
            ui.label(egui::RichText::new(percent).monospace().weak());
            let (name, hint) = if playing { ("Pause", "Space or C") } else { ("Play", "Space or C") };
            if ui.add(egui::Button::new(name).min_size(egui::vec2(60.0, 0.0))).on_hover_text(hint).clicked() {
                action = Some(Action::TogglePlay);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for percent in [100, 75, 50, 25] {
                    if ui.selectable_label(speed == percent, format!("{percent}%")).clicked() {
                        speed = percent;
                    }
                }
                let is_other = speed % 25 != 0 || speed > 100;
                let other = if is_other { format!("{speed}%") } else { String::new() };
                ui.add_sized([36.0, ui.available_height()], egui::Label::new(other));
                // Stays open while the sliders are used.
                let config = egui::containers::menu::MenuConfig::new()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                let button = egui::containers::menu::MenuButton::new("Volume").config(config);
                let (response, shown) = button.ui(ui, |ui| self.settings.show_volume(ui));
                response.on_hover_text("Alt+Up / Alt+Down");
                volume = shown.map_or(Ok(false), |s| s.inner);
                self.seek_area = seek_bar::show(ui, editor);
            });
        });
        if let Some(action) = action {
            self.run(action, ui.ctx());
        }
        self.apply_volume(volume);
        if speed != self.speed {
            self.set_speed(speed);
        }
    }

    /// Settings that stable does not have. The rest of the editor stays usable, so that
    /// a change can be heard while the song plays.
    fn show_settings(&mut self, ctx: &egui::Context) {
        // Over the playfield, so that it does not hide the timeline.
        let corner = self.playfield_area.min + egui::vec2(8.0, 8.0);
        let window = egui::Window::new("Editor settings")
            .id(Popup::Settings.id())
            .open(&mut self.settings_open)
            .default_pos(corner);
        let shown = window.collapsible(false).resizable(false).default_width(300.0).show(ctx, |ui| {
            ui.set_max_width(300.0);
            self.settings.show(ui)
        });
        match shown.and_then(|w| w.inner) {
            Some(Ok(true)) => {}
            Some(Err(e)) => self.message = e,
            _ => return,
        }
        let Some(editor) = &mut self.editor else { return };
        editor.fade_out = f64::from(self.settings.fade_out);
        editor.clamp_to_playfield = self.settings.clamp_to_playfield;
        editor.spacing_from_previous = self.settings.spacing_from_previous;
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
        let Some(editor) = self.editor.as_mut().filter(|_| self.timing.open) else { return };
        let revision = editor.revision();
        let corner = self.playfield_area.min + egui::vec2(8.0, 8.0);
        match self.timing.show(ctx, editor, corner) {
            Some(Request::Add { red }) => {
                let result = self.timing.add(editor, red);
                self.report(result);
            }
            Some(Request::Delete) => {
                let result = self.timing.draft().map_or(Ok(()), |d| d.delete());
                self.report(result);
            }
            Some(Request::Apply) => self.apply_staged(Staged::Timing, ctx),
            Some(Request::Close) => self.close_window(Staged::Timing),
            None => {}
        }
        if self.editor.as_ref().is_some_and(|e| e.revision() != revision) {
            // The timelines were already drawn in this frame.
            ctx.request_repaint();
        }
    }

    fn show_setup(&mut self, ctx: &egui::Context) {
        let Some(editor) = self.editor.as_ref().filter(|_| self.setup.open) else { return };
        let corner = self.playfield_area.min + egui::vec2(32.0, 32.0);
        match self.setup.show(ctx, editor, corner) {
            Some(setup_window::Request::Apply) => self.apply_staged(Staged::Setup, ctx),
            Some(setup_window::Request::Close) => self.close_window(Staged::Setup),
            None => {}
        }
    }

    /// The first window with changes that were not applied.
    fn staged(&self) -> Option<Staged> {
        if self.timing.is_staged() {
            Some(Staged::Timing)
        } else {
            self.setup.is_staged().then_some(Staged::Setup)
        }
    }

    fn apply_staged(&mut self, window: Staged, ctx: &egui::Context) {
        let Some(editor) = &mut self.editor else { return };
        let (changed, message) = match window {
            Staged::Timing => (self.timing.apply(editor), "Applied the timing changes."),
            Staged::Setup => (self.setup.apply(editor), "Applied the song setup."),
        };
        self.message = if changed { message } else { "" }.into();
        self.update_title(ctx);
        // Everything else was already drawn in this frame.
        ctx.request_repaint();
    }

    /// Closes a window, asking first if it would lose changes.
    fn popups(&self) -> impl Iterator<Item = Popup> {
        let all = [
            (Popup::Settings, self.settings_open),
            (Popup::Timing, self.timing.open),
            (Popup::Setup, self.setup.open),
            (Popup::Transform, self.transform.is_some()),
            (Popup::Generate, self.generate.is_some()),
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
            Some(Popup::Settings) => self.settings_open = false,
            Some(Popup::Timing) => self.close_window(Staged::Timing),
            Some(Popup::Setup) => self.close_window(Staged::Setup),
            Some(Popup::Transform) => self.transform = None,
            Some(Popup::Generate) => self.generate = None,
            None => {}
        }
        // The windows were already drawn in this frame.
        ctx.request_repaint();
    }

    fn close_window(&mut self, window: Staged) {
        let staged = match window {
            Staged::Timing => self.timing.is_staged(),
            Staged::Setup => self.setup.is_staged(),
        };
        if staged {
            self.dialog = Dialog::Staged(window, None);
        } else {
            self.discard(window);
        }
    }

    fn discard(&mut self, window: Staged) {
        match window {
            Staged::Timing => self.timing.close(),
            Staged::Setup => self.setup.close(),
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
        let modal = egui::Modal::new(egui::Id::unique("dialog"));
        let response = match &mut self.dialog {
            Dialog::None => return,
            Dialog::Open(dialog) => modal.show(ctx, |ui| {
                if let Some(path) = dialog.show(ui) {
                    let ctx = ctx.clone();
                    result = Some(match dialog.kind {
                        open_dialog::Kind::Beatmap => {
                            Box::new(move |app| app.request(Next::Open(path), &ctx))
                        }
                        open_dialog::Kind::Song => Box::new(move |app| app.ask_for_names(&path)),
                        open_dialog::Kind::Image => Box::new(move |app| app.set_background(&path)),
                    });
                }
            }),
            Dialog::NewMap(dialog) => modal.show(ctx, |ui| match (dialog.show(ui), &dialog.songs) {
                (Some(new_map_dialog::Request::Create), Some(songs)) => {
                    let next = Next::CreateMap(Box::new(dialog.map.clone()), songs.clone());
                    let ctx = ctx.clone();
                    result = Some(Box::new(move |app| app.request(next, &ctx)));
                }
                (Some(_), _) => result = Some(Box::new(|app| app.dialog = Dialog::None)),
                (None, _) => {}
            }),
            Dialog::NewDifficulty { name, copy_objects } => modal.show(ctx, |ui| {
                ui.heading("New difficulty");
                let field = ui.add(egui::TextEdit::singleline(name).hint_text("Name").desired_width(280.0));
                let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !field.has_focus() && !entered && ui.memory(|m| m.focused().is_none()) {
                    field.request_focus();
                }
                ui.radio_value(copy_objects, false, "Blank, with the timing and song setup of this one");
                ui.radio_value(copy_objects, true, "Copy of this one, with all objects");
                let trimmed = name.trim();
                let same = |s: &Sibling| s.name.trim().to_lowercase() == trimmed.to_lowercase();
                let taken = self.siblings.iter().any(same);
                let usable = !trimmed.is_empty() && !taken;
                ui.horizontal(|ui| {
                    if ui.add_enabled(usable, egui::Button::new("Create")).clicked() || (entered && usable) {
                        let next = Next::Create { name: trimmed.into(), copy_objects: *copy_objects };
                        let ctx = ctx.clone();
                        result = Some(Box::new(move |app| app.request(next, &ctx)));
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
                ui.horizontal(|ui| {
                    let (save, discard) = (next.clone(), next.clone());
                    let ctx = ctx.clone();
                    if ui.button("Save").clicked() {
                        result = Some(Box::new(move |app| app.save(false, Some(save), &ctx)));
                    } else if ui.button("Discard changes").clicked() {
                        result = Some(Box::new(move |app| app.proceed(discard, &ctx)));
                    } else if ui.button("Cancel").clicked() {
                        result = Some(Box::new(|app| app.dialog = Dialog::None));
                    }
                });
            }),
            Dialog::Recover(found) => modal.show(ctx, |ui| {
                ui.heading("Restore unsaved changes?");
                let age = found.written.elapsed().map_or(0, |t| t.as_secs() / 60);
                let ago = match age {
                    0 => "less than a minute ago".into(),
                    1..120 => format!("{age} min ago"),
                    120..2880 => format!("{} hours ago", age / 60),
                    _ => format!("{} days ago", age / 1440),
                };
                ui.label(format!(
                    "The editor stopped before this difficulty was saved. The last changes are from {ago}."
                ));
                ui.horizontal(|ui| {
                    let found = found.clone();
                    if ui.button("Restore").clicked() {
                        result = Some(Box::new(move |app| {
                            app.dialog = Dialog::None;
                            app.recover(&found);
                        }));
                    } else if ui.button("Discard changes").clicked() {
                        result = Some(Box::new(move |app| {
                            app.dialog = Dialog::None;
                            app.message = found.discard().err().unwrap_or_default();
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
                ui.label(format!(
                    "The {name} window has changes that were not applied. Closing it removes them."
                ));
                ui.horizontal(|ui| {
                    let next = next.clone();
                    let ctx = ctx.clone();
                    if ui.button("Apply changes").clicked() {
                        result = Some(Box::new(move |app| {
                            app.apply_staged(window, &ctx);
                            app.finish_staged(window, next, &ctx);
                        }));
                    } else if ui.button("Discard changes").clicked() {
                        result = Some(Box::new(move |app| app.finish_staged(window, next, &ctx)));
                    } else if ui.button("Cancel").clicked() {
                        result = Some(Box::new(|app| app.dialog = Dialog::None));
                    }
                });
            }),
            Dialog::Overwrite(next) => modal.show(ctx, |ui| {
                ui.heading("Overwrite the file on disk?");
                ui.label("Another program changed this difficulty since you opened it.");
                ui.horizontal(|ui| {
                    let next = next.clone();
                    let ctx = ctx.clone();
                    if ui.button("Overwrite").clicked() {
                        result = Some(Box::new(move |app| app.save(true, next, &ctx)));
                    } else if ui.button("Cancel").clicked() {
                        result = Some(Box::new(|app| app.dialog = Dialog::None));
                    }
                });
            }),
        };
        if let Some(apply) = result {
            apply(self);
        } else if response.should_close() {
            self.dialog = Dialog::None;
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
    }
}

impl App {
    fn window(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && (self.staged().is_some() || self.editor.as_ref().is_some_and(Editor::is_dirty))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request(Next::Quit, &ctx);
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            if is_song(&path) {
                self.ask_for_names(&path);
            } else if is_image(&path) {
                self.set_background(&path);
            } else {
                self.request(Next::Open(path), &ctx);
            }
        }
        if ctx.input(|i| i.pointer.primary_pressed()) {
            self.pressed_edges = None;
            self.pressed_range = None;
        }
        self.follow_song(&ctx);
        self.follow_export();
        let actions = self.keys.actions(&ctx);
        if matches!(self.dialog, Dialog::None) {
            // Keys typed into a field are not shortcuts.
            let typing = ctx.egui_wants_keyboard_input();
            for action in actions.into_iter().filter(|_| !typing) {
                self.run(action, &ctx);
            }
            self.handle_wheel(&ctx);
        }
        self.follow_background();
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        egui::Panel::top("timeline").show(ui, |ui| self.top(ui));
        egui::Panel::bottom("seek").show(ui, |ui| self.bottom(ui));
        egui::Panel::left("tools").resizable(false).exact_size(96.0).show(ui, |ui| self.tools(ui));
        egui::Panel::right("toggles").resizable(false).exact_size(120.0).show(ui, |ui| self.toggles(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.playfield(ui));
        self.finish_click(&ctx);
        self.show_settings(&ctx);
        self.show_timing(&ctx);
        self.show_setup(&ctx);
        self.show_transform(&ctx);
        self.show_generate(&ctx);
        if std::mem::take(&mut self.closes_popup) {
            self.close_front_popup(&ctx);
        }
        self.show_dialog(&ctx);
        self.follow_editor();
        if let Some(editor) = self.editor.as_ref().filter(|_| !self.quitting)
            && let Err(e) = self.recovery.follow(editor, &ctx)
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

fn wide_button(ui: &mut egui::Ui, on: bool, name: impl Into<egui::WidgetText>, key: &str) -> bool {
    let button = egui::Button::selectable(on, name.into()).shortcut_text(key).min_size(egui::vec2(0.0, 30.0));
    ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| ui.add(button)).inner.clicked()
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
        None => (editor.snap_position(at, to_grid), false),
    }
}

/// Handles clicks of a placement tool. As in stable, the right button toggles new
/// combo, or finishes the slider or spinner being placed.
fn place(
    editor: &mut Editor,
    tool: Tool,
    draft: &mut Draft,
    new_combo: &mut bool,
    left: Option<Point>,
    right: Option<Point>,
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
            if editor.place_slider(*head, points, *time, *new_combo) {
                *new_combo = false;
                message.clear();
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
                *new_combo = false;
                *draft = Draft::None;
            } else {
                *message = "Go to a later time to end the spinner.".into();
            }
        }
        (_, Draft::None, None, Some(_)) => *new_combo = !*new_combo,
        _ => {}
    }
}

/// Preview of what a click at `at` would place.
fn ghost(editor: &Editor, tool: Tool, draft: &Draft, at: Point) -> Option<Ghost> {
    match draft {
        Draft::Slider { head, points, time } => {
            let mut points = points.clone();
            if points.last() != Some(&at) {
                points.push(at);
            }
            let version = editor.map().version;
            let path = match editor.draft_slider(*head, &points, *time) {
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

/// Lists the osu!standard difficulties next to `path`.
fn siblings(path: &Path) -> Vec<Sibling> {
    let files = path.parent().and_then(|dir| std::fs::read_dir(dir).ok()).into_iter().flatten().flatten();
    let mut found: Vec<Sibling> = files
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "osu"))
        .filter_map(|path| {
            let map = osu_core::beatmap::Beatmap::parse(&std::fs::read(&path).ok()?).ok()?;
            let name = map.get("Metadata", "Version").unwrap_or("(no name)").to_string();
            (map.mode() == 0).then_some(Sibling { name, path })
        })
        .collect();
    found.sort_by_key(|s| s.name.to_lowercase());
    found
}

#[cfg(test)]
mod tests;
