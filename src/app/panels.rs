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
        let c = layout::colours(ui.ctx());
        let (normal, sunken) = (c.background, c.sunken);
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
            self.region(ui, &layout::TIMELINE, None, normal, FLAT, Self::top);
            self.region(ui, &layout::SEEK, None, normal, ROW, Self::bottom);
            if self.settings.panel_open {
                let size = self.settings.panel_size;
                let rect = self.lower_panel(ui, size as f32);
                self.remember_size(ui, rect.height(), |s| &mut s.panel_size);
            }
            self.region(ui, &layout::TOOLS, None, normal, FLAT, Self::tools);
            self.region(ui, &layout::TOGGLES, None, normal, FLAT, Self::toggles);
        }
        // The playfield is dark in both themes, as skins expect.
        let is_dark = c.is_dark || self.tab.editor.is_some();
        let page = if is_dark { Color32::from_gray(12) } else { c.field };
        let central = egui::CentralPanel::default().frame(egui::Frame::new().fill(page));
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
            let hint = match self.settings.keys.text(&Action::Open) {
                key if key.is_empty() => "Choose a map on the left".into(),
                key => format!("Choose a map on the left, or press {key}"),
            };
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
        let hint = self.settings.keys.hint("Hide the explorer", &Action::Explorer);
        match self.explorer.show(ui, active.as_deref(), &hint) {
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
        for shortcut in self.settings.keys.shortcuts(&Action::SearchSongs) {
            shortcut.consume(ctx);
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
                    let c = layout::colours(ui.ctx());
                    let colour = if response.hovered() { c.strong } else { c.text };
                    Icon::Lines.paint(ui.painter(), rect.center(), colour);
                    if response
                        .on_hover_text(self.settings.keys.hint("Show the explorer", &Action::Explorer))
                        .clicked()
                    {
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
        let panel =
            layout::PANEL.panel(Some(size), layout::colours(ui.ctx()).sunken, Margin::symmetric(8, 4));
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
        let keys = &self.settings.keys;
        // As high as the buttons on the right, and in the middle like them.
        ui.add_space((ui.available_height() - TITLE_BUTTON.y) / 2.0);
        ui.spacing_mut().interact_size.y = TITLE_BUTTON.y;
        egui::MenuBar::new().ui(ui, |ui| {
            let mut item = |ui: &mut egui::Ui, text: &str, value: Action| {
                let shortcut = keys.text(&value);
                // Even an empty shortcut would take some room.
                let button = egui::Button::new(text);
                let button = if shortcut.is_empty() { button } else { button.shortcut_text(shortcut) };
                if ui.add(button).clicked() {
                    action = Some(value);
                    ui.close();
                }
            };
            ui.menu_button("File", |ui| {
                item(ui, "Open…", Action::Open);
                item(ui, "Import .osz…", Action::Import);
                item(ui, "Search songs", Action::SearchSongs);
                item(ui, "Save", Action::Save);
                item(ui, "Close tab", Action::CloseTab);
                ui.separator();
                item(ui, "New beatmap…", Action::NewMap);
                item(ui, "New difficulty…", Action::NewDifficulty);
                ui.separator();
                item(ui, "Set background image…", Action::SetBackground);
                item(ui, "Export as .osz", Action::Export);
                item(ui, "Open folder", Action::ShowFolder);
            });
            ui.menu_button("Edit", |ui| {
                item(ui, "Undo", Action::Undo);
                item(ui, "Redo", Action::Redo);
                ui.separator();
                item(ui, "Cut", Action::Cut);
                item(ui, "Copy", Action::Copy);
                if ui.add(egui::Button::new("Paste").shortcut_text("Ctrl+V")).clicked() {
                    paste = true;
                    ui.close();
                }
                item(ui, "Clone", Action::Clone);
                ui.separator();
                item(ui, "Select all", Action::SelectAll);
                item(ui, "Delete", Action::Delete);
                ui.separator();
                item(ui, "Reverse selection", Action::Reverse);
                item(ui, "Flip horizontally", Action::Transform(Transform::FlipHorizontally));
                item(ui, "Flip vertically", Action::Transform(Transform::FlipVertically));
                item(ui, "Rotate 90° clockwise", quarter_turn(90.0));
                item(ui, "Rotate 90° anticlockwise", quarter_turn(-90.0));
                let (rotate, scale) = (transform_window::Kind::Rotate, transform_window::Kind::Scale);
                item(ui, "Rotate by…", Action::TransformBy(rotate));
                item(ui, "Scale by…", Action::TransformBy(scale));
                ui.separator();
                let (polygon, stream) = (generate_window::Kind::Polygon, generate_window::Kind::Stream);
                item(ui, "Create polygon circles…", Action::Generate(polygon));
                item(ui, "Convert slider to stream…", Action::Generate(stream));
                ui.separator();
                item(ui, "Insert break", Action::AddBreak);
                item(ui, "Remove break", Action::RemoveBreak);
                item(ui, "Reset breaks", Action::ResetBreaks);
            });
            ui.menu_button("View", |ui| {
                item(ui, "Explorer", Action::Explorer);
                item(ui, "AiMod", Action::AiMod);
                item(ui, "Version history", Action::History);
                ui.separator();
                item(ui, "Text of this difficulty", Action::ShowText);
                ui.separator();
                for (text, steps) in [("Zoom timeline in", 1), ("Zoom timeline out", -1)] {
                    if ui.add(egui::Button::new(text).shortcut_text("Alt+wheel")).clicked() {
                        zoom = steps;
                    }
                }
            });
            // Without the keys behind it, which would take room in the bar.
            let setup = ui.button("Song setup").on_hover_text(keys.hint("Song setup", &Action::SetupWindow));
            let opens_setup = setup.clicked();
            ui.menu_button("Timing", |ui| {
                item(ui, "Timing and control points", Action::TimingWindow);
                ui.separator();
                item(ui, "Add red line", Action::AddTimingPoint(true));
                item(ui, "Add green line", Action::AddTimingPoint(false));
                item(ui, "Delete current line", Action::DeleteTimingPoint);
                ui.separator();
                item(ui, "Add bookmark", Action::AddBookmark);
                item(ui, "Remove nearest bookmark", Action::RemoveBookmark);
                ui.separator();
                item(ui, "Set preview point", Action::SetPreviewPoint);
            });
            let settings = ui.selectable_label(self.settings_window.open, "Settings");
            if settings.on_hover_text(keys.hint("Settings", &Action::Settings)).clicked() {
                self.settings_window.open = !self.settings_window.open;
            }
            if opens_setup {
                action = Some(Action::SetupWindow);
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
        let mut job =
            egui::text::LayoutJob::simple_singleline(name.clone(), font, layout::colours(ui.ctx()).text);
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - left).max(1.0));
        let galley = ui.painter().layout_job(job);
        let (area, size) = (ui.max_rect(), galley.size());
        let x = (area.center().x - size.x / 2.0).min(right - size.x).max(left);
        let at = egui::pos2(x, area.center().y - size.y / 2.0);
        if galley.elided {
            let rect = Rect::from_min_size(at, size);
            ui.interact(rect, egui::Id::unique("title"), Sense::hover()).on_hover_text(name);
        }
        ui.painter().galley(at, galley, layout::colours(ui.ctx()).text);
    }

    /// AiMod, export and folder, from right to left.
    fn title_buttons(&self, ui: &mut egui::Ui) -> Option<Action> {
        let (has_map, has_tab) = (self.tab.editor.is_some(), self.tabs.active().is_some());
        let (count, has_error) = if has_map { self.aimod.count(&self.settings) } else { (0, false) };
        let is_open = has_map && self.settings.panel_open && !self.settings.panel_history;
        let aimod = format!("{}: find common mistakes", crate::aimod::title(count));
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
            let c = layout::colours(ui.ctx());
            if on {
                painter.rect_filled(rect, 3.0, c.active);
            } else if enabled && response.hovered() {
                painter.rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let colour = match (enabled, on || response.hovered()) {
                (false, _) => c.dim.gamma_multiply(0.5),
                (true, true) => c.strong,
                (true, false) => c.text,
            };
            let is_aimod = icon == Icon::Check;
            // To the left, where the badge leaves room.
            let centre = rect.center() - egui::vec2(if is_aimod { 5.0 } else { 0.0 }, 0.0);
            icon.paint(painter, centre, colour);
            if is_aimod && count > 0 {
                badge(painter, centre + egui::vec2(9.0, -4.0), count, has_error);
            }
            if response.on_hover_text(self.settings.keys.hint(hint, &value)).clicked() {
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
        self.timeline(ui, ui.available_size());
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (tool, icon, name) in [
            (Tool::Select, Icon::Select, "Select"),
            (Tool::Circle, Icon::Circle, "Circle"),
            (Tool::Slider, Icon::Slider, "Slider"),
            (Tool::Spinner, Icon::Spinner, "Spinner"),
        ] {
            let (keys, action) = (&self.settings.keys, Action::Tool(tool));
            let key = &keys.text(&action);
            let face = Face { on: self.tab.tool == tool, warn: false, icon: Some(icon), text: "", key };
            if face.show(ui, 44.0).on_hover_text(keys.hint(name, &action)).clicked() {
                self.run(Action::Tool(tool), ui.ctx());
            }
        }
    }

    fn toggles(&mut self, ui: &mut egui::Ui) {
        const SPACES: f32 = 2.0 * 9.0;
        ui.spacing_mut().item_spacing.y = 0.0;
        // Nine buttons share the height, so that they also fit above the open panel.
        let colours = self.tab.editor.as_ref().map_or(0, |e| e.combo_colours().len());
        // Smaller if the open panel leaves little room.
        let dot = if ui.available_height() < 360.0 { 16.0 } else { 22.0 };
        let height =
            ((ui.available_height() - SPACES - dots_height(colours, dot)) / 9.0).clamp(20.0, 40.0).floor();
        let area = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden);
        area.show(ui, |ui| self.toggle_buttons(ui, height, dot));
    }

    fn toggle_buttons(&mut self, ui: &mut egui::Ui, height: f32, dot: f32) {
        let combo = self.tab.editor.as_ref().map_or(self.tab.new_combo, |e| {
            let mut selected = e.selected_objects().peekable();
            if selected.peek().is_none() { self.tab.new_combo } else { selected.all(|o| o.new_combo) }
        });
        let hitsounds = self.tab.editor.as_ref().map(Editor::current_hitsounds).unwrap_or_default();
        let all = |a| !hitsounds.is_empty() && hitsounds.iter().all(|h| h.has(a));
        for (on, text, name, action) in [
            (combo, "New combo", "New combo", Action::NewCombo),
            (all(Addition::Whistle), "Whistle", "Whistle", Action::Addition(Addition::Whistle)),
            (all(Addition::Finish), "Finish", "Finish", Action::Addition(Addition::Finish)),
            (all(Addition::Clap), "Clap", "Clap", Action::Addition(Addition::Clap)),
            (self.grid_snap, "Grid snap", "Grid snap", Action::GridSnap),
            (self.distance_snap, "Distance", "Distance snap", Action::DistanceSnap),
            (self.locked, "Lock notes", "Lock notes", Action::LockNotes),
        ] {
            if action == Action::GridSnap {
                divider(ui);
            }
            let warn = self.tab.snaps_outside && action == Action::DistanceSnap;
            let keys = &self.settings.keys;
            let face = Face { on, warn, icon: None, text, key: &keys.text(&action) };
            if face.show(ui, height).on_hover_text(keys.hint(name, &action)).clicked() {
                self.run(action.clone(), ui.ctx());
            }
            if action == Action::NewCombo {
                self.combo_colours(ui, dot);
            }
        }
        divider(ui);
        self.sample_set(ui, Part::Normal, "Sample set", "Sample set", height);
        self.sample_set(ui, Part::Additions, "Additions", "Sample set of additions", height);
    }

    /// The map's combo colours, to choose one for the selected combos or the next one.
    fn combo_colours(&mut self, ui: &mut egui::Ui, row: f32) {
        let Some(editor) = &self.tab.editor else { return };
        let colours = editor.combo_colours();
        let height = dots_height(colours.len(), row);
        if height == 0.0 {
            return;
        }
        let has_selection = !editor.selection().is_empty();
        let current = if has_selection {
            editor.selected_colour()
        } else {
            self.tab.new_combo.then(|| editor.next_colour.unwrap_or(editor.following_colour()))
        };
        let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
        let mut chosen = None;
        let c = layout::colours(ui.ctx());
        for (i, rgb) in colours.iter().enumerate() {
            let in_row = (colours.len() - i / DOTS * DOTS).min(DOTS);
            let left = area.center().x - in_row as f32 * DOT_WIDTH / 2.0;
            let corner = egui::vec2((i % DOTS) as f32 * DOT_WIDTH, 2.0 + (i / DOTS) as f32 * row);
            let rect = Rect::from_min_size(egui::pos2(left, area.top()) + corner, egui::vec2(DOT_WIDTH, row));
            let response = ui.interact(rect, egui::Id::unique(("combo colour", i)), Sense::click());
            let is_current = current == Some(i);
            let painter = ui.painter();
            let radius = row / 2.0 - if response.hovered() { 3.0 } else { 4.0 };
            // The outline keeps colours apart that are close to the background.
            painter.circle(rect.center(), radius, colour(*rgb), (1.0, c.veil(170)));
            if is_current {
                painter.circle_stroke(rect.center(), row / 2.0 - 1.0, (2.0, c.strong));
            }
            let what = if has_selection {
                "Colour of the selected combo. The combos after it shift too"
            } else {
                "Start a new combo in this colour with the next object"
            };
            let mut hint = self.settings.keys.hint(what, &Action::NextComboColour);
            if !editor.has_own_colours() {
                hint += "\nThis map has no colours of its own, so players see those of their skin.";
            }
            if response.on_hover_text(hint).clicked() {
                chosen = Some(i);
            }
        }
        if let Some(i) = chosen {
            self.run(Action::ComboColour(i), ui.ctx());
        }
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
        let keys = choices.map(|c| Action::SampleSet(part, c.1));
        let response = face.show(ui, height).on_hover_text(self.settings.keys.hint_all(hint, &keys));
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
        let (mut speed, mods) = (self.speed, self.mods);
        let mut volume = Ok(false);
        let playing = self.is_playing();
        let keys = &self.settings.keys;
        let speed_hint =
            keys.hint_all("Playback speed", &[Action::NudgeOrBookmark(0, -1), Action::NudgeOrBookmark(0, 1)]);
        let (play, symbol) = if playing { ("Pause", Icon::Pause) } else { ("Play", Icon::Play) };
        let play_hint = keys.hint(play, &Action::TogglePlay);
        let volume_hint = keys.hint_all("Volume", &[Action::ChangeVolume(5), Action::ChangeVolume(-5)]);
        // From right to left.
        let mod_buttons = [
            (Mod::Hidden, "HD", "Hidden: objects fade out before their time"),
            (Mod::HardRock, "HR", "Hard Rock: CS x1.3, AR x1.4 and upside down"),
            (Mod::Easy, "EZ", "Easy: half of CS and AR"),
        ]
        .map(|(which, name, hint)| {
            let hint = keys.hint(hint, &Action::Mod(which));
            (which, name, format!("{hint}\nOnly changes how maps are shown, not the file."))
        });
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
            let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 24.0), Sense::click());
            let visuals = ui.style().interact(&response);
            ui.painter().rect_filled(rect, 2.0, visuals.weak_bg_fill);
            symbol.paint(ui.painter(), rect.center(), visuals.text_color());
            if response.on_hover_text(play_hint).clicked() {
                action = Some(Action::TogglePlay);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                // Stays open while the sliders are used.
                let config = egui::containers::menu::MenuConfig::new()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                let button = egui::containers::menu::MenuButton::new("Volume").config(config);
                let (response, shown) = button.ui(ui, |ui| self.settings.show_volume(ui));
                response.on_hover_text(volume_hint);
                volume = shown.map_or(Ok(false), |s| s.inner);
                speed = speed_bar::show(ui, speed, &speed_hint).unwrap_or(speed);
                ui.add_space(2.0);
                ui.spacing_mut().item_spacing.x = 2.0;
                for (which, name, hint) in mod_buttons {
                    let text = RichText::new(name).size(11.5);
                    let button = egui::Button::selectable(mods.has(which), text);
                    if ui.add(button.min_size(egui::vec2(27.0, 22.0))).on_hover_text(hint).clicked() {
                        action = Some(Action::Mod(which));
                    }
                }
                ui.spacing_mut().item_spacing.x = 4.0;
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

/// Combo colours in one row, and the width in which each can be clicked.
const DOTS: usize = 2;
const DOT_WIDTH: f32 = 30.0;

/// The height of the combo colours. A single one leaves nothing to choose.
fn dots_height(colours: usize, row: f32) -> f32 {
    if colours < 2 { 0.0 } else { colours.div_ceil(DOTS) as f32 * row + 4.0 }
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
    ui.painter().hline(
        rect.shrink2(egui::vec2(8.0, 0.0)).x_range(),
        rect.center().y,
        (1.0, layout::colours(ui.ctx()).line),
    );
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
        let c = layout::colours(ui.ctx());
        let inner = rect.shrink2(egui::vec2(3.0, 1.0));
        if self.on {
            painter.rect_filled(inner, 3.0, c.active);
        } else if response.hovered() {
            painter.rect_filled(inner, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        let colour = match (self.warn, self.on) {
            (true, _) => ui.visuals().error_fg_color,
            (_, true) => c.strong,
            _ => c.text,
        };
        let key_colour = if self.on { c.grey(200) } else { c.dim };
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
