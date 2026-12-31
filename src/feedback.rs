//! Lets the user hear a value that was changed with a key or the wheel, without looking away, and
//! a hitsound that was added.

use osu_audio::{Clicker, Sample};
use std::sync::Arc;

/// What has a sound of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heard {
    BeatSnap,
    GridSize,
    Spacing,
    /// Grid snap, distance snap and locked notes.
    Toggle,
}

impl Heard {
    /// The pitch in Hz. `place` is where the value is between its lowest, 0, and highest, 1.
    fn pitch(self, place: f32) -> f32 {
        let lowest = match self {
            Self::BeatSnap => 880.0,
            Self::GridSize => 660.0,
            Self::Spacing => 520.0,
            Self::Toggle => 740.0,
        };
        lowest * 2.0_f32.powf(place.clamp(0.0, 1.0))
    }
}

#[derive(Default)]
pub struct Feedback {
    /// `None` in tests, and if it cannot be made.
    clicker: Option<Clicker>,
    /// What was played, with its place and volume.
    #[cfg(test)]
    pub played: Vec<(Heard, f32, f32)>,
    /// The volumes of the samples that were played.
    #[cfg(test)]
    pub samples: Vec<f32>,
}

impl Feedback {
    pub fn start(&mut self) {
        self.clicker = Clicker::new().ok();
    }

    /// Volume is from 0 to 1.
    pub fn play(&mut self, what: Heard, place: f32, volume: f32) {
        #[cfg(test)]
        self.played.push((what, place, volume));
        if let Some(clicker) = &self.clicker {
            clicker.play(what.pitch(place), volume);
        }
    }

    pub fn play_sample(&mut self, sample: Arc<Sample>, volume: f32) {
        #[cfg(test)]
        self.samples.push(volume);
        if let Some(clicker) = &self.clicker {
            clicker.play_sample(sample, volume);
        }
    }
}
