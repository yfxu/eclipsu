//! Numbers in the bars. A click turns one into a text field.

use crate::layout;
use egui::text::{CCursor, CCursorRange};
use egui::{Align2, Color32, FontId, Key, Rect, Response, Sense, Stroke, StrokeKind, Ui, vec2};
use std::ops::RangeInclusive;

/// Reads a number that was typed, with or without its unit.
pub fn number(text: &str, unit: &str, range: RangeInclusive<f64>) -> Result<f64, String> {
    let digits = text.trim().trim_end_matches(unit).trim().replace(',', ".");
    let number = digits.parse::<f64>().ok().filter(|n| n.is_finite() && range.contains(n));
    number.ok_or_else(|| format!("Enter a number from {} to {}.", range.start(), range.end()))
}

/// Like `number`, without digits after the point.
pub fn whole(text: &str, unit: &str, range: RangeInclusive<i32>) -> Result<i32, String> {
    let explain = || format!("Enter a whole number from {} to {}.", range.start(), range.end());
    let wide = f64::from(*range.start())..=f64::from(*range.end());
    let n = number(text, unit, wide).ok().filter(|n| n.fract() == 0.0);
    n.map(|n| n as i32).ok_or_else(explain)
}

/// Lets the next keys go to a text field, and selects what is in it.
pub fn focus(ctx: &egui::Context, id: egui::Id, text: &str) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let all = CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()));
    state.cursor.set_char_range(Some(all));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

pub fn mark_wrong(ui: &Ui, field: &Response) {
    let stroke = Stroke::new(1.0, ui.visuals().error_fg_color);
    ui.painter().rect_stroke(field.rect, 2.0, stroke, StrokeKind::Outside);
}

/// A flat button, as the bars have. Returns its place too.
pub fn flat(ui: &mut Ui, id: egui::Id, size: egui::Vec2) -> (Rect, Response) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = ui.interact(rect, id, Sense::click());
    if response.hovered() || response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    (rect, response)
}

/// Shows a value. A click on it starts typing: `Enter` or a click elsewhere takes the new value,
/// and `Esc` keeps the old one. While `parse` refuses it, the reason is shown and `Enter` does
/// nothing.
pub fn show<T>(
    ui: &mut Ui,
    id: egui::Id,
    (shown, colour): (&str, Color32),
    width: f32,
    hint: &str,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Option<T> {
    const HEIGHT: f32 = 20.0;
    let font = FontId::proportional(12.5);
    let field_id = id.with("field");
    let Some(mut text) = ui.data(|d| d.get_temp::<String>(id)) else {
        let (rect, response) = flat(ui, id.with("value"), vec2(width, HEIGHT));
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, shown, font, colour);
        let response = response.on_hover_cursor(egui::CursorIcon::Text).on_hover_text(hint);
        if response.clicked() {
            ui.data_mut(|d| d.insert_temp(id, shown.to_string()));
            focus(ui.ctx(), field_id, shown);
            ui.ctx().request_repaint();
        }
        return None;
    };
    let edit = egui::TextEdit::singleline(&mut text)
        .id(field_id)
        .font(font)
        .margin(vec2(2.0, 2.0))
        .align(egui::Align2::CENTER_CENTER);
    let field = ui.add_sized([width, HEIGHT], edit);
    let result = parse(&text);
    if let Err(reason) = &result {
        mark_wrong(ui, &field);
        field.show_tooltip_text(reason);
    }
    let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if enter && result.is_err() {
        focus(ui.ctx(), field_id, &text);
    } else if field.lost_focus() || !field.has_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        ui.ctx().request_repaint();
        // Without a change, digits that are not shown must not be lost.
        return result.ok().filter(|_| field.lost_focus() && !escape && text != shown);
    }
    ui.data_mut(|d| d.insert_temp(id, text));
    None
}

/// Small buttons around a value. Returns -1 or 1 if one was clicked.
pub fn step_button(ui: &mut Ui, id: egui::Id, plus: bool, hint: &str) -> i32 {
    let (rect, response) = flat(ui, id.with(plus), vec2(16.0, 20.0));
    let c = layout::colours(ui.ctx());
    let colour = if response.hovered() { c.strong } else { c.text };
    let (c, stroke) = (rect.center(), Stroke::new(1.3, colour));
    ui.painter().hline(c.x - 3.5..=c.x + 3.5, c.y, stroke);
    if plus {
        ui.painter().vline(c.x, c.y - 3.5..=c.y + 3.5, stroke);
    }
    match response.on_hover_text(hint).clicked() {
        true if plus => 1,
        true => -1,
        false => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_numbers_with_and_without_units() {
        assert_eq!(number(" 1,25x ", "x", 0.1..=6.0), Ok(1.25));
        for wrong in ["", "x", "7", "nan", "1 2"] {
            assert_eq!(number(wrong, "x", 0.1..=6.0), Err("Enter a number from 0.1 to 6.".into()));
        }
        assert_eq!(whole("80 %", "%", 25..=200), Ok(80));
        assert_eq!(whole("80.5", "%", 25..=200), Err("Enter a whole number from 25 to 200.".into()));
    }
}
