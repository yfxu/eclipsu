//! Mixes hitsounds into the song.

use crate::decode::{Decoder, Frame};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// Sounds this much before the start of playback are still played. Objects are cut to
/// whole milliseconds, so the editor is often a little past the object it stands on.
const EARLY: f64 = 2.0;
/// How far ahead samples are decoded, in milliseconds.
const PREPARE: f64 = 3000.0;
/// Longer samples are cut, in seconds.
const MAX_SAMPLE: usize = 60;
/// Fade at the end of a repeating sound, to avoid a click.
const FADE: f64 = 5.0;
const MAX_VOICES: usize = 256;

pub enum Source {
    File(PathBuf),
    /// Bytes inside a game file: a type (1 byte), a length (4 bytes) and the sound.
    Resource {
        file: PathBuf,
        start: u64,
    },
}

/// A short sound, decoded when it is first needed.
pub struct Sample {
    source: Source,
    decoded: OnceLock<(u32, Vec<Frame>)>,
}

impl Sample {
    pub fn new(source: Source) -> Self {
        Self { source, decoded: OnceLock::new() }
    }

    /// The sample rate and frames. Mappers use empty files to silence a sound, so
    /// files that cannot be decoded are silent.
    pub(crate) fn frames(&self) -> &(u32, Vec<Frame>) {
        self.decoded.get_or_init(|| {
            let decoder = match &self.source {
                Source::File(path) => Decoder::open(path),
                Source::Resource { file, start } => {
                    read_resource(file, *start).map_err(|e| e.to_string()).and_then(Decoder::from_memory)
                }
            };
            let Ok(mut decoder) = decoder else { return (1, vec![]) };
            let rate = decoder.rate();
            let limit = rate as usize * MAX_SAMPLE;
            let mut frames = vec![];
            while let Some((_, new)) = decoder.read().filter(|_| frames.len() < limit) {
                frames.extend_from_slice(new);
            }
            frames.shrink_to_fit();
            (rate, frames)
        })
    }

    pub fn seconds(&self) -> f64 {
        let (rate, frames) = self.frames();
        frames.len() as f64 / f64::from(*rate)
    }
}

fn read_resource(file: &Path, start: u64) -> io::Result<Vec<u8>> {
    const BYTES: u8 = 0x20;
    let mut file = File::open(file)?;
    file.seek(SeekFrom::Start(start))?;
    let mut header = [0; 5];
    file.read_exact(&mut header)?;
    let [kind, length @ ..] = header;
    let length = u64::from(u32::from_le_bytes(length));
    if kind != BYTES || start + length > file.metadata()?.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![];
    file.take(length).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub struct Sound {
    /// In milliseconds of the editor's time.
    pub time: f64,
    /// Repeats until this time.
    pub until: Option<f64>,
    /// From 0 to 1.
    pub volume: f32,
    pub sample: Arc<Sample>,
}

/// Volumes from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    pub music: f32,
    pub effects: f32,
}

impl Default for Volume {
    fn default() -> Self {
        Self { music: 1.0, effects: 1.0 }
    }
}

struct Voice {
    sample: Arc<Sample>,
    /// Position in the sample, in its own frames.
    cursor: f64,
    /// Frames of the next chunk before it starts.
    delay: usize,
    volume: f32,
    until: Option<f64>,
}

pub struct Mixer {
    /// In time order.
    sounds: Arc<[Sound]>,
    /// The first sound that has not started.
    next: usize,
    voices: Vec<Voice>,
    /// Everything before this time is mixed.
    reached: f64,
    pub volume: Volume,
}

impl Default for Mixer {
    fn default() -> Self {
        let sounds = Arc::from(vec![]);
        Self { sounds, next: 0, voices: vec![], reached: 0.0, volume: Volume::default() }
    }
}

