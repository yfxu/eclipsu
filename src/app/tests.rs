//! Drives the whole window with simulated input, without a display.

use super::*;
use crate::ui::icons::Icon;
use crate::ui::settings_window::Section;
use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, pos2};

const MAP: &str = "osu file format v14\n\n[Editor]\nBeatDivisor: 4\nGridSize: 4\n\n[Difficulty]\n\
CircleSize:4\nApproachRate:9\nSliderMultiplier:1\n\n[TimingPoints]\n0,400,4,2,1,60,1,0\n\n[HitObjects]\n\
100,100,1000,5,0,0:0:0:0:\n200,200,1200,1,0,0:0:0:0:\n";

struct Window {
    app: App,
    ctx: egui::Context,
    modifiers: Modifiers,
    time: f64,
    size: egui::Vec2,
    cursor: egui::CursorIcon,
}

impl Window {
    fn new() -> Self {
        let mut app = App::with_renderer(None);
        let ctx = egui::Context::default();
        let map = osu_core::beatmap::Beatmap::parse(MAP.as_bytes()).unwrap();
        let path = Path::new("/nonexistent/map.osu");
        app.show_map(Editor::new(map, path.into()), path, true, &ctx);
        // It has no song.
        app.message.clear();
        let mut window = Self {
            app,
            ctx,
            modifiers: Modifiers::NONE,
            time: 0.0,
            size: egui::vec2(1200.0, 800.0),
            cursor: egui::CursorIcon::Default,
        };
        window.frame(vec![]);
        window.frame(vec![]);
        window
    }

    fn frame(&mut self, mut events: Vec<Event>) {
        events.insert(0, Event::ModifiersChanged(self.modifiers));
        self.time += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.window(ui));
        output.textures_delta.clear();
        self.cursor = output.platform_output.cursor_icon;
    }

    /// Where a text is drawn first.
    fn text_position(&mut self, text: &str) -> Pos2 {
        self.text_positions(text)[0]
    }

    /// Where a text is drawn last, which is on top of the others.
    fn last_text_position(&mut self, text: &str) -> Pos2 {
        *self.text_positions(text).last().unwrap()
    }

    fn text_positions(&mut self, text: &str) -> Vec<Pos2> {
        let (found, seen) = self.find_text(text);
        assert!(!found.is_empty(), "{text:?} not in {seen:?}");
        found
    }

    fn has_text(&mut self, text: &str) -> bool {
        !self.find_text(text).0.is_empty()
    }

    /// Where a text is drawn, and all texts that are.
    fn find_text(&mut self, text: &str) -> (Vec<Pos2>, Vec<String>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            time: Some(self.time),
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.window(ui));
        output.textures_delta.clear();
        let (mut seen, mut found) = (vec![], vec![]);
        for s in &output.shapes {
            if let egui::Shape::Text(t) = &s.shape {
                if t.galley.text() == text {
                    found.push(t.visual_bounding_rect().center());
                }
                seen.push(t.galley.text().to_string());
            }
        }
        (found, seen)
    }

    fn key(&mut self, modifiers: Modifiers, key: Key) {
        self.modifiers = modifiers;
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers }]);
        }
        self.modifiers = Modifiers::NONE;
    }

    /// Screen position of a playfield point.
    fn at(&self, x: i32, y: i32) -> Pos2 {
        View::fit(self.app.playfield_area).to_screen(Vec2::new(x as f32, y as f32))
    }

    fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
        let modifiers = self.modifiers;
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers }]);
    }

    fn click(&mut self, x: i32, y: i32, button: PointerButton) {
        let pos = self.at(x, y);
        self.button(pos, button, true);
        self.button(pos, button, false);
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.button(from, PointerButton::Primary, true);
        self.button(to, PointerButton::Primary, false);
    }

    fn wheel(&mut self, y: f32) {
        self.frame(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: egui::vec2(0.0, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: self.modifiers,
        }]);
    }

    fn load(&mut self, path: &Path) {
        let ctx = self.ctx.clone();
        self.app.open_file(path, true, &ctx);
    }

    /// Opens the usual map with more lines at its start.
    fn load_text(&mut self, lines: &str) {
        let text = MAP.replace("[Difficulty]", &format!("{lines}\n[Difficulty]"));
        let map = osu_core::beatmap::Beatmap::parse(text.as_bytes()).unwrap();
        let (path, ctx) = (Path::new("/nonexistent/other.osu"), self.ctx.clone());
        self.app.show_map(Editor::new(map, path.into()), path, true, &ctx);
    }

    fn editor(&mut self) -> &mut Editor {
        self.app.tab.editor.as_mut().unwrap()
    }

    fn lines(&mut self) -> Vec<String> {
        self.editor().map().objects.iter().map(|o| o.to_line()).collect()
    }
}

/// Selects the slider at 100,300 -> 200,300 and shows it with its control points.
fn window_with_slider() -> Window {
    let mut w = Window::new();
    w.editor().place_slider(Point::new(100, 300), &[Point::new(200, 300)], 1000, false);
    w.click(150, 300, LEFT);
    assert!(w.editor().active_slider().is_some());
    // Later clicks must not count as a double click with this one.
    w.time += 1.0;
    w
}

impl Window {
    fn slider(&mut self) -> String {
        let lines = self.lines();
        lines.into_iter().find(|l| l.starts_with("100,300,")).unwrap_or_default()
    }

    fn drag_field(&mut self, from: (i32, i32), to: (i32, i32)) {
        let (from, to) = (self.at(from.0, from.1), self.at(to.0, to.1));
        self.drag(from, to);
        self.time += 1.0;
    }

    /// Presses the paste shortcut as the window system reports it.
    fn paste(&mut self, text: &str) {
        self.frame(vec![Event::Paste(text.into())]);
        self.release_paste();
    }

    fn release_paste(&mut self) {
        let modifiers = Modifiers::CTRL;
        self.frame(vec![Event::Key {
            key: Key::V,
            physical_key: Some(Key::V),
            pressed: false,
            repeat: false,
            modifiers,
        }]);
    }
}

/// Removes the folder of a test. Windows may refuse because the window of the test still has a song
/// open. It is only a temporary folder, so there it can stay.
fn remove(folder: &Path) {
    for _ in 0..25 {
        if std::fs::remove_dir_all(folder).is_ok() || !folder.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !cfg!(windows) {
        panic!("{} is still in use", folder.display());
    }
}

/// How many copies of unsaved changes there are.
fn copies(folder: &Path) -> usize {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    files.filter(|f| f.path().extension().is_some_and(|e| e == "osu")).count()
}

#[test]
fn edits_control_points_with_the_mouse() {
    let mut w = window_with_slider();
    w.drag_field((200, 300), (230, 300));
    assert_eq!(w.slider(), "100,300,1000,2,0,L|232:300,1,125");

    // Ctrl and drag on the body adds a point and moves it.
    w.modifiers = Modifiers::CTRL;
    w.drag_field((160, 300), (160, 260));
    w.modifiers = NONE;
    assert!(w.slider().starts_with("100,300,1000,2,0,P|160:260|232:300,1,"), "{}", w.slider());

    w.click(160, 260, LEFT);
    w.click(160, 260, LEFT);
    assert!(w.slider().contains("B|160:260|160:260|232:300"), "double click makes it red: {}", w.slider());
    w.time += 1.0;
    w.modifiers = Modifiers::CTRL;
    w.click(160, 260, LEFT);
    assert!(w.slider().contains("C|160:260|232:300"), "ctrl+click makes it Catmull: {}", w.slider());
    assert_eq!(w.app.message, "The whole slider is a Catmull curve now.");
    w.time += 1.0;
    w.click(160, 260, LEFT);
    w.modifiers = NONE;
    assert!(w.slider().contains("P|160:260|232:300"), "and then white: {}", w.slider());

    w.click(160, 260, RIGHT);
    assert_eq!(w.slider(), "100,300,1000,2,0,L|232:300,1,125");
    w.click(232, 300, RIGHT);
    assert_eq!(w.slider(), "", "removing the last point deletes the slider");
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(w.slider(), "100,300,1000,2,0,L|232:300,1,125");
}

#[test]
fn ctrl_click_beside_the_slider_adds_a_control_point() {
    let mut w = window_with_slider();
    let time = w.editor().time;
    w.editor().time = time + 400.0;
    w.editor().place_circle(Point::new(300, 100), false);
    w.editor().time = time;
    w.click(150, 300, LEFT);
    w.time += 1.0;
    w.modifiers = Modifiers::CTRL;
    w.click(152, 200, LEFT);
    assert!(w.slider().contains("P|152:200|200:300"), "{}", w.slider());
    // Another object is added to the selection instead.
    w.time += 1.0;
    let before = w.lines();
    w.click(300, 100, LEFT);
    assert_eq!((w.lines(), w.editor().selection().len()), (before.clone(), 2));
    // And with several objects selected, nothing is added.
    w.time += 1.0;
    w.click(400, 200, LEFT);
    assert_eq!(w.lines(), before);
}

#[test]
fn dragging_beside_the_first_node_moves_the_whole_slider() {
    let mut w = window_with_slider();
    // Still on the circle of the head.
    w.drag_field((80, 300), (120, 300));
    w.drag_field((180, 300), (140, 300));
    assert_eq!(w.slider(), "100,300,1000,2,0,L|200:300,1,100");
    assert!(w.editor().undo() && w.editor().undo());
}

#[test]
fn dragging_the_first_node_moves_only_the_head() {
    let mut w = window_with_slider();
    w.drag_field((100, 300), (148, 300));
    let line = w.lines().into_iter().find(|l| l.contains("L|")).unwrap();
    assert_eq!(line, "148,300,1000,2,0,L|200:300,1,50");
    assert!(w.editor().undo());
    // Clicking it still selects the edges there.
    w.click(100, 300, LEFT);
    assert_eq!(w.editor().selected_edges(), Some(osu_core::editor::Edges::One(0)));
    // It cannot be removed, so this deletes the slider as before.
    w.click(100, 300, RIGHT);
    assert_eq!(w.slider(), "");
}

#[test]
fn a_shortcut_cancels_an_unfinished_control_point_drag() {
    let mut w = window_with_slider();
    let before = w.lines();
    let (from, to) = (w.at(200, 300), w.at(300, 200));
    w.button(from, LEFT, true);
    w.frame(vec![Event::PointerMoved(to)]);
    assert!(w.app.tab.preview.is_some());
    assert_eq!(w.lines(), before, "nothing changes until the button is released");
    w.key(NONE, Key::Escape);
    w.button(to, LEFT, false);
    assert_eq!(w.lines(), before);
}

#[test]
fn locked_sliders_keep_their_control_points() {
    let mut w = window_with_slider();
    w.key(NONE, Key::L);
    let before = w.lines();
    w.drag_field((200, 300), (230, 300));
    w.click(200, 300, RIGHT);
    w.modifiers = Modifiers::CTRL;
    w.click(150, 300, LEFT);
    w.click(150, 200, LEFT);
    assert_eq!(w.lines(), before);
}

#[test]
fn dragging_the_end_on_the_timeline_adds_repeats() {
    let mut w = window_with_slider();
    // Without the overlapping circles.
    w.editor().select_in_time(0.0, 5000.0, false);
    let slider = w.editor().map().objects.iter().find(|o| o.is_slider()).unwrap().id;
    w.editor().toggle_selected(slider);
    w.editor().delete_selection();

    // The slider lasts 400 ms from the playhead.
    let end = |w: &Window, ms: f32| w.app.timeline_area.center() + egui::vec2(ms * w.app.zoom, 0.0);
    let (from, to) = (end(&w, 400.0), end(&w, 1190.0));
    w.drag(from, to);
    assert_eq!(w.slider(), "100,300,1000,2,0,L|200:300,3,100");
    w.modifiers = Modifiers::SHIFT;
    let (from, to) = (end(&w, 1200.0), end(&w, 890.0));
    w.drag(from, to);
    assert_eq!(w.slider(), "100,300,1000,2,0,L|200:300,3,75");
}

#[test]
fn copies_cuts_and_pastes() {
    let mut w = Window::new();
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Copy]);
    let text = w.app.copied.text.clone();
    assert_eq!(text, "00:01:000 (1,2) - ");
    w.editor().seek(3000.0);
    w.paste(&text);
    assert_eq!(w.lines()[2..], ["100,100,3000,5,0,0:0:0:0:", "200,200,3200,1,0,0:0:0:0:"]);

    w.frame(vec![Event::Cut]);
    assert_eq!(w.lines().len(), 2);
    // Unrelated text on the clipboard does not get in the way.
    w.paste("https://example.com");
    assert_eq!(w.lines().len(), 4);

    // A timestamp from elsewhere is looked up instead.
    w.paste("00:01:200 (2) - this one");
    assert_eq!((w.lines().len(), w.editor().time), (4, 1200.0));
    assert_eq!(w.editor().selected_objects().map(|o| o.time).collect::<Vec<_>>(), [1200]);
}

#[test]
fn holding_the_paste_shortcut_pastes_once() {
    let mut w = Window::new();
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Copy]);
    // Pasting in the same place would replace the objects there.
    w.editor().time = 3000.0;
    for _ in 0..5 {
        w.frame(vec![Event::Paste("x".into())]);
    }
    assert_eq!(w.lines().len(), 4);
    w.editor().time = 5000.0;
    for _ in 0..2 {
        w.release_paste();
        w.paste("x");
        assert_eq!(w.lines().len(), 6);
    }
}

#[test]
fn copied_objects_survive_changing_the_difficulty() {
    let mut w = Window::new();
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Copy]);
    let dir = std::env::temp_dir().join(format!("osu-editor-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("other.osu");
    std::fs::write(&file, "osu file format v14\n\n[TimingPoints]\n0,400,4,2,1,60,1,0\n").unwrap();
    w.load(&file);
    remove(&dir);
    w.paste("00:01:000 (1,2) - ");
    assert_eq!(w.lines(), ["100,100,0,5,0,0:0:0:0:", "200,200,200,1,0,0:0:0:0:"]);
}

use PointerButton::{Primary as LEFT, Secondary as RIGHT};
const NONE: Modifiers = Modifiers::NONE;

#[test]
fn places_a_circle_with_new_combo_on_the_grid() {
    let mut w = Window::new();
    w.editor().seek(2000.0);
    w.key(NONE, Key::Num2);
    w.click(50, 50, RIGHT);
    w.click(301, 99, LEFT);
    w.key(NONE, Key::ArrowRight);
    w.click(350, 99, LEFT);
    // Clicking again at the same time replaces the object.
    w.click(400, 99, LEFT);
    assert_eq!(w.lines()[2..], ["300,100,2000,5,0,0:0:0:0:", "400,100,2100,1,0,0:0:0:0:"]);
}

#[test]
fn combo_colours_are_chosen_beside_the_playfield() {
    let mut w = Window::new();
    w.frame(vec![]);
    w.frame(vec![]);
    // The four default colours are in two rows under the button.
    let name = w.text_position("New combo");
    let strip = w.app.drawn.get("toggles").unwrap();
    let whistle = w.text_position("Whistle");
    assert!(whistle.y - name.y > 50.0, "there is room for them");
    let dot = |i: usize| {
        let (column, row) = ((i % 2) as f32, (i / 2) as f32);
        pos2(strip.center().x + (column - 0.5) * 30.0, whistle.y - 50.0 + row * 22.0)
    };
    let click = |w: &mut Window, i: usize| {
        w.button(dot(i), LEFT, true);
        w.button(dot(i), LEFT, false);
    };
    let colours =
        |w: &mut Window| -> Vec<u32> { w.editor().objects().map(|(_, d)| d.combo.colour % 4).collect() };
    w.key(Modifiers::CTRL, Key::A);
    click(&mut w, 3);
    assert_eq!(colours(&mut w), [3, 3]);
    w.key(Modifiers::ALT, Key::Q);
    assert_eq!(colours(&mut w), [0, 0]);
    w.key(NONE, Key::Escape);

    // With nothing selected it is for the next object. A second click takes it back.
    click(&mut w, 2);
    assert!(w.app.tab.new_combo && w.editor().next_colour == Some(2));
    click(&mut w, 2);
    assert!(!w.app.tab.new_combo && w.editor().next_colour.is_none());
    w.key(Modifiers::ALT, Key::Q);
    let following = w.editor().following_colour();
    assert_eq!(w.editor().next_colour, Some(following));
    w.key(NONE, Key::Q);
    assert!(!w.app.tab.new_combo && w.editor().next_colour.is_none());
    click(&mut w, 2);
    w.editor().seek(2000.0);
    w.key(NONE, Key::Num2);
    w.click(300, 100, LEFT);
    assert_eq!(colours(&mut w), [0, 0, 2]);
    assert!(!w.app.tab.new_combo);
}

#[test]
fn hard_rock_turns_the_playfield_over_but_not_the_map() {
    let mut w = Window::new();
    let before = w.lines();
    let click = |w: &mut Window, name: &str| {
        let at = w.text_position(name);
        w.button(at, LEFT, true);
        w.button(at, LEFT, false);
        w.frame(vec![]);
    };
    click(&mut w, "HR");
    assert!(w.editor().is_flipped());
    assert_eq!(w.lines(), before);
    // These places are on the screen, so 100 from the top is 100 from the bottom of the map.
    w.editor().seek(2000.0);
    w.key(NONE, Key::Num2);
    w.click(100, 100, LEFT);
    assert_eq!(w.lines()[2], "100,284,2000,1,0,0:0:0:0:");
    w.key(NONE, Key::Num1);
    w.drag_field((100, 100), (100, 60));
    assert_eq!(w.lines()[2], "100,324,2000,1,0,0:0:0:0:");
    w.key(Modifiers::CTRL, Key::ArrowUp);
    assert_eq!(w.lines()[2], "100,325,2000,1,0,0:0:0:0:");
    // Easy replaces it, and the circle is where the file says.
    click(&mut w, "EZ");
    click(&mut w, "HD");
    let mods = w.editor().mods();
    assert!(mods.easy && mods.hidden && !mods.hard_rock);
    w.key(NONE, Key::Escape);
    w.click(100, 325, LEFT);
    assert_eq!(w.editor().selection().len(), 1, "also with Hidden, which does not show it now");
    assert_eq!(w.lines()[2], "100,325,2000,1,0,0:0:0:0:");
}

#[test]
fn the_timeline_has_no_empty_edges() {
    let mut w = Window::new();
    w.frame(vec![]);
    let region = w.app.drawn.get("timeline").unwrap();
    assert_eq!(w.app.timeline_area.x_range(), region.x_range());
}

#[test]
fn places_a_slider_and_undoes_it() {
    let mut w = Window::new();
    w.editor().seek(2000.0);
    w.key(NONE, Key::Num3);
    w.click(100, 300, LEFT);
    w.click(200, 300, LEFT);
    w.click(200, 300, LEFT);
    w.click(200, 380, RIGHT);
    assert_eq!(w.lines()[2], "100,300,2000,2,0,B|200:300|200:300|200:380,1,175");
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(w.lines().len(), 2);
    w.key(Modifiers::CTRL, Key::Y);
    assert_eq!(w.lines().len(), 3);
}

#[test]
fn alt_lets_a_new_slider_end_off_the_beat() {
    let mut w = Window::new();
    w.editor().seek(2000.0);
    w.key(NONE, Key::Num3);
    w.click(100, 300, LEFT);
    let (to, end) = (w.at(213, 300), |w: &Window| w.app.tab.draft_times.unwrap().1);
    w.frame(vec![Event::PointerMoved(to)]);
    let snapped = end(&w);
    w.modifiers = Modifiers::ALT;
    w.frame(vec![]);
    assert!(end(&w) > snapped, "the preview follows the key");
    w.click(213, 300, RIGHT);
    assert_eq!(w.lines()[2], "100,300,2000,2,0,L|212:300,1,112");
}

#[test]
fn places_a_spinner_between_two_times() {
    let mut w = Window::new();
    w.editor().seek(2000.0);
    w.key(NONE, Key::Num4);
    w.click(256, 192, LEFT);
    w.click(256, 192, RIGHT);
    assert_eq!(w.lines().len(), 2, "no spinner without a duration");
    w.wheel(-4.0);
    w.click(256, 192, RIGHT);
    assert_eq!(w.lines()[2], "256,192,2000,12,0,2400,0:0:0:0:");
}

#[test]
fn selects_moves_and_deletes_with_the_mouse() {
    let mut w = Window::new();
    w.editor().seek(1000.0);
    let (from, to) = (w.at(103, 98), w.at(154, 98));
    w.drag(from, to);
    assert_eq!(w.lines()[0], "152,100,1000,5,0,0:0:0:0:");
    assert_eq!(w.editor().selection().len(), 1);

    let (from, to) = (w.at(10, 10), w.at(500, 380));
    w.drag(from, to);
    assert_eq!(w.editor().selection().len(), 2, "box selection");

    w.editor().clear_selection();
    w.click(152, 100, RIGHT);
    assert_eq!(w.lines(), ["200,200,1200,1,0,0:0:0:0:"]);
}

#[test]
fn right_click_deletes_the_whole_selection() {
    let mut w = Window::new();
    w.editor().time = 1400.0;
    w.editor().place_circle(Point::new(400, 100), false);
    // All three are visible here.
    w.editor().time = 1200.0;
    w.frame(vec![]);
    let before = w.lines();
    assert_eq!(before.len(), 3);
    let ids: Vec<_> = w.editor().map().objects.iter().map(|o| o.id).collect();
    w.editor().select_only(ids[0]);
    w.editor().toggle_selected(ids[1]);
    let selected = w.editor().selection().clone();
    let last = w.editor().map().objects[2].pos;
    // One that is not selected goes alone, and comes back without being selected.
    w.click(last.x, last.y, RIGHT);
    assert_eq!((w.lines().len(), w.editor().selection()), (2, &selected));
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!((w.lines(), w.editor().selection()), (before.clone(), &selected));
    // One of the selection takes the rest with it.
    let first = w.editor().map().objects[0].pos;
    w.click(first.x, first.y, RIGHT);
    assert_eq!(w.lines(), before[2..]);
    // Whatever was selected meanwhile, undo highlights what comes back.
    w.editor().select_only(ids[2]);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!((w.lines(), w.editor().selection()), (before.clone(), &selected));
    w.key(Modifiers::CTRL, Key::Y);
    assert!(w.lines() == before[2..] && w.editor().selection().is_empty());
    w.key(Modifiers::CTRL, Key::Z);
    // The same on the timeline, where the object at the current time is in the middle.
    w.editor().time = f64::from(w.app.tab.editor.as_ref().unwrap().map().objects[0].time);
    w.frame(vec![]);
    let head = w.app.timeline_area.center();
    w.button(head, RIGHT, true);
    w.button(head, RIGHT, false);
    assert_eq!(w.lines(), before[2..]);
}

#[test]
fn a_plain_click_never_moves_an_object() {
    let mut w = Window::new();
    let before = w.lines();
    w.click(105, 97, LEFT);
    assert_eq!(w.lines(), before);
    assert!(!w.editor().is_dirty());
}

#[test]
fn locked_notes_cannot_be_moved() {
    let mut w = Window::new();
    let before = w.lines();
    w.key(NONE, Key::L);
    let (from, to) = (w.at(100, 100), w.at(200, 100));
    w.drag(from, to);
    w.key(Modifiers::CTRL, Key::ArrowRight);
    w.key(NONE, Key::K);
    assert_eq!(w.lines(), before);
}

#[test]
fn seeks_with_wheel_and_keys() {
    let mut w = Window::new();
    let mut check = |expected: f64, act: fn(&mut Window)| {
        act(&mut w);
        assert_eq!(w.editor().time, expected);
    };
    check(1100.0, |w| w.wheel(-1.0));
    check(1000.0, |w| w.wheel(1.0));
    check(1400.0, |w| w.key(Modifiers::SHIFT, Key::ArrowRight));
    check(1000.0, |w| w.key(NONE, Key::Z));
    check(1200.0, |w| w.key(NONE, Key::V));
}

#[test]
fn nudges_selection_in_space_and_time() {
    let mut w = Window::new();
    w.click(100, 100, LEFT);
    w.key(Modifiers::CTRL, Key::ArrowLeft);
    w.key(NONE, Key::K);
    w.key(NONE, Key::Q);
    assert_eq!(w.lines()[0], "99,100,1100,1,0,0:0:0:0:");
}

#[test]
fn views_get_most_of_the_window_at_any_size() {
    for size in [egui::vec2(960.0, 600.0), egui::vec2(1203.0, 802.0), egui::vec2(1920.0, 1080.0)] {
        let mut w = Window::new();
        w.size = size;
        w.frame(vec![]);
        w.frame(vec![]);
        let window = Rect::from_min_size(pos2(0.0, 0.0), size);
        let (timeline, playfield) = (w.app.timeline_area, w.app.playfield_area);
        assert!(timeline.width() > size.x * 0.55, "{size:?}: {timeline:?}");
        assert!(playfield.width() > size.x * 0.4 && playfield.height() > size.y * 0.5, "{size:?}");
        assert!(window.contains_rect(timeline) && window.contains_rect(playfield), "{size:?}");
    }
}

#[test]
fn timeline_drag_snaps_to_the_beat() {
    let mut w = Window::new();
    let area = w.app.timeline_area;
    // The first object sits under the playhead at 1000 ms.
    let from = area.center();
    let to = from + egui::vec2(290.0 * w.app.zoom, 0.0);
    w.drag(from, to);
    assert_eq!(w.lines(), ["200,200,1200,1,0,0:0:0:0:", "100,100,1300,5,0,0:0:0:0:"]);
}

#[test]
fn unsaved_changes_are_not_dropped_silently() {
    let mut w = Window::new();
    w.click(100, 100, RIGHT);
    let ctx = w.ctx.clone();
    let id = w.app.tabs.active().unwrap().id;
    w.app.request(Next::CloseTab(id), &ctx);
    assert!(matches!(w.app.dialog, Dialog::Unsaved(_)));
    w.key(NONE, Key::Num2);
    assert!(w.app.tab.tool == Tool::Select, "shortcuts are off while a dialog is open");
}

#[test]
fn dragging_beside_timeline_objects_selects_them() {
    let mut w = Window::new();
    let at = |w: &Window, ms: f32| w.app.timeline_area.center() + egui::vec2(ms * w.app.zoom, 0.0);
    // The objects are 0 and 200 ms from the playhead.
    let (from, to) = (at(&w, -300.0), at(&w, 210.0));
    w.drag(from, to);
    assert_eq!(w.editor().selection().len(), 2);
    let (from, to) = (at(&w, 400.0), at(&w, 150.0));
    w.drag(from, to);
    assert_eq!(w.editor().selection().len(), 1);

    // Right above and below an object, as nothing else is free in a dense map.
    let before = w.lines();
    for y in [-26.0, 28.0] {
        w.editor().clear_selection();
        let (from, to) = (at(&w, 0.0), at(&w, 210.0));
        w.drag(from + egui::vec2(0.0, y), to);
        assert_eq!(w.editor().selection().len(), 2, "from {y}");
    }
    assert_eq!(w.lines(), before);
}

#[test]
fn changes_the_playback_speed_and_volume() {
    let mut w = Window::new();
    w.key(Modifiers::CTRL, Key::ArrowDown);
    assert_eq!(w.app.speed, 75);
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::ArrowUp);
    assert_eq!(w.app.speed, 80);
    w.key(Modifiers::ALT, Key::ArrowDown);
    assert_eq!((w.app.settings.master, w.app.speed), (95, 80));
    w.click(100, 100, LEFT);
    w.key(Modifiers::CTRL, Key::ArrowDown);
    assert_eq!((w.app.speed, w.lines()[0].as_str()), (80, "100,101,1000,5,0,0:0:0:0:"), "nudges instead");
}

