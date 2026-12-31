//! The regions of the window and their colours, as defined in `docs/v2-layout.toml`. A test
//! compares the two, so change that file first.

use egui::{Color32, Margin, Rect, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dock {
    Top,
    Bottom,
    Left,
    Right,
}

pub struct Region {
    pub id: &'static str,
    pub dock: Dock,
    /// In points. For regions that can be resized, the size at first.
    pub size: f32,
    pub resizable: Option<(f32, f32)>,
}

const fn region(id: &'static str, dock: Dock, size: f32) -> Region {
    Region { id, dock, size, resizable: None }
}

pub const MENU: Region = region("menu", Dock::Top, 26.0);
pub const STATUS: Region = region("status", Dock::Bottom, 26.0);
pub const EXPLORER: Region =
    Region { resizable: Some((160.0, 480.0)), ..region("explorer", Dock::Left, 232.0) };
/// At the bottom of the explorer.
pub const DIFFICULTIES: Region =
    Region { resizable: Some((70.0, 400.0)), ..region("difficulties", Dock::Bottom, 164.0) };
pub const TOOLBAR: Region = region("toolbar", Dock::Top, 30.0);
pub const TABS: Region = region("tabs", Dock::Top, 32.0);
pub const TIMELINE: Region = region("timeline", Dock::Top, 60.0);
pub const SEEK: Region = region("seek", Dock::Bottom, 34.0);
pub const PANEL: Region = Region { resizable: Some((80.0, 400.0)), ..region("panel", Dock::Bottom, 148.0) };
pub const TOOLS: Region = region("tools", Dock::Left, 46.0);
pub const TOGGLES: Region = region("toggles", Dock::Right, 78.0);
/// The rest of the window.
pub const PLAYFIELD: &str = "playfield";

pub const MINIMUM: [f32; 2] = [960.0, 600.0];

/// Selected objects on the playfield, which is dark in both themes.
pub const SELECTED: Color32 = DARK.selected;

/// The colours of a theme.
#[derive(Debug, PartialEq)]
pub struct Colours {
    pub is_dark: bool,
    pub background: Color32,
    /// Explorer and panel.
    pub sunken: Color32,
    /// Text fields and pages of text.
    pub field: Color32,
    pub line: Color32,
    pub text: Color32,
    /// Text and icons that stand out, also on `active`.
    pub strong: Color32,
    /// Text that is less important.
    pub dim: Color32,
    /// The chosen tool, toggle or row.
    pub active: Color32,
    /// The line at the active tab.
    pub accent: Color32,
    /// Selected objects on the timeline.
    pub selected: Color32,
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const DARK: Colours = Colours {
    is_dark: true,
    background: hex(0x1b1b1b),
    sunken: hex(0x181818),
    field: hex(0x121212),
    line: hex(0x333333),
    text: hex(0xb4b4b4),
    strong: hex(0xffffff),
    dim: hex(0x787878),
    active: hex(0x005c80),
    accent: hex(0x0092cc),
    selected: hex(0xffd23c),
};

pub const LIGHT: Colours = Colours {
    is_dark: false,
    background: hex(0xf3f3f3),
    sunken: hex(0xeaeaea),
    field: hex(0xffffff),
    line: hex(0xcccccc),
    text: hex(0x3c3c3c),
    strong: hex(0x000000),
    dim: hex(0x757575),
    active: hex(0xaed8ec),
    accent: hex(0x0078ae),
    selected: hex(0xe08600),
};

/// The colours of the current theme.
pub fn colours(ctx: &egui::Context) -> &'static Colours {
    if ctx.theme() == egui::Theme::Dark { &DARK } else { &LIGHT }
}

/// How bright a colour looks, from 0 to 1.
fn brightness(c: Color32) -> f32 {
    let [r, g, b, _] = c.to_array().map(f32::from);
    (0.3 * r + 0.59 * g + 0.11 * b) / 255.0
}

impl Colours {
    /// A grey of the dark theme, or its opposite.
    pub fn grey(&self, level: u8) -> Color32 {
        Color32::from_gray(if self.is_dark { level } else { 255 - level })
    }

    /// Makes a surface stand out a little.
    pub fn veil(&self, alpha: u8) -> Color32 {
        if self.is_dark { Color32::from_white_alpha(alpha) } else { Color32::from_black_alpha(alpha) }
    }

    /// Text on a combo colour. White as on the playfield, unless a light theme would leave it
    /// without contrast.
    pub fn on_colour(&self, c: Color32) -> Color32 {
        if self.is_dark || brightness(c) < 0.6 { Color32::WHITE } else { Color32::BLACK }
    }

    /// A bright colour for text and thin lines, made darker if it could not be seen on a light
    /// surface.
    pub fn legible(&self, c: Color32) -> Color32 {
        const DARKEST: f32 = 0.38;
        let brightness = brightness(c);
        if self.is_dark || brightness <= DARKEST {
            return c;
        }
        let [r, g, b, _] = c.to_array().map(|v| (f32::from(v) * DARKEST / brightness) as u8);
        Color32::from_rgb(r, g, b)
    }
}

impl Region {
    /// The egui panel for this region. `size` is what the user resized it to.
    pub fn panel(&self, size: Option<f32>, fill: Color32, margin: Margin) -> egui::Panel {
        let id = egui::Id::unique(self.id);
        let panel = match self.dock {
            Dock::Top => egui::Panel::top(id),
            Dock::Bottom => egui::Panel::bottom(id),
            Dock::Left => egui::Panel::left(id),
            Dock::Right => egui::Panel::right(id),
        };
        let panel = panel.frame(egui::Frame::new().fill(fill).inner_margin(margin));
        match self.resizable {
            Some((low, high)) => panel
                .resizable(true)
                .drag_to_open(false)
                .default_size(size.unwrap_or(self.size).clamp(low, high))
                .size_range(low..=high),
            None => panel.resizable(false).exact_size(self.size),
        }
    }
}

/// Where the regions were last drawn, in the order in which they take their space.
#[derive(Default)]
pub struct Drawn(pub Vec<(&'static str, Rect)>);

impl Drawn {
    pub fn get(&self, id: &str) -> Option<Rect> {
        self.0.iter().find(|r| r.0 == id).map(|r| r.1)
    }
}

/// Prepares both themes. The dark one is used until another is chosen.
pub fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    for (theme, c) in [(egui::Theme::Dark, &DARK), (egui::Theme::Light, &LIGHT)] {
        ctx.style_mut_of(theme, |style| {
            let v = &mut style.visuals;
            (v.panel_fill, v.window_fill) = (c.background, c.background);
            v.extreme_bg_color = c.field;
            v.faint_bg_color = c.sunken;
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c.line);
            v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, c.text);
            v.widgets.inactive.fg_stroke = Stroke::new(1.0, c.text);
            if !c.is_dark {
                // Checkboxes and the lines of sliders could hardly be seen.
                v.widgets.inactive.bg_fill = Color32::from_gray(0xcf);
            }
            v.selection.bg_fill = c.active;
            v.selection.stroke = Stroke::new(1.0, c.strong);
            style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        });
    }
}

