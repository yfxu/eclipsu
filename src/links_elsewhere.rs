//! Clicked timestamps are only followed on Linux so far. Pasting them works everywhere.

use osu_core::editor::Timestamp;

pub const ARGUMENT: &str = "--open-link";

pub enum Listener {}

impl Listener {
    pub fn start(_: &egui::Context) -> Option<Self> {
        None
    }
    pub fn is_own(&self) -> bool {
        match *self {}
    }
    pub fn next(&self) -> Option<Timestamp> {
        match *self {}
    }
}

pub fn open(_: &str) -> i32 {
    eprintln!("Links are not supported on this system.");
    1
}

/// Never made, so the settings do not offer it.
pub enum System {}

impl System {
    pub fn new() -> Option<Self> {
        None
    }
    pub fn follow_rename(&self) {
        match *self {}
    }
    pub fn is_installed(&self) -> bool {
        match *self {}
    }
    pub fn install(&self) -> Result<(), String> {
        match *self {}
    }
    pub fn undo(&self) -> Result<(), String> {
        match *self {}
    }
}
