//! Settings of this editor that stable does not have. They are kept in
//! `~/.config/osu-stable-editor/settings.conf`, one `name = value` per line.

use crate::keymap::Keymap;
use osu_core::editor::{FADE_OUT, SNAP_REACH};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

/// Typical delay between an object and its sound in maps made with stable, in
/// milliseconds. Measured with `crates/audio/examples/align.rs`.
pub const MEASURED_OFFSET: i32 = 23;
pub const OFFSET_RANGE: RangeInclusive<i32> = -500..=500;
pub const BRIGHTNESS_RANGE: RangeInclusive<i32> = 5..=100;
pub const FADE_RANGE: RangeInclusive<i32> = 0..=5000;
pub const REACH_RANGE: RangeInclusive<i32> = 0..=50;

pub const BLUR_RANGE: RangeInclusive<i32> = 1..=20;
/// How many times as far the wheel goes back while the song plays.
pub const REWIND_RANGE: RangeInclusive<i32> = 1..=10;
pub const GLASS_RANGE: RangeInclusive<i32> = 25..=200;
pub const NODE_RANGE: RangeInclusive<i32> = 4..=20;

/// Comes before the name of a command in the file.
const KEY: &str = "key.";

/// What the bodies of sliders look like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SliderLook {
    #[default]
    Solid,
    /// Frosted glass in front of the background and the grid.
    Glass,
    /// Frosted glass that also shows the objects behind it.
    DeepGlass,
}

impl SliderLook {
    /// Their numbers in the file are their places here.
    pub const ALL: [Self; 3] = [Self::Solid, Self::Glass, Self::DeepGlass];

    pub fn name(self) -> &'static str {
        match self {
            Self::Solid => "Normal",
            Self::Glass => "Frosted glass",
            Self::DeepGlass => "Frosted glass, with objects behind",
        }
    }
}

