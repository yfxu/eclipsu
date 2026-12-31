//! The window for the settings of this editor, in sections. Changes apply at once.

use super::keybinds::Keybinds;
use crate::links;
use crate::settings::{
    BLUR_RANGE, BRIGHTNESS_RANGE, FADE_RANGE, GLASS_RANGE, MEASURED_OFFSET, NODE_RANGE, OFFSET_RANGE,
    REACH_RANGE, REWIND_RANGE, SHADOW_RANGE, Settings, SliderLook,
};
use egui::{Ui, vec2};
use osu_core::editor::FADE_OUT;
use std::ops::RangeInclusive;
use std::path::PathBuf;

const LIST: f32 = 104.0;
const WIDTH: f32 = 420.0;
/// Enough for most sections. Longer ones scroll.
const HEIGHT: f32 = 460.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Section {
    #[default]
    Behaviour,
    Appearance,
    Objects,
    Audio,
    Performance,
    Folders,
    Keybinds,
}

impl Section {
    pub const ALL: [Self; 7] = [
        Self::Behaviour,
        Self::Appearance,
        Self::Objects,
        Self::Audio,
        Self::Performance,
        Self::Folders,
        Self::Keybinds,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Behaviour => "Behaviour",
            Self::Appearance => "Appearance",
            Self::Objects => "Objects",
            Self::Audio => "Audio",
            Self::Performance => "Performance",
            Self::Folders => "Folders",
            Self::Keybinds => "Keybinds",
        }
    }
}

#[derive(Default)]
pub struct SettingsWindow {
    pub open: bool,
    /// Kept while the window is closed.
    pub section: Section,
    keybinds: Keybinds,
    /// Whether clicked timestamps come here. Asked for when the window is opened.
    links_installed: Option<bool>,
}

/// What happened in the window.
#[derive(Default)]
pub struct Shown {
    pub changed: bool,
    pub message: Option<String>,
    /// Whether to ask for the songs folder.
    pub choose_songs: bool,
}

/// What happened to a setting.
#[derive(Clone, Copy, Default)]
struct Change {
    changed: bool,
    /// Whether it should be saved now, and not on every step of a drag.
    finished: bool,
}

impl Change {
    fn at_once(changed: bool) -> Self {
        Self { changed, finished: changed }
    }

    fn of(response: &egui::Response, changed: bool) -> Self {
        Self { changed, finished: response.drag_stopped() || (changed && !response.dragged()) }
    }
}

impl std::ops::BitOrAssign for Change {
    fn bitor_assign(&mut self, other: Self) {
        self.changed |= other.changed;
        self.finished |= other.finished;
    }
}

impl SettingsWindow {
    /// Takes the keys that are being chosen for a command. Call this before anything else
    /// looks at the keys.
    pub fn take_keys(&mut self, ctx: &egui::Context, settings: &Settings) {
        if !self.open || self.section != Section::Keybinds {
            self.keybinds.stop_waiting();
        }
        self.keybinds.take_keys(ctx, &settings.keys);
    }

    /// Shows the window if it is open, and saves the settings after a change.
    pub fn show(&mut self, ctx: &egui::Context, settings: &mut Settings, corner: egui::Pos2) -> Shown {
        let mut result = Shown::default();
        let mut open = self.open;
        let window =
            egui::Window::new("Settings").id(super::Popup::Settings.id()).open(&mut open).default_pos(corner);
        window.collapsible(false).resizable(false).show(ctx, |ui| {
            let mut next = self.section;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(LIST, HEIGHT),
                    egui::Layout::top_down_justified(egui::Align::Min),
                    |ui| {
                        for section in Section::ALL {
                            let is_staged = section == Section::Keybinds && self.keybinds.is_staged();
                            let mut name = egui::RichText::new(section.name());
                            if is_staged {
                                name = name.color(crate::layout::colours(ui.ctx()).legible(super::STAGED));
                            }
                            let button = egui::Button::selectable(self.section == section, name);
                            if ui.add(button.min_size(vec2(LIST, 26.0))).clicked() {
                                next = section;
                            }
                        }
                    },
                );
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(WIDTH);
                    if self.section == Section::Keybinds {
                        // Has a list of its own that scrolls.
                        if let Some(keys) = self.keybinds.show(ui, &settings.keys, HEIGHT) {
                            settings.keys = keys;
                            result.message =
                                Some(settings.save_or_explain().err().unwrap_or("Saved the keys.".into()));
                            // Texts with the old keys were already drawn.
                            ctx.request_repaint();
                        }
                        return;
                    }
                    // Only scrolls if the font is unusually large.
                    let area = egui::ScrollArea::vertical().id_salt(self.section).max_height(HEIGHT);
                    area.min_scrolled_height(HEIGHT).auto_shrink([false, false]).show(ui, |ui| {
                        self.show_section(ui, settings, &mut result);
                    });
                });
            });
            if next != self.section {
                // Only now, so that a field in the old section could take in what was typed.
                self.section = next;
                ctx.request_repaint();
            }
        });
        self.open = open;
        if !self.open {
            self.links_installed = None;
        }
        result
    }

    fn show_section(&mut self, ui: &mut Ui, settings: &mut Settings, result: &mut Shown) {
        let change = match self.section {
            Section::Behaviour => {
                let change = behaviour(ui, settings);
                if let Some(system) = links::System::new() {
                    ui.separator();
                    result.message = show_links(ui, &system, &mut self.links_installed);
                }
                change
            }
            Section::Appearance => appearance(ui, settings),
            Section::Objects => objects(ui, settings),
            Section::Audio => audio(ui, settings),
            Section::Performance => performance(ui, settings),
            Section::Folders => {
                let (change, choose) = folders(ui, settings);
                result.choose_songs = choose;
                change
            }
            // Shown by `show`.
            Section::Keybinds => Change::default(),
        };
        result.changed = change.changed;
        if change.finished
            && let Err(e) = settings.save_or_explain()
        {
            result.message = Some(e);
        }
    }
}

