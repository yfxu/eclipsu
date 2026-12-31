use super::*;
use crate::beatmap::{CurveType, Kind};

const MAP: &str = "osu file format v14\n\n[General]\nMode: 0\nStackLeniency: 0.7\n\n[Editor]\nBeatDivisor: 4\n\
GridSize: 16\n\n[Difficulty]\nCircleSize:4\nApproachRate:9\nSliderMultiplier:1.8\n\n[TimingPoints]\n\
1382,352.941176470588,4,2,1,45,1,0\n2176,-111.111111111111,4,2,1,45,0,0\n\n[HitObjects]\n\
100,100,1382,5,0,0:0:0:0:\n200,100,1558,1,0,0:0:0:0:\n200,100,1558,1,2,0:0:0:0:\n\
300,100,2176,2,0,L|450:100,2,121.499996292114\n256,192,3000,12,0,3500,0:0:0:0:\n";

fn editor() -> Editor {
    Editor::new(Beatmap::parse(MAP.as_bytes()).unwrap(), PathBuf::from("unused"))
}

fn text(e: &Editor) -> String {
    e.map.serialize()
}

#[test]
fn every_edit_undoes_and_redoes_exactly() {
    let edits: [fn(&mut Editor); 9] = [
        |e| assert!(e.move_selection(5, -7)),
        |e| assert!(e.shift_selection_time(700)),
        |e| assert!(e.nudge_selection_time(-2)),
        |e| assert!(e.toggle_new_combo()),
        |e| e.delete_selection(),
        |e| e.place_circle(Point::new(1, 2), true),
        |e| assert!(e.place_slider(Point::new(0, 0), &[Point::new(200, 0)], 2176, false)),
        |e| assert!(e.paste(&e.copy().objects, 1000)),
        |e| assert!(e.clone_selection()),
    ];
    for (n, edit) in edits.iter().enumerate() {
        let mut e = editor();
        e.toggle_selected(e.map.objects[1].id);
        e.toggle_selected(e.map.objects[3].id);
        edit(&mut e);
        let after = text(&e);
        assert_ne!(after, MAP, "edit {n}");
        assert!(e.is_dirty());
        assert!(e.undo());
        assert_eq!(text(&e), MAP, "undo {n}");
        assert!(!e.is_dirty());
        assert!(e.redo());
        assert_eq!(text(&e), after, "redo {n}");
        assert!(e.map.objects.is_sorted_by_key(|o| o.time));
        assert_eq!(e.derived.len(), e.map.objects.len());
    }
}

/// Random edits, checked against a full rebuild so cached values cannot go stale.
#[test]
fn long_edit_sequences_stay_consistent() {
    let mut e = editor();
    let mut seed = 12345u32;
    let mut random = |n: u32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) % n
    };
    for _ in 0..2000 {
        if let Some(o) = e.map.objects.get(random(12) as usize) {
            e.toggle_selected(o.id);
        }
        e.time = 1382.0 + f64::from(random(3000));
        match random(12) {
            0 => drop(e.move_selection(random(40) as i32 - 20, random(40) as i32 - 20)),
            1 => drop(e.shift_selection_time(random(600) as i32 - 300)),
            2 if e.map.objects.len() > 8 => e.delete_selection(),
            3 => e.place_circle(Point::new(random(512) as i32, random(384) as i32), random(2) == 0),
            4 => drop(e.place_slider(Point::new(9, 9), &[Point::new(150, random(384) as i32)], 2500, false)),
            5 => {
                if let Some((id, time)) = e.map.objects.get(random(12) as usize).map(|o| (o.id, o.time)) {
                    e.select_only(id);
                    e.time = f64::from(time);
                }
                let to = Vec2::new(random(500) as f32, random(400) as f32);
                match random(4) {
                    0 => drop(e.add_anchor(to, true)),
                    1 => drop(e.remove_anchor(1)),
                    2 => drop(e.cycle_anchor(1)),
                    _ => drop(
                        e.move_anchor(1, Point::new(to.x as i32, to.y as i32), false).map(|p| e.apply(p)),
                    ),
                }
            }
            6 => {
                let id = e.map.objects.last().map_or(ObjectId(0), |o| o.id);
                let time = 1000.0 + f64::from(random(4000));
                let preview = if random(2) == 0 { e.drag_end(id, time) } else { e.drag_length(id, time) };
                preview.map(|p| e.apply(p));
            }
            7 if e.map.objects.len() < 40 => {
                let copied = e.copy();
                e.paste(&copied.objects, 1000 + random(3000) as i32);
            }
            8 | 9 => drop(e.undo()),
            _ => drop(e.redo()),
        }
        let fresh = Editor::new(Beatmap::parse(text(&e).as_bytes()).unwrap(), PathBuf::new());
        for (a, b) in e.derived.iter().zip(&fresh.derived) {
            assert_eq!((a.combo, a.stack_offset, a.end_time), (b.combo, b.stack_offset, b.end_time));
            assert_eq!(a.path.as_ref().map(|p| &p.points), b.path.as_ref().map(|p| &p.points));
        }
    }
    while e.undo() {}
    assert_eq!(text(&e), MAP);
}