pub struct Settings {
    /// How far the song runs ahead of the editor's time, in milliseconds.
    pub song_offset: i32,
    /// How long objects stay visible after they end, in milliseconds.
    pub fade_out: i32,
    /// Whether objects are kept inside the playfield when they are placed or moved.
    pub clamp_to_playfield: bool,
    /// Whether distance snap uses the slider velocity at the object before.
    pub spacing_from_previous: bool,
    /// Whether a slider that is reversed alone keeps its hitsounds at their times.
    pub reverse_keeps_sounds: bool,
    /// How close to another object one has to be to snap to it, in osu! pixels.
    pub snap_reach: i32,
    /// How many times as far the wheel goes back while the song plays.
    pub rewind: i32,
    /// Whether everything around the playfield is light.
    pub light_theme: bool,
    pub show_background: bool,
    /// How bright the background image is, in percent.
    pub background_brightness: i32,
    pub slider_look: SliderLook,
    /// How strongly frosted glass blurs, in osu! pixels.
    pub slider_blur: i32,
    /// How bright frosted glass shows what is behind it, in percent.
    pub glass_brightness: i32,
    /// How much frosted glass has of the combo colour, in percent.
    pub glass_colour: i32,
    /// Width of a slider's control points, in points.
    pub node_size: i32,
    /// Whether the circle around a moving slider ball is shown.
    pub follow_circle: bool,
    /// Whether the dots that lead from one object to the next are shown.
    pub follow_points: bool,
    pub keys: Keymap,
    /// Whether playback shows only 30 frames per second.
    pub slow_playback: bool,
    /// Volumes in percent.
    pub master: i32,
    pub music: i32,
    pub effects: i32,
    /// Folder name of the skin whose hitsounds are used. Empty for only osu!'s own.
    pub hitsound_skin: String,
    /// Folder name of the skin that the playfield looks like. Empty for this editor's look.
    pub skin: String,
    /// The folder with the skins. Empty for stable's own.
    pub skins_folder: String,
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
            reverse_keeps_sounds: true,
            snap_reach: SNAP_REACH as i32,
            rewind: 2,
            light_theme: false,
            show_background: true,
            background_brightness: 40,
            slider_look: SliderLook::Solid,
            slider_blur: 6,
            glass_brightness: 100,
            glass_colour: 40,
            node_size: 8,
            follow_circle: true,
            follow_points: true,
            keys: Keymap::default(),
            slow_playback: false,
            master: 100,
            music: 60,
            effects: 80,
            hitsound_skin: "User".into(),
            skin: "User".into(),
            skins_folder: String::new(),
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
            if let Some(id) = name.trim().strip_prefix(KEY) {
                settings.keys.load(id, value);
                continue;
            }
            match name.trim() {
                "creator" => settings.creator = value.trim().into(),
                "hitsound_skin" => settings.hitsound_skin = value.trim().into(),
                "skin" => settings.skin = value.trim().into(),
                "skins_folder" => settings.skins_folder = value.trim().into(),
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
                "reverse_keeps_sounds" => settings.reverse_keeps_sounds = value != 0,
                "snap_reach" => settings.snap_reach = within(REACH_RANGE),
                "rewind" => settings.rewind = within(REWIND_RANGE),
                "show_background" => settings.show_background = value != 0,
                "light_theme" => settings.light_theme = value != 0,
                "background_brightness" => settings.background_brightness = within(BRIGHTNESS_RANGE),
                "slider_look" => {
                    let look = usize::try_from(value).ok().and_then(|i| SliderLook::ALL.get(i));
                    settings.slider_look = look.copied().unwrap_or_default();
                }
                "slider_blur" => settings.slider_blur = within(BLUR_RANGE),
                "glass_brightness" => settings.glass_brightness = within(GLASS_RANGE),
                "glass_colour" => settings.glass_colour = percent,
                "node_size" => settings.node_size = within(NODE_RANGE),
                "follow_circle" => settings.follow_circle = value != 0,
                "follow_points" => settings.follow_points = value != 0,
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
        let mut text = format!(
            "song_offset_ms = {}\nfade_out_ms = {}\nclamp_to_playfield = {}\nspacing_from_previous = {}\nreverse_keeps_sounds = {}\nsnap_reach = {}\nrewind = {}\nlight_theme = {}\nshow_background = {}\nbackground_brightness = {}\nslider_look = {}\nslider_blur = {}\nglass_brightness = {}\nglass_colour = {}\nnode_size = {}\nfollow_circle = {}\nfollow_points = {}\nslow_playback = {}\nmaster_volume = {}\nmusic_volume = {}\neffects_volume = {}\nhitsound_skin = {}\nskin = {}\nskins_folder = {}\nexplorer_open = {}\nexplorer_size = {}\npanel_open = {}\npanel_size = {}\npanel_history = {}\nhidden_checks = {}\ncheck_spacing = {}\ncreator = {}\n",
            self.song_offset,
            self.fade_out,
            i32::from(self.clamp_to_playfield),
            i32::from(self.spacing_from_previous),
            i32::from(self.reverse_keeps_sounds),
            self.snap_reach,
            self.rewind,
            i32::from(self.light_theme),
            i32::from(self.show_background),
            self.background_brightness,
            self.slider_look as i32,
            self.slider_blur,
            self.glass_brightness,
            self.glass_colour,
            self.node_size,
            i32::from(self.follow_circle),
            i32::from(self.follow_points),
            i32::from(self.slow_playback),
            self.master,
            self.music,
            self.effects,
            self.hitsound_skin,
            self.skin,
            self.skins_folder,
            i32::from(self.explorer_open),
            self.explorer_size,
            i32::from(self.panel_open),
            self.panel_size,
            i32::from(self.panel_history),
            self.hidden_checks.join(" "),
            i32::from(self.check_spacing),
            self.creator
        );
        for (id, keys) in self.keys.changed() {
            text += &format!("{KEY}{id} = {keys}\n");
        }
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
        editor.reverse_keeps_sounds = self.reverse_keeps_sounds;
        editor.snap_reach = self.snap_reach as f32;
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

    /// The folder of a skin, if there is one with this name.
    pub fn skin_folder(&self, name: &str) -> Option<PathBuf> {
        let is_name = !name.is_empty() && !name.contains(['/', '\\']) && !matches!(name, "." | "..");
        let folder = if self.skins_folder.is_empty() {
            // Tests do not depend on what is installed.
            self.file.as_ref()?;
            crate::sounds::skins_folder(&crate::ui::open_dialog::songs_folder())
        } else {
            Some(PathBuf::from(&self.skins_folder))
        };
        folder.filter(|_| is_name).map(|f| f.join(name)).filter(|f| f.is_dir())
    }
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
        (settings.skin, settings.skins_folder) = ("A B".into(), folder.to_string_lossy().into());
        std::fs::create_dir_all(folder.join("A B")).unwrap();
        settings.fade_out = 0;
        settings.snap_reach = 12;
        assert!(settings.clamp_to_playfield);
        settings.clamp_to_playfield = false;
        assert!(!settings.spacing_from_previous);
        settings.spacing_from_previous = true;
        assert!(settings.reverse_keeps_sounds);
        settings.reverse_keeps_sounds = false;
        (settings.show_background, settings.background_brightness) = (false, 70);
        assert!(!settings.slow_playback);
        settings.slow_playback = true;
        settings.light_theme = true;
        (settings.slider_look, settings.slider_blur) = (SliderLook::DeepGlass, 11);
        settings.node_size = 13;
        (settings.rewind, settings.glass_brightness, settings.glass_colour) = (5, 140, 77);
        assert!(settings.follow_circle && settings.follow_points);
        (settings.follow_circle, settings.follow_points) = (false, false);
        settings.keys.load("jump_to_end", "");
        settings.keys.load("undo", "Ctrl+Equals F9");
        (settings.explorer_open, settings.panel_size) = (false, 222);
        settings.hidden_checks = vec!["a".into(), "b_c".into()];
        settings.save().unwrap();
        let loaded = Settings::from_file(&file);
        assert_eq!((loaded.song_offset, loaded.effects, loaded.music), (-12, 35, 60));
        assert_eq!((loaded.glass_colour, loaded.light_theme), (77, true));
        assert_eq!((loaded.node_size, loaded.rewind, loaded.glass_brightness), (13, 5, 140));
        assert!(!loaded.follow_circle && !loaded.follow_points);
        assert_eq!(loaded.keys, settings.keys);
        assert_eq!(loaded.keys.changed().count(), 2);
        assert_eq!((settings.fade_out, loaded.fade_out), (0, 0));
        assert_eq!(loaded.snap_reach, 12);
        assert_eq!((loaded.show_background, loaded.background_brightness), (false, 70));
        assert_eq!(loaded.creator, "a = b");
        assert_eq!((loaded.explorer_open, loaded.panel_size), (false, 222));
        assert_eq!(loaded.hidden_checks, ["a", "b_c"]);
        assert!(loaded.slow_playback);
        assert_eq!((loaded.slider_look, loaded.slider_blur), (SliderLook::DeepGlass, 11));
        assert_eq!(loaded.hitsound_skin, "", "osu!'s own sounds stay chosen");
        assert_eq!(loaded.skin_folder(&loaded.skin), Some(folder.join("A B")));
        assert_eq!(
            [loaded.skin_folder("gone"), loaded.skin_folder(".."), loaded.skin_folder("")],
            [None, None, None]
        );
        assert!(!loaded.clamp_to_playfield && loaded.spacing_from_previous && !loaded.reverse_keeps_sounds);
        assert!((loaded.volume().effects - 0.35).abs() < 1e-6);
        std::fs::write(&file, "future = 1\nsong_offset_ms = 99999\nslider_look = 9\n").unwrap();
        let loaded = Settings::from_file(&file);
        assert_eq!((loaded.song_offset, loaded.fade_out), (500, 700), "missing ones use the default");
        assert_eq!(loaded.slider_look, SliderLook::Solid);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
