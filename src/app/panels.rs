//! The regions around the playfield. `docs/v2-layout.toml` defines them.

use super::*;
use crate::layout::{self, Region};
use crate::ui::explorer;
use crate::ui::icons::Icon;
use egui::{Align, Layout, Margin, RichText};

const FLAT: Margin = Margin::ZERO;
const ROW: Margin = Margin::symmetric(8, 0);

impl App {
    /// Draws everything except windows and dialogs.
    pub(super) fn regions(&mut self, ui: &mut egui::Ui) {
        self.drawn.0.clear();
        let (normal, sunken) = (layout::BACKGROUND, layout::SUNKEN);
        self.region(ui, &layout::MENU, None, normal, ROW, Self::menu);
        self.region(ui, &layout::STATUS, None, normal, ROW, Self::status);
        if self.settings.explorer_open {
            let size = self.settings.explorer_size;
            let rect = self.region(
                ui,
                &layout::EXPLORER,
                Some(size as f32),
                sunken,
                Margin::same(2),
                Self::explorer,
            );
            self.remember_size(ui, rect.width(), |s| &mut s.explorer_size);
        }
        self.region(ui, &layout::TABS, None, sunken, FLAT, Self::tab_row);
        if self.tab.editor.is_some() {
            self.region(ui, &layout::TIMELINE, None, normal, ROW, Self::top);
            self.region(ui, &layout::SEEK, None, normal, ROW, Self::bottom);
            if self.settings.panel_open {
                let size = self.settings.panel_size;
                let rect = self.lower_panel(ui, size as f32);
                self.remember_size(ui, rect.height(), |s| &mut s.panel_size);
            }
            self.region(ui, &layout::TOOLS, None, normal, FLAT, Self::tools);
            self.region(ui, &layout::TOGGLES, None, normal, FLAT, Self::toggles);
        }
        let central = egui::CentralPanel::default().frame(egui::Frame::NONE);
        let rect = central.show(ui, |ui| self.centre(ui)).response.rect;
        self.drawn.0.push((layout::PLAYFIELD, rect));
    }

    fn region(
        &mut self,
        ui: &mut egui::Ui,
        region: &Region,
        size: Option<f32>,
        fill: Color32,
        margin: Margin,
        add: fn(&mut Self, &mut egui::Ui),
    ) -> Rect {
        let shown = region.panel(size, fill, margin).show(ui, |ui| {
            // Otherwise a short row would leave the panel smaller than defined.
            ui.set_min_size(ui.available_size());
            add(self, ui);
        });
        self.drawn.0.push((region.id, shown.response.rect));
        shown.response.rect
    }

    /// Saves the size of a region after the user dragged its edge.
    fn remember_size(&mut self, ui: &egui::Ui, size: f32, field: fn(&mut Settings) -> &mut i32) {
        let size = size.round() as i32;
        if *field(&mut self.settings) != size && !ui.input(|i| i.pointer.any_down()) {
            *field(&mut self.settings) = size;
            if let Err(e) = self.settings.save_or_explain() {
                self.message = e;
            }
        }
    }

    pub(super) fn save_settings(&mut self) {
        if let Err(e) = self.settings.save_or_explain() {
            self.message = e;
        }
    }

    fn centre(&mut self, ui: &mut egui::Ui) {
        if self.tab.editor.is_some() {
            self.playfield(ui);
        } else if let Some(file) = self.tabs.active_file() {
            file.show(ui, self.settings.volume());
        } else {
            let hint = "Choose a map on the left, or press Ctrl+O";
            let font = egui::FontId::proportional(18.0);
            let centre = ui.max_rect().center();
            ui.painter().text(centre, egui::Align2::CENTER_CENTER, hint, font, Color32::GRAY);
        }
        if self.tab.editor.is_none() {
            (self.playfield_area, self.timeline_area, self.seek_area) = (Rect::ZERO, Rect::ZERO, Rect::ZERO);
            if let Some(sliders) = &self.sliders {
                sliders.release_all(ui.painter(), ui.max_rect());
            }
        }
    }

    /// Whether the mouse is over something that has its own use for the wheel.
    pub(super) fn is_wheel_taken(&self, at: Option<Pos2>) -> bool {
        let regions = [&layout::EXPLORER, &layout::PANEL, &layout::TABS, &layout::MENU];
        let is_in = |r: &Region, at| self.drawn.get(r.id).is_some_and(|rect| rect.contains(at));
        at.is_some_and(|at| regions.iter().any(|r| is_in(r, at)))
    }