#[test]
fn unchanged_sliders_keep_their_cached_path() {
    let mut e = editor();
    let before = e.derived[3].path.clone().unwrap();
    e.select_only(e.map.objects[0].id);
    e.move_selection(3, 3);
    assert!(Arc::ptr_eq(&before, e.derived[3].path.as_ref().unwrap()));
    e.select_only(e.map.objects[3].id);
    e.move_selection(3, 3);
    assert!(!Arc::ptr_eq(&before, e.derived[3].path.as_ref().unwrap()));
}

#[test]
fn moves_stay_inside_the_playfield() {
    let mut e = editor();
    e.select_all();
    e.move_selection(-9999, 9999);
    let heads: Vec<_> = e.map.objects.iter().map(|o| (o.pos.x, o.pos.y)).collect();
    // The spinner stays centred.
    assert_eq!(heads, [(0, 384), (100, 384), (100, 384), (200, 384), (256, 192)]);
    assert!(!e.move_selection(-1, 1), "a fully blocked move is not an undo step");
}

#[test]
fn slider_timing_and_length_match_stable() {
    let mut e = editor();
    // 3/4 beat, twice: 2176 + 1.5 * 352.94.
    assert_eq!(e.derived[3].end_time, 2705.0);
    assert!(e.place_slider(Point::new(0, 0), &[Point::new(125, 0)], 2176, true));
    let o = e.map.objects.iter().find(|o| o.pos == Point::new(0, 0)).unwrap();
    assert_eq!(o.to_line(), "0,0,2176,6,0,L|125:0,1,121.499996292114");
    assert!(!e.place_slider(Point::new(0, 0), &[Point::new(5, 0)], 2176, true), "shorter than a tick");
}

#[test]
fn new_slider_curve_types() {
    let p = |x, y| Point::new(x, y);
    let head = p(0, 0);
    assert_eq!(curve_for(head, &[p(9, 0)]), CurveType::Linear);
    assert_eq!(curve_for(head, &[p(9, 0), p(9, 9)]), CurveType::Perfect);
    assert_eq!(curve_for(head, &[p(9, 0), p(9, 0), p(9, 9)]), CurveType::Bezier);
    assert_eq!(curve_for(head, &[p(9, 0), p(9, 9), p(0, 9)]), CurveType::Bezier);
}

#[test]
fn picking_prefers_the_earlier_object() {
    let mut e = editor();
    e.time = 1500.0;
    assert_eq!(e.pick(Vec2::new(100.0, 100.0)), Some(e.map.objects[0].id));
    assert_eq!(e.pick(Vec2::new(400.0, 100.0)), None, "slider is not visible yet");
    e.time = 2176.0;
    assert_eq!(e.pick(Vec2::new(400.0, 100.0)), Some(e.map.objects[3].id));
    assert_eq!(e.pick(Vec2::new(10.0, 380.0)), None);
}

