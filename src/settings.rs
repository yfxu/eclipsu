//! Settings of this editor that stable does not have. They are kept in
//! `~/.config/osu-stable-editor/settings.conf`, one `name = value` per line.

use osu_core::editor::FADE_OUT;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

/// Typical delay between an object and its sound in maps made with stable, in
/// milliseconds. Measured with `crates/audio/examples/align.rs`.
pub const MEASURED_OFFSET: i32 = 23;
const OFFSET_RANGE: RangeInclusive<i32> = -500..=500;
const BRIGHTNESS_RANGE: RangeInclusive<i32> = 5..=100;
const FADE_RANGE: RangeInclusive<i32> = 0..=5000;

pub struct Settings {
    /// How far the song runs ahead of the editor's time, in milliseconds.
    pub song_offset: i32,
    /// How long objects stay visible after they end, in milliseconds.
    pub fade_out: i32,
    /// Whether objects are kept inside the playfield when they are placed or moved.
    pub clamp_to_playfield: bool,
    /// Whether distance snap uses the slider velocity at the object before.
    pub spacing_from_previous: bool,
    pub show_background: bool,
    /// How bright the background image is, in percent.
    pub background_brightness: i32,
    /// Whether playback shows only 30 frames per second.
    pub slow_playback: bool,
    /// Volumes in percent.
    pub master: i32,
    pub music: i32,
    pub effects: i32,
    /// Folder name of the skin whose hitsounds are used. Empty for only osu!'s own.
    pub hitsound_skin: String,
    pub explorer_open: bool,
    /// Width of the explorer in points.
    pub explorer_size: i32,
    /// The panel for AiMod and the history.
    pub panel_open: bool,
    pub panel_size: i32,
    pub panel_history: bool,
    /// Kinds of AiMod messages that are not shown, by `Check::id`.
    pub hidden_checks: Vec<String>,
    /// Whether AiMod compares distances with distance snap.
    pub check_spacing: bool,
    /// The creator of the last new beatmap.
    pub creator: String,
    /// `None` if there is no place to save to.
    file: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            song_offset: 0,
            fade_out: FADE_OUT as i32,
            clamp_to_playfield: true,
            spacing_from_previous: false,
            show_background: true,
            background_brightness: 40,
            slow_playback: false,
            master: 100,
            music: 60,
            effects: 80,
            hitsound_skin: "User".into(),
            explorer_open: true,
            explorer_size: crate::layout::EXPLORER.size as i32,
            panel_open: false,
            panel_size: crate::layout::PANEL.size as i32,
            panel_history: false,
            hidden_checks: vec![],
            check_spacing: false,
            creator: String::new(),
            file: None,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        let config = config.or_else(|| Some(std::env::home_dir()?.join(".config")));
        config.map_or_else(Self::default, |c| Self::from_file(&c.join("osu-stable-editor/settings.conf")))
    }

    fn from_file(file: &Path) -> Self {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let mut settings = Self { file: Some(file.to_path_buf()), ..Self::default() };
        for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match name.trim() {
                "creator" => settings.creator = value.trim().into(),
                "hitsound_skin" => settings.hitsound_skin = value.trim().into(),
                "hidden_checks" => {
                    settings.hidden_checks = value.split_whitespace().map(str::to_string).collect();
                }
                _ => {}
            }
            let Ok(value) = value.trim().parse::<i32>() else { continue };
            let within = |range: RangeInclusive<i32>| value.clamp(*range.start(), *range.end());
            let percent = within(0..=100);
            match name.trim() {
                "song_offset_ms" => settings.song_offset = within(OFFSET_RANGE),
                "fade_out_ms" => settings.fade_out = within(FADE_RANGE),
                "clamp_to_playfield" => settings.clamp_to_playfield = value != 0,
                "spacing_from_previous" => settings.spacing_from_previous = value != 0,
                "show_background" => settings.show_background = value != 0,
                "background_brightness" => settings.background_brightness = within(BRIGHTNESS_RANGE),
                "slow_playback" => settings.slow_playback = value != 0,
                "explorer_open" => settings.explorer_open = value != 0,
                "explorer_size" => settings.explorer_size = value,
                "panel_open" => settings.panel_open = value != 0,
                "panel_size" => settings.panel_size = value,
                "panel_history" => settings.panel_history = value != 0,
                "check_spacing" => settings.check_spacing = value != 0,
                "master_volume" => settings.master = percent,
                "music_volume" => settings.music = percent,
                "effects_volume" => settings.effects = percent,
                _ => {}
            }
        }
        settings
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let text = format!(
            "song_offset_ms = {}\nfade_out_ms = {}\nclamp_to_playfield = {}\nspacing_from_previous = {}\nshow_background = {}\nbackground_brightness = {}\nslow_playback = {}\nmaster_volume = {}\nmusic_volume = {}\neffects_volume = {}\nhitsound_skin = {}\nexplorer_open = {}\nexplorer_size = {}\npanel_open = {}\npanel_size = {}\npanel_history = {}\nhidden_checks = {}\ncheck_spacing = {}\ncreator = {}\n",
            self.song_offset,
            self.fade_out,
            i32::from(self.clamp_to_playfield),
            i32::from(self.spacing_from_previous),
            i32::from(self.show_background),
            self.background_brightness,
            i32::from(self.slow_playback),
            self.master,
            self.music,
            self.effects,
            self.hitsound_skin,
            i32::from(self.explorer_open),
            self.explorer_size,
            i32::from(self.panel_open),
            self.panel_size,
            i32::from(self.panel_history),
            self.hidden_checks.join(" "),
            i32::from(self.check_spacing),
            self.creator
        );
        std::fs::write(file, text)
    }

    pub fn save_or_explain(&self) -> Result<(), String> {
        self.save().map_err(|e| format!("The settings were not saved: {e}"))
    }

    /// Gives an open map the settings that change how it is shown and edited.
    pub fn apply(&self, editor: &mut osu_core::editor::Editor) {
        editor.fade_out = f64::from(self.fade_out);
        editor.clamp_to_playfield = self.clamp_to_playfield;
        editor.spacing_from_previous = self.spacing_from_previous;
    }

    pub fn volume(&self) -> osu_audio::Volume {
        let part = |percent: i32| (self.master * percent) as f32 / 10_000.0;
        osu_audio::Volume { music: part(self.music), effects: part(self.effects) }
    }

    pub fn remember_creator(&mut self, name: &str) -> Result<(), String> {
        self.creator = name.split_whitespace().collect::<Vec<_>>().join(" ");
        self.save_or_explain()
    }

    pub fn change_master(&mut self, percent: i32) -> Result<(), String> {
        self.master = (self.master + percent).clamp(0, 100);
        self.save_or_explain()
    }

    /// Shows the volumes, like `show`.
    pub fn show_volume(&mut self, ui: &mut egui::Ui) -> Result<bool, String> {
        let (mut changed, mut finished) = (false, false);
        egui::Grid::new("volumes").show(ui, |ui| {
            let fields =
                [("Master", &mut self.master), ("Music", &mut self.music), ("Effects", &mut self.effects)];
            for (name, value) in fields {
                ui.label(name);
                let response = ui.add(egui::Slider::new(value, 0..=100).suffix("%"));
                changed |= response.changed();
                finished |= response.drag_stopped() || (response.changed() && !response.dragged());
                ui.end_row();
            }
        });
        if finished {
            self.save_or_explain()?;
        }
        Ok(changed)
    }

    /// Shows the settings and saves them after a change. Returns whether one changed,
    /// or why it was not saved.
    pub fn show(&mut self, ui: &mut egui::Ui) -> Result<bool, String> {
        let skin = self.show_hitsound_skin(ui);
        ui.separator();
        let offset = milliseconds(
            ui,
            "Song offset",
            &mut self.song_offset,
            OFFSET_RANGE,
            0.2,
            &format!(
                "Plays the song this much ahead of the editor's time. {MEASURED_OFFSET} ms is the offset \
                 measured in existing maps: their sounds come about that long after the objects in the song \
                 file. 0 plays the file as it is."
            ),
        );
        ui.separator();
        let fade = milliseconds(
            ui,
            "Object fade out",
            &mut self.fade_out,
            FADE_RANGE,
            5.0,
            &format!(
                "How long an object stays visible after its hit, or after its end for sliders and spinners. \
                 0 hides it at once. The default is {FADE_OUT} ms."
            ),
        );
        ui.separator();
        let clamp = ui.checkbox(&mut self.clamp_to_playfield, "Keep objects inside the playfield").changed();
        let note = "Stops objects at the playfield's edge when they are placed, dragged or nudged, with or \
                    without distance snap. Moved sliders keep both ends inside, but new ones may be drawn \
                    to the outside. Stable always does this.";
        ui.add(egui::Label::new(egui::RichText::new(note).weak()).wrap());
        ui.separator();
        let text = "Distance snap uses the previous object's velocity";
        let spacing = ui.checkbox(&mut self.spacing_from_previous, text).changed();
        let note = "Matters where the slider velocity changes between two objects. Stable uses the velocity at \
                    the object that is placed or dragged.";
        ui.add(egui::Label::new(egui::RichText::new(note).weak()).wrap());
        ui.separator();
        let shown = ui.checkbox(&mut self.show_background, "Show the background image").changed();
        let slider = egui::Slider::new(&mut self.background_brightness, BRIGHTNESS_RANGE).suffix("%");
        let brightness = ui.add_enabled(self.show_background, slider.text("Brightness"));
        let bright = brightness.drag_stopped() || (brightness.changed() && !brightness.dragged());
        ui.separator();
        let slow = ui.checkbox(&mut self.slow_playback, "Save power during playback").changed();
        let note = "Shows 30 frames per second instead of 60 while the song plays. It looks less smooth, but \
                    needs less of the processor and graphics chip. Sound and input stay as they are.";
        ui.add(egui::Label::new(egui::RichText::new(note).weak()).wrap());
        if offset.finished || fade.finished || clamp || spacing || shown || bright || slow || skin {
            self.save_or_explain()?;
        }
        Ok(offset.changed
            || fade.changed
            || clamp
            || spacing
            || shown
            || brightness.changed()
            || slow
            || skin)
    }

    fn show_hitsound_skin(&mut self, ui: &mut egui::Ui) -> bool {
        const BUILT_IN: &str = "osu! default";
        let before = self.hitsound_skin.clone();
        ui.horizontal(|ui| {
            ui.label("Hitsounds from skin");
            let shown = if before.is_empty() { BUILT_IN } else { &before };
            egui::ComboBox::from_id_salt("hitsound skin")
                .selected_text(shown)
                .width(150.0)
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.hitsound_skin, String::new(), BUILT_IN);
                    for name in crate::sounds::skins(&crate::ui::open_dialog::songs_folder()) {
                        ui.selectable_value(&mut self.hitsound_skin, name.clone(), name);
                    }
                });
        });
        let note = "The map's own hitsounds come first. What the skin lacks comes from osu! itself.";
        ui.add(egui::Label::new(egui::RichText::new(note).weak()).wrap());
        self.hitsound_skin != before
    }
}

