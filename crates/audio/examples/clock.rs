//! Plays a file and reports how steadily the reported position moves.
use osu_audio::Player;
use std::time::{Duration, Instant};
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let speed: f64 = args.get(2).map_or(1.0, |s| s.parse().unwrap());
    let mut player = Player::open(args[1].as_ref()).unwrap();
    let t = Instant::now();
    player.play(1000.0, speed).unwrap();
    println!("play() took {:?}", t.elapsed());
    while player.position() <= 1000.0 {
        assert!(t.elapsed() < Duration::from_secs(3), "no sound: {:?}", player.take_error());
        std::thread::sleep(Duration::from_micros(200));
    }
    println!("first sound after {:?}", t.elapsed());
    let sample = |player: &Player, seconds: u64| {
        let start = Instant::now();
        let mut points = vec![];
        while start.elapsed() < Duration::from_secs(seconds) {
            points.push((start.elapsed().as_secs_f64() * 1000.0, player.position()));
            std::thread::sleep(Duration::from_micros(16_667));
        }
        let n = points.len() as f64;
        let (mx, my) = points.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
        let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>()
            / points.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>();
        let worst = points.iter().map(|p| (p.1 - my - slope * (p.0 - mx)).abs()).fold(0.0, f64::max);
        let back = points.windows(2).filter(|w| w[1].1 < w[0].1).count();
        println!("speed {slope:.4}, largest deviation {worst:.2} ms, went backwards {back} times");
    };
    sample(&player, 4);
    let t = Instant::now();
    player.play(20_000.0, speed).unwrap();
    while player.position() <= 20_000.0 {
        std::thread::sleep(Duration::from_micros(200));
    }
    println!("jump took {:?}", t.elapsed());
    sample(&player, 2);
    for _ in 0..3 {
        sample(&player, 5);
    }
    println!("error: {:?}", player.take_error());
}
