//! Plays a song and tells which part of it is being heard.

use crate::decode::{Decoder, Frame};
use crate::mix::{Mixer, Sound, Volume};
use crate::stretch::Stretcher;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Finished chunks waiting for the audio callback, about 70 ms.
const QUEUE: usize = 3;
/// Frames per audio callback.
const PERIOD: u32 = 512;

struct Chunk {
    /// Which call to `play` this belongs to.
    run: u64,
    /// Position of the first frame, in milliseconds.
    position: f64,
    speed: f64,
    frames: Vec<Frame>,
}

/// The song position heard at some moment.
#[derive(Clone, Copy)]
struct Clock {
    at: Instant,
    position: f64,
    speed: f64,
}

impl Clock {
    fn position_at(&self, now: Instant) -> f64 {
        let passed = match now.checked_duration_since(self.at) {
            Some(d) => d.as_secs_f64(),
            None => -self.at.duration_since(now).as_secs_f64(),
        };
        self.position + passed * 1000.0 * self.speed
    }
}

#[derive(Default)]
struct Shared {
    run: u64,
    /// Where the current run started.
    from: f64,
    /// `None` until the first sound of this run.
    clock: Option<Clock>,
    /// Set once everything was handed to the device: where the song ends.
    end: Option<f64>,
    error: Option<String>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Command {
    Start(Start),
    Sounds(Arc<[Sound]>),
    Volume(Volume),
}

struct Start {
    run: u64,
    position: f64,
    speed: f64,
    offset: f64,
    /// Where to send chunks, if a new device was opened.
    output: Option<SyncSender<Chunk>>,
}

pub struct Player {
    rate: u32,
    length: Option<f64>,
    /// How far the song is ahead of the reported time, in milliseconds. A change
    /// takes effect with the next `play`.
    pub offset: f64,
    commands: Sender<Command>,
    shared: Arc<Mutex<Shared>>,
    /// Open only while playing.
    stream: Option<cpal::Stream>,
}

impl Player {
    pub fn open(path: &Path) -> Result<Self, String> {
        let decoder = Decoder::open(path)?;
        let rate = decoder.rate();
        let length = decoder.length().map(|n| n as f64 * 1000.0 / f64::from(rate));
        let (commands, received) = channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let for_worker = shared.clone();
        // Ends when `commands` is dropped.
        std::thread::Builder::new()
            .name("song decoder".into())
            .spawn(move || decode(Stretcher::new(decoder), rate, &received, &for_worker))
            .map_err(|e| e.to_string())?;
        Ok(Self { rate, length, offset: 0.0, commands, shared, stream: None })
    }

    /// The time at which the song ends, in milliseconds, if the file says so.
    pub fn length(&self) -> Option<f64> {
        self.length.map(|l| l - self.offset)
    }

    pub fn is_playing(&self) -> bool {
        self.stream.is_some()
    }

    /// Plays from a time in milliseconds. While playing, this jumps there.
    pub fn play(&mut self, from: f64, speed: f64) -> Result<(), String> {
        let run = {
            let mut shared = lock(&self.shared);
            *shared = Shared { run: shared.run + 1, from, ..Shared::default() };
            shared.run
        };
        let output = if self.stream.is_none() {
            let (sender, receiver) = sync_channel(QUEUE);
            let feed = Feed { chunks: receiver, current: None, rate: self.rate, shared: self.shared.clone() };
            self.stream = Some(open_device(self.rate, feed)?);
            Some(sender)
        } else {
            None
        };
        self.commands
            .send(Command::Start(Start { run, position: from, speed, offset: self.offset, output }))
            .map_err(|_| "the decoder stopped working".to_string())
    }

    /// Sets the hitsounds, which must be in time order. Works while playing.
    pub fn set_sounds(&mut self, sounds: Vec<Sound>) {
        // Fails only if the worker is gone, which `play` reports.
        let _ = self.commands.send(Command::Sounds(sounds.into()));
    }

    pub fn set_volume(&mut self, volume: Volume) {
        let _ = self.commands.send(Command::Volume(volume));
    }

    pub fn pause(&mut self) {
        // The worker stops when it finds that nobody receives its chunks.
        self.stream = None;
    }

    /// The time being heard now, in milliseconds.
    pub fn position(&self) -> f64 {
        lock(&self.shared).position_at(Instant::now())
    }

    pub fn has_ended(&self) -> bool {
        let shared = lock(&self.shared);
        shared.end.is_some_and(|end| shared.position_at(Instant::now()) >= end)
    }

