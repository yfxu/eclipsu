//! Prints the lag at which each map's objects best match the onsets in its song.
use osu_audio::decode::Decoder;
use std::path::Path;
fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                while let Some(f) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    run(f);
                }
            });
        }
    });
}
fn run(map: &str) {
    let text = String::from_utf8_lossy(&std::fs::read(map).unwrap()).into_owned();
    let Some(name) = text.lines().find_map(|l| l.strip_prefix("AudioFilename:")) else { return };
    let path = Path::new(map).parent().unwrap().join(name.trim());
    let Ok(mut d) = Decoder::open(&path) else { return };
    let rate = d.rate() as f64;
    // Energy of the high-passed signal in 1 ms bins.
    let (mut env, mut prev) = (vec![0f64; 700_000], 0f32);
    while let Some((s, f)) = d.read() {
        for (i, x) in f.iter().enumerate() {
            let m = x[0] + x[1];
            let h = m - prev;
            prev = m;
            if let Some(e) = env.get_mut(((s + i as i64) as f64 * 1000.0 / rate) as usize) {
                *e += (h * h) as f64;
            }
        }
    }
    let level: Vec<f64> = env.iter().map(|e| (e + 1e-6).ln()).collect();
    let mean = |a: usize, b: usize| level[a..b].iter().sum::<f64>() / (b - a) as f64;
    let onset: Vec<f64> = (0..level.len())
        .map(
            |i| if i < 20 || i + 5 > level.len() { 0.0 } else { (mean(i, i + 4) - mean(i - 16, i)).max(0.0) },
        )
        .collect();
    let times: Vec<i64> = text
        .split("[HitObjects]")
        .nth(1)
        .unwrap_or("")
        .lines()
        .filter_map(|l| l.split(',').nth(2)?.parse().ok())
        .collect();
    let score = |lag: i64| {
        times.iter().filter_map(|t| onset.get(usize::try_from(t + lag).ok()?)).sum::<f64>()
            / times.len().max(1) as f64
    };
    let best = (-70..=70).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap();
    let base = (-70..=70).map(score).sum::<f64>() / 141.0;
    let head = std::fs::read(&path).unwrap();
    let head = &head[..head.len().min(300_000)];
    let has = |t: &[u8]| head.windows(t.len()).any(|w| w == t);
    let kind = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ogg")) {
        "ogg"
    } else if has(b"Info") || has(b"Xing") {
        if has(b"LAME") { "mp3-tag-lame" } else { "mp3-tag-other" }
    } else {
        "mp3-no-tag"
    };
    println!("{kind} lag {best} contrast {:.1}", score(best) / base);
}
