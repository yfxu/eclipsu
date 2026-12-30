//! Copies what was drawn so far and blurs it, for slider bodies that look like frosted glass.
//!
//! The copy has a quarter of the size of the screen, so blurring it is cheap. It uses only
//! objects created and owned by [`Glass`].

#![allow(unsafe_code)]

use super::sliders::link;
use eframe::glow::{self, HasContext};

/// Screen pixels per pixel of the blurred copy, in both directions.
const REDUCED: i32 = 4;

/// One triangle that covers everything.
const VERTEX: &str = "#version 330 core
void main() {
    gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0);
}";

const FRAGMENT: &str = "#version 330 core
uniform sampler2D image;
uniform vec2 direction; // one pixel of the image
uniform vec4 limits; // of the part that was copied
uniform float sigma; // in pixels of the image
out vec4 result;
vec3 at(vec2 uv) { return texture(image, clamp(uv, limits.xy, limits.zw)).rgb; }
void main() {
    vec2 uv = gl_FragCoord.xy / vec2(textureSize(image, 0));
    vec3 sum = at(uv);
    float total = 1.0;
    int reach = int(ceil(sigma * 2.5));
    // Reads two pixels at once, between them.
    for (int i = 1; i <= reach; i += 2) {
        float a = exp(-0.5 * float(i * i) / (sigma * sigma));
        float b = exp(-0.5 * float((i + 1) * (i + 1)) / (sigma * sigma));
        vec2 offset = direction * (float(i) + b / (a + b));
        sum += (at(uv + offset) + at(uv - offset)) * (a + b);
        total += 2.0 * (a + b);
    }
    result = vec4(sum / total, 1.0);
}";

/// A part of the playfield's area in screen pixels. `y` goes up, as in OpenGL.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub left: i32,
    pub bottom: i32,
    pub right: i32,
    pub top: i32,
}

impl Part {
    /// Grows to whole pixels of the copy and stays inside an area of this size. `None` if
    /// nothing is left.
    fn fit(self, (width, height): (i32, i32)) -> Option<Self> {
        let down = |v: i32, most: i32| v.div_euclid(REDUCED).clamp(0, most / REDUCED) * REDUCED;
        let up = |v: i32, most: i32| down(v + REDUCED - 1, most);
        let part = Self {
            left: down(self.left, width),
            bottom: down(self.bottom, height),
            right: up(self.right, width),
            top: up(self.top, height),
        };
        (part.left < part.right && part.bottom < part.top).then_some(part)
    }
}

/// An image that can be drawn into.
struct Target {
    texture: glow::Texture,
    frame: glow::Framebuffer,
}

struct Images {
    /// Of the area, in screen pixels.
    size: (i32, i32),
    /// At half the size. Going down in two steps loses no thin lines.
    half: Target,
    blurred: Target,
    between: Target,
}

pub struct Glass {
    program: glow::Program,
    /// Without any data, but OpenGL wants one.
    array: glow::VertexArray,
    direction: Option<glow::UniformLocation>,
    limits: Option<glow::UniformLocation>,
    sigma: Option<glow::UniformLocation>,
    images: Option<Images>,
}

/// Where to find the blurred copy.
#[derive(Clone, Copy)]
pub struct Copy {
    pub texture: glow::Texture,
    /// Left and bottom end of the area on the screen, in pixels.
    pub origin: [f32; 2],
    /// Size of the texture in screen pixels.
    pub size: [f32; 2],
}

