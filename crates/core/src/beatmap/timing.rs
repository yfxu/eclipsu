//! Timing points, slider velocity and beat snapping.

use super::numbers::{float, format, int};

#[derive(Clone, Debug)]
pub struct TimingPoint {
    /// Identifies the point within a session. Unique in a parsed map, and not saved.
    pub id: u32,
    pub time: f64,
    /// Milliseconds per beat, or a negative inverse velocity percentage when inherited.
    pub beat_length: f64,
    pub meter: i32,
    pub sample_set: i32,
    pub sample_index: i32,
    pub volume: i32,
    pub uninherited: bool,
    pub effects: i32,
    raw: Option<Box<str>>,
}

impl TimingPoint {
    pub fn new(time: f64, beat_length: f64, uninherited: bool) -> Self {
        Self {
            id: 0,
            time,
            beat_length,
            meter: 4,
            sample_set: 0,
            sample_index: 0,
            volume: 100,
            uninherited,
            effects: 0,
            raw: None,
        }
    }

    pub fn is_kiai(&self) -> bool {
        self.effects & 1 != 0
    }

    /// Whether taiko and mania hide the bar line at this point.
    pub fn omits_bar_line(&self) -> bool {
        self.effects & 8 != 0
    }

    /// Whether this is a red line that beats can be counted from.
    pub fn is_usable_red(&self) -> bool {
        self.uninherited && self.beat_length.is_finite() && self.beat_length > 0.0
    }

    pub(super) fn parse(line: &str, id: u32) -> Option<Self> {
        let mut point = Self { id, ..Self::parse_fields(line)? };
        if point.canonical() != line {
            point.raw = Some(line.into());
        }
        Some(point)
    }

    fn parse_fields(line: &str) -> Option<Self> {
        let f: Vec<&str> = line.split(',').collect();
        if f.len() < 2 {
            return None;
        }
        let field = |i: usize, default: i32| f.get(i).map_or(Some(default), |s| int(s));
        let beat_length = float(f[1])?;
        Some(Self {
            id: 0,
            time: float(f[0]).filter(|t| t.is_finite())?,
            beat_length,
            meter: field(2, 4)?,
            sample_set: field(3, 0)?,
            sample_index: field(4, 0)?,
            volume: field(5, 100)?,
            uninherited: f.get(6).map_or(Some(beat_length >= 0.0), |s| int(s).map(|v| v == 1))?,
            effects: field(7, 0)?,
            raw: None,
        })
    }

    /// Compares saved data, ignoring the session id and original text.
    pub(crate) fn same_data(&self, o: &Self) -> bool {
        // Compared by bits because beat lengths of NaN exist in real maps.
        self.time.to_bits() == o.time.to_bits()
            && self.beat_length.to_bits() == o.beat_length.to_bits()
            && self.meter == o.meter
            && self.sample_set == o.sample_set
            && self.sample_index == o.sample_index
            && self.volume == o.volume
            && self.uninherited == o.uninherited
            && self.effects == o.effects
    }

    pub fn to_line(&self) -> String {
        if let Some(raw) = &self.raw
            && Self::parse_fields(raw).is_some_and(|p| p.same_data(self))
        {
            return raw.to_string();
        }
        self.canonical()
    }

    fn canonical(&self) -> String {
        format!(
            "{},{},{},{},{},{},{},{}",
            format(self.time),
            format(self.beat_length),
            self.meter,
            self.sample_set,
            self.sample_index,
            self.volume,
            self.uninherited as i32,
            self.effects
        )
    }
}

/// A red line and the beat grid that follows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub offset: f64,
    pub beat_length: f64,
    pub meter: i32,
    /// Where the next red line takes over.
    pub end: f64,
}

/// Finds the beat grid at `time`. Times before the first red line use that line.
pub fn grid_at(points: &[TimingPoint], time: f64) -> Option<Grid> {
    let mut found: Option<Grid> = None;
    for p in points.iter().filter(|p| p.is_usable_red()) {
        if let Some(g) = &mut found
            && p.time > time
        {
            g.end = p.time;
            break;
        }
        // Stable's timing panel cannot go this low; it avoids unbounded tick counts.
        let beat_length = p.beat_length.max(1.0);
        found = Some(Grid { offset: p.time, beat_length, meter: p.meter.max(1), end: f64::INFINITY });
    }
    found
}

/// Slider velocity divisor at `time`: 1 for normal speed, 0.5 for double speed.
///
/// Stable narrows the value to `f32` before dividing. Saved slider lengths such
/// as `121.499996292114` (instead of 121.5) depend on this.
pub fn velocity_divisor(points: &[TimingPoint], time: f64) -> f64 {
    let end = points.partition_point(|p| p.time <= time);
    let Some(last) = end.checked_sub(1).map(|i| &points[i]) else { return 1.0 };
    points[..end]
        .iter()
        .rev()
        .take_while(|p| p.time == last.time)
        .find(|p| !p.uninherited && p.beat_length < 0.0)
        .map_or(1.0, |p| f64::from((-p.beat_length as f32).clamp(10.0, 1000.0)) / 100.0)
}

