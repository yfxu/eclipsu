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
        self.region(ui, &layout::TOOLBAR, None, normal, ROW, Self::toolbar);
        self.region(ui, &layout::TABS, None, sunken, FLAT, Self::tab_row);
        if self.tab.editor.is_some() {
            self.region(ui, &layout::TIMELINE, None, normal, FLAT, Self::top);
            if self.settings.panel_open {
                let size = self.settings.panel_size;
                let rect = self.lower_panel(ui, size as f32);
                self.remember_size(ui, rect.height(), |s| &mut s.panel_size);
            }
            self.region(ui, &layout::SEEK, None, normal, ROW, Self::bottom);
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
        let place = self.drawn.0.len();
        let shown = region.panel(size, fill, margin).show(ui, |ui| {
            // Otherwise a short row would leave the panel smaller than defined.
            ui.set_min_size(ui.available_size());
            add(self, ui);
        });
        // Before those that are in it.
        self.drawn.0.insert(place, (region.id, shown.response.rect));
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
            let hint = match self.settings.keys.text(&Action::SearchSongs) {
                key if key.is_empty() => "Choose a map on the left".into(),
                key => format!("Choose a map on the left, or press {key} to search"),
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
        let regions = [&layout::EXPLORER, &layout::PANEL, &layout::TABS, &layout::MENU, &layout::TOOLBAR];
        let is_in = |r: &Region, at| self.drawn.get(r.id).is_some_and(|rect| rect.contains(at));
        at.is_some_and(|at| regions.iter().any(|r| is_in(r, at)))
    }

    // --- Around the tabs ---

    fn explorer(&mut self, ui: &mut egui::Ui) {
        let active = self.tabs.active().map(|t| t.path.clone());
        self.show_difficulties(ui, active.as_deref());
        let hint = self.settings.keys.hint("Hide the explorer", &Action::Explorer);
        match self.explorer.show(ui, active.as_deref(), &hint) {
            Some(explorer::Request::Open { path, keep }) => self.explorer_request = Some((path, keep, false)),
            Some(explorer::Request::OpenAsText(path)) => self.explorer_request = Some((path, false, true)),
            Some(explorer::Request::ShowFolder(path)) => self.show_folder(&path),
            Some(explorer::Request::Hide) => self.toggle_explorer(),
            Some(explorer::Request::ChooseSongs) => self.dialog = Dialog::Open(OpenDialog::songs()),
            None => {}
        }
    }

    /// The lower part of the explorer. Folded, only its title is left.
    fn show_difficulties(&mut self, ui: &mut egui::Ui, active: Option<&Path>) {
        let is_open = self.settings.difficulties_open;
        let hint = self.settings.keys.hint("Difficulties of this mapset", &Action::Difficulties);
        let fill = layout::colours(ui.ctx()).sunken;
        let panel = if is_open {
            // The explorer always keeps some room.
            let (low, high) = layout::DIFFICULTIES.resizable.unwrap_or_default();
            let high = (ui.available_height() - 160.0).clamp(low, high);
            let size = (self.settings.difficulties_size as f32).min(high);
            layout::DIFFICULTIES.panel(Some(size), fill, FLAT).size_range(low..=high)
        } else {
            // Another id, because egui remembers the size.
            let panel = egui::Panel::bottom(egui::Id::unique("folded difficulties"));
            let panel = panel.frame(egui::Frame::new().fill(fill)).resizable(false);
            panel.exact_size(difficulties::TITLE)
        };
        let shown = panel.show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            self.difficulties.show(ui, active, is_open, &hint)
        });
        let rect = shown.response.rect;
        self.drawn.0.push((layout::DIFFICULTIES.id, rect));
        if is_open {
            self.remember_size(ui, rect.height(), |s| &mut s.difficulties_size);
        }
        self.use_difficulties(shown.inner);
    }

    pub(super) fn use_difficulties(&mut self, request: Option<difficulties::Request>) {
        match request {
            Some(difficulties::Request::Open { path, keep }) => {
                self.explorer_request = Some((path, keep, false));
            }
            Some(difficulties::Request::Fold) => {
                self.settings.difficulties_open = !self.settings.difficulties_open;
                self.save_settings();
            }
            None => {}
        }
    }

    /// Lets up and down go through the difficulties of the open mapset. Without one, a map has to
    /// be found first.
    pub(super) fn choose_difficulty(&mut self, ctx: &egui::Context) {
        self.difficulties.follow(self.tabs.active().map(|t| t.path.as_path()));
        if self.difficulties.is_empty() {
            return self.search_songs(ctx);
        }
        if !self.settings.explorer_open || !self.settings.difficulties_open {
            (self.settings.explorer_open, self.settings.difficulties_open) = (true, true);
            self.save_settings();
        }
        difficulties::focus(ctx);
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
    pub(super) fn toggle_panel(&mut self, tab: PanelTab) {
        let is_shown = self.shown_panel() == Some(tab);
        (self.settings.panel_open, self.settings.panel_tab) = (!is_shown, tab);
        self.save_settings();
    }

    /// What the lower panel shows, if it is open.
    pub(super) fn shown_panel(&self) -> Option<PanelTab> {
        let tab = match self.settings.panel_tab {
            // It is a window again.
            PanelTab::Setup if !self.settings.attach_windows => PanelTab::AiMod,
            tab => tab,
        };
        self.settings.panel_open.then_some(tab)
    }

    /// Shows a window that was opened in the lower panel, if windows are attached.
    pub(super) fn show_attached(&mut self, tab: PanelTab) {
        if self.settings.attach_windows && self.shown_panel() != Some(tab) {
            (self.settings.panel_open, self.settings.panel_tab) = (true, tab);
            self.save_settings();
        }
    }

    /// Opens a folder in the file manager.
    pub(super) fn show_folder(&mut self, path: &Path) {
        let folder = if path.is_dir() { Some(path) } else { path.parent() };
        let Some(folder) = folder else { return };
        if let Err(e) = crate::folders::open(folder) {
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
        let high = (ui.available_height() - layout::SEEK.size - 140.0).clamp(low, high);
        let panel = layout::PANEL.panel(Some(size), layout::colours(ui.ctx()).sunken, PANEL_MARGIN);
        let shown = panel.size_range(low..=high).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            self.panel(ui);
        });
        self.drawn.0.push((layout::PANEL.id, shown.response.rect));
        shown.response.rect
    }

    fn panel(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let mut is_hidden = false;
        let Some(shown) = self.shown_panel() else { return };
        // A bar of its own over the whole width, so that the tabs stand out from what is below.
        let c = layout::colours(ui.ctx());
        let row = Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.available_width(), PANEL_TAB));
        let bar = row.expand2(egui::vec2(f32::from(PANEL_MARGIN.left), 0.0));
        ui.painter().rect_filled(bar, 0.0, c.grey(44));
        ui.painter().hline(bar.x_range(), bar.bottom(), (1.0, c.grey(80)));
        let layout = Layout::left_to_right(Align::Center);
        ui.scope_builder(egui::UiBuilder::new().max_rect(row).layout(layout), |ui| {
            ui.set_min_size(row.size());
            ui.spacing_mut().item_spacing.x = 2.0;
            let (count, _) = self.aimod.count(&self.settings);
            let tabs = [
                (PanelTab::AiMod, crate::aimod::title(count), Action::AiMod),
                (PanelTab::History, "History".into(), Action::History),
                (PanelTab::Timing, "Timing".into(), Action::TimingLines),
                (PanelTab::Setup, "Song setup".into(), Action::SetupWindow),
            ];
            let is_there = |tab: PanelTab| tab != PanelTab::Setup || self.settings.attach_windows;
            for (tab, name, value) in tabs.into_iter().filter(|t| is_there(t.0)) {
                if panel_tab(ui, &name, shown == tab, bar.y_range()).clicked() && shown != tab {
                    action = Some(value);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Button::new("Hide").frame(false)).clicked() {
                    is_hidden = true;
                }
            });
        });
        match shown {
            PanelTab::History => self.history_panel(ui),
            PanelTab::Timing => self.timing_lines(ui),
            PanelTab::Setup => {
                let Some(editor) = &self.tab.editor else { return };
                // It can be hidden in this tab while it was opened in another.
                self.tab.setup.open = true;
                let request = self.tab.setup.show_attached(ui, editor);
                self.finish_setup(request, ui.ctx());
            }
            PanelTab::AiMod => match self.aimod.show(ui, &mut self.settings) {
                Ok(Some(message)) => {
                    if let Some(editor) = &mut self.tab.editor {
                        editor.show(&message.objects, message.time);
                        ui.ctx().request_repaint();
                    }
                }
                Ok(None) => {}
                Err(e) => self.message = e,
            },
        }
        if let Some(action) = action {
            self.run(action, ui.ctx());
        }
        if is_hidden {
            self.settings.panel_open = false;
            self.save_settings();
        }
    }

    /// The table of timing lines, or the whole timing window if that is attached.
    fn timing_lines(&mut self, ui: &mut egui::Ui) {
        let Some(editor) = &mut self.tab.editor else { return };
        let revision = editor.revision();
        if self.settings.attach_windows && self.tab.timing.open {
            let request = self.tab.timing.show_attached(ui, editor, &self.settings.keys);
            self.finish_timing(request, revision, ui.ctx());
            return;
        }
        let is_staged = self.tab.timing.is_staged();
        match self.tab.timing_panel.show(ui, editor, is_staged, &self.settings.keys) {
            Some(timing_table::Request::Explain(why)) => self.message = why.into(),
            Some(timing_table::Request::Window) => self.run(Action::TimingWindow, ui.ctx()),
            None => {}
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
        let has_page = self.web_page().is_some();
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
                item(ui, "Import .osz…", Action::Import);
                item(ui, "Search songs", Action::SearchSongs);
                item(ui, "Save", Action::Save);
                item(ui, "Close tab", Action::CloseTab);
                ui.separator();
                item(ui, "New difficulty…", Action::NewDifficulty);
                item(ui, "New beatmapset…", Action::NewMap);
                ui.separator();
                item(ui, "Set background image…", Action::SetBackground);
                item(ui, "Export as .osz", Action::Export);
                item(ui, "Open folder", Action::ShowFolder);
                ui.add_enabled_ui(has_page, |ui| item(ui, "Open beatmap page", Action::ShowWebsite));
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
                item(ui, "Merge sliders", Action::MergeSliders);
                item(ui, "Slider tumours…", Action::Tumours);
                ui.separator();
                item(ui, "Insert break", Action::AddBreak);
                item(ui, "Remove break", Action::RemoveBreak);
                item(ui, "Reset breaks", Action::ResetBreaks);
            });
            ui.menu_button("View", |ui| {
                item(ui, "Explorer", Action::Explorer);
                item(ui, "Difficulties of this mapset", Action::Difficulties);
                item(ui, "AiMod", Action::AiMod);
                item(ui, "Version history", Action::History);
                item(ui, "Timing lines", Action::TimingLines);
                ui.separator();
                item(ui, "Text of this difficulty", Action::ShowText);
                item(ui, "Draw on the playfield", Action::Pens);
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

    /// The tabs of the lower panel, export and folder, from right to left.
    fn title_buttons(&self, ui: &mut egui::Ui) -> Option<Action> {
        let (has_map, has_tab) = (self.tab.editor.is_some(), self.tabs.active().is_some());
        let (count, has_error) = if has_map { self.aimod.count(&self.settings) } else { (0, false) };
        let has_page = self.web_page().is_some();
        let page_hint = match has_page {
            true => "Open the beatmap page in the browser",
            false => "No beatmap page: this difficulty has no beatmap ID",
        };
        let is_open = |tab| has_map && self.shown_panel() == Some(tab);
        let aimod = format!("{}: find common mistakes", crate::aimod::title(count));
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut action = None;
        for (icon, hint, value, enabled, on) in [
            (Icon::Folder, "Open the folder in the file manager", Action::ShowFolder, has_tab, false),
            (Icon::Website, page_hint, Action::ShowWebsite, has_page, false),
            (Icon::Export, "Export as .osz", Action::Export, has_map, false),
            (Icon::Timing, "Timing lines", Action::TimingLines, has_map, is_open(PanelTab::Timing)),
            (Icon::History, "Version history", Action::History, has_map, is_open(PanelTab::History)),
            (Icon::Check, aimod.as_str(), Action::AiMod, has_map, is_open(PanelTab::AiMod)),
        ] {
            let is_aimod = icon == Icon::Check;
            // To the left, where the badge leaves room.
            let shift = if is_aimod { -5.0 } else { 0.0 };
            let response = icon_button(ui, TITLE_BUTTON, icon, shift, enabled, on);
            if is_aimod && count > 0 {
                let centre = response.rect.center() + egui::vec2(shift, 0.0);
                badge(ui.painter(), centre + egui::vec2(9.0, -4.0), count, has_error);
            }
            if response.on_hover_text(self.settings.keys.hint(hint, &value)).clicked() {
                action = Some(value);
            }
        }
        action
    }

    /// New maps, and everything in the Edit menu.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        /// What a button needs.
        #[derive(Clone, Copy, PartialEq)]
        enum Needs {
            Nothing,
            Map,
            Selection,
            Undo,
            Redo,
        }
        use Action as A;
        let transform = |t| A::Transform(t);
        let (rotate, scale) = (transform_window::Kind::Rotate, transform_window::Kind::Scale);
        let (polygon, stream) = (generate_window::Kind::Polygon, generate_window::Kind::Stream);
        let groups = [
            vec![
                (Icon::NewDifficulty, "New difficulty", A::NewDifficulty, Needs::Map),
                (Icon::NewMap, "New beatmapset", A::NewMap, Needs::Nothing),
            ],
            vec![(Icon::Undo, "Undo", A::Undo, Needs::Undo), (Icon::Redo, "Redo", A::Redo, Needs::Redo)],
            vec![
                (Icon::Cut, "Cut", A::Cut, Needs::Selection),
                (Icon::Copy, "Copy", A::Copy, Needs::Map),
                // The text is asked for first.
                (Icon::Paste, "Paste", A::Paste(String::new()), Needs::Map),
                (Icon::Clone, "Clone", A::Clone, Needs::Selection),
            ],
            vec![
                (Icon::SelectAll, "Select all", A::SelectAll, Needs::Map),
                (Icon::Delete, "Delete", A::Delete, Needs::Selection),
            ],
            vec![
                (Icon::Reverse, "Reverse selection", A::Reverse, Needs::Selection),
                (
                    Icon::FlipHorizontally,
                    "Flip horizontally",
                    transform(Transform::FlipHorizontally),
                    Needs::Selection,
                ),
                (
                    Icon::FlipVertically,
                    "Flip vertically",
                    transform(Transform::FlipVertically),
                    Needs::Selection,
                ),
                (Icon::QuarterRight, "Rotate 90° clockwise", quarter_turn(90.0), Needs::Selection),
                (Icon::QuarterLeft, "Rotate 90° anticlockwise", quarter_turn(-90.0), Needs::Selection),
                (Icon::Rotate, "Rotate by…", A::TransformBy(rotate), Needs::Selection),
                (Icon::Scale, "Scale by…", A::TransformBy(scale), Needs::Selection),
            ],
            vec![
                (Icon::Polygon, "Create polygon circles…", A::Generate(polygon), Needs::Map),
                (Icon::Stream, "Convert slider to stream…", A::Generate(stream), Needs::Selection),
                (Icon::Merge, "Merge sliders", A::MergeSliders, Needs::Selection),
                (Icon::Tumour, "Slider tumours…", A::Tumours, Needs::Selection),
            ],
            vec![
                (Icon::AddBreak, "Insert break", A::AddBreak, Needs::Map),
                (Icon::RemoveBreak, "Remove break", A::RemoveBreak, Needs::Map),
                (Icon::ResetBreaks, "Reset breaks", A::ResetBreaks, Needs::Map),
            ],
            vec![(Icon::Pen, "Draw on the playfield", A::Pens, Needs::Map)],
        ];
        const GAP: f32 = 9.0;
        let count = groups.iter().map(Vec::len).sum::<usize>() as f32;
        let room = ui.available_width() - GAP * (groups.len() - 1) as f32;
        // Narrower beside a wide explorer.
        let size = egui::vec2((room / count).floor().clamp(16.0, 28.0), 24.0);
        // Some of them are for the changes in the timing window while it is open.
        let timing = self.tab.timing.open;
        let editor = self.tab.editor.as_ref();
        let has = |needs| {
            let Some(editor) = editor else { return needs == Needs::Nothing };
            match needs {
                Needs::Nothing | Needs::Map => true,
                Needs::Selection => timing || !editor.selection().is_empty(),
                Needs::Undo => timing || editor.can_undo(false),
                Needs::Redo => timing || editor.can_undo(true),
            }
        };
        let mut action = None;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (i, group) in groups.into_iter().enumerate() {
                if i > 0 {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(GAP, 16.0), Sense::hover());
                    let line = layout::colours(ui.ctx()).line;
                    ui.painter().vline(rect.center().x, rect.y_range(), (1.0, line));
                }
                for (icon, name, value, needs) in group {
                    let on = icon == Icon::Pen && self.tab.pens.open;
                    let response = icon_button(ui, size, icon, 0.0, has(needs), on);
                    if response.on_hover_text(self.settings.keys.hint(name, &value)).clicked() {
                        action = Some(value);
                    }
                }
            }
        });
        match action {
            Some(Action::Paste(_)) => self.keys.request_paste(ui.ctx()),
            Some(action) => self.run(action, ui.ctx()),
            None => {}
        }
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
        // Seven buttons and the sample sets share the height, so that they also fit above the open
        // panel.
        let colours = self.tab.editor.as_ref().map_or(0, |e| e.combo_colours().len());
        // Smaller if the open panel leaves little room.
        let dot = if ui.available_height() < 360.0 { 16.0 } else { 22.0 };
        let room = ui.available_height() - SPACES - dots_height(colours, dot);
        let height = |sets: f32| ((room - 2.0 * sets) / 7.0).floor();
        let is_low = height(SETS_HEIGHT) < 30.0;
        let height = height(if is_low { LOW_SETS_HEIGHT } else { SETS_HEIGHT }).clamp(18.0, 40.0);
        let area = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden);
        area.show(ui, |ui| self.toggle_buttons(ui, height, dot, is_low));
    }

    fn toggle_buttons(&mut self, ui: &mut egui::Ui, height: f32, dot: f32, is_low: bool) {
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
        self.sample_set(ui, Part::Normal, "Sample set", is_low);
        self.sample_set(ui, Part::Additions, "Additions", is_low);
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

    /// The name of a sample set with a button for each choice.
    fn sample_set(&mut self, ui: &mut egui::Ui, part: Part, name: &str, is_low: bool) {
        let Some(editor) = &self.tab.editor else { return };
        let mut sets = editor.current_hitsounds().into_iter().map(|h| h.sample_set(part));
        let first = sets.next().unwrap_or(0);
        // Nothing is marked if the selected objects differ.
        let current = sets.all(|s| s == first).then_some(SampleSet::from_number(first));
        let height = if is_low { LOW_SETS_HEIGHT } else { SETS_HEIGHT };
        let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
        let area = area.shrink2(egui::vec2(3.0, 0.0));
        let c = layout::colours(ui.ctx());
        let (title, columns) = if is_low { (12.0, 4) } else { (20.0, 2) };
        let font = |size| egui::FontId::proportional(size);
        let at = egui::pos2(
            area.center().x,
            area.bottom() - height + title / 2.0 + if is_low { 0.0 } else { 2.0 },
        );
        ui.painter().text(
            at,
            egui::Align2::CENTER_CENTER,
            name,
            font(if is_low { 9.5 } else { 11.0 }),
            c.dim,
        );
        let rows = 4 / columns;
        let size = egui::vec2(area.width() / columns as f32, (height - title) / rows as f32);
        let mut chosen = None;
        for (i, (text, set)) in [
            ("Auto", None),
            ("Normal", Some(SampleSet::Normal)),
            ("Soft", Some(SampleSet::Soft)),
            ("Drum", Some(SampleSet::Drum)),
        ]
        .into_iter()
        .enumerate()
        {
            let corner = egui::vec2((i % columns) as f32 * size.x, title + (i / columns) as f32 * size.y);
            let rect = Rect::from_min_size(area.min + corner, size);
            let id = egui::Id::unique(("sample set", part == Part::Normal, i));
            let response = ui.interact(rect, id, Sense::click());
            let on = current == Some(set);
            let painter = ui.painter();
            if on {
                painter.rect_filled(rect.shrink(1.0), 3.0, c.active);
            } else if response.hovered() {
                painter.rect_filled(rect.shrink(1.0), 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
            } else {
                painter.rect_filled(rect.shrink(1.0), 3.0, c.veil(14));
            }
            let shown = if is_low { &text[..1] } else { text };
            let colour = if on { c.strong } else { c.text };
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, shown, font(10.0), colour);
            let hint = self.settings.keys.hint(&format!("{name}: {text}"), &Action::SampleSet(part, set));
            if response.on_hover_text(hint).clicked() {
                chosen = Some(set);
            }
        }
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
            // That is also why the time is no button: those change their margins under the mouse.
            let font = egui::FontId::monospace(15.0);
            let text = ui.painter().layout_no_wrap(timestamp(editor.time), font, ui.visuals().text_color());
            let (rect, time) =
                ui.allocate_exact_size(egui::vec2(text.size().x.ceil() + 14.0, 24.0), Sense::click());
            let theme = layout::colours(ui.ctx());
            let border = egui::Stroke::new(1.0, theme.grey(if time.hovered() { 160 } else { 100 }));
            ui.painter().rect_stroke(rect, 3.0, border, egui::StrokeKind::Inside);
            let colour = if time.hovered() { theme.strong } else { theme.text };
            ui.painter().galley_with_override_text_color(rect.center() - text.size() / 2.0, text, colour);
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

/// The height of the bar with the tabs of the lower panel, which touches its upper edge.
const PANEL_TAB: f32 = 26.0;
const PANEL_MARGIN: Margin = Margin { left: 8, right: 8, top: 0, bottom: 4 };

/// A tab of the lower panel, as high as its bar. The open one is marked like the tabs of files.
fn panel_tab(ui: &mut egui::Ui, name: &str, is_open: bool, height: egui::Rangef) -> egui::Response {
    let c = layout::colours(ui.ctx());
    let font = egui::FontId::proportional(13.0);
    let text = ui.painter().layout_no_wrap(name.into(), font, Color32::PLACEHOLDER);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(text.size().x + 24.0, height.span()), Sense::click());
    let colour = if is_open {
        ui.painter().rect_filled(rect, 0.0, c.active);
        ui.painter().hline(rect.x_range(), rect.top() + 1.0, (2.0, c.accent));
        c.strong
    } else {
        if response.hovered() {
            ui.painter().rect_filled(rect, 0.0, c.veil(24));
        }
        c.grey(215)
    };
    ui.painter().galley_with_override_text_color(rect.center() - text.size() / 2.0, text, colour);
    response
}

/// Combo colours in one row, and the width in which each can be clicked.
const DOTS: usize = 2;
const DOT_WIDTH: f32 = 30.0;

/// The height of the combo colours. A single one leaves nothing to choose.
fn dots_height(colours: usize, row: f32) -> f32 {
    if colours < 2 { 0.0 } else { colours.div_ceil(DOTS) as f32 * row + 4.0 }
}

/// The height of the name and buttons of a sample set, and that if there is little room.
const SETS_HEIGHT: f32 = 62.0;
const LOW_SETS_HEIGHT: f32 = 26.0;

/// A button with only an icon. `shift` moves the icon to the right.
fn icon_button(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    icon: Icon,
    shift: f32,
    enabled: bool,
    on: bool,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, egui::Id::unique(("icon button", icon as u8)), sense);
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
    icon.paint(painter, rect.center() + egui::vec2(shift, 0.0), colour);
    response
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
