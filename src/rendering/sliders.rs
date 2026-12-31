//! Slider body renderer.
//!
//! A slider often crosses itself, and drawing its overlapping segments with
//! normal blending would show every overlap. As in osu!stable, each body is drawn
//! as cones and slopes into the depth buffer, so only the part closest to the
//! path is visible at each pixel. egui's own shapes cannot do this.
//!
//! Bodies can also look like frosted glass, with what is behind them blurred by [`super::glass`].
//!
//! These two are the only modules with `unsafe` code: every OpenGL call in `glow` is
//! `unsafe`. The calls use only objects created and owned by [`SliderRenderer`].

#![allow(unsafe_code)]

use super::glass::{Copy, Glass, Part};
use eframe::glow::{self, HasContext};
use egui::{Color32, Rect};
use osu_core::beatmap::ObjectId;
use osu_core::beatmap::path::{SliderPath, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

const VERTEX: &str = "#version 330 core
layout(location = 0) in vec3 vertex; // x and y in osu! pixels, distance from the path (0-1)
uniform vec4 transform; // scale, offset
uniform float reach;
out float edge; // 1 at the outside of the border; the shadow goes on to reach
void main() {
    edge = vertex.z * reach;
    gl_Position = vec4(vertex.xy * transform.xy + transform.zw, vertex.z * 2.0 - 1.0, 1.0);
}";

const FRAGMENT: &str = "#version 330 core
in float edge;
uniform vec3 body;
uniform vec3 border;
uniform float alpha;
uniform float reach; // how far the shadow goes, where 1 is the outside of the border
uniform float shadow; // its opacity at the border
out vec4 result;
void main() {
    float soft = fwidth(edge);
    const float BORDER = 52.0 / 59.0; // as in stable, where the border is 7 of 59 pixels
    float in_border = smoothstep(BORDER - soft, BORDER + soft, edge);
    // The colours and the opacity are those of osu!(lazer)'s copy of stable's sliders.
    vec3 middle = min(body * 1.125 + 0.25, 1.0);
    vec3 track = mix(middle, body / 1.1, min(edge / BORDER, 1.0));
    float a = alpha * mix(0.7, 1.0, in_border) * clamp((1.0 - edge) / soft, 0.0, 1.0);
    float shade = alpha * shadow * smoothstep(0.0, 1.0, (reach - edge) / max(reach - 1.0, 0.0001));
    // Premultiplied, like egui. The shadow is black, and below the body.
    result = vec4(mix(track, border, in_border) * a, a + (edge > BORDER ? shade * (1.0 - a) : 0.0));
}";

/// The same shape as glass: opaque, but showing the blurred copy of what is behind it.
const GLASS: &str = "#version 330 core
in float edge;
uniform vec3 body;
uniform vec3 border;
uniform float alpha;
uniform float reach; // how far the shadow goes, where 1 is the outside of the border
uniform float shadow; // its opacity at the border
uniform sampler2D behind;
uniform float brightness;
uniform float tint; // how much of the colour, from 0 to 1
uniform vec4 place; // where the copy is on the screen, and its size
out vec4 result;
void main() {
    float soft = fwidth(edge);
    const float BORDER = 52.0 / 59.0;
    float in_border = smoothstep(BORDER - soft, BORDER + soft, edge);
    float across = min(edge / BORDER, 1.0);
    vec3 seen = texture(behind, (gl_FragCoord.xy - place.xy) / place.zw).rgb;
    seen = min((seen * 1.1 + 0.05) * brightness, 1.0);
    // Coloured glass lets only its own colour through. Mixing alone would look washed out.
    float strength = dot(seen, vec3(0.3, 0.59, 0.11));
    float strongest = max(max(body.r, body.g), max(body.b, 0.01));
    vec3 light = mix(seen, body / strongest * min(strength * 1.6, 1.0), min(tint * 1.5, 1.0));
    // Frosted glass scatters some light, so it is never quite dark, and has a tint.
    vec3 track = mix(light, body, mix(tint, 1.0, 0.16 * across * across));
    // Light caught by the rim.
    track += 0.12 * smoothstep(0.8, 1.0, across);
    // A fine grain, which also hides steps between similar colours.
    float grain = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    track += (grain - 0.5) * 0.02;
    float a = alpha * clamp((1.0 - edge) / soft, 0.0, 1.0);
    float shade = alpha * shadow * smoothstep(0.0, 1.0, (reach - edge) / max(reach - 1.0, 0.0001));
    result = vec4(mix(clamp(track, 0.0, 1.0), border, in_border) * a, a + shade * (1.0 - a));
}";

/// Triangles used to round each point of the path.
const CAP_SLICES: usize = 32;
/// Frames a mesh may go unused before its GPU memory is released.
const KEEP_FRAMES: u64 = 120;

struct Mesh {
    path: Arc<SliderPath>,
    /// With the shadow.
    radius: f32,
    array: glow::VertexArray,
    buffer: glow::Buffer,
    vertices: i32,
    /// The smallest and largest coordinates, in osu! pixels.
    bounds: [Vec2; 2],
    last_used: u64,
}

struct Uniforms {
    transform: Option<glow::UniformLocation>,
    body: Option<glow::UniformLocation>,
    border: Option<glow::UniformLocation>,
    alpha: Option<glow::UniformLocation>,
    reach: Option<glow::UniformLocation>,
    shadow: Option<glow::UniformLocation>,
    /// The last three are only of glass.
    place: Option<glow::UniformLocation>,
    brightness: Option<glow::UniformLocation>,
    tint: Option<glow::UniformLocation>,
}

struct Look {
    program: glow::Program,
    uniforms: Uniforms,
}

impl Look {
    fn new(gl: &glow::Context, fragment: &str) -> Result<Self, String> {
        let program = link(gl, VERTEX, fragment)?;
        // SAFETY: the program was just made on this context.
        let uniform = |name| unsafe { gl.get_uniform_location(program, name) };
        let uniforms = Uniforms {
            transform: uniform("transform"),
            body: uniform("body"),
            border: uniform("border"),
            alpha: uniform("alpha"),
            reach: uniform("reach"),
            shadow: uniform("shadow"),
            place: uniform("place"),
            brightness: uniform("brightness"),
            tint: uniform("tint"),
        };
        Ok(Self { program, uniforms })
    }
}

/// What glass needs. Made when it is first used.
struct GlassLook {
    look: Look,
    glass: Glass,
    /// The copy that all sliders of this frame share, if they do.
    shared: Option<Copy>,
    last_used: u64,
}

impl GlassLook {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        Ok(Self { look: Look::new(gl, GLASS)?, glass: Glass::new(gl)?, shared: None, last_used: 0 })
    }
}

