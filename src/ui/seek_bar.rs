//! The song timeline at the bottom of the editor.

use egui::{Color32, Rect, Sense, Stroke, pos2, vec2};
use osu_core::editor::Editor;

/// Shows the bar and seeks when it is clicked or dragged. Returns where it is.
pub fn show(ui: &mut egui::Ui, editor: &mut Editor) -> Rect {
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click_and_drag());
    let length = editor.length().max(1.0);
    if (response.dragged() || response.clicked())
        && let Some(at) = response.interact_pointer_pos()
    {
        let part = ((at.x - area.left()) / area.width()).clamp(0.0, 1.0);
        editor.seek(f64::from(part) * length);
    }

    let painter = ui.painter_at(area);
    let x = |time: f64| area.left() + (time / length) as f32 * area.width();
    let y = area.center().y;
    let section = |from: f64, to: f64, c: Color32| {
        let rect = Rect::from_min_max(pos2(x(from), y - 4.0), pos2(x(to), y + 4.0));
        painter.rect_filled(rect, 0.0, c);
    };

    // Kiai runs from a point with the flag to the next point without it.
    let points = &editor.map().timing_points;
    let mut kiai = None;
    for p in points {
        match (kiai, p.is_kiai()) {
            (None, true) => kiai = Some(p.time),
            (Some(from), false) => {
                section(from, p.time, Color32::from_rgba_unmultiplied(255, 146, 18, 140));
                kiai = None;
            }
            _ => {}
        }
    }
    if let Some(from) = kiai {
        section(from, length, Color32::from_rgba_unmultiplied(255, 146, 18, 140));
    }
    for line in editor.map().section("Events").map_or(&[][..], |s| &s.lines) {
        let mut fields = line.split(',');
        if matches!(fields.next(), Some("2" | "Break"))
            && let (Some(Ok(from)), Some(Ok(to))) =
                (fields.next().map(|f| f.trim().parse()), fields.next().map(|f| f.trim().parse()))
        {
            section(from, to, Color32::from_gray(120));
        }
    }

    painter.hline(area.x_range(), y, Stroke::new(1.0, Color32::from_gray(170)));
    let mark = |time: f64, top: f32, bottom: f32, c: Color32| {
        painter.vline(x(time), y - top..=y + bottom, Stroke::new(1.0, c));
    };
    for p in points {
        let c = if p.uninherited { Color32::from_rgb(255, 70, 70) } else { Color32::from_rgb(80, 190, 80) };
        mark(p.time, 11.0, 0.0, c);
    }
    for time in editor.bookmarks() {
        mark(time, 0.0, 11.0, Color32::from_rgb(80, 140, 255));
    }
    if let Some(time) = editor.map().get_f64("General", "PreviewTime").filter(|t| *t >= 0.0) {
        mark(time, 11.0, 11.0, Color32::YELLOW);
    }
    painter.vline(x(editor.time), area.y_range(), Stroke::new(2.0, Color32::WHITE));
    area
}
