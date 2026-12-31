//! Which keys do what. The user can change this in the settings.

use crate::input::{Action, FAST, Tool, quarter_turn};
use crate::ui::{generate_window, transform_window};
use egui::{Key, Modifiers};
use osu_core::editor::{Addition, GRID_SIZES, Mod, Part, SampleSet, Transform};
use std::sync::LazyLock;

/// What the key is called.
const CTRL: &str = if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" };

/// A key with the modifiers that are held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
}

impl Shortcut {
    pub fn new(modifiers: Modifiers, key: Key) -> Self {
        // The Command key of a Mac does what Ctrl does elsewhere. Both work there.
        let ctrl = modifiers.ctrl || modifiers.command;
        Self { ctrl, shift: modifiers.shift, alt: modifiers.alt, key }
    }

    /// Reads one that `save` wrote.
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('+').map(str::trim);
        let key = Key::from_name(parts.next_back()?)?;
        let mut shortcut = Self::new(Modifiers::NONE, key);
        for part in parts {
            match part {
                "Ctrl" | "Cmd" => shortcut.ctrl = true,
                "Shift" => shortcut.shift = true,
                "Alt" => shortcut.alt = true,
                _ => return None,
            }
        }
        Some(shortcut)
    }

    fn with_key(self, ctrl: &'static str, key: &str) -> String {
        let held = [(self.ctrl, ctrl), (self.shift, "Shift+"), (self.alt, "Alt+")];
        held.into_iter().filter(|h| h.0).map(|h| h.1).collect::<String>() + key
    }

    fn save(self) -> String {
        self.with_key("Ctrl+", self.key.name())
    }

    /// As it is shown.
    pub fn text(self) -> String {
        self.with_key(
            CTRL,
            match self.key {
                Key::Comma => ",",
                Key::Period => ".",
                Key::Minus => "-",
                Key::Equals => "=",
                Key::Plus => "+",
                Key::Semicolon => ";",
                Key::Slash => "/",
                Key::Backslash => "\\",
                Key::OpenBracket => "[",
                Key::CloseBracket => "]",
                Key::Backtick => "`",
                Key::Quote => "'",
                Key::Escape => "Esc",
                key => key.name(),
            },
        )
    }

    /// Why it cannot be chosen, if so.
    pub fn problem(self) -> Option<&'static str> {
        let only_ctrl = self.ctrl && !self.shift && !self.alt;
        match self.key {
            Key::Escape => Some("Esc always closes or cancels something."),
            Key::X | Key::C | Key::V if only_ctrl => Some("Ctrl+X, Ctrl+C and Ctrl+V cannot be changed."),
            Key::Cut | Key::Copy | Key::Paste => Some("The keys for the clipboard cannot be changed."),
            _ => None,
        }
    }

    /// Whether it also works while a text is typed, for commands that do.
    pub fn works_while_typing(self) -> bool {
        self.ctrl || self.alt || self.key.name().len() > 1 && self.key.name().starts_with('F')
    }

    fn modifiers(self) -> Modifiers {
        let is_mac = cfg!(target_os = "macos");
        Modifiers {
            ctrl: self.ctrl && !is_mac,
            command: self.ctrl && is_mac,
            shift: self.shift,
            alt: self.alt,
            ..Modifiers::NONE
        }
    }

    /// Keeps the widgets from using it too.
    pub fn consume(self, ctx: &egui::Context) {
        ctx.input_mut(|i| i.consume_key(self.modifiers(), self.key));
    }
}

/// Something that keys can do.
pub struct Command {
    /// Its name in the settings file.
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub action: Action,
    /// Separated by spaces.
    defaults: &'static str,
}

/// How many shortcuts one command can have.
pub const SLOTS: usize = 2;

