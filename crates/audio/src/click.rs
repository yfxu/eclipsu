//! Short clicks and samples that answer a change of a value, also while no song plays.

use crate::mix::Sample;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long the device stays open for more clicks. Opening it takes a moment, and an open one
/// needs power.
const OPEN: Duration = Duration::from_secs(3);
/// In seconds.
const LENGTH: f32 = 0.05;
/// A fast wheel can start more than can be told apart.
const MAX_VOICES: usize = 8;

#[derive(Clone)]
enum Sound {
    /// A click with this pitch in Hz.
    Click(f32),
    Sample(Arc<Sample>),
}

struct Voice {
    sound: Sound,
    volume: f32,
    /// In frames.
    age: u32,
}

impl Voice {
    /// The next value, or `None` at the end.
    fn next(&mut self, rate: f32) -> Option<[f32; 2]> {
        let pitch = match &self.sound {
            Sound::Click(pitch) => *pitch,
            Sound::Sample(sample) => {
                let (own_rate, frames) = sample.frames();
                let at = f64::from(self.age) * f64::from(*own_rate) / f64::from(rate);
                self.age += 1;
                let (index, part) = (at as usize, at.fract() as f32);
                let now = frames.get(index)?;
                let next = frames.get(index + 1).unwrap_or(now);
                return Some([0, 1].map(|c| (now[c] + (next[c] - now[c]) * part) * self.volume));
            }
        };
        let at = self.age as f32 / rate;
        self.age += 1;
        if at >= LENGTH {
            return None;
        }
        // Starts within a millisecond and rings out, like something small and wooden.
        let shape = (at * 1000.0).min(1.0) * (-at * 110.0).exp() * (1.0 - at / LENGTH);
        let turn = at * pitch * std::f32::consts::TAU;
        Some([(turn.sin() + 0.3 * (turn * 2.7).sin()) * shape * self.volume * 0.5; 2])
    }

    fn length(&self) -> Duration {
        Duration::from_secs_f64(match &self.sound {
            Sound::Click(_) => f64::from(LENGTH),
            Sound::Sample(sample) => sample.seconds(),
        })
    }
}

type Voices = Arc<Mutex<Vec<Voice>>>;

fn fill(out: &mut [f32], voices: &mut Vec<Voice>, rate: f32) {
    for frame in out.chunks_mut(2) {
        let mut sum = [0.0; 2];
        let mut add = |[left, right]: [f32; 2]| sum = [sum[0] + left, sum[1] + right];
        voices.retain_mut(|v| v.next(rate).map(&mut add).is_some());
        for (out, value) in frame.iter_mut().zip(sum) {
            *out = value.clamp(-1.0, 1.0);
        }
    }
}

/// Plays clicks from a thread of its own, so that opening the device never stops the window.
pub struct Clicker(Sender<Voice>);

impl Clicker {
    /// Opens no device yet.
    pub fn new() -> std::io::Result<Self> {
        let (sender, clicks) = channel();
        // Ends when the sender is dropped.
        std::thread::Builder::new().name("clicks".into()).spawn(move || work(&clicks))?;
        Ok(Self(sender))
    }

    /// Plays a click with a pitch in Hz and a volume from 0 to 1.
    pub fn play(&self, pitch: f32, volume: f32) {
        if volume > 0.0 {
            let _ = self.0.send(Voice { sound: Sound::Click(pitch), volume, age: 0 });
        }
    }

    /// Plays a sample once.
    pub fn play_sample(&self, sample: Arc<Sample>, volume: f32) {
        if volume > 0.0 {
            let _ = self.0.send(Voice { sound: Sound::Sample(sample), volume, age: 0 });
        }
    }
}

fn work(clicks: &Receiver<Voice>) {
    let mut has_failed = false;
    while let Ok(first) = clicks.recv() {
        let voices = Voices::default();
        let stream = open(&voices);
        if let Err(e) = &stream
            && !std::mem::replace(&mut has_failed, true)
        {
            // Not worth a message in the window: changing a value works without it.
            eprintln!("Clicks cannot be played: {e}");
        }
        let mut next = Ok(first);
        let mut closes = Instant::now();
        loop {
            match next {
                Ok(voice) => {
                    // Decodes a sample here, where it holds up nothing.
                    closes = closes.max(Instant::now() + voice.length().max(OPEN));
                    let mut voices = voices.lock().unwrap_or_else(PoisonError::into_inner);
                    if voices.len() == MAX_VOICES {
                        voices.remove(0);
                    }
                    voices.push(voice);
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if stream.is_err() {
                break;
            }
            next = clicks.recv_timeout(closes.saturating_duration_since(Instant::now()));
        }
    }
}

fn open(voices: &Voices) -> Result<cpal::Stream, String> {
    let device = cpal::default_host().default_output_device().ok_or("no audio device found")?;
    // That of the device, so that a song that plays is not disturbed.
    let rate = device.default_output_config().map_err(|e| e.to_string())?.sample_rate();
    let start = |buffer_size| {
        let voices = voices.clone();
        device.build_output_stream(
            cpal::StreamConfig { channels: 2, sample_rate: rate, buffer_size },
            move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                fill(out, &mut voices.lock().unwrap_or_else(PoisonError::into_inner), rate as f32);
            },
            // The next click opens the device again.
            |_| {},
            None,
        )
    };
    let stream = start(cpal::BufferSize::Fixed(256)).or_else(|_| start(cpal::BufferSize::Default));
    let stream = stream.map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_is_short_and_follows_the_volume() {
        let peak = |volume: f32| {
            let mut voices = vec![Voice { sound: Sound::Click(800.0), volume, age: 0 }];
            let mut out = vec![0.0; 2 * 4800];
            fill(&mut out, &mut voices, 48000.0);
            assert!(voices.is_empty(), "it has ended after 100 ms");
            assert!(out[2 * 2400..].iter().all(|v| *v == 0.0));
            assert_eq!(out[0], 0.0, "it does not start with a jump");
            out.iter().fold(0.0_f32, |a, v| a.max(v.abs()))
        };
        assert!(peak(1.0) > 0.2 && peak(1.0) < 0.7);
        assert!((peak(0.5) - peak(1.0) / 2.0).abs() < 1e-6);
    }

    #[test]
    fn a_sample_plays_once_at_its_own_speed() {
        // 100 frames at half the rate of the device, on the left only.
        let folder = std::env::temp_dir().join(format!("osu-click-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut wav = b"RIFF\xb4\x01\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
        wav.extend(24_000_u32.to_le_bytes());
        wav.extend(96_000_u32.to_le_bytes());
        wav.extend(b"\x04\0\x10\0data\x90\x01\0\0");
        (0..100).for_each(|_| wav.extend([0x00, 0x40, 0, 0]));
        std::fs::write(folder.join("a.wav"), wav).unwrap();
        let sample = Arc::new(Sample::new(crate::mix::Source::File(folder.join("a.wav"))));
        let voice = Voice { sound: Sound::Sample(sample), volume: 0.5, age: 0 };
        assert!((voice.length().as_secs_f64() - 100.0 / 24_000.0).abs() < 1e-6);
        let (mut voices, mut out) = (vec![voice], vec![0.0; 2 * 300]);
        fill(&mut out, &mut voices, 48_000.0);
        assert!(voices.is_empty());
        assert!(out[..2 * 200].chunks(2).all(|f| (f[0] - 0.25).abs() < 1e-3 && f[1] == 0.0), "{out:?}");
        assert!(out[2 * 200..].iter().all(|v| *v == 0.0));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
