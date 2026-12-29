//! Streaming decoder with exact positions.
//!
//! Frame 0 is what osu!stable treats as 0 ms. MP3 encoders put silence before the
//! song, and files made by LAME or Lavc say how much. Stable's audio library skips
//! exactly that amount, and nothing if the file does not say.

use std::fs::File;
use std::io::Cursor;
use std::path::Path;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::StandardTag;
use symphonia::core::units::Timestamp;

/// One stereo sample.
pub type Frame = [f32; 2];

/// Decoded again before a seek target. MP3 frames depend on data in earlier ones.
const PREROLL: i64 = 12 * 1152;

/// Names from the song's file. Empty if it does not have them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    pub artist: String,
    pub title: String,
}

pub struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    rate: u32,
    length: Option<i64>,
    samples: Vec<f32>,
    frames: Vec<Frame>,
    /// Frames before this one are dropped, after a seek.
    from: i64,
}

impl Decoder {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        // The extension is only a hint. Songs with the wrong one exist and still play.
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(extension);
        }
        Self::new(Box::new(file), &hint)
    }

    pub fn from_memory(bytes: Vec<u8>) -> Result<Self, String> {
        Self::new(Box::new(Cursor::new(bytes)), &Hint::new())
    }

    fn new(source: Box<dyn MediaSource>, hint: &Hint) -> Result<Self, String> {
        let stream = MediaSourceStream::new(source, Default::default());
        let format = symphonia::default::get_probe()
            .probe(hint, stream, FormatOptions::default(), Default::default())
            .map_err(|e| e.to_string())?;
        let track = format.default_track(TrackType::Audio).ok_or("the file has no audio")?;
        let codec = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("unknown audio codec")?;
        let rate = codec.sample_rate.filter(|r| *r > 0).ok_or("unknown sample rate")?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(codec, &AudioDecoderOptions::default())
            .map_err(|e| e.to_string())?;
        let length = track.num_frames.and_then(|n| i64::try_from(n).ok());
        let track = track.id;
        Ok(Self { format, decoder, track, rate, length, samples: vec![], frames: vec![], from: 0 })
    }

    pub fn tags(&mut self) -> Tags {
        let mut tags = Tags::default();
        let mut metadata = self.format.metadata();
        while let Some(revision) = metadata.current() {
            let tracks = revision.per_track.iter().flat_map(|t| &t.metadata.tags);
            for tag in revision.media.tags.iter().chain(tracks) {
                let (field, value) = match &tag.std {
                    Some(StandardTag::Artist(name)) => (&mut tags.artist, name),
                    Some(StandardTag::TrackTitle(name)) => (&mut tags.title, name),
                    _ => continue,
                };
                if field.is_empty() {
                    *field = value.trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string();
                }
            }
            if metadata.pop().is_none() {
                break;
            }
        }
        tags
    }

    /// Frames per second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Number of frames, if the file says so. May be an estimate.
    pub fn length(&self) -> Option<i64> {
        self.length
    }

    /// Continues from exactly this frame.
    pub fn seek(&mut self, frame: i64) -> Result<(), String> {
        self.from = frame.max(0);
        let ts = Timestamp::new((self.from - PREROLL).max(0));
        let to = SeekTo::Timestamp { ts, track_id: self.track };
        match self.format.seek(SeekMode::Accurate, to) {
            Ok(_) => {}
            // Past the end: `read` then finds nothing to read.
            Err(Error::SeekError(_)) if ts.get() > 0 => {}
            Err(e) => return Err(e.to_string()),
        }
        self.decoder.reset();
        Ok(())
    }

    /// The next frames and the position of the first one, or `None` at the end.
    pub fn read(&mut self) -> Option<(i64, &[Frame])> {
        loop {
            let packet = self.format.next_packet().ok()??;
            if packet.track_id != self.track {
                continue;
            }
            // Damaged packets are skipped. Positions come from the packets, so the
            // rest of the song stays in time.
            let Ok(buffer) = self.decoder.decode(&packet) else { continue };
            let start = packet.pts.get() + packet.trim_start.get() as i64;
            let channels = buffer.spec().channels().count().max(1);
            buffer.copy_to_vec_interleaved(&mut self.samples);
            let skip = (self.from - start).max(0) as usize;
            self.frames.clear();
            self.frames.extend(
                self.samples.chunks_exact(channels).skip(skip).map(|f| [f[0], *f.get(1).unwrap_or(&f[0])]),
            );
            if !self.frames.is_empty() {
                return Some((start + skip as i64, &self.frames));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_names_in_an_mp3() {
        let frame = |id: &[u8], text: &str| {
            // Encoding 1 is UTF-16 with a byte order mark.
            let text: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let data = [&[1, 0xff, 0xfe], &text[..]].concat();
            [id, &(data.len() as u32).to_be_bytes(), &[0, 0], &data].concat()
        };
        let names = [frame(b"TPE1", "\u{6b4c} feat. A"), frame(b"TIT2", "Some Song")].concat();
        let size = [0, 0, (names.len() >> 7) as u8, (names.len() & 127) as u8];
        // Silence: 128 kbit/s, 44.1 kHz, stereo.
        let mut silence = vec![0; 417];
        silence[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0]);
        let file = [b"ID3\x03\0\0", &size[..], &names, &silence.repeat(20)].concat();
        let mut decoder = Decoder::from_memory(file).unwrap();
        let expected = Tags { artist: "\u{6b4c} feat. A".into(), title: "Some Song".into() };
        assert_eq!(decoder.tags(), expected);
        assert!(decoder.read().is_some());
    }
}