impl Mixer {
    /// Continues from another time. Sounds still ringing are cut.
    pub fn start(&mut self, time: f64) {
        self.voices.clear();
        self.reached = time;
        self.next = self.sounds.partition_point(|s| s.time < time - EARLY);
        self.resume_loops();
    }

    /// Replaces the sounds after an edit. Those already playing continue.
    pub fn set_sounds(&mut self, sounds: Arc<[Sound]>) {
        self.sounds = sounds;
        self.next = self.sounds.partition_point(|s| s.time < self.reached);
        self.voices.retain(|v| v.until.is_none());
        self.resume_loops();
    }

    /// Starts the repeating sounds that are in progress.
    fn resume_loops(&mut self) {
        let reached = self.reached;
        let active = self.sounds[..self.next].iter().filter(|s| s.until.is_some_and(|t| t > reached));
        self.voices.extend(active.map(|s| Voice {
            sample: s.sample.clone(),
            cursor: 0.0,
            delay: 0,
            volume: s.volume,
            until: s.until,
        }));
    }

    /// Adds sounds to a piece of the song that starts at `time`. Each frame advances
    /// the time by `step` milliseconds.
    pub fn mix(&mut self, frames: &mut [Frame], time: f64, step: f64, rate: u32) {
        for f in frames.iter_mut() {
            *f = f.map(|v| v * self.volume.music);
        }
        let end = time + frames.len() as f64 * step;
        while let Some(s) = self.sounds.get(self.next).filter(|s| s.time < end) {
            self.voices.push(Voice {
                sample: s.sample.clone(),
                cursor: 0.0,
                delay: ((s.time - time) / step).max(0.0) as usize,
                volume: s.volume,
                until: s.until,
            });
            self.next += 1;
        }
        self.reached = end;
        let excess = self.voices.len().saturating_sub(MAX_VOICES);
        self.voices.drain(..excess);

        let effects = self.volume.effects;
        self.voices.retain_mut(|v| v.mix(frames, time, step, rate, effects));
        for f in frames.iter_mut() {
            *f = f.map(|v| v.clamp(-1.0, 1.0));
        }
        self.prepare(end + PREPARE);
    }

    /// Decodes one sample that is needed soon, so that no chunk has to wait for many.
    fn prepare(&self, until: f64) {
        let soon = self.sounds[self.next..].iter().take_while(|s| s.time < until);
        if let Some(s) = soon.into_iter().find(|s| s.sample.decoded.get().is_none()) {
            s.sample.frames();
        }
    }
}

