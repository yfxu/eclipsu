//! The difficulties of the open mapset, under the explorer. While the list has the keys, up and
//! down go from one to the next, and all other keys work as always.

use super::explorer::read_head;
use super::icons::Icon;
use crate::layout;
use egui::{FontId, Rect, Sense, Ui, pos2, vec2};
use std::path::{Path, PathBuf};

const ROW: f32 = 22.0;
/// The title, which is all that is left when the list is folded.
pub const TITLE: f32 = 26.0;
const LIST: &str = "difficulty list";

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Open {
        path: PathBuf,
        /// Whether it gets a permanent tab.
        keep: bool,
    },
    /// Folds or unfolds the list.
    Fold,
}

#[derive(Default)]
pub struct Difficulties {
    folder: Option<PathBuf>,
    /// The files and names of the difficulties, by name as in the explorer.
    list: Vec<(PathBuf, String)>,
    /// The one that was last made visible.
    revealed: Option<PathBuf>,
}

impl Difficulties {
    /// Shows the difficulties beside a file.
    pub fn follow(&mut self, file: Option<&Path>) {
        let folder = file.and_then(Path::parent);
        if self.folder.as_deref() != folder {
            self.folder = folder.map(Path::to_path_buf);
            self.refresh();
        }
    }

    /// Reads the names again.
    pub fn refresh(&mut self) {
        self.list.clear();
        let files = self.folder.as_ref().and_then(|f| std::fs::read_dir(f).ok());
        for path in files.into_iter().flatten().flatten().map(|f| f.path()) {
            if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("osu")) {
                continue;
            }
            let head = read_head(&path);
            // Those of other game modes cannot be edited. The explorer has them.
            if head.mode != 0 {
                continue;
            }
            let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            self.list.push((path, if head.version.is_empty() { file } else { head.version }));
        }
        self.list.sort_by_cached_key(|(path, name)| (name.to_lowercase(), path.clone()));
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Takes the keys for the list, before they are seen as shortcuts. Call this only if the
    /// list has the keys. `active` is the file of the active tab.
    pub fn take_keys(&self, ctx: &egui::Context, active: Option<&Path>) -> Option<Request> {
        let (up, down, enter, escape) = ctx.input_mut(|i| {
            let mut count = |key| i.count_and_consume_key(egui::Modifiers::NONE, key);
            (
                count(egui::Key::ArrowUp),
                count(egui::Key::ArrowDown),
                count(egui::Key::Enter) > 0,
                count(egui::Key::Escape) > 0,
            )
        });
        // Esc does nothing else then, such as clearing the selection.
        if enter || escape {
            ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(LIST)));
        }
        let last = self.list.len().checked_sub(1)?;
        let now = self.list.iter().position(|(path, _)| Some(path.as_path()) == active);
        let to = match now {
            Some(now) => (now + down).min(last).saturating_sub(up),
            // The active tab is another file of the folder.
            None if up + down > 0 => 0,
            None => return None,
        };
        let path = self.list[to].0.clone();
        (enter || now != Some(to)).then_some(Request::Open { path, keep: enter })
    }

    pub fn show(&mut self, ui: &mut Ui, active: Option<&Path>, is_open: bool, hint: &str) -> Option<Request> {
        let mut request = None;
        let c = layout::colours(ui.ctx());
        ui.spacing_mut().item_spacing.y = 0.0;
        let (title, response) = ui.allocate_exact_size(vec2(ui.available_width(), TITLE), Sense::click());
        let colour = if response.hovered() { c.text } else { c.dim };
        let icon = if is_open { Icon::Open } else { Icon::Closed };
        icon.paint(ui.painter(), pos2(title.left() + 11.0, title.center().y), colour);
        let text = egui::RichText::new(match self.list.len() {
            0 => "DIFFICULTIES".to_string(),
            n => format!("DIFFICULTIES ({n})"),
        });
        let text = text.size(11.0).strong().color(colour).extra_letter_spacing(1.0);
        let place = title.with_min_x(title.left() + 22.0);
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(place).layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| ui.add(egui::Label::new(text).selectable(false).truncate()),
        );
        if response.on_hover_text(hint).clicked() {
            request = Some(Request::Fold);
        }
        if !is_open {
            return request;
        }
        let id = egui::Id::unique(LIST);
        let place = ui.available_rect_before_wrap();
        // It has the focus of the whole list. The rows take the clicks.
        ui.interact(place, id, Sense::focusable_noninteractive());
        let has_keys = is_focused(ui.ctx());
        let pressed = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
        if has_keys && pressed.is_some_and(|at| !place.contains(at)) {
            ui.memory_mut(|m| m.surrender_focus(id));
        } else if has_keys {
            // Otherwise the arrows would move it from the next frame on.
            focus(ui.ctx());
        }
        if self.list.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.weak(if self.folder.is_some() { "No difficulties here." } else { "No map is open." });
            });
            return request;
        }
        let row = self.list.iter().position(|(path, _)| Some(path.as_path()) == active);
        let reveal = row.filter(|_| self.revealed.as_deref() != active);
        self.revealed = active.map(Path::to_path_buf);
        let area = egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(LIST);
        let shown = area.show_rows(ui, ROW, self.list.len(), |ui, rows| {
            if let Some(row) = reveal {
                // It may be outside the rows that are drawn.
                let top = ui.max_rect().top() + (row as f32 - rows.start as f32) * ROW;
                let place = Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=top + ROW);
                // At once, to keep up with a key that is held.
                ui.scroll_to_rect_animation(place, None, egui::style::ScrollAnimation::none());
            }
            for (path, name) in &self.list[rows] {
                let response = show_row(ui, name, active == Some(path.as_path()));
                if response.clicked() {
                    request = Some(Request::Open { path: path.clone(), keep: response.double_clicked() });
                }
            }
        });
        if has_keys {
            let stroke = ui.visuals().selection.stroke;
            ui.painter().rect_stroke(shown.inner_rect, 0.0, stroke, egui::StrokeKind::Inside);
        }
        request
    }

    #[cfg(test)]
    pub fn names(&self) -> Vec<&str> {
        self.list.iter().map(|(_, name)| name.as_str()).collect()
    }
}

/// Lets the next keys go to the list, and not move the focus.
pub fn focus(ctx: &egui::Context) {
    let id = egui::Id::unique(LIST);
    let all = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
    ctx.memory_mut(|m| {
        m.request_focus(id);
        m.set_focus_lock_filter(id, all);
    });
}

pub fn is_focused(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.has_focus(egui::Id::unique(LIST)))
}

fn show_row(ui: &mut Ui, name: &str, is_active: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let painter = ui.painter();
    let c = layout::colours(ui.ctx());
    if is_active {
        painter.rect_filled(rect, 0.0, c.active);
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, c.grey(0x26));
    }
    let left = rect.left() + 11.0;
    Icon::Difficulty.paint(painter, pos2(left, rect.center().y), c.dim);
    let colour = if is_active { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
    let mut job =
        egui::text::LayoutJob::simple_singleline(name.to_string(), FontId::proportional(13.0), colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - left - 16.0).max(10.0));
    let galley = painter.layout_job(job);
    let (is_cut, height) = (galley.elided, galley.size().y);
    painter.galley(pos2(left + 12.0, rect.center().y - height / 2.0), galley, colour);
    if is_cut { response.on_hover_text(name) } else { response }
}
