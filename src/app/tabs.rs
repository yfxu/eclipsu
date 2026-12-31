//! The open tabs: opening, switching, closing and remembering them.

use super::*;
use crate::recovery::Recovery;
use crate::session::Entry;
use crate::ui::explorer::{read_head, without_number};
use crate::ui::file_view::is_map;
use crate::ui::text_view::TextView;
use osu_core::beatmap::Beatmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabId(u64);

/// What the user asked for in the tab bar or with a shortcut.
#[derive(Clone, Debug, PartialEq)]
pub enum TabRequest {
    Activate(TabId),
    Close(TabId),
    /// Makes a preview tab permanent.
    Keep(TabId),
    /// Moves a tab to this place in the row.
    Move(TabId, usize),
    /// Opens a map in the editor, or with `true` as text.
    Open(PathBuf, bool),
    ShowFolder(PathBuf),
}

/// Everything that belongs to one open map.
pub struct MapTab {
    pub editor: Option<Editor>,
    pub tool: Tool,
    pub draft: Draft,
    pub drag: Drag,
    /// What the current drag would change, for the drags that say so.
    pub preview: Option<Previews>,
    /// Set if the end of a slider is dragged so that its velocity changes and not its shape.
    pub stretched: Option<Stretched>,
    /// The undo step of the key that is held. What its repeats change becomes a part of it.
    pub held_step: Option<u64>,
    /// Control points pressed in a row, to tell a double click on one from a double
    /// click that first selected the slider.
    pub anchor_presses: u32,
    /// A slider under the mouse, which shows its control points.
    pub hovered: Option<ObjectId>,
    /// What to select if the button is released in the same place, for a press on the
    /// slider that was already selected: some edges or the whole slider.
    pub pressed_edges: Option<(Pos2, Option<Edges>)>,
    /// An object that was pressed with `Shift`. A click selects up to it, and a drag moves it.
    pub pressed_range: Option<(Pos2, ObjectId)>,
    /// A control point that was pressed in a selection of several objects, and its slider. A drag
    /// selects only the slider and moves the point.
    pub pressed_point: Option<(Vec2, ObjectId)>,
    /// Where such a range starts: the object that was last clicked.
    pub range_start: Option<ObjectId>,
    /// Whether the next placed object starts a combo.
    pub new_combo: bool,
    /// Whether distance snap leads out of the playfield at the cursor.
    pub snaps_outside: bool,
    /// Start and end of the slider that is being placed, for the timeline.
    pub draft_times: Option<(f64, f64)>,
    pub timing: TimingWindow,
    pub timing_panel: TimingPanel,
    pub setup: SetupWindow,
    pub transform: Option<TransformWindow>,
    pub generate: Option<GenerateWindow>,
    pub tumours: Option<TumourWindow>,
    /// What was drawn over the playfield. It is not saved.
    pub pens: Pens,
    /// The map's background image, even if it is hidden, and its name in the map.
    pub background_file: Option<PathBuf>,
    pub background_name: Option<String>,
    pub recovery: Recovery,
    /// Whether the user chose to lose the changes while quitting.
    abandoned: bool,
}

impl Default for MapTab {
    fn default() -> Self {
        Self {
            editor: None,
            tool: Tool::Select,
            draft: Draft::None,
            drag: Drag::None,
            preview: None,
            stretched: None,
            held_step: None,
            anchor_presses: 0,
            hovered: None,
            pressed_edges: None,
            pressed_range: None,
            pressed_point: None,
            range_start: None,
            new_combo: false,
            snaps_outside: false,
            draft_times: None,
            timing: TimingWindow::default(),
            timing_panel: TimingPanel::default(),
            setup: SetupWindow::default(),
            transform: None,
            generate: None,
            tumours: None,
            pens: Pens::default(),
            background_file: None,
            background_name: None,
            recovery: Recovery::default(),
            abandoned: false,
        }
    }
}

impl MapTab {
    /// The first window with changes that were not applied.
    pub fn staged(&self) -> Option<Staged> {
        if self.timing.is_staged() {
            Some(Staged::Timing)
        } else {
            self.setup.is_staged().then_some(Staged::Setup)
        }
    }

    fn is_dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(Editor::is_dirty)
    }

    /// Whether closing it would lose something that the user did not give up yet.
    fn has_changes(&self) -> bool {
        !self.abandoned && (self.staged().is_some() || self.is_dirty())
    }

    /// Ends what the mouse was doing.
    fn release(&mut self) {
        self.drag = Drag::None;
        (self.preview, self.stretched) = (None, None);
        self.pressed_edges = None;
        self.pressed_range = None;
        self.pressed_point = None;
    }
}

enum Content {
    /// Restored from the last session and not read yet. Holds the position in the song.
    Unread(f64),
    /// While the tab is active, its map is in `App::tab` and this one is empty.
    Map(Box<MapTab>),
    File(Box<FileView>),
}

