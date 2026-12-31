//! Windows and controls.

pub mod difficulties;
pub mod entry;
pub mod explorer;
pub mod field;
pub mod file_view;
pub mod generate_window;
pub mod icons;
pub mod keybinds;
pub mod new_map_dialog;
pub mod open_dialog;
pub mod pens;
pub mod seek_bar;
pub mod settings_window;
pub mod setup_window;
pub mod speed_bar;
pub mod syntax;
pub mod text_view;
pub mod timing_table;
pub mod timing_window;
pub mod transform_window;
pub mod tumour_window;

/// Windows that are open next to the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Popup {
    Settings,
    Timing,
    Setup,
    Transform,
    Generate,
    Tumours,
    Pens,
}

impl Popup {
    pub fn id(self) -> egui::Id {
        egui::Id::unique(("popup", self))
    }
}

/// Colour of changes that are not applied yet.
pub const STAGED: egui::Color32 = egui::Color32::from_rgb(255, 220, 80);
