//! What can be done in the editor, and how keys and the wheel lead to it. The keys are in
//! [`crate::keymap`].

use crate::keymap::{Keymap, Shortcut};
use crate::ui::{generate_window, transform_window};
use egui::{Event, Key, MouseWheelUnit};
use osu_core::editor::{Addition, Mod, Origin, Part, SampleSet, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Circle,
    Slider,
    Spinner,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Lets the keys choose among the difficulties of the open mapset.
    Difficulties,
    /// Asks for an `.osz` file to unpack.
    Import,
    /// Shows or hides the settings.
    Settings,
    /// Puts the text cursor into the explorer's filter.
    SearchSongs,
    /// Asks for a song.
    NewMap,
    NewDifficulty,
    Save,
    /// Asks for an image.
    SetBackground,
    /// Packs the map into an `.osz` file.
    Export,
    /// Adds a break at the current time.
    AddBreak,
    /// Removes the break at the current time.
    RemoveBreak,
    /// Makes all breaks fill the time between their objects.
    ResetBreaks,
    /// Starts the song's preview at the current time.
    SetPreviewPoint,
    Undo,
    Redo,
    SelectAll,
    Cut,
    Copy,
    /// Holds the text on the system clipboard.
    Paste(String),
    Clone,
    Delete,
    Reverse,
    Transform(Transform),
    /// Asks for an angle or a factor.
    TransformBy(transform_window::Kind),
    /// Makes one slider of the selected ones.
    MergeSliders,
    /// Asks what the tumours on a slider should be like.
    Tumours,
    /// Shows or hides the pens to draw on the playfield with.
    Pens,
    /// Changes the slider velocity of the selection, in hundredths.
    ChangeVelocity(i32),
    /// Asks what the polygon or stream should be like.
    Generate(generate_window::Kind),
    Cancel,
    Tool(Tool),
    NewCombo,
    /// Gives the selected combos, or the next one, a colour by its place in the list.
    ComboColour(usize),
    NextComboColour,
    /// Whistle, finish or clap.
    Addition(Addition),
    /// `None` is automatic.
    SampleSet(Part, Option<SampleSet>),
    GridSnap,
    DistanceSnap,
    CycleGrid,
    SetGrid(i32),
    LockNotes,
    SetDivisor(u32),
    JumpToStart,
    JumpToEnd,
    SeekTicks(i32),
    SeekTimingPoint(i32),
    /// Nudges the selection. With nothing selected, left and right jump between
    /// bookmarks, and up and down change the playback speed.
    NudgeOrBookmark(i32, i32),
    NudgeTime(i32),
    TimingWindow,
    SetupWindow,
    /// Adds a red (`true`) or green line at the current time.
    AddTimingPoint(bool),
    /// Deletes the timing point in effect at the current time.
    DeleteTimingPoint,
    AddBookmark,
    /// Removes the bookmark nearest to the current time.
    RemoveBookmark,
    TogglePlay,
    /// Shows the map as with one of the game's mods, or no longer.
    Mod(Mod),
    PlayFromStart,
    /// Changes the playback speed, in percent.
    ChangeSpeed(i32),
    /// Changes the master volume, in percent.
    ChangeVolume(i32),
    /// Goes to the next (`1`) or previous (`-1`) tab.
    SwitchTab(i32),
    CloseTab,
    /// Shows or hides the file explorer.
    Explorer,
    /// Shows or hides the lower panel with AiMod's messages.
    AiMod,
    /// The same with the versions of the map.
    History,
    /// The same with its timing lines.
    TimingLines,
    /// Opens the text of the difficulty in its own tab.
    ShowText,
    /// Opens the folder of the active tab's file in the file manager.
    ShowFolder,
    /// Opens the page of the difficulty on the osu! website.
    ShowWebsite,
}

/// Ticks moved per step while Shift is held.
pub const FAST: i32 = 4;

pub fn quarter_turn(degrees: f64) -> Action {
    Action::Transform(Transform::Rotate { degrees, origin: Origin::Playfield })
}

/// The keys that are held with the mouse. The Command key of a Mac counts as Ctrl.
pub fn held(input: &egui::InputState) -> egui::Modifiers {
    let held = input.modifiers;
    egui::Modifiers { ctrl: held.ctrl || held.command, ..held }
}

