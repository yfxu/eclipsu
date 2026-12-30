//! Default osu!stable editor shortcuts. See `docs/KEYBINDINGS.md`.

use crate::ui::{generate_window, transform_window};
use egui::{Event, Key, Modifiers, MouseWheelUnit};
use osu_core::editor::{Addition, Origin, Part, SampleSet, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Circle,
    Slider,
    Spinner,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open,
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
    /// Asks what the polygon or stream should be like.
    Generate(generate_window::Kind),
    Cancel,
    Tool(Tool),
    NewCombo,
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
    /// Opens the text of the difficulty in its own tab.
    ShowText,
    /// Opens the folder of the active tab's file in the file manager.
    ShowFolder,
}

/// Ticks moved per step while Shift is held.
pub const FAST: i32 = 4;

pub fn quarter_turn(degrees: f64) -> Action {
    Action::Transform(Transform::Rotate { degrees, origin: Origin::Playfield })
}

fn action(modifiers: Modifiers, key: Key) -> Option<Action> {
    use Action::*;
    let digit = match key {
        Key::Num1 => 1,
        Key::Num2 => 2,
        Key::Num3 => 3,
        Key::Num4 => 4,
        Key::Num5 => 5,
        Key::Num6 => 6,
        Key::Num7 => 7,
        Key::Num8 => 8,
        Key::Num9 => 9,
        _ => 0,
    };
    let sample_set = match key {
        Key::Q => Some(None),
        Key::W => Some(Some(self::SampleSet::Normal)),
        Key::E => Some(Some(self::SampleSet::Soft)),
        Key::R => Some(Some(self::SampleSet::Drum)),
        _ => None,
    };
    let Modifiers { ctrl, shift, alt, .. } = modifiers;
    match (ctrl, shift, alt, sample_set) {
        (false, true, false, Some(set)) => return Some(SampleSet(Part::Normal, set)),
        // Closes the tab, as in most programs. In stable it is this sample set.
        (true, false, false, _) if key == Key::W => return Some(CloseTab),
        (true, true, false, _) if key == Key::W => {
            return Some(SampleSet(Part::Additions, Some(self::SampleSet::Normal)));
        }
        (true, false, false, Some(set)) => return Some(SampleSet(Part::Additions, set)),
        _ => {}
    }
    Some(match (ctrl, shift, alt) {
        (false, false, false) => match (key, digit) {
            (_, 1) => Tool(self::Tool::Select),
            (_, 2) => Tool(self::Tool::Circle),
            (_, 3) => Tool(self::Tool::Slider),
            (_, 4) => Tool(self::Tool::Spinner),
            (Key::Q, _) => NewCombo,
            (Key::W, _) => Addition(self::Addition::Whistle),
            (Key::E, _) => Addition(self::Addition::Finish),
            (Key::R, _) => Addition(self::Addition::Clap),
            (Key::T, _) => GridSnap,
            (Key::Y, _) => DistanceSnap,
            (Key::G, _) => CycleGrid,
            (Key::L, _) => LockNotes,
            (Key::J, _) => NudgeTime(-1),
            (Key::K, _) => NudgeTime(1),
            (Key::Space | Key::C, _) => TogglePlay,
            (Key::X, _) => PlayFromStart,
            (Key::Z, _) => JumpToStart,
            (Key::V, _) => JumpToEnd,
            (Key::ArrowLeft, _) => SeekTicks(-1),
            (Key::ArrowRight, _) => SeekTicks(1),
            (Key::ArrowUp, _) => SeekTimingPoint(1),
            (Key::ArrowDown, _) => SeekTimingPoint(-1),
            (Key::F4, _) => SetupWindow,
            (Key::F6, _) => TimingWindow,
            (Key::Delete, _) => Delete,
            (Key::Escape, _) => Cancel,
            _ => return None,
        },
        (false, true, false) => match key {
            Key::ArrowLeft => SeekTicks(-FAST),
            Key::ArrowRight => SeekTicks(FAST),
            _ if digit > 0 => SetDivisor(digit),
            _ => return None,
        },
        (true, false, false) => match key {
            Key::Tab => SwitchTab(1),
            Key::F4 => CloseTab,
            Key::O => Open,
            Key::F | Key::K => SearchSongs,
            Key::S => Save,
            Key::Z => Undo,
            Key::Y => Redo,
            Key::A => SelectAll,
            Key::D => Clone,
            Key::G => Reverse,
            Key::H => Transform(self::Transform::FlipHorizontally),
            Key::J => Transform(self::Transform::FlipVertically),
            Key::Period => quarter_turn(90.0),
            Key::Comma => quarter_turn(-90.0),
            Key::P => AddTimingPoint(true),
            Key::I => DeleteTimingPoint,
            Key::B => AddBookmark,
            Key::ArrowLeft => NudgeOrBookmark(-1, 0),
            Key::ArrowRight => NudgeOrBookmark(1, 0),
            Key::ArrowUp => NudgeOrBookmark(0, -1),
            Key::ArrowDown => NudgeOrBookmark(0, 1),
            _ if (1..=4).contains(&digit) => SetGrid(osu_core::editor::GRID_SIZES[digit as usize - 1]),
            _ => return None,
        },
        (false, false, true) => match key {
            Key::ArrowUp => ChangeVolume(5),
            Key::ArrowDown => ChangeVolume(-5),
            _ => return None,
        },
        (true, true, false) => match key {
            Key::Tab => SwitchTab(-1),
            Key::E => Explorer,
            Key::A => AiMod,
            Key::H => History,
            Key::P => AddTimingPoint(false),
            Key::B => RemoveBookmark,
            Key::D => Generate(generate_window::Kind::Polygon),
            Key::F => Generate(generate_window::Kind::Stream),
            Key::R => TransformBy(transform_window::Kind::Rotate),
            Key::S => TransformBy(transform_window::Kind::Scale),
            Key::ArrowUp => ChangeSpeed(5),
            Key::ArrowDown => ChangeSpeed(-5),
            _ => return None,
        },
        _ => return None,
    })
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
    /// Shortcuts pressed since the last frame. Call every frame, even if unused.
    pub fn actions(&mut self, ctx: &egui::Context) -> Vec<Action> {
        ctx.input(|input| input.events.iter().filter_map(|event| self.action(event)).collect())
    }

    /// Asks for the system clipboard. The text arrives as an action in a later frame.
    pub fn request_paste(&mut self, ctx: &egui::Context) {
        self.paste_requested = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }

    fn action(&mut self, event: &Event) -> Option<Action> {
        match event {
            Event::Copy => Some(Action::Copy),
            Event::Cut => Some(Action::Cut),
            Event::Paste(text) => self.paste(text),
            // Objects copied here can be pasted even after an image was copied elsewhere.
            Event::PasteImage(_) => self.paste(""),
            Event::Key { key: Key::V, pressed: false, .. } | Event::WindowFocused(false) => {
                self.pasting = false;
                None
            }
            // The physical key is used for digits, because Shift+1 is "!" on many layouts.
            Event::Key { key, physical_key, pressed: true, modifiers, repeat } => action(*modifiers, *key)
                .or_else(|| physical_key.and_then(|k| action(*modifiers, k).filter(is_digit_action)))
                .filter(|action| !*repeat || may_repeat(action)),
            _ => None,
        }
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
            | TogglePlay
            | NewCombo
            | Addition(_)
            | GridSnap
            | DistanceSnap
            | AddBookmark
            | RemoveBookmark
            | LockNotes
            | TimingWindow
            | SetupWindow
            | Reverse
            | Transform(_)
    )
}

fn is_digit_action(action: &Action) -> bool {
    matches!(action, Action::SetDivisor(_) | Action::SetGrid(_) | Action::Tool(_))
}

/// How many ticks the wheel moves the song.
pub fn wheel_ticks(steps: i32, fast: bool, is_playing: bool) -> i32 {
    // The song keeps running forward, which would make going back feel slow.
    let rewind = if is_playing && steps < 0 { 2 } else { 1 };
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

    #[test]
    fn the_wheel_goes_back_further_during_playback() {
        assert_eq!((wheel_ticks(-1, false, false), wheel_ticks(-1, false, true)), (-1, -2));
        assert_eq!((wheel_ticks(1, false, true), wheel_ticks(-1, true, true)), (1, -8));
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