fn behaviour(ui: &mut Ui, s: &mut Settings) -> Change {
    let default = Settings::default();
    let mut change = checkbox(
        ui,
        &mut s.clamp_to_playfield,
        default.clamp_to_playfield,
        "Keep objects inside the playfield",
        "Stops objects at the playfield's edge when they are placed, dragged or nudged, with or without \
         distance snap. Moved sliders keep both ends inside, but new ones may be drawn to the outside. Stable \
         always does this.",
    );
    ui.separator();
    change |= number_field(
        ui,
        ("Snap to objects within", " px"),
        (&mut s.snap_reach, default.snap_reach),
        REACH_RANGE,
        0.1,
        "Puts a new or dragged object exactly on a circle or slider end this close to it, in osu! pixels. \
         0 turns it off. Distance snap comes first.",
    );
    ui.separator();
    change |= checkbox(
        ui,
        &mut s.spacing_from_previous,
        default.spacing_from_previous,
        "Distance snap uses the previous object's velocity",
        "Matters where the slider velocity changes between two objects. Stable uses the velocity at the object \
         that is placed or dragged.",
    );
    ui.separator();
    change |= checkbox(
        ui,
        &mut s.reverse_keeps_sounds,
        default.reverse_keeps_sounds,
        "Reversing one slider keeps its hitsounds in time",
        "Only its shape turns around, and each hitsound stays on its beat. Otherwise the hitsounds turn around \
         as well, as they do when several objects are reversed.",
    );
    ui.separator();
    change |= checkbox(
        ui,
        &mut s.attach_windows,
        default.attach_windows,
        "Attach Song setup and Timing to the lower panel",
        "They open as tabs beside AiMod instead of as windows in front of the playfield.",
    );
    ui.separator();
    change |= number_field(
        ui,
        ("Rewind while playing", "x"),
        (&mut s.rewind, default.rewind),
        REWIND_RANGE,
        0.05,
        "How many times as far the wheel goes back while the song plays. The song keeps running forward, so 1x \
         feels slow.",
    );
    change
}

fn appearance(ui: &mut Ui, s: &mut Settings) -> Change {
    let default = Settings::default();
    let name = |is_light: &bool| if *is_light { "Light" } else { "Dark" }.to_string();
    let mut change =
        resettable(ui, "Theme", &mut s.light_theme, default.light_theme, name, |ui, is_light| {
            let before = *is_light;
            ui.horizontal(|ui| {
                ui.label("Theme");
                ui.selectable_value(is_light, false, "Dark");
                ui.selectable_value(is_light, true, "Light").on_hover_text("The playfield stays dark");
            });
            Change::at_once(*is_light != before)
        });
    ui.separator();
    let name = "Show the background image";
    change |=
        resettable(ui, name, &mut s.show_background, default.show_background, on_or_off, |ui, value| {
            Change::at_once(ui.checkbox(value, name).changed())
        });
    change |= slider(
        ui,
        ("Background brightness", "%"),
        true,
        &mut s.background_brightness,
        default.background_brightness,
        BRIGHTNESS_RANGE,
    );
    change |= slider(
        ui,
        ("Background opacity", "%"),
        true,
        &mut s.background_opacity,
        default.background_opacity,
        0..=100,
    );
    note(
        ui,
        "At an opacity of 0% the background is one colour, and the brightness takes it from black over grey to \
         white.",
    );
    ui.separator();
    change |= checkbox(
        ui,
        &mut s.storyboard,
        default.storyboard,
        "Show the storyboard",
        "Its sounds are played too. It is as bright as the background. Videos are not shown, and neither is \
         what depends on how well someone plays.",
    );
    ui.separator();
    change |= checkbox(
        ui,
        &mut s.waveform,
        default.waveform,
        "Show the waveform of the song on the timeline",
        "Follows the song offset, so it is where the song is heard.",
    );
    ui.separator();
    let folder = Skins::new(s);
    change |= folder.choose(ui, "Look from skin", "Default", &mut s.skin);
    note(ui, "What the skin lacks comes from this editor. Skins are read from the folder under Folders.");
    change
}