/// Slider pixels travelled per beat at `time`.
pub fn pixels_per_beat(points: &[TimingPoint], time: f64, slider_multiplier: f64) -> f64 {
    100.0 * slider_multiplier / velocity_divisor(points, time)
}

impl Grid {
    fn tick(&self, n: f64, divisor: u32) -> f64 {
        (self.offset + n * self.beat_length / f64::from(divisor)).min(self.end)
    }

    fn position(&self, time: f64, divisor: u32) -> f64 {
        (time - self.offset) * f64::from(divisor) / self.beat_length
    }
}

/// Snaps to the closest tick.
pub fn snap(points: &[TimingPoint], time: f64, divisor: u32) -> f64 {
    grid_at(points, time).map_or(time, |g| g.tick(g.position(time, divisor).round(), divisor))
}

/// Converts a tick to an object time. Stable truncates to whole milliseconds.
pub fn to_object_time(time: f64) -> i32 {
    // The nudge keeps ticks like 1999.9999999998 from losing a millisecond.
    (time + 1e-6).floor() as i32
}

/// Object times are truncated, so allow for one millisecond when stepping from them.
const STEP_TOLERANCE_MS: f64 = 1.0;

/// Steps `count` ticks forward (positive) or backward from `time`.
pub fn step(points: &[TimingPoint], time: f64, divisor: u32, count: i32) -> f64 {
    let mut t = time;
    for _ in 0..count.unsigned_abs() {
        t = if count > 0 { next_tick(points, t, divisor) } else { previous_tick(points, t, divisor) };
    }
    t
}

fn next_tick(points: &[TimingPoint], time: f64, divisor: u32) -> f64 {
    let Some(g) = grid_at(points, time + STEP_TOLERANCE_MS) else { return time };
    let tolerance = tolerance(&g, divisor);
    g.tick((g.position(time, divisor) + tolerance).floor() + 1.0, divisor)
}

fn previous_tick(points: &[TimingPoint], time: f64, divisor: u32) -> f64 {
    let Some(g) = grid_at(points, time - STEP_TOLERANCE_MS) else { return time };
    let tolerance = tolerance(&g, divisor);
    g.tick((g.position(time, divisor) - tolerance).ceil() - 1.0, divisor)
}

/// The step tolerance in ticks, kept below half a tick for very dense grids.
fn tolerance(g: &Grid, divisor: u32) -> f64 {
    (STEP_TOLERANCE_MS * f64::from(divisor) / g.beat_length).min(0.4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points() -> Vec<TimingPoint> {
        vec![
            TimingPoint::new(1382.0, 60000.0 / 170.0, true),
            TimingPoint::new(2176.0, -111.111111111111, false),
            TimingPoint::new(10000.0, 500.0, true),
        ]
    }

    #[test]
    fn matches_lengths_written_by_stable() {
        // From a stable-saved map: SliderMultiplier 1.8, 3/4 beat sliders.
        let p = points();
        assert_eq!(format(pixels_per_beat(&p, 2176.0, 1.8) * 0.75), "121.499996292114");
        assert_eq!(pixels_per_beat(&p, 1382.0, 1.8), 180.0);
        assert_eq!(pixels_per_beat(&p, 10000.0, 1.8), 180.0);
    }

    #[test]
    fn green_line_wins_over_red_line_at_same_time() {
        let red = TimingPoint::new(0.0, 500.0, true);
        let green = TimingPoint::new(0.0, -50.0, false);
        assert_eq!(velocity_divisor(&[red.clone(), green.clone()], 0.0), 0.5);
        assert_eq!(velocity_divisor(&[green, red], 0.0), 0.5);
    }

    #[test]
    fn object_times_truncate() {
        let p = points();
        assert_eq!(to_object_time(snap(&p, 7730.0, 4)), 7734);
        assert_eq!(to_object_time(1999.9999999998), 2000);
        assert_eq!(to_object_time(-0.5), -1);
    }

    #[test]
    fn stepping_is_stable_from_truncated_times() {
        let p = points();
        let ticks: Vec<i32> = (0..20)
            .scan(1382.0, |t, _| {
                *t = f64::from(to_object_time(step(&p, *t, 4, 1)));
                Some(*t as i32)
            })
            .collect();
        let expected: Vec<i32> =
            (1..=20).map(|n| to_object_time(1382.0 + f64::from(n) * 60000.0 / 170.0 / 4.0)).collect();
        assert_eq!(ticks, expected);
    }

    #[test]
    fn stepping_crosses_red_lines_both_ways() {
        let p = points();
        assert_eq!(step(&p, 9990.0, 1, 1), 10000.0);
        assert_eq!(step(&p, 10000.0, 1, 1), 10500.0);
        let back = step(&p, 10000.0, 1, -1);
        assert!(back < 10000.0 && back > 9600.0, "{back}");
    }

    #[test]
    fn no_timing_points_is_harmless() {
        assert_eq!(snap(&[], 123.4, 4), 123.4);
        assert_eq!(step(&[], 123.4, 4, 3), 123.4);
        assert_eq!(velocity_divisor(&[], 0.0), 1.0);
    }
}
