//! Slider geometry, following stable's algorithms and `f32` precision.

use super::objects::{CurveType, Point, Slider};
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub fn length(self) -> f32 {
        self.x.hypot(self.y)
    }
    pub fn distance(self, o: Self) -> f32 {
        (self - o).length()
    }
}

impl From<Point> for Vec2 {
    fn from(p: Point) -> Self {
        Self::new(p.x as f32, p.y as f32)
    }
}
impl Add for Vec2 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

/// Steps per Catmull segment.
const CATMULL_DETAIL: usize = 50;
const BEZIER_TOLERANCE_SQ: f32 = 0.25 * 0.25;
const MIN_SEGMENT: f64 = 0.0001;

/// A flattened slider path, cut or extended to the slider's pixel length.
#[derive(Clone, Debug)]
pub struct SliderPath {
    /// Never empty. The first point is the slider head.
    pub points: Vec<Vec2>,
    /// Distance from the head to each point.
    distances: Vec<f32>,
    /// Length of the drawn curve before it was fitted to the pixel length.
    pub natural_length: f64,
}

impl SliderPath {
    pub fn new(head: Point, slider: &Slider, version: i32) -> Self {
        let mut path = Self::unfitted(head, slider.curve, &slider.points, version);
        if slider.length > 0.0 {
            path.fit(slider.length);
        }
        path
    }

    /// The full curve through the control points, ignoring any pixel length.
    pub fn unfitted(head: Point, curve: CurveType, points: &[Point], version: i32) -> Self {
        let control: Vec<Vec2> =
            std::iter::once(head).chain(points.iter().copied()).map(Vec2::from).collect();
        let mut out = flatten(curve, &control, version);
        out.dedup();
        let mut path = Self { points: out, distances: vec![], natural_length: 0.0 };
        path.measure();
        path.natural_length = path.points.windows(2).map(|w| f64::from(w[0].distance(w[1]))).sum();
        path
    }

    fn measure(&mut self) {
        self.distances.clear();
        let mut total = 0.0f64;
        self.distances.push(0.0);
        for w in self.points.windows(2) {
            total += f64::from(w[0].distance(w[1]));
            self.distances.push(total as f32);
        }
    }

    /// Drops segments from the end until the length fits, then cuts the last one.
    /// If the curve is too short, the same step extends its last segment instead.
    fn fit(&mut self, length: f64) {
        let mut excess = self.natural_length - length;
        while let [.., a, b] = self.points[..] {
            let segment = f64::from(a.distance(b));
            if segment > excess + MIN_SEGMENT {
                let scale = ((segment - excess) / segment) as f32;
                *self.points.last_mut().expect("slice pattern has two points") = a + (b - a) * scale;
                break;
            }
            self.points.pop();
            excess -= segment;
        }
        self.measure();
    }

    pub fn length(&self) -> f32 {
        self.distances.last().copied().unwrap_or(0.0)
    }

    pub fn end(&self) -> Vec2 {
        self.points.last().copied().unwrap_or_default()
    }

    pub fn position_at(&self, distance: f32) -> Vec2 {
        let i = self.distances.partition_point(|&d| d < distance);
        if i == 0 {
            return self.points[0];
        }
        if i >= self.points.len() {
            return self.end();
        }
        let (from, to) = (self.distances[i - 1], self.distances[i]);
        let (a, b) = (self.points[i - 1], self.points[i]);
        a + (b - a) * ((distance - from) / (to - from))
    }

    /// Distance from `p` to the closest part of the path.
    pub fn distance_to(&self, p: Vec2) -> f32 {
        let mut best = p.distance(self.points[0]);
        for w in self.points.windows(2) {
            best = best.min(segment_distance(p, w[0], w[1]).0);
        }
        best
    }
}

/// Distance from `p` to segment `ab`, and how far along the segment (0-1) that is.
pub fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let len_sq = ab.x * ab.x + ab.y * ab.y;
    let ap = p - a;
    let t = if len_sq > 0.0 { ((ap.x * ab.x + ap.y * ab.y) / len_sq).clamp(0.0, 1.0) } else { 0.0 };
    (p.distance(a + ab * t), t)
}

fn flatten(curve: CurveType, p: &[Vec2], version: i32) -> Vec<Vec2> {
    match curve {
        _ if p.len() < 2 => p.to_vec(),
        CurveType::Linear => p.to_vec(),
        CurveType::Catmull => catmull(p),
        CurveType::Bezier => compound_bezier(p, version),
        CurveType::Perfect => match p.len() {
            2 => p.to_vec(),
            3 => circle(p[0], p[1], p[2]).unwrap_or_else(|| p.to_vec()),
            _ => compound_bezier(p, version),
        },
    }
}