struct Change {
    changed: bool,
    /// Whether it should be saved now, and not on every step of a drag.
    finished: bool,
}

/// A number field with an explanation below it.
fn milliseconds(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut i32,
    range: RangeInclusive<i32>,
    speed: f64,
    note: &str,
) -> Change {
    let before = *value;
    let response = ui
        .horizontal(|ui| {
            ui.label(name);
            // Otherwise typing 23 would first apply 2.
            let field = egui::DragValue::new(&mut *value).range(range).suffix(" ms").speed(speed);
            ui.add(field.update_while_editing(false))
        })
        .inner;
    ui.add(egui::Label::new(egui::RichText::new(note).weak()).wrap());
    let changed = *value != before;
    Change { changed, finished: response.drag_stopped() || (changed && !response.dragged()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_remembered() {
        let folder = std::env::temp_dir().join(format!("osu-settings-{}", std::process::id()));
        let file = folder.join("new/settings.conf");
        let mut settings = Settings::from_file(&file);
        assert_eq!(settings.song_offset, 0);
        settings.song_offset = -12;
        settings.effects = 35;
        settings.creator = "a = b".into();
        assert_eq!(settings.hitsound_skin, "User");
        settings.hitsound_skin.clear();
        settings.fade_out = 0;
        assert!(settings.clamp_to_playfield);
        settings.clamp_to_playfield = false;
        assert!(!settings.spacing_from_previous);
        settings.spacing_from_previous = true;
        (settings.show_background, settings.background_brightness) = (false, 70);
        assert!(!settings.slow_playback);
        settings.slow_playback = true;
        (settings.explorer_open, settings.panel_size) = (false, 222);
        settings.hidden_checks = vec!["a".into(), "b_c".into()];
        settings.save().unwrap();
        let loaded = Settings::from_file(&file);
        assert_eq!((loaded.song_offset, loaded.effects, loaded.music), (-12, 35, 60));
        assert_eq!((settings.fade_out, loaded.fade_out), (0, 0));
        assert_eq!((loaded.show_background, loaded.background_brightness), (false, 70));
        assert_eq!(loaded.creator, "a = b");
        assert_eq!((loaded.explorer_open, loaded.panel_size), (false, 222));
        assert_eq!(loaded.hidden_checks, ["a", "b_c"]);
        assert!(loaded.slow_playback);
        assert_eq!(loaded.hitsound_skin, "", "osu!'s own sounds stay chosen");
        assert!(!loaded.clamp_to_playfield && loaded.spacing_from_previous);
        assert!((loaded.volume().effects - 0.35).abs() < 1e-6);
        std::fs::write(&file, "future = 1\nsong_offset_ms = 99999\n").unwrap();
        let loaded = Settings::from_file(&file);
        assert_eq!((loaded.song_offset, loaded.fade_out), (500, 700), "missing ones use the default");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