/// How hit objects look.
fn objects(ui: &mut Ui, s: &mut Settings) -> Change {
    let default = Settings::default();
    let mut change = number_field(
        ui,
        ("Object fade out", " ms"),
        (&mut s.fade_out, default.fade_out),
        FADE_RANGE,
        5.0,
        &format!(
            "How long an object stays visible after its hit, or after its end for sliders. 0 hides it at \
             once. Spinners always fade out within 100 ms. The default is {FADE_OUT} ms."
        ),
    );
    ui.separator();
    let name = |look: &SliderLook| look.name().to_string();
    change |= resettable(ui, "Slider bodies", &mut s.slider_look, default.slider_look, name, |ui, chosen| {
        let before = *chosen;
        ui.horizontal(|ui| {
            ui.label("Slider bodies");
            let list = egui::ComboBox::from_id_salt("slider look").selected_text(before.name()).width(230.0);
            list.show_ui(ui, |ui| {
                for look in SliderLook::ALL {
                    ui.selectable_value(chosen, look, look.name());
                }
            });
        });
        Change::at_once(*chosen != before)
    });
    let is_glass = s.slider_look != SliderLook::Solid;
    change |= slider(ui, ("Blur", " px"), is_glass, &mut s.slider_blur, default.slider_blur, BLUR_RANGE);
    change |= slider(
        ui,
        ("Glass brightness", "%"),
        is_glass,
        &mut s.glass_brightness,
        default.glass_brightness,
        GLASS_RANGE,
    );
    change |= slider(
        ui,
        ("Combo colour in the glass", "%"),
        is_glass,
        &mut s.glass_colour,
        default.glass_colour,
        0..=100,
    );
    note(
        ui,
        "Glass blurs the background image and the grid. With objects behind, it also shows other objects \
         under a slider, but needs more of the graphics chip.",
    );
    ui.horizontal(|ui| {
        let mut toggle = |value: &mut bool, default: bool, name: &str, text: &str| {
            change |= resettable(ui, name, value, default, on_or_off, |ui, value| {
                Change::at_once(ui.checkbox(value, name).on_hover_text(text).changed())
            });
        };
        let text = "The circle around the ball of an active slider";
        toggle(&mut s.follow_circle, default.follow_circle, "Follow circle", text);
        let text = "The dots that lead from one object to the next";
        toggle(&mut s.follow_points, default.follow_points, "Follow points", text);
    });
    change |= slider(
        ui,
        ("Object shadow: blur radius", " px"),
        true,
        &mut s.shadow_blur,
        default.shadow_blur,
        SHADOW_RANGE,
    );
    change |= slider(
        ui,
        ("Object shadow: opacity", "%"),
        s.shadow_blur > 0,
        &mut s.shadow_opacity,
        default.shadow_opacity,
        0..=100,
    );
    change |=
        slider(ui, ("Size of slider nodes", " px"), true, &mut s.node_size, default.node_size, NODE_RANGE);
    change
}

