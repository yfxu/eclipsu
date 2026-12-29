//! The background image of the open map.

use egui::{Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions, pos2, vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Larger images are made smaller, to save memory.
const MAX_SIZE: (u32, u32) = (1920, 1080);

#[derive(Default)]
pub struct Background {
    /// The image that is shown or being read.
    file: Option<PathBuf>,
    reading: Option<Receiver<Result<ColorImage, String>>>,
    texture: Option<TextureHandle>,
}

impl Background {
    /// Reads `file` if it is another one than before, without waiting for it. `None` frees
    /// the image. Returns why it could not be read, once.
    pub fn update(&mut self, ctx: &Context, file: Option<&Path>) -> Result<(), String> {
        if self.file.as_deref() != file {
            *self = Self { file: file.map(Path::to_path_buf), ..Self::default() };
            if let Some(file) = self.file.clone() {
                let (sender, receiver) = channel();
                let ctx = ctx.clone();
                self.reading = Some(receiver);
                std::thread::spawn(move || {
                    // Nobody waits for it any more if another map was opened.
                    if sender.send(read(&file)).is_ok() {
                        ctx.request_repaint();
                    }
                });
            }
        }
        let Some(reading) = &self.reading else { return Ok(()) };
        let result = match reading.try_recv() {
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => Err("it is damaged".into()),
            Ok(result) => result,
        };
        self.reading = None;
        self.texture = Some(ctx.load_texture("background", result?, TextureOptions::LINEAR));
        Ok(())
    }

    /// Fills `area` with the image, cutting off what does not fit. Brightness is from 0 to 1.
    pub fn paint(&self, painter: &Painter, area: Rect, brightness: f32) {
        let Some(texture) = &self.texture else { return };
        let part = visible_part(texture.resolution_vec2(), area.size());
        painter.image(texture.id(), area, part, Color32::from_gray((brightness * 255.0).round() as u8));
    }

    #[cfg(test)]
    pub fn is_shown(&self) -> bool {
        self.texture.is_some()
    }
}

/// The centre of an image that has the shape of `area`, in texture coordinates.
fn visible_part(image: egui::Vec2, area: egui::Vec2) -> Rect {
    let scale = (area.x / image.x).max(area.y / image.y);
    let size = if scale > 0.0 { area / (image * scale) } else { vec2(1.0, 1.0) };
    Rect::from_center_size(pos2(0.5, 0.5), size)
}

fn read(file: &Path) -> Result<ColorImage, String> {
    // Files with the wrong extension exist.
    let reader = image::ImageReader::open(file).and_then(|r| r.with_guessed_format());
    let mut image = reader.map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    if image.width() > MAX_SIZE.0 || image.height() > MAX_SIZE.1 {
        image = image.thumbnail(MAX_SIZE.0, MAX_SIZE.1);
    }
    let image = image.into_rgb8();
    let size = [image.width() as usize, image.height() as usize];
    Ok(ColorImage::from_rgb(size, image.as_raw()))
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
