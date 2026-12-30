//! Draws the playfield and its hit objects.

use super::background::Background;
use super::skin::{CIRCLE, Skin};
use super::sliders::{Blur, Body, SliderRenderer};
use super::{EDGE, SELECTED, colour};
use crate::settings::SliderLook;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use osu_core::beatmap::path::{SliderPath, Vec2};
use osu_core::beatmap::{HitObject, Kind, ObjectId, Point};
use osu_core::editor::{Derived, Edges, Editor, PLAYFIELD, Previews};
use std::sync::Arc;

/// Maps between osu! pixels and the screen.
#[derive(Clone, Copy)]
pub struct View {
    pub origin: Pos2,
    pub scale: f32,
}

impl View {
    /// Fits the playfield into `area`, with room for objects that stick out.
    pub fn fit(area: Rect) -> Self {
        const VISIBLE: egui::Vec2 = vec2(640.0, 480.0);
        let scale = (area.width() / VISIBLE.x).min(area.height() / VISIBLE.y).max(0.01);
        let size = vec2(PLAYFIELD.x as f32, PLAYFIELD.y as f32) * scale;
        Self { origin: area.center() - size / 2.0, scale }
    }
    pub fn to_screen(self, p: Vec2) -> Pos2 {
        self.origin + vec2(p.x, p.y) * self.scale
    }
    pub fn to_osu(self, p: Pos2) -> Vec2 {
        let v = (p - self.origin) / self.scale;
        Vec2::new(v.x, v.y)
    }
}

/// An object being placed.
pub struct Ghost {
    pub head: Point,
    /// Control points after the head, including one under the cursor.
    pub points: Vec<Point>,
    pub path: Option<Arc<SliderPath>>,
}

pub struct Scene<'a> {
    pub editor: &'a Editor,
    pub sliders: Option<&'a SliderRenderer>,
    pub area: Rect,
    pub view: View,
    pub background: &'a Background,
    /// How bright the background is, from 0 to 1.
    pub brightness: f32,
    /// How far the selection is being dragged, in osu! pixels.
    pub drag: (i32, i32),
    /// A slider whose shape is being changed.
    pub previews: Option<&'a Previews>,
    /// `None` for the look of this editor.
    pub skin: Option<&'a Skin>,
    pub slider_look: SliderLook,
    /// How strongly glass blurs, in osu! pixels.
    pub blur: f32,
    /// Width of the squares that show control points, in points.
    pub node_size: f32,
}