    /// A problem that stopped the sound, reported once.
    pub fn take_error(&self) -> Option<String> {
        lock(&self.shared).error.take()
    }
}

impl Shared {
    fn position_at(&self, now: Instant) -> f64 {
        // A new run is not heard until the device has played what came before it.
        let position = self.clock.map_or(self.from, |c| c.position_at(now)).max(self.from);
        self.end.map_or(position, |end| position.min(end))
    }
}

fn open_device(rate: u32, feed: Feed) -> Result<cpal::Stream, String> {
    let device = cpal::default_host().default_output_device().ok_or("no audio device found")?;
    let shared = feed.shared.clone();
    let feed = Arc::new(Mutex::new(feed));
    let open = |buffer_size| {
        let (feed, shared) = (feed.clone(), shared.clone());
        // The sound server converts the song's rate to that of the device.
        let config = cpal::StreamConfig { channels: 2, sample_rate: rate, buffer_size };
        device.build_output_stream(
            config,
            move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let time = info.timestamp();
                let delay = time.playback.checked_duration_since(time.callback).unwrap_or_default();
                // Only this callback uses the feed, so it never waits here.
                feed.lock().unwrap_or_else(PoisonError::into_inner).fill(out, Instant::now() + delay);
            },
            move |e| {
                // An underrun is a short dropout and recovers by itself.
                if !matches!(e.kind(), cpal::ErrorKind::Xrun) {
                    lock(&shared).error = Some(e.to_string());
                }
            },
            None,
        )
    };
    let stream = open(cpal::BufferSize::Fixed(PERIOD))
        .or_else(|_| open(cpal::BufferSize::Default))
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// Worker thread: turns commands into chunks, and sleeps when there is nothing to do.
fn decode(mut song: Stretcher, rate: u32, commands: &Receiver<Command>, shared: &Mutex<Shared>) {
    let to_ms = 1000.0 / f64::from(rate);
    let mut mixer = Mixer::default();
    let mut output: Option<SyncSender<Chunk>> = None;
    // The run, speed and offset being played.
    let mut current: Option<(u64, f64, f64)> = None;
    loop {
        let mut start = None;
        let mut waiting = current.is_none();
        loop {
            let command = if waiting {
                commands.recv().map_err(|_| TryRecvError::Disconnected)
            } else {
                commands.try_recv()
            };
            waiting = false;
            match command {
                Ok(Command::Start(new)) => {
                    // Only the latest position matters, for example while scrubbing.
                    output = new.output.clone().or(output);
                    start = Some(new);
                }
                Ok(Command::Sounds(sounds)) => mixer.set_sounds(sounds),
                Ok(Command::Volume(volume)) => mixer.volume = volume,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        if let Some(start) = start {
            let frame = ((start.position + start.offset) / to_ms).round() as i64;
            mixer.start(start.position);
            current = match song.start(frame, start.speed) {
                Ok(()) => Some((start.run, start.speed, start.offset)),
                Err(e) => {
                    lock(shared).error = Some(e);
                    None
                }
            };
        }
        let (Some((run, speed, offset)), Some(sender)) = (current, &output) else { continue };
        let sent = match song.read() {
            Some((frame, mut frames)) => {
                let position = frame * to_ms - offset;
                mixer.mix(&mut frames, position, to_ms * speed, rate);
                sender.send(Chunk { run, position, speed, frames }).is_ok()
            }
            None => {
                let mut shared = lock(shared);
                if shared.run == run {
                    shared.end = Some((song.position() * to_ms - offset).max(shared.from));
                }
                current = None;
                true
            }
        };
        if !sent {
            (current, output) = (None, None);
        }
    }
}

/// The audio callback's side: copies chunks and keeps the clock.
struct Feed {
    chunks: Receiver<Chunk>,
    /// The chunk being copied and the number of frames already used.
    current: Option<(Chunk, usize)>,
    rate: u32,
    shared: Arc<Mutex<Shared>>,
}

impl Feed {
    /// Fills `out`, whose first frame will be heard at `heard`.
    fn fill(&mut self, out: &mut [f32], heard: Instant) {
        out.fill(0.0);
        let run = lock(&self.shared).run;
        let mut first = None;
        let total = out.len() / 2;
        let mut done = 0;
        while done < total {
            if !self.current.as_ref().is_some_and(|(c, used)| c.run == run && *used < c.frames.len()) {
                // Chunks from before a jump are skipped. If the worker is late, the
                // rest stays silent.
                let Ok(chunk) = self.chunks.try_recv() else { break };
                self.current = Some((chunk, 0));
                continue;
            }
            let Some((chunk, used)) = &mut self.current else { break };
            first.get_or_insert_with(|| Clock {
                at: heard + Duration::from_secs_f64(done as f64 / f64::from(self.rate)),
                position: chunk.position + *used as f64 * 1000.0 * chunk.speed / f64::from(self.rate),
                speed: chunk.speed,
            });
            let n = (total - done).min(chunk.frames.len() - *used);
            let from = &chunk.frames[*used..*used + n];
            for (out, frame) in out[done * 2..].as_chunks_mut::<2>().0.iter_mut().zip(from) {
                *out = *frame;
            }
            *used += n;
            done += n;
        }
        if let Some(new) = first {
            let mut shared = lock(&self.shared);
            if shared.run == run {
                shared.clock = Some(match shared.clock {
                    Some(old) => smooth(old, new),
                    None => new,
                });
            }
        }
    }
}

/// Follows the device slowly, because the delay it reports jumps by a few
/// milliseconds and would make objects judder. Real jumps are followed at once.
fn smooth(old: Clock, new: Clock) -> Clock {
    const JUMP: f64 = 40.0;
    let error = new.position - old.position_at(new.at);
    if error.abs() > JUMP { new } else { Clock { position: new.position - error * 0.9, ..new } }
}

#[cfg(test)]
mod tests;
