//! Draws the playfield and its hit objects.

use super::background::Background;
use super::skin::{CIRCLE, Skin};
use super::sliders::{Blur, Body, Shadow, SliderRenderer};
use super::storyboard;
use super::{EDGE, SELECTED, colour};
use crate::settings::SliderLook;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use osu_core::beatmap::path::{SliderPath, Vec2};
use osu_core::beatmap::{CurveType, HitObject, Kind, ObjectId, Point};
use osu_core::editor::{Derived, Edges, Editor, PLAYFIELD, Previews};
use std::sync::Arc;

/// Maps between osu! pixels and the screen.
#[derive(Clone, Copy)]
pub struct View {
    /// The upper left corner of the playfield on the screen.
    pub origin: Pos2,
    pub scale: f32,
    /// Whether the map is upside down, as with Hard Rock. Everything that is clicked or drawn
    /// goes through this type, so nothing else has to know.
    pub flipped: bool,
}

impl View {
    /// Fits the playfield into `area`, with room for objects that stick out.
    pub fn fit(area: Rect) -> Self {
        const VISIBLE: egui::Vec2 = vec2(640.0, 480.0);
        let scale = (area.width() / VISIBLE.x).min(area.height() / VISIBLE.y).max(0.01);
        let size = vec2(PLAYFIELD.x as f32, PLAYFIELD.y as f32) * scale;
        Self { origin: area.center() - size / 2.0, scale, flipped: false }
    }
    pub fn flipped(self, flipped: bool) -> Self {
        Self { flipped, ..self }
    }
    /// A place on the screen, from the upper left corner of the playfield, or the other way.
    fn turn(self, y: f32) -> f32 {
        if self.flipped { PLAYFIELD.y as f32 - y } else { y }
    }
    pub fn to_screen(self, p: Vec2) -> Pos2 {
        self.origin + vec2(p.x, self.turn(p.y)) * self.scale
    }
    pub fn to_osu(self, p: Pos2) -> Vec2 {
        let v = (p - self.origin) / self.scale;
        Vec2::new(v.x, self.turn(v.y))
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
    /// `None` if there is none, or if it is turned off.
    pub storyboard: Option<&'a storyboard::Frame>,
    /// How bright the background is, from 0 to 1.
    pub brightness: f32,
    /// How much of the background image is seen, from 0 to 1. The rest is one colour.
    pub background_opacity: f32,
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
    /// How bright glass shows what is behind it. 1 is normal.
    pub glass_brightness: f32,
    pub shadow: Shadow,
    /// How much of the combo colour glass has, from 0 to 1.
    pub glass_colour: f32,
    /// Whether the circle around a moving slider ball is shown.
    pub follow_circle: bool,
    /// Whether the dots that lead from one object to the next are shown.
    pub follow_points: bool,
    /// A slider under the mouse, which shows its control points.
    pub hovered: Option<ObjectId>,
}

impl Scene<'_> {
    pub fn paint(&self, painter: &Painter, ghosts: &[Ghost]) {
        painter.rect_filled(self.area, 0.0, Color32::from_gray(18));
        if self.storyboard.is_none_or(|s| !s.hides_background) {
            self.background.paint(painter, self.area, self.brightness, self.background_opacity);
        }
        let is_wide = self.editor.map().get("General", "WidescreenStoryboard") == Some("1");
        let field = storyboard::field(self.view.origin, self.view.scale, is_wide);
        if let Some(storyboard) = self.storyboard {
            storyboard.paint_behind(painter, field);
        }
        self.paint_grid(painter);
        if let Some(skin) = self.skin {
            skin.set_circle_size(self.skin_scale(self.view) * CIRCLE * painter.pixels_per_point());
        }

        // Earlier objects go on top, so draw from last to first.
        let visible: Vec<_> = self
            .editor
            .objects_with(self.previews)
            .filter_map(|(o, d)| Some((o, d, self.editor.opacities(o, d)?)))
            .collect();
        if self.slider_look == SliderLook::Glass
            && let Some(sliders) = self.sliders
            && (visible.iter().any(|(o, ..)| o.is_slider()) || ghosts.iter().any(|g| g.path.is_some()))
        {
            sliders.copy_backdrop(painter, self.area, self.blur * self.view.scale);
        }
        self.paint_outlines(painter);
        if self.follow_points {
            self.paint_follow_points(painter);
        }
        for (o, d, opacity) in visible.iter().rev() {
            self.paint_object(painter, o, d, *opacity);
        }
        if let Some(storyboard) = self.storyboard {
            storyboard.paint_in_front(painter, field);
        }
        for (o, d, _) in &visible {
            if self.is_selected(o) {
                self.paint_selection(painter, o, d);
            }
            let is_only = self.is_selected(o) && self.editor.selection().len() == 1;
            if let Some(slider) = o.slider().filter(|_| is_only || self.hovered == Some(o.id)) {
                let look = (self.node_size, self.ink(150));
                paint_control_points(painter, self.view_of(o, d), look, o.pos, &slider.points, slider.curve);
            }
        }
        for ghost in ghosts {
            self.paint_ghost(painter, ghost);
        }
        if let Some(sliders) = self.sliders {
            sliders.end_frame(painter, self.area);
        }
    }