/// All commands, in the order in which they are shown.
pub static COMMANDS: LazyLock<Vec<Command>> = LazyLock::new(|| {
    use Action as A;
    let addition = |a| A::Addition(a);
    let normal = |set| A::SampleSet(Part::Normal, set);
    let additions = |set| A::SampleSet(Part::Additions, set);
    let grid = |i: usize| A::SetGrid(GRID_SIZES[i]);
    let groups = [
        (
            "Files",
            vec![
                ("open", "Difficulties of this mapset", A::Difficulties, "Ctrl+O"),
                ("import", "Import .osz", A::Import, "Ctrl+Shift+I"),
                ("search_songs", "Search songs", A::SearchSongs, "Ctrl+F Ctrl+K"),
                ("save", "Save", A::Save, "Ctrl+S"),
                ("new_map", "New beatmapset", A::NewMap, "Ctrl+Shift+N"),
                ("new_difficulty", "New difficulty", A::NewDifficulty, "Ctrl+N"),
                ("set_background", "Set background image", A::SetBackground, ""),
                ("export", "Export as .osz", A::Export, ""),
                ("show_folder", "Open folder", A::ShowFolder, ""),
                ("show_website", "Open beatmap page", A::ShowWebsite, ""),
                ("show_text", "Text of this difficulty", A::ShowText, ""),
            ],
        ),
        (
            "Tabs and windows",
            vec![
                ("next_tab", "Next tab", A::SwitchTab(1), "Ctrl+Tab"),
                ("previous_tab", "Previous tab", A::SwitchTab(-1), "Ctrl+Shift+Tab"),
                ("close_tab", "Close tab", A::CloseTab, "Ctrl+W Ctrl+F4"),
                ("explorer", "Explorer", A::Explorer, "Ctrl+Shift+E"),
                ("aimod", "AiMod", A::AiMod, "Ctrl+Shift+A"),
                ("history", "Version history", A::History, "Ctrl+Shift+H"),
                ("timing_lines", "Timing lines in the panel", A::TimingLines, ""),
                ("song_setup", "Song setup", A::SetupWindow, "F4"),
                ("timing", "Timing and control points", A::TimingWindow, "F6"),
                ("pens", "Draw on the playfield", A::Pens, ""),
                ("settings", "Settings", A::Settings, "Ctrl+Shift+O"),
            ],
        ),
        (
            "Edit",
            vec![
                ("undo", "Undo", A::Undo, "Ctrl+Z"),
                ("redo", "Redo", A::Redo, "Ctrl+Y"),
                ("select_all", "Select all", A::SelectAll, "Ctrl+A"),
                ("clone", "Clone", A::Clone, "Ctrl+D"),
                ("delete", "Delete", A::Delete, "Delete"),
                ("reverse", "Reverse selection", A::Reverse, "Ctrl+G"),
                ("flip_h", "Flip horizontally", A::Transform(Transform::FlipHorizontally), "Ctrl+H"),
                ("flip_v", "Flip vertically", A::Transform(Transform::FlipVertically), "Ctrl+J"),
                ("rotate_right", "Rotate 90° clockwise", quarter_turn(90.0), "Ctrl+Period"),
                ("rotate_left", "Rotate 90° anticlockwise", quarter_turn(-90.0), "Ctrl+Comma"),
                ("rotate", "Rotate by…", A::TransformBy(transform_window::Kind::Rotate), "Ctrl+Shift+R"),
                ("scale", "Scale by…", A::TransformBy(transform_window::Kind::Scale), "Ctrl+Shift+S"),
                (
                    "polygon",
                    "Create polygon circles",
                    A::Generate(generate_window::Kind::Polygon),
                    "Ctrl+Shift+D",
                ),
                (
                    "stream",
                    "Convert slider to stream",
                    A::Generate(generate_window::Kind::Stream),
                    "Ctrl+Shift+F",
                ),
                ("merge_sliders", "Merge sliders", A::MergeSliders, "Ctrl+Shift+M"),
                ("tumours", "Slider tumours", A::Tumours, ""),
                ("nudge_back", "Move one tick back", A::NudgeTime(-1), "J"),
                ("nudge_forward", "Move one tick forward", A::NudgeTime(1), "K"),
                ("nudge_left", "Move left, previous bookmark", A::NudgeOrBookmark(-1, 0), "Ctrl+Left"),
                ("nudge_right", "Move right, next bookmark", A::NudgeOrBookmark(1, 0), "Ctrl+Right"),
                ("nudge_up", "Move up, faster playback", A::NudgeOrBookmark(0, -1), "Ctrl+Up"),
                ("nudge_down", "Move down, slower playback", A::NudgeOrBookmark(0, 1), "Ctrl+Down"),
            ],
        ),
        (
            "Tools and hitsounds",
            vec![
                ("tool_select", "Select", A::Tool(Tool::Select), "1"),
                ("tool_circle", "Circle", A::Tool(Tool::Circle), "2"),
                ("tool_slider", "Slider", A::Tool(Tool::Slider), "3"),
                ("tool_spinner", "Spinner", A::Tool(Tool::Spinner), "4"),
                ("new_combo", "New combo", A::NewCombo, "Q"),
                ("combo_colour", "Next combo colour", A::NextComboColour, "Alt+Q"),
                ("whistle", "Whistle", addition(Addition::Whistle), "W"),
                ("finish", "Finish", addition(Addition::Finish), "E"),
                ("clap", "Clap", addition(Addition::Clap), "R"),
                ("set_auto", "Sample set: automatic", normal(None), "Shift+Q"),
                ("set_normal", "Sample set: normal", normal(Some(SampleSet::Normal)), "Shift+W"),
                ("set_soft", "Sample set: soft", normal(Some(SampleSet::Soft)), "Shift+E"),
                ("set_drum", "Sample set: drum", normal(Some(SampleSet::Drum)), "Shift+R"),
                ("additions_auto", "Additions: automatic", additions(None), "Ctrl+Q"),
                ("additions_normal", "Additions: normal", additions(Some(SampleSet::Normal)), "Ctrl+Shift+W"),
                ("additions_soft", "Additions: soft", additions(Some(SampleSet::Soft)), "Ctrl+E"),
                ("additions_drum", "Additions: drum", additions(Some(SampleSet::Drum)), "Ctrl+R"),
            ],
        ),
        (
            "Snapping",
            vec![
                ("grid_snap", "Grid snap", A::GridSnap, "T"),
                ("distance_snap", "Distance snap", A::DistanceSnap, "Y"),
                ("lock_notes", "Lock notes", A::LockNotes, "L"),
                ("cycle_grid", "Next grid size", A::CycleGrid, "G"),
                ("grid_1", "Grid size 4", grid(0), "Ctrl+1"),
                ("grid_2", "Grid size 8", grid(1), "Ctrl+2"),
                ("grid_3", "Grid size 16", grid(2), "Ctrl+3"),
                ("grid_4", "Grid size 32", grid(3), "Ctrl+4"),
                ("divisor_1", "Beat snap 1/1", A::SetDivisor(1), "Shift+1"),
                ("divisor_2", "Beat snap 1/2", A::SetDivisor(2), "Shift+2"),
                ("divisor_3", "Beat snap 1/3", A::SetDivisor(3), "Shift+3"),
                ("divisor_4", "Beat snap 1/4", A::SetDivisor(4), "Shift+4"),
                ("divisor_5", "Beat snap 1/5", A::SetDivisor(5), "Shift+5"),
                ("divisor_6", "Beat snap 1/6", A::SetDivisor(6), "Shift+6"),
                ("divisor_7", "Beat snap 1/7", A::SetDivisor(7), "Shift+7"),
                ("divisor_8", "Beat snap 1/8", A::SetDivisor(8), "Shift+8"),
                ("divisor_9", "Beat snap 1/9", A::SetDivisor(9), "Shift+9"),
            ],
        ),
        (
            "Timing",
            vec![
                ("add_red", "Add red line", A::AddTimingPoint(true), "Ctrl+P"),
                ("add_green", "Add green line", A::AddTimingPoint(false), "Ctrl+Shift+P"),
                // Shift makes a plus of the equals sign on many keyboards, and others have a key for it.
                ("velocity_up", "Slider velocity +0.01x", A::ChangeVelocity(1), "Ctrl+Equals Ctrl+Plus"),
                ("velocity_down", "Slider velocity -0.01x", A::ChangeVelocity(-1), "Ctrl+Minus"),
                (
                    "velocity_up_fast",
                    "Slider velocity +0.1x",
                    A::ChangeVelocity(10),
                    "Ctrl+Shift+Equals Ctrl+Shift+Plus",
                ),
                ("velocity_down_fast", "Slider velocity -0.1x", A::ChangeVelocity(-10), "Ctrl+Shift+Minus"),
                ("delete_line", "Delete current line", A::DeleteTimingPoint, "Ctrl+I"),
                ("add_bookmark", "Add bookmark", A::AddBookmark, "Ctrl+B"),
                ("remove_bookmark", "Remove nearest bookmark", A::RemoveBookmark, "Ctrl+Shift+B"),
                ("preview_point", "Set preview point", A::SetPreviewPoint, ""),
                ("add_break", "Insert break", A::AddBreak, ""),
                ("remove_break", "Remove break", A::RemoveBreak, ""),
                ("reset_breaks", "Reset breaks", A::ResetBreaks, ""),
            ],
        ),
        (
            "Playback",
            vec![
                ("play", "Play or pause", A::TogglePlay, "Space C"),
                ("play_from_start", "Play from the start", A::PlayFromStart, "X"),
                ("jump_to_start", "First object, start of the song", A::JumpToStart, "Z"),
                ("jump_to_end", "Last object, end of the song", A::JumpToEnd, "V"),
                ("tick_back", "One tick back", A::SeekTicks(-1), "Left"),
                ("tick_forward", "One tick forward", A::SeekTicks(1), "Right"),
                ("ticks_back", "Four ticks back", A::SeekTicks(-FAST), "Shift+Left"),
                ("ticks_forward", "Four ticks forward", A::SeekTicks(FAST), "Shift+Right"),
                ("next_point", "Next timing point", A::SeekTimingPoint(1), "Up"),
                ("previous_point", "Previous timing point", A::SeekTimingPoint(-1), "Down"),
                ("faster", "Playback speed +5%", A::ChangeSpeed(5), "Ctrl+Shift+Up"),
                ("slower", "Playback speed -5%", A::ChangeSpeed(-5), "Ctrl+Shift+Down"),
                ("mod_easy", "Show with Easy", A::Mod(Mod::Easy), ""),
                ("mod_hard_rock", "Show with Hard Rock", A::Mod(Mod::HardRock), ""),
                ("mod_hidden", "Show with Hidden", A::Mod(Mod::Hidden), ""),
                ("louder", "Volume +5%", A::ChangeVolume(5), "Alt+Up"),
                ("quieter", "Volume -5%", A::ChangeVolume(-5), "Alt+Down"),
            ],
        ),
    ];
    let all = groups.into_iter().flat_map(|(group, commands)| commands.into_iter().map(move |c| (group, c)));
    all.map(|(group, (id, name, action, defaults))| Command { id, group, name, action, defaults }).collect()
});

