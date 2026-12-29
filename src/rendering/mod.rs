pub mod background;
pub mod playfield;
pub mod sliders;
pub mod timeline;

use egui::Color32;
use osu_core::beatmap::colours::Rgb;

pub fn colour([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const SELECTED: Color32 = Color32::from_rgb(90, 180, 255);

/// Outline of the selected edge of a slider.
pub const EDGE: Color32 = Color32::from_rgb(255, 220, 80);