#[test]
fn saving_is_guarded_against_outside_changes() {
    let dir = std::env::temp_dir().join(format!("osu-core-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("map.osu");
    std::fs::write(&file, MAP).unwrap();

    let mut e = Editor::open(&file).unwrap();
    e.save(false).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), MAP);
    e.divisor = 8;
    e.place_circle(Point::new(1, 1), false);
    e.save(false).unwrap();
    assert!(!e.is_dirty());
    let saved = std::fs::read_to_string(&file).unwrap();
    assert_eq!(saved, text(&e));
    assert!(saved.contains("BeatDivisor: 8\n"));

    let other = File::options().write(true).open(&file).unwrap();
    other.set_modified(SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
    drop(other);
    assert!(matches!(e.save(false), Err(SaveError::ChangedOnDisk)));
    assert_eq!(e.save(true).unwrap(), Saved::SameName);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary files are left behind");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn finds_the_song_whatever_its_case() {
    let dir = std::env::temp_dir().join(format!("osu-core-song-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("Sub")).unwrap();
    std::fs::write(dir.join("Sub/Song.MP3"), "").unwrap();
    let song = |name: &str| {
        let map = format!("osu file format v14\n[General]\nAudioFilename: {name}\n");
        Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), dir.join("map.osu")).song_path()
    };
    // Windows finds it by the other name.
    let found = song("sub\\song.mp3").unwrap().canonicalize().unwrap();
    assert_eq!(found, dir.join("Sub/Song.MP3").canonicalize().unwrap());
    assert_eq!(song("other.mp3"), None);
    assert_eq!(song("../map.osu"), None, "stays inside the folder");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_empty_map_is_usable() {
    let mut e = Editor::new(Beatmap::parse(b"osu file format v14\n").unwrap(), PathBuf::new());
    e.seek_ticks(4);
    e.seek_timing_point(-1);
    e.seek_bookmark(1);
    e.place_circle(Point::new(1, 1), false);
    assert!(text(&e).contains("[HitObjects]\n1,1,0,1,0,0:0:0:0:"));
}

/// An editor with one selected slider, drawn through `points` in the file's syntax.
fn slider_editor(points: &str) -> Editor {
    let map = format!(
        "osu file format v14\n\n[Difficulty]\nSliderMultiplier:1\n\n[TimingPoints]\n0,400,4,2,1,60,1,0\n\n\
        [HitObjects]\n0,0,400,2,0,{points},1,100,2|8,1:2|0:3,0:0:0:0:\n"
    );
    let mut e = Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), PathBuf::new());
    e.select_all();
    e
}

/// Curve, control points and length of the only object.
fn shape(e: &Editor) -> String {
    e.map.objects[0].to_line().split(',').skip(5).step_by(2).take(2).collect::<Vec<_>>().join(" ")
}

fn drag_anchor(e: &mut Editor, index: usize, x: i32, y: i32) {
    let preview = e.move_anchor(index, Point::new(x, y), false).unwrap();
    assert!(e.apply(preview));
}

#[test]
fn moving_an_anchor_fits_the_length_again() {
    let mut e = slider_editor("L|100:0");
    drag_anchor(&mut e, 1, 160, 0);
    assert_eq!(shape(&e), "L|160:0 150");
    // Shorter than a tick: one tick is the least a slider can last.
    drag_anchor(&mut e, 1, 3, 0);
    assert_eq!(shape(&e), "L|3:0 25");
    e.undo();
    e.undo();
    assert_eq!(shape(&e), "L|100:0 100");
}

#[test]
fn moving_the_head_keeps_the_other_anchors() {
    let mut e = slider_editor("L|100:0");
    drag_anchor(&mut e, 0, 50, 0);
    assert_eq!((e.map.objects[0].pos, shape(&e).as_str()), (Point::new(50, 0), "L|100:0 50"));
    assert!(e.move_anchor(0, Point::new(50, -20), false).is_none(), "it stays inside the playfield");
    e.undo();
    assert_eq!((e.map.objects[0].pos, shape(&e).as_str()), (Point::new(0, 0), "L|100:0 100"));
}

#[test]
fn anchors_change_the_curve_type() {
    let mut e = slider_editor("L|200:0");
    assert_eq!(e.add_anchor(Vec2::new(100.0, 3.0), false), Some(1));
    assert_eq!(shape(&e), "P|100:3|200:0 200");
    assert!(e.cycle_anchor(1));
    assert_eq!(shape(&e), "B|100:3|100:3|200:0 200");
    // Both halves of a red point move together.
    drag_anchor(&mut e, 2, 100, 100);
    assert_eq!(shape(&e), "B|100:100|100:100|200:0 275");
    assert!(e.cycle_anchor(1));
    assert!(shape(&e).starts_with("C|100:100|200:0 "), "{}", shape(&e));
    assert!(e.cycle_anchor(1));
    assert_eq!(shape(&e).split('|').next(), Some("P"));
    assert!(e.cycle_anchor(1));
    assert!(e.remove_anchor(2));
    assert_eq!(shape(&e).split('|').next(), Some("P"), "removing a red point turns it white first");
    assert!(e.remove_anchor(1));
    assert_eq!(shape(&e), "L|200:0 200");
    assert!(!e.remove_anchor(1), "a slider keeps at least two points");
    assert!(!e.cycle_anchor(1), "the end cannot be red");
    assert!(!e.cycle_anchor(0) && !e.remove_anchor(0), "nor the head");
}