struct Inner {
    look: Look,
    glass: Option<GlassLook>,
    /// After a failure the normal look is used.
    has_failed: bool,
    /// `None` is the slider being placed.
    meshes: HashMap<Option<ObjectId>, Mesh>,
    frame: u64,
}

#[derive(Clone)]
pub struct SliderRenderer(Arc<Mutex<Inner>>);

pub struct Body {
    pub id: Option<ObjectId>,
    pub path: Arc<SliderPath>,
    pub radius: f32,
    pub colour: Color32,
    pub border: Color32,
    pub alpha: f32,
    pub shadow: Shadow,
    /// Screen position of the playfield origin, in points.
    pub origin: egui::Pos2,
    /// Points per osu! pixel. Negative for an axis that is turned over.
    pub scale: egui::Vec2,
    pub glass: Option<Blur>,
    /// How bright glass shows what is behind it. 1 is normal.
    pub brightness: f32,
    /// How much of its colour glass has, from 0 to 1.
    pub tint: f32,
}

/// The shadow around objects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// How far it fades out, in osu! pixels.
    pub blur: f32,
    /// At the edge of the object, from 0 to 1.
    pub opacity: f32,
}

/// How a body of frosted glass shows what is behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blur {
    /// As it was at the last `copy_backdrop`.
    Shared,
    /// As it is when the body is drawn, with the objects behind it. Slower. The strength is
    /// in points.
    Own(f32),
}