/// Turns key presses into actions.
#[derive(Default)]
pub struct Keys {
    /// Whether the paste shortcut is still held. The system repeats it, and unlike
    /// other keys egui does not mark the repeats, which would paste many copies.
    pasting: bool,
    /// Whether the next paste comes from the menu, which has no key to release.
    paste_requested: bool,
}

impl Keys {
    /// Shortcuts pressed since the last frame. Call every frame, even if unused. While a text
    /// is typed, only a few of them count, and the text field does not get those keys: `Ctrl+W`
    /// and `Ctrl+K` would also delete words there. Each comes with whether its key was already held.
    pub fn actions(&mut self, ctx: &egui::Context, keymap: &Keymap, typing: Typing) -> Vec<(Action, bool)> {
        let mut actions = vec![];
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let action = self.action(event, keymap, typing);
                let is_free = action.is_none() || typing == Typing::No;
                let is_held = matches!(event, Event::Key { repeat: true, .. });
                actions.extend(action.map(|a| (a, is_held)));
                is_free
            });
        });
        actions
    }

    /// Asks for the system clipboard. The text arrives as an action in a later frame.
    pub fn request_paste(&mut self, ctx: &egui::Context) {
        self.paste_requested = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }

    fn action(&mut self, event: &Event, keymap: &Keymap, typing: Typing) -> Option<Action> {
        let action = match event {
            Event::Copy => Some(Action::Copy),
            Event::Cut => Some(Action::Cut),
            Event::Paste(text) => self.paste(text),
            // Objects copied here can be pasted even after an image was copied elsewhere.
            Event::PasteImage(_) => self.paste(""),
            Event::Key { key: Key::V, pressed: false, .. } | Event::WindowFocused(false) => {
                self.pasting = false;
                None
            }
            Event::Key { key: Key::Escape, pressed: true, .. } => Some(Action::Cancel),
            Event::Key { key, physical_key, pressed: true, modifiers, repeat } => {
                // The physical key is used for digits, because Shift+1 is "!" on many layouts.
                let digit = physical_key.filter(|k| is_digit(*k));
                let mut keys = std::iter::once(*key).chain(digit).map(|k| Shortcut::new(*modifiers, k));
                let (shortcut, action) = keys.find_map(|k| Some((k, keymap.action(k)?)))?;
                if typing != Typing::No {
                    let works = shortcut.works_while_typing() && works_while(typing, &action);
                    return Some(action).filter(|action| works && (!*repeat || may_repeat(action)));
                }
                Some(action).filter(|action| !*repeat || may_repeat(action))
            }
            _ => None,
        };
        action.filter(|_| typing == Typing::No)
    }

    fn paste(&mut self, text: &str) -> Option<Action> {
        let from_menu = std::mem::take(&mut self.paste_requested);
        let repeated = !from_menu && std::mem::replace(&mut self.pasting, true);
        (!repeated).then(|| Action::Paste(text.to_owned()))
    }
}

/// Whether holding the key runs the action again. Toggles would end up at random.
fn may_repeat(action: &Action) -> bool {
    use Action::*;
    !matches!(
        action,
        Clone
            | CloseTab
            | Settings
            | Explorer
            | AiMod
            | History
            | TimingLines
            | TogglePlay
            | Mod(_)
            | NewCombo
            | Addition(_)
            | GridSnap
            | DistanceSnap
            | AddBookmark
            | RemoveBookmark
            | LockNotes
            | TimingWindow
            | SetupWindow
            | MergeSliders
            | Tumours
            | Pens
            | Reverse
            | Transform(_)
    )
}

/// What the pressed keys go into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typing {
    No,
    /// A field of a window or bar.
    Field,
    /// The text of a tab, which can be saved and closed.
    Document,
}

fn works_while(typing: Typing, action: &Action) -> bool {
    match action {
        Action::SwitchTab(_) | Action::SearchSongs | Action::Difficulties => true,
        Action::Save | Action::CloseTab => typing == Typing::Document,
        _ => false,
    }
}

pub fn is_digit(key: Key) -> bool {
    key.name().len() == 1 && key.name().as_bytes()[0].is_ascii_digit()
}

/// How many ticks the wheel moves the song. Going back goes `rewind` times as far while the
/// song plays, because it keeps running forward.
pub fn wheel_ticks(steps: i32, fast: bool, is_playing: bool, rewind: i32) -> i32 {
    let rewind = if is_playing && steps < 0 { rewind } else { 1 };
    steps * rewind * if fast { FAST } else { 1 }
}

