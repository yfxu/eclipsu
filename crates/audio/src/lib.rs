//! Song playback for the editor.
//!
//! A worker thread decodes the song ([`decode`]) and slows it down if asked to
//! ([`stretch`]) and adds hitsounds ([`mix`]). The audio callback only copies finished chunks ([`playback`]).
//! Nothing runs and no device is open while the song is paused.

#![forbid(unsafe_code)]

pub mod decode;
pub mod mix;
pub mod playback;
pub mod stretch;
pub mod waveform;

pub use mix::{Sample, Sound, Source, Volume};
pub use playback::Player;