pub struct Tab {
    pub id: TabId,
    pub path: PathBuf,
    /// Whether the next file opened from the explorer replaces it.
    pub preview: bool,
    /// Whether a map is shown as text.
    as_text: bool,
    /// Name of the difficulty or file.
    pub name: String,
    /// Title of the song.
    pub song: String,
    content: Content,
}

impl Tab {
    fn text(&self) -> Option<&TextView> {
        if let Content::File(file) = &self.content { file.text() } else { None }
    }

    fn text_mut(&mut self) -> Option<&mut TextView> {
        if let Content::File(file) = &mut self.content { file.text_mut() } else { None }
    }
}

#[derive(Default)]
pub struct Tabs {
    pub(super) list: Vec<Tab>,
    /// Index of the tab that is shown. Meaningless without tabs.
    active: usize,
    last_id: u64,
    /// The tab that is dragged, and how far from its left side it was grabbed.
    dragged: Option<(TabId, f32)>,
}

impl Tabs {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn active(&self) -> Option<&Tab> {
        self.list.get(self.active)
    }

    /// The file that is shown if the active tab is no map.
    pub fn active_file(&mut self) -> Option<&mut FileView> {
        match &mut self.list.get_mut(self.active)?.content {
            Content::File(file) => Some(file),
            _ => None,
        }
    }

    /// The text that is shown, if the active tab has one.
    pub fn active_text(&self) -> Option<&TextView> {
        self.list.get(self.active)?.text()
    }

    /// Lets the texts of a map follow its file.
    pub fn rename_text(&mut self, old: &Path, new: &Path) {
        for tab in self.list.iter_mut().filter(|t| t.as_text && t.path == old) {
            tab.path = new.into();
            if let Some(text) = tab.text_mut() {
                text.set_path(new);
            }
        }
    }

    fn index(&self, id: TabId) -> Option<usize> {
        self.list.iter().position(|t| t.id == id)
    }

    fn find(&self, path: &Path, as_text: bool) -> Option<usize> {
        self.list.iter().position(|t| t.as_text == as_text && same_file(&t.path, path))
    }

    /// The tab this many places to the right, going around at the ends.
    pub fn beside(&self, by: i32) -> Option<TabId> {
        let count = self.list.len() as i32;
        let to = (self.active as i32 + by).rem_euclid(count.max(1));
        self.list.get(to as usize).filter(|_| count > 1).map(|t| t.id)
    }

    /// Marks the active one with a star.
    #[cfg(test)]
    pub fn names(&self) -> Vec<String> {
        let star = |i| if i == self.active { "*" } else { "" };
        self.list.iter().enumerate().map(|(i, t)| format!("{}{}", star(i), t.name)).collect()
    }

    #[cfg(test)]
    pub fn unread(&self) -> usize {
        self.list.iter().filter(|t| matches!(t.content, Content::Unread(_))).count()
    }

    /// Moves a tab to another place. The same one stays active.
    fn move_to(&mut self, id: TabId, to: usize) {
        let Some(from) = self.index(id) else { return };
        let active = self.active().map(|t| t.id);
        let tab = self.list.remove(from);
        self.list.insert(to.min(self.list.len()), tab);
        self.active = active.and_then(|id| self.index(id)).unwrap_or(self.active);
    }