/// Turns wheel and touchpad movement into whole steps.
#[derive(Default)]
pub struct Wheel {
    remainder: f32,
}

impl Wheel {
    /// Steps since the last frame. Positive means scrolling down.
    pub fn steps(&mut self, ctx: &egui::Context) -> i32 {
        /// Touchpad distance equal to one wheel notch.
        const POINTS_PER_STEP: f32 = 40.0;
        let moved: f32 = ctx.input(|input| {
            input
                .events
                .iter()
                .map(|event| match event {
                    Event::MouseWheel { unit, delta, .. } => {
                        // Some systems turn Alt or Shift scrolling into horizontal scrolling.
                        let amount = if delta.y != 0.0 { delta.y } else { delta.x };
                        match unit {
                            MouseWheelUnit::Point => amount / POINTS_PER_STEP,
                            MouseWheelUnit::Line | MouseWheelUnit::Page => amount,
                        }
                    }
                    _ => 0.0,
                })
                .sum()
        });
        self.remainder -= moved;
        let steps = self.remainder.trunc();
        self.remainder -= steps;
        steps as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;
    use osu_core::editor::{Addition, Part, SampleSet};

    fn action(modifiers: Modifiers, key: Key) -> Option<Action> {
        Keymap::default().action(Shortcut::new(modifiers, key))
    }

    #[test]
    fn digits_follow_the_keyboard_and_few_keys_work_while_typing() {
        let press = |key, physical, modifiers| Event::Key {
            key,
            physical_key: Some(physical),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let mut keymap = Keymap::default();
        let run = |keymap: &Keymap, event, typing| Keys::default().action(&event, keymap, typing);
        let shifted = press(Key::Exclamationmark, Key::Num1, Modifiers::SHIFT);
        assert_eq!(run(&keymap, shifted, Typing::No), Some(Action::SetDivisor(1)));
        let search = press(Key::F, Key::F, Modifiers::CTRL);
        assert_eq!(run(&keymap, search, Typing::Field), Some(Action::SearchSongs));
        assert_eq!(run(&keymap, press(Key::Z, Key::Z, Modifiers::CTRL), Typing::Field), None);
        let save = press(Key::S, Key::S, Modifiers::CTRL);
        assert_eq!(run(&keymap, save.clone(), Typing::Field), None);
        assert_eq!(run(&keymap, save, Typing::Document), Some(Action::Save));
        // A letter stays a letter.
        keymap.load("search_songs", "B");
        let letter = press(Key::B, Key::B, Modifiers::NONE);
        assert_eq!(run(&keymap, letter.clone(), Typing::Field), None);
        assert_eq!(run(&keymap, letter, Typing::No), Some(Action::SearchSongs));
    }

    #[test]
    fn the_wheel_goes_back_further_during_playback() {
        assert_eq!((wheel_ticks(-1, false, false, 2), wheel_ticks(-1, false, true, 2)), (-1, -2));
        assert_eq!((wheel_ticks(1, false, true, 3), wheel_ticks(-1, true, true, 3)), (1, -12));
    }

    #[test]
    fn context_and_modifiers_select_the_action() {
        assert_eq!(action(Modifiers::NONE, Key::Num2), Some(Action::Tool(Tool::Circle)));
        assert_eq!(action(Modifiers::SHIFT, Key::Num2), Some(Action::SetDivisor(2)));
        assert_eq!(action(Modifiers::CTRL, Key::Num2), Some(Action::SetGrid(8)));
        assert_eq!(action(Modifiers::NONE, Key::Z), Some(Action::JumpToStart));
        assert_eq!(action(Modifiers::CTRL, Key::Z), Some(Action::Undo));
        assert_eq!(action(Modifiers::ALT, Key::Z), None);
        assert_eq!(action(Modifiers::NONE, Key::E), Some(Action::Addition(Addition::Finish)));
        assert_eq!(action(Modifiers::SHIFT, Key::Q), Some(Action::SampleSet(Part::Normal, None)));
        assert_eq!(action(Modifiers::CTRL, Key::W), Some(Action::CloseTab));
        let soft = Some(SampleSet::Soft);
        assert_eq!(action(Modifiers::CTRL, Key::E), Some(Action::SampleSet(Part::Additions, soft)));
    }
}