fn audio(ui: &mut Ui, s: &mut Settings) -> Change {
    let default = Settings::default();
    let mut change = number_field(
        ui,
        ("Song offset", " ms"),
        (&mut s.song_offset, default.song_offset),
        OFFSET_RANGE,
        0.2,
        &format!(
            "Plays the song this much ahead of the editor's time. {MEASURED_OFFSET} ms is the offset measured in \
             existing maps: their sounds come about that long after the objects in the song file. 0 plays the \
             file as it is."
        ),
    );
    ui.separator();
    change |= Skins::new(s).choose(ui, "Hitsounds from skin", "osu! default", &mut s.hitsound_skin);
    note(
        ui,
        "The map's own hitsounds come first. What the skin lacks comes from osu! itself. The folder with the \
         skins is set under Folders.",
    );
    ui.separator();
    change |= checkbox(
        ui,
        &mut s.play_additions,
        default.play_additions,
        "Play a hitsound when it is added",
        "Whistle, finish and clap sound as they will in the map, at the volume of the effects. Nothing sounds \
         when they are removed.",
    );
    ui.separator();
    change |= slider(
        ui,
        ("Volume of clicks for changed values", "%"),
        true,
        &mut s.feedback,
        default.feedback,
        0..=100,
    );
    note(
        ui,
        "Beat snap, grid size, distance spacing and the snap toggles click when a key or the wheel changes them. \
         A higher value sounds higher. 0% turns this off. The master volume counts too.",
    );
    change
}

/// Returns also whether the songs folder should be chosen from a list.
fn folders(ui: &mut Ui, s: &mut Settings) -> (Change, bool) {
    // Without what is typed here, to say what an empty field means.
    let songs = crate::folders::find_songs().filter(|_| s.songs_folder.is_empty());
    let mut change = folder_field(ui, "Songs folder", songs.as_deref(), &mut s.songs_folder);
    if !s.songs_folder.is_empty() && !std::path::Path::new(&s.songs_folder).is_dir() {
        ui.colored_label(ui.visuals().error_fg_color, "This folder does not exist.");
    }
    let choose = ui.button("Choose…").clicked();
    note(ui, "Where osu! keeps its beatmaps. If this is empty, the folder is searched in the usual places.");
    ui.separator();
    let skins = Skins::new(s).own;
    change |= folder_field(ui, "Skins folder", skins.as_deref(), &mut s.skins_folder);
    note(ui, "The skins for the look and for the hitsounds. If this is empty, it is the one of osu!.");
    (change, choose)
}

/// A field for the path of a folder. `found` is used while it is empty.
fn folder_field(ui: &mut Ui, name: &str, found: Option<&std::path::Path>, folder: &mut String) -> Change {
    let id = ui.make_persistent_id(name);
    let describe = |_: &String| "found by itself".to_string();
    let before = folder.clone();
    let change = resettable(ui, name, folder, String::new(), describe, |ui, folder| {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(name);
            let hint = found.map_or("Not found".into(), |f| f.to_string_lossy().into_owned());
            // Taken over only when it is finished, because half a path is another folder.
            let mut text = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| folder.clone());
            let field = egui::TextEdit::singleline(&mut text).hint_text(hint).desired_width(f32::INFINITY);
            let response = ui.add(field);
            if response.lost_focus() {
                changed = text.trim() != folder;
                *folder = text.trim().into();
                ui.data_mut(|d| d.remove::<String>(id));
            } else if response.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, text));
            }
        });
        Change::at_once(changed)
    });
    if *folder != before {
        // What was being typed must not come back after a reset.
        ui.data_mut(|d| d.remove::<String>(id));
    }
    change
}

fn performance(ui: &mut Ui, s: &mut Settings) -> Change {
    let default = Settings::default();
    checkbox(
        ui,
        &mut s.slow_playback,
        default.slow_playback,
        "Save power during playback",
        "Shows 30 frames per second instead of 60 while the song plays. It looks less smooth, but needs less of \
         the processor and graphics chip. Sound and input stay as they are.",
    )
}

/// Where the skins are.
struct Skins {
    own: Option<PathBuf>,
    folder: Option<PathBuf>,
}

impl Skins {
    fn new(s: &Settings) -> Self {
        let own = crate::sounds::skins_folder(&crate::folders::songs());
        let folder = if s.skins_folder.is_empty() { own.clone() } else { Some((&s.skins_folder).into()) };
        Self { own, folder }
    }

    /// A list of the skins. They are only read while it is open.
    fn choose(&self, ui: &mut Ui, label: &str, built_in: &str, chosen: &mut String) -> Change {
        let describe = |_: &String| built_in.to_string();
        resettable(ui, label, chosen, String::new(), describe, |ui, chosen| {
            let before = chosen.clone();
            ui.horizontal(|ui| {
                ui.label(label);
                let shown = if chosen.is_empty() { built_in } else { chosen.as_str() }.to_string();
                let list = egui::ComboBox::from_id_salt(label).selected_text(shown).width(150.0).truncate();
                list.show_ui(ui, |ui| {
                    ui.selectable_value(chosen, String::new(), built_in);
                    let names = self.folder.as_deref().map(crate::rendering::skin::skins).unwrap_or_default();
                    for name in names {
                        ui.selectable_value(chosen, name.clone(), name.as_str());
                    }
                });
            });
            Change::at_once(*chosen != before)
        })
    }
}