/// The shortcuts of all commands. The indices are places in [`COMMANDS`].
#[derive(Clone, Debug, PartialEq)]
pub struct Keymap(Vec<Vec<Shortcut>>);

impl Default for Keymap {
    fn default() -> Self {
        Self(COMMANDS.iter().map(|c| parse_all(c.defaults)).collect())
    }
}

fn parse_all(text: &str) -> Vec<Shortcut> {
    text.split_whitespace().filter_map(Shortcut::parse).take(SLOTS).collect()
}

impl Keymap {
    pub fn action(&self, shortcut: Shortcut) -> Option<Action> {
        let place = self.0.iter().position(|keys| keys.contains(&shortcut))?;
        Some(COMMANDS[place].action.clone())
    }

    pub fn of(&self, command: usize) -> &[Shortcut] {
        &self.0[command]
    }

    /// Changes one of the shortcuts of a command, or with `None` removes it.
    pub fn set(&mut self, command: usize, slot: usize, shortcut: Option<Shortcut>) {
        let keys = &mut self.0[command];
        if slot < keys.len() {
            keys.remove(slot);
        }
        if let Some(shortcut) = shortcut {
            // The same one twice would only take up room.
            keys.retain(|k| *k != shortcut);
            keys.insert(slot.min(keys.len()), shortcut);
        }
    }

