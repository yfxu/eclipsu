//! Draws the object timeline at the top of the editor.

use super::playfield::paint_reverse_arrow;
use super::{EDGE, colour, waveform};
use crate::layout::colours;
use egui::{Align2, Color32, FontId, Painter, Rect, Stroke, StrokeKind, pos2, vec2};
use osu_audio::waveform::Detail;
use osu_core::beatmap::{HitObject, ObjectId, timing};
use osu_core::editor::{Break, Derived, Editor, Previews};

pub struct Timeline<'a> {
    pub editor: &'a Editor,
    pub area: Rect,
    /// Points per millisecond.
    pub zoom: f32,
    /// How far the selection is being dragged, in milliseconds.
    pub drag: i32,
    /// An object whose end is being dragged.
    pub previews: Option<&'a Previews>,
}

impl Timeline<'_> {
    pub fn x(&self, time: f64) -> f32 {
        self.area.center().x + ((time - self.editor.time) as f32) * self.zoom
    }

    pub fn time(&self, x: f32) -> f64 {
        self.editor.time + f64::from((x - self.area.center().x) / self.zoom)
    }

    fn radius(&self) -> f32 {
        self.area.height() * 0.24
    }

    /// Vertical centre of the objects. There is free space above and below them,
    /// where a selection can be started even if objects follow each other closely.
    fn centre(&self) -> f32 {
        self.area.top() + self.area.height() * 0.47
    }

    fn times(&self, o: &HitObject, d: &Derived) -> (f64, f64) {
        let shift = if self.editor.selection().contains(&o.id) { f64::from(self.drag) } else { 0.0 };
        (f64::from(o.time) + shift, d.end_time + shift)
    }

    /// Objects on screen, in time order.
    fn visible(&self) -> impl DoubleEndedIterator<Item = (&HitObject, &Derived)> {
        self.editor.objects_with(self.previews).filter(|(o, d)| {
            let (start, end) = self.times(o, d);
            self.x(end) >= self.area.left() - 40.0 && self.x(start) <= self.area.right() + 40.0
        })
    }

    pub fn pick(&self, at: egui::Pos2) -> Option<ObjectId> {
        let r = self.radius();
        let hits = self.visible().filter(|(o, d)| {
            let (start, end) = self.times(o, d);
            let nearest = at.x.clamp(self.x(start), self.x(end).max(self.x(start)));
            at.distance(pos2(nearest, self.centre())) <= r
        });
        self.editor.selected_or_first(hits.map(|(o, _)| o.id))
    }

    /// Whether `at` is on the end of an object that lasts, and not on its start.
    pub fn is_on_end(&self, id: ObjectId, at: egui::Pos2) -> bool {
        let r = self.radius();
        self.visible().find(|(o, _)| o.id == id).is_some_and(|(o, d)| {
            let (start, end) = self.times(o, d);
            at.x > self.x(start) + r && (at.x - self.x(end)).abs() <= r
        })
    }

    /// The edge of a slider at `at`: 0 is the head, then the repeats, then the end.
    pub fn edge_at(&self, id: ObjectId, at: egui::Pos2) -> Option<usize> {
        let (o, d) = self.visible().find(|(o, _)| o.id == id)?;
        let slides = o.slider()?.slides.max(1);
        let (start, end) = self.times(o, d);
        let (x, x_end) = (self.x(start), self.x(end));
        // Edges closer together than their circles go to the nearest one.
        let edge = ((at.x - x) / (x_end - x).max(0.01) * slides as f32).round().clamp(0.0, slides as f32);
        let distance = (at.x - x - (x_end - x) * edge / slides as f32).abs();
        (distance <= self.radius()).then_some(edge as usize)
    }

    /// The break with its start (`false`) or end (`true`) at `at`.
    pub fn break_edge_at(&self, at: egui::Pos2) -> Option<(usize, bool)> {
        const REACH: f32 = 6.0;
        let breaks = self.editor.map().breaks();
        let edges = breaks.iter().enumerate().flat_map(|(i, b)| [(i, false, b.0), (i, true, b.1)]);
        let distance = |time: f64| (self.x(time) - at.x).abs();
        let nearest = edges.min_by(|a, b| distance(a.2).total_cmp(&distance(b.2)))?;
        (distance(nearest.2) <= REACH).then_some((nearest.0, nearest.1))
    }

    fn paint_breaks(&self, painter: &Painter, dragged: Option<(usize, Break)>) {
        let theme = colours(painter.ctx());
        for (i, b) in self.editor.map().breaks().into_iter().enumerate() {
            let (from, to) = dragged.filter(|d| d.0 == i).map_or(b, |d| d.1);
            let (left, right) = (self.x(from), self.x(to));
            if right < self.area.left() || left > self.area.right() {
                continue;
            }
            let rect = Rect::from_x_y_ranges(left..=right, self.area.y_range());
            painter.rect_filled(rect, 0.0, theme.grey(62));
            for x in [left, right] {
                painter.vline(x, self.area.y_range(), Stroke::new(3.0, theme.grey(150)));
            }
            // Repeated at fixed places, so that it moves along with the timeline.
            const SPACING: f32 = 160.0;
            const TEXT_WIDTH: f32 = 44.0;
            if right - left < TEXT_WIDTH {
                continue;
            }
            let count = ((right - left) / SPACING).floor().max(1.0);
            let step = (right - left) / count;
            let first = ((self.area.left() - TEXT_WIDTH - left) / step).floor().max(0.0);
            let places = (first as usize..count as usize).map(|n| left + (n as f32 + 0.5) * step);
            for x in places.take_while(|x| *x < self.area.right() + TEXT_WIDTH) {
                let font = FontId::proportional(13.0);
                let at = pos2(x, self.area.center().y);
                painter.text(at, Align2::CENTER_CENTER, "Break", font, theme.grey(190));
            }
        }
    }

    /// `dragged` is a break that is being changed, and where it would be. `draft` is the start
    /// and end of a slider that is being placed. `wave` is the song, and how far it runs ahead.
    pub fn paint(
        &self,
        painter: &Painter,
        dragged: Option<(usize, Break)>,
        draft: Option<(f64, f64)>,
        wave: Option<(&Detail, f64)>,
    ) {
        let theme = colours(painter.ctx());
        painter.rect_filled(self.area, 0.0, theme.grey(28));
        self.paint_breaks(painter, dragged);
        if let Some((wave, offset)) = wave {
            let half = (self.centre() - self.area.top()) * 0.95;
            let y = self.centre() - half..=self.centre() + half;
            let area = Rect::from_x_y_ranges(self.area.x_range(), y);
            let from = self.time(self.area.left()) + offset;
            let colour = theme.accent.gamma_multiply(0.55);
            waveform::paint(painter, wave, area, from, self.zoom, colour);
        }
        self.paint_ticks(painter);
        for (o, d) in self.visible().collect::<Vec<_>>().into_iter().rev() {
            self.paint_object(painter, o, d);
        }
        if let Some((start, end)) = draft {
            self.paint_draft(painter, start, end);
        }
        let middle = self.area.center().x;
        for x in [middle - 1.5, middle + 1.5] {
            painter.vline(x, self.area.y_range(), Stroke::new(1.0, theme.strong));
        }
    }

    /// Grey, as on the playfield, because it is no object yet.
    fn paint_draft(&self, painter: &Painter, start: f64, end: f64) {
        let (r, y) = (self.radius(), self.centre());
        let theme = colours(painter.ctx());
        let stroke = Stroke::new(1.5, theme.veil(200));
        let (x, x_end) = (self.x(start), self.x(end));
        if end > start {
            let body = Rect::from_min_max(pos2(x - r, y - r), pos2(x_end + r, y + r));
            painter.rect(body, r, theme.veil(60), stroke, StrokeKind::Inside);
            painter.circle(pos2(x_end, y), r - 1.0, theme.grey(120), stroke);
        }
        painter.circle(pos2(x, y), r - 1.0, theme.grey(120), stroke);
    }

    fn paint_ticks(&self, painter: &Painter) {
        let points = &self.editor.map().timing_points;
        let (from, to) = (self.time(self.area.left()), self.time(self.area.right()));
        let divisor = self.editor.divisor;
        let mut time = from;
        while let Some(grid) = timing::grid_at(points, time) {
            let step = grid.beat_length / f64::from(divisor);
            // Skip divisions too dense to tell apart.
            let every = if step as f32 * self.zoom < 3.0 { i64::from(divisor) } else { 1 };
            if (step * every as f64) as f32 * self.zoom >= 2.0 {
                let mut n = ((time - grid.offset) / step).ceil() as i64;
                n += (-n).rem_euclid(every);
                loop {
                    let t = grid.offset + n as f64 * step;
                    if t > to || t >= grid.end {
                        break;
                    }
                    self.paint_tick(painter, t, n, i64::from(divisor), i64::from(grid.meter));
                    n += every;
                }
            }
            if grid.end >= to {
                break;
            }
            time = grid.end;
        }
        for p in points.iter().filter(|p| (from..=to).contains(&p.time)) {
            let c =
                if p.uninherited { Color32::from_rgb(255, 70, 70) } else { Color32::from_rgb(90, 220, 90) };
            let x = self.x(p.time);
            let top = self.area.top();
            painter.vline(x, top..=top + self.area.height() * 0.22, Stroke::new(2.0, c));
        }
    }

    fn paint_tick(&self, painter: &Painter, time: f64, n: i64, divisor: i64, meter: i64) {
        let theme = colours(painter.ctx());
        let within = n.rem_euclid(divisor);
        let (height, c) = if within == 0 {
            let downbeat = (n / divisor).rem_euclid(meter) == 0;
            (if downbeat { 0.45 } else { 0.3 }, theme.strong)
        } else {
            (0.18, theme.legible(division_colour(divisor / gcd(within, divisor))))
        };
        let bottom = self.area.bottom();
        let range = bottom - self.area.height() * height..=bottom;
        painter.vline(self.x(time), range, Stroke::new(1.0, c));
    }

    fn paint_object(&self, painter: &Painter, o: &HitObject, d: &Derived) {
        let (start, end) = self.times(o, d);
        let r = self.radius();
        let y = self.centre();
        let selected = self.editor.selection().contains(&o.id);
        let theme = colours(painter.ctx());
        let edge = if selected { theme.selected } else { theme.strong };
        let stroke = Stroke::new(if selected { 3.0 } else { 1.5 }, edge);
        let tint = if o.is_spinner() { Color32::from_gray(110) } else { colour(self.editor.colour(d.combo)) };
        let (x, x_end) = (self.x(start), self.x(end));
        if end > start {
            let body = Rect::from_min_max(pos2(x - r, y - r), pos2(x_end + r, y + r));
            painter.rect(body, r, tint.gamma_multiply(0.6), stroke, StrokeKind::Inside);
            // The end and the repeats, with earlier ones in front as for whole objects.
            let slides = o.slider().map_or(0, |s| s.slides.clamp(1, 200));
            for i in (1..=slides).rev() {
                let at = x + (x_end - x) * i as f32 / slides as f32;
                if at >= self.area.left() - r && at <= self.area.right() + r {
                    painter.circle(pos2(at, y), r - 1.0, tint, stroke);
                    if i < slides {
                        paint_reverse_arrow(painter, pos2(at, y), vec2(-1.0, 0.0), r, 1.0);
                    }
                }
            }
        }
        painter.circle(pos2(x, y), r - 1.0, tint, stroke);
        let edges = self.editor.selected_edges().filter(|_| selected);
        let slides = o.slider().map_or(1, |s| s.slides.max(1));
        for edge in (0..=slides).filter(|&e| edges.is_some_and(|s| s.contains(e as usize))) {
            let at = x + (x_end - x) * edge as f32 / slides as f32;
            painter.circle(pos2(at, y), r - 1.0, theme.selected.gamma_multiply(0.6), Stroke::new(3.0, EDGE));
            if (1..slides).contains(&edge) {
                paint_reverse_arrow(painter, pos2(at, y), vec2(-1.0, 0.0), r, 1.0);
            }
        }
        if d.combo.number > 0 {
            let font = FontId::proportional(r * 1.1);
            painter.text(pos2(x, y), Align2::CENTER_CENTER, d.combo.number, font, theme.on_colour(tint));
        }
        if o.new_combo {
            let mark = Rect::from_center_size(pos2(x, self.area.top() + 3.0), vec2(6.0, 4.0));
            painter.rect_filled(mark, 0.0, tint);
        }
    }
}

/// Tick colours by the smallest division a tick belongs to.
fn division_colour(division: i64) -> Color32 {
    match division {
        2 => Color32::from_rgb(230, 60, 60),
        4 => Color32::from_rgb(70, 120, 255),
        3 | 6 => Color32::from_rgb(180, 80, 220),
        8 | 12 => Color32::from_rgb(230, 210, 60),
        _ => Color32::from_gray(130),
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a } else { gcd(b, a % b) }
}
