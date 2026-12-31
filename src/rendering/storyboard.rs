//! Reads the storyboard of the open map in the background and draws it around the hit objects.

use super::background::{Read, read};
use egui::{Color32, ColorImage, Context, Mesh, Painter, Pos2, Rect, TextureHandle, TextureId, pos2, vec2};
use osu_core::beatmap::Beatmap;
use osu_core::editor::find_file;
use osu_core::storyboard::{Layer, State, Storyboard, shared_name};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

/// Images are read this long before they are seen, in milliseconds.
const AHEAD: f64 = 4000.0;
/// Images that are not needed now are freed when all of them take more than this, in bytes.
const MOST_MEMORY: usize = 384 << 20;
/// How many images go to the graphics chip in one frame, so that playback does not stop.
const UPLOADS: usize = 4;
/// Where the playfield is in the field of a storyboard.
const PLAYFIELD: egui::Vec2 = vec2(64.0, 56.0);

/// What a storyboard is made from. If this changes, it is read again.
#[derive(Clone, PartialEq)]
struct Key {
    map: PathBuf,
    shared: Option<(PathBuf, Option<SystemTime>)>,
    /// Of the lines in the difficulty.
    events: u64,
}

enum Image {
    /// Being read, or not there.
    Missing,
    Ready {
        texture: TextureHandle,
        /// The size in the file, which is also its size in the field.
        size: egui::Vec2,
        bytes: usize,
        /// The number of the frame that needed it last.
        used: u64,
    },
}

/// Reads images on a thread, one after the other. It ends when this is dropped.
struct Loader {
    wanted: Sender<(usize, String)>,
    images: Receiver<(usize, Result<Read, String>)>,
}

