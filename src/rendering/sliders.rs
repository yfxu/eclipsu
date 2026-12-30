//! Slider body renderer.
//!
//! A slider often crosses itself, and drawing its overlapping segments with
//! normal blending would show every overlap. As in osu!stable, each body is drawn
//! as cones and slopes into the depth buffer, so only the part closest to the
//! path is visible at each pixel. egui's own shapes cannot do this.
//!
//! This is the only module with `unsafe` code: every OpenGL call in `glow` is
//! `unsafe`. The calls use only objects created and owned by [`SliderRenderer`].

#![allow(unsafe_code)]

use eframe::glow::{self, HasContext};
use egui::{Color32, Rect};
use osu_core::beatmap::ObjectId;
use osu_core::beatmap::path::{SliderPath, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

const VERTEX: &str = "#version 330 core
layout(location = 0) in vec3 vertex; // x and y in osu! pixels, distance from the path (0-1)
uniform vec4 transform; // scale, offset
out float edge;
void main() {
    edge = vertex.z;
    gl_Position = vec4(vertex.xy * transform.xy + transform.zw, vertex.z * 2.0 - 1.0, 1.0);
}";

const FRAGMENT: &str = "#version 330 core
in float edge;
uniform vec3 body;
uniform vec3 border;
uniform float alpha;
out vec4 result;
void main() {
    float soft = fwidth(edge);
    const float BORDER = 52.0 / 59.0; // as in stable, where the border is 7 of 59 pixels
    float in_border = smoothstep(BORDER - soft, BORDER + soft, edge);
    // The colours and the opacity are those of osu!(lazer)'s copy of stable's sliders.
    vec3 middle = min(body * 1.125 + 0.25, 1.0);
    vec3 track = mix(middle, body / 1.1, min(edge / BORDER, 1.0));
    float a = alpha * mix(0.7, 1.0, in_border) * clamp((1.0 - edge) / soft, 0.0, 1.0);
    result = vec4(mix(track, border, in_border) * a, a); // premultiplied, like egui
}";

/// Triangles used to round each point of the path.
const CAP_SLICES: usize = 32;
/// Frames a mesh may go unused before its GPU memory is released.
const KEEP_FRAMES: u64 = 120;

struct Mesh {
    path: Arc<SliderPath>,
    radius: f32,
    array: glow::VertexArray,
    buffer: glow::Buffer,
    vertices: i32,
    last_used: u64,
}

struct Uniforms {
    transform: Option<glow::UniformLocation>,
    body: Option<glow::UniformLocation>,
    border: Option<glow::UniformLocation>,
    alpha: Option<glow::UniformLocation>,
}

struct Inner {
    program: glow::Program,
    uniforms: Uniforms,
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
    /// Screen position of the playfield origin, in points.
    pub origin: egui::Pos2,
    /// Points per osu! pixel.
    pub scale: f32,
}

impl SliderRenderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        // SAFETY: a current context is passed in by eframe during setup.
        unsafe {
            let program = gl.create_program()?;
            for (kind, source) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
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
            let uniform = |name| gl.get_uniform_location(program, name);
            let uniforms = Uniforms {
                transform: uniform("transform"),
                body: uniform("body"),
                border: uniform("border"),
                alpha: uniform("alpha"),
            };
            Ok(Self(Arc::new(Mutex::new(Inner { program, uniforms, meshes: HashMap::new(), frame: 0 }))))
        }
    }

    /// Queues a slider body, drawn in order with the painter's other shapes.
    pub fn paint(&self, painter: &egui::Painter, area: Rect, body: Body) {
        let inner = self.0.clone();
        let callback = egui_glow::CallbackFn::new(move |_, painter| {
            inner.lock().unwrap_or_else(PoisonError::into_inner).draw(painter.gl(), area, &body);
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
    }

    fn draw(&mut self, gl: &glow::Context, area: Rect, body: &Body) {
        let current = self
            .meshes
            .get(&body.id)
            .is_some_and(|m| Arc::ptr_eq(&m.path, &body.path) && m.radius == body.radius);
        if !current {
            match upload(gl, &body.path, body.radius) {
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

        let scale = [2.0 * body.scale / area.width(), -2.0 * body.scale / area.height()];
        let offset = [
            2.0 * (body.origin.x - area.left()) / area.width() - 1.0,
            1.0 - 2.0 * (body.origin.y - area.top()) / area.height(),
        ];
        let rgb = |c: Color32| [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0);
        let u = &self.uniforms;
        // SAFETY: called by egui while its context is current. All objects belong to
        // this context, and egui restores the state it needs after each callback.
        unsafe {
            gl.use_program(Some(self.program));
            gl.uniform_4_f32(u.transform.as_ref(), scale[0], scale[1], offset[0], offset[1]);
            gl.uniform_3_f32_slice(u.body.as_ref(), &rgb(body.colour));
            gl.uniform_3_f32_slice(u.border.as_ref(), &rgb(body.border));
            gl.uniform_1_f32(u.alpha.as_ref(), body.alpha);
            gl.bind_vertex_array(Some(mesh.array));
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::CULL_FACE);

            // First find the closest surface, then colour only that one.
            gl.color_mask(false, false, false, false);
            gl.depth_func(glow::LESS);
            gl.draw_arrays(glow::TRIANGLES, 0, mesh.vertices);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(false);
            gl.depth_func(glow::EQUAL);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.draw_arrays(glow::TRIANGLES, 0, mesh.vertices);

            gl.depth_mask(true);
            gl.depth_func(glow::LESS);
            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(None);
        }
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
        Ok(Mesh { path: path.clone(), radius, array, buffer, vertices, last_used: 0 })
    }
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