/// Bezier curves joined at repeated ("red") control points.
fn compound_bezier(p: &[Vec2], version: i32) -> Vec<Vec2> {
    let mut out = vec![p[0]];
    let mut start = 0;
    let mut i = 0;
    while i < p.len() {
        // Formats up to v6 do not split at repeated points.
        let split = version > 6 && i + 2 < p.len() && p[i] == p[i + 1];
        if split || i == p.len() - 1 {
            let segment = &p[start..=i];
            if segment.len() == 2 {
                out.push(segment[1]);
            } else if segment.len() > 2 {
                bezier(segment, &mut out);
            }
            if split {
                i += 1;
            }
            start = i;
        }
        i += 1;
    }
    out
}

/// Adaptive subdivision, as in stable's `BezierApproximator`.
fn bezier(control: &[Vec2], out: &mut Vec<Vec2>) {
    let mut pending = vec![control.to_vec()];
    while let Some(mut curve) = pending.pop() {
        let flat = curve.windows(3).all(|w| {
            let d = w[0] - w[1] * 2.0 + w[2];
            d.x * d.x + d.y * d.y <= BEZIER_TOLERANCE_SQ * 4.0
        });
        let (left, right) = subdivide(&mut curve);
        if flat {
            let n = left.len();
            // `left` and `right` share a point; join them into one 2n-1 control polygon.
            let joined: Vec<Vec2> = left.iter().chain(&right[1..]).copied().collect();
            out.push(joined[0]);
            for k in 1..n - 1 {
                let j = 2 * k;
                out.push((joined[j - 1] + joined[j] * 2.0 + joined[j + 1]) * 0.25);
            }
        } else {
            pending.push(right);
            pending.push(left);
        }
    }
    out.push(control[control.len() - 1]);
}

fn subdivide(c: &mut [Vec2]) -> (Vec<Vec2>, Vec<Vec2>) {
    let n = c.len();
    let mut left = vec![Vec2::default(); n];
    let mut right = vec![Vec2::default(); n];
    for i in 0..n {
        left[i] = c[0];
        right[n - 1 - i] = c[n - 1 - i];
        for j in 0..n - 1 - i {
            c[j] = (c[j] + c[j + 1]) * 0.5;
        }
    }
    (left, right)
}

fn catmull(p: &[Vec2]) -> Vec<Vec2> {
    let mut out = vec![p[0]];
    for i in 0..p.len() - 1 {
        let v1 = if i > 0 { p[i - 1] } else { p[i] };
        let (v2, v3) = (p[i], p[i + 1]);
        let v4 = p.get(i + 2).copied().unwrap_or(v3 + (v3 - v2));
        for k in 1..=CATMULL_DETAIL {
            let t = k as f32 / CATMULL_DETAIL as f32;
            let (t2, t3) = (t * t, t * t * t);
            let axis = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
                    + (3.0 * b - a - 3.0 * c + d) * t3)
            };
            out.push(Vec2::new(axis(v1.x, v2.x, v3.x, v4.x), axis(v1.y, v2.y, v3.y, v4.y)));
        }
    }
    out
}

/// Part of a circle, between two angles in radians.
pub(crate) struct Arc {
    pub centre: Vec2,
    pub radius: f32,
    pub start: f64,
    pub end: f64,
}

/// Arc through three points, or `None` when they lie on a line.
pub(crate) fn arc(a: Vec2, b: Vec2, c: Vec2) -> Option<Arc> {
    use std::f64::consts::TAU;
    let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if cross == 0.0 {
        return None;
    }
    let sq = |v: Vec2| v.x * v.x + v.y * v.y;
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    let centre = Vec2::new(
        (sq(a) * (b.y - c.y) + sq(b) * (c.y - a.y) + sq(c) * (a.y - b.y)) / d,
        (sq(a) * (c.x - b.x) + sq(b) * (a.x - c.x) + sq(c) * (b.x - a.x)) / d,
    );
    let radius = centre.distance(a);
    let angle = |p: Vec2| f64::from(p.y - centre.y).atan2(f64::from(p.x - centre.x));
    let start = angle(a);
    let (mut mid, mut end) = (angle(b), angle(c));
    while mid < start {
        mid += TAU;
    }
    while end < start {
        end += TAU;
    }
    if mid > end {
        end -= TAU;
    }
    Some(Arc { centre, radius, start, end })
}