impl Scene<'_> {
    pub fn paint(&self, painter: &Painter, ghosts: &[Ghost]) {
        painter.rect_filled(self.area, 0.0, Color32::from_gray(18));
        self.background.paint(painter, self.area, self.brightness);
        self.paint_grid(painter);
        if let Some(skin) = self.skin {
            skin.set_circle_size(self.skin_scale(self.view) * CIRCLE * painter.pixels_per_point());
        }

        // Earlier objects go on top, so draw from last to first.
        let visible: Vec<_> = self
            .editor
            .objects_with(self.previews)
            .filter_map(|(o, d)| Some((o, d, self.editor.opacity(o, d)?)))
            .collect();
        if self.slider_look == SliderLook::Glass
            && let Some(sliders) = self.sliders
            && (visible.iter().any(|(o, ..)| o.is_slider()) || ghosts.iter().any(|g| g.path.is_some()))
        {
            sliders.copy_backdrop(painter, self.area, self.blur * self.view.scale);
        }
        self.paint_outlines(painter);
        for (o, d, opacity) in visible.iter().rev() {
            self.paint_object(painter, o, d, *opacity);
        }
        for (o, d, _) in &visible {
            if self.is_selected(o) {
                self.paint_selection(painter, o, d);
            }
        }
        for ghost in ghosts {
            self.paint_ghost(painter, ghost);
        }
        if let Some(sliders) = self.sliders {
            sliders.end_frame(painter, self.area);
        }
    }

    fn is_selected(&self, o: &HitObject) -> bool {
        self.editor.selection().contains(&o.id)
    }

    fn paint_grid(&self, painter: &Painter) {
        let corner = self.view.to_screen(Vec2::from(PLAYFIELD));
        let field = Rect::from_min_max(self.view.origin, corner);
        let step = self.editor.grid_size;
        let line = |major: bool| Stroke::new(1.0, Color32::from_white_alpha(if major { 34 } else { 12 }));
        for x in (step..PLAYFIELD.x).step_by(step as usize) {
            let at = self.view.origin.x + x as f32 * self.view.scale;
            painter.vline(at, field.y_range(), line(x == PLAYFIELD.x / 2));
        }
        for y in (step..PLAYFIELD.y).step_by(step as usize) {
            let at = self.view.origin.y + y as f32 * self.view.scale;
            painter.hline(field.x_range(), at, line(y == PLAYFIELD.y / 2));
        }
        painter.rect_stroke(field, 0.0, Stroke::new(1.0, Color32::from_gray(90)), StrokeKind::Outside);
    }

    /// Screen offset from stacking and dragging.
    fn view_of(&self, o: &HitObject, d: &Derived) -> View {
        let mut shift = vec2(d.stack_offset, d.stack_offset);
        if self.is_selected(o) && !o.is_spinner() {
            shift += vec2(self.drag.0 as f32, self.drag.1 as f32);
        }
        View { origin: self.view.origin + shift * self.view.scale, scale: self.view.scale }
    }

    fn paint_object(&self, painter: &Painter, o: &HitObject, d: &Derived, opacity: f32) {
        let view = self.view_of(o, d);
        let tint = colour(self.editor.colour(d.combo));
        let radius = self.editor.difficulty().visible_radius();
        match &o.kind {
            Kind::Spinner { .. } => self.paint_spinner(painter, o, d, opacity),
            Kind::Slider(s) => {
                let Some(path) = &d.path else { return };
                self.paint_body(painter, Some(o.id), path, view, tint, opacity);
                let end = view.to_screen(path.end());
                self.paint_ticks(painter, o, s, path, view, opacity);
                if let Some(skin) = self.skin {
                    self.paint_disc(painter, skin, "sliderendcircle", end, view, tint, opacity, None);
                } else {
                    let ring = Stroke::new(1.5, Color32::WHITE.gamma_multiply(opacity * 0.6));
                    painter.circle_stroke(end, radius * view.scale * 0.92, ring);
                }
                if s.slides > 1 {
                    let near_end = path.position_at(path.length() - radius * 0.5);
                    let back = view.to_screen(near_end) - end;
                    let arrow = self.skin.map(|s| s.look(painter.ctx(), "reversearrow"));
                    match arrow.filter(|a| !a.is_missing()) {
                        Some(arrow) => {
                            let white = Color32::WHITE.gamma_multiply(opacity);
                            arrow.paint(painter, end, self.skin_scale(view), back.angle(), white);
                        }
                        None => paint_reverse_arrow(painter, end, back, radius * view.scale, opacity),
                    }
                }
                self.paint_circle(painter, o, d, view, tint, opacity);
                self.paint_ball(painter, o, d, path, s.slides, view, tint);
            }
            _ => self.paint_circle(painter, o, d, view, tint, opacity),
        }
    }

    fn paint_body(
        &self,
        painter: &Painter,
        id: Option<ObjectId>,
        path: &Arc<SliderPath>,
        view: View,
        tint: Color32,
        alpha: f32,
    ) {
        let border = self.skin.and_then(Skin::slider_border).unwrap_or(Color32::from_gray(235));
        // The one being placed is grey.
        let track = self.skin.and_then(Skin::slider_track).filter(|_| id.is_some());
        let radius = self.editor.difficulty().visible_radius();
        let body = Body {
            id,
            path: path.clone(),
            radius,
            colour: track.unwrap_or(tint),
            border,
            alpha,
            origin: view.origin,
            scale: view.scale,
            glass: match self.slider_look {
                SliderLook::Solid => None,
                SliderLook::Glass => Some(Blur::Shared),
                SliderLook::DeepGlass => Some(Blur::Own(self.blur * view.scale)),
            },
        };
        if let Some(sliders) = self.sliders {
            sliders.paint(painter, self.area, body);
        }
    }

    fn paint_circle(
        &self,
        painter: &Painter,
        o: &HitObject,
        d: &Derived,
        view: View,
        tint: Color32,
        opacity: f32,
    ) {
        let centre = view.to_screen(Vec2::from(o.pos));
        let radius = self.editor.difficulty().visible_radius() * view.scale;
        let white = Color32::WHITE.gamma_multiply(opacity);
        let remaining = f64::from(o.time) - self.editor.time;
        let progress = (remaining / self.editor.difficulty().preempt()) as f32;
        if let Some(skin) = self.skin {
            let name = if o.is_slider() { "sliderstartcircle" } else { "hitcircle" };
            self.paint_disc(painter, skin, name, centre, view, tint, opacity, Some(d.combo.number));
            if remaining > 0.0 {
                let approach = skin.look(painter.ctx(), "approachcircle");
                let scale = self.skin_scale(view) * (1.0 + 3.0 * progress);
                if approach.is_missing() {
                    paint_approach_circle(painter, centre, radius, progress, tint, opacity);
                } else {
                    approach.paint(painter, centre, scale, 0.0, tint.gamma_multiply(opacity));
                }
            }
            return;
        }
        // As wide as the border of slider bodies.
        let edge = radius * 7.0 / 59.0;
        painter.circle(
            centre,
            // egui draws the outline outside of this radius.
            radius - edge,
            tint.gamma_multiply(opacity * 0.85),
            Stroke::new(edge, white),
        );
        let font = FontId::proportional(radius * 0.85);
        painter.text(centre, Align2::CENTER_CENTER, d.combo.number.to_string(), font, white);

        if remaining > 0.0 {
            paint_approach_circle(painter, centre, radius, progress, tint, opacity);
        }
    }

    /// Points per pixel of a skin's images.
    fn skin_scale(&self, view: View) -> f32 {
        2.0 * self.editor.difficulty().radius() * view.scale / CIRCLE
    }

    /// Draws a hit circle of the skin, or the start or end of a slider.
    #[allow(clippy::too_many_arguments)]
    fn paint_disc(
        &self,
        painter: &Painter,
        skin: &Skin,
        name: &str,
        at: Pos2,
        view: View,
        tint: Color32,
        opacity: f32,
        number: Option<u32>,
    ) {
        let look = |name: &str| skin.look(painter.ctx(), name);
        let special = look(name);
        // A skin with its own images for sliders does not get the normal overlay on them.
        let (circle, overlay, is_special) = if special.is_missing() || name == "hitcircle" {
            (look("hitcircle"), look("hitcircleoverlay"), false)
        } else {
            (special, look(&format!("{name}overlay")), true)
        };
        let scale = self.skin_scale(view);
        let radius = self.editor.difficulty().visible_radius() * view.scale;
        let edge = radius * 7.0 / 59.0;
        let white = Color32::WHITE.gamma_multiply(opacity);
        if circle.is_missing() {
            painter.circle_filled(at, radius - edge / 2.0, tint.gamma_multiply(opacity * 0.85));
        }
        circle.paint(painter, at, scale, 0.0, tint.gamma_multiply(opacity));
        let paint_overlay = || {
            if overlay.is_missing() && !is_special {
                painter.circle_stroke(at, radius - edge / 2.0, Stroke::new(edge, white));
            }
            overlay.paint(painter, at, scale, 0.0, white);
        };
        if !skin.overlay_above_number() {
            paint_overlay();
        }
        if let Some(number) = number
            && !skin.paint_number(painter, at, number, scale, white)
        {
            let font = FontId::proportional(radius * 0.85);
            painter.text(at, Align2::CENTER_CENTER, number.to_string(), font, white);
        }
        if skin.overlay_above_number() {
            paint_overlay();
        }
    }

    /// The look of this editor has no ticks, so only those of a skin are drawn.
    fn paint_ticks(
        &self,
        painter: &Painter,
        o: &HitObject,
        s: &osu_core::beatmap::Slider,
        path: &SliderPath,
        view: View,
        opacity: f32,
    ) {
        let Some(look) = self.skin.map(|s| s.look(painter.ctx(), "sliderscorepoint")) else { return };
        if !matches!(look, super::skin::Look::Image { .. }) {
            return;
        }
        let white = Color32::WHITE.gamma_multiply(opacity);
        for position in self.editor.slider_ticks(o, s).0 {
            let at = view.to_screen(path.position_at(position as f32));
            look.paint(painter, at, self.skin_scale(view), 0.0, white);
        }
    }

    /// The slider ball, while the slider is active.
    #[allow(clippy::too_many_arguments)]
    fn paint_ball(
        &self,
        painter: &Painter,
        o: &HitObject,
        d: &Derived,
        path: &SliderPath,
        slides: i32,
        view: View,
        tint: Color32,
    ) {
        let (start, now) = (f64::from(o.time), self.editor.time);
        if now < start || now > d.end_time || d.end_time <= start {
            return;
        }
        let progress = (now - start) / (d.end_time - start) * f64::from(slides.max(1));
        let within = (progress % 2.0) as f32;
        let along = if within > 1.0 { 2.0 - within } else { within };
        let at = view.to_screen(path.position_at(path.length() * along));
        if let Some(skin) = self.skin {
            // The direction in which it moves, also on the way back.
            let ahead = |by: f32| path.position_at((path.length() * along + by).clamp(0.0, path.length()));
            let (before, after) = (ahead(-1.0), ahead(1.0));
            let direction = vec2(after.x - before.x, after.y - before.y);
            let direction = if within > 1.0 { -direction } else { direction };
            let velocity = f64::from(path.length()) * f64::from(slides.max(1)) / (d.end_time - start);
            let scale = self.skin_scale(view);
            if skin.paint_ball(painter, at, scale, direction.angle(), now - start, velocity, tint) {
                return;
            }
        }
        let radius = self.editor.difficulty().visible_radius() * view.scale;
        // Mostly transparent, so the combo number stays readable at the start.
        painter.circle(at, radius * 0.8, tint.gamma_multiply(0.25), Stroke::new(2.0, Color32::WHITE));
    }

    fn paint_spinner(&self, painter: &Painter, o: &HitObject, d: &Derived, opacity: f32) {
        let centre = self.view.to_screen(Vec2::from(o.pos));
        let since = self.editor.time - f64::from(o.time);
        let length = (d.end_time - f64::from(o.time)).max(1.0);
        let left = (1.0 - since / length).clamp(0.0, 1.0) as f32;
        let turning = since.min(length) as f32;
        if let Some(skin) = self.skin
            && skin.paint_spinner(painter, centre, self.view.scale, left, turning, opacity)
        {
            return;
        }
        let white = Color32::WHITE.gamma_multiply(opacity * 0.7);
        let full = 180.0 * self.view.scale;
        painter.circle_stroke(centre, full, Stroke::new(2.0, white));
        painter.circle_filled(centre, 6.0 * self.view.scale, white);
        painter.circle_stroke(centre, full * left, Stroke::new(2.0, SELECTED.gamma_multiply(opacity)));
    }

    /// Outlines the selected objects that are not visible at the current time: circles, and heads
    /// and ends of sliders. They are one mesh, because there can be thousands.
    fn paint_outlines(&self, painter: &Painter) {
        let radius = self.editor.difficulty().visible_radius() * self.view.scale;
        let mut places = vec![];
        for (o, d) in self.editor.objects_with(self.previews) {
            if self.is_selected(o) && !o.is_spinner() && self.editor.opacity(o, d).is_none() {
                let view = self.view_of(o, d);
                let ends = d.path.as_ref().map(|p| p.end());
                for p in std::iter::once(Vec2::from(o.pos)).chain(ends) {
                    let at = view.to_screen(p);
                    // Those in the same place look like one.
                    places.push(((at.x * 2.0).round() as i32, (at.y * 2.0).round() as i32));
                }
            }
        }
        if places.is_empty() {
            return;
        }
        places.sort_unstable();
        places.dedup();
        // A whole map would be one yellow area. Fainter ones show where most of its objects are.
        const FULL: f32 = 100.0;
        let tint = SELECTED.gamma_multiply((FULL / places.len() as f32).clamp(0.06, 1.0));
        let (texture, half) = outline_texture(painter, radius);
        let mut mesh = egui::Mesh::with_texture(texture.id());
        // Eight-sided rings instead of squares leave out most of the empty middle.
        const SIDES: u32 = 8;
        let outer = (radius + OUTLINE + 1.0) / (std::f32::consts::PI / SIDES as f32).cos();
        let corners: Vec<egui::Vec2> = (0..SIDES)
            .map(|i| egui::Vec2::angled((i as f32 + 0.5) * std::f32::consts::TAU / SIDES as f32))
            .flat_map(|v| [v * (radius - 1.0), v * outer])
            .collect();
        for (x, y) in places {
            let (at, first) = (pos2(x as f32 / 2.0, y as f32 / 2.0), mesh.vertices.len() as u32);
            mesh.vertices.extend(corners.iter().map(|&v| egui::epaint::Vertex {
                pos: at + v,
                uv: pos2(0.5, 0.5) + v / (2.0 * half),
                color: tint,
            }));
            for i in 0..SIDES {
                let [a, b] = [i * 2, (i + 1) % SIDES * 2].map(|n| first + n);
                mesh.indices.extend([a, a + 1, b, a + 1, b + 1, b]);
            }
        }
        painter.add(mesh);
    }

    fn paint_selection(&self, painter: &Painter, o: &HitObject, d: &Derived) {
        let view = self.view_of(o, d);
        let radius = self.editor.difficulty().visible_radius() * view.scale;
        let stroke = Stroke::new(OUTLINE, SELECTED);
        let head = view.to_screen(Vec2::from(o.pos));
        painter.circle_stroke(head, radius, stroke);
        if let Some(path) = &d.path {
            let end = view.to_screen(path.end());
            painter.circle_stroke(end, radius, stroke);
            if let Some(edges) = self.editor.selected_edges() {
                let at_head = matches!(edges, Edges::AtHead) || matches!(edges, Edges::One(e) if e % 2 == 0);
                let at = if at_head { head } else { end };
                painter.circle_stroke(at, radius, Stroke::new(4.0, EDGE));
            }
        }
        if let Some(slider) = o.slider()
            && self.editor.selection().len() == 1
        {
            paint_control_points(painter, view, self.node_size, o.pos, &slider.points);
        }
    }

    fn paint_ghost(&self, painter: &Painter, ghost: &Ghost) {
        let radius = self.editor.difficulty().visible_radius() * self.view.scale;
        if let Some(path) = &ghost.path {
            self.paint_body(painter, None, path, self.view, Color32::GRAY, 0.6);
        }
        let head = self.view.to_screen(Vec2::from(ghost.head));
        let fill = Color32::from_white_alpha(25);
        painter.circle(head, radius - 2.0, fill, Stroke::new(2.0, Color32::from_white_alpha(140)));
        if !ghost.points.is_empty() {
            paint_control_points(painter, self.view, self.node_size, ghost.head, &ghost.points);
        }
    }
}