#[test]
fn anchors_added_beside_a_corner_go_into_the_nearer_side() {
    let mut e = slider_editor("B|200:0|200:200");
    assert_eq!(e.add_anchor(Vec2::new(260.0, -10.0), false), Some(2));
    e.undo();
    assert_eq!(e.add_anchor(Vec2::new(210.0, -60.0), false), Some(1));
    // A red point stays one.
    let mut e = slider_editor("B|200:0|200:0|200:200");
    assert_eq!(e.add_anchor(Vec2::new(260.0, -10.0), false), Some(3));
    e.undo();
    assert_eq!(e.add_anchor(Vec2::new(210.0, -60.0), false), Some(1));
}

#[test]
fn the_other_red_points_come_back_after_a_catmull_curve() {
    let red = "B|50:50|50:50|100:0|100:0|150:50|150:50|200:0";
    let mut e = slider_editor(red);
    assert!(e.cycle_anchor(3));
    assert!(shape(&e).starts_with("C|50:50|100:0|150:50|200:0 "), "{}", shape(&e));
    // One that was moved meanwhile stays white.
    drag_anchor(&mut e, 3, 150, 60);
    assert!(e.cycle_anchor(2));
    assert!(shape(&e).starts_with("B|50:50|50:50|100:0|150:60|200:0 "), "{}", shape(&e));
    assert!(e.undo() && e.undo() && e.undo());
    assert!(shape(&e).starts_with(red), "each click is one undo step");
}

#[test]
fn a_free_slider_ends_at_its_last_point() {
    let mut e = slider_editor("L|100:0");
    let (head, points) = (Point::new(0, 0), [Point::new(113, 0)]);
    let length = |e: &Editor, free| e.draft_slider(head, &points, 3000, free).map(|s| s.length);
    assert_eq!((length(&e, false), length(&e, true)), (Some(100.0), Some(113.0)));
    assert!(e.draft_end(head, &points, 3000, true) > e.draft_end(head, &points, 3000, false));
    // Shorter than a tick is fine too, but not without any length.
    assert!(e.draft_slider(head, &[Point::new(5, 0)], 3000, true).is_some());
    assert!(e.draft_slider(head, &[head], 3000, true).is_none());
    let slider = e.draft_slider(head, &points, 3000, true).unwrap();
    assert!(e.place_drawn(head, slider, 3000, false));
    assert!(text(&e).contains("0,0,3000,2,0,L|113:0,1,113"));
}

#[test]
fn old_curve_types_are_kept() {
    for points in ["C|50:0|100:0", "L|50:0|100:0", "B|50:0|100:0"] {
        let mut e = slider_editor(points);
        drag_anchor(&mut e, 2, 100, 50);
        assert_eq!(shape(&e)[..1], points[..1]);
    }
}

#[test]
fn anchors_are_picked_only_on_the_active_slider() {
    let mut e = slider_editor("B|50:80|50:80|100:0");
    assert_eq!(e.pick_anchor(Vec2::new(52.0, 80.0), 5.0), Some(1));
    assert_eq!(e.pick_anchor(Vec2::new(60.0, 80.0), 5.0), None);
    assert_eq!(e.pick_anchor(Vec2::new(0.0, 0.0), 5.0), Some(0), "head");
    e.time = 5000.0;
    assert_eq!(e.pick_anchor(Vec2::new(52.0, 80.0), 5.0), None, "not visible");
    e.time = 400.0;
    e.clear_selection();
    assert_eq!(e.pick_anchor(Vec2::new(52.0, 80.0), 5.0), None);
}