fn circle(a: Vec2, b: Vec2, c: Vec2) -> Option<Vec<Vec2>> {
    let Arc { centre, radius, start, end } = arc(a, b, c)?;
    // Stable uses one segment per 8 pixels of arc.
    let arc_length = ((end - start) * f64::from(radius)).abs();
    let segments = (arc_length * 0.125) as usize;
    let mut out = vec![a];
    for i in 1..segments {
        let t = i as f64 / segments as f64;
        let angle = end * t + start * (1.0 - t);
        out.push(centre + Vec2::new(angle.cos() as f32, angle.sin() as f32) * radius);
    }
    out.push(c);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(curve: CurveType, points: &[(i32, i32)], length: f64) -> SliderPath {
        let p: Vec<Point> = points.iter().map(|&(x, y)| Point::new(x, y)).collect();
        let slider = Slider {
            curve,
            points: p[1..].to_vec(),
            slides: 1,
            length,
            edge_sounds: vec![],
            edge_sets: vec![],
        };
        SliderPath::new(p[0], &slider, 14)
    }

    fn close(a: Vec2, x: f32, y: f32) {
        assert!(a.distance(Vec2::new(x, y)) < 0.05, "{a:?} is not ({x}, {y})");
    }

    #[test]
    fn long_paths_are_cut_and_short_ones_extended() {
        let points = [(0, 0), (100, 0), (100, 100)];
        close(path(CurveType::Linear, &points, 150.0).end(), 100.0, 50.0);
        close(path(CurveType::Linear, &points, 60.0).end(), 60.0, 0.0);
        close(path(CurveType::Linear, &points, 250.0).end(), 100.0, 150.0);
        close(path(CurveType::Linear, &points, 100.0).end(), 100.0, 0.0);
    }

    #[test]
    fn red_points_split_beziers() {
        let p = path(CurveType::Bezier, &[(0, 0), (100, 0), (100, 0), (100, 100)], 0.0);
        assert_eq!(p.points.len(), 3);
        assert!((p.natural_length - 200.0).abs() < 1e-3);
        let smooth = path(CurveType::Bezier, &[(0, 0), (100, 0), (100, 100)], 0.0);
        assert!(smooth.natural_length < 180.0);
        close(smooth.end(), 100.0, 100.0);
    }

    #[test]
    fn perfect_curve_is_an_arc() {
        let p = path(CurveType::Perfect, &[(0, 0), (100, 100), (200, 0)], 0.0);
        let polyline_error = 2.0;
        assert!((p.natural_length - std::f64::consts::PI * 100.0).abs() < polyline_error);
        for v in &p.points {
            assert!((v.distance(Vec2::new(100.0, 0.0)) - 100.0).abs() < 0.01);
        }
        // The arc has to pass through the middle point rather than the other way round.
        assert!(p.points.iter().all(|v| v.y > -0.01));
    }

    #[test]
    fn perfect_curve_falls_back() {
        assert_eq!(path(CurveType::Perfect, &[(0, 0), (50, 0), (100, 0)], 0.0).points.len(), 3);
        let four = [(0, 0), (50, 90), (100, 0), (150, 90)];
        assert_eq!(path(CurveType::Perfect, &four, 0.0).points, path(CurveType::Bezier, &four, 0.0).points);
    }

    #[test]
    fn catmull_passes_through_its_points() {
        let p = path(CurveType::Catmull, &[(0, 0), (50, 80), (100, 0)], 0.0);
        assert!(p.points.contains(&Vec2::new(50.0, 80.0)));
        close(p.end(), 100.0, 0.0);
    }

    #[test]
    fn degenerate_sliders_do_not_panic() {
        for curve in [CurveType::Linear, CurveType::Bezier, CurveType::Perfect, CurveType::Catmull] {
            for points in [&[(5, 5)][..], &[(5, 5), (5, 5)], &[(5, 5), (5, 5), (5, 5)]] {
                let p = path(curve, points, 100.0);
                close(p.position_at(50.0), 5.0, 5.0);
                assert!(p.distance_to(Vec2::new(5.0, 5.0)) < 0.01);
            }
        }
    }

    #[test]
    fn position_interpolates() {
        let p = path(CurveType::Linear, &[(0, 0), (100, 0)], 100.0);
        close(p.position_at(-5.0), 0.0, 0.0);
        close(p.position_at(25.0), 25.0, 0.0);
        close(p.position_at(500.0), 100.0, 0.0);
    }
}