/// Lets clicked timestamps open here, or not. Returns what to tell the user.
fn show_links(ui: &mut Ui, system: &links::System, installed: &mut Option<bool>) -> Option<String> {
    let mut wanted = *installed.get_or_insert_with(|| system.is_installed());
    let mut message = None;
    if ui.checkbox(&mut wanted, "Clicked timestamps open here").changed() {
        let result = if wanted { system.install() } else { system.undo() };
        message = Some(match (result, wanted) {
            (Ok(()), true) => "osu://edit links now open in this editor.".into(),
            (Ok(()), false) => "osu:// links go to the program from before again.".into(),
            (Err(e), _) => format!("The program for osu:// links was not changed: {e}"),
        });
        *installed = None;
    }
    note(
        ui,
        "osu://edit links jump in the active tab while this editor is running. All other osu:// links go to the \
         program that opens them now. Turning this off gives them all back to it.",
    );
    message
}

fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap());
}

/// Shows a setting. A right click on it offers its default, which `describe` puts into words.
fn resettable<T: PartialEq>(
    ui: &mut Ui,
    name: &str,
    value: &mut T,
    default: T,
    describe: impl Fn(&T) -> String,
    show: impl FnOnce(&mut Ui, &mut T) -> Change,
) -> Change {
    let shown = ui.scope(|ui| show(ui, value));
    let mut change = shown.inner;
    // Takes no clicks itself, so that everything in it works as before.
    let row = ui.interact(shown.response.rect, ui.scope_id().with(("reset", name)), egui::Sense::hover());
    let is_clicked = ui.rect_contains_pointer(row.rect) && ui.input(|i| i.pointer.secondary_clicked());
    let open = is_clicked.then_some(egui::SetOpenCommand::Bool(true));
    egui::Popup::menu(&row).open_memory(open).at_pointer_fixed().show(|ui| {
        let button = egui::Button::new(format!("Reset to default ({})", describe(&default)));
        if ui.add_enabled(*value != default, button).clicked() {
            *value = default;
            change = Change::at_once(true);
        }
    });
    change
}

/// Sliders and number fields follow the mouse with any button. The right one only opens the menu.
fn keep_on_right_click(
    ui: &mut Ui,
    value: &mut i32,
    show: impl FnOnce(&mut Ui, &mut i32) -> Change,
) -> Change {
    let before = *value;
    let change = show(ui, value);
    if ui.input(|i| i.pointer.secondary_down() || i.pointer.secondary_released()) {
        *value = before;
        return Change::default();
    }
    change
}

fn on_or_off(value: &bool) -> String {
    if *value { "on" } else { "off" }.into()
}

fn slider(
    ui: &mut Ui,
    (name, unit): (&str, &str),
    is_enabled: bool,
    value: &mut i32,
    default: i32,
    range: RangeInclusive<i32>,
) -> Change {
    let describe = |v: &i32| format!("{v}{unit}");
    resettable(ui, name, value, default, describe, |ui, value| {
        keep_on_right_click(ui, value, |ui, value| {
            let slider = egui::Slider::new(value, range).suffix(unit).text(name);
            let response = ui.add_enabled(is_enabled, slider);
            Change::of(&response, response.changed())
        })
    })
}

fn checkbox(ui: &mut Ui, value: &mut bool, default: bool, name: &str, text: &str) -> Change {
    resettable(ui, name, value, default, on_or_off, |ui, value| {
        let changed = ui.checkbox(value, name).changed();
        note(ui, text);
        Change::at_once(changed)
    })
}

/// A number field with an explanation below it.
fn number_field(
    ui: &mut Ui,
    (name, unit): (&str, &str),
    (value, default): (&mut i32, i32),
    range: RangeInclusive<i32>,
    speed: f64,
    text: &str,
) -> Change {
    let describe = |v: &i32| format!("{v}{unit}");
    resettable(ui, name, value, default, describe, |ui, value| {
        let change = ui.horizontal(|ui| {
            ui.label(name);
            keep_on_right_click(ui, value, |ui, value| {
                let before = *value;
                // Otherwise typing 23 would first apply 2.
                let field = egui::DragValue::new(&mut *value).range(range).suffix(unit).speed(speed);
                let response = ui.add(field.update_while_editing(false));
                Change::of(&response, *value != before)
            })
        });
        note(ui, text);
        change.inner
    })
}