impl SliderRenderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let look = Look::new(gl, FRAGMENT)?;
        let inner = Inner { look, glass: None, has_failed: false, meshes: HashMap::new(), frame: 0 };
        Ok(Self(Arc::new(Mutex::new(inner))))
    }

    /// Copies what was drawn so far for all bodies with `Blur::Shared`. The strength is in points.
    pub fn copy_backdrop(&self, painter: &egui::Painter, area: Rect, blur: f32) {
        let inner = self.0.clone();
        let callback = egui_glow::CallbackFn::new(move |info, painter| {
            let mut inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
            let view = info.viewport_in_pixels();
            let all = Part { left: 0, bottom: 0, right: view.width_px, top: view.height_px };
            let copy = inner.copy(painter.gl(), &info, all, blur);
            if let Some(glass) = &mut inner.glass {
                glass.shared = copy;
            }
        });
        painter.add(egui::PaintCallback { rect: area, callback: Arc::new(callback) });
    }

    /// Queues a slider body, drawn in order with the painter's other shapes.
    pub fn paint(&self, painter: &egui::Painter, area: Rect, body: Body) {
        let inner = self.0.clone();
        let callback = egui_glow::CallbackFn::new(move |info, painter| {
            inner.lock().unwrap_or_else(PoisonError::into_inner).draw(painter.gl(), &info, area, &body);
        });
        painter.add(egui::PaintCallback { rect: area, callback: Arc::new(callback) });
    }

    /// Queues the release of meshes that were not drawn recently. Call once per frame.
    pub fn end_frame(&self, painter: &egui::Painter, area: Rect) {
        let inner = self.0.clone();
        let callback = egui_glow::CallbackFn::new(move |_, painter| {
            inner.lock().unwrap_or_else(PoisonError::into_inner).release_unused(painter.gl());
        });
        painter.add(egui::PaintCallback { rect: area, callback: Arc::new(callback) });
    }

    /// Queues the release of all meshes, when no map is shown.
    pub fn release_all(&self, painter: &egui::Painter, area: Rect) {
        let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !inner.meshes.is_empty() {
            inner.frame += KEEP_FRAMES;
            drop(inner);
            self.end_frame(painter, area);
        }
    }
}

impl Inner {
    fn release_unused(&mut self, gl: &glow::Context) {
        self.frame += 1;
        let oldest = self.frame.saturating_sub(KEEP_FRAMES);
        self.meshes.retain(|_, mesh| {
            let keep = mesh.last_used >= oldest;
            if !keep {
                delete(gl, mesh);
            }
            keep
        });
        if let Some(glass) = self.glass.as_mut().filter(|g| g.last_used < oldest) {
            glass.shared = None;
            glass.glass.release(gl);
        }
    }

    /// Makes a blurred copy of what was drawn so far. `None` if that is not possible.
    fn copy(
        &mut self,
        gl: &glow::Context,
        info: &egui::PaintCallbackInfo,
        part: Part,
        blur: f32,
    ) -> Option<Copy> {
        if self.has_failed {
            return None;
        }
        if self.glass.is_none() {
            match GlassLook::new(gl) {
                Ok(glass) => self.glass = Some(glass),
                Err(e) => return self.give_up(&e),
            }
        }
        let glass = self.glass.as_mut()?;
        glass.last_used = self.frame;
        match glass.glass.copy(gl, &info.viewport_in_pixels(), part, blur * info.pixels_per_point) {
            Ok(copy) => copy,
            Err(e) => self.give_up(&e),
        }
    }

    fn give_up(&mut self, error: &str) -> Option<Copy> {
        eprintln!("sliders cannot look like glass: {error}");
        self.has_failed = true;
        None
    }

