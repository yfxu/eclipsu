//! The images of a stable skin. Each is read when it is first drawn. An image that is missing
//! or broken leaves the look of this editor in its place, and an empty one hides it.

use crate::rendering::colour;
use egui::{Color32, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2, pos2, vec2};
use osu_core::beatmap::colours::Rgb;
use osu_core::editor::find_file;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Width of a full hit circle in a skin's images.
pub const CIRCLE: f32 = 128.0;
/// Stable shows spinners on a screen of 1024x768 instead of 640x480.
const SPINNER_SCALE: f32 = 0.625;
/// The parts of the newer spinners are made larger than they are shown.
const NEW_SPINNER_SCALE: f32 = SPINNER_SCALE * 0.8;
/// Combo numbers are shown smaller than the images.
const NUMBER_SCALE: f32 = 0.8;
/// No image of the playfield is larger, not even for spinners with `@2x`.
const MAX_SIDE: u32 = 4096;

#[derive(Clone)]
pub enum Look {
    Missing,
    /// The image is there, but transparent.
    Hidden,
    Image {
        texture: TextureHandle,
        /// In pixels of a normal image, also for those with `@2x`.
        size: Vec2,
        /// Whether it has no colours. Only looked at for slider balls.
        grey: bool,
    },
}

#[derive(Debug, PartialEq)]
struct Ini {
    border: Option<Rgb>,
    track: Option<Rgb>,
    spinner: Rgb,
    ball: Rgb,
    /// Whether the slider ball takes the combo colour.
    tints_ball: bool,
    combos: Vec<Rgb>,
    number_prefix: String,
    number_overlap: f32,
    overlay_above_number: bool,
    /// Frames per second of animations, if the skin says so.
    frame_rate: Option<f64>,
}

pub struct Skin {
    folder: PathBuf,
    ini: Ini,
    looks: RefCell<HashMap<String, Look>>,
    /// Whether the `@2x` images are used, because circles are shown larger than normal ones.
    sharp: Cell<bool>,
}

