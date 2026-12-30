//! The loudness of a whole file, for drawing it.

use crate::decode::{Decoder, Frame};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// There are between this many parts and twice as many, however long the file is.
const PARTS: usize = 2048;

#[derive(Clone, Debug, PartialEq)]
pub struct Waveform {
    /// The lowest and highest value in each part, which are all equally long.
    pub parts: Vec<(f32, f32)>,
    /// In milliseconds.
    pub length: f64,
}

/// Collects parts without knowing the length before. When there are too many, each two of
/// them become one.
struct Collector {
    parts: Vec<(f32, f32)>,
    /// Frames in each part.
    size: usize,
    current: (f32, f32),
    count: usize,
    total: usize,
}

const NOTHING: (f32, f32) = (f32::INFINITY, f32::NEG_INFINITY);

fn join(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0.min(b.0), a.1.max(b.1))
}

impl Collector {
    fn new() -> Self {
        Self { parts: Vec::with_capacity(2 * PARTS), size: 32, current: NOTHING, count: 0, total: 0 }
    }

    fn add(&mut self, frames: &[Frame]) {
        for [left, right] in frames {
            let middle = (left + right) / 2.0;
            self.current = join(self.current, (middle, middle));
            self.count += 1;
            if self.count == self.size {
                self.parts.push(self.current);
                (self.current, self.count) = (NOTHING, 0);
                if self.parts.len() == 2 * PARTS {
                    self.parts = self.parts.chunks(2).map(|c| join(c[0], c[1])).collect();
                    self.size *= 2;
                }
            }
        }
        self.total += frames.len();
    }

    fn finish(mut self, rate: u32) -> Waveform {
        if self.count > 0 {
            self.parts.push(self.current);
        }
        Waveform { parts: self.parts, length: self.total as f64 / f64::from(rate) * 1000.0 }
    }
}

/// Decodes the whole file, which takes about a second. Stops with an error once `cancelled`
/// is set.
pub fn read(path: &Path, cancelled: &AtomicBool) -> Result<Waveform, String> {
    let mut decoder = Decoder::open(path)?;
    let mut collector = Collector::new();
    while let Some((_, frames)) = decoder.read() {
        if cancelled.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        collector.add(frames);
    }
    if collector.total == 0 {
        return Err("the file has no sound".into());
    }
    Ok(collector.finish(decoder.rate()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_files_get_no_more_parts_than_short_ones() {
        let mut collector = Collector::new();
        // One loud frame in the middle of ten minutes.
        let quiet = vec![[0.1, 0.1]; 48_000];
        for second in 0..600 {
            collector.add(&quiet);
            if second == 299 {
                collector.add(&[[1.0, 0.8]]);
            }
        }
        let wave = collector.finish(48_000);
        assert!((PARTS..=2 * PARTS).contains(&wave.parts.len()), "{}", wave.parts.len());
        assert!((wave.length - 600_000.0).abs() < 1.0);
        let loud: Vec<usize> = (0..wave.parts.len()).filter(|&i| wave.parts[i].1 > 0.5).collect();
        assert_eq!(loud.len(), 1);
        assert!((loud[0] as f32 / wave.parts.len() as f32 - 0.5).abs() < 0.02);
        assert_eq!(wave.parts[0], (0.1, 0.1));
    }
}
