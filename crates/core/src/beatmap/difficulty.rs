//! `[Difficulty]` values and the quantities stable derives from them.

use super::Beatmap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Difficulty {
    pub hp: f64,
    pub cs: f64,
    pub od: f64,
    pub ar: f64,
    pub slider_multiplier: f64,
    pub tick_rate: f64,
}

impl Difficulty {
    pub(super) fn read(map: &Beatmap) -> Self {
        let get = |key, default| map.get_f64("Difficulty", key).unwrap_or(default);
        let od = get("OverallDifficulty", 5.0);
        Self {
            hp: get("HPDrainRate", 5.0),
            cs: get("CircleSize", 5.0),
            od,
            // Old formats have no AR; stable uses OD instead.
            ar: get("ApproachRate", od),
            slider_multiplier: get("SliderMultiplier", 1.4),
            tick_rate: get("SliderTickRate", 1.0),
        }
    }

    pub fn scale(&self) -> f32 {
        (1.0 - 0.7 * (self.cs as f32 - 5.0) / 5.0) / 2.0
    }

    /// Radius of the area where a circle can be hit, in osu! pixels.
    pub fn radius(&self) -> f32 {
        64.0 * self.scale()
    }

    /// Radius up to the edge of a circle or slider body that can be seen. Stable's images are
    /// 128 pixels wide, but the circles in them only 118, and slider bodies match that.
    pub fn visible_radius(&self) -> f32 {
        self.radius() * 118.0 / 128.0
    }

    /// How long before its hit time an object appears, in milliseconds.
    pub fn preempt(&self) -> f64 {
        if self.ar <= 5.0 { 1800.0 - 120.0 * self.ar } else { 1950.0 - 150.0 * self.ar }
    }
}