impl Loader {
    fn start(folder: PathBuf, ctx: &Context) -> Self {
        let (wanted, requests) = channel::<(usize, String)>();
        let (send, images) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for (file, name) in requests {
                // Some leave out the extension.
                let path = find_file(&folder, &name).or_else(|| {
                    ["png", "jpg"].iter().find_map(|e| find_file(&folder, &format!("{name}.{e}")))
                });
                let image = path.ok_or("not found".to_string()).and_then(|p| read(&p));
                if send.send((file, image)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self { wanted, images }
    }
}

struct Open {
    board: Storyboard,
    /// By their places in `Storyboard::files`.
    images: HashMap<usize, Image>,
    loader: Loader,
    frame: u64,
}

/// What is drawn at one time.
#[derive(Default)]
pub struct Frame {
    /// Behind the hit objects.
    behind: Vec<Mesh>,
    /// In front of them.
    front: Vec<Mesh>,
    /// Whether it shows the background image itself.
    pub hides_background: bool,
}

#[derive(Default)]
pub struct Storyboards {
    key: Option<Key>,
    /// The map and its revision when the key was made.
    checked: Option<(PathBuf, u64)>,
    reading: Option<Receiver<Storyboard>>,
    open: Option<Box<Open>>,
}

impl Storyboards {
    /// Looks at the files again, which may have been changed.
    pub fn look_again(&mut self) {
        self.checked = None;
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Reads the storyboard of a map if it is another one than before. Returns whether a new one has
    /// just been read.
    pub fn follow(&mut self, ctx: &Context, map: &Beatmap, path: &Path, revision: u64) -> bool {
        if self.checked.as_ref().is_none_or(|c| c.0 != path || c.1 != revision) {
            self.checked = Some((path.into(), revision));
            self.choose(ctx, map, path);
        }
        let Some(board) = self.reading.as_ref().and_then(|r| r.try_recv().ok()) else { return false };
        self.reading = None;
        let folder = path.parent().unwrap_or(Path::new("")).to_path_buf();
        let loader = Loader::start(folder, ctx);
        self.open = Some(Box::new(Open { board, images: HashMap::new(), loader, frame: 0 }));
        true
    }

    fn choose(&mut self, ctx: &Context, map: &Beatmap, path: &Path) {
        let empty = vec![];
        let events = map.section("Events").map_or(&empty, |s| &s.lines);
        let mut hasher = DefaultHasher::new();
        // Breaks and the background are changed here, and are no part of it.
        let is_sprite = |l: &&String| !l.starts_with(['0', '2']) && !l.starts_with("B");
        events.iter().filter(is_sprite).for_each(|l| l.hash(&mut hasher));
        let shared = shared_file(path);
        let modified = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let shared = shared.map(|p| (p.clone(), modified(&p)));
        let key = Key { map: path.into(), shared: shared.clone(), events: hasher.finish() };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        if self.key.as_ref().is_none_or(|k| k.map != key.map) {
            self.open = None;
        }
        self.key = Some(key);
        let events: Vec<String> = events.iter().filter(is_sprite).cloned().collect();
        let (send, reading) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let shared = shared.and_then(|(p, _)| std::fs::read(p).ok()).unwrap_or_default();
            let text = String::from_utf8_lossy(&shared);
            let text = text.trim_start_matches('\u{feff}');
            // Nobody waits for it any more if another map was opened.
            if send.send(Storyboard::read(text, events.iter().map(String::as_str))).is_ok() {
                ctx.request_repaint();
            }
        });
        self.reading = Some(reading);
    }

    pub fn board(&self) -> Option<&Storyboard> {
        self.open.as_ref().map(|o| &o.board)
    }

    /// What is seen at a time. `origin` is the upper left corner of the playfield on the screen, and
    /// the brightness and opacity are those of the background, from 0 to 1.
    pub fn frame(
        &mut self,
        ctx: &Context,
        time: f64,
        background: Option<&str>,
        (origin, scale): (Pos2, f32),
        (brightness, opacity): (f32, f32),
    ) -> Option<Frame> {
        let open = self.open.as_mut().filter(|o| !o.board.sprites.is_empty())?;
        open.frame += 1;
        open.take_images(ctx);
        let mut frame =
            Frame { hides_background: background.is_some_and(|b| open.board.uses(b)), ..Frame::default() };
        let mut needed = HashSet::new();
        for sprite in &open.board.sprites {
            if sprite.layer == Layer::Fail || sprite.end <= time || sprite.start > time + AHEAD {
                continue;
            }
            needed.extend(sprite.files());
            let Some(state) = sprite.at(time) else { continue };
            let Some(Image::Ready { texture, size, .. }) = open.images.get(&state.file) else { continue };
            let meshes = if sprite.layer == Layer::Overlay { &mut frame.front } else { &mut frame.behind };
            let place = |p: [f32; 2]| origin + (vec2(p[0], p[1]) - PLAYFIELD) * scale;
            let shade = (brightness, opacity * state.opacity);
            add_sprite(meshes, texture.id(), &state, *size * scale, place(state.position), shade);
        }
        open.request(&needed);
        Some(frame)
    }

    #[cfg(test)]
    pub fn loaded(&self) -> usize {
        let images = self.open.iter().flat_map(|o| o.images.values());
        images.filter(|i| matches!(i, Image::Ready { .. })).count()
    }
}

impl Open {
    fn take_images(&mut self, ctx: &Context) {
        for _ in 0..UPLOADS {
            let Ok((file, image)) = self.loader.images.try_recv() else { return };
            // Missing images are common, and stable does not mind them either.
            let Ok((image, size)) = image else { continue };
            let bytes = size_of_val(image.pixels());
            let texture = load(ctx, image);
            let size = vec2(size.0 as f32, size.1 as f32);
            self.images.insert(file, Image::Ready { texture, size, bytes, used: self.frame });
        }
        // There may be more.
        ctx.request_repaint();
    }

    /// Asks for the images that are missing, and frees others if there are too many.
    fn request(&mut self, needed: &HashSet<usize>) {
        for &file in needed {
            match self.images.get_mut(&file) {
                Some(Image::Ready { used, .. }) => *used = self.frame,
                Some(Image::Missing) => {}
                None => {
                    self.images.insert(file, Image::Missing);
                    let _ = self.loader.wanted.send((file, self.board.files[file].clone()));
                }
            }
        }
        let ready = self.images.iter().filter_map(|(file, image)| match image {
            Image::Ready { bytes, used, .. } => Some((*used, *file, *bytes)),
            Image::Missing => None,
        });
        let mut ready: Vec<(u64, usize, usize)> = ready.collect();
        let mut total: usize = ready.iter().map(|r| r.2).sum();
        if total <= MOST_MEMORY {
            return;
        }
        ready.sort_unstable();
        for (_, file, bytes) in ready.into_iter().filter(|r| r.0 != self.frame) {
            self.images.remove(&file);
            total -= bytes;
            if total <= MOST_MEMORY {
                return;
            }
        }
    }
}

fn load(ctx: &Context, image: ColorImage) -> TextureHandle {
    ctx.load_texture("storyboard", image, egui::TextureOptions::LINEAR)
}

/// The `.osb` file of a map. If none has the right name, the only one in the folder is taken.
fn shared_file(map: &Path) -> Option<PathBuf> {
    let folder = map.parent()?;
    let name = map.file_name().and_then(|n| n.to_str()).and_then(shared_name);
    name.and_then(|n| find_file(folder, &n)).or_else(|| {
        let files = std::fs::read_dir(folder).ok()?.flatten().map(|f| f.path());
        let mut boards = files.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("osb")));
        boards.next().filter(|_| boards.next().is_none())
    })
}

