//! Changes the speed of a song without changing its pitch.
//!
//! Short overlapping pieces are taken from the song at the requested speed. Each one
//! may shift slightly to where it best continues the previous piece (WSOLA).

use crate::decode::{Decoder, Frame};

/// Frames per chunk at normal speed.
const CHUNK: usize = 1024;

/// Decoded audio around the current position.
struct Source {
    decoder: Decoder,
    buffer: Vec<Frame>,
    /// Position of the first frame in `buffer`.
    start: i64,
    ended: bool,
}

impl Source {
    fn seek(&mut self, frame: i64) -> Result<(), String> {
        self.decoder.seek(frame)?;
        self.buffer.clear();
        self.start = frame;
        self.ended = false;
        Ok(())
    }

    /// Decodes until frames before `to` are available, or the song ends.
    fn fill(&mut self, to: i64) {
        while !self.ended && self.end() < to {
            let end = self.end();
            match self.decoder.read() {
                Some((at, frames)) => {
                    // Damaged parts leave a gap. Keep it, so the rest stays in time.
                    let gap = (at - end).clamp(0, 1 << 20) as usize;
                    self.buffer.resize(self.buffer.len() + gap, [0.0; 2]);
                    self.buffer.extend_from_slice(frames);
                }
                None => self.ended = true,
            }
        }
    }

    fn end(&self) -> i64 {
        self.start + self.buffer.len() as i64
    }

    fn at(&self, frame: i64) -> Frame {
        usize::try_from(frame - self.start).ok().and_then(|i| self.buffer.get(i)).copied().unwrap_or_default()
    }

    fn discard(&mut self, before: i64) {
        let n = usize::try_from(before - self.start).unwrap_or(0).min(self.buffer.len());
        self.buffer.drain(..n);
        self.start += n as i64;
    }
}

pub struct Stretcher {
    source: Source,
    speed: f64,
    /// Where the next chunk starts, in frames of the song.
    position: f64,
    /// Where the previous piece would continue.
    natural: i64,
    /// The faded out second half of the previous piece.
    tail: Vec<Frame>,
}

impl Stretcher {
    pub fn new(decoder: Decoder) -> Self {
        let source = Source { decoder, buffer: vec![], start: 0, ended: false };
        Self { source, speed: 1.0, position: 0.0, natural: 0, tail: vec![] }
    }

    /// Continues from a frame of the song at the given speed.
    pub fn start(&mut self, frame: i64, speed: f64) -> Result<(), String> {
        let frame = frame.max(0);
        // Slowed down pieces start a little earlier, see `piece`.
        let before = if speed == 1.0 { 0 } else { i64::from(self.source.decoder.rate()) / 10 };
        self.source.seek((frame - before).max(0))?;
        self.speed = speed;
        self.position = frame as f64;
        self.natural = frame;
        self.tail.clear();
        Ok(())
    }

    /// Where the next chunk starts, in frames of the song.
    pub fn position(&self) -> f64 {
        self.position
    }

    /// The next chunk and the position in the song where it starts, or `None` at the end.
    pub fn read(&mut self) -> Option<(f64, Vec<Frame>)> {
        let position = self.position;
        let chunk = if self.speed == 1.0 { self.copy() } else { self.piece() };
        (!chunk.is_empty()).then_some((position, chunk))
    }

    fn copy(&mut self) -> Vec<Frame> {
        let from = self.position as i64;
        self.source.discard(from);
        self.source.fill(from + CHUNK as i64);
        let chunk = self.source.buffer[..self.source.buffer.len().min(CHUNK)].to_vec();
        self.position += chunk.len() as f64;
        chunk
    }

    fn piece(&mut self) -> Vec<Frame> {
        let rate = i64::from(self.source.decoder.rate());
        // Pieces of 30 ms that overlap by half. They may shift by 8 ms, which is
        // enough to line up tones down to about 60 Hz.
        let (hop, reach) = (rate * 15 / 1000, rate * 8 / 1000);
        if self.position >= self.source.end() as f64 && self.source.ended {
            return vec![];
        }
        // Inside a piece the song runs at normal speed. Aligning the middle of the
        // piece keeps sounds from being early or late on average.
        let target = (self.position - hop as f64 * (1.0 - self.speed)) as i64;
        self.source.discard(target.min(self.natural) - reach);
        self.source.fill(target.max(self.natural) + reach + 2 * hop);
        if self.position >= self.source.end() as f64 {
            return vec![];
        }
        let fade_in = |i: i64| {
            let angle = (i as f32 + 0.5) / hop as f32 * std::f32::consts::FRAC_PI_2;
            angle.sin().powi(2)
        };
        let scaled = |f: Frame, k: f32| [f[0] * k, f[1] * k];
        let start = if self.tail.is_empty() {
            self.tail = (0..hop).map(|i| scaled(self.source.at(target + i), 1.0 - fade_in(i))).collect();
            target
        } else {
            self.best_start(target, hop, reach)
        };
        let chunk = (0..hop)
            .zip(&self.tail)
            .map(|(i, tail)| {
                let new = scaled(self.source.at(start + i), fade_in(i));
                [tail[0] + new[0], tail[1] + new[1]]
            })
            .collect();
        self.tail = (0..hop).map(|i| scaled(self.source.at(start + hop + i), 1.0 - fade_in(i))).collect();
        self.natural = start + hop;
        self.position += hop as f64 * self.speed;
        chunk
    }

    /// The start near `target` that sounds most like what would have come next.
    fn best_start(&self, target: i64, hop: i64, reach: i64) -> i64 {
        let mono = |from: i64, n: i64| -> Vec<f32> {
            (from..from + n).map(|i| self.source.at(i)).map(|f| f[0] + f[1]).collect()
        };
        let wanted = mono(self.natural, hop);
        let around = mono(target - reach, hop + 2 * reach);
        let score = |shift: i64| {
            let piece = &around[shift as usize..];
            let (mut product, mut energy) = (0.0f32, 1e-9f32);
            for (a, b) in wanted.iter().zip(piece).step_by(4) {
                product += a * b;
                energy += b * b;
            }
            product / energy.sqrt()
        };
        let best = |shifts: &mut dyn Iterator<Item = i64>| {
            shifts.map(|s| (s, score(s))).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(reach, |(s, _)| s)
        };
        let coarse = best(&mut (0..=2 * reach).step_by(4));
        let fine = best(&mut ((coarse - 3).max(0)..=(coarse + 3).min(2 * reach)));
        target - reach + fine
    }
}