#[test]
fn the_offset_can_be_typed_without_triggering_shortcuts() {
    let mut w = Window::new();
    w.app.settings_window.open = true;
    w.app.settings_window.section = Section::Audio;
    w.frame(vec![]);
    w.frame(vec![]);
    // The field is found by its text.
    let field = w.text_position(" ms");
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    w.key(Modifiers::CTRL, Key::A);
    for (key, text) in [(Key::Num2, "2"), (Key::Num3, "3")] {
        w.frame(vec![Event::Text(text.into())]);
        w.key(NONE, key);
    }
    assert_eq!(w.app.settings.song_offset, 0, "not applied while typing");
    w.key(NONE, Key::Enter);
    w.frame(vec![]);
    assert_eq!(w.app.settings.song_offset, 23);
    assert!(w.app.tab.tool == Tool::Select && w.editor().selection().is_empty());
    w.key(NONE, Key::Num3);
    assert!(w.app.tab.tool == Tool::Slider, "shortcuts work again while the window is open");
}

#[test]
fn a_map_without_its_song_can_still_be_edited() {
    let mut w = Window::new();
    w.key(NONE, Key::Space);
    assert!(!w.app.is_playing() && w.app.message.contains("cannot be played"));
    w.click(100, 100, RIGHT);
    assert_eq!(w.lines().len(), 1);
}

#[test]
fn hitsounds_one_edge_of_a_slider_on_the_timeline() {
    let mut w = window_with_slider();
    let slider = w.editor().map().objects.iter().position(|o| o.is_slider()).unwrap();
    let (start, end) = {
        let d = w.editor().objects().nth(slider).unwrap().1.end_time;
        (1000.0, d)
    };
    let zoom = w.app.zoom;
    let area = w.app.timeline_area;
    // The time is where the slider starts, so its end is this far from the middle.
    w.editor().seek(start);
    let tail = pos2(area.center().x + (end - start) as f32 * zoom, area.top() + area.height() * 0.47);
    let click = |w: &mut Window| {
        w.button(tail, LEFT, true);
        w.button(tail, LEFT, false);
    };
    click(&mut w);
    assert_eq!(w.editor().selected_edges(), Some(Edges::One(1)));
    w.key(Modifiers::NONE, Key::R);
    w.key(Modifiers::SHIFT, Key::R);
    w.key(Modifiers::CTRL, Key::E);
    assert!(w.lines()[slider].ends_with(",0|8,0:0|3:2,0:0:0:0:"), "{:?}", w.lines());
    // Again selects the whole slider.
    click(&mut w);
    assert_eq!(w.editor().selected_edges(), None);
    assert_eq!(w.editor().selection().len(), 1);
    w.key(Modifiers::NONE, Key::W);
    assert!(w.lines()[slider].ends_with(",2|10,0:0|3:2,0:0:0:0:"), "{:?}", w.lines());
}

#[test]
fn sample_sets_are_chosen_with_one_click() {
    let mut w = Window::new();
    w.click(100, 100, LEFT);
    let mut choose = |text: &str, which: usize| {
        let at = w.text_positions(text)[which];
        w.button(at, LEFT, true);
        w.button(at, LEFT, false);
        w.lines()[0].clone()
    };
    assert_eq!(choose("Drum", 0), "100,100,1000,5,0,3:0:0:0:");
    assert_eq!(choose("Soft", 1), "100,100,1000,5,0,3:2:0:0:", "those of the additions come second");
    assert_eq!(choose("Auto", 0), "100,100,1000,5,0,0:2:0:0:");
    // The keys still go to the playfield.
    w.key(Modifiers::NONE, Key::E);
    assert_eq!(w.lines()[0], "100,100,1000,5,4,0:2:0:0:");
}

#[test]
fn selects_a_slider_edge_on_the_playfield() {
    let mut w = window_with_slider();
    let mut click = |x| {
        w.click(x, 300, LEFT);
        // Slow enough not to be double clicks.
        w.time += 1.0;
        w.editor().selected_edges()
    };
    // At 200 is a control point, and at 190 only the slider.
    assert_eq!(
        [click(100), click(200), click(190), click(150)],
        [Some(Edges::One(0)), Some(Edges::One(1)), None, None]
    );
    let (from, to) = (w.at(190, 300), w.at(190, 260));
    w.drag(from, to);
    assert_eq!(w.editor().selected_edges(), None, "a drag is not a click");
    assert!(w.lines().iter().any(|l| l.starts_with("100,2")), "{:?}", w.lines());
}

#[test]
fn the_fade_out_setting_changes_what_is_visible() {
    let mut w = Window::new();
    // 100 ms after the first object.
    w.editor().seek(1100.0);
    let shown = |w: &mut Window| w.editor().pick(Vec2::new(100.0, 100.0)).is_some();
    assert!(shown(&mut w));
    w.app.settings_window.open = true;
    w.app.settings_window.section = Section::Objects;
    w.frame(vec![]);
    w.frame(vec![]);
    let field = w.text_position("Object fade out") + egui::vec2(85.0, 0.0);
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Text("50".into())]);
    w.key(NONE, Key::Enter);
    w.frame(vec![]);
    assert_eq!((w.app.settings.fade_out, w.app.settings.song_offset), (50, 0));
    assert!(!shown(&mut w));
}

#[test]
fn the_playfield_selects_all_edges_in_one_place_and_the_timeline_one() {
    let mut w = Window::new();
    w.editor().place_slider(Point::new(100, 300), &[Point::new(200, 300)], 1000, false);
    let id = w.editor().map().objects.iter().find(|o| o.is_slider()).unwrap().id;
    let end = w.editor().objects().find(|(o, _)| o.id == id).unwrap().1.end_time;
    let long = w.editor().drag_end(id, 1000.0 + (end - 1000.0) * 3.0).unwrap();
    w.editor().apply(long);
    w.click(150, 300, LEFT);
    w.time += 1.0;
    w.click(200, 300, LEFT);
    assert_eq!(w.editor().selected_edges(), Some(Edges::AtTail));
    w.time += 1.0;
    // The first of them on the timeline.
    w.editor().seek(1000.0);
    let area = w.app.timeline_area;
    let x = area.center().x + (end - 1000.0) as f32 * w.app.zoom;
    let repeat = pos2(x, area.top() + area.height() * 0.47);
    w.button(repeat, LEFT, true);
    w.button(repeat, LEFT, false);
    assert_eq!(w.editor().selected_edges(), Some(Edges::One(1)));
}

fn timing_lines(w: &mut Window) -> Vec<String> {
    w.editor().map().timing_points.iter().map(|p| p.to_line()).collect()
}

/// Clicks a field and types a new value.
fn enter(w: &mut Window, field: Pos2, text: &str) {
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Text(text.into())]);
    w.key(NONE, Key::Enter);
    w.frame(vec![]);
    w.time += 1.0;
}

/// Clicks the topmost place where a text is shown.
fn click_text(w: &mut Window, text: &str) {
    let at = w.last_text_position(text);
    w.button(at, LEFT, true);
    w.button(at, LEFT, false);
    w.frame(vec![]);
    w.time += 1.0;
}

const START: &str = "0,400,4,2,1,60,1,0";

/// A window with a staged green line at 1000 ms.
fn window_with_staged_line() -> Window {
    let mut w = Window::new();
    w.editor().seek(1000.0);
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::P);
    w.frame(vec![]);
    assert!(w.app.tab.timing.open && w.app.tab.timing.is_staged());
    w
}

#[test]
fn timing_changes_wait_for_apply() {
    let mut w = window_with_staged_line();
    let field = w.text_position("Velocity") + egui::vec2(70.0, 0.0);
    enter(&mut w, field, "1.25");
    assert_eq!(timing_lines(&mut w), [START]);
    assert!(!w.editor().is_dirty());
    // Apply also takes a value that is still being typed.
    let field = w.last_text_position("Volume") + egui::vec2(70.0, 0.0);
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Text("35".into())]);
    click_text(&mut w, "Apply");
    assert_eq!(timing_lines(&mut w), [START, "1000,-80,4,2,1,35,0,0"]);
    assert_eq!(w.lines().len(), 2, "typing does not reach the shortcuts");
    assert!(w.app.tab.timing.open && !w.app.tab.timing.is_staged());

    // Both lines at once, then the green one is deleted with the keyboard.
    w.key(Modifiers::CTRL, Key::A);
    assert!(w.editor().selection().is_empty());
    click_text(&mut w, "Kiai time");
    // The bottom bar shows the same time.
    click_text(&mut w, "00:01:000");
    w.key(NONE, Key::Delete);
    click_text(&mut w, "Apply");
    assert_eq!(timing_lines(&mut w), ["0,400,4,2,1,60,1,1"]);
    assert_eq!(w.lines().len(), 2, "no object was deleted");
    // One step for each time it was applied.
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(timing_lines(&mut w).len(), 2);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(timing_lines(&mut w), [START]);
    w.key(Modifiers::CTRL, Key::Y);
    assert_eq!(timing_lines(&mut w).len(), 2);
}

#[test]
fn closing_the_timing_window_asks_about_staged_changes() {
    for (button, closed, lines) in
        [("Cancel", false, 1), ("Discard changes", true, 1), ("Apply changes", true, 2)]
    {
        let mut w = window_with_staged_line();
        click_text(&mut w, "Close");
        assert!(w.app.tab.timing.open && matches!(w.app.dialog, Dialog::Staged(Staged::Timing, None)));
        click_text(&mut w, button);
        assert!(matches!(w.app.dialog, Dialog::None));
        assert_eq!((!w.app.tab.timing.open, timing_lines(&mut w).len()), (closed, lines), "{button}");
        assert_eq!(w.app.tab.timing.is_staged(), !closed);
    }
    // Without changes it just closes, also with the key.
    let mut w = Window::new();
    w.key(NONE, Key::F6);
    assert!(w.app.tab.timing.open);
    w.key(NONE, Key::F6);
    assert!(!w.app.tab.timing.open && matches!(w.app.dialog, Dialog::None));
}

#[test]
fn staged_timing_is_not_lost_by_quitting_or_undoing() {
    let mut w = window_with_staged_line();
    let ctx = w.ctx.clone();
    w.app.request(Next::Quit, &ctx);
    assert!(matches!(w.app.dialog, Dialog::Staged(Staged::Timing, Some(Next::Quit))) && !w.app.quitting);
    w.frame(vec![]);
    click_text(&mut w, "Apply changes");
    assert!(matches!(w.app.dialog, Dialog::Unsaved(Next::Quit)), "the map now has unsaved changes");
    click_text(&mut w, "Cancel");

    // An undo of applied timing would conflict with what is staged.
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::P);
    click_text(&mut w, "Kiai time");
    w.app.tab.timing.focused = false;
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(timing_lines(&mut w).len(), 2);
    assert!(w.app.message.contains("staged"));
    // In the window it undoes the staged change.
    w.app.tab.timing.focused = true;
    w.key(Modifiers::CTRL, Key::Z);
    assert!(!w.app.tab.timing.is_staged());
}

#[test]
fn song_setup_waits_for_apply() {
    let mut w = Window::new();
    w.key(NONE, Key::F4);
    w.frame(vec![]);
    let field = w.last_text_position("Difficulty name") + egui::vec2(150.0, 0.0);
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    for (key, text) in [(Key::A, "A"), (Key::Num2, "2")] {
        w.frame(vec![Event::Text(text.into())]);
        w.key(NONE, key);
    }
    assert!(w.app.tab.tool == Tool::Select, "typing does not reach the shortcuts");
    click_text(&mut w, "Difficulty");
    let field = w.last_text_position("Circle size") + egui::vec2(120.0, 0.0);
    enter(&mut w, field, "6.5");
    let radius = w.editor().difficulty().radius();
    assert!(w.app.tab.setup.is_staged() && !w.editor().is_dirty());

    w.key(NONE, Key::F4);
    assert!(matches!(w.app.dialog, Dialog::Staged(Staged::Setup, None)));
    w.frame(vec![]);
    click_text(&mut w, "Cancel");
    click_text(&mut w, "Apply");
    assert!(w.editor().difficulty().radius() < radius);
    assert_eq!(w.editor().map().get("Metadata", "Version"), Some("A2"));
    assert!(w.app.tab.setup.open && !w.app.tab.setup.is_staged());
    w.key(NONE, Key::F4);
    assert!(!w.app.tab.setup.open);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(w.editor().difficulty().radius(), radius);
}

#[test]
fn quitting_asks_about_every_window_with_staged_changes() {
    let mut w = window_with_staged_line();
    w.key(NONE, Key::F4);
    w.frame(vec![]);
    click_text(&mut w, "Design");
    click_text(&mut w, "Epilepsy warning");
    // The label is not part of the box.
    let check = w.last_text_position("Epilepsy warning") + egui::vec2(105.0, 0.0);
    w.button(check, LEFT, true);
    w.button(check, LEFT, false);
    assert!(w.app.tab.setup.is_staged());
    let ctx = w.ctx.clone();
    w.app.request(Next::Quit, &ctx);
    for window in [Staged::Timing, Staged::Setup] {
        assert!(matches!(w.app.dialog, Dialog::Staged(asked, Some(Next::Quit)) if asked == window));
        assert!(!w.app.quitting);
        w.frame(vec![]);
        click_text(&mut w, "Discard changes");
    }
    assert!(w.app.quitting);
}

#[test]
fn a_new_difficulty_opens_in_its_own_tab() {
    let dir = temporary("app-create");
    let count = || std::fs::read_dir(&dir).unwrap().count();
    let file = dir.join("map.osu");
    std::fs::write(&file, format!("{MAP}\n[Metadata]\nVersion:Hard\n")).unwrap();
    let mut w = Window::new();
    w.load(&file);
    w.editor().place_circle(Point::new(5, 5), false);

    let create = |w: &mut Window, name: &str| {
        let ctx = w.ctx.clone();
        w.app.run(Action::NewDifficulty, &ctx);
        w.frame(vec![]);
        w.frame(vec![]);
        click_text(w, "Copy of this one, with all objects");
        let field = w.last_text_position("New difficulty") + egui::vec2(0.0, 25.0);
        w.button(field, LEFT, true);
        w.button(field, LEFT, false);
        w.frame(vec![Event::Text(name.into())]);
        w.key(NONE, Key::Enter);
        w.frame(vec![]);
    };
    create(&mut w, "hard");
    assert!(matches!(w.app.dialog, Dialog::NewDifficulty { .. }), "the name is used");
    click_text(&mut w, "Cancel");
    assert_eq!(count(), 1, "nothing was created");
    create(&mut w, "Insane");
    assert_eq!(count(), 2);
    assert_eq!(w.editor().map().get("Metadata", "Version"), Some("Insane"));
    assert!(w.lines()[0].starts_with("5,5,"), "a copy of what was shown");
    assert!(!w.editor().is_dirty());
    w.load(&file);
    assert!(w.editor().is_dirty(), "the other tab keeps its changes");
    remove(&dir);
}