impl Voice {
    /// Returns whether there is more to play.
    fn mix(&mut self, out: &mut [Frame], time: f64, step: f64, rate: u32, effects: f32) -> bool {
        let (sample_rate, frames) = self.sample.frames();
        if frames.is_empty() {
            return false;
        }
        let advance = f64::from(*sample_rate) / f64::from(rate);
        let length = frames.len() as f64;
        let volume = self.volume * effects;
        let delay = std::mem::take(&mut self.delay);
        for (i, out) in out.iter_mut().enumerate().skip(delay) {
            if self.cursor >= length {
                if self.until.is_none() {
                    return false;
                }
                self.cursor %= length;
            }
            let mut volume = volume;
            if let Some(until) = self.until {
                // In real time, so slow playback does not stretch the fade.
                let left = (until - time - i as f64 * step) / (step * f64::from(rate) / 1000.0);
                if left <= 0.0 {
                    return false;
                }
                volume *= (left / FADE).min(1.0) as f32;
            }
            let index = self.cursor as usize;
            let part = (self.cursor - index as f64) as f32;
            let following = match frames.get(index + 1) {
                Some(f) => *f,
                None if self.until.is_some() => frames[0],
                None => [0.0; 2],
            };
            for channel in 0..2 {
                let (a, b) = (frames[index][channel], following[channel]);
                out[channel] += (a + (b - a) * part) * volume;
            }
            self.cursor += advance;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sample at 1000 frames per second, so frames are milliseconds.
    fn sample(frames: &[f32]) -> Arc<Sample> {
        let decoded = OnceLock::from((1000, frames.iter().map(|&v| [v, v]).collect()));
        Arc::new(Sample { source: Source::File(PathBuf::new()), decoded })
    }

    fn sound(time: f64, until: Option<f64>, frames: &[f32]) -> Sound {
        Sound { time, until, volume: 0.5, sample: sample(frames) }
    }

    fn mixer(sounds: Vec<Sound>) -> Mixer {
        let mut mixer = Mixer { volume: Volume { music: 0.5, effects: 1.0 }, ..Mixer::default() };
        mixer.set_sounds(sounds.into());
        mixer
    }

    /// Mixes `n` frames of a constant 0.2 song and returns the left channel.
    fn run(mixer: &mut Mixer, time: f64, n: usize, speed: f64) -> Vec<f32> {
        let mut frames = vec![[0.2, 0.2]; n];
        mixer.mix(&mut frames, time, speed, 1000);
        frames.iter().map(|f| (f[0] * 1000.0).round() / 1000.0).collect()
    }

    #[test]
    fn sounds_start_on_their_frame_and_continue_in_the_next_chunk() {
        let mut m = mixer(vec![sound(102.0, None, &[1.0, 0.8, 0.6])]);
        m.start(100.0);
        assert_eq!(run(&mut m, 100.0, 4, 1.0), [0.1, 0.1, 0.6, 0.5]);
        assert_eq!(run(&mut m, 104.0, 3, 1.0), [0.4, 0.1, 0.1]);
    }

    #[test]
    fn slow_playback_delays_sounds_but_keeps_their_pitch() {
        let mut m = mixer(vec![sound(102.0, None, &[1.0, 0.8])]);
        m.start(100.0);
        assert_eq!(run(&mut m, 100.0, 7, 0.5), [0.1, 0.1, 0.1, 0.1, 0.6, 0.5, 0.1]);
    }

    #[test]
    fn starting_just_after_an_object_still_plays_it() {
        let mut m = mixer(vec![sound(90.0, None, &[1.0]), sound(100.0, None, &[1.0])]);
        m.start(100.9);
        assert_eq!(run(&mut m, 100.9, 2, 1.0), [0.6, 0.1]);
    }

    #[test]
    fn body_sounds_repeat_until_their_end() {
        let mut m = mixer(vec![sound(0.0, Some(150.0), &[1.0, 1.0, 1.0])]);
        // Started in the middle, as after a jump.
        m.start(100.0);
        let out = run(&mut m, 100.0, 60, 1.0);
        assert!(out[..45].iter().all(|v| *v == 0.6), "{out:?}");
        assert!(out[45..50].is_sorted_by(|a, b| a >= b) && out[49] < 0.25, "{out:?}");
        assert!(out[50..].iter().all(|v| *v == 0.1));
        assert!(m.voices.is_empty());
    }

    #[test]
    fn edits_do_not_play_sounds_twice() {
        let list = || vec![sound(100.0, None, &[1.0; 20]), sound(105.0, None, &[1.0])];
        let mut m = mixer(list());
        m.start(100.0);
        run(&mut m, 100.0, 5, 1.0);
        m.set_sounds(list().into());
        assert_eq!(m.voices.len(), 1);
        assert_eq!(run(&mut m, 105.0, 2, 1.0), [1.0, 0.6], "both, and limited to 1");
    }

    #[test]
    fn unreadable_samples_are_silent() {
        let mut m = Mixer::default();
        let sample = Arc::new(Sample::new(Source::File(PathBuf::from("/nonexistent"))));
        m.set_sounds(vec![Sound { time: 0.0, until: Some(50.0), volume: 1.0, sample }].into());
        m.start(0.0);
        assert_eq!(run(&mut m, 0.0, 2, 1.0), [0.2, 0.2]);
    }
}
