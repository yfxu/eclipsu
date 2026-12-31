//! Reads and shows an image: the background of the open map, or an image in a tab.

use egui::{Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions, pos2, vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::SystemTime;

/// Larger images are made smaller, to save memory.
const MAX_SIZE: (u32, u32) = (1920, 1080);

/// An image and its size in the file.
pub(super) type Read = (ColorImage, (u32, u32));

/// How many images are kept, with about 8 MB each at most.
const KEPT: usize = 8;

#[derive(Clone)]
struct Image {
    file: PathBuf,
    modified: Option<SystemTime>,
    texture: TextureHandle,
    /// The size in the file, in pixels.
    size: (u32, u32),
}

type Reading = (Option<SystemTime>, Receiver<Result<Read, String>>);

#[derive(Default)]
pub struct Background {
    /// The image that is shown or being read.
    file: Option<PathBuf>,
    reading: Option<Reading>,
    /// While another image is read, this is still the one before, so that nothing flashes.
    shown: Option<Image>,
    /// The images that were shown last, the latest at the end.
    kept: Vec<Image>,
}

impl Background {
    /// Shows `file`, and reads it if it is not kept from before, without waiting for it.
    /// Returns why it could not be read, once.
    pub fn update(&mut self, ctx: &Context, file: Option<&Path>) -> Result<(), String> {
        if self.file.as_deref() != file {
            self.file = file.map(Path::to_path_buf);
            self.reading = None;
            match file {
                Some(file) => self.choose(ctx, file),
                None => self.shown = None,
            }
        }
        let Some((modified, reading)) = &self.reading else { return Ok(()) };
        let result = match reading.try_recv() {
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => Err("it is damaged".into()),
            Ok(result) => result,
        };
        let modified = *modified;
        (self.reading, self.shown) = (None, None);
        let (image, size) = result?;
        let texture = ctx.load_texture("image", image, TextureOptions::LINEAR);
        let image = Image { file: self.file.clone().unwrap_or_default(), modified, texture, size };
        self.shown = Some(image.clone());
        self.kept.push(image);
        if self.kept.len() > KEPT {
            self.kept.remove(0);
        }
        Ok(())
    }

    fn choose(&mut self, ctx: &Context, file: &Path) {
        let modified = std::fs::metadata(file).and_then(|m| m.modified()).ok();
        if let Some(i) = self.kept.iter().position(|image| image.file == file) {
            let image = self.kept.remove(i);
            // Otherwise the file was changed.
            if image.modified == modified {
                self.shown = Some(image.clone());
                self.kept.push(image);
                return;
            }
        }
        let (sender, receiver) = channel();
        let (file, ctx) = (file.to_path_buf(), ctx.clone());
        self.reading = Some((modified, receiver));
        std::thread::spawn(move || {
            // Nobody waits for it any more if another map was opened.
            if sender.send(read(&file)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// Frees the images that are not needed any more.
    pub fn retain(&mut self, is_needed: impl Fn(&Path) -> bool) {
        self.kept.retain(|image| is_needed(&image.file));
    }

    /// Fills `area` with the image, cutting off what does not fit. As it gets less opaque, white
    /// shows through. The brightness makes both darker. All values are from 0 to 1.
    pub fn paint(&self, painter: &Painter, area: Rect, brightness: f32, opacity: f32) {
        let grey = Color32::from_gray((brightness * 255.0).round() as u8);
        let Some(Image { texture, .. }) = &self.shown else {
            painter.rect_filled(area, 0.0, grey.gamma_multiply(1.0 - opacity));
            return;
        };
        if opacity < 1.0 {
            painter.rect_filled(area, 0.0, grey);
        }
        let part = visible_part(texture.resolution_vec2(), area.size());
        painter.image(texture.id(), area, part, grey.gamma_multiply(opacity));
    }

    /// The image and its size in the file, once it was read.
    pub fn image(&self) -> Option<(egui::TextureId, (u32, u32))> {
        self.shown.as_ref().map(|image| (image.texture.id(), image.size))
    }

    #[cfg(test)]
    pub fn is_shown(&self) -> bool {
        self.shown.is_some() && self.reading.is_none()
    }

    #[cfg(test)]
    pub fn kept(&self) -> usize {
        self.kept.len()
    }
}

/// The centre of an image that has the shape of `area`, in texture coordinates.
fn visible_part(image: egui::Vec2, area: egui::Vec2) -> Rect {
    let scale = (area.x / image.x).max(area.y / image.y);
    let size = if scale > 0.0 { area / (image * scale) } else { vec2(1.0, 1.0) };
    Rect::from_center_size(pos2(0.5, 0.5), size)
}

pub(super) fn read(file: &Path) -> Result<Read, String> {
    // Files with the wrong extension exist.
    let reader = image::ImageReader::open(file).and_then(|r| r.with_guessed_format());
    let mut image = reader.map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    let original = (image.width(), image.height());
    if image.width() > MAX_SIZE.0 || image.height() > MAX_SIZE.1 {
        image = image.thumbnail(MAX_SIZE.0, MAX_SIZE.1);
    }
    let size = [image.width() as usize, image.height() as usize];
    let image = if image.color().has_alpha() {
        ColorImage::from_rgba_unmultiplied(size, image.into_rgba8().as_raw())
    } else {
        ColorImage::from_rgb(size, image.into_rgb8().as_raw())
    };
    Ok((image, original))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_cut_and_not_stretched() {
        let part = visible_part(vec2(1600.0, 900.0), vec2(800.0, 600.0));
        assert!((part.width() - 0.75).abs() < 1e-6 && (part.height() - 1.0).abs() < 1e-6);
        let part = visible_part(vec2(400.0, 800.0), vec2(800.0, 800.0));
        assert!((part.width() - 1.0).abs() < 1e-6 && (part.height() - 0.5).abs() < 1e-6);
    }
}