#[test]
fn rotating_shows_the_result_before_it_is_applied() {
    let mut w = Window::new();
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::R);
    assert!(w.app.tab.transform.is_none(), "nothing is selected");
    w.key(Modifiers::CTRL, Key::A);
    let before = w.lines();
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::R);
    w.frame(vec![]);
    let field = w.last_text_position("0");
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    w.frame(vec![Event::Text("180".into())]);
    w.frame(vec![]);
    assert_eq!(w.lines(), before);
    let shown = w.app.previews().unwrap().iter().next().unwrap().object.clone();
    click_text(&mut w, "Cancel");
    assert!(w.app.tab.transform.is_none() && w.lines() == before);

    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::R);
    w.frame(vec![]);
    let field = w.last_text_position("0");
    enter(&mut w, field, "180");
    assert!(w.app.tab.transform.is_none(), "Enter is the same as OK");
    assert_ne!(w.lines(), before);
    let i = w.editor().map().index_of(shown.id).unwrap();
    assert_eq!(w.editor().map().objects[i].pos, shown.pos);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(w.lines(), before);
    // The same as half a turn.
    w.key(Modifiers::CTRL, Key::H);
    w.key(Modifiers::CTRL, Key::J);
    assert_eq!(w.editor().map().objects[i].pos, shown.pos);
    w.key(NONE, Key::L);
    let locked = w.lines();
    w.key(Modifiers::CTRL, Key::Period);
    assert_eq!(w.lines(), locked);
}

const ALT: Modifiers = Modifiers::ALT;

/// The position of the object placed at 1400, half a beat (50 px) after 200,200 at 1200.
fn placed(w: &mut Window) -> Option<Point> {
    w.editor().map().objects.iter().find(|o| o.time == 1400).map(|o| o.pos)
}

#[test]
fn distance_snap_places_objects_at_the_snapped_distance() {
    let mut w = Window::new();
    w.editor().seek(1400.0);
    w.key(NONE, Key::Num2);
    w.key(NONE, Key::Y);
    w.click(401, 200, LEFT);
    assert_eq!(placed(&mut w), Some(Point::new(250, 200)), "wins over the grid of 4 px");
    w.key(Modifiers::CTRL, Key::Z);
    // Alt turns it off for as long as it is held.
    w.modifiers = ALT;
    w.click(400, 200, LEFT);
    w.modifiers = NONE;
    assert_eq!(placed(&mut w), Some(Point::new(400, 200)));
}

#[test]
fn alt_and_the_wheel_change_the_spacing_over_the_playfield() {
    let mut w = Window::new();
    let (over, zoom) = (w.at(300, 200), w.app.zoom);
    w.frame(vec![Event::PointerMoved(over)]);
    w.modifiers = ALT;
    w.wheel(1.0);
    assert_eq!(w.editor().spacing(), 1.1);
    w.modifiers = ALT | Modifiers::SHIFT;
    w.wheel(-1.0);
    assert_eq!(w.editor().spacing(), 1.09);
    w.modifiers = ALT;
    text_in(&mut w, "status", "1.09x");
    assert_eq!((w.app.zoom, w.editor().divisor), (zoom, 4));
}

#[test]
fn dragging_with_distance_snap_keeps_the_distance_to_the_object_before() {
    let mut w = Window::new();
    w.key(NONE, Key::Y);
    w.editor().seek(1200.0);
    w.drag_field((200, 200), (300, 100));
    // Half a beat after 100,100.
    assert!(w.lines()[1].starts_with("150,100,1200,"), "{:?}", w.lines());
}

#[test]
fn the_edge_setting_applies_with_and_without_distance_snap() {
    for (clamp, by_distance) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut w = Window::new();
        w.editor().clamp_to_playfield = clamp;
        w.editor().seek(1400.0);
        w.editor().set_spacing(5.0);
        w.key(NONE, Key::Num2);
        if by_distance {
            w.key(NONE, Key::Y);
        }
        w.click(200, -20, LEFT);
        let y = match (clamp, by_distance) {
            (true, _) => 0,
            (false, true) => -50,
            (false, false) => -20,
        };
        assert_eq!(placed(&mut w), Some(Point::new(200, y)), "{clamp} {by_distance}");
        assert_eq!(w.app.tab.snaps_outside, by_distance);
        w.key(NONE, Key::Num1);
        w.key(Modifiers::CTRL, Key::Z);
        w.editor().seek(1200.0);
        w.drag_field((200, 200), (200, -20));
        let line = w.lines()[1].clone();
        assert_eq!(line.contains(",-"), !clamp, "{line} {clamp} {by_distance}");
    }
}

#[test]
fn the_velocity_setting_reaches_the_editor() {
    let mut w = Window::new();
    w.app.settings_window.open = true;
    w.frame(vec![]);
    w.frame(vec![]);
    let checkbox = w.text_position("Distance snap uses the previous object's velocity");
    for on in [true, false] {
        w.button(checkbox, LEFT, true);
        w.button(checkbox, LEFT, false);
        assert_eq!((w.app.settings.spacing_from_previous, w.editor().spacing_from_previous), (on, on));
    }
}

#[test]
fn shortcuts_add_and_remove_bookmarks() {
    let mut w = Window::new();
    w.editor().seek(1100.0);
    w.key(Modifiers::CTRL, Key::B);
    assert_eq!(w.editor().bookmarks(), [1100.0]);
    w.editor().seek(1900.0);
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::B);
    assert!(w.editor().bookmarks().is_empty());
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::B);
    assert_eq!(w.app.message, "There is no bookmark within 2 seconds.");
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(w.editor().bookmarks(), [1100.0]);
}

#[test]
fn the_seek_bar_keeps_its_size() {
    let mut w = Window::new();
    w.editor().song_length = Some(100_000.0);
    w.editor().seek(0.0);
    w.frame(vec![]);
    let area = w.app.seek_area;
    assert!(area.width() > 100.0);
    for (time, speed) in [(9_900.0, 100), (10_000.0, 100), (100_000.0, 100), (0.0, 95), (0.0, 5)] {
        w.editor().seek(time);
        w.app.speed = speed;
        w.frame(vec![]);
        assert_eq!(w.app.seek_area, area, "{time} ms, {speed}%");
    }
}

#[test]
fn the_polygon_dialog_adds_circles_at_the_current_time() {
    let mut w = Window::new();
    w.editor().seek(2000.0);
    w.key(NONE, Key::Q);
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::D);
    w.text_position("3 circles");
    assert_eq!(w.lines().len(), 2, "nothing changes before it is applied");
    w.key(NONE, Key::Enter);
    let times: Vec<_> = w.editor().map().objects.iter().map(|o| (o.time, o.new_combo)).collect();
    assert_eq!(times[2..], [(2000, true), (2100, false), (2200, false)]);
    assert!(w.app.tab.generate.is_none() && !w.app.tab.new_combo);
}

#[test]
fn the_stream_dialog_replaces_the_selected_slider() {
    let mut w = window_with_slider();
    let shortcut = Modifiers::CTRL | Modifiers::SHIFT;
    w.key(shortcut, Key::F);
    w.text_position("5 circles");
    w.key(NONE, Key::Escape);
    assert!(w.app.tab.generate.is_none() && w.slider().contains("L|200:300"));
    w.key(shortcut, Key::F);
    w.key(NONE, Key::Enter);
    let made: Vec<_> = w.editor().selected_objects().map(|o| (o.pos.x, o.time)).collect();
    assert_eq!(made, [(100, 1000), (125, 1100), (150, 1200), (175, 1300), (200, 1400)]);
    w.key(shortcut, Key::F);
    assert_eq!(w.app.message, "Select one slider first.");
    w.key(Modifiers::CTRL, Key::Z);
    assert!(w.slider().contains("L|200:300"));
}

#[test]
fn a_new_slider_may_end_outside_the_playfield() {
    let mut w = Window::new();
    w.editor().seek(2000.0);
    w.key(NONE, Key::Num3);
    w.click(100, -20, LEFT);
    w.click(60, 20, LEFT);
    w.click(-40, 20, RIGHT);
    let line = w.lines()[2].clone();
    assert!(line.starts_with("100,0,2000,") && line.contains("|60:20|-40:20"), "{line}");
}

/// A silent WAV file.
fn song() -> Vec<u8> {
    let chunk = |id: &[u8], data: &[u8]| {
        let padding = vec![0; data.len() % 2];
        [id, &(data.len() as u32).to_le_bytes(), data, &padding].concat()
    };
    let mut format = vec![];
    for v in [1u16, 1] {
        format.extend(v.to_le_bytes());
    }
    for v in [8000u32, 16000] {
        format.extend(v.to_le_bytes());
    }
    for v in [2u16, 16] {
        format.extend(v.to_le_bytes());
    }
    let parts = [chunk(b"fmt ", &format), chunk(b"data", &[0; 16000])].concat();
    chunk(b"RIFF", &[b"WAVE".to_vec(), parts].concat())
}

#[test]
fn a_song_becomes_a_new_map() {
    let songs = std::env::temp_dir().join(format!("osu-app-new-map-{}", std::process::id()));
    std::fs::create_dir_all(&songs).unwrap();
    let audio = songs.join("some.wav");
    std::fs::write(&audio, song()).unwrap();
    let mut w = Window::new();
    w.app.ask_for_names(&audio);
    let Dialog::NewMap(dialog) = &mut w.app.dialog else { panic!("{}", w.app.message) };
    (dialog.map.artist, dialog.map.title) = ("Some Artist".into(), "Some Song".into());
    dialog.songs = Some(songs.clone());
    w.frame(vec![]);
    w.text_position("Enter the creator, which is your name in osu!.");
    let Dialog::NewMap(dialog) = &mut w.app.dialog else { panic!() };
    dialog.map.creator = "me".into();
    w.frame(vec![]);
    let create = w.last_text_position("Create");
    w.button(create, LEFT, true);
    w.button(create, LEFT, false);
    let expected = songs.join("Some Artist - Some Song/Some Artist - Some Song (me) [Normal].osu");
    assert_eq!(w.editor().path(), expected);
    assert_eq!(w.app.settings.creator, "me");
    // Everything has to work without timing and objects.
    for (modifiers, key) in [(NONE, Key::Z), (NONE, Key::V), (NONE, Key::ArrowRight), (NONE, Key::J)] {
        w.key(modifiers, key);
    }
    w.key(NONE, Key::Num2);
    w.key(NONE, Key::Y);
    w.click(100, 100, LEFT);
    w.click(200, 100, LEFT);
    for kind in [Key::D, Key::F] {
        w.key(Modifiers::CTRL | Modifiers::SHIFT, kind);
        w.key(NONE, Key::Escape);
    }
    w.editor().seek(100.0);
    w.key(Modifiers::CTRL, Key::P);
    assert!(w.app.tab.timing.is_staged());
    let ctx = w.ctx.clone();
    w.app.apply_staged(Staged::Timing, &ctx);
    assert_eq!(w.editor().map().timing_points.len(), 1);
    remove(&songs);
}

#[test]
fn a_file_that_is_no_song_is_refused() {
    let mut w = Window::new();
    w.app.ask_for_names(Path::new("/nonexistent/song.mp3"));
    assert!(matches!(w.app.dialog, Dialog::None) && w.app.message.starts_with("This song cannot"));
}