#[cfg(test)]
pub mod definition {
    //! Reads the parts of the layout file that the window is compared with. It uses only a
    //! small part of TOML: one value per line.

    use super::*;

    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Defined {
        pub id: String,
        pub dock: String,
        /// The region that it takes its space from. Empty for the window.
        pub parent: String,
        pub size: f32,
        pub resizable: Option<(f32, f32)>,
        pub hideable: bool,
        pub open: bool,
        pub items: Vec<String>,
    }

    pub struct Definition {
        pub reference: egui::Vec2,
        pub minimum: egui::Vec2,
        pub regions: Vec<Defined>,
        pub colours: Vec<(String, Color32)>,
        pub light: Vec<(String, Color32)>,
    }

    fn pair(value: &str) -> (f32, f32) {
        let mut numbers = value.trim_matches(['[', ']']).split(',').map(|n| n.trim().parse().unwrap());
        (numbers.next().unwrap(), numbers.next().unwrap())
    }

    pub fn read() -> Definition {
        let text = include_str!("../docs/v2-layout.toml");
        let mut section = "";
        let (mut reference, mut minimum) = (egui::Vec2::ZERO, egui::Vec2::ZERO);
        let (mut regions, mut colours, mut light): (Vec<Defined>, _, _) = (vec![], vec![], vec![]);
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line;
                if section == "[[region]]" {
                    regions.push(Defined::default());
                }
                continue;
            }
            let Some((key, value)) = line.split_once(" = ").filter(|_| !line.starts_with('#')) else {
                continue;
            };
            let comment = |v: &str| v.split(" # ").next().unwrap().trim().to_string();
            let (value, text) = (comment(value), |v: &str| v.trim_matches('"').to_string());
            match (section, key) {
                ("[window]", "reference") => reference = pair(&value).into(),
                ("[window]", "minimum") => minimum = pair(&value).into(),
                ("[colours]", name) => {
                    colours.push((name.to_string(), Color32::from_hex(&text(&value)).unwrap()));
                }
                ("[light]", name) => {
                    light.push((name.to_string(), Color32::from_hex(&text(&value)).unwrap()));
                }
                ("[[region]]", key) => {
                    let r = regions.last_mut().unwrap();
                    match key {
                        "id" => r.id = text(&value),
                        "parent" => r.parent = text(&value),
                        "dock" => r.dock = text(&value),
                        "size" => r.size = value.parse().unwrap(),
                        "resizable" => r.resizable = Some(pair(&value)),
                        "hideable" => r.hideable = value == "true",
                        "open" => r.open = value == "true",
                        "items" => {
                            let inner = value.trim_matches(['[', ']']);
                            r.items = inner.split("\", \"").map(text).collect();
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Definition { reference, minimum, regions, colours, light }
    }

    #[test]
    fn the_constants_match_the_layout_file() {
        let d = read();
        assert_eq!(d.minimum, MINIMUM.into());
        let regions =
            [MENU, STATUS, EXPLORER, DIFFICULTIES, TOOLBAR, TABS, TIMELINE, PANEL, SEEK, TOOLS, TOGGLES];
        assert_eq!(d.regions.len(), regions.len() + 1);
        for (r, defined) in regions.iter().zip(&d.regions) {
            let dock = format!("{:?}", r.dock).to_lowercase();
            assert_eq!((r.id, dock.as_str()), (defined.id.as_str(), defined.dock.as_str()));
            assert_eq!((r.size, r.resizable), (defined.size, defined.resizable), "{}", r.id);
        }
        let last = d.regions.last().unwrap();
        assert_eq!((last.id.as_str(), last.dock.as_str()), (PLAYFIELD, "fill"));
        let named = |c: &Colours| {
            let colours = [
                ("background", c.background),
                ("sunken", c.sunken),
                ("field", c.field),
                ("line", c.line),
                ("text", c.text),
                ("strong", c.strong),
                ("dim", c.dim),
                ("active", c.active),
                ("accent", c.accent),
                ("selected", c.selected),
            ];
            colours.map(|(name, c)| (name.to_string(), c)).to_vec()
        };
        let mut dark = named(&DARK);
        dark.push(("edge".into(), crate::rendering::EDGE));
        assert_eq!((d.colours, d.light), (dark, named(&LIGHT)));
    }

    #[test]
    fn bright_colours_can_be_seen_on_light_surfaces() {
        let gold = Color32::from_rgb(255, 210, 60);
        assert_eq!(DARK.legible(gold), gold);
        let darker = LIGHT.legible(gold);
        assert!(darker.r() < 130 && darker.r() > darker.b(), "{darker:?}");
        assert_eq!(LIGHT.legible(darker), darker);
        assert_eq!(LIGHT.legible(LIGHT.text), LIGHT.text);
    }
}
