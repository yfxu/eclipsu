//! Checks against real beatmaps. Maps are not redistributable, so they are read
//! from `OSU_CORPUS` (colon-separated folders). Without it these tests do nothing.
//!
//! The figures printed with `--nocapture` show how closely stable is matched.

use osu_core::beatmap::{Beatmap, path::SliderPath, timing};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 0 {
            collect(&path, depth - 1, out);
        } else if path.extension().is_some_and(|e| e == "osu") {
            out.push(path);
        }
    }
}

/// Loaded once and shared by every test.
fn corpus() -> &'static [(PathBuf, Vec<u8>)] {
    static FILES: OnceLock<Vec<(PathBuf, Vec<u8>)>> = OnceLock::new();
    FILES.get_or_init(|| {
        let Ok(dirs) = std::env::var("OSU_CORPUS") else { return vec![] };
        let mut paths = vec![];
        dirs.split(':').for_each(|d| collect(Path::new(d), 2, &mut paths));
        assert!(!paths.is_empty(), "OSU_CORPUS contains no .osu files");
        paths.sort();
        paths.into_iter().filter_map(|p| Some((p.clone(), std::fs::read(p).ok()?))).collect()
    })
}

fn standard_maps() -> impl Iterator<Item = (&'static PathBuf, Beatmap)> {
    corpus().iter().filter_map(|(p, b)| Some((p, Beatmap::parse(b).ok()?))).filter(|(_, m)| m.mode() == 0)
}