#[test]
fn the_background_is_shown_unless_it_is_hidden() {
    let folder = std::env::temp_dir().join(format!("osu-background-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    image::RgbImage::new(20, 10).save(folder.join("bg.png")).unwrap();
    let map = MAP.replace("[TimingPoints]", "[Events]\n0,0,\"BG.png\",0,0\n\n[TimingPoints]");
    std::fs::write(folder.join("map.osu"), map).unwrap();
    let mut w = Window::new();
    w.load(&folder.join("map.osu"));
    let wait = |w: &mut Window| {
        for _ in 0..500 {
            w.frame(vec![]);
            if w.app.background.is_shown() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    };
    assert!(wait(&mut w));
    w.app.settings.show_background = false;
    w.frame(vec![]);
    assert!(!w.app.background.is_shown(), "hiding it also frees it");
    w.app.settings.show_background = true;
    assert!(wait(&mut w));
    std::fs::write(folder.join("bg.png"), b"no image").unwrap();
    w.app.background = Background::default();
    for _ in 0..500 {
        w.frame(vec![]);
        if w.app.message.starts_with("The background image cannot be shown") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(w.app.message.starts_with("The background image cannot be shown"));
    remove(&folder);
}

fn temporary(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("osu-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn unsaved_changes_are_offered_after_a_crash() {
    let root = temporary("recovery");
    let (file, copies) = (root.join("map.osu"), root.join("copies"));
    std::fs::write(&file, MAP).unwrap();
    let count = || self::copies(&copies);
    let start = || {
        let mut w = Window::new();
        w.app.recovery_folder = Some(copies.clone());
        w.load(&file);
        w.frame(vec![]);
        w
    };
    let mut w = start();
    assert!(matches!(w.app.dialog, Dialog::None));
    w.editor().select_all();
    w.editor().move_selection(7, 0);
    let changed = w.lines();
    w.frame(vec![]);
    assert_eq!(count(), 0, "it waits a moment");
    let copy = |w: &mut Window| w.app.tab.recovery.copy(w.app.tab.editor.as_ref().unwrap()).unwrap();
    copy(&mut w);
    assert_eq!(count(), 1);
    // Undoing everything leaves nothing to restore.
    w.editor().undo();
    w.frame(vec![]);
    assert_eq!(count(), 0);
    w.editor().redo();
    copy(&mut w);
    drop(w);

    let mut w = start();
    assert_ne!(w.lines(), changed);
    click_text(&mut w, "Decide later");
    w.frame(vec![]);
    assert_eq!(count(), 1);
    let mut w = start();
    click_text(&mut w, "Restore");
    assert_eq!(w.lines(), changed);
    assert!(w.editor().is_dirty());
    w.frame(vec![]);
    assert_eq!(count(), 1, "still kept until it is saved");
    w.key(Modifiers::CTRL, Key::S);
    w.frame(vec![]);
    assert!(!w.editor().is_dirty());
    assert_eq!(count(), 0);

    w.editor().delete_selection();
    w.editor().select_all();
    w.editor().delete_selection();
    copy(&mut w);
    drop(w);
    // Another program changes the file before the changes are restored.
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&file, MAP).unwrap();
    let mut w = start();
    click_text(&mut w, "Restore");
    w.key(Modifiers::CTRL, Key::S);
    assert!(matches!(w.app.dialog, Dialog::Overwrite(_)));
    // Closing without saving forgets the changes.
    let ctx = w.ctx.clone();
    w.app.proceed(Next::Quit, &ctx);
    w.frame(vec![]);
    assert_eq!(count(), 0);
    remove(&root);
}

#[test]
fn breaks_are_dragged_on_the_timeline() {
    let mut w = Window::new();
    w.editor().time = 9000.0;
    w.editor().place_circle(Point::new(1, 1), false);
    w.editor().time = 5000.0;
    let ctx = w.ctx.clone();
    w.app.run(Action::AddBreak, &ctx);
    assert_eq!(w.editor().map().breaks(), [(1400.0, 8400.0)]);
    w.editor().time = 1500.0;
    w.frame(vec![]);
    let at = |w: &Window, time: f32| {
        let area = w.app.timeline_area;
        pos2(area.center().x + (time - 1500.0) * w.app.zoom, area.top() + 4.0)
    };
    let (from, to) = (at(&w, 1400.0), at(&w, 2010.0));
    // The cursor shows what can be dragged, and stays while it is.
    w.frame(vec![Event::PointerMoved(to)]);
    assert_eq!(w.cursor, egui::CursorIcon::Default);
    w.frame(vec![Event::PointerMoved(from)]);
    assert_eq!(w.cursor, egui::CursorIcon::PointingHand);
    w.button(from, LEFT, true);
    w.frame(vec![Event::PointerMoved(to + egui::vec2(0.0, 200.0))]);
    assert_eq!(w.cursor, egui::CursorIcon::PointingHand);
    w.button(to, LEFT, false);
    assert_eq!(w.editor().map().breaks(), [(2000.0, 8400.0)]);
    let (from, to) = (at(&w, 2000.0), at(&w, 1900.0));
    w.drag(from, to);
    assert_eq!(w.editor().map().breaks(), [(1900.0, 8400.0)]);
    assert_eq!(w.lines().len(), 3);
    w.app.run(Action::RemoveBreak, &ctx);
    assert_eq!(w.app.message, "There is no break at the current time.");
    w.editor().time = 5000.0;
    w.app.run(Action::RemoveBreak, &ctx);
    assert_eq!(w.editor().map().breaks(), []);
    w.app.run(Action::SetPreviewPoint, &ctx);
    assert_eq!(w.editor().map().get("General", "PreviewTime"), Some("5000"));
}

#[test]
fn sets_a_background_and_exports_the_map() {
    let root = temporary("export-app");
    let folder = root.join("Songs/map");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("map.osu"), MAP).unwrap();
    image::RgbImage::new(20, 10).save(root.join("new.png")).unwrap();
    let mut w = Window::new();
    w.load(&folder.join("map.osu"));
    w.frame(vec![]);
    assert_eq!(w.app.tab.background_file, None);
    w.app.set_background(&root.join("new.png"));
    w.frame(vec![]);
    assert_eq!(w.app.tab.background_file, Some(folder.join("new.png")));
    let ctx = w.ctx.clone();
    w.app.run(Action::Export, &ctx);
    assert!(w.app.message.starts_with("Save first"));
    w.key(Modifiers::CTRL, Key::S);
    w.app.run(Action::Export, &ctx);
    for _ in 0..500 {
        w.frame(vec![]);
        if w.app.export.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(w.app.message.starts_with("Exported to "));
    assert_eq!(std::fs::read_dir(root.join("Exports")).unwrap().count(), 1);
    w.editor().undo();
    w.frame(vec![]);
    assert_eq!(w.app.tab.background_file, None);
    remove(&root);
}

#[test]
fn playback_that_saves_power_keeps_an_even_pace() {
    let ms = Duration::from_millis;
    let start = Instant::now();
    let mut next = None;
    let first = until_next_frame(&mut next, start);
    assert_eq!(first.as_millis(), 33);
    // A frame because of input does not move the next one.
    assert_eq!(until_next_frame(&mut next, start + ms(10)), first - ms(10));
    // One that comes 5 ms late is made up for.
    assert_eq!(until_next_frame(&mut next, start + first + ms(5)), first - ms(5));
    // After a long pause it starts again.
    assert_eq!(until_next_frame(&mut next, start + ms(900)), first);
}

#[test]
fn escape_closes_windows_from_front_to_back() {
    let mut w = Window::new();
    w.editor().select_all();
    w.key(NONE, Key::F6);
    w.key(NONE, Key::F4);
    w.app.settings_window.open = true;
    w.frame(vec![]);
    w.frame(vec![]);
    // As a click on it does.
    w.ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, Popup::Timing.id()));
    w.frame(vec![]);
    let open = |w: &Window| (w.app.tab.timing.open, w.app.tab.setup.open, w.app.settings_window.open);
    assert_eq!(open(&w), (true, true, true));
    w.key(NONE, Key::Escape);
    assert_eq!(open(&w), (false, true, true));
    w.key(NONE, Key::Escape);
    assert_eq!(open(&w), (false, true, false));
    w.key(NONE, Key::Escape);
    assert_eq!(open(&w), (false, false, false));
    assert_eq!(w.editor().selection().len(), 2, "the selection stays until all are closed");
    w.key(NONE, Key::Escape);
    assert!(w.editor().selection().is_empty());
}

#[test]
fn escape_keeps_what_was_typed_and_asks() {
    let mut w = Window::new();
    w.key(NONE, Key::F4);
    w.frame(vec![]);
    let field = w.last_text_position("Difficulty name") + egui::vec2(150.0, 0.0);
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    w.frame(vec![Event::Text("New".into())]);
    w.key(NONE, Key::Escape);
    assert!(matches!(w.app.dialog, Dialog::Staged(Staged::Setup, None)) && w.app.tab.setup.open);
    // Once more answers the question with "Cancel".
    w.key(NONE, Key::Escape);
    assert!(matches!(w.app.dialog, Dialog::None) && w.app.tab.setup.is_staged());
    // A slider being drawn is cancelled before the window closes.
    let mut w = Window::new();
    w.key(NONE, Key::F6);
    w.key(NONE, Key::Num3);
    w.app.tab.draft = Draft::Slider { head: Point::new(1, 1), points: vec![], time: 0 };
    w.key(NONE, Key::Escape);
    assert!(matches!(w.app.tab.draft, Draft::None) && w.app.tab.timing.open);
    w.key(NONE, Key::Escape);
    assert!(!w.app.tab.timing.open);
}

#[test]
fn escape_closes_dialogs_and_menus_first() {
    let dialogs = [
        Dialog::Open(OpenDialog::image()),
        Dialog::NewDifficulty { name: String::new(), copy_objects: false, taken: vec![] },
        Dialog::Unsaved(Next::Quit),
    ];
    for dialog in dialogs {
        let mut w = Window::new();
        w.app.settings_window.open = true;
        w.app.dialog = dialog;
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.key(NONE, Key::Escape);
        assert!(matches!(w.app.dialog, Dialog::None));
        assert!(w.app.settings_window.open, "one press closes one thing");
    }
    let mut w = Window::new();
    w.app.settings_window.open = true;
    w.frame(vec![]);
    click_text(&mut w, "Edit");
    w.text_position("Insert break");
    w.key(NONE, Key::Escape);
    assert!(w.app.settings_window.open);
    w.key(NONE, Key::Escape);
    assert!(!w.app.settings_window.open);
}

#[test]
fn shift_click_selects_a_range_on_the_timeline() {
    let mut w = Window::new();
    for time in [1400.0, 1600.0, 1800.0] {
        w.editor().time = time;
        w.editor().place_circle(Point::new(50, 50), false);
    }
    w.editor().time = 1400.0;
    w.frame(vec![]);
    let at =
        |w: &Window, time: f32| w.app.timeline_area.center() + egui::vec2((time - 1400.0) * w.app.zoom, 0.0);
    let click = |w: &mut Window, time: f32, modifiers: Modifiers| {
        let pos = at(w, time);
        w.modifiers = modifiers;
        w.button(pos, LEFT, true);
        w.button(pos, LEFT, false);
        w.modifiers = NONE;
        w.time += 1.0;
        w.editor().selected_objects().map(|o| o.time).collect::<Vec<_>>()
    };
    let before = w.lines();
    assert_eq!(click(&mut w, 1200.0, Modifiers::SHIFT), [1200], "nothing was selected before");
    assert_eq!(click(&mut w, 1600.0, Modifiers::SHIFT), [1200, 1400, 1600]);
    // The start stays, so the range can shrink and turn around.
    assert_eq!(click(&mut w, 1400.0, Modifiers::SHIFT), [1200, 1400]);
    assert_eq!(click(&mut w, 1000.0, Modifiers::SHIFT), [1000, 1200]);
    // With Ctrl the rest stays selected.
    assert_eq!(click(&mut w, 1600.0, Modifiers::CTRL), [1000, 1200, 1600]);
    assert_eq!(click(&mut w, 1800.0, Modifiers::CTRL | Modifiers::SHIFT), [1000, 1200, 1600, 1800]);
    // It starts at an object that was selected on the playfield.
    let id = w.editor().map().objects[1].id;
    w.editor().select_only(id);
    assert_eq!(click(&mut w, 1600.0, Modifiers::SHIFT), [1200, 1400, 1600]);
    w.app.locked = true;
    assert_eq!(click(&mut w, 1400.0, Modifiers::SHIFT), [1200, 1400], "locked notes can be selected");
    w.app.locked = false;
    assert_eq!(w.lines(), before);

    // A drag with Shift still moves only the object under it, without beat snap.
    let (from, to) = (at(&w, 1800.0), at(&w, 1930.0));
    w.modifiers = Modifiers::SHIFT;
    w.drag(from, to);
    w.modifiers = NONE;
    let times: Vec<i32> = w.editor().map().objects.iter().map(|o| o.time).collect();
    assert_eq!(times[..4], [1000, 1200, 1400, 1600]);
    assert!((1925..=1935).contains(&times[4]), "{times:?}");
    assert_eq!(w.editor().selection().len(), 1);
}

#[test]
fn shift_click_selects_a_range_on_the_playfield() {
    let mut w = Window::new();
    for (time, x) in [(1400.0, 300), (1600.0, 400)] {
        w.editor().time = time;
        w.editor().place_circle(Point::new(x, 300), false);
    }
    // All four are visible here.
    w.editor().time = 1200.0;
    w.frame(vec![]);
    let click = |w: &mut Window, x: i32, y: i32, modifiers: Modifiers| {
        w.modifiers = modifiers;
        w.click(x, y, LEFT);
        w.modifiers = NONE;
        w.time += 1.0;
        w.editor().selected_objects().map(|o| o.time).collect::<Vec<_>>()
    };
    let before = w.lines();
    assert_eq!(click(&mut w, 200, 200, NONE), [1200]);
    assert_eq!(click(&mut w, 400, 300, Modifiers::SHIFT), [1200, 1400, 1600]);
    assert_eq!(click(&mut w, 100, 100, Modifiers::SHIFT), [1000, 1200], "the start stays");
    assert_eq!(click(&mut w, 400, 300, Modifiers::CTRL | Modifiers::SHIFT), [1000, 1200, 1400, 1600]);
    assert_eq!(click(&mut w, 300, 300, Modifiers::CTRL), [1000, 1200, 1600]);
    // A range can start here and end on the timeline.
    let head = w.app.timeline_area.center();
    w.app.locked = true;
    w.editor().clear_selection();
    assert_eq!(click(&mut w, 100, 100, NONE), [1000]);
    w.modifiers = Modifiers::SHIFT;
    w.button(head, LEFT, true);
    w.button(head, LEFT, false);
    w.modifiers = NONE;
    assert_eq!(w.editor().selection().len(), 2);
    w.app.locked = false;
    assert_eq!(w.lines(), before);

    // A drag with Shift still moves only the object under it, with the other grid snap.
    let (from, to) = (w.at(400, 300), w.at(437, 311));
    w.modifiers = Modifiers::SHIFT;
    w.drag(from, to);
    w.modifiers = NONE;
    let places: Vec<_> = w.editor().map().objects.iter().map(|o| (o.pos.x, o.pos.y)).collect();
    assert_eq!(places[..3], [(100, 100), (200, 200), (300, 300)]);
    assert!((436..=438).contains(&places[3].0) && (310..=312).contains(&places[3].1), "{places:?}");
    assert_eq!(w.editor().selection().len(), 1);
}

/// Maps in a new folder, named after their file. Each has one circle more than the one before.
fn maps(folder: &Path, names: &[&str]) -> Vec<PathBuf> {
    let write = |(i, name): (usize, &&str)| {
        let path = folder.join(format!("{name}.osu"));
        let more: String = (0..i).map(|n| format!("50,50,{},1,0,0:0:0:0:\n", 2000 + n * 100)).collect();
        let names = format!("[Metadata]\nTitle:Song\nVersion:{name}\n\n[Difficulty]");
        std::fs::write(&path, MAP.replace("[Difficulty]", &names) + &more).unwrap();
        path
    };
    names.iter().enumerate().map(write).collect()
}

fn tab_names(w: &Window) -> Vec<String> {
    w.app.tabs.names()
}

#[test]
fn tabs_keep_their_own_changes_and_positions() {
    let dir = temporary("tabs");
    let files = maps(&dir, &["One", "Two"]);
    let mut w = Window::new();
    files.iter().for_each(|f| w.load(f));
    assert_eq!(tab_names(&w), ["(no name)", "One", "*Two"]);
    w.key(NONE, Key::Num2);
    w.editor().seek(3000.0);
    w.click(300, 300, LEFT);
    assert_eq!(w.lines().len(), 4);
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
    assert_eq!(tab_names(&w), ["(no name)", "*One", "Two"]);
    assert_eq!((w.lines().len(), w.editor().time), (2, 1000.0));
    assert!(w.app.tab.tool == Tool::Select && !w.editor().is_dirty());
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(w.lines().len(), 2, "undo belongs to the tab");
    w.key(Modifiers::CTRL, Key::Tab);
    assert_eq!((w.lines().len(), w.editor().time), (4, 3000.0));
    assert!(w.app.tab.tool == Tool::Circle);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(w.lines().len(), 3);
    // It goes around at the end. A file that is open is not opened again.
    w.key(Modifiers::CTRL, Key::Tab);
    assert_eq!(tab_names(&w), ["*(no name)", "One", "Two"]);
    w.load(&files[0]);
    assert_eq!(tab_names(&w), ["(no name)", "*One", "Two"]);
    remove(&dir);
}

#[test]
fn tabs_are_reordered_by_dragging() {
    // The list of difficulties has the same names on the left.
    let tab_at = |w: &mut Window, name: &str| {
        let found = w.text_positions(name);
        found.into_iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap()
    };
    let dir = temporary("tab-order");
    let files = maps(&dir, &["One", "Two", "Three"]);
    let mut w = Window::new();
    files.iter().for_each(|f| w.load(f));
    w.frame(vec![]);
    let lines = w.lines();
    let (none, one, three) = (tab_at(&mut w, "(no name)"), tab_at(&mut w, "One"), tab_at(&mut w, "Three"));
    // The others make room at once, but the order changes when the button is released.
    w.button(none, LEFT, true);
    w.frame(vec![Event::PointerMoved(three + egui::vec2(60.0, 0.0))]);
    w.frame(vec![]);
    assert!(tab_at(&mut w, "One").x < one.x);
    assert_eq!(tab_names(&w), ["(no name)", "One", "Two", "*Three"]);
    w.button(three + egui::vec2(60.0, 0.0), LEFT, false);
    assert_eq!(tab_names(&w), ["One", "Two", "*Three", "(no name)"]);
    assert_eq!(w.lines(), lines, "the same map is shown");
    // The active one, to the front.
    w.time += 1.0;
    w.frame(vec![]);
    let (one, three) = (tab_at(&mut w, "One"), tab_at(&mut w, "Three"));
    w.drag(three, one - egui::vec2(10.0, 0.0));
    assert_eq!(tab_names(&w), ["*Three", "One", "Two", "(no name)"]);
    assert_eq!(w.lines(), lines);
    // `Esc` puts it back.
    w.time += 1.0;
    w.frame(vec![]);
    let (three, none) = (tab_at(&mut w, "Three"), tab_at(&mut w, "(no name)"));
    w.button(three, LEFT, true);
    w.frame(vec![Event::PointerMoved(none)]);
    w.frame(vec![]);
    w.key(NONE, Key::Escape);
    w.button(none, LEFT, false);
    assert_eq!(tab_names(&w), ["*Three", "One", "Two", "(no name)"]);
    // A click still switches.
    w.time += 1.0;
    w.frame(vec![]);
    let two = tab_at(&mut w, "Two");
    w.button(two, LEFT, true);
    w.button(two, LEFT, false);
    assert_eq!(tab_names(&w), ["Three", "One", "*Two", "(no name)"]);
    remove(&dir);
}

#[test]
fn the_preview_tab_is_reused_until_it_is_edited() {
    let dir = temporary("preview");
    let files = maps(&dir, &["One", "Two", "Three", "Four"]);
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    w.app.open_file(&files[0], false, &ctx);
    w.app.open_file(&files[1], false, &ctx);
    assert_eq!(tab_names(&w), ["(no name)", "*Two"]);
    w.editor().select_all();
    w.editor().move_selection(1, 1);
    w.frame(vec![]);
    w.app.open_file(&files[2], false, &ctx);
    assert_eq!(tab_names(&w), ["(no name)", "Two", "*Three"]);
    // A double click on the tab keeps it.
    w.frame(vec![]);
    let at = w.text_position("Three");
    for _ in 0..2 {
        w.button(at, LEFT, true);
        w.button(at, LEFT, false);
    }
    w.app.open_file(&files[3], false, &ctx);
    assert_eq!(tab_names(&w), ["(no name)", "Two", "Three", "*Four"]);
    remove(&dir);
}

#[test]
fn closing_asks_about_each_tab_with_changes() {
    let dir = temporary("closing");
    let files = maps(&dir, &["One", "Two", "Three"]);
    let read = |i: usize| std::fs::read_to_string(&files[i]).unwrap();
    let before = [read(0), read(1), read(2)];
    let mut w = Window::new();
    for f in &files {
        w.load(f);
        w.editor().select_all();
        w.editor().move_selection(1, 1);
    }
    let ctx = w.ctx.clone();
    let id = w.app.tabs.active().unwrap().id;
    w.app.request(Next::CloseTab(id), &ctx);
    w.frame(vec![]);
    click_text(&mut w, "Discard changes");
    assert_eq!(tab_names(&w), ["(no name)", "One", "*Two"]);
    assert_eq!(read(2), before[2]);

    w.app.request(Next::Quit, &ctx);
    w.frame(vec![]);
    click_text(&mut w, "Discard changes");
    assert_eq!(tab_names(&w), ["(no name)", "*One", "Two"], "goes on with the next one");
    // After a cancel, it asks about both again.
    click_text(&mut w, "Cancel");
    assert!(!w.app.quitting && w.app.has_changes());
    w.app.request(Next::Quit, &ctx);
    w.frame(vec![]);
    click_text(&mut w, "Save");
    w.frame(vec![]);
    assert!(!w.app.quitting && matches!(w.app.dialog, Dialog::Unsaved(Next::Quit)));
    click_text(&mut w, "Discard changes");
    assert!(w.app.quitting);
    assert_eq!((read(0) == before[0], read(1) == before[1]), (false, true));
    remove(&dir);
}

#[test]
fn staged_changes_belong_to_their_tab() {
    let dir = temporary("staged-tabs");
    let files = maps(&dir, &["One", "Two"]);
    let mut w = Window::new();
    files.iter().for_each(|f| w.load(f));
    w.key(NONE, Key::F4);
    w.frame(vec![]);
    let field = w.last_text_position("Difficulty name") + egui::vec2(150.0, 0.0);
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    w.frame(vec![Event::Text("New ".into())]);
    // What is being typed stays in this tab.
    w.key(Modifiers::CTRL, Key::Tab);
    w.frame(vec![]);
    assert_eq!(tab_names(&w), ["*(no name)", "One", "Two"]);
    assert!(!w.app.tab.setup.open && w.app.has_changes());
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
    assert!(w.app.tab.setup.open && w.app.tab.setup.is_staged());
    remove(&dir);
}

#[test]
fn tabs_come_back_at_the_next_start() {
    let dir = temporary("session-app");
    let files = maps(&dir, &["One", "Two", "Three"]);
    let start = |path: Option<&Path>| {
        let mut app = App::with_renderer(None);
        app.session_file = Some(dir.join("state/session"));
        app.recovery_folder = Some(dir.join("copies"));
        let ctx = egui::Context::default();
        app.restore_tabs(path, &ctx);
        let size = egui::vec2(1200.0, 800.0);
        let cursor = egui::CursorIcon::Default;
        Window { app, ctx, modifiers: NONE, time: 0.0, size, cursor }
    };
    let mut w = start(None);
    assert!(w.app.tabs.is_empty());
    files.iter().for_each(|f| w.load(f));
    w.editor().seek(1200.0);
    w.load(&files[1]);
    w.editor().seek(1400.0);
    w.app.save_session();

    std::fs::remove_file(&files[0]).unwrap();
    let mut w = start(None);
    assert_eq!(tab_names(&w), ["*Two", "Three"]);
    assert_eq!(w.editor().time, 1400.0);
    assert_eq!(w.app.tabs.unread(), 1, "only the active one is read");
    w.key(Modifiers::CTRL, Key::Tab);
    assert_eq!((w.app.tabs.unread(), w.editor().time), (0, 1200.0));

    // Both have changes when the editor stops.
    for _ in 0..2 {
        w.editor().select_all();
        w.editor().move_selection(3, 0);
        w.key(Modifiers::CTRL, Key::Tab);
    }
    w.key(Modifiers::CTRL, Key::Tab);
    assert_eq!(copies(&dir.join("copies")), 2, "copied when they are hidden");
    let mut w = start(Some(&files[2]));
    for _ in 0..2 {
        assert!(!w.editor().is_dirty());
        w.frame(vec![]);
        click_text(&mut w, "Restore");
    }
    assert!(matches!(w.app.dialog, Dialog::None));
    assert_eq!(w.app.tabs.names().len(), 2);
    for _ in 0..2 {
        assert!(w.editor().is_dirty());
        w.key(Modifiers::CTRL, Key::Tab);
    }
    remove(&dir);
}

#[test]
fn the_window_follows_the_layout_file() {
    use crate::layout::definition::{Defined, read};
    let definition = read();
    let (reference, minimum) = (definition.reference, definition.minimum);
    for (size, explorer, panel) in
        [(reference, true, false), (reference, true, true), (reference, false, false), (minimum, true, true)]
    {
        let mut w = Window::new();
        w.size = size;
        (w.app.settings.explorer_open, w.app.settings.panel_open) = (explorer, panel);
        w.frame(vec![]);
        w.frame(vec![]);
        let is_shown = |r: &&Defined| (r.id != "explorer" || explorer) && (r.id != "panel" || panel);
        let is_shown = |r: &&Defined| is_shown(r) && (r.parent != "explorer" || explorer);
        let shown: Vec<&Defined> = definition.regions.iter().filter(is_shown).collect();
        let ids: Vec<&str> = w.app.drawn.0.iter().map(|d| d.0).collect();
        assert_eq!(ids, shown.iter().map(|r| r.id.as_str()).collect::<Vec<_>>());
        if explorer {
            // Inside of another one, which has a margin.
            let get = |id| w.app.drawn.get(id).unwrap();
            let (outer, inner) = (get("explorer").shrink(2.0), get("difficulties"));
            let expected = outer.with_min_y(outer.bottom() - crate::layout::DIFFICULTIES.size);
            let apart = (inner.min - expected.min).length().max((inner.max - expected.max).length());
            // The line at the edge of the explorer is not part of it.
            assert!(apart < 1.5, "{inner} and not {expected}");
        }
        // The others share the window.
        let shown: Vec<&Defined> = shown.into_iter().filter(|r| r.parent.is_empty()).collect();
        let is_part = |id: &str| shown.iter().any(|r| r.id == id);
        let drawn: Vec<_> = w.app.drawn.0.iter().filter(|d| is_part(d.0)).copied().collect();
        // Each takes its side of what the ones before left.
        let mut left = Rect::from_min_size(pos2(0.0, 0.0), size);
        for (region, (id, rect)) in shown.iter().zip(&drawn) {
            let mut expected = left;
            match region.dock.as_str() {
                "top" => (expected.max.y, left.min.y) = (left.min.y + region.size, left.min.y + region.size),
                "bottom" => {
                    (expected.min.y, left.max.y) = (left.max.y - region.size, left.max.y - region.size)
                }
                "left" => (expected.max.x, left.min.x) = (left.min.x + region.size, left.min.x + region.size),
                "right" => {
                    (expected.min.x, left.max.x) = (left.max.x - region.size, left.max.x - region.size)
                }
                dock => assert_eq!(dock, "fill"),
            }
            let apart = (rect.min - expected.min).length().max((rect.max - expected.max).length());
            assert!(apart < 1.0, "{id} at {size}: {rect} and not {expected}");
        }
        // What the file lists is there.
        for text in ["File", "Edit", "View", "Song setup", "Timing", "Settings"] {
            let at = w.text_position(text);
            let menu = w.app.drawn.get("menu").unwrap();
            assert!((at.y - menu.center().y).abs() < 1.5, "{text} is not in the middle: {at} in {menu}");
        }
        let status = w.app.drawn.get("status").unwrap();
        for text in ["1/4", "4", "1.00x", "SV 1.00x", "150 BPM", "4/4", "Soft 1", "60%"] {
            assert!(w.text_positions(text).iter().any(|at| status.contains(*at)), "{text} at {size}");
        }
        let title = w.text_position(" -  []");
        assert!((title.x - size.x / 2.0).abs() < 3.0, "{title} at {size}");
        for item in definition.regions.iter().find(|r| r.id == "toggles").unwrap().items.iter() {
            if item != "|" {
                // Without the shortcut, which is one letter.
                let name = item.rsplit_once(' ').filter(|p| p.1.len() == 1).map_or(item.as_str(), |p| p.0);
                let at = w.text_position(name);
                assert!(w.app.drawn.get("toggles").unwrap().contains(at), "{name} at {size}");
            }
        }
    }
}

#[test]
fn the_explorer_opens_files_and_its_wheel_does_not_move_the_song() {
    let dir = temporary("explorer-app");
    let song = dir.join("Songs/1 A - Song");
    std::fs::create_dir_all(&song).unwrap();
    let files = maps(&song, &["One", "Two"]);
    std::fs::write(song.join("notes.txt"), "first line\nsecond").unwrap();
    std::fs::write(
        song.join("taiko.osu"),
        "osu file format v14\n[General]\nMode: 1\n[Metadata]\nVersion:Oni\n",
    )
    .unwrap();
    let mut w = Window::new();
    w.app.explorer = Explorer::new(Some(dir.join("Songs")));
    click_text(&mut w, "A - Song");
    click_text(&mut w, "One");
    assert_eq!(tab_names(&w), ["(no name)", "*One"]);
    click_text(&mut w, "Two");
    assert_eq!(tab_names(&w), ["(no name)", "*Two"], "one click only shows it");
    let at = w.text_position("One");
    for _ in 0..2 {
        w.button(at, LEFT, true);
        w.button(at, LEFT, false);
    }
    click_text(&mut w, "Two");
    assert_eq!(tab_names(&w), ["(no name)", "One", "*Two"]);

    let time = w.editor().time;
    w.frame(vec![Event::PointerMoved(at)]);
    w.wheel(-1.0);
    assert_eq!(w.editor().time, time);
    let over = w.at(256, 192);
    w.frame(vec![Event::PointerMoved(over)]);
    w.wheel(-1.0);
    assert_ne!(w.editor().time, time);

    click_text(&mut w, "notes.txt");
    assert_eq!(tab_names(&w), ["(no name)", "One", "*notes.txt"]);
    assert!(w.has_text("first line\nsecond"));
    assert!(w.app.tab.editor.is_none());
    // Shortcuts for maps do nothing here.
    w.key(Modifiers::CTRL, Key::A);
    w.key(Modifiers::CTRL, Key::S);
    click_text(&mut w, "Oni");
    assert_eq!(tab_names(&w), ["(no name)", "One", "*Oni (text)"]);
    assert!(w.app.message.starts_with("Maps of other game modes"));
    assert!(w.has_text("osu file format v14\n[General]\nMode: 1\n[Metadata]\nVersion:Oni\n"));

    // The text of an open map has its own tab.
    w.load(&files[0]);
    w.app.run(Action::ShowText, &w.ctx.clone());
    w.frame(vec![]);
    w.frame(vec![]);
    assert_eq!(tab_names(&w), ["(no name)", "One", "*One (text)", "Oni (text)"]);
    w.key(Modifiers::CTRL, Key::F4);
    w.frame(vec![]);
    assert_eq!(tab_names(&w).len(), 3);
    // The menu of a tab opens the text too.
    let tab = w.text_position("One");
    let tabs = w.app.drawn.get("tabs").unwrap();
    let tab = w.text_positions("One").into_iter().find(|at| tabs.contains(*at)).unwrap_or(tab);
    w.button(tab, RIGHT, true);
    w.button(tab, RIGHT, false);
    w.frame(vec![]);
    click_text(&mut w, "Open as text");
    w.frame(vec![]);
    assert_eq!(w.app.tabs.active().unwrap().name, "One (text)");
    w.key(Modifiers::CTRL, Key::F4);
    w.frame(vec![]);
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::E);
    w.frame(vec![]);
    assert!(w.app.drawn.get("explorer").is_none());
    remove(&dir);
}

#[test]
fn aimod_finds_problems_and_goes_to_them() {
    use osu_core::editor::aimod::Check;
    let dir = temporary("aimod-app");
    let files = maps(&dir, &["One"]);
    let mut w = Window::new();
    w.load(&files[0]);
    let wait = |w: &mut Window| {
        for _ in 0..500 {
            w.frame(vec![]);
            if !w.app.aimod.is_busy() {
                return;
            }
            // The files are read by a thread.
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("still busy");
    };
    wait(&mut w);
    let found = w.app.aimod.found();
    assert!(found.contains(&Check::NoBackground) && !found.contains(&Check::Unsnapped), "{found:?}");
    let id = w.editor().map().objects[1].id;
    w.editor().select_only(id);
    w.editor().shift_selection_time(13);
    w.editor().clear_selection();
    w.frame(vec![]);
    assert!(!w.app.aimod.found().contains(&Check::Unsnapped), "waits until nothing changes");
    w.time += 1.5;
    wait(&mut w);
    assert!(w.app.aimod.found().contains(&Check::Unsnapped));

    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::A);
    w.frame(vec![]);
    let (count, _) = w.app.aimod.count(&w.app.settings);
    w.text_position(&format!("AiMod ({count})"));
    // The badge in the bar at the top.
    let badges = w.text_positions(&count.to_string());
    assert!(badges.iter().any(|at| w.app.drawn.get("menu").unwrap().contains(*at)));
    click_text(&mut w, "Object isn't snapped!");
    assert_eq!((w.editor().time, w.editor().selection().len()), (1213.0, 1));
    // A kind of message can be hidden.
    let (before, _) = w.app.aimod.count(&w.app.settings);
    let at = w.text_position("Object isn't snapped!");
    w.button(at, RIGHT, true);
    w.button(at, RIGHT, false);
    w.frame(vec![]);
    click_text(&mut w, "Hide this kind of message");
    assert_eq!(w.app.aimod.count(&w.app.settings).0, before - 1);
    w.text_position("1 kind hidden");
    remove(&dir);
}

#[test]
fn saves_add_versions_that_can_be_restored() {
    let dir = temporary("history-app");
    let files = maps(&dir, &["One"]);
    let first = std::fs::read_to_string(&files[0]).unwrap();
    let mut w = Window::new();
    w.app.history_folder = Some(dir.join("history"));
    w.load(&files[0]);
    w.editor().select_all();
    w.editor().move_selection(1, 0);
    w.key(Modifiers::CTRL, Key::S);
    assert_eq!(w.app.message, "Saved.");
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::H);
    w.frame(vec![]);
    assert_eq!(w.app.history.log().unwrap().versions.len(), 2);
    click_text(&mut w, "First version");
    w.text_position("Since then: 2 objects moved");
    click_text(&mut w, "Restore");
    let time = |w: &mut Window| w.editor().map().serialize();
    assert_eq!(time(&mut w).lines().last(), first.lines().last());
    assert!(w.editor().is_dirty());
    w.key(Modifiers::CTRL, Key::Z);
    assert!(!w.editor().is_dirty());
    remove(&dir);
}

