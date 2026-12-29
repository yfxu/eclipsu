//! Windows and controls.

pub mod field;
pub mod generate_window;
pub mod new_map_dialog;
pub mod open_dialog;
pub mod seek_bar;
pub mod setup_window;
pub mod timing_window;
pub mod transform_window;

/// Colour of changes that are not applied yet.
pub const STAGED: egui::Color32 = egui::Color32::from_rgb(255, 220, 80);