    fn draw(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, area: Rect, body: &Body) {
        let outside = body.radius + body.shadow.blur;
        let current = self
            .meshes
            .get(&body.id)
            .is_some_and(|m| Arc::ptr_eq(&m.path, &body.path) && m.radius == outside);
        if !current {
            match upload(gl, &body.path, outside) {
                Ok(mesh) => {
                    if let Some(old) = self.meshes.insert(body.id, mesh) {
                        delete(gl, &old);
                    }
                }
                Err(e) => {
                    eprintln!("cannot draw slider: {e}");
                    return;
                }
            }
        }
        let Some(mesh) = self.meshes.get_mut(&body.id) else { return };
        mesh.last_used = self.frame;
        let (array, vertices, bounds) = (mesh.array, mesh.vertices, mesh.bounds);
        let copy = match body.glass {
            None => None,
            Some(Blur::Shared) => self.glass.as_ref().and_then(|g| g.shared),
            Some(Blur::Own(blur)) => {
                let part = part_behind(bounds, (body.origin, body.scale), area, info.pixels_per_point, blur);
                self.copy(gl, info, part, blur)
            }
        };
        let glass = copy.and_then(|c| Some((c, &self.glass.as_ref()?.look)));

        let scale = [2.0 * body.scale.x / area.width(), -2.0 * body.scale.y / area.height()];
        let offset = [
            2.0 * (body.origin.x - area.left()) / area.width() - 1.0,
            1.0 - 2.0 * (body.origin.y - area.top()) / area.height(),
        ];
        let rgb = |c: Color32| [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0);
        let look = glass.map_or(&self.look, |(_, look)| look);
        let u = &look.uniforms;
        // SAFETY: called by egui while its context is current. All objects belong to
        // this context, and egui restores the state it needs after each callback.
        unsafe {
            gl.use_program(Some(look.program));
            if let Some((copy, _)) = glass {
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(copy.texture));
                let ([x, y], [width, height]) = (copy.origin, copy.size);
                gl.uniform_4_f32(u.place.as_ref(), x, y, width, height);
                gl.uniform_1_f32(u.brightness.as_ref(), body.brightness);
                gl.uniform_1_f32(u.tint.as_ref(), body.tint);
            }
            gl.uniform_4_f32(u.transform.as_ref(), scale[0], scale[1], offset[0], offset[1]);
            gl.uniform_3_f32_slice(u.body.as_ref(), &rgb(body.colour));
            gl.uniform_3_f32_slice(u.border.as_ref(), &rgb(body.border));
            gl.uniform_1_f32(u.alpha.as_ref(), body.alpha);
            gl.uniform_1_f32(u.reach.as_ref(), outside / body.radius);
            gl.uniform_1_f32(u.shadow.as_ref(), body.shadow.opacity);
            gl.bind_vertex_array(Some(array));
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::CULL_FACE);

            // First find the closest surface, then colour only that one.
            gl.color_mask(false, false, false, false);
            gl.depth_func(glow::LESS);
            gl.draw_arrays(glow::TRIANGLES, 0, vertices);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(false);
            gl.depth_func(glow::EQUAL);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.draw_arrays(glow::TRIANGLES, 0, vertices);

            gl.depth_mask(true);
            gl.depth_func(glow::LESS);
            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }
}

/// The part of the screen that a body covers and its blur reads.
fn part_behind(
    [least, most]: [Vec2; 2],
    (origin, scale): (egui::Pos2, egui::Vec2),
    area: Rect,
    pixels_per_point: f32,
    blur: f32,
) -> Part {
    // The blur reads up to 2.5 times its strength. The rest is for rounding.
    let margin = blur * 2.5 + 4.0;
    let x = |v: f32| origin.x + v * scale.x - area.left();
    let y = |v: f32| area.bottom() - (origin.y + v * scale.y);
    let (bottom, top) = (y(least.y).min(y(most.y)), y(least.y).max(y(most.y)));
    let pixels = |v: f32| (v * pixels_per_point).round() as i32;
    Part {
        left: pixels(x(least.x) - margin),
        bottom: pixels(bottom - margin),
        right: pixels(x(most.x) + margin),
        top: pixels(top + margin),
    }
}