#[test]
fn images_and_sounds_are_shown_in_tabs() {
    let dir = temporary("files-app");
    image::RgbImage::new(40, 30).save(dir.join("a.png")).unwrap();
    // A second of silence.
    let data = vec![0_u8; 16_000];
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + data.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(8000_u32.to_le_bytes());
    wav.extend(16_000_u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend((data.len() as u32).to_le_bytes());
    wav.extend(&data);
    std::fs::write(dir.join("b.wav"), wav).unwrap();
    let mut w = Window::new();
    w.load(&dir.join("a.png"));
    let wait_for = |text: &str, w: &mut Window| {
        for _ in 0..500 {
            w.frame(vec![]);
            if w.has_text(text) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        w.text_position(text);
    };
    wait_for("40 x 30 pixels, shown at 100%", &mut w);
    w.load(&dir.join("b.wav"));
    wait_for("00:00:000 / 00:01:000", &mut w);
    // Drawn from another thread.
    for _ in 0..500 {
        if w.app.tabs.active_file().unwrap().audio().unwrap().has_wave() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        w.frame(vec![]);
    }
    assert!(w.app.tabs.active_file().unwrap().audio().unwrap().has_wave());
    w.key(NONE, Key::V);
    w.text_position("00:01:000 / 00:01:000");
    w.key(NONE, Key::ArrowLeft);
    w.text_position("00:00:000 / 00:01:000");
    remove(&dir);
}

#[test]
fn a_skin_changes_the_look_and_the_combo_colours() {
    let dir = temporary("skin-app");
    std::fs::create_dir_all(dir.join("Pink")).unwrap();
    std::fs::write(dir.join("Pink/skin.ini"), "[Colours]\nCombo1: 1,2,3\nCombo2: 4,5,6\n").unwrap();
    image::RgbaImage::from_pixel(128, 128, image::Rgba([255, 0, 0, 255]))
        .save(dir.join("Pink/hitcircle.png"))
        .unwrap();
    let mut w = Window::new();
    let images = |w: &mut Window| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), w.size)),
            time: Some(w.time),
            ..Default::default()
        };
        let app = &mut w.app;
        let mut output = w.ctx.run_ui(input, |ui| app.window(ui));
        output.textures_delta.clear();
        let is_image = |s: &&egui::epaint::ClippedShape| matches!(&s.shape, egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default());
        output.shapes.iter().filter(is_image).count()
    };
    let own = w.editor().colour(Default::default());
    assert_eq!(images(&mut w), 0);
    w.app.skin = Skin::open(&dir.join("Pink"));
    w.app.tab.editor.as_mut().unwrap().skin_colours = w.app.skin.as_ref().unwrap().combo_colours().to_vec();
    assert_eq!(images(&mut w), 2, "both circles");
    let combo = w.editor().objects().next().unwrap().1.combo;
    // As in maps, the first combo has the second colour.
    assert_eq!(w.editor().colour(combo), [4, 5, 6]);
    assert_ne!(own, [1, 2, 3]);
    remove(&dir);
}

#[test]
fn objects_keep_their_beats_in_another_map() {
    let dir = temporary("paste-app");
    let file = dir.join("fast.osu");
    let map =
        "osu file format v14\n\n[Difficulty]\nSliderMultiplier:1\n\n[TimingPoints]\n0,200,4,2,1,60,1,0\n";
    std::fs::write(&file, map).unwrap();
    let mut w = Window::new();
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Copy]);
    w.load(&file);
    w.editor().seek(1000.0);
    w.paste("x");
    let times: Vec<i32> = w.editor().map().objects.iter().map(|o| o.time).collect();
    assert_eq!(times, [1000, 1100], "half a beat");
    remove(&dir);
}

#[test]
fn the_wheel_over_a_window_does_not_move_the_song() {
    let mut w = Window::new();
    let over = w.app.playfield_area.min + egui::vec2(60.0, 200.0);
    w.frame(vec![Event::PointerMoved(over)]);
    w.wheel(-1.0);
    let before = w.editor().time;
    assert!(before > 0.0);
    w.app.settings_window.open = true;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w.wheel(-1.0);
    assert_eq!(w.editor().time, before);
    let beside = w.app.playfield_area.max - egui::vec2(20.0, 20.0);
    w.frame(vec![Event::PointerMoved(beside)]);
    w.wheel(-1.0);
    assert!(w.editor().time > before, "beside the window it still does");
}

#[test]
fn new_objects_snap_to_those_nearby() {
    let mut w = Window::new();
    w.editor().place_slider(Point::new(101, 303), &[Point::new(201, 303)], 1000, false);
    w.editor().time = 1100.0;
    w.key(NONE, Key::Num2);
    w.click(204, 299, LEFT);
    assert!(w.lines().iter().any(|l| l.starts_with("201,303,1100,")), "slider end: {:?}", w.lines());
    w.key(Modifiers::CTRL, Key::Z);
    w.click(105, 300, LEFT);
    assert!(w.lines().iter().any(|l| l.starts_with("101,303,1100,")), "slider head: {:?}", w.lines());
    w.key(Modifiers::CTRL, Key::Z);
    w.click(110, 303, LEFT);
    assert!(
        w.lines().iter().any(|l| l.starts_with("108,304,1100,") || l.starts_with("112,304,1100,")),
        "{:?}",
        w.lines()
    );
}

#[test]
fn the_difficulties_are_switched_with_the_keyboard() {
    let dir = temporary("difficulties");
    let files = maps(&dir, &["Hard", "Easy", "Normal"]);
    let taiko = "osu file format v14\n[General]\nMode: 1\n[Metadata]\nVersion:Oni\n";
    std::fs::write(dir.join("taiko.osu"), taiko).unwrap();
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    // Without a mapset, one has to be found first.
    w.app.settings.explorer_open = false;
    w.key(Modifiers::CTRL, Key::O);
    w.frame(vec![]);
    assert!(w.app.settings.explorer_open && !difficulties::is_focused(&ctx));
    ctx.memory_mut(|m| m.stop_text_input());

    w.load(&files[1]);
    w.editor().seek(1200.0);
    (w.app.settings.explorer_open, w.app.settings.difficulties_open) = (false, false);
    w.frame(vec![]);
    w.key(Modifiers::CTRL, Key::O);
    w.frame(vec![]);
    assert!(w.app.settings.explorer_open && w.app.settings.difficulties_open);
    assert!(difficulties::is_focused(&ctx) && matches!(w.app.dialog, Dialog::None));
    assert_eq!(w.app.difficulties.names(), ["Easy", "Hard", "Normal"]);
    text_in(&mut w, "difficulties", "DIFFICULTIES (3)");

    let press = |w: &mut Window, key| {
        w.key(NONE, key);
        w.frame(vec![]);
        w.app.tabs.active().unwrap().name.clone()
    };
    assert_eq!(press(&mut w, Key::ArrowDown), "Hard");
    assert_eq!(w.editor().time, 1200.0, "the keys do not seek, and the time stays");
    assert_eq!(press(&mut w, Key::ArrowDown), "Normal");
    assert_eq!(press(&mut w, Key::ArrowDown), "Normal", "the last one");
    assert_eq!(tab_names(&w), ["(no name)", "Easy", "*Normal"], "the preview tab is replaced");
    assert_eq!(press(&mut w, Key::ArrowUp), "Hard");
    // Other keys do what they always do.
    let time = w.editor().time;
    press(&mut w, Key::ArrowRight);
    assert!(w.editor().time > time && difficulties::is_focused(&ctx));
    // Enter keeps the tab, and gives the keys back.
    assert_eq!(press(&mut w, Key::Enter), "Hard");
    assert!(!difficulties::is_focused(&ctx) && !w.app.tabs.active().unwrap().preview);
    press(&mut w, Key::ArrowDown);
    assert_eq!(w.app.tabs.active().unwrap().name, "Hard");
    assert_ne!(w.editor().time, 1200.0);

    // Esc only gives the keys back.
    w.editor().select_all();
    w.key(Modifiers::CTRL, Key::O);
    w.frame(vec![]);
    assert!(difficulties::is_focused(&ctx));
    press(&mut w, Key::Escape);
    assert!(!difficulties::is_focused(&ctx) && w.editor().selection().len() == 2);

    let at = text_in(&mut w, "difficulties", "Normal");
    click_at(&mut w, at);
    assert_eq!(tab_names(&w), ["(no name)", "Easy", "Hard", "*Normal"]);
    // A click on the title folds the list.
    let title = text_in(&mut w, "difficulties", "DIFFICULTIES (3)");
    click_at(&mut w, title);
    assert_eq!(w.app.drawn.get("difficulties").unwrap().height(), difficulties::TITLE);
    text_in(&mut w, "difficulties", "DIFFICULTIES (3)");
    remove(&dir);
}

#[test]
fn an_added_hitsound_is_played() {
    let dir = temporary("additions");
    let files = maps(&dir, &["One"]);
    // The map uses custom set 1 of the soft sounds, at 60%.
    std::fs::write(dir.join("soft-hitwhistle.wav"), song()).unwrap();
    let mut w = Window::new();
    w.load(&files[0]);
    w.frame(vec![]);
    let heard = |w: &mut Window| std::mem::take(&mut w.app.feedback.samples);
    let volume = 0.6 * w.app.settings.volume().effects;
    w.key(NONE, Key::W);
    assert_eq!(heard(&mut w), [volume], "without a selection");
    w.key(NONE, Key::W);
    assert_eq!(heard(&mut w), [], "it was removed");
    w.editor().select_all();
    let at = w.text_position("Whistle");
    click_at(&mut w, at);
    assert_eq!(heard(&mut w), [volume], "once for the whole selection");
    w.key(NONE, Key::W);
    w.app.settings.play_additions = false;
    w.key(NONE, Key::W);
    assert_eq!(heard(&mut w), []);
    remove(&dir);
}

fn double_click(w: &mut Window, at: Pos2) {
    for _ in 0..2 {
        w.button(at, LEFT, true);
        w.button(at, LEFT, false);
    }
    w.frame(vec![]);
}

/// Replaces what is in the field that has the keys.
fn type_over(w: &mut Window, text: &str) {
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Text(text.into())]);
    w.key(NONE, Key::Enter);
    w.frame(vec![]);
    w.time += 1.0;
}

#[test]
fn timing_lines_are_changed_in_the_panel() {
    let mut w = Window::new();
    w.app.run(Action::TimingLines, &w.ctx.clone());
    w.editor().seek(1000.0);
    w.frame(vec![]);
    let at = text_in(&mut w, "panel", "Add green line");
    click_at(&mut w, at);
    assert_eq!(timing_lines(&mut w), [START, "1000,-100,4,2,1,60,0,0"]);
    let change = |w: &mut Window, value: &str, new: &str| {
        let at = text_in(w, "panel", value);
        double_click(w, at);
        type_over(w, new);
        timing_lines(w)
    };
    assert_eq!(change(&mut w, "x1.00", "1.25")[1], "1000,-80,4,2,1,60,0,0");
    assert_eq!(change(&mut w, "150.000", "200")[0], "0,300,4,2,1,60,1,0");
    assert_eq!(change(&mut w, "00:01:000", "1200")[1], "1200,-80,4,2,1,60,0,0");
    assert_eq!(change(&mut w, "S:C1", "d2")[0], "0,300,4,3,2,60,1,0");
    assert_eq!(w.lines().len(), 2);
    // Each was one step.
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(timing_lines(&mut w)[0], "0,300,4,2,1,60,1,0");

    // Kiai has no field. It is right of the volume.
    let kiai = text_in(&mut w, "panel", "x1.25") + egui::vec2(215.0, 0.0);
    double_click(&mut w, kiai);
    assert_eq!(timing_lines(&mut w)[1], "1200,-80,4,2,1,60,0,1");
    w.time += 1.0;
    // Esc keeps the value, and does nothing else.
    w.editor().select_all();
    let at = text_in(&mut w, "panel", "x1.25");
    double_click(&mut w, at);
    w.frame(vec![Event::Text("3".into())]);
    w.key(NONE, Key::Escape);
    w.frame(vec![]);
    assert_eq!(timing_lines(&mut w)[1], "1200,-80,4,2,1,60,0,1");
    assert_eq!(w.editor().selection().len(), 2);
    w.time += 1.0;
    // What is out of range is refused, and stays open to be corrected.
    let at = text_in(&mut w, "panel", "x1.25");
    double_click(&mut w, at);
    type_over(&mut w, "99");
    assert!(w.app.tab.timing_panel.is_editing());
    type_over(&mut w, "2");
    assert_eq!(timing_lines(&mut w)[1], "1200,-50,4,2,1,60,0,1");

    // The dot goes to the line.
    let dot = text_in(&mut w, "panel", "x2.00") - egui::vec2(105.0, 0.0);
    w.editor().seek(0.0);
    click_at(&mut w, dot);
    assert_eq!(w.editor().time, 1200.0);
    // The timing window comes first if it has staged changes.
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::P);
    click_text(&mut w, "Kiai time");
    let before = timing_lines(&mut w);
    assert_eq!(change(&mut w, "200.000", "100"), before);
    assert!(w.app.notice.text.contains("timing window first"), "{}", w.app.notice.text);
}

#[test]
fn values_in_the_timing_window_are_typed_and_staged() {
    let mut w = window_with_staged_line();
    let at = w.last_text_position("x1.00");
    double_click(&mut w, at);
    type_over(&mut w, "0.5");
    let at = w.last_text_position("60%");
    double_click(&mut w, at);
    // Esc gives up the value, and the window stays.
    w.key(NONE, Key::Escape);
    w.frame(vec![]);
    assert!(w.app.tab.timing.open && !w.app.tab.timing.is_editing());
    assert_eq!(timing_lines(&mut w), [START], "nothing is applied yet");
    click_text(&mut w, "Apply");
    assert_eq!(timing_lines(&mut w), [START, "1000,-200,4,2,1,60,0,0"]);
}

#[test]
fn song_setup_and_timing_can_be_attached() {
    let mut w = Window::new();
    w.app.settings.attach_windows = true;
    w.key(NONE, Key::F6);
    w.frame(vec![]);
    text_in(&mut w, "panel", "Keep objects on their beats");
    assert!(!w.app.has_popup());
    // Another tab hides it, and the key brings it back.
    w.key(NONE, Key::F4);
    w.frame(vec![]);
    text_in(&mut w, "panel", "Romanised artist");
    w.key(NONE, Key::F6);
    w.frame(vec![]);
    let at = text_in(&mut w, "panel", "150.000");
    double_click(&mut w, at);
    type_over(&mut w, "100");
    assert!(w.app.tab.timing.is_staged());
    w.key(NONE, Key::F6);
    assert!(matches!(w.app.dialog, Dialog::Staged(Staged::Timing, None)));
    w.frame(vec![]);
    click_text(&mut w, "Apply changes");
    assert_eq!(timing_lines(&mut w), ["0,600,4,2,1,60,1,0"]);
    assert!(!w.app.tab.timing.open);
    w.frame(vec![]);
    assert!(w.app.drawn.get("panel").is_none());
    // A new line shows it again.
    w.editor().seek(1000.0);
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::P);
    w.frame(vec![]);
    text_in(&mut w, "panel", "Velocity");
}

#[test]
fn ctrl_w_asks_before_closing_a_tab_with_changes() {
    let mut w = Window::new();
    w.key(Modifiers::CTRL, Key::A);
    w.key(NONE, Key::W);
    w.key(Modifiers::CTRL, Key::W);
    assert!(matches!(w.app.dialog, Dialog::Unsaved(_)));
    w.key(NONE, Key::Escape);
    assert_eq!(w.app.tabs.list.len(), 1);
    w.editor().undo();
    w.key(Modifiers::CTRL, Key::W);
    assert!(w.app.tabs.list.is_empty());
}

#[test]
fn the_cursor_shows_where_a_slider_can_be_repeated() {
    let mut w = window_with_slider();
    w.editor().select_in_time(0.0, 1.0, false);
    // Beyond the other objects.
    w.editor().place_slider(Point::new(100, 300), &[Point::new(200, 300)], 3000, false);
    w.editor().time = 3000.0;
    let at = |w: &Window, ms: f32| w.app.timeline_area.center() + egui::vec2(ms * w.app.zoom, 0.0);
    let (end, middle) = (at(&w, 400.0), at(&w, 200.0));
    w.frame(vec![Event::PointerMoved(end)]);
    w.frame(vec![]);
    assert_eq!(w.cursor, egui::CursorIcon::ResizeHorizontal);
    w.frame(vec![Event::PointerMoved(middle)]);
    w.frame(vec![]);
    assert_eq!(w.cursor, egui::CursorIcon::Default);
    w.key(NONE, Key::L);
    w.frame(vec![Event::PointerMoved(end)]);
    w.frame(vec![]);
    assert_eq!(w.cursor, egui::CursorIcon::Default, "locked");
}

