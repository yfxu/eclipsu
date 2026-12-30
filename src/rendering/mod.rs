pub mod background;
mod glass;
pub mod playfield;
pub mod skin;
pub mod sliders;
pub mod timeline;

use egui::Color32;
use osu_core::beatmap::colours::Rgb;

pub fn colour([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub use crate::layout::SELECTED;

/// Outline of the selected edge of a slider.
pub const EDGE: Color32 = Color32::from_rgb(90, 180, 255);