#[test]
fn dragging_the_end_changes_repeats_or_length() {
    let mut e = slider_editor("L|100:0");
    let id = e.map.objects[0].id;
    let fields = |e: &Editor| e.map.objects[0].to_line().split(',').skip(6).collect::<Vec<_>>().join(",");
    // One slide lasts 400 ms, starting at 400.
    let preview = e.drag_end(id, 1650.0).unwrap();
    assert_eq!(preview.derived.end_time, 1600.0);
    assert!(e.apply(preview));
    assert_eq!(fields(&e), "3,100,2|8|0|0,1:2|0:3|0:0|0:0,0:0:0:0:");
    let preview = e.drag_length(id, 1010.0).unwrap();
    assert!(e.apply(preview));
    assert_eq!(fields(&e), "3,50,2|8|0|0,1:2|0:3|0:0|0:0,0:0:0:0:");
    let preview = e.drag_end(id, -500.0).unwrap();
    assert!(e.apply(preview));
    assert_eq!(fields(&e), "1,50,2|8,1:2|0:3,0:0:0:0:");
}

#[test]
fn a_spinner_end_snaps_and_stays_after_its_start() {
    let mut e = editor();
    let id = e.map.objects[4].id;
    let preview = e.drag_end(id, 4000.0).unwrap();
    assert!(matches!(preview.object.kind, Kind::Spinner { end: 4029 }), "{:?}", preview.object);
    let preview = e.drag_end(id, 100.0).unwrap();
    assert!(!e.apply(preview));
}

#[test]
fn pasting_reproduces_complete_objects() {
    let mut e = editor();
    e.select_all();
    let copied = e.copy();
    assert_eq!(copied.text, "00:01:382 (1,2,3,4,1) - ");
    let mut other = slider_editor("L|100:0");
    assert!(other.paste(&copied.objects, 5382));
    assert_eq!(other.selection.len(), 5);
    let lines: Vec<String> = other.map.objects[1..].iter().map(|o| o.to_line()).collect();
    assert_eq!(
        lines,
        [
            "100,100,5382,5,0,0:0:0:0:",
            "200,100,5558,1,0,0:0:0:0:",
            "200,100,5558,1,2,0:0:0:0:",
            "300,100,6176,2,0,L|450:100,2,121.499996292114",
            "256,192,7000,12,0,7500,0:0:0:0:",
        ]
    );
    assert!(other.undo());
    assert_eq!(other.map.objects.len(), 1, "one undo step");
}

#[test]
fn cloning_pastes_one_measure_later() {
    let mut e = slider_editor("L|100:0");
    assert!(e.clone_selection());
    // Ends at 800, a measure is 1600 and a tick 100.
    assert_eq!(e.map.objects[1].time, 2500);
    assert_eq!((e.time, e.selection.len()), (2500.0, 1));
}

#[test]
fn timestamps_find_their_objects() {
    let mut e = editor();
    e.toggle_selected(e.map.objects[1].id);
    e.toggle_selected(e.map.objects[3].id);
    let (text, selected) = (e.copy().text, e.selection.clone());
    assert_eq!(text, "00:01:558 (2,4) - ");
    e.clear_selection();
    assert_eq!(e.go_to(&Timestamp::parse(&text).unwrap()), 2);
    assert_eq!(e.selection, selected);
    assert_eq!(e.time, 1558.0);
    assert_eq!(e.copy().text, text);
    assert_eq!(e.go_to(&Timestamp::parse("00:01:558 (9)").unwrap()), 0);
    assert_eq!(e.copy().text, "00:01:558 - ", "only the time without a selection");
}

use std::fs::File;

#[test]
fn objects_fade_out_as_long_as_configured() {
    let mut e = Editor::new(
        Beatmap::parse(b"osu file format v14\n[HitObjects]\n5,5,1000,1,0\n").unwrap(),
        "x".into(),
    );
    let mut at = |fade_out, time| {
        (e.fade_out, e.time) = (fade_out, time);
        let (o, d) = e.objects().next().unwrap();
        e.opacity(o, d)
    };
    assert_eq!(at(0.0, 1000.9), Some(1.0), "the beat tick of the object");
    assert_eq!(at(0.0, 1002.0), None);
    assert_eq!(at(200.0, 1101.0), Some(0.5));
    assert!(at(200.0, 1200.9).unwrap() < 0.01, "it does not vanish before it has faded");
    assert_eq!(at(200.0, 1202.0), None);
    assert!(at(2000.0, 2500.0).is_some());
}