#[test]
fn a_click_on_the_time_copies_it() {
    let mut w = Window::new();
    w.editor().time = 1200.0;
    w.frame(vec![]);
    // The status bar can show the same time.
    let at = w.last_text_position("00:01:200");
    let before = w.app.seek_area;
    w.frame(vec![Event::PointerMoved(at)]);
    w.frame(vec![]);
    assert_eq!(w.app.seek_area, before, "the mouse does not move the seek bar");
    w.button(at, LEFT, true);
    w.frame(vec![]);
    assert_eq!(w.app.seek_area, before, "nor does a press");
    w.button(at, LEFT, false);
    assert_eq!(w.app.message, "Copied 00:01:200.");
}

#[test]
fn the_word_in_breaks_moves_with_the_timeline() {
    let mut w = Window::new();
    w.load_text("[Events]\n2,2000,60000\n");
    w.app.zoom = 0.3;
    w.editor().time = 20_000.0;
    let before = w.text_positions("Break");
    w.editor().time = 20_100.0;
    let after = w.text_positions("Break");
    assert!(before.len() > 2);
    assert!((before[1].x - after[1].x - 30.0).abs() < 1.0, "{before:?} {after:?}");
}

#[test]
fn dragged_objects_snap_to_those_nearby() {
    let mut w = Window::new();
    w.editor().fade_out = 1000.0;
    w.editor().time = 1200.0;
    // To 7 pixels beside the first circle.
    w.drag_field((200, 200), (106, 104));
    assert!(w.lines()[1].starts_with("100,100,1200,"), "{:?}", w.lines());
    // Further away, the grid counts.
    w.drag_field((100, 100), (100, 113));
    assert!(!w.lines().iter().all(|l| l.starts_with("100,100,")), "{:?}", w.lines());
    w.editor().undo();
    w.editor().undo();
    w.editor().snap_reach = 0.0;
    w.drag_field((200, 200), (106, 104));
    assert!(!w.lines()[1].starts_with("100,100,"), "turned off: {:?}", w.lines());
}

#[test]
fn selected_objects_are_outlined_at_any_time() {
    let mut w = Window::new();
    w.editor().place_slider(Point::new(100, 300), &[Point::new(200, 300)], 2000, false);
    w.editor().time = 30_000.0;
    // Eight-sided rings: 16 corners each.
    let rings = |w: &mut Window| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), w.size)),
            time: Some(w.time),
            ..Default::default()
        };
        let app = &mut w.app;
        let mut output = w.ctx.run_ui(input, |ui| app.window(ui));
        output.textures_delta.clear();
        let shapes = output.shapes.iter();
        let corners = |s: &egui::epaint::ClippedShape| match &s.shape {
            egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => m.vertices.len(),
            _ => 0,
        };
        shapes.map(corners).sum::<usize>() / 16
    };
    w.editor().select_in_time(0.0, 1.0, false);
    assert_eq!(rings(&mut w), 0);
    w.key(Modifiers::CTRL, Key::A);
    assert_eq!(rings(&mut w), 4, "two circles, and the head and end of the slider");
    w.editor().time = 1000.0;
    assert_eq!(rings(&mut w), 2, "visible ones have their own outline");
}

#[test]
fn saving_shows_a_banner_for_a_moment() {
    let dir = temporary("banner");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("map.osu");
    std::fs::write(&file, MAP).unwrap();
    let mut w = Window::new();
    w.load(&file);
    assert!(!w.has_text("Beatmap saved"));
    w.key(Modifiers::CTRL, Key::S);
    let at = w.text_position("Beatmap saved");
    assert!(at.distance(w.app.playfield_area.center()) < 2.0);
    // It is not in the way.
    w.editor().time = 3000.0;
    w.key(NONE, Key::Num2);
    let before = w.lines().len();
    w.click(256, 192, LEFT);
    assert_eq!(w.lines().len(), before + 1);
    w.time += 1.2;
    assert!(w.has_text("Beatmap saved"), "fading");
    w.time += 1.0;
    w.frame(vec![]);
    assert!(!w.has_text("Beatmap saved"));
    assert!(w.app.banner.is_none());
    remove(&dir);
}

/// A dialog that shows a folder.
fn choose_image(folder: &Path) -> Dialog {
    Dialog::Open(OpenDialog::at(open_dialog::Kind::Image, folder.into()))
}

/// The folder that the open dialog shows.
fn open_folder(w: &Window) -> &Path {
    let Dialog::Open(dialog) = &w.app.dialog else { panic!("not open") };
    dialog.folder()
}

#[test]
fn the_open_dialog_has_two_sections() {
    let dir = temporary("open-sections");
    for folder in ["one", "two", "two/inner"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    std::fs::write(dir.join("two/a.osu"), MAP).unwrap();
    for name in ["two/a.jpg", "two/b.jpg"] {
        std::fs::write(dir.join(name), b"\xff\xd8\xff").unwrap();
    }
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    w.app.open_file(&dir.join("two/a.osu"), false, &ctx);
    let keys = |w: &mut Window, keys: &[Key]| {
        for key in keys {
            w.key(NONE, *key);
            w.frame(vec![]);
        }
    };
    w.app.dialog = choose_image(&dir.join("two"));
    w.frame(vec![]);
    // From the folder in it to the first file.
    keys(&mut w, &[Key::ArrowDown]);
    let list = ctx.memory(|m| m.focused());
    // Right does nothing on a file.
    keys(&mut w, &[Key::ArrowRight]);
    assert_eq!(open_folder(&w), dir.join("two"));
    // Going out marks the folder that it came from, so going in returns to it.
    keys(&mut w, &[Key::ArrowLeft]);
    assert_eq!(open_folder(&w), dir);
    keys(&mut w, &[Key::ArrowRight]);
    assert_eq!(open_folder(&w), dir.join("two"));
    keys(&mut w, &[Key::ArrowLeft, Key::ArrowUp, Key::ArrowRight]);
    assert_eq!(open_folder(&w), dir.join("one"));
    keys(&mut w, &[Key::ArrowLeft]);
    assert_eq!(ctx.memory(|m| m.focused()), list);

    // In the search, the arrows move the cursor: "tw" becomes "two" after Left and Right.
    keys(&mut w, &[Key::Tab]);
    let search = ctx.memory(|m| m.focused());
    assert_ne!(search, list);
    w.frame(vec![Event::Text("wo".into())]);
    keys(&mut w, &[Key::ArrowLeft, Key::ArrowLeft]);
    w.frame(vec![Event::Text("t".into())]);
    keys(&mut w, &[Key::ArrowDown, Key::ArrowUp, Key::ArrowRight]);
    assert_eq!(open_folder(&w), dir, "the arrows do not leave the folder");
    assert_eq!(ctx.memory(|m| m.focused()), search);
    assert!(w.has_text("two/") && !w.has_text("one/"));
    // Shift+Tab switches too, and what was typed stays.
    w.key(Modifiers::SHIFT, Key::Tab);
    w.frame(vec![]);
    assert_eq!(ctx.memory(|m| m.focused()), list);
    assert!(!w.has_text("one/"));
    keys(&mut w, &[Key::Tab, Key::Enter]);
    assert_eq!(open_folder(&w), dir.join("two"));
    assert_eq!(ctx.memory(|m| m.focused()), list, "then the arrows choose a file");
    keys(&mut w, &[Key::ArrowDown, Key::ArrowDown, Key::Enter]);
    assert_eq!(w.editor().map().background(), Some("b.jpg"));
    remove(&dir);
}

#[test]
fn ctrl_k_goes_to_the_filter_of_the_explorer() {
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    let search = |w: &mut Window, text: &str| {
        w.key(Modifiers::CTRL, Key::K);
        w.frame(vec![Event::Text(text.into())]);
        w.frame(vec![]);
    };
    w.app.settings.explorer_open = false;
    w.frame(vec![]);
    assert!(w.app.drawn.get("explorer").is_none());
    search(&mut w, "first");
    assert!(w.app.settings.explorer_open && w.app.drawn.get("explorer").is_some());
    assert!(matches!(w.app.dialog, Dialog::None));
    assert_eq!(w.app.explorer.filter(), "first");
    // Pressed again, also from inside, it keeps the text and selects it.
    w.key(NONE, Key::Home);
    w.key(Modifiers::CTRL, Key::K);
    w.frame(vec![]);
    assert_eq!(w.app.explorer.filter(), "first");
    search(&mut w, "second");
    assert_eq!(w.app.explorer.filter(), "second");
    // From the playfield, with the explorer open.
    ctx.memory_mut(|m| m.stop_text_input());
    w.frame(vec![]);
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("third".into())]);
    w.frame(vec![]);
    assert_eq!(w.app.explorer.filter(), "third");
    // From a field of a window.
    ctx.memory_mut(|m| m.stop_text_input());
    w.key(NONE, Key::F4);
    w.frame(vec![]);
    w.key(NONE, Key::Tab);
    w.frame(vec![]);
    assert!(ctx.memory(|m| m.focused()).is_some());
    search(&mut w, "fourth");
    assert_eq!(w.app.explorer.filter(), "fourth");
    // The dialog keeps its keys.
    ctx.memory_mut(|m| m.stop_text_input());
    w.app.run(Action::Import, &ctx);
    w.frame(vec![]);
    w.key(Modifiers::CTRL, Key::K);
    assert!(matches!(w.app.dialog, Dialog::Open(_)));
    assert_eq!(w.app.explorer.filter(), "fourth");
}

#[test]
fn the_marked_file_is_always_in_view() {
    let dir = temporary("open-scroll");
    std::fs::create_dir_all(&dir).unwrap();
    let name = |i: usize| format!("{i:03}.jpg");
    for i in 0..150 {
        std::fs::write(dir.join(name(i)), MAP).unwrap();
    }
    let mut w = Window::new();
    w.app.dialog = choose_image(&dir);
    w.frame(vec![]);
    let check = |w: &mut Window, i: usize| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), w.size)),
            time: Some(w.time),
            ..Default::default()
        };
        let app = &mut w.app;
        let mut output = w.ctx.run_ui(input, |ui| app.window(ui));
        output.textures_delta.clear();
        let in_view = output.shapes.iter().any(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == name(i) => {
                s.clip_rect.contains_rect(Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => false,
        });
        assert!(in_view, "{} is out of view", name(i));
    };
    check(&mut w, 0);
    for i in 1..150 {
        w.key(NONE, Key::ArrowDown);
        check(&mut w, i);
    }
    for i in (0..149).rev() {
        w.key(NONE, Key::ArrowUp);
        check(&mut w, i);
    }
    remove(&dir);
}

#[test]
fn the_explorer_works_with_the_keyboard() {
    let dir = temporary("explorer-keys");
    for song in ["1 A - Night", "2 B - Night", "3 C - Other"] {
        let folder = dir.join("Songs").join(song);
        std::fs::create_dir_all(&folder).unwrap();
        maps(&folder, &["One", "Two"]);
    }
    let mut w = Window::new();
    w.app.explorer = Explorer::new(Some(dir.join("Songs")));
    let ctx = w.ctx.clone();
    let press = |w: &mut Window, key: Key| {
        w.key(NONE, key);
        w.frame(vec![]);
    };
    let time = w.editor().time;
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("night".into())]);
    w.frame(vec![]);
    let filter = ctx.memory(|m| m.focused());
    assert_eq!(w.app.explorer.names(), ["A - Night", "B - Night"], "a filter opens no folders");
    press(&mut w, Key::Tab);
    let list = ctx.memory(|m| m.focused());
    assert!(list.is_some() && list != filter);
    assert_eq!(w.app.explorer.marked(), "A - Night");
    press(&mut w, Key::ArrowUp);
    assert_eq!(w.app.explorer.marked(), "A - Night");
    for _ in 0..3 {
        press(&mut w, Key::ArrowDown);
    }
    assert_eq!(w.app.explorer.marked(), "B - Night", "it stops at the end");
    // Both keys open and close a folder.
    for key in [Key::Space, Key::Enter] {
        press(&mut w, key);
        assert_eq!(w.app.explorer.names(), ["A - Night", "B - Night", " One", " Two"]);
        press(&mut w, key);
        assert_eq!(w.app.explorer.names(), ["A - Night", "B - Night"]);
    }
    press(&mut w, Key::ArrowRight);
    press(&mut w, Key::ArrowDown);
    assert_eq!(w.app.explorer.marked(), "One");
    press(&mut w, Key::ArrowLeft);
    assert_eq!(w.app.explorer.marked(), "B - Night");
    press(&mut w, Key::ArrowLeft);
    assert_eq!(w.app.explorer.names(), ["A - Night", "B - Night"]);
    assert_eq!(ctx.memory(|m| m.focused()), list);
    assert!(!w.app.is_playing() && w.editor().time == time, "the map gets none of the keys");

    // Enter in the filter goes to the first result, whatever was marked, and opens nothing.
    w.key(Modifiers::SHIFT, Key::Tab);
    w.frame(vec![]);
    press(&mut w, Key::Enter);
    assert_eq!(ctx.memory(|m| m.focused()), list);
    assert_eq!(w.app.explorer.marked(), "A - Night");
    assert_eq!(w.app.explorer.names(), ["A - Night", "B - Night"]);
    press(&mut w, Key::ArrowDown);

    // Back to the filter, where Space is a letter again. What is marked stays.
    w.key(Modifiers::SHIFT, Key::Tab);
    w.frame(vec![]);
    assert_eq!(ctx.memory(|m| m.focused()), filter);
    assert_eq!(w.app.explorer.filter(), "night");
    press(&mut w, Key::Tab);
    assert_eq!(w.app.explorer.marked(), "B - Night");

    // Space only shows a file. Enter keeps it and leaves the list.
    press(&mut w, Key::Space);
    press(&mut w, Key::ArrowDown);
    press(&mut w, Key::Space);
    assert_eq!(tab_names(&w), ["(no name)", "*One"]);
    assert_eq!(ctx.memory(|m| m.focused()), list);
    press(&mut w, Key::ArrowDown);
    press(&mut w, Key::Enter);
    assert_eq!(tab_names(&w), ["(no name)", "One", "*Two"]);
    assert_eq!(ctx.memory(|m| m.focused()), None);
    assert!(!w.app.tabs.active().unwrap().preview);

    // A click elsewhere takes the keys away from the list.
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![]);
    press(&mut w, Key::Tab);
    assert_eq!(ctx.memory(|m| m.focused()), list);
    w.click(256, 192, LEFT);
    assert_eq!(ctx.memory(|m| m.focused()), None);
    remove(&dir);
}

#[test]
fn the_settings_are_in_sections() {
    let mut w = Window::new();
    w.size = egui::vec2(crate::layout::MINIMUM[0], crate::layout::MINIMUM[1]);
    w.app.settings_window.open = true;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let area = |w: &Window| w.ctx.memory(|m| m.area_rect(Popup::Settings.id())).unwrap();
    let before = area(&w);
    let sections = [
        (
            "Behaviour",
            vec!["Keep objects inside the playfield", "Snap to objects within", "Rewind while playing"],
        ),
        ("Appearance", vec!["Show the background image", "Background opacity", "Look from skin"]),
        ("Objects", vec!["Object fade out", "Object shadow: opacity", "Size of slider nodes"]),
        ("Audio", vec!["Song offset", "Hitsounds from skin", "Volume of clicks for changed values"]),
        ("Performance", vec!["Save power during playback"]),
        ("Folders", vec!["Songs folder", "Skins folder", "Choose…"]),
        ("Keybinds", vec!["Search by name or key", "Reset all to default", "Import .osz"]),
    ];
    assert_eq!(sections.each_ref().map(|s| s.0), Section::ALL.map(Section::name));
    for (name, _) in &sections {
        click_text(&mut w, name);
        w.frame(vec![]);
        for (other, settings) in &sections {
            for text in settings {
                assert_eq!(w.has_text(text), name == other, "{text} in {name}");
            }
        }
        assert_eq!(area(&w), before, "the window keeps its size and place");
    }
    // What is being typed counts when another section is clicked.
    click_text(&mut w, "Audio");
    w.frame(vec![]);
    let field = w.text_position(" ms");
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Text("23".into())]);
    click_text(&mut w, "Behaviour");
    assert_eq!(w.app.settings.song_offset, 23);
    // It opens where it was closed.
    click_text(&mut w, "Performance");
    w.key(NONE, Key::Escape);
    assert!(!w.app.settings_window.open);
    w.app.settings_window.open = true;
    w.frame(vec![]);
    w.frame(vec![]);
    assert!(w.has_text("Save power during playback"));
}

/// Where a text is shown in one of the regions.
fn text_in(w: &mut Window, region: &str, text: &str) -> Pos2 {
    let area = w.app.drawn.get(region).unwrap();
    let found = w.text_positions(text);
    found.into_iter().find(|at| area.contains(*at)).unwrap_or_else(|| panic!("{text} not in {region}"))
}

fn click_at(w: &mut Window, at: Pos2) {
    w.button(at, LEFT, true);
    w.button(at, LEFT, false);
    w.frame(vec![]);
    w.time += 1.0;
}

#[test]
fn the_speed_is_dragged_or_typed() {
    let mut w = Window::new();
    let number = text_in(&mut w, "seek", "100%");
    // The line ends just left of the number.
    let line = |percent: f32| {
        let right = number.x - 21.0 - 4.0 - 7.0;
        pos2(right - 98.0 * (200.0 - percent) / 175.0, number.y)
    };
    w.drag(line(100.0), line(58.0));
    assert_eq!(w.app.speed, 50, "it snaps");
    w.time += 1.0;
    w.modifiers = Modifiers::SHIFT;
    w.drag(line(50.0), line(141.0));
    w.modifiers = NONE;
    assert_eq!(w.app.speed, 140);
    w.time += 1.0;
    click_at(&mut w, line(500.0) - egui::vec2(180.0, 0.0));
    enter(&mut w, number, "33");
    assert_eq!(w.app.speed, 33);

    // Something that is not allowed is explained, and the field stays open.
    enter(&mut w, number, "300");
    assert_eq!(w.app.speed, 33);
    w.text_position("Enter a whole number from 25 to 200.");
    w.key(NONE, Key::Escape);
    w.frame(vec![]);
    text_in(&mut w, "seek", "33%");
    click_at(&mut w, number);
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Text("90".into())]);
    w.key(NONE, Key::Escape);
    w.frame(vec![]);
    assert_eq!(w.app.speed, 33, "Esc keeps the old one");
}

#[test]
fn the_status_bar_changes_the_editor() {
    let mut w = Window::new();
    let step = |at: Pos2, by: f32| at + egui::vec2(by, 0.0);
    let snap = text_in(&mut w, "status", "1/4");
    click_at(&mut w, step(snap, 25.0));
    assert_eq!(w.editor().divisor, 5);
    click_at(&mut w, step(snap, -25.0));
    click_at(&mut w, snap);
    click_text(&mut w, "1/16");
    assert_eq!(w.editor().divisor, 16);

    let grid = text_in(&mut w, "status", "4");
    click_at(&mut w, step(grid, 21.0));
    assert_eq!(w.editor().grid_size, 8);

    let spacing = text_in(&mut w, "status", "1.00x");
    click_at(&mut w, step(spacing, 31.0));
    assert_eq!(w.editor().spacing(), 1.1);
    enter(&mut w, spacing, "1.35x");
    assert_eq!(w.editor().spacing(), 1.35);
    enter(&mut w, spacing, "fast");
    w.text_position("Enter a number from 0.1 to 6.");
    assert_eq!(w.editor().spacing(), 1.35);
    assert_eq!(w.lines().len(), 2, "typing is no shortcut");
}

#[test]
fn the_status_bar_changes_timing_lines() {
    let mut w = Window::new();
    let velocity = text_in(&mut w, "status", "SV 1.00x");
    let type_text = |w: &mut Window, text: &str| {
        // As reported by a real keyboard.
        w.key(Modifiers::CTRL | Modifiers::COMMAND, Key::A);
        w.frame(vec![Event::Text(text.into())]);
    };
    w.editor().seek(1000.0);
    // Only a red line is there, so the velocity needs a new one.
    click_at(&mut w, velocity);
    w.text_position("No green line is in effect here");
    type_text(&mut w, "20");
    w.key(NONE, Key::Enter);
    w.text_position("Enter a number from 0.1 to 10.");
    assert_eq!(timing_lines(&mut w), [START]);
    type_text(&mut w, "2");
    w.key(NONE, Key::Enter);
    w.frame(vec![]);
    assert_eq!(timing_lines(&mut w), [START, "1000,-50,4,2,1,60,0,0"]);
    assert!(!w.has_text("Slider velocity"), "it is closed");

    // Later, Enter changes that line and Shift+Enter adds another one.
    w.editor().seek(1400.0);
    w.frame(vec![]);
    click_at(&mut w, velocity);
    type_text(&mut w, "1.25");
    w.key(NONE, Key::Enter);
    w.frame(vec![]);
    assert_eq!(timing_lines(&mut w)[1], "1000,-80,4,2,1,60,0,0");
    w.time += 1.0;
    let volume = text_in(&mut w, "status", "60%");
    click_at(&mut w, volume);
    type_text(&mut w, "30");
    w.key(Modifiers::SHIFT, Key::Enter);
    w.frame(vec![]);
    assert_eq!(timing_lines(&mut w)[1..], ["1000,-80,4,2,1,60,0,0", "1400,-80,4,2,1,30,0,0"]);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(timing_lines(&mut w).len(), 2, "one step");

    let set = text_in(&mut w, "status", "Soft 1");
    click_at(&mut w, set);
    click_text(&mut w, "Drum");
    let number = w.last_text_position("Custom set") + egui::vec2(85.0, 0.0);
    click_at(&mut w, number);
    type_text(&mut w, "12");
    click_text(&mut w, "Change this line");
    assert_eq!(timing_lines(&mut w)[1], "1000,-80,4,3,12,60,0,0");
    text_in(&mut w, "status", "Drum 12");
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(timing_lines(&mut w)[1], "1000,-80,4,2,1,60,0,0", "one step for both");
}