/// Adds an image to the last mesh, or to a new one if that has another texture.
fn add_sprite(
    meshes: &mut Vec<Mesh>,
    texture: TextureId,
    state: &State,
    size: egui::Vec2,
    at: Pos2,
    (brightness, opacity): (f32, f32),
) {
    if meshes.last().is_none_or(|m| m.texture_id != texture) {
        meshes.push(Mesh::with_texture(texture));
    }
    let Some(mesh) = meshes.last_mut() else { return };
    let channel = |v: f32| (v * brightness * opacity * 255.0).round() as u8;
    let [r, g, b] = state.colour.map(channel);
    // The colours are already multiplied by the opacity. Without one, they are only added.
    let alpha = if state.additive { 0 } else { (opacity * 255.0).round() as u8 };
    let colour = Color32::from_rgba_premultiplied(r, g, b, alpha);
    let turn = egui::emath::Rot2::from_angle(state.rotation);
    let first = mesh.vertices.len() as u32;
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let from_origin = vec2(x - state.origin[0], y - state.origin[1]) * size;
        let pos = at + turn * (from_origin * vec2(state.scale[0], state.scale[1]));
        let uv = pos2(if state.flip[0] { 1.0 - x } else { x }, if state.flip[1] { 1.0 - y } else { y });
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: colour });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
}

/// The part of the screen that a storyboard fills. Only wide ones go beyond 640 osu! pixels.
pub fn field(origin: Pos2, scale: f32, is_wide: bool) -> Rect {
    let width = if is_wide { 480.0 * 16.0 / 9.0 } else { 640.0 };
    let corner = origin - vec2(PLAYFIELD.x + (width - 640.0) / 2.0, PLAYFIELD.y) * scale;
    Rect::from_min_size(corner, vec2(width, 480.0) * scale)
}

impl Frame {
    pub fn paint_behind(&self, painter: &Painter, field: Rect) {
        paint(&self.behind, painter, field);
    }

    pub fn paint_in_front(&self, painter: &Painter, field: Rect) {
        paint(&self.front, painter, field);
    }
}

fn paint(meshes: &[Mesh], painter: &Painter, field: Rect) {
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(field));
    painter.extend(meshes.iter().cloned().map(egui::Shape::from));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprites_turn_around_their_origin() {
        let state = State {
            file: 0,
            position: [0.0; 2],
            origin: [0.0, 0.5],
            scale: [2.0, 1.0],
            rotation: std::f32::consts::FRAC_PI_2,
            colour: [1.0, 0.5, 0.0],
            opacity: 0.5,
            flip: [true, false],
            additive: false,
        };
        let mut meshes = vec![];
        let texture = TextureId::User(1);
        add_sprite(&mut meshes, texture, &state, vec2(10.0, 4.0), pos2(100.0, 100.0), (1.0, 0.5));
        add_sprite(
            &mut meshes,
            texture,
            &State { additive: true, ..state },
            vec2(1.0, 1.0),
            Pos2::ZERO,
            (1.0, 1.0),
        );
        assert_eq!(meshes.len(), 1, "one mesh for the same image");
        let v = &meshes[0].vertices;
        // Its left edge was in the middle, and it now points down.
        assert!((v[0].pos - pos2(102.0, 100.0)).length() < 1e-3, "{:?}", v[0].pos);
        assert!((v[2].pos - pos2(98.0, 120.0)).length() < 1e-3, "{:?}", v[2].pos);
        assert_eq!(v[0].uv, pos2(1.0, 0.0));
        assert_eq!(v[0].color.to_array(), [128, 64, 0, 128]);
        assert_eq!(v[4].color.a(), 0);
    }

    #[test]
    fn wide_storyboards_show_more_at_the_sides() {
        let narrow = field(pos2(164.0, 156.0), 1.0, false);
        assert_eq!((narrow.min, narrow.size()), (pos2(100.0, 100.0), vec2(640.0, 480.0)));
        let wide = field(pos2(164.0, 156.0), 1.0, true);
        assert!((wide.width() - 853.33).abs() < 0.01 && (wide.center() - narrow.center()).length() < 0.01);
    }
}