#[test]
fn spinners_always_fade_out_fast() {
    let text = "osu file format v14\n[HitObjects]\n256,192,1000,12,0,2000,0:0:0:0:\n";
    let mut e = Editor::new(Beatmap::parse(text.as_bytes()).unwrap(), "x".into());
    for fade_out in [0.0, 700.0, 5000.0] {
        let mut at = |time| {
            (e.fade_out, e.time) = (fade_out, time);
            let (o, d) = e.objects().next().unwrap();
            e.opacity(o, d)
        };
        assert_eq!((at(2000.0), at(2051.0), at(2102.0)), (Some(1.0), Some(0.5), None));
    }
}

#[test]
fn song_setup_changes_are_one_step_and_take_effect() {
    let text = "osu file format v14\n\n[Metadata]\nVersion:a\n\n[Difficulty]\nCircleSize:4\nSliderMultiplier:1\n\n\
        [TimingPoints]\n0,400,4,2,1,60,1,0\n\n[HitObjects]\n0,0,400,2,0,L|100:0,1,100\n";
    let mut e = Editor::new(Beatmap::parse(text.as_bytes()).unwrap(), "x".into());
    let old = e.map().setup();
    let radius = e.difficulty().radius();
    assert!((e.difficulty().visible_radius() / radius - 59.0 / 64.0).abs() < 1e-6);
    let mut new = old.clone();
    (new.cs, new.slider_multiplier, new.version) = (6.0, 1.5, "b".into());
    new.colours = Some(vec![[1, 2, 3], [4, 5, 6]]);
    assert!(!e.apply_setup(&old, &old, true));
    assert!(e.apply_setup(&old, &new, true));
    assert!(e.difficulty().radius() < radius);
    assert_eq!(e.map().setup(), new);
    let (o, d) = e.objects().next().unwrap();
    assert_eq!(e.colour(d.combo), [4, 5, 6]);
    assert_eq!((o.slider().unwrap().length, d.end_time), (112.5, 700.0));
    // Saving adds a section in between.
    let changed = e.map().serialize();
    e.map.set("Editor", "GridSize", "4");
    e.undo();
    assert_eq!(e.map().serialize(), text.replace("[Metadata]", "[Editor]\nGridSize: 4\n\n[Metadata]"));
    assert_eq!((e.difficulty().radius(), e.is_dirty()), (radius, false));
    e.redo();
    assert_eq!(e.map().serialize(), changed.replace("[Metadata]", "[Editor]\nGridSize: 4\n\n[Metadata]"));
}