#[test]
fn staged_timing_is_safe_from_the_status_bar() {
    let mut w = window_with_staged_line();
    let before = timing_lines(&mut w);
    let volume = text_in(&mut w, "status", "60%");
    click_at(&mut w, volume);
    w.key(Modifiers::CTRL, Key::A);
    w.frame(vec![Event::Text("30".into())]);
    w.key(NONE, Key::Enter);
    w.frame(vec![]);
    assert_eq!(timing_lines(&mut w), before);
    assert!(w.app.message.starts_with("Apply or close"));
}

#[test]
fn the_open_dialog_is_large_after_a_small_one() {
    let dir = temporary("open-size");
    for i in 0..60 {
        std::fs::write(dir.join(format!("{i:02}.jpg")), "").unwrap();
    }
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    w.app.run(Action::NewDifficulty, &ctx);
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w.key(NONE, Key::Escape);
    w.app.dialog = choose_image(&dir);
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let (_, seen) = w.find_text("no such text");
    let rows = seen.iter().filter(|t| t.ends_with(".jpg") && t.len() == 6).count();
    assert!(rows > 12, "{rows} rows");
    remove(&dir);
}

/// Opens the page for the keys with a search, which leaves only a few commands.
fn window_with_keys(search: &str) -> Window {
    let mut w = Window::new();
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::O);
    assert!(w.app.settings_window.open);
    w.frame(vec![]);
    click_text(&mut w, "Keybinds");
    click_text(&mut w, "Search by name or key");
    w.frame(vec![Event::Text(search.into())]);
    w.frame(vec![]);
    w
}

#[test]
fn a_key_can_be_removed_and_reset() {
    let mut w = window_with_keys("last object");
    let place = w.last_text_position("V");
    w.button(place, PointerButton::Secondary, true);
    w.button(place, PointerButton::Secondary, false);
    w.frame(vec![]);
    assert!(w.has_text("These changes are not saved yet."));
    let end = |w: &mut Window| {
        w.editor().seek(1000.0);
        w.key(NONE, Key::V);
        w.editor().time != 1000.0
    };
    // Esc closes the window, but keeps what is staged. The search would get the key.
    w.key(NONE, Key::Escape);
    w.key(NONE, Key::Escape);
    assert!(!w.app.settings_window.open);
    assert!(end(&mut w), "nothing changes before it is saved");
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::O);
    w.frame(vec![]);
    click_text(&mut w, "Save keys");
    assert!(!end(&mut w));

    click_text(&mut w, "Reset all to default");
    click_text(&mut w, "Save keys");
    assert!(end(&mut w));
}

#[test]
fn keys_with_a_conflict_cannot_be_saved() {
    let mut w = window_with_keys("last object");
    let start = w.app.settings.keys.clone();
    let choose = |w: &mut Window, old: &str, modifiers, key| {
        click_text(w, old);
        assert!(w.has_text("Press keys…"));
        w.key(modifiers, key);
        w.frame(vec![]);
    };
    let objects = w.editor().map().objects.len();
    w.key(Modifiers::CTRL, Key::A);
    choose(&mut w, "V", NONE, Key::Delete);
    assert_eq!(w.editor().map().objects.len(), objects, "a key that is chosen does nothing else");
    assert!(w.has_text("Two commands have the same keys (red)."));
    click_text(&mut w, "Save keys");
    assert_eq!(w.app.settings.keys, start);
    // Esc only ends the choice.
    choose(&mut w, "Delete", NONE, Key::Escape);
    assert!(w.app.settings_window.open && w.has_text("Delete"));
    choose(&mut w, "Delete", Modifiers::SHIFT, Key::End);
    click_text(&mut w, "Save keys");
    assert_eq!(w.app.settings.keys.text(&Action::JumpToEnd), "Shift+End");
    w.editor().seek(1000.0);
    w.key(Modifiers::SHIFT, Key::End);
    assert_ne!(w.editor().time, 1000.0);
}

#[test]
fn a_package_is_imported_and_opened() {
    let dir = temporary("import-window");
    let songs = dir.join("Songs");
    std::fs::create_dir_all(dir.join("source")).unwrap();
    std::fs::create_dir_all(&songs).unwrap();
    maps(&dir.join("source"), &["One", "Two"]);
    crate::export::export(&dir.join("source"), &dir.join("7 A - B.osz")).unwrap();
    let mut w = Window::new();
    w.app.explorer = Explorer::new(Some(songs.clone()));
    let ctx = w.ctx.clone();
    let import = |w: &mut Window| {
        w.app.start_import(&dir.join("7 A - B.osz"), &ctx);
        for _ in 0..500 {
            w.frame(vec![]);
            if w.app.import.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("still importing");
    };
    import(&mut w);
    // It has no song, which is more important than that it was imported.
    assert!(w.app.message.contains("song cannot be played"));
    let map = songs.join("7 A - B/One.osu");
    assert_eq!(w.editor().path(), map);
    std::fs::write(&map, "edited").unwrap();
    import(&mut w);
    assert!(w.app.message.contains("already"));
    assert_eq!(std::fs::read_to_string(&map).unwrap(), "edited");
    remove(&dir);
}

#[test]
fn a_slider_in_a_larger_selection_shows_its_points_under_the_mouse() {
    let mut w = window_with_slider();
    let id = w.editor().active_slider().unwrap().0.id;
    w.editor().place_slider(Point::new(300, 200), &[Point::new(400, 200)], 1400, false);
    let other = w.editor().map().objects.iter().find(|o| o.time == 1400).unwrap().id;
    w.editor().time = 1200.0;
    w.editor().select_only(id);
    w.editor().toggle_selected(other);
    for (x, y, expected) in [(150, 300, Some(id)), (350, 200, Some(other)), (20, 20, None)] {
        let at = w.at(x, y);
        w.frame(vec![Event::PointerMoved(at)]);
        assert_eq!(w.app.tab.hovered, expected);
    }
    // A drag beside the points moves the whole selection, and a click on a point keeps it.
    w.drag_field((150, 300), (150, 320));
    let lines = w.lines();
    let has = |start: &str, curve: &str| lines.iter().any(|l| l.starts_with(start) && l.contains(curve));
    assert!(has("100,320,", "L|200:320") && has("300,220,", "L|400:220"), "{lines:?}");
    w.click(200, 320, LEFT);
    w.time += 1.0;
    assert_eq!((w.lines(), w.editor().selection().len()), (lines.clone(), 2));
    // A drag on a point selects only its slider and moves the point.
    w.drag_field((200, 320), (232, 320));
    assert_eq!(w.editor().selection().iter().copied().collect::<Vec<_>>(), [id]);
    let after = w.lines();
    let has = |start: &str, curve: &str| after.iter().any(|l| l.starts_with(start) && l.contains(curve));
    assert!(has("100,320,", "L|232:320") && has("300,220,", "L|400:220"), "{after:?}");
}

#[test]
fn a_selected_object_is_used_before_the_one_that_covers_it() {
    let mut w = Window::new();
    // Partly under the circle at 100,100, which is earlier.
    w.editor().time = 1400.0;
    w.editor().place_circle(Point::new(120, 100), false);
    w.editor().time = 1200.0;
    w.frame(vec![]);
    let ids: Vec<_> = w.editor().map().objects.iter().map(|o| o.id).collect();
    let picked = |w: &mut Window| w.editor().pick(Vec2::new(108.0, 100.0));
    w.editor().clear_selection();
    assert_eq!(picked(&mut w), Some(ids[0]), "the topmost, if none is selected");
    w.editor().select_only(ids[2]);
    assert_eq!(picked(&mut w), Some(ids[2]));
    w.drag_field((108, 100), (108, 140));
    let places: Vec<_> = w.editor().map().objects.iter().map(|o| (o.pos.x, o.pos.y)).collect();
    assert_eq!(places, [(100, 100), (200, 200), (120, 140)]);
    w.click(108, 120, RIGHT);
    let left: Vec<_> = w.editor().map().objects.iter().map(|o| o.id).collect();
    assert_eq!(left, ids[..2]);
}

#[test]
fn the_timeline_uses_a_selected_object_first_too() {
    let mut w = Window::new();
    w.editor().time = 1000.0;
    w.frame(vec![]);
    // So close together that their circles overlap.
    let mut near = w.editor().map().objects[1].clone();
    near.time = 1010;
    w.editor().delete(near.id);
    w.editor().insert(vec![near]);
    let ids: Vec<_> = w.editor().map().objects.iter().map(|o| o.id).collect();
    w.editor().select_only(ids[1]);
    let at = w.app.timeline_area.center();
    w.button(at, RIGHT, true);
    w.button(at, RIGHT, false);
    let left: Vec<_> = w.editor().map().objects.iter().map(|o| o.id).collect();
    assert_eq!(left, ids[..1]);
}

#[test]
fn a_slider_shows_its_points_under_the_mouse_and_they_can_be_dragged() {
    let mut w = window_with_slider();
    let id = w.editor().active_slider().unwrap().0.id;
    w.key(NONE, Key::Escape);
    w.editor().clear_selection();
    let over = w.at(150, 300);
    w.frame(vec![Event::PointerMoved(over)]);
    assert_eq!(w.app.tab.hovered, Some(id));
    let away = w.at(400, 50);
    w.frame(vec![Event::PointerMoved(away)]);
    assert_eq!(w.app.tab.hovered, None);
    // The end is dragged without a click before. The head moves the whole slider.
    w.drag_field((200, 300), (232, 300));
    assert!(w.slider().contains("L|232:300"), "{}", w.slider());
    assert_eq!(w.editor().selected_edges(), None);
    w.editor().clear_selection();
    w.drag_field((100, 300), (100, 340));
    assert!(
        w.lines().iter().any(|l| l.starts_with("100,340,") && l.contains("L|232:340")),
        "{:?}",
        w.lines()
    );
}

#[test]
fn messages_vanish_after_a_while() {
    let mut w = Window::new();
    w.app.message = "Something happened.".into();
    w.frame(vec![]);
    w.time += 4.8;
    assert!(w.has_text("Something happened."));
    w.time += 0.4;
    w.frame(vec![]);
    assert!(w.has_text("Something happened."), "fading");
    assert!(w.app.message.is_empty() && w.app.notice.opacity < 1.0);
    // The same one again is shown for the whole time.
    w.app.message = "Something happened.".into();
    w.frame(vec![]);
    w.time += 4.8;
    w.frame(vec![]);
    assert_eq!(w.app.notice.opacity, 1.0);
    w.time += 0.4;
    w.frame(vec![]);
    w.time += 1.0;
    assert!(!w.has_text("Something happened."));
    // One that no longer applies does not fade.
    w.app.message = "Other".into();
    assert!(w.has_text("Other"));
    w.app.message.clear();
    assert!(!w.has_text("Other"));
}

#[test]
fn text_can_be_edited() {
    let dir = temporary("edit-text");
    let file = maps(&dir, &["One"]).remove(0);
    let windows = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n").replace('\n', "\r\n");
    std::fs::write(&file, &windows).unwrap();
    let mut w = Window::new();
    w.load(&file);
    w.editor().time = 1234.0;
    let ctx = w.ctx.clone();
    w.app.open(&file, false, true, &ctx);
    w.frame(vec![]);
    let is_dirty = |w: &Window| w.app.tabs.active_text().unwrap().is_dirty();
    let read = || std::fs::read_to_string(&file).unwrap();
    let focus = |w: &mut Window| {
        let id = w.app.tabs.active_text().unwrap().id();
        w.ctx.memory_mut(|m| m.request_focus(id));
        w.frame(vec![]);
        w.key(Modifiers::CTRL, Key::Home);
    };
    let typed = |w: &mut Window, text: &str| w.frame(vec![Event::Text(text.into())]);

    // Typing goes into the text, also the keys that are commands for maps.
    focus(&mut w);
    typed(&mut w, "// 2");
    w.key(NONE, Key::Enter);
    w.frame(vec![]);
    assert!(is_dirty(&w) && !w.app.tabs.active().unwrap().preview);
    assert_eq!(read(), windows);
    w.key(Modifiers::CTRL, Key::S);
    assert!(!is_dirty(&w));
    assert_eq!(read(), format!("// 2\r\n{windows}"), "with the same ends of lines");
    // Back to the text from before is a change now.
    w.key(Modifiers::CTRL | Modifiers::COMMAND, Key::Z);
    assert!(is_dirty(&w));
    w.key(Modifiers::CTRL, Key::S);
    assert_eq!(read(), windows);

    // The other tab of the map follows, and keeps its place.
    let line = "Version:One\r\n";
    std::fs::write(&file, windows.replace(line, "Version:Two\r\n")).unwrap();
    typed(&mut w, "x");
    w.key(Modifiers::CTRL, Key::S);
    assert!(w.has_text("Overwrite the file on disk?"));
    click_text(&mut w, "Cancel");
    assert!(is_dirty(&w) && read().contains("Version:Two"));
    // Closing asks first, and does not delete a word.
    focus(&mut w);
    w.key(Modifiers::CTRL, Key::W);
    assert!(w.has_text("Save your changes first?"));
    click_text(&mut w, "Discard changes");
    w.frame(vec![]);
    assert!(w.app.tabs.active_text().is_none());

    w.app.open(&file, false, true, &ctx);
    w.frame(vec![]);
    focus(&mut w);
    typed(&mut w, "//\n");
    assert!(w.app.has_changes());
    w.key(Modifiers::CTRL, Key::S);
    assert!(!w.app.has_changes());
    w.app.open_file(&file, true, &ctx);
    w.frame(vec![]);
    assert_eq!(w.app.tabs.active().unwrap().name, "Two");
    assert_eq!(w.editor().time, 1234.0);

    // A map with changes of its own is left alone.
    w.key(Modifiers::CTRL, Key::A);
    w.key(NONE, Key::Delete);
    w.app.open(&file, false, true, &ctx);
    w.frame(vec![]);
    focus(&mut w);
    typed(&mut w, "//\n");
    w.key(Modifiers::CTRL, Key::S);
    assert!(w.app.message.contains("unsaved changes"));
    w.app.open_file(&file, true, &ctx);
    assert!(w.lines().is_empty() && w.editor().is_dirty());
    remove(&dir);
}

#[test]
fn the_timeline_shows_the_slider_that_is_placed() {
    let mut w = Window::new();
    w.editor().seek(5000.0);
    w.key(NONE, Key::Num3);
    assert_eq!(w.app.tab.draft_times, None);
    w.click(100, 100, LEFT);
    let start = w.app.tab.draft_times.unwrap().0;
    let over = |w: &mut Window, x| {
        let at = w.at(x, 100);
        w.frame(vec![Event::PointerMoved(at)]);
        w.app.tab.draft_times.unwrap().1
    };
    let (none, short, long) = (over(&mut w, 101), over(&mut w, 200), over(&mut w, 400));
    assert!(none == start && short > start && long > short, "{start} {none} {short} {long}");
    w.click(400, 100, RIGHT);
    let placed = w.editor().objects().find(|(o, _)| f64::from(o.time) == start).unwrap().1.end_time;
    assert_eq!(placed, long);
    w.frame(vec![]);
    assert_eq!(w.app.tab.draft_times, None);
}

#[test]
fn values_light_up_when_a_key_changes_them() {
    let mut w = Window::new();
    let light = |w: &Window| [0, 1, 2].map(|i| w.app.chips.light(i, &w.ctx));
    w.frame(vec![]);
    assert_eq!(light(&w), [0.0; 3]);
    w.app.run(Action::SetDivisor(6), &w.ctx.clone());
    w.app.run(Action::CycleGrid, &w.ctx.clone());
    w.frame(vec![]);
    assert_eq!(light(&w), [1.0, 1.0, 0.0]);
    let over = w.at(256, 192);
    w.frame(vec![Event::PointerMoved(over)]);
    w.modifiers = Modifiers::ALT;
    w.wheel(-1.0);
    w.modifiers = Modifiers::NONE;
    w.frame(vec![]);
    assert_eq!(light(&w)[2], 1.0);
    w.time += 2.0;
    w.frame(vec![]);
    assert_eq!(light(&w), [0.0; 3]);
    // A click on the bar shows what it changes anyway.
    let (status, grid) = (w.app.drawn.get("status").unwrap(), w.editor().grid_size);
    for x in 0..200 {
        let at = pos2(status.left() + x as f32, status.center().y);
        w.button(at, LEFT, true);
        w.button(at, LEFT, false);
        if w.editor().grid_size != grid {
            break;
        }
    }
    assert_ne!(w.editor().grid_size, grid);
    w.frame(vec![]);
    assert_eq!(light(&w), [0.0; 3]);
}

#[test]
fn backgrounds_are_kept_while_their_tabs_are_open() {
    let dir = temporary("backgrounds");
    std::fs::create_dir_all(&dir).unwrap();
    let mut w = Window::new();
    let ctx = w.ctx.clone();
    let files = ["a", "b"].map(|name| {
        image::RgbImage::new(20, 10).save(dir.join(format!("{name}.png"))).unwrap();
        let events = format!("[Events]\n0,0,\"{name}.png\",0,0\n\n[TimingPoints]");
        let file = dir.join(format!("{name}.osu"));
        std::fs::write(&file, MAP.replace("[TimingPoints]", &events)).unwrap();
        file
    });
    for (i, file) in files.iter().enumerate() {
        w.app.open_file(file, true, &ctx);
        w.frame(vec![]);
        for _ in 0..500 {
            if w.app.background.is_shown() {
                break;
            }
            assert_eq!(w.app.background.image().is_some(), i > 0, "the one before stays until then");
            std::thread::sleep(Duration::from_millis(5));
            w.frame(vec![]);
        }
        assert!(w.app.background.is_shown());
    }
    let second = w.app.background.image().unwrap().0;
    w.app.open_file(&files[0], true, &ctx);
    w.frame(vec![]);
    assert!(w.app.background.is_shown(), "at once");
    assert_ne!(w.app.background.image().unwrap().0, second);
    assert_eq!(w.app.background.kept(), 2);
    w.app.run(Action::CloseTab, &ctx);
    w.frame(vec![]);
    assert_eq!(w.app.background.kept(), 1);
    remove(&dir);
}

#[test]
fn the_light_theme_leaves_the_playfield_dark() {
    let mut w = Window::new();
    crate::layout::apply_theme(&w.ctx);
    w.app.settings.light_theme = true;
    w.frame(vec![]);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), w.size)),
        time: Some(w.time),
        ..Default::default()
    };
    let app = &mut w.app;
    let mut output = w.ctx.run_ui(input, |ui| app.window(ui));
    output.textures_delta.clear();
    // What fills the place last.
    let fill = |at: Pos2| {
        let mut rects = output.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.contains(at) && r.fill.a() == 255 => Some(r.fill),
            _ => None,
        });
        rects.next_back().unwrap()
    };
    let corner = |id: &str| w.app.drawn.get(id).unwrap().right_bottom() - egui::vec2(1.5, 1.5);
    assert_eq!(fill(corner("menu")), crate::layout::LIGHT.background);
    assert_eq!(fill(corner("explorer")), crate::layout::LIGHT.sunken);
    assert!(fill(corner("playfield")).r() < 20);
}

#[test]
fn the_toolbar_does_what_the_edit_menu_does() {
    let mut w = Window::new();
    w.frame(vec![]);
    w.frame(vec![]);
    let bar = w.app.drawn.get("toolbar").unwrap();
    let (explorer, tabs) = (w.app.drawn.get("explorer").unwrap(), w.app.drawn.get("tabs").unwrap());
    assert!(bar.left() >= explorer.right() - 1.0 && bar.bottom() <= tabs.top() + 1.0);
    let click = |w: &mut Window, icon: Icon| {
        let id = egui::Id::unique(("icon button", icon as u8));
        let at = w.ctx.read_response(id).unwrap().rect.center();
        assert!(bar.contains(at));
        w.button(at, LEFT, true);
        w.button(at, LEFT, false);
        w.frame(vec![]);
    };
    let before = w.lines();
    click(&mut w, Icon::Delete);
    assert_eq!(w.lines(), before, "nothing is selected");
    click(&mut w, Icon::SelectAll);
    click(&mut w, Icon::FlipHorizontally);
    let flipped = w.lines();
    assert_ne!(flipped, before);
    click(&mut w, Icon::Undo);
    assert_eq!(w.lines(), before);
    click(&mut w, Icon::Redo);
    assert_eq!(w.lines(), flipped);
    click(&mut w, Icon::Delete);
    assert!(w.lines().is_empty());
    click(&mut w, Icon::NewDifficulty);
    assert!(matches!(w.app.dialog, Dialog::NewDifficulty { .. }));
}