/// Width of the outline of selected objects, in points. It is outside of their radius.
const OUTLINE: f32 = 3.0;

/// An image of the outline, and half of its width in points. It is kept until the size changes.
fn outline_texture(painter: &Painter, radius: f32) -> (egui::TextureHandle, f32) {
    let scale = painter.pixels_per_point();
    let half = ((radius + OUTLINE) * scale).ceil() + 2.0;
    let id = egui::Id::unique("outline of selected objects");
    let kept = painter.ctx().data(|d| d.get_temp::<(f32, f32, egui::TextureHandle)>(id));
    if let Some((_, _, texture)) = kept.filter(|k| (k.0, k.1) == (radius, scale)) {
        return (texture, half / scale);
    }
    let side = half as usize * 2;
    let pixel = |i: usize| {
        let at = vec2((i % side) as f32 + 0.5 - half, (i / side) as f32 + 0.5 - half);
        let distance = at.length();
        let inside = (distance - radius * scale + 0.5).min((radius + OUTLINE) * scale - distance + 0.5);
        Color32::WHITE.gamma_multiply(inside.clamp(0.0, 1.0))
    };
    let image = egui::ColorImage::new([side, side], (0..side * side).map(pixel).collect());
    let texture = painter.ctx().load_texture("outline", image, egui::TextureOptions::LINEAR);
    painter.ctx().data_mut(|d| d.insert_temp(id, (radius, scale, texture.clone())));
    (texture, half / scale)
}

