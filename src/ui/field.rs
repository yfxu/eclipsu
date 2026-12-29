//! Number fields for values that are staged.

use egui::Ui;
use std::ops::RangeInclusive;

pub struct Field {
    pub range: RangeInclusive<f64>,
    pub decimals: usize,
    pub suffix: &'static str,
    pub speed: f64,
}

impl Field {
    /// Shows a number and returns it once it was changed. A drag counts when it ends, so
    /// that it is one undo step. `mixed` means that `value` is only one of several.
    pub fn show(self, ui: &mut Ui, name: &str, value: f64, mixed: bool) -> Option<f64> {
        let id = ui.scope_id().with(name);
        // The rest of a value that is not shown must not be lost by only looking at it.
        let unit = 10f64.powi(self.decimals as i32);
        let shown = (value * unit).round() / unit;
        let mut edited = ui.data(|d| d.get_temp(id)).unwrap_or(shown);
        let field = egui::DragValue::new(&mut edited)
            .range(self.range)
            // Values outside the range exist in maps and must be left alone.
            .clamp_existing_to_range(false)
            .max_decimals(self.decimals)
            .speed(self.speed)
            .suffix(self.suffix)
            .update_while_editing(false);
        let mut response = ui.add(field);
        if mixed {
            response =
                response.on_hover_text("The lines differ. Press Enter to give all of them this value.");
            ui.weak("mixed");
        }
        if response.dragged() {
            ui.data_mut(|d| d.insert_temp(id, edited));
            return None;
        }
        ui.data_mut(|d| d.remove::<f64>(id));
        let confirmed = mixed && response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        (edited != shown || confirmed).then_some(edited)
    }
}