#[test]
fn ctrl_n_makes_a_difficulty_and_with_shift_a_beatmapset() {
    let mut w = Window::new();
    w.key(Modifiers::CTRL, Key::N);
    assert!(matches!(w.app.dialog, Dialog::NewDifficulty { .. }));
    w.key(NONE, Key::Escape);
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::N);
    assert!(matches!(&w.app.dialog, Dialog::Open(d) if d.kind == open_dialog::Kind::Song));
}

#[test]
fn a_long_folder_can_be_closed_from_its_end() {
    let dir = temporary("sticky-folder");
    for name in ["A - Long", "B - Short"] {
        std::fs::create_dir_all(dir.join("Songs").join(name)).unwrap();
        for i in 0..80 {
            let map = format!("osu file format v14\n\n[Metadata]\nVersion:Diff {i:02}\n");
            std::fs::write(dir.join("Songs").join(name).join(format!("{i:02}.osu")), map).unwrap();
        }
    }
    let mut w = Window::new();
    w.app.explorer = Explorer::new(Some(dir.join("Songs")));
    w.frame(vec![]);
    click_text(&mut w, "A - Long");
    assert!(w.has_text("Diff 03"));
    let first = w.text_position("A - Long");
    w.frame(vec![Event::PointerMoved(first)]);
    let wheel = |w: &mut Window, points: f32| {
        for _ in 0..40 {
            w.frame(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, points / 40.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            }]);
        }
        for _ in 0..20 {
            w.frame(vec![]);
        }
    };
    wheel(&mut w, -800.0);
    assert!(!w.has_text("Diff 03") && w.has_text("Diff 40"));
    let shown = w.last_text_position("A - Long");
    assert!((shown.y - first.y).abs() < 1.0, "at the top of the list: {shown} and {first}");
    click_text(&mut w, "A - Long");
    assert_eq!(w.app.explorer.names(), ["A - Long", "B - Short"]);
    assert!(!w.has_text("Diff 40"));
    assert!((w.text_position("A - Long").y - first.y).abs() < 1.0);
    remove(&dir);
}

#[test]
fn the_background_can_be_one_colour() {
    let mut w = Window::new();
    // The colour behind everything on the playfield.
    let shade = |w: &mut Window, brightness: i32, opacity: i32| {
        w.app.settings.background_brightness = brightness;
        w.app.settings.background_opacity = opacity;
        let area = w.app.playfield_area;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), w.size)),
            ..Default::default()
        };
        let app = &mut w.app;
        let mut output = w.ctx.run_ui(input, |ui| app.window(ui));
        output.textures_delta.clear();
        let mut fills = output.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect == area && r.fill.a() == 255 => Some(r.fill),
            _ => None,
        });
        fills.next_back().unwrap()
    };
    w.frame(vec![]);
    let usual = shade(&mut w, 100, 100);
    assert!(usual.r() < 30, "without an image it stays dark: {usual:?}");
    assert_eq!(shade(&mut w, 100, 0), Color32::WHITE);
    assert_eq!(shade(&mut w, 0, 0), Color32::BLACK);
    assert_eq!(shade(&mut w, 50, 0), Color32::from_gray(128));
}

#[test]
fn values_changed_by_keys_and_the_wheel_can_be_heard() {
    use crate::feedback::Heard;
    let mut w = Window::new();
    w.frame(vec![]);
    let heard = |w: &mut Window| {
        w.frame(vec![]);
        std::mem::take(&mut w.app.feedback.played)
    };
    assert_eq!(heard(&mut w), [], "nothing was changed yet");
    w.key(Modifiers::SHIFT, Key::Num6);
    w.key(Modifiers::SHIFT, Key::Num2);
    let played = heard(&mut w);
    assert_eq!(played.iter().map(|p| p.0).collect::<Vec<_>>(), [Heard::BeatSnap; 2]);
    assert!(played[0].1 > played[1].1, "a finer one sounds higher");
    assert_eq!(played[0].2, w.app.settings.feedback_volume());
    w.key(Modifiers::SHIFT, Key::Num2);
    assert_eq!(heard(&mut w), [], "it was chosen already");
    w.key(NONE, Key::G);
    assert_eq!(heard(&mut w)[0].0, Heard::GridSize);

    let over = w.at(256, 192);
    w.frame(vec![Event::PointerMoved(over)]);
    w.modifiers = Modifiers::ALT;
    w.wheel(1.0);
    w.modifiers = NONE;
    assert_eq!(heard(&mut w)[0].0, Heard::Spacing);
    w.modifiers = Modifiers::CTRL;
    w.wheel(1.0);
    w.modifiers = NONE;
    assert_eq!(heard(&mut w)[0].0, Heard::BeatSnap);

    w.key(NONE, Key::Y);
    w.key(NONE, Key::Y);
    let played = heard(&mut w);
    assert_eq!((played[0].0, played[0].1, played[1].1), (Heard::Toggle, 1.0, 0.0));
    // With the mouse the change is in view anyway.
    click_text(&mut w, "Distance");
    assert_eq!(heard(&mut w), []);
}

#[test]
fn a_right_click_on_a_setting_offers_its_default() {
    let mut w = Window::new();
    w.app.settings.shadow_blur = 20;
    w.app.settings.shadow_opacity = 70;
    w.app.settings.follow_circle = !crate::settings::Settings::default().follow_circle;
    w.app.settings.skins_folder = "/nowhere".into();
    w.app.settings_window.open = true;
    w.app.settings_window.section = Section::Objects;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let right_click = |w: &mut Window, text: &str| {
        let at = w.last_text_position(text) + egui::vec2(3.0, 3.0);
        w.button(at, RIGHT, true);
        w.button(at, RIGHT, false);
        w.frame(vec![]);
        w.frame(vec![]);
    };
    // On the slider itself, which is left of its name.
    let slider = w.last_text_position("Object shadow: blur radius") + egui::vec2(-150.0, 6.0);
    w.button(slider, RIGHT, true);
    w.button(slider + egui::vec2(5.0, 0.0), RIGHT, false);
    w.frame(vec![]);
    assert_eq!(w.app.settings.shadow_blur, 20, "the slider stays");
    assert!(w.has_text("Reset to default (3 px)"));
    w.key(NONE, Key::Escape);
    w.app.settings_window.open = true;
    w.frame(vec![]);
    // The left button does move it there.
    w.button(slider, LEFT, true);
    w.button(slider, LEFT, false);
    assert_ne!(w.app.settings.shadow_blur, 20);
    w.app.settings.shadow_blur = 20;
    right_click(&mut w, "Object shadow: blur radius");
    assert_eq!(w.app.settings.shadow_blur, 20, "nothing changes yet");
    click_text(&mut w, "Reset to default (3 px)");
    assert_eq!((w.app.settings.shadow_blur, w.app.settings.shadow_opacity), (3, 70), "only this one");
    w.frame(vec![]);
    assert!(!w.has_text("Reset to default (3 px)"), "the menu has closed");

    right_click(&mut w, "Follow circle");
    let default = crate::settings::Settings::default().follow_circle;
    click_text(&mut w, if default { "Reset to default (on)" } else { "Reset to default (off)" });
    assert_eq!(w.app.settings.follow_circle, default);

    // It has its default already.
    right_click(&mut w, "Object shadow: blur radius");
    click_text(&mut w, "Reset to default (3 px)");
    assert_eq!(w.app.settings.shadow_blur, 3);
    w.key(NONE, Key::Escape);

    w.app.settings_window.open = true;
    w.app.settings_window.section = Section::Folders;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    // Also while something is being typed.
    let field = w.last_text_position("Skins folder") + egui::vec2(120.0, 3.0);
    w.button(field, LEFT, true);
    w.button(field, LEFT, false);
    w.frame(vec![Event::Text("abc".into())]);
    right_click(&mut w, "Skins folder");
    click_text(&mut w, "Reset to default (found by itself)");
    for _ in 0..3 {
        w.frame(vec![]);
    }
    assert_eq!(w.app.settings.skins_folder, "");
}

#[test]
fn storyboards_and_waveforms_are_shown_if_turned_on() {
    let dir = temporary("storyboard");
    let files = maps(&dir, &["One"]);
    let map = std::fs::read_to_string(&files[0]).unwrap();
    let events = "[Events]\n0,0,\"bg.png\",0,0\nSprite,Foreground,Centre,\"sb/A.png\",320,240\n F,0,0,5000,1\n\
        Sprite,Overlay,Centre,\"sb/missing.png\",320,240\n F,0,0,5000,1\n\n[Difficulty]";
    let map = map
        .replace("[Difficulty]", events)
        .replace("format v14", "format v14\n[General]\nAudioFilename: a.wav");
    std::fs::write(&files[0], map).unwrap();
    std::fs::create_dir_all(dir.join("SB")).unwrap();
    image::RgbImage::new(4, 4).save(dir.join("SB/a.png")).unwrap();
    std::fs::write(dir.join("a.wav"), song()).unwrap();
    let board =
        "[Events]\nSprite,Background,Centre,\"bg.png\",320,240\n F,0,0,,1\nSample,500,0,\"a.wav\",50\n";
    std::fs::write(dir.join("board.osb"), board).unwrap();
    let mut w = Window::new();
    w.load(&files[0]);
    w.frame(vec![]);
    assert!(w.app.storyboards.board().is_none() && w.app.wave.shown().is_none(), "both are off at first");
    (w.app.settings.storyboard, w.app.settings.waveform) = (true, true);
    for _ in 0..500 {
        w.frame(vec![]);
        if w.app.storyboards.loaded() == 1 && w.app.wave.shown().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let board = w.app.storyboards.board().unwrap();
    assert_eq!((board.sprites.len(), board.sounds.len()), (3, 1));
    assert!(board.uses("bg.png"));
    assert_eq!((w.app.storyboards.loaded(), w.app.wave.shown().unwrap().parts.len()), (1, 500));
    // Moving an object does not read it again, and turning it off frees it.
    w.editor().select_all();
    w.editor().move_selection(1, 1);
    w.frame(vec![]);
    assert_eq!(w.app.storyboards.loaded(), 1);
    (w.app.settings.storyboard, w.app.settings.waveform) = (false, false);
    w.frame(vec![]);
    assert!(w.app.storyboards.board().is_none() && w.app.wave.shown().is_none());
    remove(&dir);
}

/// Only the slider at 100,300 from 1000 to 1400 ms, selected.
fn window_with_only_slider() -> Window {
    let mut w = window_with_slider();
    let ids: Vec<ObjectId> =
        w.editor().map().objects.iter().filter(|o| !o.is_slider()).map(|o| o.id).collect();
    ids.into_iter().for_each(|id| w.editor().delete(id));
    w
}

#[test]
fn alt_lets_sliders_leave_the_beat_and_changes_their_velocity() {
    let mut w = window_with_only_slider();
    // A control point, without grid snap. The length is that of the whole curve.
    w.modifiers = Modifiers::ALT | Modifiers::SHIFT;
    w.drag_field((200, 300), (237, 300));
    assert_eq!(w.slider(), "100,300,1000,2,0,L|237:300,1,137");
    w.modifiers = Modifiers::NONE;
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(w.slider(), "100,300,1000,2,0,L|200:300,1,100");

    // The end on the timeline: from 400 to 200 ms with the same shape.
    let end = |w: &Window, ms: f32| w.app.timeline_area.center() + egui::vec2(ms * w.app.zoom, 0.0);
    let (from, to) = (end(&w, 400.0), end(&w, 210.0));
    w.modifiers = Modifiers::ALT;
    w.drag(from, to);
    assert_eq!(w.slider(), "100,300,1000,2,0,L|200:300,1,100");
    assert_eq!(timing_lines(&mut w), [START, "1000,-50,4,2,1,60,0,0"]);
    let ends = |w: &mut Window| w.editor().objects().map(|(_, d)| d.end_time).collect::<Vec<_>>();
    assert_eq!(ends(&mut w), [1200.0]);
    // Letting go of Alt before the button goes back to repeats.
    w.time += 1.0;
    let (from, to) = (end(&w, 200.0), end(&w, 390.0));
    w.button(from, LEFT, true);
    w.frame(vec![Event::PointerMoved(to)]);
    assert!(w.app.tab.stretched.is_some());
    w.modifiers = Modifiers::NONE;
    w.button(to, LEFT, false);
    assert_eq!(w.slider(), "100,300,1000,2,0,L|200:300,2,100");
    assert_eq!(timing_lines(&mut w).len(), 2);
}

#[test]
fn keys_change_the_slider_velocity() {
    let mut w = window_with_only_slider();
    let shift = Modifiers::CTRL | Modifiers::SHIFT;
    w.key(Modifiers::CTRL, Key::Equals);
    // As keyboards with the plus above the equals sign report it.
    w.key(shift, Key::Plus);
    assert_eq!(w.editor().velocity_at(1000), 1.11);
    w.key(shift, Key::Minus);
    w.key(Modifiers::CTRL, Key::Minus);
    assert_eq!(w.editor().velocity_at(1000), 1.0);
    assert!(w.app.notice.text.contains("1.00x"), "{}", w.app.notice.text);
    let end = w.editor().objects().next().unwrap().1.end_time;
    assert_eq!(end, 1400.0);
    // Staged timing comes first.
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::P);
    w.editor().seek(3000.0);
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::P);
    let before = timing_lines(&mut w);
    w.key(Modifiers::CTRL, Key::Equals);
    assert_eq!(timing_lines(&mut w), before);
}

#[test]
fn selected_sliders_are_merged() {
    let mut w = window_with_only_slider();
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::M);
    w.frame(vec![]);
    assert!(w.app.notice.text.contains("Select the sliders"), "{}", w.app.notice.text);
    w.editor().place_slider(Point::new(200, 300), &[Point::new(200, 200)], 1400, false);
    w.editor().select_all();
    w.key(Modifiers::CTRL | Modifiers::SHIFT, Key::M);
    assert_eq!(w.lines().len(), 1);
    assert!(w.slider().starts_with("100,300,1000,2,0,B|200:300|200:300|200:200,1,200"), "{}", w.slider());
}

#[test]
fn tumours_are_shown_before_they_are_applied() {
    let mut w = window_with_only_slider();
    let before = w.lines();
    w.app.run(Action::Tumours, &w.ctx.clone());
    w.frame(vec![]);
    w.frame(vec![]);
    let shown = |w: &Window| w.app.previews().and_then(|p| p.iter().next()).map(|p| p.object.to_line());
    let triangles = shown(&w).unwrap();
    click_text(&mut w, "Square");
    w.frame(vec![]);
    assert_ne!(shown(&w).unwrap(), triangles);
    assert_eq!(w.lines(), before);
    click_text(&mut w, "Cancel");
    assert!(w.app.tab.tumours.is_none() && shown(&w).is_none());
    w.app.run(Action::Tumours, &w.ctx.clone());
    w.frame(vec![]);
    w.key(NONE, Key::Enter);
    w.frame(vec![]);
    assert_eq!(w.lines(), [triangles]);
    assert_eq!(timing_lines(&mut w).len(), 2);
    assert_eq!(w.editor().objects().next().unwrap().1.end_time, 1400.0);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!((w.lines(), timing_lines(&mut w).len()), (before, 1));
}

#[test]
fn pens_draw_over_the_playfield_and_leave_the_map() {
    let mut w = window_with_only_slider();
    let before = w.lines();
    w.app.run(Action::Pens, &w.ctx.clone());
    w.frame(vec![]);
    w.frame(vec![]);
    let count = |w: &Window| w.app.tab.pens.drawings().len();
    w.drag_field((100, 300), (150, 250));
    click_text(&mut w, "Line");
    w.time += 1.0;
    w.drag_field((50, 50), (100, 50));
    assert_eq!((count(&w), w.lines()), (2, before.clone()));
    let line = &w.app.tab.pens.drawings()[1].points;
    assert!(line.len() == 2 && line[1].distance(Vec2::new(100.0, 50.0)) < 0.01, "{line:?}");
    w.click(75, 50, PointerButton::Secondary);
    assert_eq!((count(&w), w.lines()), (1, before.clone()));
    // A press and quick movements can come in one frame.
    click_text(&mut w, "Brush");
    let [a, b, c] = [(50, 180), (80, 210), (50, 230)].map(|(x, y)| w.at(x, y));
    let press = |pressed, pos| Event::PointerButton { pos, button: LEFT, pressed, modifiers: NONE };
    w.time += 1.0;
    w.frame(vec![Event::PointerMoved(a)]);
    w.frame(vec![press(true, a), Event::PointerMoved(b), Event::PointerMoved(c), press(false, c)]);
    assert_eq!(w.app.tab.pens.drawings()[1].points.len(), 3);
    w.frame(vec![Event::PointerMoved(a)]);
    assert_eq!(w.app.tab.pens.drawings()[1].points.len(), 3);
    click_text(&mut w, "Undo");
    assert_eq!(count(&w), 1);
    // The map can be edited under the drawing, and the window closed.
    click_text(&mut w, "Edit map");
    w.time += 1.0;
    w.drag_field((150, 300), (150, 304));
    assert_ne!(w.lines(), before);
    w.key(NONE, Key::Escape);
    w.frame(vec![]);
    assert!(!w.app.tab.pens.open && count(&w) == 1);
    w.app.run(Action::Pens, &w.ctx.clone());
    w.frame(vec![]);
    w.frame(vec![]);
    click_text(&mut w, "Clear");
    assert_eq!(count(&w), 0);
}

#[test]
fn the_table_shows_the_current_line() {
    let mut w = Window::new();
    let lines: String = (1..200).map(|i| format!("{},-100,4,2,1,{},0,0\n", i * 1000, 5 + i % 90)).collect();
    let text = MAP.replace("0,400,4,2,1,60,1,0\n", &format!("{START}\n{lines}"));
    let map = osu_core::beatmap::Beatmap::parse(text.as_bytes()).unwrap();
    let (path, ctx) = (Path::new("/nonexistent/lines.osu"), w.ctx.clone());
    w.app.show_map(Editor::new(map, path.into()), path, true, &ctx);
    w.frame(vec![]);
    // The buttons beside the title open the panel.
    let id = egui::Id::unique(("icon button", Icon::Timing as u8));
    let at = ctx.read_response(id).unwrap().rect.center();
    click_at(&mut w, at);
    assert_eq!(w.app.shown_panel(), Some(PanelTab::Timing));
    w.editor().seek(150_500.0);
    w.frame(vec![]);
    assert!(!w.has_text("02:30:000"));
    let at = text_in(&mut w, "panel", "Show current");
    click_at(&mut w, at);
    w.frame(vec![]);
    text_in(&mut w, "panel", "02:30:000");
    // The same in the window.
    w.key(NONE, Key::F6);
    w.editor().seek(50_500.0);
    w.frame(vec![]);
    let at = w.last_text_position("Show current");
    click_at(&mut w, at);
    w.frame(vec![]);
    assert!(w.has_text("00:50:000"));
    let id = egui::Id::unique(("icon button", Icon::History as u8));
    let at = ctx.read_response(id).unwrap().rect.center();
    click_at(&mut w, at);
    assert_eq!(w.app.shown_panel(), Some(PanelTab::History));
}

#[test]
fn a_held_key_is_one_undo_step() {
    let mut w = window_with_only_slider();
    let press = |w: &mut Window, modifiers, key, repeats: usize| {
        w.modifiers = modifiers;
        for i in 0..=repeats {
            w.frame(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: i > 0,
                modifiers,
            }]);
        }
        w.frame(vec![Event::Key { key, physical_key: Some(key), pressed: false, repeat: false, modifiers }]);
        w.modifiers = NONE;
    };
    let state = |w: &mut Window| (w.lines(), timing_lines(w));
    let start = state(&mut w);
    press(&mut w, Modifiers::CTRL, Key::Equals, 0);
    let once = state(&mut w);
    press(&mut w, Modifiers::CTRL, Key::Equals, 20);
    assert_eq!(w.editor().velocity_at(1000), 1.22);
    let held = state(&mut w);
    press(&mut w, NONE, Key::K, 3);
    let moved = state(&mut w);
    assert_ne!(moved, held);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(state(&mut w), held);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(state(&mut w), once, "a press before is a step of its own");
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(state(&mut w), start);
    // Held undo and redo go through the steps, and join nothing.
    press(&mut w, Modifiers::CTRL, Key::Y, 2);
    assert_eq!(state(&mut w), moved);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(state(&mut w), held);
}

#[test]
fn the_page_of_an_uploaded_difficulty_can_be_opened() {
    let mut w = Window::new();
    for (id, page) in [("0", None), ("-1", None), ("77", Some("https://osu.ppy.sh/beatmaps/77"))] {
        let text = format!("osu file format v14\n\n[Metadata]\nBeatmapID:{id}\n\n[TimingPoints]\n{START}\n");
        let map = osu_core::beatmap::Beatmap::parse(text.as_bytes()).unwrap();
        let (path, ctx) = (Path::new("/nonexistent/page.osu"), w.ctx.clone());
        w.app.show_map(Editor::new(map, path.into()), path, true, &ctx);
        assert_eq!(w.app.web_page().as_deref(), page);
        w.frame(vec![]);
        w.frame(vec![]);
        let button = ctx.read_response(egui::Id::unique(("icon button", Icon::Website as u8))).unwrap();
        assert_eq!(button.sense.senses_click(), page.is_some());
    }
}