    /// For thin lines, which have to be seen on a background that was made white too.
    fn ink(&self, alpha: u8) -> Color32 {
        if self.brightness * (1.0 - self.background_opacity) > 0.45 {
            Color32::from_black_alpha(alpha.saturating_mul(2))
        } else {
            Color32::from_white_alpha(alpha)
        }
    }

    fn is_selected(&self, o: &HitObject) -> bool {
        self.editor.selection().contains(&o.id)
    }

    fn paint_grid(&self, painter: &Painter) {
        // The grid is the same upside down.
        let size = vec2(PLAYFIELD.x as f32, PLAYFIELD.y as f32) * self.view.scale;
        let field = Rect::from_min_size(self.view.origin, size);
        let step = self.editor.grid_size;
        let line = |major: bool| Stroke::new(1.0, self.ink(if major { 34 } else { 12 }));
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
        let mut shift = vec2(d.shown_offset.x, d.shown_offset.y);
        if self.is_selected(o) && !o.is_spinner() {
            shift += vec2(self.drag.0 as f32, self.drag.1 as f32);
        }
        let down = if self.view.flipped { -1.0 } else { 1.0 };
        View { origin: self.view.origin + vec2(shift.x, shift.y * down) * self.view.scale, ..self.view }
    }

    /// `opacities` are those of circles and slider bodies.
    fn paint_object(&self, painter: &Painter, o: &HitObject, d: &Derived, opacities: (f32, f32)) {
        let (opacity, body_opacity) = opacities;
        let view = self.view_of(o, d);
        let tint = colour(self.editor.colour(d.combo));
        let radius = self.editor.shown_difficulty().visible_radius();
        match &o.kind {
            Kind::Spinner { .. } => self.paint_spinner(painter, o, d, opacity),
            Kind::Slider(s) => {
                let Some(path) = &d.path else { return };
                self.paint_body(painter, Some(o.id), path, view, tint, body_opacity);
                let end = view.to_screen(path.end());
                self.paint_ticks(painter, o, s, path, view, body_opacity);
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
                            let white = Color32::WHITE.gamma_multiply(body_opacity);
                            arrow.paint(painter, end, self.skin_scale(view), back.angle(), white);
                        }
                        None => paint_reverse_arrow(painter, end, back, radius * view.scale, body_opacity),
                    }
                }
                self.paint_circle(painter, o, d, view, tint, opacity);
                if self.follow_circle {
                    self.paint_follow_circle(painter, o, d, path, s.slides, view);
                }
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
        if alpha <= 0.0 {
            return;
        }
        let border = self.skin.and_then(Skin::slider_border).unwrap_or(Color32::from_gray(235));
        // The one being placed is grey.
        let track = self.skin.and_then(Skin::slider_track).filter(|_| id.is_some());
        let radius = self.editor.shown_difficulty().visible_radius();
        let body = Body {
            id,
            path: path.clone(),
            radius,
            colour: track.unwrap_or(tint),
            border,
            alpha,
            shadow: self.shadow,
            origin: view.to_screen(Vec2::default()),
            scale: vec2(view.scale, if view.flipped { -view.scale } else { view.scale }),
            brightness: self.glass_brightness,
            tint: self.glass_colour,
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
        if opacity <= 0.0 {
            return;
        }
        let centre = view.to_screen(Vec2::from(o.pos));
        let radius = self.editor.shown_difficulty().visible_radius() * view.scale;
        let white = Color32::WHITE.gamma_multiply(opacity);
        if !o.is_slider() {
            // At a slider, that of the body goes around both.
            let strength = self.shadow.opacity * opacity;
            paint_shadow(painter, centre, radius, self.shadow.blur * view.scale, strength);
        }
        let remaining = f64::from(o.time) - self.editor.time;
        let has_approach = remaining > 0.0 && !self.editor.mods().hidden;
        let progress = (remaining / self.editor.shown_difficulty().preempt()) as f32;
        if let Some(skin) = self.skin {
            let name = if o.is_slider() { "sliderstartcircle" } else { "hitcircle" };
            self.paint_disc(painter, skin, name, centre, view, tint, opacity, Some(d.combo.number));
            if has_approach {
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

        if has_approach {
            paint_approach_circle(painter, centre, radius, progress, tint, opacity);
        }
    }

    /// Points per pixel of a skin's images.
    fn skin_scale(&self, view: View) -> f32 {
        2.0 * self.editor.shown_difficulty().radius() * view.scale / CIRCLE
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
        let radius = self.editor.shown_difficulty().visible_radius() * view.scale;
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

    /// The circle around the slider ball. It grows at the start and shrinks after the end.
    fn paint_follow_circle(
        &self,
        painter: &Painter,
        o: &HitObject,
        d: &Derived,
        path: &SliderPath,
        slides: i32,
        view: View,
    ) {
        let start = f64::from(o.time);
        let Some((size, opacity)) = follow_circle(self.editor.time - start, d.end_time - start) else {
            return;
        };
        let done = ((self.editor.time - start) / (d.end_time - start)).min(1.0);
        let at = view.to_screen(path.position_at(path.length() * ball_place(done, slides).0));
        let tint = Color32::WHITE.gamma_multiply(opacity);
        if let Some(skin) = self.skin {
            let look = skin.look(painter.ctx(), "sliderfollowcircle");
            let look =
                if look.is_missing() { skin.look(painter.ctx(), "sliderfollowcircle-0") } else { look };
            if !look.is_missing() {
                // The image has the full size, which is twice that of a circle.
                look.paint(painter, at, self.skin_scale(view) * size / 2.0, 0.0, tint);
                return;
            }
        }
        let radius = self.editor.shown_difficulty().visible_radius() * view.scale;
        let orange = Color32::from_rgb(255, 170, 60).gamma_multiply(opacity * 0.8);
        painter.circle_stroke(at, radius * size, Stroke::new((radius * 0.07).max(1.5), orange));
    }

    /// The dots that lead from the end of each object to the next one of the same combo.
    fn paint_follow_points(&self, painter: &Painter) {
        let now = self.editor.time;
        let frames = self.skin.map_or(vec![], |s| s.frames(painter.ctx(), "followpoint"));
        let mut last: Option<(&HitObject, &Derived)> = None;
        for (o, d) in self.editor.objects_with(self.previews) {
            let Some((before, b)) = last.replace((o, d)) else { continue };
            let (from, to) = (b.end_time, f64::from(o.time));
            if now < from - FOLLOW_PREEMPT || now > to + FOLLOW_FADE {
                continue;
            }
            if o.new_combo || o.is_spinner() || before.is_spinner() {
                continue;
            }
            // Where the ball is at the end.
            let end = match (&b.path, before.slider()) {
                (Some(path), Some(s)) if s.slides % 2 != 0 => path.end(),
                _ => Vec2::from(before.pos),
            };
            let start = self.view_of(before, b).to_screen(end);
            let view = self.view_of(o, d);
            let way = view.to_screen(Vec2::from(o.pos)) - start;
            let angle = way.angle();
            for (fraction, moment) in follow_places(way.length() / view.scale, from, to) {
                let since = now - (moment - FOLLOW_PREEMPT);
                let Some((moved, opacity)) = follow_state(since) else { continue };
                // They fly to their place, and get smaller.
                let at = start + way * (fraction - 0.1 * (1.0 - moved));
                let size = 1.5 - 0.5 * moved;
                let white = Color32::WHITE.gamma_multiply(opacity);
                if let Some(skin) = self.skin
                    && !frames.is_empty()
                {
                    let frame = (since / skin.frame_time(frames.len())) as usize;
                    let look = &frames[frame.min(frames.len() - 1)];
                    look.paint(painter, at, self.skin_scale(view) * size, angle, white);
                } else {
                    let half = self.editor.shown_difficulty().radius() * view.scale * 0.09 * size;
                    let along = way.normalized() * half;
                    let line = [at - along, at + along];
                    painter.line_segment(line, Stroke::new(half * 0.7, white.gamma_multiply(0.6)));
                }
            }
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
        let (along, is_back) = ball_place((now - start) / (d.end_time - start), slides);
        let at = view.to_screen(path.position_at(path.length() * along));
        if let Some(skin) = self.skin {
            // The direction in which it moves, also on the way back.
            let ahead = |by: f32| path.position_at((path.length() * along + by).clamp(0.0, path.length()));
            let (before, after) = (ahead(-1.0), ahead(1.0));
            let direction = view.to_screen(after) - view.to_screen(before);
            let direction = if is_back { -direction } else { direction };
            let velocity = f64::from(path.length()) * f64::from(slides.max(1)) / (d.end_time - start);
            let scale = self.skin_scale(view);
            if skin.paint_ball(painter, at, scale, direction.angle(), now - start, velocity, tint) {
                return;
            }
        }
        let radius = self.editor.shown_difficulty().visible_radius() * view.scale;
        // Mostly transparent, so the combo number stays readable at the start.
        painter.circle(at, radius * 0.8, tint.gamma_multiply(0.25), Stroke::new(2.0, Color32::WHITE));
    }

    fn paint_spinner(&self, painter: &Painter, o: &HitObject, d: &Derived, opacity: f32) {
        let centre = self.view.to_screen(Vec2::from(o.pos));
        let since = self.editor.time - f64::from(o.time);
        let length = (d.end_time - f64::from(o.time)).max(1.0);
        let left = (1.0 - since / length).clamp(0.0, 1.0) as f32;
        let turning = since.min(length) as f32;
        // Like approach circles, it is not shown with Hidden.
        let left = (!self.editor.mods().hidden).then_some(left);
        if let Some(skin) = self.skin
            && skin.paint_spinner(painter, centre, self.view.scale, left, turning, opacity)
        {
            return;
        }
        let white = Color32::WHITE.gamma_multiply(opacity * 0.7);
        let full = 180.0 * self.view.scale;
        painter.circle_stroke(centre, full, Stroke::new(2.0, white));
        painter.circle_filled(centre, 6.0 * self.view.scale, white);
        if let Some(left) = left {
            painter.circle_stroke(centre, full * left, Stroke::new(2.0, SELECTED.gamma_multiply(opacity)));
        }
    }

    /// Outlines the selected objects that are not visible at the current time: circles, and heads
    /// and ends of sliders. They are one mesh, because there can be thousands.
    fn paint_outlines(&self, painter: &Painter) {
        let radius = self.editor.shown_difficulty().visible_radius() * self.view.scale;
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
        const FULL: f32 = 400.0;
        let tint = SELECTED.gamma_multiply((FULL / places.len() as f32).clamp(0.15, 1.0));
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
        let radius = self.editor.shown_difficulty().visible_radius() * view.scale;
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
    }

    fn paint_ghost(&self, painter: &Painter, ghost: &Ghost) {
        let radius = self.editor.shown_difficulty().visible_radius() * self.view.scale;
        if let Some(path) = &ghost.path {
            self.paint_body(painter, None, path, self.view, Color32::GRAY, 0.6);
        }
        let head = self.view.to_screen(Vec2::from(ghost.head));
        painter.circle(head, radius - 2.0, self.ink(25), Stroke::new(2.0, self.ink(140)));
        if !ghost.points.is_empty() {
            let look = (self.node_size, self.ink(150));
            paint_control_points(painter, self.view, look, ghost.head, &ghost.points, CurveType::Bezier);
        }
    }
}

/// How long before the way to an object reaches a follow point it appears, in milliseconds.
/// These numbers are those of osu!(lazer), which copies stable.
const FOLLOW_PREEMPT: f64 = 800.0;
const FOLLOW_FADE: f64 = 400.0;

/// Where follow points are on a way of this many osu! pixels, from 0 to 1, and when the way
/// between two times reaches them.
fn follow_places(length: f32, from: f64, to: f64) -> impl Iterator<Item = (f32, f64)> {
    const SPACING: f32 = 32.0;
    let count = ((length.floor() - SPACING * 2.5) / SPACING).ceil().max(0.0) as usize;
    (0..count).map(move |i| {
        let fraction = SPACING * (1.5 + i as f32) / length;
        (fraction, from + f64::from(fraction) * (to - from))
    })
}

/// How far a follow point is on its way to its place, and its opacity, this long after it
/// appeared.
fn follow_state(since: f64) -> Option<(f32, f32)> {
    let visible = 0.0..FOLLOW_PREEMPT + FOLLOW_FADE;
    visible.contains(&since).then(|| {
        let shown = (since / FOLLOW_FADE).min(1.0);
        let hidden = ((since - FOLLOW_PREEMPT) / FOLLOW_FADE).max(0.0);
        (ease_out(shown as f32), (shown - hidden) as f32)
    })
}

fn ease_out(x: f32) -> f32 {
    x * (2.0 - x)
}

/// The size of the follow circle, where a hit circle is 1, and its opacity. As in stable.
fn follow_circle(since_start: f64, length: f64) -> Option<(f32, f32)> {
    const AFTER: f64 = 200.0;
    if length <= 0.0 || !(0.0..length + AFTER).contains(&since_start) {
        return None;
    }
    let grown = |t: f64| 1.0 + ease_out((t / length.min(180.0)).min(1.0) as f32);
    if since_start <= length {
        return Some((grown(since_start), (since_start / length.min(60.0)).min(1.0) as f32));
    }
    let gone = ((since_start - length) / AFTER) as f32;
    Some((2.0 - 0.4 * ease_out(gone), 1.0 - gone * gone))
}

/// Where the ball is on the path, from 0 to 1, and whether it is on the way back.
fn ball_place(done: f64, slides: i32) -> (f32, bool) {
    let progress = done * f64::from(slides.max(1));
    let within = (progress % 2.0) as f32;
    if within > 1.0 { (2.0 - within, true) } else { (within, false) }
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

/// Control points and the lines between them. Repeated points are red, and those of
/// Catmull curves green. `size` is that of the points, and `line` the colour of the lines.
fn paint_control_points(
    painter: &Painter,
    view: View,
    (size, line): (f32, Color32),
    head: Point,
    points: &[Point],
    curve: CurveType,
) {
    let all: Vec<Point> = std::iter::once(head).chain(points.iter().copied()).collect();
    let screen: Vec<Pos2> = all.iter().map(|&p| view.to_screen(Vec2::from(p))).collect();
    painter.line(screen.clone(), Stroke::new(1.0, line));
    for (i, at) in screen.iter().enumerate() {
        let red = (i > 0 && all[i - 1] == all[i]) || all.get(i + 1) == Some(&all[i]);
        let fill = match curve {
            CurveType::Catmull => Color32::from_rgb(70, 200, 110),
            _ if red => Color32::from_rgb(230, 60, 60),
            _ => Color32::from_gray(230),
        };
        let rect = Rect::from_center_size(pos2(at.x, at.y), vec2(size, size));
        painter.rect(rect, 0.0, fill, Stroke::new(1.0, Color32::BLACK), StrokeKind::Outside);
    }
}

/// A shadow around a circle, like that of slider bodies.
fn paint_shadow(painter: &Painter, centre: Pos2, radius: f32, blur: f32, opacity: f32) {
    const CORNERS: u32 = 64;
    /// Between them the shade changes evenly, which comes close enough to the curve.
    const RINGS: u32 = 6;
    if blur <= 0.0 || opacity <= 0.0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for ring in 0..=RINGS {
        let left = 1.0 - ring as f32 / RINGS as f32;
        let shade = Color32::from_black_alpha((opacity * left * left * (3.0 - 2.0 * left) * 255.0) as u8);
        // The first one lies a little under the edge, which is soft.
        let distance = if ring == 0 { radius - 1.0 } else { radius + (1.0 - left) * blur };
        for corner in 0..CORNERS {
            let angle = corner as f32 / CORNERS as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(centre + distance * vec2(angle.cos(), angle.sin()), shade);
            if ring > 0 {
                let (here, next) = (ring * CORNERS + corner, ring * CORNERS + (corner + 1) % CORNERS);
                mesh.add_triangle(here, next, here - CORNERS);
                mesh.add_triangle(next, next - CORNERS, here - CORNERS);
            }
        }
    }
    painter.add(mesh);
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
pub fn paint_reverse_arrow(painter: &Painter, at: Pos2, back: egui::Vec2, radius: f32, opacity: f32) {
    let forward = if back.length() > 0.0 { back.normalized() } else { vec2(-1.0, 0.0) };
    let tip = at + forward * radius * 0.35;
    let wing = |side: f32| at - forward * radius * 0.2 + forward.rot90() * radius * 0.45 * side;
    let stroke = Stroke::new(radius * 0.16, Color32::WHITE.gamma_multiply(opacity));
    painter.line(vec![wing(1.0), tip, wing(-1.0)], stroke);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flipped_view_goes_both_ways() {
        let area = Rect::from_min_size(pos2(10.0, 20.0), vec2(1280.0, 960.0));
        let (view, flipped) = (View::fit(area), View::fit(area).flipped(true));
        let place = Vec2::new(100.0, 84.0);
        assert_eq!(flipped.to_screen(place), view.to_screen(Vec2::new(100.0, 300.0)));
        assert_eq!(flipped.to_osu(flipped.to_screen(place)), place);
    }

    #[test]
    fn follow_points_keep_away_from_both_objects() {
        let places: Vec<_> = follow_places(200.0, 1000.0, 2000.0).collect();
        let fractions: Vec<f32> = places.iter().map(|p| p.0 * 200.0).collect();
        assert_eq!(fractions, [48.0, 80.0, 112.0, 144.0]);
        assert!((places[1].1 - 1400.0).abs() < 0.01, "the middle of the way at the middle of the time");
        assert_eq!(follow_places(80.0, 0.0, 1.0).count(), 0);
        assert_eq!(follow_places(0.0, 0.0, 1.0).count(), 0);
        assert_eq!(
            [-1.0, 0.0, 400.0, 1000.0].map(|t| follow_state(t).map(|s| s.1)),
            [None, Some(0.0), Some(1.0), Some(0.5)]
        );
    }

    #[test]
    fn the_follow_circle_grows_and_goes_away() {
        assert_eq!(follow_circle(0.0, 500.0), Some((1.0, 0.0)));
        assert_eq!(follow_circle(180.0, 500.0), Some((2.0, 1.0)));
        assert_eq!(follow_circle(500.0, 500.0), Some((2.0, 1.0)));
        assert!(follow_circle(600.0, 500.0).is_some_and(|(size, o)| size < 2.0 && o < 1.0));
        assert_eq!((follow_circle(-1.0, 500.0), follow_circle(700.0, 500.0)), (None, None));
    }

    #[test]
    fn the_ball_turns_at_repeats() {
        assert_eq!(ball_place(0.25, 2), (0.5, false));
        assert_eq!(ball_place(0.75, 2), (0.5, true));
        assert_eq!((ball_place(1.0, 1).0, ball_place(1.0, 2).0), (1.0, 0.0));
    }
}