/// The names of the skins in a folder.
pub fn skins(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let folders = entries.filter(|e| e.path().is_dir());
    let mut names: Vec<String> = folders.map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

fn rgb(value: &str) -> Option<Rgb> {
    let mut parts = value.split(',').map(|p| p.trim().parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

impl Ini {
    fn parse(text: &str) -> Self {
        let mut ini = Self {
            border: None,
            track: None,
            spinner: [77, 139, 217],
            ball: [255; 3],
            tints_ball: false,
            combos: vec![],
            number_prefix: "default".into(),
            number_overlap: -2.0,
            overlay_above_number: true,
            frame_rate: None,
        };
        let mut section = String::new();
        let mut combos = [None; 8];
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.starts_with("//") {
                continue;
            }
            if let Some(name) = line.strip_prefix('[') {
                section = name.trim_end_matches(']').trim().to_lowercase();
                continue;
            }
            let Some((key, value)) = line.split_once(':') else { continue };
            let (key, value) = (key.trim(), value.split("//").next().unwrap_or("").trim());
            match (section.as_str(), key) {
                // Stable also accepts the misspelt one.
                ("general", "HitCircleOverlayAboveNumber" | "HitCircleOverlayAboveNumer") => {
                    ini.overlay_above_number = value != "0";
                }
                ("general", "AnimationFramerate") => {
                    ini.frame_rate = value.parse().ok().filter(|n| *n > 0.0);
                }
                ("general", "AllowSliderBallTint") => ini.tints_ball = value == "1",
                ("colours", "SliderBall") => ini.ball = rgb(value).unwrap_or(ini.ball),
                ("colours", "SliderBorder") => ini.border = rgb(value),
                ("colours", "SliderTrackOverride") => ini.track = rgb(value),
                ("colours", "SpinnerApproachCircle") => ini.spinner = rgb(value).unwrap_or(ini.spinner),
                ("colours", key) => {
                    let number = key.strip_prefix("Combo").and_then(|n| n.parse::<usize>().ok());
                    if let Some(slot) = number.and_then(|n| combos.get_mut(n.wrapping_sub(1))) {
                        *slot = rgb(value);
                    }
                }
                ("fonts", "HitCirclePrefix") if !value.is_empty() => ini.number_prefix = value.into(),
                ("fonts", "HitCircleOverlap") => {
                    ini.number_overlap = value.parse().unwrap_or(ini.number_overlap);
                }
                _ => {}
            }
        }
        ini.combos = combos.into_iter().flatten().collect();
        ini
    }
}

impl Skin {
    pub fn open(folder: &Path) -> Option<Self> {
        if !folder.is_dir() {
            return None;
        }
        let text = find_file(folder, "skin.ini").and_then(|f| std::fs::read(f).ok()).unwrap_or_default();
        Some(Self {
            folder: folder.into(),
            ini: Ini::parse(&String::from_utf8_lossy(&text)),
            looks: RefCell::default(),
            sharp: Cell::new(false),
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Used if the map does not choose its own.
    pub fn combo_colours(&self) -> &[Rgb] {
        &self.ini.combos
    }

    pub fn slider_border(&self) -> Option<Color32> {
        self.ini.border.map(colour)
    }

    pub fn slider_track(&self) -> Option<Color32> {
        self.ini.track.map(colour)
    }

    pub fn overlay_above_number(&self) -> bool {
        self.ini.overlay_above_number
    }

    /// Says how large a full circle is on the screen, in its pixels. Once the sharper images
    /// were used they stay, so that changing the size of the window does not read them often.
    pub fn set_circle_size(&self, pixels: f32) {
        if pixels > CIRCLE && !self.sharp.replace(true) {
            self.looks.borrow_mut().clear();
        }
    }

    /// The images of an animation, or the only one. Empty if there is none.
    pub fn frames(&self, ctx: &Context, name: &str) -> Vec<Look> {
        let numbered = (0..).map(|n| self.look(ctx, &format!("{name}-{n}")));
        let frames: Vec<Look> = numbered.take_while(|l| !l.is_missing()).collect();
        if frames.is_empty() {
            Some(self.look(ctx, name)).into_iter().filter(|l| !l.is_missing()).collect()
        } else {
            frames
        }
    }

    /// How long each frame of an animation is shown, in milliseconds. Without a setting, all
    /// of them together take a second.
    pub fn frame_time(&self, frames: usize) -> f64 {
        1000.0 / self.ini.frame_rate.unwrap_or(frames.max(1) as f64)
    }

    /// The image with this name, without its extension.
    pub fn look(&self, ctx: &Context, name: &str) -> Look {
        if let Some(look) = self.looks.borrow().get(name) {
            return look.clone();
        }
        // Spinners are so large that the normal images are sharp enough.
        let sharp = self.sharp.get() && !name.starts_with("spinner-");
        let look = self.read(ctx, name, sharp);
        self.looks.borrow_mut().insert(name.into(), look.clone());
        look
    }

    fn read(&self, ctx: &Context, name: &str, sharp: bool) -> Look {
        for (suffix, scale) in if sharp { [("@2x", 2.0), ("", 1.0)] } else { [("", 1.0), ("@2x", 2.0)] } {
            let file = find_file(&self.folder, &format!("{name}{suffix}.png"));
            // A broken one counts as missing.
            let Some(image) = file.and_then(|f| read_image(&f)) else { continue };
            if image.pixels().iter().all(|p| p.a() == 0) {
                return Look::Hidden;
            }
            let grey = name.starts_with("sliderb") && image.pixels().iter().all(is_grey);
            let size = image.resolution().map(|s| s as f32 / scale);
            let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            let texture = ctx.load_texture(name, image, options);
            return Look::Image { texture, size: size.into(), grey };
        }
        Look::Missing
    }

    /// Draws the number in the middle of a circle. `scale` is in points per skin pixel.
    /// Returns whether the skin has all of its digits.
    pub fn paint_number(&self, painter: &Painter, at: Pos2, number: u32, scale: f32, tint: Color32) -> bool {
        let digit = |d: char| self.look(painter.ctx(), &format!("{}-{d}", self.ini.number_prefix));
        let digits: Vec<Look> = number.to_string().chars().map(digit).collect();
        if digits.iter().any(|d| matches!(d, Look::Missing)) {
            return false;
        }
        let scale = scale * NUMBER_SCALE;
        let width = |d: &Look| if let Look::Image { size, .. } = d { size.x } else { 0.0 };
        let overlap = self.ini.number_overlap;
        let total = digits.iter().map(width).sum::<f32>() - overlap * (digits.len() - 1) as f32;
        let mut x = -total / 2.0;
        for d in &digits {
            let middle = at + vec2(x + width(d) / 2.0, 0.0) * scale;
            d.paint(painter, middle, scale, 0.0, tint);
            x += width(d) - overlap;
        }
        true
    }

    /// Draws the slider ball, rolling in the direction of `angle`. `scale` is in points per skin
    /// pixel, `time` the milliseconds since the start, and `velocity` osu! pixels per millisecond.
    /// Returns `false` if the skin has none.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_ball(
        &self,
        painter: &Painter,
        at: Pos2,
        scale: f32,
        angle: f32,
        time: f64,
        velocity: f64,
        combo: Color32,
    ) -> bool {
        /// As in osu!(lazer), larger ones are shown smaller.
        const LARGEST: f32 = CIRCLE * 3.0;
        const FRAME: f64 = 1000.0 / 60.0;
        let look = |name: &str| self.look(painter.ctx(), name);
        let frames = (0..).map(|n| look(&format!("sliderb{n}"))).take_while(|l| !l.is_missing()).count();
        let ball = if frames > 0 {
            // Faster sliders have a faster animation.
            let length = (0.15 / velocity.max(0.001) * FRAME).max(FRAME);
            look(&format!("sliderb{}", (time.max(0.0) / length) as usize % frames))
        } else {
            look("sliderb")
        };
        if ball.is_missing() {
            return false;
        }
        let paint = |look: &Look, angle, tint| {
            let size = if let Look::Image { size, .. } = look { size.max_elem() } else { 0.0 };
            look.paint(painter, at, scale * (LARGEST / size.max(1.0)).min(1.0), angle, tint);
        };
        // Balls like the one of osu! itself are grey, with gaps. It is shown in the combo's
        // colour on a black disc. Grey ones that are larger than a circle are a glow around it.
        let is_plain = matches!(&ball, Look::Image { size, grey: true, .. } if size.max_elem() <= CIRCLE);
        const BLACK: Color32 = Color32::from_gray(5);
        // The parts around the ball do not turn. The last one only adds light.
        match (look("sliderb-nd"), &ball) {
            (Look::Missing, Look::Image { size, .. }) if is_plain => {
                // A little smaller, so that it does not show around the edge.
                painter.circle_filled(at, size.min_elem() / 2.0 * scale * 0.98, BLACK);
            }
            (disc, _) => paint(&disc, 0.0, BLACK),
        }
        let is_tinted = is_plain || self.ini.tints_ball;
        paint(&ball, angle, if is_tinted { combo } else { colour(self.ini.ball) });
        paint(&look("sliderb-spec"), 0.0, Color32::from_rgba_premultiplied(255, 255, 255, 0));
        true
    }

    /// Draws a spinner. `scale` is in points per osu! pixel, `left` is how much of the time is
    /// left, or `None` to not show it, and `time` the milliseconds since the start. Returns `false` if the skin has none.
    pub fn paint_spinner(
        &self,
        painter: &Painter,
        at: Pos2,
        scale: f32,
        left: Option<f32>,
        time: f32,
        opacity: f32,
    ) -> bool {
        let look = |name| self.look(painter.ctx(), name);
        let white = Color32::WHITE.gamma_multiply(opacity);
        // As fast as the automatic player of the game: 477 turns per minute.
        let angle = time.max(0.0) * 0.05;
        let background = look("spinner-background");
        let is_old = !matches!(background, Look::Missing);
        let (parts, size) = if is_old {
            (vec![(background, 0.0), (look("spinner-circle"), 1.0)], SPINNER_SCALE)
        } else {
            let part = |name, speed| (look(name), speed);
            let parts = vec![
                part("spinner-bottom", 1.0 / 7.0),
                part("spinner-top", 0.5),
                part("spinner-middle2", 1.0),
                part("spinner-middle", 0.0),
            ];
            (parts, NEW_SPINNER_SCALE)
        };
        if parts.iter().all(|p| matches!(p.0, Look::Missing)) {
            return false;
        }
        for (part, speed) in &parts {
            part.paint(painter, at, scale * size, angle * speed, white);
        }
        if let Some(left) = left {
            let approach = look("spinner-approachcircle");
            let tint = colour(self.ini.spinner).gamma_multiply(opacity);
            approach.paint(painter, at, scale * SPINNER_SCALE * (0.1 + 1.76 * left), 0.0, tint);
        }
        true
    }
}

impl Look {
    /// Draws the image around a point. `scale` is in points per skin pixel, and `angle` is
    /// clockwise.
    pub fn paint(&self, painter: &Painter, at: Pos2, scale: f32, angle: f32, tint: Color32) {
        let Self::Image { texture, size, .. } = self else { return };
        let rect = Rect::from_center_size(at, *size * scale);
        let mut mesh = egui::Mesh::with_texture(texture.id());
        mesh.add_rect_with_uv(rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        if angle != 0.0 {
            mesh.rotate(egui::emath::Rot2::from_angle(angle), at);
        }
        painter.add(mesh);
    }

    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }
}

fn is_grey(p: &Color32) -> bool {
    let (low, high) = (p.r().min(p.g()).min(p.b()), p.r().max(p.g()).max(p.b()));
    high - low <= 8
}

fn read_image(file: &Path) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::open(file).ok()?.with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(MAX_SIDE), Some(MAX_SIDE));
    reader.limits(limits);
    let image = reader.decode().ok()?.into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_settings_of_a_skin() {
        let ini = Ini::parse(
            "// comment\n[General]\nAnimationFramerate: 24\nHitCircleOverlayAboveNumer: 0\n[Colours]\nCombo1 : 245,223,127\n\
             Combo2: 1, 2, 3 // light\nCombo9: 1,1,1\nSliderBorder: 255,239,191\n[Fonts]\nHitCirclePrefix: a\\b\n\
             HitCircleOverlap: 8\n[Mania]\nSliderBorder: 0,0,0\nCombo3: 0,0,0\n",
        );
        assert_eq!(ini.combos, [[245, 223, 127], [1, 2, 3]]);
        assert_eq!((ini.border, ini.track), (Some([255, 239, 191]), None));
        assert_eq!((ini.number_prefix.as_str(), ini.number_overlap), ("a\\b", 8.0));
        assert!(!ini.overlay_above_number && !ini.tints_ball && ini.frame_rate == Some(24.0));
        let default = Ini::parse("");
        assert_eq!((default.number_prefix.as_str(), default.number_overlap), ("default", -2.0));
        assert!(default.overlay_above_number && default.combos.is_empty());
        assert_eq!(Ini::parse("[General]\nAnimationFramerate: -1").frame_rate, None);
    }

    #[test]
    fn missing_empty_and_sharp_images_differ() {
        let folder = std::env::temp_dir().join(format!("osu-skin-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("Fonts")).unwrap();
        let save = |name: &str, side: u32, alpha: u8| {
            image::RgbaImage::from_pixel(side, side, image::Rgba([9, 9, 9, alpha]))
                .save(folder.join(name))
                .unwrap();
        };
        save("HitCircle.png", 128, 255);
        save("hitcircle@2x.png", 256, 255);
        save("sliderendcircle.png", 1, 0);
        save("spinner-top.png", 10, 255);
        save("spinner-top@2x.png", 20, 255);
        save("Fonts/n-1.png", 30, 255);
        std::fs::write(folder.join("reversearrow.png"), "no image").unwrap();
        std::fs::write(folder.join("skin.ini"), "[Fonts]\nHitCirclePrefix: fonts\\n\n").unwrap();
        let skin = Skin::open(&folder).unwrap();
        let ctx = Context::default();
        let image = |name: &str| match skin.look(&ctx, name) {
            Look::Image { texture, size, .. } => (texture.resolution()[0], size.x),
            _ => panic!("{name}"),
        };
        assert_eq!(image("hitcircle"), (128, 128.0));
        skin.set_circle_size(128.0);
        assert_eq!(image("hitcircle"), (128, 128.0));
        skin.set_circle_size(129.0);
        assert_eq!(image("hitcircle"), (256, 128.0), "sharper, but as large as before");
        assert_eq!(image("spinner-top"), (10, 10.0));
        assert!(matches!(skin.look(&ctx, "sliderendcircle"), Look::Hidden));
        assert!(
            skin.look(&ctx, "reversearrow").is_missing() && skin.look(&ctx, "approachcircle").is_missing()
        );

        let painter = Painter::new(ctx, egui::LayerId::background(), Rect::EVERYTHING);
        assert!(skin.paint_number(&painter, Pos2::ZERO, 11, 1.0, Color32::WHITE));
        assert!(!skin.paint_ball(&painter, Pos2::ZERO, 1.0, 0.0, 0.0, 1.0, Color32::RED));
        save("sliderb0.png", 118, 255);
        let again = Skin::open(&folder).unwrap();
        assert!(again.paint_ball(&painter, Pos2::ZERO, 1.0, 0.0, 5000.0, 1.0, Color32::RED));
        assert!(!skin.paint_number(&painter, Pos2::ZERO, 12, 1.0, Color32::WHITE), "there is no 2");
        let is_grey = |s: &Skin| matches!(s.look(painter.ctx(), "sliderb0"), Look::Image { grey: true, .. });
        assert!(is_grey(&again));
        let red = image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 9, 9, 255]));
        red.save(folder.join("sliderb0.png")).unwrap();
        assert!(!is_grey(&Skin::open(&folder).unwrap()));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(Skin::open(&folder).is_none());
    }
}