    // --- Around the tabs ---

    fn explorer(&mut self, ui: &mut egui::Ui) {
        let active = self.tabs.active().map(|t| t.path.clone());
        match self.explorer.show(ui, active.as_deref()) {
            Some(explorer::Request::Open { path, keep }) => self.explorer_request = Some((path, keep, false)),
            Some(explorer::Request::OpenAsText(path)) => self.explorer_request = Some((path, false, true)),
            Some(explorer::Request::ShowFolder(path)) => self.show_folder(&path),
            Some(explorer::Request::Hide) => self.toggle_explorer(),
            None => {}
        }
    }

    pub(super) fn toggle_explorer(&mut self) {
        self.settings.explorer_open = !self.settings.explorer_open;
        self.save_settings();
    }

    /// Shows the explorer if it is hidden, and lets the next keys go to its filter.
    pub(super) fn search_songs(&mut self, ctx: &egui::Context) {
        // A text field would use some of them. Ctrl+K deletes the rest of its line.
        for key in [egui::Key::F, egui::Key::K] {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, key));
        }
        if !self.settings.explorer_open {
            self.toggle_explorer();
        }
        self.explorer.focus_filter(ctx);
    }

    /// Shows or hides the lower panel, or changes what is in it.
    pub(super) fn toggle_panel(&mut self, history: bool) {
        let shown = self.settings.panel_open && self.settings.panel_history == history;
        (self.settings.panel_open, self.settings.panel_history) = (!shown, history);
        self.save_settings();
    }

    /// Opens a folder in the file manager.
    pub(super) fn show_folder(&mut self, path: &Path) {
        let folder = if path.is_dir() { Some(path) } else { path.parent() };
        let Some(folder) = folder else { return };
        let mut command = std::process::Command::new("xdg-open");
        command.arg(folder);
        if let Err(e) = crate::start(command) {
            self.message = format!("The folder cannot be opened: {e}");
        }
    }

    fn tab_row(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let tabs = ui.max_rect();
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(tabs).layout(Layout::left_to_right(Align::Min)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if !self.settings.explorer_open {
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(30.0, tabs.height()), Sense::click());
                    let colour = if response.hovered() { Color32::WHITE } else { layout::TEXT };
                    Icon::Lines.paint(ui.painter(), rect.center(), colour);
                    if response.on_hover_text("Show the explorer (Ctrl+Shift+E)").clicked() {
                        action = Some(Action::Explorer);
                    }
                }
                self.tab_bar(ui);
            },
        );
        if let Some(action) = action {
            self.run(action, ui.ctx());
        }
    }

    fn lower_panel(&mut self, ui: &mut egui::Ui, size: f32) -> Rect {
        // The playfield always keeps some room.
        let (low, high) = layout::PANEL.resizable.unwrap_or_default();
        let high = (ui.available_height() - 140.0).clamp(low, high);
        let panel = layout::PANEL.panel(Some(size), layout::SUNKEN, Margin::symmetric(8, 4));
        let shown = panel.size_range(low..=high).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            self.panel(ui);
        });
        self.drawn.0.push((layout::PANEL.id, shown.response.rect));
        shown.response.rect
    }

    fn panel(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        ui.horizontal(|ui| {
            let history = self.settings.panel_history;
            let (count, _) = self.aimod.count(&self.settings);
            if ui.selectable_label(!history, crate::aimod::title(count)).clicked() && history {
                action = Some(Action::AiMod);
            }
            if ui.selectable_label(history, "History").clicked() && !history {
                action = Some(Action::History);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Button::new("Hide").frame(false)).clicked() {
                    action = Some(if history { Action::History } else { Action::AiMod });
                }
            });
        });
        if self.settings.panel_history {
            self.history_panel(ui);
        } else {
            match self.aimod.show(ui, &mut self.settings) {
                Ok(Some(message)) => {
                    if let Some(editor) = &mut self.tab.editor {
                        editor.show(&message.objects, message.time);
                        ui.ctx().request_repaint();
                    }
                }
                Ok(None) => {}
                Err(e) => self.message = e,
            }
        }
        if let Some(action) = action {
            self.run(action, ui.ctx());
        }
    }

    // --- Menu and status bar ---

    fn menu(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let mut paste = false;
        let mut zoom = 0;
        let mut menus_end = 0.0;
        egui::MenuBar::new().ui(ui, |ui| {
            let mut item = |ui: &mut egui::Ui, text: &str, shortcut: &str, value: Action| {
                // Even an empty shortcut would take some room.
                let button = egui::Button::new(text);
                let button = if shortcut.is_empty() { button } else { button.shortcut_text(shortcut) };
                if ui.add(button).clicked() {
                    action = Some(value);
                    ui.close();
                }
            };
            ui.menu_button("File", |ui| {
                item(ui, "Open…", "Ctrl+O", Action::Open);
                item(ui, "Search songs", "Ctrl+F", Action::SearchSongs);
                item(ui, "Save", "Ctrl+S", Action::Save);
                item(ui, "Close tab", "Ctrl+W", Action::CloseTab);
                ui.separator();
                item(ui, "New beatmap…", "", Action::NewMap);
                item(ui, "New difficulty…", "", Action::NewDifficulty);
                ui.separator();
                item(ui, "Set background image…", "", Action::SetBackground);
                item(ui, "Export as .osz", "", Action::Export);
                item(ui, "Open folder", "", Action::ShowFolder);
            });
            ui.menu_button("Edit", |ui| {
                item(ui, "Undo", "Ctrl+Z", Action::Undo);
                item(ui, "Redo", "Ctrl+Y", Action::Redo);
                ui.separator();
                item(ui, "Cut", "Ctrl+X", Action::Cut);
                item(ui, "Copy", "Ctrl+C", Action::Copy);
                if ui.add(egui::Button::new("Paste").shortcut_text("Ctrl+V")).clicked() {
                    paste = true;
                    ui.close();
                }
                item(ui, "Clone", "Ctrl+D", Action::Clone);
                ui.separator();
                item(ui, "Select all", "Ctrl+A", Action::SelectAll);
                item(ui, "Delete", "Delete", Action::Delete);
                ui.separator();
                item(ui, "Reverse selection", "Ctrl+G", Action::Reverse);
                item(ui, "Flip horizontally", "Ctrl+H", Action::Transform(Transform::FlipHorizontally));
                item(ui, "Flip vertically", "Ctrl+J", Action::Transform(Transform::FlipVertically));
                item(ui, "Rotate 90° clockwise", "Ctrl+.", quarter_turn(90.0));
                item(ui, "Rotate 90° anticlockwise", "Ctrl+,", quarter_turn(-90.0));
                let (rotate, scale) = (transform_window::Kind::Rotate, transform_window::Kind::Scale);
                item(ui, "Rotate by…", "Ctrl+Shift+R", Action::TransformBy(rotate));
                item(ui, "Scale by…", "Ctrl+Shift+S", Action::TransformBy(scale));
                ui.separator();
                let (polygon, stream) = (generate_window::Kind::Polygon, generate_window::Kind::Stream);
                item(ui, "Create polygon circles…", "Ctrl+Shift+D", Action::Generate(polygon));
                item(ui, "Convert slider to stream…", "Ctrl+Shift+F", Action::Generate(stream));
                ui.separator();
                item(ui, "Insert break", "", Action::AddBreak);
                item(ui, "Remove break", "", Action::RemoveBreak);
                item(ui, "Reset breaks", "", Action::ResetBreaks);
            });
            ui.menu_button("View", |ui| {
                item(ui, "Explorer", "Ctrl+Shift+E", Action::Explorer);
                item(ui, "AiMod", "Ctrl+Shift+A", Action::AiMod);
                item(ui, "Version history", "Ctrl+Shift+H", Action::History);
                ui.separator();
                item(ui, "Text of this difficulty", "", Action::ShowText);
                ui.separator();
                for (text, steps) in [("Zoom timeline in", 1), ("Zoom timeline out", -1)] {
                    if ui.add(egui::Button::new(text).shortcut_text("Alt+wheel")).clicked() {
                        zoom = steps;
                    }
                }
            });
            item(ui, "Song setup", "", Action::SetupWindow);
            ui.menu_button("Timing", |ui| {
                item(ui, "Timing and control points", "F6", Action::TimingWindow);
                ui.separator();
                item(ui, "Add red line", "Ctrl+P", Action::AddTimingPoint(true));
                item(ui, "Add green line", "Ctrl+Shift+P", Action::AddTimingPoint(false));
                item(ui, "Delete current line", "Ctrl+I", Action::DeleteTimingPoint);
                ui.separator();
                item(ui, "Add bookmark", "Ctrl+B", Action::AddBookmark);
                item(ui, "Remove nearest bookmark", "Ctrl+Shift+B", Action::RemoveBookmark);
                ui.separator();
                item(ui, "Set preview point", "", Action::SetPreviewPoint);
            });
            if ui.selectable_label(self.settings_window.open, "Editor settings").clicked() {
                self.settings_window.open = !self.settings_window.open;
            }
            menus_end = ui.cursor().left();
        });
        let area = ui.max_rect();
        let layout = Layout::right_to_left(Align::Center);
        let buttons = ui.scope_builder(egui::UiBuilder::new().max_rect(area).layout(layout), |ui| {
            let chosen = self.title_buttons(ui);
            action = chosen.or(action.take());
            ui.min_rect().left()
        });
        self.title(ui, menus_end + 16.0, buttons.inner - 16.0);
        self.zoom_timeline(zoom);
        if paste {
            self.keys.request_paste(ui.ctx());
        }
        if let Some(action) = action {
            self.run(action, ui.ctx());
        }
    }

    /// The song and difficulty, in the middle of the window if there is room.
    fn title(&self, ui: &mut egui::Ui, left: f32, right: f32) {
        let Some(editor) = &self.tab.editor else { return };
        let get = |key| editor.map().get("Metadata", key).unwrap_or("");
        let name = format!("{} - {} [{}]", get("Artist"), get("Title"), get("Version"));
        let font = egui::FontId::proportional(13.0);
        let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), font, layout::TEXT);
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - left).max(1.0));
        let galley = ui.painter().layout_job(job);
        let (area, size) = (ui.max_rect(), galley.size());
        let x = (area.center().x - size.x / 2.0).min(right - size.x).max(left);
        let at = egui::pos2(x, area.center().y - size.y / 2.0);
        if galley.elided {
            let rect = Rect::from_min_size(at, size);
            ui.interact(rect, egui::Id::unique("title"), Sense::hover()).on_hover_text(name);
        }
        ui.painter().galley(at, galley, layout::TEXT);
    }

    /// AiMod, export and folder, from right to left.
    fn title_buttons(&self, ui: &mut egui::Ui) -> Option<Action> {
        let (has_map, has_tab) = (self.tab.editor.is_some(), self.tabs.active().is_some());
        let (count, has_error) = if has_map { self.aimod.count(&self.settings) } else { (0, false) };
        let is_open = has_map && self.settings.panel_open && !self.settings.panel_history;
        let aimod = format!("{}: find common mistakes (Ctrl+Shift+A)", crate::aimod::title(count));
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut action = None;
        for (icon, hint, value, enabled, on) in [
            (Icon::Folder, "Open the folder in the file manager", Action::ShowFolder, has_tab, false),
            (Icon::Export, "Export as .osz", Action::Export, has_map, false),
            (Icon::Check, aimod.as_str(), Action::AiMod, has_map, is_open),
        ] {
            let (rect, _) = ui.allocate_exact_size(TITLE_BUTTON, Sense::hover());
            let sense = if enabled { Sense::click() } else { Sense::hover() };
            let response = ui.interact(rect, egui::Id::unique(("title button", icon as u8)), sense);
            let painter = ui.painter();
            if on {
                painter.rect_filled(rect, 3.0, layout::ACTIVE);
            } else if enabled && response.hovered() {
                painter.rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let colour = match (enabled, on || response.hovered()) {
                (false, _) => layout::DIM.gamma_multiply(0.5),
                (true, true) => Color32::WHITE,
                (true, false) => layout::TEXT,
            };
            let is_aimod = icon == Icon::Check;
            // To the left, where the badge leaves room.
            let centre = rect.center() - egui::vec2(if is_aimod { 5.0 } else { 0.0 }, 0.0);
            icon.paint(painter, centre, colour);
            if is_aimod && count > 0 {
                badge(painter, centre + egui::vec2(9.0, -4.0), count, has_error);
            }
            if response.on_hover_text(hint).clicked() {
                action = Some(value);
            }
        }
        action
    }

    /// What the status bar says about the selection, with the colour of the combo.
    pub(super) fn selection_text(&self, editor: &Editor) -> (String, Option<Color32>) {
        let mut selected = editor.selected_objects();
        let (Some(o), None) = (selected.next(), selected.next()) else {
            let count = editor.selection().len();
            return (if count > 0 { format!("{count} selected") } else { String::new() }, None);
        };
        let shown = self.previews().and_then(|p| p.get(o.id)).map_or(o, |p| &p.object);
        let mut text = format!("x {}  y {}  {}", shown.pos.x, shown.pos.y, timestamp(f64::from(shown.time)));
        let mut tint = None;
        if let Some((_, d)) = editor.objects().find(|(other, _)| other.id == o.id) {
            text += &format!("  Combo {}", d.combo.number);
            tint = Some(colour(editor.colour(d.combo)));
        }
        if let Some(s) = shown.slider() {
            text += &format!("  Length {:.1}  Repeats {}", s.length, s.slides - 1);
            match editor.selected_edges() {
                Some(Edges::AtHead) => text += "  All at the head",
                Some(Edges::AtTail) => text += "  All at the tail",
                Some(Edges::One(0)) => text += "  Head",
                Some(Edges::One(e)) if e == s.slides.max(1) as usize => text += "  End",
                Some(Edges::One(e)) => text += &format!("  Repeat {e}"),
                None => {}
            }
        }
        (text, tint)
    }

    // --- Around the playfield ---

    fn top(&mut self, ui: &mut egui::Ui) {
        let height = ui.available_height();
        ui.horizontal(|ui| {
            const SNAP_WIDTH: f32 = 130.0;
            let width = (ui.available_width() - SNAP_WIDTH).max(50.0);
            self.timeline(ui, egui::vec2(width, height));
            let Some(editor) = &mut self.tab.editor else { return };
            ui.vertical(|ui| {
                ui.add_space(6.0);
                // As in stable, Alt turns it into the slider for distance snap.
                let modifiers = ui.input(|i| i.modifiers);
                if modifiers.alt {
                    ui.label(format!("Distance {:.2}x", editor.spacing()));
                    let mut spacing = editor.spacing();
                    let slider = egui::Slider::new(&mut spacing, SPACING_RANGE)
                        .show_value(false)
                        // Otherwise showing it would change a value outside the range.
                        .clamping(egui::SliderClamping::Never);
                    if ui.add(slider).changed() {
                        let digits = if modifiers.shift { 100.0 } else { 10.0 };
                        editor.set_spacing((spacing * digits).round() / digits);
                    }
                    return;
                }
                ui.label(format!("Beat snap 1/{}", editor.divisor));
                let mut i = DIVISORS.iter().position(|&d| d == editor.divisor).unwrap_or(3);
                let slider = egui::Slider::new(&mut i, 0..=DIVISORS.len() - 1).show_value(false);
                if ui.add(slider).changed() {
                    editor.divisor = DIVISORS[i];
                }
            });
        });
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (tool, icon, name, key) in [
            (Tool::Select, Icon::Select, "Select", "1"),
            (Tool::Circle, Icon::Circle, "Circle", "2"),
            (Tool::Slider, Icon::Slider, "Slider", "3"),
            (Tool::Spinner, Icon::Spinner, "Spinner", "4"),
        ] {
            let face = Face { on: self.tab.tool == tool, warn: false, icon: Some(icon), text: "", key };
            if face.show(ui, 44.0).on_hover_text(format!("{name} ({key})")).clicked() {
                self.run(Action::Tool(tool), ui.ctx());
            }
        }
    }

    fn toggles(&mut self, ui: &mut egui::Ui) {
        const SPACES: f32 = 2.0 * 9.0;
        ui.spacing_mut().item_spacing.y = 0.0;
        // Nine buttons share the height, so that they also fit above the open panel.
        let height = ((ui.available_height() - SPACES) / 9.0).clamp(20.0, 40.0).floor();
        let area = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden);
        area.show(ui, |ui| self.toggle_buttons(ui, height));
    }

    fn toggle_buttons(&mut self, ui: &mut egui::Ui, height: f32) {
        let combo = self.tab.editor.as_ref().map_or(self.tab.new_combo, |e| {
            let mut selected = e.selected_objects().peekable();
            if selected.peek().is_none() { self.tab.new_combo } else { selected.all(|o| o.new_combo) }
        });
        let hitsounds = self.tab.editor.as_ref().map(Editor::current_hitsounds).unwrap_or_default();
        let all = |a| !hitsounds.is_empty() && hitsounds.iter().all(|h| h.has(a));
        for (on, text, name, key, action) in [
            (combo, "New combo", "New combo", "Q", Action::NewCombo),
            (all(Addition::Whistle), "Whistle", "Whistle", "W", Action::Addition(Addition::Whistle)),
            (all(Addition::Finish), "Finish", "Finish", "E", Action::Addition(Addition::Finish)),
            (all(Addition::Clap), "Clap", "Clap", "R", Action::Addition(Addition::Clap)),
            (self.grid_snap, "Grid snap", "Grid snap", "T", Action::GridSnap),
            (self.distance_snap, "Distance", "Distance snap", "Y", Action::DistanceSnap),
            (self.locked, "Lock notes", "Lock notes", "L", Action::LockNotes),
        ] {
            if action == Action::GridSnap {
                divider(ui);
            }
            let warn = self.tab.snaps_outside && action == Action::DistanceSnap;
            let face = Face { on, warn, icon: None, text, key };
            if face.show(ui, height).on_hover_text(format!("{name} ({key})")).clicked() {
                self.run(action, ui.ctx());
            }
        }
        divider(ui);
        self.sample_set(ui, Part::Normal, "Sample set", "Sample set (Shift+Q W E R)", height);
        self.sample_set(
            ui,
            Part::Additions,
            "Additions",
            "Sample set of additions (Ctrl+Q E R, Ctrl+Shift+W for normal)",
            height,
        );
    }

    fn sample_set(&mut self, ui: &mut egui::Ui, part: Part, name: &str, hint: &str, height: f32) {
        let Some(editor) = &self.tab.editor else { return };
        let mut sets = editor.current_hitsounds().into_iter().map(|h| h.sample_set(part));
        let first = sets.next().unwrap_or(0);
        let current = sets.all(|s| s == first).then_some(SampleSet::from_number(first));
        let choices = [
            ("Auto", None),
            ("Normal", Some(SampleSet::Normal)),
            ("Soft", Some(SampleSet::Soft)),
            ("Drum", Some(SampleSet::Drum)),
        ];
        let value = choices.iter().find(|c| current == Some(c.1)).map_or("Mixed", |c| c.0);
        let face = Face { on: false, warn: false, icon: None, text: name, key: value };
        let response = face.show(ui, height).on_hover_text(hint);
        let mut chosen = None;
        egui::Popup::menu(&response).show(|ui| {
            for (text, set) in choices {
                if ui.selectable_label(current == Some(set), text).clicked() {
                    chosen = Some(set);
                }
            }
        });
        if let Some(set) = chosen {
            self.run(Action::SampleSet(part, set), ui.ctx());
        }
    }

    fn bottom(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let mut speed = self.speed;
        let mut volume = Ok(false);
        let playing = self.is_playing();
        let Some(editor) = &mut self.tab.editor else { return };
        ui.horizontal_centered(|ui| {
            // Everything here has a constant width, so that the seek bar does not change its size.
            let text = RichText::new(timestamp(editor.time)).monospace().size(15.0);
            let time = ui.add(egui::Label::new(text).selectable(false).sense(Sense::click()));
            let percent = editor.time / editor.length().max(1.0) * 100.0;
            let time = time.on_hover_cursor(egui::CursorIcon::PointingHand);
            if time.on_hover_text(format!("{percent:.1}%. Click to copy the time.")).clicked() {
                // In the same form as Ctrl+C, but without the selected objects.
                let text = format!("{} - ", timestamp(editor.time));
                self.message = format!("Copied {}.", timestamp(editor.time));
                ui.ctx().copy_text(text);
            }
            let (icon, hint) =
                if playing { (Icon::Pause, "Pause (Space or C)") } else { (Icon::Play, "Play (Space or C)") };
            let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 24.0), Sense::click());
            let visuals = ui.style().interact(&response);
            ui.painter().rect_filled(rect, 2.0, visuals.weak_bg_fill);
            icon.paint(ui.painter(), rect.center(), visuals.text_color());
            if response.on_hover_text(hint).clicked() {
                action = Some(Action::TogglePlay);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                // Stays open while the sliders are used.
                let config = egui::containers::menu::MenuConfig::new()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                let button = egui::containers::menu::MenuButton::new("Volume").config(config);
                let (response, shown) = button.ui(ui, |ui| self.settings.show_volume(ui));
                response.on_hover_text("Alt+Up / Alt+Down");
                volume = shown.map_or(Ok(false), |s| s.inner);
                speed = speed_bar::show(ui, speed).unwrap_or(speed);
                ui.add_space(4.0);
                self.seek_area = seek_bar::show(ui, editor);
            });
        });
        if let Some(action) = action {
            self.run(action, ui.ctx());
        }
        self.apply_volume(volume);
        if speed != self.speed {
            self.set_speed(speed);
        }
    }
}