pub(super) fn link(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
    // SAFETY: called while the context is current.
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(format!("slider shader: {}", gl.get_shader_info_log(shader)));
            }
            gl.attach_shader(program, shader);
            // Freed together with the program.
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(format!("slider shader: {}", gl.get_program_info_log(program)));
        }
        Ok(program)
    }
}

fn delete(gl: &glow::Context, mesh: &Mesh) {
    // SAFETY: the mesh was created on this context and is dropped by the caller.
    unsafe {
        gl.delete_vertex_array(mesh.array);
        gl.delete_buffer(mesh.buffer);
    }
}

fn upload(gl: &glow::Context, path: &Arc<SliderPath>, radius: f32) -> Result<Mesh, String> {
    let vertices = triangles(&path.points, radius);
    let bytes: Vec<u8> = vertices.iter().flatten().flat_map(|v| v.to_ne_bytes()).collect();
    // SAFETY: the attribute layout matches `[f32; 3]` vertices, tightly packed.
    unsafe {
        let array = gl.create_vertex_array()?;
        let buffer = gl.create_buffer()?;
        gl.bind_vertex_array(Some(array));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        let vertices = vertices.len() as i32;
        let bounds = bounds(&path.points, radius);
        Ok(Mesh { path: path.clone(), radius, array, buffer, vertices, bounds, last_used: 0 })
    }
}

fn bounds(points: &[Vec2], radius: f32) -> [Vec2; 2] {
    let ends = |get: fn(&Vec2) -> f32| {
        let (least, most) =
            points.iter().map(get).fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        (least - radius, most + radius)
    };
    let (x, y) = (ends(|p| p.x), ends(|p| p.y));
    [Vec2::new(x.0, y.0), Vec2::new(x.1, y.1)]
}

/// Builds a slope along each segment and a cone at each point.
fn triangles(points: &[Vec2], radius: f32) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(points.len() * (12 + CAP_SLICES * 3));
    let centre = |p: Vec2| [p.x, p.y, 0.0];
    let rim = |p: Vec2, n: Vec2| [p.x + n.x, p.y + n.y, 1.0];
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let length = a.distance(b);
        if length == 0.0 {
            continue;
        }
        let normal = Vec2::new(-(b.y - a.y), b.x - a.x) * (radius / length);
        for n in [normal, normal * -1.0] {
            out.extend([centre(a), centre(b), rim(a, n)]);
            out.extend([centre(b), rim(b, n), rim(a, n)]);
        }
    }
    for &p in points {
        let corner = |i: usize| {
            let angle = i as f32 * std::f32::consts::TAU / CAP_SLICES as f32;
            rim(p, Vec2::new(angle.cos(), angle.sin()) * radius)
        };
        for i in 0..CAP_SLICES {
            out.extend([centre(p), corner(i), corner(i + 1)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copied_part_is_around_the_body() {
        let points = vec![Vec2::new(100.0, 50.0), Vec2::new(200.0, 80.0)];
        let bounds = bounds(&points, 10.0);
        assert_eq!(bounds, [Vec2::new(90.0, 40.0), Vec2::new(210.0, 90.0)]);
        let area = Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(810.0, 610.0));
        // 14 points of margin, two pixels for each point, and up from the lower end.
        let part = part_behind(bounds, (egui::pos2(30.0, 20.0), egui::vec2(2.0, 2.0)), area, 2.0, 4.0);
        assert_eq!((part.left, part.right), (2 * (200 - 14), 2 * (440 + 14)));
        assert_eq!((part.bottom, part.top), (2 * (410 - 14), 2 * (510 + 14)));
        // Upside down, from 180 points above the origin to 80 points above it.
        let flipped = (egui::pos2(30.0, 420.0), egui::vec2(2.0, -2.0));
        let part = part_behind(bounds, flipped, area, 2.0, 4.0);
        assert_eq!((part.bottom, part.top), (2 * (270 - 14), 2 * (370 + 14)));
    }
}