#[test]
fn saving_renames_the_file_with_its_metadata() {
    let dir = std::env::temp_dir().join(format!("osu-core-rename-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = "osu file format v14\n\n[Metadata]\nTitle:T\nArtist:A\nCreator:me\nVersion:Old\n";
    let old = dir.join("copy.osu");
    std::fs::write(&old, text).unwrap();
    std::fs::write(dir.join("A - T (me) [taken].osu"), "other").unwrap();
    let mut e = Editor::open(&old).unwrap();
    e.save(false).unwrap();
    assert_eq!(e.path(), old, "a name that never matched is left alone");

    let rename = |e: &mut Editor, version: &str| {
        let setup = e.map().setup();
        e.apply_setup(&setup, &Setup { version: version.into(), ..setup.clone() }, false);
        e.save(false).unwrap()
    };
    assert_eq!(rename(&mut e, "New: 1/2?"), Saved::Renamed);
    let new = dir.join("A - T (me) [New 12].osu");
    assert!(e.path() == new && new.exists() && !old.exists());
    // Names that differ only in case are the same file on Windows.
    assert!(matches!(rename(&mut e, "Taken"), Saved::NotRenamed(_)));
    assert_eq!(e.path(), new);
    assert!(std::fs::read_to_string(&new).unwrap().contains("Version:Taken"), "still saved");
    assert_eq!(std::fs::read_to_string(dir.join("A - T (me) [taken].osu")).unwrap(), "other");
    assert_eq!(rename(&mut e, "new 12"), Saved::Renamed, "only its own case changes");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn creates_difficulties_without_touching_existing_files() {
    let dir = std::env::temp_dir().join(format!("osu-core-create-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = "osu file format v14\n\n[Metadata]\nTitle:T\nArtist:A\nCreator:me\nVersion:Hard\n\
        BeatmapID:77\nBeatmapSetID:88\n\n[Events]\n//Background\n0,0,\"bg.jpg\",0,0\n2,5000,9000\n\n\
        [TimingPoints]\n0,400,4,2,1,60,1,0\n\n[HitObjects]\n1,1,1000,5,0,0:0:0:0:\n";
    let hard = dir.join("A - T (me) [Hard].osu");
    std::fs::write(&hard, text).unwrap();
    let e = Editor::open(&hard).unwrap();

    let copy = e.create_difficulty(" Insane ", true).unwrap();
    assert_eq!(copy, dir.join("A - T (me) [Insane].osu"));
    let expected = text.replace("Version:Hard", "Version:Insane").replace("BeatmapID:77", "BeatmapID:0");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), expected);
    let blank = e.create_difficulty("Easy", false).unwrap();
    let expected = expected.replace("Insane", "Easy").replace("2,5000,9000\n", "");
    assert_eq!(std::fs::read_to_string(&blank).unwrap(), expected.replace("1,1,1000,5,0,0:0:0:0:\n", ""));
    let opened = Editor::open(&blank).unwrap();
    assert!(opened.objects().len() == 0 && opened.bookmarks().is_empty());

    for name in ["hard", "Insane", " ", "Insane?"] {
        assert!(e.create_difficulty(name, false).is_err(), "{name}");
    }
    assert_eq!(std::fs::read_to_string(&hard).unwrap(), text);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn distance_snap_is_proportional_to_time() {
    let mut e = editor();
    // One beat after the circle at 100,100, with 180 px per beat.
    e.delete(e.map.objects[1].id);
    e.delete(e.map.objects[1].id);
    assert_eq!(e.snap_distance(Vec2::new(150.0, 100.0), 1735), Some(Point::new(280, 100)));
    assert_eq!(e.snap_distance(Vec2::new(100.0, 90.0), 1735), Some(Point::new(100, -80)), "not clamped");
    e.set_spacing(0.5);
    assert_eq!(e.snap_distance(Vec2::new(100.0, 400.0), 1735), Some(Point::new(100, 190)));
    // The slider at 300,100 goes back to its head. Its green line makes it 162 px per beat.
    let end = e.derived[1].end_time as i32;
    e.set_spacing(1.0);
    assert_eq!(e.snap_distance(Vec2::new(300.0, 300.0), end + 176), Some(Point::new(300, 181)));
    assert_eq!(e.snap_distance(Vec2::new(0.0, 0.0), 1382), None, "nothing before");
    assert_eq!(e.snap_distance(Vec2::new(0.0, 0.0), end - 10), None, "still running");
    assert_eq!(e.snap_distance(Vec2::new(0.0, 0.0), 4000), None, "after a spinner");
}

#[test]
fn distance_snap_uses_the_velocity_at_the_new_or_previous_object() {
    let mut e = editor();
    e.delete(e.map.objects[3].id);
    // Two beats after the circle at 200,100. The green line between them makes it 162 px per beat.
    assert_eq!(e.snap_distance(Vec2::new(300.0, 100.0), 2264), Some(Point::new(524, 100)));
    e.spacing_from_previous = true;
    assert_eq!(e.snap_distance(Vec2::new(300.0, 100.0), 2264), Some(Point::new(560, 100)));
}

#[test]
fn distance_snap_starts_at_the_end_of_a_slider() {
    let mut e = editor();
    let id = e.map.objects[3].id;
    let once = e.drag_end(id, 2300.0).unwrap();
    e.apply(once);
    let end = e.derived[3].end_time as i32;
    let at = e.snap_distance(Vec2::new(421.5, 300.0), end + 353).unwrap();
    assert!((at.x - 421).abs() <= 1 && (at.y - 262).abs() <= 1, "{at:?}");
}

#[test]
fn a_dragged_selection_snaps_its_first_object() {
    let mut e = editor();
    e.delete(e.map.objects[2].id);
    e.toggle_selected(e.map.objects[1].id);
    e.toggle_selected(e.map.objects[2].id);
    // Half a beat after 100,100 is 90 px.
    assert_eq!(e.snap_drag(Vec2::new(-100.0, 50.0)), Some((-100, 90)));
}

#[test]
fn objects_may_leave_the_playfield_if_allowed() {
    let mut e = editor();
    e.select_only(e.map.objects[0].id);
    assert_eq!(e.snap_position(Vec2::new(-20.0, 390.0), false), Point::new(0, 384));
    e.clamp_to_playfield = false;
    assert_eq!(e.snap_position(Vec2::new(-20.0, 390.0), false), Point::new(-20, 390));
    assert!(e.moves_outside(-120, 0) && !e.moves_outside(-100, 0));
    assert!(e.move_selection(-120, 0));
    assert_eq!(e.map.objects[0].pos, Point::new(-20, 100));
    // Turning it on again does not pull objects back, but they cannot go further.
    e.clamp_to_playfield = true;
    assert!(!e.move_selection(-5, 0));
    assert!(e.move_selection(10, 0));
}

#[test]
fn spacing_is_saved_only_after_a_change() {
    let mut e = editor();
    let folder = std::env::temp_dir().join(format!("osu-spacing-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    e.path = folder.join("map.osu");
    e.save(true).unwrap();
    assert_eq!(text(&e), MAP);
    e.set_spacing(1.1 + 0.1);
    e.save(true).unwrap();
    assert_eq!(e.map.get("Editor", "DistanceSpacing"), Some("1.2"));
    assert_eq!(Editor::open(&e.path).unwrap().spacing(), 1.2);
    e.set_spacing(99.0);
    assert_eq!(e.spacing(), 6.0);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn bookmarks_are_written_like_stable_and_undone() {
    let mut e = editor();
    let with = |list: &str| MAP.replace("[Editor]\n", &format!("[Editor]\nBookmarks: {list}\n"));
    for time in [2000.7, 1500.0, 2000.2] {
        e.time = time;
        e.add_bookmark();
    }
    assert_eq!(text(&e), with("1500,2000"));
    assert!(!e.add_bookmark(), "there already is one");
    // The nearest one goes first, if it is close enough.
    e.time = 1700.0;
    assert!(e.remove_bookmark());
    assert_eq!(text(&e), with("2000"));
    e.time = 4000.0;
    assert!(!e.remove_bookmark());
    e.time = 3999.0;
    assert!(e.remove_bookmark());
    assert_eq!(text(&e), MAP, "no empty line stays");
    assert!(e.undo() && e.undo());
    assert_eq!(text(&e), with("1500,2000"));
    while e.undo() {}
    assert_eq!(text(&e), MAP);
    assert!(!e.is_dirty());
}

#[test]
fn a_bookmark_makes_a_missing_section() {
    let map = MAP.replace("[Editor]\nBeatDivisor: 4\nGridSize: 16\n\n", "");
    let mut e = Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), PathBuf::from("unused"));
    e.time = 5.0;
    assert!(e.add_bookmark());
    assert_eq!(text(&e), map.replace("[Difficulty]", "[Editor]\nBookmarks: 5\n\n[Difficulty]"));
    assert!(e.undo());
    assert_eq!(text(&e), map);
}

#[test]
fn moved_sliders_keep_both_ends_inside_the_playfield() {
    let mut e = editor();
    // From 300,100 to 421.5,100.
    e.select_only(e.map.objects[3].id);
    assert!(e.moves_outside(100, 0) && !e.moves_outside(80, 0));
    assert_eq!(e.clamp_move(200, 0), (90, 0));
    assert!(e.move_selection(200, 0));
    assert_eq!(e.map.objects[3].pos, Point::new(390, 100));
    assert!(!e.move_selection(1, 0));
    e.clamp_to_playfield = false;
    assert!(e.move_selection(50, 0));
    // Outside already, it can only come back.
    e.clamp_to_playfield = true;
    assert!(!e.move_selection(1, 0) && e.move_selection(-1, 0));
}

#[test]
fn a_free_control_point_ends_the_slider_where_it_is() {
    let map = "osu file format v14\n\n[Difficulty]\nSliderMultiplier:1\n\n[TimingPoints]\n0,400,4,2,1,60,1,0\n\n\
        [HitObjects]\n100,100,1000,2,0,L|200:100,1,100\n";
    let mut e = Editor::new(Beatmap::parse(map.as_bytes()).unwrap(), PathBuf::from("unused"));
    e.select_all();
    let length = |e: &Editor, free| {
        e.move_anchor(1, Point::new(237, 100), free).unwrap().object.slider().unwrap().length
    };
    assert_eq!((length(&e, true), length(&e, false)), (137.0, 125.0));
}