/// Control points and the lines between them. Repeated points are red.
fn paint_control_points(painter: &Painter, view: View, size: f32, head: Point, points: &[Point]) {
    let all: Vec<Point> = std::iter::once(head).chain(points.iter().copied()).collect();
    let screen: Vec<Pos2> = all.iter().map(|&p| view.to_screen(Vec2::from(p))).collect();
    painter.line(screen.clone(), Stroke::new(1.0, Color32::from_white_alpha(150)));
    for (i, at) in screen.iter().enumerate() {
        let red = (i > 0 && all[i - 1] == all[i]) || all.get(i + 1) == Some(&all[i]);
        let fill = if red { Color32::from_rgb(230, 60, 60) } else { Color32::from_gray(230) };
        let rect = Rect::from_center_size(pos2(at.x, at.y), vec2(size, size));
        painter.rect(rect, 0.0, fill, Stroke::new(1.0, Color32::BLACK), StrokeKind::Outside);
    }
}

fn paint_approach_circle(
    painter: &Painter,
    centre: Pos2,
    radius: f32,
    progress: f32,
    tint: Color32,
    opacity: f32,
) {
    let stroke = Stroke::new((radius * 0.06).max(1.5), tint.gamma_multiply(opacity));
    painter.circle_stroke(centre, radius * (1.0 + 3.0 * progress), stroke);
}

/// The chevron on a slider end that is played back, pointing in direction `back`.
fn paint_reverse_arrow(painter: &Painter, at: Pos2, back: egui::Vec2, radius: f32, opacity: f32) {
    let forward = if back.length() > 0.0 { back.normalized() } else { vec2(-1.0, 0.0) };
    let tip = at + forward * radius * 0.35;
    let wing = |side: f32| at - forward * radius * 0.2 + forward.rot90() * radius * 0.45 * side;
    let stroke = Stroke::new(radius * 0.16, Color32::WHITE.gamma_multiply(opacity));
    painter.line(vec![wing(1.0), tip, wing(-1.0)], stroke);
}