impl Glass {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let program = link(gl, VERTEX, FRAGMENT)?;
        // SAFETY: called while the context is current, as are all methods.
        unsafe {
            let uniform = |name| gl.get_uniform_location(program, name);
            Ok(Self {
                program,
                array: gl.create_vertex_array()?,
                direction: uniform("direction"),
                limits: uniform("limits"),
                sigma: uniform("sigma"),
                images: None,
            })
        }
    }

    /// Frees the images. They are made again when they are needed.
    pub fn release(&mut self, gl: &glow::Context) {
        let Some(images) = self.images.take() else { return };
        for target in [images.half, images.blurred, images.between] {
            // SAFETY: they were created on this context and are not used any more.
            unsafe {
                gl.delete_framebuffer(target.frame);
                gl.delete_texture(target.texture);
            }
        }
    }

    /// Copies and blurs a part of the area. `sigma` is in screen pixels. Returns `None` if the
    /// part is empty. Leaves the viewport, the scissor test and the framebuffer as they were.
    pub fn copy(
        &mut self,
        gl: &glow::Context,
        area: &egui::epaint::ViewportInPixels,
        part: Part,
        sigma: f32,
    ) -> Result<Option<Copy>, String> {
        let size = (area.width_px, area.height_px);
        let Some(part) = part.fit(size) else { return Ok(None) };
        if self.images.as_ref().is_none_or(|i| i.size != size) {
            self.release(gl);
            self.images = Some(Images {
                size,
                half: target(gl, size.0 / 2, size.1 / 2)?,
                blurred: target(gl, size.0 / REDUCED, size.1 / REDUCED)?,
                between: target(gl, size.0 / REDUCED, size.1 / REDUCED)?,
            });
        }
        let Some(images) = &self.images else { return Ok(None) };
        let (width, height) = (size.0 / REDUCED, size.1 / REDUCED);
        let scaled = |by: i32| [part.left / by, part.bottom / by, part.right / by, part.top / by];
        // SAFETY: all objects are owned by this one. The state that egui does not restore after
        // a callback is restored here.
        unsafe {
            let screen = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::BLEND);
            gl.color_mask(true, true, true, true);
            let shrink = |from, to, a: [i32; 4], b: [i32; 4]| {
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, from);
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(to));
                let (mask, filter) = (glow::COLOR_BUFFER_BIT, glow::LINEAR);
                gl.blit_framebuffer(a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3], mask, filter);
            };
            let (x, y) = (area.left_px, area.from_bottom_px);
            let on_screen = [x + part.left, y + part.bottom, x + part.right, y + part.top];
            shrink(screen, images.half.frame, on_screen, scaled(2));
            shrink(Some(images.half.frame), images.blurred.frame, scaled(2), scaled(REDUCED));

            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.array));
            gl.active_texture(glow::TEXTURE0);
            let [left, bottom, right, top] = scaled(REDUCED);
            gl.viewport(left, bottom, right - left, top - bottom);
            let pixel = [1.0 / width as f32, 1.0 / height as f32];
            let limit = |v: i32, by: f32, i: usize| (v as f32 + by) * pixel[i];
            gl.uniform_4_f32(
                self.limits.as_ref(),
                limit(left, 0.5, 0),
                limit(bottom, 0.5, 1),
                limit(right, -0.5, 0),
                limit(top, -0.5, 1),
            );
            gl.uniform_1_f32(self.sigma.as_ref(), (sigma / REDUCED as f32).max(0.5));
            let steps = [
                (&images.blurred, &images.between, [pixel[0], 0.0]),
                (&images.between, &images.blurred, [0.0, pixel[1]]),
            ];
            for (from, to, direction) in steps {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.frame));
                gl.bind_texture(glow::TEXTURE_2D, Some(from.texture));
                gl.uniform_2_f32(self.direction.as_ref(), direction[0], direction[1]);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_vertex_array(None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
            gl.viewport(x, y, area.width_px, area.height_px);
            gl.enable(glow::SCISSOR_TEST);
        }
        Ok(Some(Copy {
            texture: images.blurred.texture,
            origin: [area.left_px as f32, area.from_bottom_px as f32],
            size: [(width * REDUCED) as f32, (height * REDUCED) as f32],
        }))
    }
}

fn target(gl: &glow::Context, width: i32, height: i32) -> Result<Target, String> {
    // SAFETY: called while the context is current. No pixels are passed in.
    unsafe {
        let screen = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
        let (texture, frame) = (gl.create_texture()?, gl.create_framebuffer()?);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        let (format, no_pixels) = (glow::RGBA, glow::PixelUnpackData::Slice(None));
        let (width, height) = (width.max(1), height.max(1));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            width,
            height,
            0,
            format,
            glow::UNSIGNED_BYTE,
            no_pixels,
        );
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
        let place = glow::COLOR_ATTACHMENT0;
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, place, glow::TEXTURE_2D, Some(texture), 0);
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
        gl.bind_texture(glow::TEXTURE_2D, None);
        if status != glow::FRAMEBUFFER_COMPLETE {
            gl.delete_framebuffer(frame);
            gl.delete_texture(texture);
            return Err(format!("no image to blur in: {status:#x}"));
        }
        Ok(Target { texture, frame })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_fit_the_copy_and_stay_inside() {
        let part = |left, bottom, right, top| Part { left, bottom, right, top };
        let size = (103, 50);
        assert_eq!(part(5, 8, 9, 13).fit(size), Some(part(4, 8, 12, 16)));
        // The copy leaves out what is less than one of its pixels.
        assert_eq!(part(-20, -1, 500, 500).fit(size), Some(part(0, 0, 100, 48)));
        assert_eq!(part(-20, 0, -5, 20).fit(size), None);
        assert_eq!(part(200, 0, 300, 20).fit(size), None);
    }
}