/// Width and height of the buttons beside the title.
const TITLE_BUTTON: egui::Vec2 = egui::vec2(34.0, 22.0);

fn badge(painter: &egui::Painter, centre: Pos2, count: usize, has_error: bool) {
    let text = if count > 99 { "99+".into() } else { count.to_string() };
    let (fill, colour) = if has_error {
        (Color32::from_rgb(0xd8, 0x3a, 0x3a), Color32::WHITE)
    } else {
        (Color32::from_rgb(0xf0, 0xa8, 0x30), Color32::BLACK)
    };
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(9.0), colour);
    let size = egui::vec2((galley.size().x + 6.0).max(12.0), 12.0);
    painter.rect_filled(Rect::from_center_size(centre, size), 6.0, fill);
    painter.galley(centre - galley.size() / 2.0, galley, colour);
}

fn divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(rect.shrink2(egui::vec2(8.0, 0.0)).x_range(), rect.center().y, (1.0, layout::LINE));
}

/// A button of the narrow strips, with its shortcut or value below the name.
struct Face<'a> {
    on: bool,
    warn: bool,
    icon: Option<Icon>,
    text: &'a str,
    key: &'a str,
}

impl Face<'_> {
    fn show(&self, ui: &mut egui::Ui, height: f32) -> egui::Response {
        let size = egui::vec2(ui.available_width(), height);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        // No clip area of its own: each one is sent to the graphics chip separately.
        let painter = ui.painter().clone();
        let inner = rect.shrink2(egui::vec2(3.0, 1.0));
        if self.on {
            painter.rect_filled(inner, 3.0, layout::ACTIVE);
        } else if response.hovered() {
            painter.rect_filled(inner, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        let colour = match (self.warn, self.on) {
            (true, _) => ui.visuals().error_fg_color,
            (_, true) => Color32::WHITE,
            _ => layout::TEXT,
        };
        let key_colour = if self.on { Color32::from_gray(200) } else { layout::DIM };
        let centre = rect.center();
        // Side by side if there is no room for two lines.
        let is_low = height < 30.0;
        let (at, key_at) = if is_low {
            (egui::pos2(rect.left() + 6.0, centre.y), egui::pos2(rect.right() - 5.0, centre.y))
        } else {
            (centre - egui::vec2(0.0, height * 0.16), centre + egui::vec2(0.0, height * 0.25))
        };
        let (align, key_align) = if is_low {
            (egui::Align2::LEFT_CENTER, egui::Align2::RIGHT_CENTER)
        } else {
            (egui::Align2::CENTER_CENTER, egui::Align2::CENTER_CENTER)
        };
        let mut used = Rect::NOTHING;
        match self.icon {
            Some(icon) => icon.paint(&painter, at, colour),
            None => {
                let font = egui::FontId::proportional(if is_low { 10.0 } else { 11.5 });
                used = painter.text(at, align, self.text, font, colour);
            }
        }
        let font = egui::FontId::proportional(if is_low { 9.0 } else { 10.5 });
        let key = painter.layout_no_wrap(self.key.into(), font, key_colour);
        // The name matters more if there is no room for both.
        let place = key_align.anchor_size(key_at, key.size());
        if !is_low || place.left() > used.right() + 2.0 {
            painter.galley(place.min, key, key_colour);
        }
        response
    }
}
