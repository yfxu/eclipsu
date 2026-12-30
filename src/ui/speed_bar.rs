//! The playback speed: a handle on a line, and the number beside it.

use super::entry;
use crate::layout;
use egui::{Color32, Sense, Stroke, Ui, vec2};
use std::ops::RangeInclusive;

/// In percent.
pub const RANGE: RangeInclusive<i32> = 25..=200;
const STEP: i32 = 25;
const FINE_STEP: i32 = 5;

const LINE: f32 = 112.0;
const NUMBER: f32 = 42.0;

/// Shows the speed. Returns the new one if it was changed. The size is always the same.
pub fn show(ui: &mut Ui, speed: i32) -> Option<i32> {
    // The surrounding layout goes from right to left.
    let parse = |text: &str| entry::whole(text, "%", RANGE);
    let id = egui::Id::unique("speed");
    let text = format!("{speed}%");
    let typed = entry::show(ui, id, (&text, layout::TEXT), NUMBER, "Click to type a speed", parse);

    let (area, response) = ui.allocate_exact_size(vec2(LINE, 24.0), Sense::click_and_drag());
    let line = area.shrink2(vec2(7.0, 0.0));
    let (low, high) = (*RANGE.start() as f32, *RANGE.end() as f32);
    let x = |percent: i32| line.left() + (percent as f32 - low) / (high - low) * line.width();
    let mut new = None;
    if response.double_clicked() {
        new = Some(100);
    } else if (response.dragged() || response.clicked())
        && let Some(at) = response.interact_pointer_pos()
    {
        let step = if ui.input(|i| i.modifiers.shift) { FINE_STEP } else { STEP } as f32;
        let percent = low + (at.x - line.left()) / line.width() * (high - low);
        new = Some(((percent / step).round() * step).clamp(low, high) as i32);
    }
    let shown = new.unwrap_or(speed);
    let painter = ui.painter();
    let y = area.center().y;
    painter.hline(line.x_range(), y, Stroke::new(2.0, layout::LINE.gamma_multiply(1.6)));
    for percent in RANGE.step_by(STEP as usize) {
        // The normal speed stands out.
        let (half, colour) = if percent == 100 { (6.0, layout::TEXT) } else { (3.0, layout::DIM) };
        painter.vline(x(percent), y - half..=y + half, Stroke::new(1.0, colour));
    }
    painter.hline(x(shown.min(100))..=x(shown.max(100)), y, Stroke::new(2.0, layout::ACCENT));
    let is_active = response.hovered() || response.dragged();
    let handle = if is_active { Color32::WHITE } else { Color32::from_gray(215) };
    painter.circle(egui::pos2(x(shown), y), 5.5, handle, Stroke::new(1.0, Color32::BLACK));
    response
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
        .on_hover_text("Playback speed (Ctrl+Up / Ctrl+Down)\nShift: steps of 5%. Double click: 100%");
    typed.or(new).filter(|n| *n != speed)
}
