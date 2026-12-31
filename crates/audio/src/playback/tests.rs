use super::*;
use crate::mix::{Sample, Source};
use std::path::PathBuf;

const RATE: u32 = 8000;
const OFFSET: f64 = 23.0;

/// A WAV file with the given samples, deleted when dropped.
struct Wav(PathBuf);

impl Wav {
    fn new(name: &str, samples: impl Iterator<Item = f32>) -> Self {
        let data: Vec<u8> = samples.flat_map(|s| ((s * 32767.0) as i16).to_le_bytes()).collect();
        let mut file = b"RIFF".to_vec();
        file.extend((36 + data.len() as u32).to_le_bytes());
        file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        file.extend(RATE.to_le_bytes());
        file.extend((RATE * 2).to_le_bytes());
        file.extend(b"\x02\0\x10\0data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        let path = std::env::temp_dir().join(format!("osu-audio-{}-{name}.wav", std::process::id()));
        std::fs::write(&path, file).unwrap();
        Self(path)
    }
}

impl Drop for Wav {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A sawtooth with a period of one second, so each sample shows its position.
fn ramp(seconds: u32) -> impl Iterator<Item = f32> {
    (0..RATE * seconds).map(|i| (i % RATE) as f32 / RATE as f32)
}

/// A player whose device is replaced by calls to `fill`.
struct Fake {
    player: Player,
    feed: Feed,
    output: Option<SyncSender<Chunk>>,
}

impl Fake {
    fn new(wav: &Wav) -> Self {
        let mut player = Player::open(&wav.0).unwrap();
        player.offset = OFFSET;
        let (sender, chunks) = sync_channel(QUEUE);
        let feed = Feed { chunks, current: None, rate: RATE, shared: player.shared.clone() };
        Self { player, feed, output: Some(sender) }
    }

    fn play(&mut self, from: f64, speed: f64) {
        let run = {
            let mut shared = lock(&self.player.shared);
            *shared = Shared { run: shared.run + 1, from, ..Shared::default() };
            shared.run
        };
        let output = self.output.take();
        self.player
            .commands
            .send(Command::Start(Start { run, position: from, speed, offset: OFFSET, output }))
            .unwrap();
        // Give the worker time to replace old chunks, as it would have in between callbacks.
        std::thread::sleep(Duration::from_millis(200));
    }

    fn fill(&mut self, heard: Instant) -> Vec<f32> {
        let mut out = vec![0.0; 400];
        self.feed.fill(&mut out, heard);
        std::thread::sleep(Duration::from_millis(50));
        out.chunks(2).map(|f| f[0]).collect()
    }
}

#[test]
fn plays_from_the_exact_position_including_the_offset() {
    let wav = Wav::new("exact", ramp(3));
    let mut fake = Fake::new(&wav);
    assert_eq!(fake.player.length(), Some(3000.0 - OFFSET));
    fake.play(1100.0, 1.0);
    let now = Instant::now();
    assert_eq!(lock(&fake.player.shared).position_at(now), 1100.0, "waits for the first sound");
    let out = fake.fill(now + Duration::from_millis(50));
    assert!((out[0] - 0.123).abs() < 1e-3, "{}", out[0]);
    let shared = lock(&fake.player.shared);
    assert_eq!(shared.position_at(now), 1100.0);
    assert!((shared.position_at(now + Duration::from_millis(150)) - 1200.0).abs() < 0.01);
}

#[test]
fn jumping_drops_what_was_queued() {
    let wav = Wav::new("jump", ramp(3));
    let mut fake = Fake::new(&wav);
    fake.play(0.0, 1.0);
    fake.fill(Instant::now());
    fake.play(2500.0, 1.0);
    // The first callback may only throw old chunks away.
    let (a, b) = (fake.fill(Instant::now()), fake.fill(Instant::now()));
    let first = a.into_iter().chain(b).find(|s| *s != 0.0).unwrap();
    assert!((first - 0.523).abs() < 1e-3, "{first}");
    assert!(fake.player.position() >= 2500.0);
}

#[test]
fn stops_at_the_end() {
    let wav = Wav::new("end", ramp(1));
    let mut fake = Fake::new(&wav);
    fake.play(900.0, 1.0);
    let now = Instant::now();
    fake.fill(now);
    let shared = lock(&fake.player.shared);
    let end = shared.end.unwrap();
    assert!((end - (1000.0 - OFFSET)).abs() < 0.2, "{end}");
    assert_eq!(shared.position_at(now + Duration::from_secs(9)), end);
}

#[test]
fn the_clock_ignores_jitter_but_follows_jumps() {
    let now = Instant::now();
    let clock = |ms, position| Clock { at: now + Duration::from_millis(ms), position, speed: 0.5 };
    let start = clock(0, 1000.0);
    // 100 ms at half speed is 50 ms, reported 5 ms late.
    assert!((smooth(start, clock(100, 1055.0)).position - 1050.5).abs() < 1e-6);
    assert_eq!(smooth(start, clock(100, 1200.0)).position, 1200.0);
}

#[test]
fn slower_playback_keeps_pitch_and_time() {
    // A 200 Hz tone with a click every half second.
    let tone = (0..RATE * 4).map(|i| {
        let click = if i % (RATE / 2) < 8 { 0.5 } else { 0.0 };
        (i as f32 * 200.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.3 + click
    });
    let wav = Wav::new("stretch", tone);
    for speed in [0.25, 0.5, 0.75, 1.5] {
        let mut song = Stretcher::new(Decoder::open(&wav.0).unwrap());
        song.start(i64::from(RATE), speed).unwrap();
        let (mut out, mut clicks) = (vec![], vec![]);
        while let Some((position, frames)) = song.read() {
            for (i, f) in frames.iter().enumerate() {
                if f[0] > 0.55 {
                    clicks.push(position + i as f64 * speed);
                }
            }
            out.extend(frames.iter().map(|f| f[0]));
        }
        let expected = f64::from(RATE) * 3.0 / speed;
        assert!((out.len() as f64 / expected - 1.0).abs() < 0.02, "{speed}: {} frames", out.len());
        let crossings = out.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f64;
        let pitch = crossings / (out.len() as f64 / f64::from(RATE));
        assert!((pitch - 200.0).abs() < 6.0, "{speed}: {pitch} Hz");
        assert!(clicks.len() >= 4, "{speed}: clicks are kept");
        let errors: Vec<f64> = clicks
            .iter()
            .map(|at| {
                let beats = at / f64::from(RATE / 2);
                (beats - beats.round()) * 500.0
            })
            .collect();
        let bias = errors.iter().sum::<f64>() / errors.len() as f64;
        assert!(bias.abs() < 6.0, "{speed}: clicks are {bias} ms off on average");
        assert!(errors.iter().all(|e| e.abs() < 20.0), "{speed}: {errors:?}");
    }
}

#[test]
fn hitsounds_play_at_their_time_whatever_the_offset() {
    let song = Wav::new("quiet", (0..RATE * 2).map(|_| 0.0));
    let click = Wav::new("click", [0.5, 0.0].into_iter());
    let mut fake = Fake::new(&song);
    let sample = Arc::new(Sample::new(Source::File(click.0.clone())));
    fake.player.set_sounds(vec![Sound { time: 510.0, until: None, volume: 1.0, sample }]);
    fake.player.set_volume(Volume { music: 1.0, effects: 0.5 });
    fake.play(500.0, 1.0);
    let out = fake.fill(Instant::now());
    let at = out.iter().position(|v| *v > 0.2).unwrap();
    assert_eq!(at, 80, "10 ms after the start");
    assert!((out[at] - 0.25).abs() < 1e-3);
}
