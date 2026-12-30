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
pub const STATUS: Region = region("status", Dock::Bottom, 22.0);
pub const EXPLORER: Region =
    Region { resizable: Some((160.0, 480.0)), ..region("explorer", Dock::Left, 232.0) };
pub const TABS: Region = region("tabs", Dock::Top, 32.0);
pub const TIMELINE: Region = region("timeline", Dock::Top, 60.0);
pub const SEEK: Region = region("seek", Dock::Bottom, 34.0);
pub const PANEL: Region = Region { resizable: Some((80.0, 400.0)), ..region("panel", Dock::Bottom, 148.0) };
pub const TOOLS: Region = region("tools", Dock::Left, 46.0);
pub const TOGGLES: Region = region("toggles", Dock::Right, 70.0);
/// The rest of the window.
pub const PLAYFIELD: &str = "playfield";

pub const MINIMUM: [f32; 2] = [960.0, 600.0];

pub const BACKGROUND: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x1b);
/// Explorer and panel.
pub const SUNKEN: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
pub const LINE: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
pub const TEXT: Color32 = Color32::from_rgb(0xb4, 0xb4, 0xb4);
/// The chosen tool, toggle or row.
pub const ACTIVE: Color32 = Color32::from_rgb(0x00, 0x5c, 0x80);
/// The line at the active tab.
pub const ACCENT: Color32 = Color32::from_rgb(0x00, 0x92, 0xcc);
pub const SELECTED: Color32 = Color32::from_rgb(0xff, 0xd2, 0x3c);
/// Text that is less important.
pub const DIM: Color32 = Color32::from_rgb(0x78, 0x78, 0x78);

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

pub fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        let v = &mut style.visuals;
        (v.panel_fill, v.window_fill) = (BACKGROUND, BACKGROUND);
        v.extreme_bg_color = Color32::from_gray(0x12);
        v.faint_bg_color = SUNKEN;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        v.selection.bg_fill = ACTIVE;
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    });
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
    }

    fn pair(value: &str) -> (f32, f32) {
        let mut numbers = value.trim_matches(['[', ']']).split(',').map(|n| n.trim().parse().unwrap());
        (numbers.next().unwrap(), numbers.next().unwrap())
    }

    pub fn read() -> Definition {
        let text = include_str!("../docs/v2-layout.toml");
        let mut section = "";
        let (mut reference, mut minimum) = (egui::Vec2::ZERO, egui::Vec2::ZERO);
        let (mut regions, mut colours): (Vec<Defined>, _) = (vec![], vec![]);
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
                ("[[region]]", key) => {
                    let r = regions.last_mut().unwrap();
                    match key {
                        "id" => r.id = text(&value),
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
        Definition { reference, minimum, regions, colours }
    }

    #[test]
    fn the_constants_match_the_layout_file() {
        let d = read();
        assert_eq!(d.minimum, MINIMUM.into());
        let regions = [MENU, STATUS, EXPLORER, TABS, TIMELINE, SEEK, PANEL, TOOLS, TOGGLES];
        assert_eq!(d.regions.len(), regions.len() + 1);
        for (r, defined) in regions.iter().zip(&d.regions) {
            let dock = format!("{:?}", r.dock).to_lowercase();
            assert_eq!((r.id, dock.as_str()), (defined.id.as_str(), defined.dock.as_str()));
            assert_eq!((r.size, r.resizable), (defined.size, defined.resizable), "{}", r.id);
        }
        let last = d.regions.last().unwrap();
        assert_eq!((last.id.as_str(), last.dock.as_str()), (PLAYFIELD, "fill"));
        let ours = [
            ("background", BACKGROUND),
            ("sunken", SUNKEN),
            ("line", LINE),
            ("text", TEXT),
            ("active", ACTIVE),
            ("accent", ACCENT),
            ("selected", SELECTED),
            ("edge", crate::rendering::EDGE),
        ];
        assert_eq!(d.colours, ours.map(|(name, c)| (name.to_string(), c)));
    }
}