#[test]
fn unmodified_maps_are_saved_byte_for_byte() {
    let (mut exact, mut rejected, mut reordered, mut failed) = (0, 0, 0, vec![]);
    for (path, bytes) in corpus() {
        let map = match Beatmap::parse(bytes) {
            Ok(map) => map,
            Err(e) => {
                println!("rejected: {} ({e})", path.display());
                rejected += 1;
                continue;
            }
        };
        let saved = map.serialize();
        if map.unparsed_entries > 0 {
            println!("{} unparsed entries: {}", map.unparsed_entries, path.display());
        }
        if saved.as_bytes() == bytes {
            exact += 1;
            continue;
        }
        // Sorting may move lines, but none may be lost or changed.
        let lines = |s: &[u8]| {
            let mut l: Vec<Vec<u8>> = s.split(|&b| b == b'\n').map(|l| l.trim_ascii_end().to_vec()).collect();
            l.sort();
            l
        };
        if lines(saved.as_bytes()) == lines(bytes) {
            println!("reordered: {}", path.display());
            reordered += 1;
        } else {
            failed.push(path);
        }
    }
    println!("exact {exact}, reordered {reordered}, rejected {rejected}, failed {}", failed.len());
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn slider_lengths_match_stable() {
    let (mut total, mut exact, mut near) = (0, 0, 0);
    let mut beyond = std::collections::BTreeMap::new();
    let mut overshoots = vec![];
    for (_, map) in standard_maps() {
        let sm = map.difficulty().slider_multiplier;
        for o in &map.objects {
            let Some(s) = o.slider() else { continue };
            total += 1;
            let per_beat = timing::pixels_per_beat(&map.timing_points, f64::from(o.time), sm);
            // Every divisor stable offers divides 48, 5, 7 or 9 parts of a beat.
            let error = [48.0, 5.0, 7.0, 9.0]
                .map(|d| {
                    let n = (s.length / per_beat * d).round().max(1.0);
                    (s.length - per_beat * n / d).abs()
                })
                .into_iter()
                .fold(f64::INFINITY, f64::min);
            exact += (error < 1e-9) as u32;
            near += (error < 1e-3) as u32;
            let path = SliderPath::new(o.pos, s, map.version);
            let count: &mut (u32, u32) = beyond.entry(format!("{:?}", s.curve)).or_default();
            count.0 += 1;
            if s.length > path.natural_length + 0.5 {
                count.1 += 1;
                overshoots.push(s.length / path.natural_length.max(1.0));
            }
            if s.length > 0.0 && path.points.len() > 1 {
                assert!((f64::from(path.length()) - s.length).abs() < 0.1, "{}", o.to_line());
            }
        }
    }
    println!("{total} sliders: length on grid to 1e-9: {exact}, to 1e-3: {near}");
    overshoots.sort_by(f64::total_cmp);
    let median = overshoots.get(overshoots.len() / 2);
    println!("longer than curve, as (total, longer) per type: {beyond:?}; median ratio {median:?}");
}

#[test]
fn object_times_match_stable() {
    let (mut total, mut truncated, mut rounded) = (0, 0, 0);
    for (_, map) in standard_maps() {
        for o in &map.objects {
            let matches = |f: fn(f64) -> i32| {
                [16, 12, 9, 7, 5]
                    .iter()
                    .any(|&d| f(timing::snap(&map.timing_points, f64::from(o.time) + 0.5, d)) == o.time)
            };
            total += 1;
            truncated += matches(timing::to_object_time) as u32;
            rounded += matches(|t| t.round() as i32) as u32;
        }
    }
    println!("{total} objects: on grid when truncated: {truncated}, when rounded: {rounded}");
    assert!(truncated >= rounded, "stable's rounding was misidentified");
}

#[test]
fn edits_are_fast_on_the_largest_map() {
    use osu_core::editor::Editor;
    let Some((path, map)) = standard_maps().max_by_key(|(_, m)| m.objects.len()) else { return };
    let count = map.objects.len();
    let start = std::time::Instant::now();
    let mut editor = Editor::new(map, path.clone());
    let load = start.elapsed();
    editor.select_only(editor.map().objects[count / 2].id);
    let start = std::time::Instant::now();
    for i in 0..100 {
        editor.toggle_new_combo();
        editor.nudge_selection_time(if i % 2 == 0 { 1 } else { -1 });
    }
    println!("{count} objects: load {load:?}, edit {:?}", start.elapsed() / 200);
}

/// Only the lines of the changed settings may differ, and undoing restores every byte.
#[test]
fn song_setup_changes_nothing_else() {
    use osu_core::editor::Editor;
    for (path, map) in standard_maps() {
        let before = map.serialize();
        let mut editor = Editor::new(map, path.clone());
        let old = editor.map().setup();
        let mut new = old.clone();
        (new.version, new.cs, new.od) = ("Changed".into(), 3.3, 2.2);
        assert!(editor.apply_setup(&old, &new, false));
        assert_eq!(editor.map().setup(), new, "{}", path.display());
        let after = editor.map().serialize();
        let changed = before.lines().zip(after.lines()).filter(|(a, b)| a != b).count();
        let same_length = before.lines().count() == after.lines().count();
        assert!(same_length && changed <= 3, "{}: {changed} lines", path.display());

        let mut colourful = new.clone();
        colourful.colours = Some(vec![[1, 2, 3]; 8]);
        editor.apply_setup(&new, &colourful, true);
        let read = Beatmap::parse(editor.map().serialize().as_bytes()).unwrap();
        assert_eq!(read.setup(), colourful, "{}", path.display());
        assert_eq!(read.objects.len(), editor.map().objects.len());
        editor.undo();
        editor.undo();
        assert_eq!(editor.map().serialize(), before, "{}", path.display());
    }
}

/// Reversing must not move a slider. Turning everything and turning it back must not
/// change anything that fits in the playfield.
#[test]
fn reversing_and_turning_real_maps() {
    use osu_core::editor::{Editor, Origin, Transform};
    let (mut sliders, mut moved, mut off_beat, mut objects) = (0, 0, 0, 0);
    for (path, map) in standard_maps() {
        let before = map.serialize();
        let mut e = Editor::new(map, path.clone());
        e.select_all();
        let old: std::collections::HashMap<_, _> =
            e.objects().map(|(o, d)| (o.id, (o.clone(), d.clone()))).collect();
        e.reverse_selection();
        for (o, d) in e.objects() {
            let (Some(a), Some(b)) = (&old[&o.id].1.path, &d.path) else { continue };
            sliders += 1;
            let odd = o.slider().is_some_and(|s| s.slides % 2 == 1);
            let off = (0..=8).map(|i| {
                let at = a.length() * i as f32 / 8.0;
                a.position_at(if odd { a.length() - at } else { at }).distance(b.position_at(at))
            });
            moved += usize::from(off.fold(0.0, f32::max) > 3.0);
        }
        e.undo();
        assert_eq!(e.map().serialize(), before, "{}", path.display());
        // Short patterns without timing changes, as people would reverse them.
        let ids: Vec<_> = e.map().objects.iter().map(|o| o.id).collect();
        for pattern in ids.chunks(8).step_by(15) {
            let times = |e: &Editor| {
                pattern
                    .iter()
                    .map(|i| old[i].0.time - e.map().objects[e.map().index_of(*i).unwrap()].time)
                    .collect::<Vec<_>>()
            };
            let (from, to) = (old[&pattern[0]].0.time, old[&pattern[pattern.len() - 1]].1.end_time);
            if e.map().timing_points.iter().any(|p| p.time > f64::from(from) - 5.0 && p.time <= to + 5.0) {
                continue;
            }
            e.clear_selection();
            pattern.iter().for_each(|i| e.toggle_selected(*i));
            e.reverse_selection();
            e.reverse_selection();
            objects += pattern.len();
            off_beat += times(&e).iter().filter(|t| t.abs() > 1).count();
            e.undo();
            e.undo();
        }
        e.select_all();
        e.transform(Transform::Rotate { degrees: 33.0, origin: Origin::Selection });
        e.transform(Transform::Scale { x: 0.5, y: 2.0, origin: Origin::Playfield });
        e.transform(Transform::FlipVertically);
        for _ in 0..3 {
            e.undo();
        }
        assert_eq!(e.map().serialize(), before, "{}", path.display());
    }
    assert!(moved * 500 < sliders.max(1), "{moved} of {sliders} sliders moved");
    println!("reversed: {moved} of {sliders} sliders moved over 3 px");
    println!("reversed twice: {off_beat} of {objects} objects over 1 ms off");
}

/// Mappers mostly use spacings with one digit, so distances should be multiples of a tenth
/// of the distance for a spacing of 1 more often than by chance, if that is right.
#[test]
fn distances_match_distance_snap() {
    use osu_core::beatmap::path::Vec2;
    // Hits, pairs and the hits expected by chance.
    let mut found = [(0, 0, 0.0f64); 7];
    let names = [
        "green lines count: no",
        "green lines count: yes",
        "velocity changes, from the object before",
        "velocity changes, from the new object",
        "velocity changes, base",
        "from slider ends",
        "from slider heads",
    ];
    for (_, map) in standard_maps() {
        let base = map.difficulty().slider_multiplier;
        let editor = osu_core::editor::Editor::new(map, PathBuf::new());
        let points = &editor.map().timing_points;
        let velocity = |time: i32| base / timing::velocity_divisor(points, f64::from(time));
        let differ = |a: f64, b: f64| (a / b - 1.0).abs() > 0.04;
        let all: Vec<_> = editor.objects().collect();
        for pair in all.windows(2) {
            let ((a, da), (b, _)) = (pair[0], pair[1]);
            let elapsed = f64::from(b.time) - da.end_time;
            if a.is_spinner() || b.is_spinner() || elapsed <= 10.0 {
                continue;
            }
            let Some(grid) = timing::grid_at(points, f64::from(b.time)) else { continue };
            let beats = elapsed / grid.beat_length;
            let odd = a.slider().is_some_and(|s| s.slides % 2 == 1);
            let head = Vec2::from(a.pos);
            let end = da.path.as_ref().filter(|_| odd).map_or(head, |p| p.end());
            // All candidates of a group are judged by the same pairs.
            let mut check = |first: usize, candidates: &[(Vec2, f64)]| {
                let measured: Vec<_> = candidates
                    .iter()
                    .map(|(from, v)| (f64::from(from.distance(Vec2::from(b.pos))), 10.0 * v * beats))
                    .collect();
                // Small steps are hit by chance, and large ones are rarely from distance snap.
                if measured.iter().any(|(d, step)| !(6.0..30.0).contains(step) || *d < step * 3.0) {
                    return;
                }
                for (i, (distance, step)) in measured.into_iter().enumerate() {
                    let off = (distance / step - (distance / step).round()).abs() * step;
                    let entry = &mut found[first + i];
                    entry.0 += i32::from(off <= 0.75);
                    entry.1 += 1;
                    entry.2 += 1.5 / step;
                }
            };
            let (before, new) = (velocity(a.time), velocity(b.time));
            if !differ(before, new) && differ(new, base) {
                check(0, &[(end, base), (end, new)]);
            }
            if differ(before, new) && differ(before, base) && differ(new, base) {
                check(2, &[(end, before), (end, new), (end, base)]);
            }
            if odd {
                check(5, &[(end, before), (head, before)]);
            }
        }
    }
    for (name, (hits, pairs, chance)) in names.iter().zip(found) {
        println!("{name}: {hits} of {pairs}, {chance:.0} expected by chance");
    }
}

#[test]
fn storyboards_are_read_and_shown() {
    use osu_core::storyboard::{Storyboard, shared_name};
    let mut seen = std::collections::HashSet::new();
    for (path, map) in standard_maps() {
        let name = path.file_name().and_then(|n| n.to_str()).and_then(shared_name).unwrap();
        let shared = path.with_file_name(name);
        let osb = std::fs::read(&shared).unwrap_or_default();
        let events: Vec<&str> =
            map.section("Events").map_or(vec![], |s| s.lines.iter().map(String::as_str).collect());
        // Difficulties mostly share the file, and reading the largest takes a moment.
        if !seen.insert((shared, events.concat())) {
            continue;
        }
        let started = std::time::Instant::now();
        let board = Storyboard::read(&String::from_utf8_lossy(&osb), events);
        let read = started.elapsed();
        let lines = osb.split(|b| *b == b'\n').filter(|l| l.starts_with(b"Sprite,")).count();
        if board.is_empty() {
            assert!(lines == 0, "{}", path.display());
            continue;
        }
        let end = board.sprites.iter().map(|s| s.end).fold(0.0, f64::max);
        let (mut most, mut slowest) = (0, std::time::Duration::ZERO);
        for i in 0..200 {
            let time = end * f64::from(i) / 200.0;
            let started = std::time::Instant::now();
            let states: Vec<_> = board.sprites.iter().filter_map(|s| s.at(time)).collect();
            slowest = slowest.max(started.elapsed());
            most = most.max(states.len());
            for s in states {
                let numbers = [s.position, s.scale, [s.rotation, s.opacity]].concat();
                assert!(numbers.iter().all(|n| n.is_finite()), "{} at {time}", path.display());
                assert!(s.file < board.files.len());
            }
        }
        assert!(most > 0 || board.sprites.is_empty(), "{} never shows anything", path.display());
        println!(
            "{} sprites, at most {most} at once, {} files, read in {read:?}, slowest frame {slowest:?}: {}",
            board.sprites.len(),
            board.files.len(),
            path.file_name().unwrap().to_string_lossy()
        );
    }
}