    /// Another command with this shortcut.
    pub fn conflict(&self, command: usize, shortcut: Shortcut) -> Option<&'static Command> {
        let mut others = self.0.iter().enumerate().filter(|(i, _)| *i != command);
        others.find(|(_, keys)| keys.contains(&shortcut)).map(|(i, _)| &COMMANDS[i])
    }

    /// How many shortcuts belong to more than one command.
    pub fn conflicts(&self) -> usize {
        let all: Vec<Shortcut> = self.0.iter().flatten().copied().collect();
        let is_first = |i: usize| !all[..i].contains(&all[i]);
        (0..all.len()).filter(|&i| is_first(i) && all[i + 1..].contains(&all[i])).count()
    }

    pub fn shortcuts(&self, action: &Action) -> &[Shortcut] {
        let place = COMMANDS.iter().position(|c| c.action == *action);
        place.map_or(&[], |i| &self.0[i])
    }

    /// The first shortcut of an action, or nothing.
    pub fn text(&self, action: &Action) -> String {
        match action {
            Action::Cut => format!("{CTRL}X"),
            Action::Copy => format!("{CTRL}C"),
            Action::Paste(_) => format!("{CTRL}V"),
            _ => self.shortcuts(action).first().map_or(String::new(), |s| s.text()),
        }
    }

    /// A text with all shortcuts of an action behind it, if it has any.
    pub fn hint(&self, text: &str, action: &Action) -> String {
        let keys: Vec<String> = self.shortcuts(action).iter().map(|s| s.text()).collect();
        if keys.is_empty() { text.into() } else { format!("{text} ({})", keys.join(" or ")) }
    }

    /// The same with the first shortcuts of several actions.
    pub fn hint_all(&self, text: &str, actions: &[Action]) -> String {
        let keys = actions.iter().map(|a| self.text(a)).filter(|k| !k.is_empty()).collect::<Vec<_>>();
        if keys.is_empty() { text.into() } else { format!("{text} ({})", keys.join(" / ")) }
    }

    /// Takes over a line of the settings file. An empty text means no shortcut.
    pub fn load(&mut self, id: &str, text: &str) {
        let Some(place) = COMMANDS.iter().position(|c| c.id == id) else { return };
        let keys = parse_all(text);
        // An unknown key is not the wish for none.
        if text.trim().is_empty() || !keys.is_empty() {
            self.0[place] = keys;
        }
    }

    /// What differs from the default, so that later defaults reach the other commands.
    pub fn changed(&self) -> impl Iterator<Item = (&'static str, String)> {
        let changed = COMMANDS.iter().zip(&self.0).filter(|(c, keys)| parse_all(c.defaults) != **keys);
        changed.map(|(c, keys)| (c.id, keys.iter().map(|k| k.save()).collect::<Vec<_>>().join(" ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_keys_have_no_conflicts() {
        let keymap = Keymap::default();
        assert_eq!(keymap.conflicts(), 0);
        for (command, keys) in COMMANDS.iter().zip(&keymap.0) {
            assert_eq!(keys.len(), command.defaults.split_whitespace().count(), "{}", command.id);
            assert_eq!(COMMANDS.iter().filter(|c| c.id == command.id).count(), 1, "{}", command.id);
            assert_eq!(COMMANDS.iter().filter(|c| c.action == command.action).count(), 1, "{}", command.id);
            assert!(keys.iter().all(|k| k.problem().is_none()));
            assert!(keys.iter().all(|k| Shortcut::parse(&k.save()) == Some(*k)));
        }
        assert_eq!(keymap.changed().count(), 0);
    }

    #[test]
    fn keys_can_be_changed_removed_and_loaded() {
        let place = |id: &str| COMMANDS.iter().position(|c| c.id == id).unwrap();
        let v = Shortcut::new(Modifiers::NONE, Key::V);
        let mut keymap = Keymap::default();
        assert_eq!(keymap.action(v), Some(Action::JumpToEnd));
        keymap.set(place("jump_to_end"), 0, None);
        assert_eq!(keymap.action(v), None);
        assert_eq!(keymap.hint("End", &Action::JumpToEnd), "End");
        // The second slot, then the first one.
        keymap.set(place("undo"), 1, Some(v));
        assert_eq!(keymap.hint("Undo", &Action::Undo), "Undo (Ctrl+Z or V)");
        keymap.set(place("undo"), 0, Some(v));
        assert_eq!(keymap.of(place("undo")), [v], "not twice");
        keymap.set(place("open"), 1, Some(v));
        assert_eq!(keymap.conflicts(), 1);
        assert_eq!(keymap.conflict(place("open"), v).map(|c| c.id), Some("undo"));

        let mut loaded = Keymap::default();
        for (id, text) in keymap.changed() {
            loaded.load(id, &text);
        }
        assert_eq!(loaded, keymap);
        loaded.load("undo", "Ctrl+Nonsense");
        assert_eq!(loaded, keymap, "unknown keys change nothing");
        assert!(Shortcut::new(Modifiers::CTRL, Key::C).problem().is_some());
    }
}