    fn new_id(&mut self) -> TabId {
        self.last_id += 1;
        TabId(self.last_id)
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn open_view(path: &Path, as_text: bool) -> Result<FileView, String> {
    if as_text { TextView::open(path).map(FileView::Text) } else { FileView::open(path) }
}

/// What the tab of a file that is no map says.
fn file_labels(path: &Path, as_text: bool) -> (String, String) {
    let name = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
    if as_text {
        let head = read_head(path);
        return (format!("{} (text)", head.version), head.title);
    }
    let folder = name(path.parent().and_then(Path::file_name));
    (name(path.file_name()), without_number(&folder).into())
}

fn labels(map: &Beatmap) -> (String, String) {
    let get = |key| map.get("Metadata", key).unwrap_or("").to_string();
    (Some(get("Version")).filter(|v| !v.is_empty()).unwrap_or_else(|| "(no name)".into()), get("Title"))
}

impl App {
    // --- Opening ---

    /// Shows a file in its tab, or in a new one. Unless `keep` is set, that is the preview
    /// tab, which the next file replaces.
    pub(super) fn open_file(&mut self, path: &Path, keep: bool, ctx: &egui::Context) {
        self.open(path, keep, false, ctx);
    }

    /// The same, or shows a map as text.
    pub(super) fn open(&mut self, path: &Path, keep: bool, as_text: bool, ctx: &egui::Context) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        // Those of other game modes cannot be edited.
        let other_mode = !as_text && is_map(&path) && read_head(&path).mode != 0;
        let as_text = is_map(&path) && (as_text || other_mode);
        if let Some(i) = self.tabs.find(&path, as_text) {
            self.tabs.list[i].preview &= !keep;
            self.activate(i, ctx);
        } else if is_map(&path) && !as_text {
            match Editor::open(&path) {
                Ok(editor) => self.show_map(editor, &path, keep, ctx),
                Err(e) => self.message = e,
            }
        } else {
            match open_view(&path, as_text) {
                Ok(view) => {
                    let (name, song) = file_labels(&path, as_text);
                    self.add_tab(&path, keep, name, song, Content::File(Box::new(view)), ctx);
                    if let Some(tab) = self.tabs.list.get_mut(self.tabs.active) {
                        tab.as_text = as_text;
                    }
                    self.save_session();
                }
                Err(e) => self.message = e,
            }
        }
        if other_mode {
            self.message = "Maps of other game modes cannot be edited. This is the text.".into();
        }
    }

    /// Shows a map that was read, in a new tab.
    pub(super) fn show_map(&mut self, mut editor: Editor, path: &Path, keep: bool, ctx: &egui::Context) {
        // Keep the position when going to another difficulty of the same map.
        let current = self.tab.editor.as_ref().filter(|old| old.path().parent() == path.parent());
        let time = current.map(|old| old.time);
        let unread = editor.map().unparsed_entries;
        if let Some(time) = time {
            editor.time = time;
        }
        let (name, song) = labels(editor.map());
        let recovery = Recovery::new(self.recovery_folder.clone());
        let content = Content::Map(Box::new(MapTab { editor: Some(editor), recovery, ..MapTab::default() }));
        self.add_tab(path, keep, name, song, content, ctx);
        if unread > 0 {
            let text = format!("{unread} lines were not understood. They are kept when saving.");
            self.message = format!("{text} {}", self.message).trim().into();
        }
        self.offer_recovery();
    }

    fn add_tab(
        &mut self,
        path: &Path,
        keep: bool,
        name: String,
        song: String,
        content: Content,
        ctx: &egui::Context,
    ) {
        self.hide_active();
        let (id, path) = (self.tabs.new_id(), path.to_path_buf());
        let tab = Tab { id, path, preview: !keep, as_text: false, name, song, content };
        let replaced = if keep { None } else { self.tabs.list.iter().position(|t| t.preview) };
        self.tabs.active = match replaced {
            Some(i) => {
                // Preview tabs never have changes. See `keep_edited`.
                let old = std::mem::replace(&mut self.tabs.list[i], tab);
                if let Some(text) = old.text() {
                    text.forget(ctx);
                }
                i
            }
            None => {
                let at = (self.tabs.active + 1).min(self.tabs.list.len());
                self.tabs.list.insert(at, tab);
                at
            }
        };
        self.show_active(ctx);
    }

    /// Asks whether to restore changes to the active map that were left behind.
    fn offer_recovery(&mut self) {
        let Some(editor) = &self.tab.editor else { return };
        if let Some(found) = self.tab.recovery.find(editor.path()) {
            self.dialog = Dialog::Recover(Box::new(found));
        }
    }

    /// Continues with changes that were left behind.
    pub(super) fn recover(&mut self, found: &Found, ctx: &egui::Context) {
        let Some(old) = &self.tab.editor else { return };
        let (path, time) = (old.path().to_path_buf(), old.time);
        match found.open(&path) {
            Ok(mut editor) => {
                let kept = self.tab.recovery.adopt(found, &editor);
                editor.time = time;
                let recovery = std::mem::take(&mut self.tab.recovery);
                self.tab = MapTab { editor: Some(editor), recovery, ..MapTab::default() };
                self.show_active_map();
                self.update_title(ctx);
                self.message = kept.err().unwrap_or("Restored. Save to keep the changes.".into());
            }
            Err(e) => self.message = e,
        }
        self.offer_next(ctx);
    }

    /// After a crash, goes on with the next map that has changes.
    pub(super) fn offer_next(&mut self, ctx: &egui::Context) {
        while let Some(path) = self.left_behind.pop() {
            if let Some(i) = self.tabs.find(&path, false)
                && matches!(self.tabs.list[i].content, Content::Unread(_))
            {
                let message = std::mem::take(&mut self.message);
                self.activate(i, ctx);
                if self.message.is_empty() {
                    self.message = message;
                }
                if !matches!(self.dialog, Dialog::None) {
                    return;
                }
            }
        }
    }

    // --- Switching ---

    pub(super) fn activate(&mut self, index: usize, ctx: &egui::Context) {
        if index != self.tabs.active {
            self.hide_active();
            self.tabs.active = index;
            self.show_active(ctx);
        }
        self.save_session();
    }

    /// Puts the active map back into its tab. Its song may go on for the next tab.
    fn hide_active(&mut self) {
        self.tab.release();
        if let Some(editor) = &self.tab.editor
            && let Err(e) = self.tab.recovery.hide(editor)
        {
            self.message = e;
        }
        self.label_active();
        match self.tabs.list.get_mut(self.tabs.active).map(|t| &mut t.content) {
            Some(Content::Map(map)) => std::mem::swap(&mut **map, &mut self.tab),
            Some(Content::File(file)) => file.hide(),
            _ => {}
        }
        self.tab = MapTab::default();
    }

    /// Shows the tab that just became the active one, reading its file if necessary.
    fn show_active(&mut self, ctx: &egui::Context) {
        self.message.clear();
        // Otherwise the next tab's windows would continue with what is typed in this one's.
        ctx.memory_mut(|m| m.stop_text_input());
        if let Some(tab) = self.tabs.list.get_mut(self.tabs.active)
            && let Content::Unread(time) = tab.content
        {
            let as_file = !is_map(&tab.path) || tab.as_text;
            let opened =
                if as_file { Err(open_view(&tab.path, tab.as_text)) } else { Ok(Editor::open(&tab.path)) };
            match opened {
                Err(Ok(mut view)) => {
                    if let Some(audio) = view.audio() {
                        audio.time = time;
                    }
                    tab.content = Content::File(Box::new(view));
                    self.show_active_map();
                }
                Ok(Ok(mut editor)) => {
                    editor.time = time;
                    let recovery = Recovery::new(self.recovery_folder.clone());
                    let map = MapTab { editor: Some(editor), recovery, ..MapTab::default() };
                    tab.content = Content::Map(Box::new(map));
                    self.take_active_map();
                    self.show_active_map();
                    self.offer_recovery();
                }
                Err(Err(e)) | Ok(Err(e)) => {
                    let active = self.tabs.active;
                    self.tabs.list.remove(active);
                    self.tabs.active = active.min(self.tabs.list.len().saturating_sub(1));
                    self.show_active(ctx);
                    self.message = e;
                    return;
                }
            }
        } else {
            if let Some(text) = self.tabs.list.get_mut(self.tabs.active).and_then(Tab::text_mut) {
                text.refresh();
            }
            self.take_active_map();
            self.show_active_map();
        }
        self.label_active();
        self.update_title(ctx);
        self.save_session();
        ctx.request_repaint();
    }

    fn take_active_map(&mut self) {
        if let Some(Tab { content: Content::Map(map), .. }) = self.tabs.list.get_mut(self.tabs.active) {
            std::mem::swap(&mut **map, &mut self.tab);
        }
    }

    /// Opens the song of the map in `App::tab`, and gives it the current settings.
    fn show_active_map(&mut self) {
        let Some(mut editor) = self.tab.editor.take() else {
            (self.player, self.song, self.sounds) = (None, None, None);
            return;
        };
        self.open_song(&mut editor);
        self.settings.apply(&mut editor);
        self.tab.editor = Some(editor);
        self.choose_skin();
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
        let playing = self.player.as_ref().filter(|p| p.is_playing());
        let time = playing.map_or(editor.time, Player::position);
        editor.seek(time);
        self.heard = editor.time;
    }

    /// Updates what the active tab says. Saving can also have renamed its file.
    pub(super) fn label_active(&mut self) {
        let (Some(tab), Some(editor)) = (self.tabs.list.get_mut(self.tabs.active), &self.tab.editor) else {
            return;
        };
        let get = |key| editor.map().get("Metadata", key).unwrap_or("");
        if tab.path != editor.path() || tab.name != get("Version") || tab.song != get("Title") {
            tab.path = editor.path().into();
            (tab.name, tab.song) = labels(editor.map());
        }
    }

    /// Makes the preview tab permanent once its map is changed, so that opening another file
    /// never replaces a map with changes.
    pub(super) fn keep_edited(&mut self) {
        let text_changed = self.tabs.active_text().is_some_and(TextView::is_dirty);
        if (self.tab.is_dirty() || self.tab.staged().is_some() || text_changed)
            && let Some(tab) = self.tabs.list.get_mut(self.tabs.active)
            && tab.preview
        {
            tab.preview = false;
            self.save_session();
        }
    }

    // --- Saving text ---

    pub(super) fn save_text(&mut self, overwrite: bool, next: Option<Next>, ctx: &egui::Context) {
        let active = self.tabs.active;
        let Some(text) = self.tabs.list.get_mut(active).and_then(Tab::text_mut) else { return };
        self.dialog = Dialog::None;
        let path = text.path().to_path_buf();
        let folder = self.history_folder.as_ref().filter(|_| is_map(&path));
        // Another program may have written it.
        let before = folder.and_then(|_| std::fs::read(&path).ok());
        match text.save(overwrite) {
            Ok(false) => self.message = "This file can only be read.".into(),
            Ok(true) => {
                self.message = "Saved.".into();
                if let Some(folder) = folder
                    && let Err(e) = history::record(folder, &path, before.as_deref(), &path)
                {
                    self.message = e;
                }
                if is_map(&path) {
                    let as_text = self.tabs.list[active].as_text;
                    (self.tabs.list[active].name, self.tabs.list[active].song) = file_labels(&path, as_text);
                    if let Some(problem) = self.reload_map(&path) {
                        self.message = problem;
                    }
                }
                self.files_changed();
                self.save_session();
                if let Some(next) = next {
                    self.request(next, ctx);
                }
            }
            Err(SaveError::ChangedOnDisk) => self.dialog = Dialog::Overwrite(next),
            Err(e) => {
                self.cancel_dialog();
                self.message = format!("Not saved: {e}");
            }
        }
    }

    /// After the text of a map was saved, lets its other tab read the file again. Returns why
    /// that was not possible.
    fn reload_map(&mut self, path: &Path) -> Option<String> {
        let tab = self.tabs.find(path, false).map(|i| &mut self.tabs.list[i])?;
        let Content::Map(map) = &tab.content else { return None };
        if map.is_dirty() || map.staged().is_some() {
            return Some("Saved. The map's own tab has unsaved changes, so it does not show this.".into());
        }
        match Editor::open(path) {
            Ok(editor) => {
                let time = map.editor.as_ref().map_or(0.0, |e| e.time);
                (tab.name, tab.song) = labels(editor.map());
                tab.content = Content::Unread(time);
                None
            }
            Err(e) => Some(format!("Saved, but the map's own tab cannot show this. {e}")),
        }
    }

    // --- Closing ---

    /// Every map that was read, with its index.
    fn maps(&self) -> impl Iterator<Item = (usize, &MapTab)> {
        self.tabs.list.iter().enumerate().filter_map(|(i, tab)| match &tab.content {
            Content::Map(_) if i == self.tabs.active => Some((i, &self.tab)),
            Content::Map(map) => Some((i, &**map)),
            Content::Unread(_) | Content::File(_) => None,
        })
    }

    fn map_tab_mut(&mut self, index: usize) -> Option<&mut MapTab> {
        match &mut self.tabs.list.get_mut(index)?.content {
            Content::Map(_) if index == self.tabs.active => Some(&mut self.tab),
            Content::Map(map) => Some(map),
            Content::Unread(_) | Content::File(_) => None,
        }
    }

    pub(super) fn has_changes(&self) -> bool {
        (0..self.tabs.list.len()).any(|i| self.would_lose(i))
    }

    /// Whether closing this tab would lose something that the user did not give up yet.
    fn would_lose(&self, index: usize) -> bool {
        let text = self.tabs.list[index].text();
        text.is_some_and(|t| t.is_dirty() && !t.abandoned)
            || self.maps().any(|(i, map)| i == index && map.has_changes())
    }

    /// Runs `next`, asking first about each tab whose changes it would lose.
    pub(super) fn request(&mut self, next: Next, ctx: &egui::Context) {
        let closes = |i: usize| match next {
            Next::CloseTab(id) => self.tabs.list[i].id == id,
            Next::Quit => true,
        };
        // The one that is shown comes first.
        let changed = (0..self.tabs.list.len()).filter(|&i| closes(i) && self.would_lose(i));
        let found = changed.min_by_key(|&i| (i != self.tabs.active, i));
        let Some(i) = found else {
            self.proceed(next, ctx);
            return;
        };
        self.activate(i, ctx);
        // Nothing can be typed behind the question.
        ctx.memory_mut(|m| m.stop_text_input());
        self.dialog = match self.tab.staged() {
            Some(window) => Dialog::Staged(window, Some(next)),
            None => Dialog::Unsaved(next),
        };
    }

    /// Goes on without saving the active map.
    pub(super) fn discard_changes(&mut self, next: Next, ctx: &egui::Context) {
        self.dialog = Dialog::None;
        self.tab.abandoned = true;
        if let Some(text) = self.tabs.list.get_mut(self.tabs.active).and_then(Tab::text_mut) {
            text.abandoned = true;
        }
        self.request(next, ctx);
    }

    /// Closes a dialog without doing what it asks about.
    pub(super) fn cancel_dialog(&mut self) {
        self.dialog = Dialog::None;
        for i in 0..self.tabs.list.len() {
            if let Some(map) = self.map_tab_mut(i) {
                map.abandoned = false;
            }
            if let Some(text) = self.tabs.list[i].text_mut() {
                text.abandoned = false;
            }
        }
    }

    pub(super) fn proceed(&mut self, next: Next, ctx: &egui::Context) {
        self.dialog = Dialog::None;
        match next {
            Next::CloseTab(id) => self.close_tab(id, ctx),
            Next::Quit => {
                self.quitting = true;
                for i in 0..self.tabs.list.len() {
                    if let Some(map) = self.map_tab_mut(i) {
                        map.recovery.clear();
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn close_tab(&mut self, id: TabId, ctx: &egui::Context) {
        let Some(i) = self.tabs.index(id) else { return };
        if let Some(map) = self.map_tab_mut(i) {
            map.recovery.clear();
        }
        let was_active = i == self.tabs.active;
        if was_active {
            self.tab = MapTab::default();
        }
        if let Some(text) = self.tabs.list.remove(i).text() {
            text.forget(ctx);
        }
        if i < self.tabs.active || self.tabs.active >= self.tabs.list.len() {
            self.tabs.active = self.tabs.active.saturating_sub(1);
        }
        if was_active {
            self.show_active(ctx);
        }
        let used: Vec<_> = self.maps().filter_map(|(_, map)| map.background_file.clone()).collect();
        self.background.retain(|file| used.iter().any(|f| f == file));
        self.save_session();
    }

    /// Runs what was asked for in this frame. Everything was already drawn in it.
    pub(super) fn finish_tab_request(&mut self, ctx: &egui::Context) {
        let Some(request) = self.tab_request.take() else { return };
        if !matches!(self.dialog, Dialog::None) {
            return;
        }
        match request {
            TabRequest::Activate(id) => {
                if let Some(i) = self.tabs.index(id) {
                    self.activate(i, ctx);
                }
            }
            TabRequest::Close(id) => self.request(Next::CloseTab(id), ctx),
            TabRequest::Open(path, as_text) => self.open(&path, true, as_text, ctx),
            TabRequest::ShowFolder(path) => self.show_folder(&path),
            TabRequest::Keep(id) => {
                if let Some(i) = self.tabs.index(id) {
                    self.tabs.list[i].preview = false;
                    self.save_session();
                }
            }
            TabRequest::Move(id, to) => {
                self.tabs.move_to(id, to);
                self.save_session();
            }
        }
        ctx.request_repaint();
    }

    // --- Between sessions ---

    pub(super) fn save_session(&mut self) {
        let Some(file) = &self.session_file else { return };
        let entry = |(i, tab): (usize, &Tab)| {
            let active = i == self.tabs.active;
            let time = match &tab.content {
                Content::Map(_) if active => self.tab.editor.as_ref().map_or(0.0, |e| e.time),
                Content::Map(map) => map.editor.as_ref().map_or(0.0, |e| e.time),
                Content::Unread(time) => *time,
                Content::File(file) => file.time(),
            };
            let (path, name, song) = (tab.path.clone(), tab.name.clone(), tab.song.clone());
            Entry { path, active, preview: tab.preview, as_text: tab.as_text, time, name, song }
        };
        let entries: Vec<Entry> = self.tabs.list.iter().enumerate().map(entry).collect();
        if let Err(e) = session::save(file, &entries) {
            self.message = format!("The open tabs were not remembered: {e}");
        }
    }

    /// Opens the tabs of the last session and `path`. Only the one that is shown is read.
    pub(super) fn restore_tabs(&mut self, path: Option<&Path>, ctx: &egui::Context) {
        let mut entries = self.session_file.as_deref().map(session::load).unwrap_or_default();
        self.left_behind = self.recovery_folder.as_deref().map(recovery::changed_maps).unwrap_or_default();
        for path in &self.left_behind {
            if !entries.iter().any(|e| same_file(&e.path, path)) {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                entries.push(Entry { path: path.clone(), name, ..Entry::default() });
            }
        }
        for e in entries {
            let id = self.tabs.new_id();
            if e.active {
                self.tabs.active = self.tabs.list.len();
            }
            let content = Content::Unread(e.time);
            let (path, preview, as_text, name, song) = (e.path, e.preview, e.as_text, e.name, e.song);
            self.tabs.list.push(Tab { id, path, preview, as_text, name, song, content });
        }
        match path {
            Some(path) => {
                self.open_file(path, true, ctx);
                // It cannot be opened, so show what was there before.
                if self.tab.editor.is_none() && self.tabs.active_file().is_none() {
                    let message = std::mem::take(&mut self.message);
                    self.show_active(ctx);
                    self.message = message;
                }
            }
            None => self.show_active(ctx),
        }
        // Offered one after the other. The tab that is shown is the first.
        if matches!(self.dialog, Dialog::None) {
            self.offer_next(ctx);
        }
    }

    // --- Tab bar ---

    /// The title and difficulty of the active map, for questions about it.
    pub(super) fn map_name(&self) -> String {
        self.tabs.active().map_or(String::new(), |t| {
            if is_map(&t.path) { format!("{} [{}]", t.song, t.name) } else { t.name.clone() }
        })
    }

    pub(super) fn tab_bar(&mut self, ui: &mut egui::Ui) {
        self.keep_edited();
        self.label_active();
        let dirty: Vec<bool> = {
            let mut dirty = vec![false; self.tabs.list.len()];
            self.maps().for_each(|(i, map)| dirty[i] = map.is_dirty() || map.staged().is_some());
            for (dirty, tab) in dirty.iter_mut().zip(&self.tabs.list) {
                *dirty |= tab.text().is_some_and(TextView::is_dirty);
            }
            dirty
        };
        let mut request = None;
        let (active, height) = (self.tabs.active, ui.available_height());
        // Everything at its own width if there is room, or else narrower ones.
        let natural: Vec<f32> = self.tabs.list.iter().map(|t| tab_width(ui, t)).collect();
        let total: f32 = natural.iter().sum();
        let shrink = (ui.available_width() / total.max(1.0)).min(1.0);
        let area = egui::ScrollArea::horizontal()
            .id_salt("tabs")
            .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden);
        area.show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // There is no horizontal wheel on most mice.
            let wheel = ui.input(|i| i.smooth_scroll_delta().y);
            if wheel != 0.0 && ui.ui_contains_pointer() {
                ui.scroll_with_delta(egui::vec2(wheel, 0.0));
            }
            let widths: Vec<f32> = natural.iter().map(|&w| (w * shrink).max(MIN_TAB_WIDTH.min(w))).collect();
            let size = egui::vec2(widths.iter().sum(), height);
            let (row, _) = ui.allocate_exact_size(size, Sense::hover());
            let pointer = ui.input(|i| i.pointer.latest_pos()).map(|p| p.x);
            let dragged = self.tabs.dragged.and_then(|(id, grabbed)| {
                let (i, x) = (self.tabs.index(id)?, pointer?);
                Some((i, (x - grabbed).min(row.right() - widths[i]).max(row.left())))
            });
            let (lefts, place) = place_tabs(&widths, row.left(), dragged);
            // The dragged one is drawn over the others.
            let mut order: Vec<usize> = (0..widths.len()).collect();
            order.sort_by_key(|&i| dragged.is_some_and(|(d, _)| d == i));
            for i in order {
                let tab = &self.tabs.list[i];
                let rect =
                    Rect::from_min_size(egui::pos2(lefts[i], row.top()), egui::vec2(widths[i], height));
                let is_dragged = dragged.is_some_and(|(d, _)| d == i);
                let (response, shown) = show_tab(ui, tab, i == active, dirty[i], is_dragged, rect);
                request = shown.or(request.take());
                if response.drag_started_by(egui::PointerButton::Primary) {
                    let from = ui.input(|i| i.pointer.press_origin()).map_or(rect.left(), |p| p.x);
                    self.tabs.dragged = Some((tab.id, from - rect.left()));
                    ui.ctx().request_repaint();
                } else if is_dragged && !response.dragged() {
                    self.tabs.dragged = None;
                    // `Esc` ends it too, but without a release.
                    if place != i && response.drag_stopped_by(egui::PointerButton::Primary) {
                        request = Some(TabRequest::Move(tab.id, place));
                    }
                    ui.ctx().request_repaint();
                }
            }
            // Beside the ends of the row, the rest of it comes into view.
            if let (Some(_), Some(x)) = (dragged, pointer) {
                let (clip, step) = (ui.clip_rect(), ui.input(|i| i.stable_dt.min(0.1)) * SCROLL_SPEED);
                let by = if x < clip.left() + SCROLL_EDGE && row.left() < clip.left() {
                    step
                } else if x > clip.right() - SCROLL_EDGE && row.right() > clip.right() {
                    -step
                } else {
                    0.0
                };
                if by != 0.0 {
                    let animation = egui::style::ScrollAnimation::none();
                    ui.scroll_with_delta_animation(egui::vec2(by, 0.0), animation);
                    ui.ctx().request_repaint();
                }
            }
        });
        if request.is_some() {
            self.tab_request = request;
        }
    }
}

/// The left side of each tab in a row that starts at `left`, and the place in the row that the
/// dragged one would get. That one has its left side at the given position, and the others make room.
fn place_tabs(widths: &[f32], left: f32, dragged: Option<(usize, f32)>) -> (Vec<f32>, usize) {
    let mut lefts = vec![0.0; widths.len()];
    let (mut x, mut place) = (left, 0);
    for (i, &width) in widths.iter().enumerate() {
        match dragged {
            Some((d, at)) if d == i => lefts[i] = at,
            // Another tab gives way when half of it is covered.
            Some((d, at)) => {
                let is_before = x + width / 2.0 <= at;
                place += usize::from(is_before);
                lefts[i] = if is_before { x } else { x + widths[d] };
                x += width;
            }
            None => {
                lefts[i] = x;
                x += width;
            }
        }
    }
    (lefts, place)
}

/// How close to the ends of the row a dragged tab scrolls it, and by how much in a second.
const SCROLL_EDGE: f32 = 24.0;
const SCROLL_SPEED: f32 = 600.0;
const MIN_TAB_WIDTH: f32 = 84.0;
const TAB_PADDING: f32 = 12.0;
const TAB_GAP: f32 = 8.0;
const CLOSE_WIDTH: f32 = 16.0;
const NAME_SIZE: f32 = 13.0;
const SONG_SIZE: f32 = 11.5;

fn tab_text(tab: &Tab, song: bool, colour: Color32, width: f32) -> egui::text::LayoutJob {
    let (text, size) = if song { (&tab.song, SONG_SIZE) } else { (&tab.name, NAME_SIZE) };
    let font_id = egui::FontId::proportional(size);
    let format = egui::TextFormat { font_id, color: colour, italics: tab.preview, ..Default::default() };
    let mut job = egui::text::LayoutJob::single_section(text.clone(), format);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    job
}

fn tab_width(ui: &egui::Ui, tab: &Tab) -> f32 {
    let width = |song| ui.painter().layout_job(tab_text(tab, song, Color32::WHITE, 260.0)).size().x;
    let song = if tab.song.is_empty() { 0.0 } else { TAB_GAP + width(true) };
    (2.0 * TAB_PADDING + width(false) + song + CLOSE_WIDTH).ceil()
}

fn show_tab(
    ui: &mut egui::Ui,
    tab: &Tab,
    active: bool,
    dirty: bool,
    dragged: bool,
    rect: Rect,
) -> (egui::Response, Option<TabRequest>) {
    // Named after the tab and not its place, which changes while it is dragged.
    let response = ui.interact(rect, ui.scope_id().with(tab.id), Sense::click_and_drag());
    let response = response.on_hover_text(tab.path.to_string_lossy());
    let close_area = Rect::from_center_size(
        egui::pos2(rect.right() - TAB_PADDING + 2.0, rect.center().y),
        egui::vec2(CLOSE_WIDTH, CLOSE_WIDTH),
    );
    let close = ui.interact(close_area, response.id.with("close"), Sense::click());
    // No clip area of its own: each one is sent to the graphics chip separately.
    let painter = ui.painter().clone();
    let visuals = ui.visuals();
    if active || dragged {
        painter.rect_filled(rect, 0.0, visuals.panel_fill);
    }
    if active {
        painter.rect_filled(rect.with_max_y(rect.top() + 2.0), 0.0, visuals.selection.stroke.color);
    } else if dragged || response.hovered() || close.hovered() {
        painter.rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
    }
    painter.vline(rect.right() - 0.5, rect.y_range(), visuals.widgets.noninteractive.bg_stroke);
    if dragged {
        painter.vline(rect.left() - 0.5, rect.y_range(), visuals.widgets.noninteractive.bg_stroke);
    }
    let text = if active { visuals.strong_text_color() } else { visuals.text_color() };
    let room = close_area.left() - rect.left() - TAB_PADDING;
    let name = painter.layout_job(tab_text(tab, false, text, room));
    let left = rect.left() + TAB_PADDING;
    let at = |galley: &egui::Galley, x: f32| egui::pos2(x, rect.center().y - galley.size().y / 2.0);
    let after = left + name.size().x + TAB_GAP;
    painter.galley(at(&name, left), name, text);
    let room = close_area.left() - after;
    if room > 14.0 && !tab.song.is_empty() {
        let song = painter.layout_job(tab_text(tab, true, visuals.weak_text_color(), room));
        painter.galley(at(&song, after), song, text);
    }
    let centre = close_area.center();
    if dirty && !close.hovered() {
        painter.circle_filled(centre, 4.5, visuals.strong_text_color());
    } else {
        let shown = if close.hovered() { visuals.strong_text_color() } else { visuals.weak_text_color() };
        let stroke = Stroke::new(1.2, shown);
        for y in [-3.0, 3.0] {
            painter.line_segment([centre + egui::vec2(-3.0, -y), centre + egui::vec2(3.0, y)], stroke);
        }
    }
    // Another tab became active, or the row got another width.
    let shown = (tab.id, ui.clip_rect().width().round() as i32);
    if active && ui.ctx().data(|d| d.get_temp(shown_id())) != Some(shown) {
        ui.ctx().data_mut(|d| d.insert_temp(shown_id(), shown));
        response.scroll_to_me(None);
    }
    let mut chosen = None;
    response.context_menu(|ui| {
        let mut item = |text: &str, hint: &str, request: TabRequest| {
            let button = ui.button(text);
            let button = if hint.is_empty() { button } else { button.on_hover_text(hint) };
            if button.clicked() {
                chosen = Some(request);
                ui.close();
            }
        };
        if is_map(&tab.path) {
            if tab.as_text {
                item("Open in the editor", "", TabRequest::Open(tab.path.clone(), false));
            } else {
                let hint = if dirty { "Shows the saved file, without the latest changes" } else { "" };
                item("Open as text", hint, TabRequest::Open(tab.path.clone(), true));
            }
        }
        item("Show in file manager", "", TabRequest::ShowFolder(tab.path.clone()));
        item("Close", "", TabRequest::Close(tab.id));
    });
    let request = if chosen.is_some() {
        chosen
    } else if close.clicked() || response.middle_clicked() {
        Some(TabRequest::Close(tab.id))
    } else if response.double_clicked() {
        Some(TabRequest::Keep(tab.id))
    } else {
        response.clicked().then_some(TabRequest::Activate(tab.id))
    };
    (response, request)
}

fn shown_id() -> egui::Id {
    egui::Id::unique("shown tab")
}

/// Names of the osu!standard difficulties next to `path`, in lower case.
pub(super) fn difficulty_names(path: &Path) -> Vec<String> {
    let files = path.parent().and_then(|dir| std::fs::read_dir(dir).ok()).into_iter().flatten().flatten();
    files
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("osu")))
        .filter_map(|path| Beatmap::parse(&std::fs::read(&path).ok()?).ok())
        .filter(|map| map.mode() == 0)
        .map(|map| map.get("Metadata", "Version").unwrap_or("").trim().to_lowercase())
        .collect()
}
