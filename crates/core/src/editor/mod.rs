//! Editing state for one open difficulty.

pub mod aimod;
mod background;
mod bookmarks;
mod breaks;
mod clipboard;
mod combos;
mod distance;
mod file;
mod generate;
mod hitsounds;
mod mods;
mod new_map;
mod placement;
mod points;
mod shapes;
mod sliders;
mod sounds;
mod transform;
mod undo;
mod velocity;
mod versions;

pub use breaks::Break;
pub use clipboard::{Copied, Timestamp, timestamp};
pub use distance::{SPACING_RANGE, is_outside};
pub use file::{SaveError, Saved, find_file, replace, safe_name, write_safely};
pub use generate::{Generate, NewCircle};
pub use hitsounds::{Addition, Edges, Hitsound, Part};
pub use mods::{Mod, Mods};
pub use new_map::{NewMap, is_romanised};
pub use placement::curve_for;
pub use points::{BPM_RANGE, ObjectOptions, PointChange, TimingDraft, VELOCITY_RANGE, VOLUME_RANGE};
pub use shapes::{Grown, Side, TumourShape, Tumours};
pub use sliders::{Preview, Previews};
pub use sounds::{HitSound, SampleName, SampleSet};
pub use transform::{Origin, Transform};
use undo::{Edit, History, SectionEdit};
pub use velocity::Stretched;
pub use versions::Changes;

use crate::beatmap::colours::{self, Combo, Rgb};
use crate::beatmap::path::{SliderPath, Vec2};
use crate::beatmap::stacking::{self, Body};
use crate::beatmap::{Beatmap, Difficulty, HitObject, ObjectId, Point, Setup, Slider, timing};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

pub const PLAYFIELD: Point = Point::new(512, 384);
/// 1/24 and 1/32 are not in stable's slider but were requested for this editor.
pub const DIVISORS: [u32; 13] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 16, 24, 32];
pub const GRID_SIZES: [i32; 4] = [4, 8, 16, 32];
/// How far from the playfield's corner anything can be placed, in osu! pixels.
const FAR: f32 = 10_000.0;
/// Default for [`Editor::snap_reach`].
pub const SNAP_REACH: f32 = 9.0;
/// How long spinners take to fade out, in milliseconds. They do not follow [`Editor::fade_out`].
const SPINNER_FADE_OUT: f64 = 100.0;
/// Default for [`Editor::fade_out`].
pub const FADE_OUT: f64 = 700.0;

/// Values computed from the map, one per hit object.
#[derive(Clone, Debug)]
pub struct Derived {
    id: ObjectId,
    pub combo: Combo,
    /// Stack offset in osu! pixels, applied to both axes.
    pub stack_offset: f32,
    /// How far the object is seen from its place. The same offset, but with mods.
    pub shown_offset: Vec2,
    pub end_time: f64,
    pub path: Option<Arc<SliderPath>>,
}

pub struct Editor {
    map: Beatmap,
    path: PathBuf,
    /// Modification time when last read or written, to notice outside changes.
    disk_time: Option<SystemTime>,
    /// What the file should be called by the metadata it had when last read or written.
    file_name: String,
    history: History,
    selection: BTreeSet<ObjectId>,
    /// The slider edges picked last. Only valid while their slider is selected alone.
    edges: Option<(ObjectId, Edges)>,
    /// The slider that was made a Catmull curve last, and where its red points were.
    catmull_reds: Option<(ObjectId, Vec<Point>)>,
    /// For objects that are placed next.
    next_hitsound: Hitsound,
    /// The colour of the next new combo, as a place in `combo_colours`, if one was chosen.
    pub next_colour: Option<usize>,
    derived: Vec<Derived>,
    /// Changes with every edit.
    revision: u64,
    difficulty: Difficulty,
    /// Only for what is seen on the playfield.
    mods: Mods,
    /// The difficulty with these mods.
    shown: Difficulty,
    colours: Vec<Rgb>,
    /// Whether the map chooses its combo colours.
    has_own_colours: bool,
    /// Combo colours of the player's skin, for maps without their own. Can be empty.
    pub skin_colours: Vec<Rgb>,
    /// Current position in the song, in milliseconds.
    pub time: f64,
    /// Length of the song in milliseconds, once it was opened.
    pub song_length: Option<f64>,
    pub divisor: u32,
    pub grid_size: i32,
    /// Multiplier for distance snap.
    spacing: f64,
    /// Whether objects are kept inside the playfield when they are placed or moved.
    pub clamp_to_playfield: bool,
    /// Whether distance snap uses the slider velocity at the object before, and not the one
    /// at the new object as in stable.
    pub spacing_from_previous: bool,
    /// Whether a slider that is reversed alone keeps its hitsounds at their times. In stable
    /// they turn around with it.
    pub reverse_keeps_sounds: bool,
    /// How close to another object one has to be to snap to it, in osu! pixels. 0 turns it off.
    pub snap_reach: f32,
    /// How long circles and sliders stay visible after they end, in milliseconds.
    pub fade_out: f64,
}

impl Editor {
    pub fn new(map: Beatmap, path: PathBuf) -> Self {
        let setting = |key| map.get_f64("Editor", key);
        let divisor = setting("BeatDivisor").map(|d| d as u32).filter(|d| DIVISORS.contains(d)).unwrap_or(4);
        let grid_size =
            setting("GridSize").map(|g| g as i32).filter(|g| GRID_SIZES.contains(g)).unwrap_or(32);
        let spacing = distance::saved_spacing(&map);
        let time = map.objects.first().map_or(0.0, |o| f64::from(o.time));
        let mut editor = Self {
            difficulty: map.difficulty(),
            mods: Mods::default(),
            shown: map.difficulty(),
            colours: map.combo_colours(),
            has_own_colours: map.custom_colours().is_some(),
            skin_colours: vec![],
            file_name: map.file_name(),
            map,
            path,
            disk_time: None,
            history: History::default(),
            selection: BTreeSet::new(),
            edges: None,
            catmull_reds: None,
            next_hitsound: Hitsound::default(),
            next_colour: None,
            derived: vec![],
            revision: 0,
            time,
            song_length: None,
            divisor,
            grid_size,
            spacing,
            clamp_to_playfield: true,
            spacing_from_previous: false,
            reverse_keeps_sounds: false,
            snap_reach: SNAP_REACH,
            fade_out: FADE_OUT,
        };
        editor.derive(&[]);
        editor
    }

    pub fn map(&self) -> &Beatmap {
        &self.map
    }
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
    pub fn difficulty(&self) -> &Difficulty {
        &self.difficulty
    }
    pub fn selection(&self) -> &BTreeSet<ObjectId> {
        &self.selection
    }
    /// A number that changes with every edit, to tell when to compute things again.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty()
    }

    /// Every object with its derived values, in time order.
    pub fn objects(&self) -> impl DoubleEndedIterator<Item = (&HitObject, &Derived)> + ExactSizeIterator {
        self.map.objects.iter().zip(&self.derived)
    }

    /// Like `objects`, but shows changed objects instead of their current state.
    pub fn objects_with<'a>(
        &'a self,
        previews: Option<&'a Previews>,
    ) -> impl DoubleEndedIterator<Item = (&'a HitObject, &'a Derived)> {
        self.objects().map(move |(o, d)| match previews.and_then(|p| p.get(o.id)) {
            Some(p) => (&p.object, &p.derived),
            None => (o, d),
        })
    }

    pub fn colour(&self, combo: Combo) -> Rgb {
        let colours = self.combo_colours();
        colours[combo.colour as usize % colours.len()]
    }

    /// End of the last object, or of the last timing point if there are none.
    pub fn last_time(&self) -> f64 {
        let objects = self.derived.iter().map(|d| d.end_time);
        let points = self.map.timing_points.iter().map(|p| p.time);
        objects.chain(points).fold(0.0, f64::max)
    }

    /// Length of the song, or up to the last object if that is unknown or later.
    pub fn length(&self) -> f64 {
        self.song_length.unwrap_or(0.0).max(self.last_time())
    }

    // --- Derived values ---

    /// Recomputes derived values, reusing slider paths except those in `changed`.
    fn derive(&mut self, changed: &[ObjectId]) {
        let mut paths: HashMap<ObjectId, Arc<SliderPath>> = HashMap::new();
        let changed: BTreeSet<ObjectId> = changed.iter().copied().collect();
        for d in self.derived.drain(..) {
            if let (false, Some(path)) = (changed.contains(&d.id), d.path) {
                paths.insert(d.id, path);
            }
        }
        let map = &self.map;
        let combos = colours::combos(&map.objects);
        let mut bodies = Vec::with_capacity(map.objects.len());
        for (o, combo) in map.objects.iter().zip(combos) {
            let path = o.slider().map(|s| {
                paths.remove(&o.id).unwrap_or_else(|| Arc::new(SliderPath::new(o.pos, s, map.version)))
            });
            let head = Vec2::from(o.pos);
            let path_end = path.as_ref().map_or(head, |p| p.end());
            let returns = o.slider().is_some_and(|s| s.slides % 2 == 0);
            let end_time = self.end_time(o);
            let start = f64::from(o.time);
            let tail = if returns { head } else { path_end };
            bodies.push(Body { start, end: end_time, head, tail, path_end });
            self.derived.push(Derived {
                id: o.id,
                combo,
                stack_offset: 0.0,
                shown_offset: Vec2::default(),
                end_time,
                path,
            });
        }
        let offsets = |difficulty: &Difficulty| -> Vec<f32> {
            let window = difficulty.preempt() * f64::from(map.stack_leniency());
            let heights = stacking::stack_heights(&map.objects, &bodies, window, map.version);
            heights.into_iter().map(|h| h as f32 * difficulty.scale() * -6.4).collect()
        };
        self.shown = self.mods.apply(self.difficulty);
        let own = offsets(&self.difficulty);
        let shown = if self.shown == self.difficulty { own.clone() } else { offsets(&self.shown) };
        // On the screen, stacks always lean up and to the left.
        let down = if self.mods.hard_rock { -1.0 } else { 1.0 };
        for (d, (own, shown)) in self.derived.iter_mut().zip(own.into_iter().zip(shown)) {
            d.stack_offset = own;
            d.shown_offset = Vec2::new(shown, shown * down);
        }
    }

    fn end_time(&self, o: &HitObject) -> f64 {
        use crate::beatmap::Kind;
        let start = f64::from(o.time);
        match &o.kind {
            Kind::Circle => start,
            Kind::Spinner { end } | Kind::Hold { end } => f64::from(*end),
            Kind::Slider(_) => start + self.slider_duration(o).unwrap_or(0.0).floor(),
        }
    }

    /// The exact duration of a slider with all its repeats, in milliseconds.
    fn slider_duration(&self, o: &HitObject) -> Option<f64> {
        self.duration_at(o.slider()?, o.time)
    }

    /// The same for a slider that would start at `time`.
    fn duration_at(&self, s: &Slider, time: i32) -> Option<f64> {
        let (start, points) = (f64::from(time), &self.map.timing_points);
        let per_beat = timing::pixels_per_beat(points, start, self.difficulty.slider_multiplier);
        let beat = timing::grid_at(points, start).map_or(500.0, |g| g.beat_length);
        let duration = s.length * f64::from(s.slides.max(1)) / per_beat * beat;
        duration.is_finite().then_some(duration)
    }

    // --- Visibility and picking ---

    /// Opacity of an object at the current time, or `None` when it is not shown. Leaves out
    /// Hidden, with which objects could not be edited at their own time.
    pub fn opacity(&self, o: &HitObject, d: &Derived) -> Option<f32> {
        const FADE_IN: f64 = 400.0;
        let appears = f64::from(o.time) - self.shown.preempt();
        // Object times are cut to whole milliseconds, so the beat tick of an object can
        // be up to 1 ms later. The object has to be visible there without any fade.
        let since_end = (self.time - d.end_time - 1.0).max(0.0);
        let duration = if o.is_spinner() { SPINNER_FADE_OUT } else { self.fade_out };
        if self.time < appears || since_end > duration {
            return None;
        }
        let fade_in = (self.time - appears) / FADE_IN;
        let fade_out = if since_end > 0.0 { 1.0 - since_end / duration } else { 1.0 };
        Some(fade_in.min(fade_out).clamp(0.0, 1.0) as f32)
    }

    /// The visible object at a playfield position: a selected one if possible, or else the topmost.
    pub fn pick(&self, at: Vec2) -> Option<ObjectId> {
        let radius = self.shown.radius();
        let hits = self.objects().filter(|(o, d)| {
            let p = at - d.shown_offset;
            self.opacity(o, d).is_some()
                && match &d.path {
                    Some(path) => path.distance_to(p) <= radius,
                    None => p.distance(Vec2::from(o.pos)) <= radius,
                }
        });
        // Earlier objects are drawn on top, so the first match is the topmost.
        self.selected_or_first(hits.map(|(o, _)| o.id))
    }

    /// Of objects in one place, a selected one if there is any, and otherwise the first.
    pub fn selected_or_first(&self, ids: impl Iterator<Item = ObjectId>) -> Option<ObjectId> {
        let mut first = None;
        for id in ids {
            if self.selection.contains(&id) {
                return Some(id);
            }
            first = first.or(Some(id));
        }
        first
    }

    // --- Selection ---

    pub fn select_only(&mut self, id: ObjectId) {
        self.selection = BTreeSet::from([id]);
        self.edges = None;
    }
    pub fn toggle_selected(&mut self, id: ObjectId) {
        self.edges = None;
        if !self.selection.remove(&id) {
            self.selection.insert(id);
        }
    }
    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }
    /// Selects these objects and goes to `time`, for a message about them.
    pub fn show(&mut self, objects: &[ObjectId], time: Option<f64>) {
        self.clear_selection();
        self.selection = objects.iter().copied().filter(|&id| self.map.index_of(id).is_some()).collect();
        if let Some(time) = time {
            self.seek(time);
        }
    }

    pub fn select_all(&mut self) {
        self.selection = self.map.objects.iter().map(|o| o.id).collect();
        self.edges = None;
    }

    /// Selects visible objects whose head lies inside a playfield rectangle.
    pub fn select_in_area(&mut self, a: Vec2, b: Vec2, extend: bool) {
        let (min, max) = (Vec2::new(a.x.min(b.x), a.y.min(b.y)), Vec2::new(a.x.max(b.x), a.y.max(b.y)));
        let inside: Vec<ObjectId> = self
            .objects()
            .filter(|(o, d)| self.opacity(o, d).is_some())
            .filter(|(o, d)| {
                let p = Vec2::from(o.pos) + d.shown_offset;
                (min.x..=max.x).contains(&p.x) && (min.y..=max.y).contains(&p.y)
            })
            .map(|(o, _)| o.id)
            .collect();
        self.extend_selection(inside, extend);
    }

    /// Selects objects overlapping a time range, for the timeline.
    pub fn select_in_time(&mut self, from: f64, to: f64, extend: bool) {
        let inside: Vec<ObjectId> = self
            .objects()
            .filter(|(o, d)| f64::from(o.time) <= from.max(to) && d.end_time >= from.min(to))
            .map(|(o, _)| o.id)
            .collect();
        self.extend_selection(inside, extend);
    }

    /// Selects the objects from one to another, in either order.
    pub fn select_range(&mut self, from: ObjectId, to: ObjectId, extend: bool) {
        let (Some(a), Some(b)) = (self.map.index_of(from), self.map.index_of(to)) else { return };
        let inside = self.map.objects[a.min(b)..=a.max(b)].iter().map(|o| o.id).collect();
        self.extend_selection(inside, extend);
    }

    fn extend_selection(&mut self, ids: Vec<ObjectId>, extend: bool) {
        self.edges = None;
        if !extend {
            self.selection.clear();
        }
        self.selection.extend(ids);
    }

    // --- Edits ---

    /// Applies `change` to every selected object as one undo step.
    /// Returns whether anything changed.
    pub fn edit_selection(&mut self, change: impl FnMut(&mut HitObject)) -> bool {
        let selection = self.selection.clone();
        self.edit_where(|o| selection.contains(&o.id), change)
    }

    fn edit_where(
        &mut self,
        applies: impl Fn(&HitObject) -> bool,
        mut change: impl FnMut(&mut HitObject),
    ) -> bool {
        let mut edit = Edit::default();
        let mut updated = vec![];
        for (i, o) in self.map.objects.iter().enumerate() {
            if !applies(o) {
                continue;
            }
            let mut new = o.clone();
            change(&mut new);
            if !new.same_data(o) {
                edit.removed.push((i, o.clone()));
                updated.push(new);
            }
        }
        if updated.is_empty() {
            return false;
        }
        self.commit(edit, updated);
        true
    }

    pub fn delete_selection(&mut self) {
        self.delete_all(&self.selection.clone(), true);
    }

    fn delete_all(&mut self, ids: &BTreeSet<ObjectId>, selected: bool) {
        let removed: Vec<_> = self
            .map
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| ids.contains(&o.id))
            .map(|(i, o)| (i, o.clone()))
            .collect();
        if !removed.is_empty() {
            let deselected = if selected { removed.iter().map(|(_, o)| o.id).collect() } else { vec![] };
            self.commit(Edit { removed, deselected, ..Edit::default() }, vec![]);
        }
    }

    /// Deletes an object, and the whole selection if it is a part of it.
    pub fn delete(&mut self, id: ObjectId) {
        if self.selection.contains(&id) {
            self.delete_selection();
        } else {
            self.delete_all(&BTreeSet::from([id]), false);
        }
    }

    /// Adds new objects and selects nothing, as stable does after placement.
    pub fn insert(&mut self, objects: Vec<HitObject>) {
        self.commit(Edit::default(), objects);
    }

    /// Moves the selection, keeping heads and slider ends inside the playfield if that is on.
    pub fn move_selection(&mut self, dx: i32, dy: i32) -> bool {
        let (dx, dy) = self.clamp_move(dx, dy);
        self.edit_selection(|o| {
            if !o.is_spinner() {
                o.translate(dx, dy);
            }
        })
    }

    /// The lowest and highest coordinates for objects that are placed or moved.
    fn bounds(&self) -> (Point, Point) {
        const FAR: i32 = self::FAR as i32;
        if self.clamp_to_playfield {
            (Point::new(0, 0), PLAYFIELD)
        } else {
            (Point::new(-FAR, -FAR), Point::new(FAR, FAR))
        }
    }

    /// Moves a point to the playfield's edge if it is outside and has to stay inside.
    pub fn clamp_position(&self, p: Point) -> Point {
        let (low, high) = self.bounds();
        Point::new(p.x.clamp(low.x, high.x), p.y.clamp(low.y, high.y))
    }

    /// The heads and slider ends of the selection, without spinners.
    fn selected_ends(&self) -> impl Iterator<Item = Point> {
        let selected = self.objects().filter(|(o, _)| self.selection.contains(&o.id) && !o.is_spinner());
        selected.flat_map(|(o, d)| {
            let tail = d.path.as_ref().map(|p| p.end());
            [Some(o.pos), tail.map(|t| Point::new(t.x.round() as i32, t.y.round() as i32))]
                .into_iter()
                .flatten()
        })
    }

    /// Limits a move so that no selected head or slider end leaves the playfield, if that is
    /// on.
    pub fn clamp_move(&self, dx: i32, dy: i32) -> (i32, i32) {
        let (low, high) = self.bounds();
        let axis = |delta: i32, get: fn(Point) -> i32| {
            let min = self.selected_ends().map(get).min().unwrap_or(0);
            let max = self.selected_ends().map(get).max().unwrap_or(0);
            // Objects that start outside may stay there but not move further out.
            delta.clamp((get(low) - min).min(0), (get(high) - max).max(0))
        };
        (axis(dx, |p| p.x), axis(dy, |p| p.y))
    }

    pub fn shift_selection_time(&mut self, delta: i32) -> bool {
        delta != 0 && self.edit_selection(|o| o.shift_time(delta))
    }

    /// Moves the selection by whole ticks, measured from its first object.
    pub fn nudge_selection_time(&mut self, ticks: i32) -> bool {
        let Some(first) = self.selected_objects().next().map(|o| o.time) else { return false };
        let target = timing::step(&self.map.timing_points, f64::from(first), self.divisor, ticks);
        self.shift_selection_time(timing::to_object_time(target) - first)
    }

    /// Turns new combo off if every selected object has it, and on otherwise.
    pub fn toggle_new_combo(&mut self) -> bool {
        let enable = self.selected_objects().any(|o| !o.new_combo);
        self.edit_selection(|o| {
            o.new_combo = enable;
            if !enable {
                o.colour_skip = 0;
            }
        })
    }

    pub fn selected_objects(&self) -> impl Iterator<Item = &HitObject> {
        self.map.objects.iter().filter(|o| self.selection.contains(&o.id))
    }

    /// Finishes an edit: removes `edit.removed` and inserts `new` in time order.
    fn commit(&mut self, edit: Edit, new: Vec<HitObject>) {
        self.commit_with(edit, new, true);
    }

    /// Like `commit`, but does not move breaks out of the way of new objects.
    fn commit_as_is(&mut self, edit: Edit, new: Vec<HitObject>) {
        self.commit_with(edit, new, false);
    }

    fn commit_with(&mut self, mut edit: Edit, mut new: Vec<HitObject>, moves_breaks: bool) {
        for (i, _) in edit.removed.iter().rev() {
            self.map.objects.remove(*i);
        }
        if let Some(timing) = &edit.timing {
            timing.apply(&mut self.map.timing_points);
        }
        edit.settings.iter().for_each(|s| s.apply(&mut self.map));
        new.sort_by_key(|o| o.time);
        for o in new {
            let i = self.map.objects.partition_point(|other| other.time <= o.time);
            self.map.objects.insert(i, o.clone());
            // Ascending inserts never shift an earlier one, so indices stay valid.
            edit.inserted.push((i, o));
        }
        self.after_change(std::slice::from_ref(&edit));
        let breaks = if moves_breaks { self.make_room(&edit.inserted) } else { vec![] };
        breaks.iter().for_each(|s| s.apply(&mut self.map));
        edit.settings.extend(breaks);
        self.history.push(edit);
    }

    fn after_change(&mut self, edits: &[Edit]) {
        let objects = edits.iter().flat_map(|e| e.removed.iter().chain(&e.inserted));
        let changed: Vec<ObjectId> = objects.map(|(_, o)| o.id).collect();
        self.revision += 1;
        if edits.iter().any(|e| !e.settings.is_empty()) {
            self.difficulty = self.map.difficulty();
            self.colours = self.map.combo_colours();
            self.has_own_colours = self.map.custom_colours().is_some();
        }
        self.derive(&changed);
        let objects = &self.map.objects;
        let alive: BTreeSet<ObjectId> = objects.iter().map(|o| o.id).collect();
        self.selection.retain(|id| alive.contains(id));
    }

    /// Applies the settings that differ between `old` and `new` as one undo step. Returns
    /// whether anything changed. Sliders keep their length in pixels unless
    /// `resnap_lengths` is set.
    pub fn apply_setup(&mut self, old: &Setup, new: &Setup, resnap_lengths: bool) -> bool {
        let mut changed = self.map.only_settings();
        changed.change_setup(old, new);
        let names = ["General", "Metadata", "Difficulty", "Colours"];
        let settings = SectionEdit::between(&self.map, &changed, &names);
        if settings.is_empty() {
            return false;
        }
        let mut edit = Edit { settings, ..Edit::default() };
        let mut updated = vec![];
        if resnap_lengths {
            let multiplier = changed.difficulty().slider_multiplier;
            for (i, o) in self.map.objects.iter().enumerate() {
                let mut new = o.clone();
                self.resnap_length(&mut new, o, &self.map.timing_points, multiplier);
                if !new.same_data(o) {
                    edit.removed.push((i, o.clone()));
                    updated.push(new);
                }
            }
        }
        self.commit(edit, updated);
        true
    }

    /// Whether the next undo or redo would change timing points.
    pub fn undo_changes_timing(&self, redo: bool) -> bool {
        self.history.next(redo).is_some_and(|edits| edits.iter().any(|e| e.timing.is_some()))
    }

    /// Whether undo or redo would do anything.
    pub fn can_undo(&self, redo: bool) -> bool {
        self.history.next(redo).is_some()
    }

    pub fn undo(&mut self) -> bool {
        let Some(edits) = self.history.undo(&mut self.map) else { return false };
        let back: BTreeSet<ObjectId> = edits.iter().flat_map(|e| e.deselected.iter().copied()).collect();
        if !back.is_empty() {
            self.selection = back;
            self.edges = None;
        }
        self.after_change(&edits);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(edits) = self.history.redo(&mut self.map) else { return false };
        self.after_change(&edits);
        true
    }

    /// The newest undo step, to join later ones to it. Undo and redo do not change it.
    pub fn newest_step(&self) -> u64 {
        self.history.newest()
    }

    /// Makes the latest undo step a part of the one before it, if that is still this one.
    pub fn join_step(&mut self, before: u64) {
        self.history.join(before);
    }

    /// The number of this difficulty on the osu! website, if it was uploaded.
    pub fn beatmap_id(&self) -> Option<u64> {
        self.map.get("Metadata", "BeatmapID")?.trim().parse().ok().filter(|&id| id > 0)
    }

    // --- Navigation and snapping ---

    pub fn seek(&mut self, time: f64) {
        let end = if self.song_length.is_some() { self.length() } else { self.last_time() + 5000.0 };
        self.time = time.clamp(0.0, end.max(0.0));
    }

    pub fn seek_ticks(&mut self, count: i32) {
        self.seek(timing::step(&self.map.timing_points, self.time, self.divisor, count));
    }

    /// Jumps to the next (`1`) or previous (`-1`) timing point.
    pub fn seek_timing_point(&mut self, direction: i32) {
        let mut times = self.map.timing_points.iter().map(|p| p.time);
        let found = if direction > 0 {
            times.find(|&t| t > self.time + 1.0)
        } else {
            times.rfind(|&t| t < self.time - 1.0)
        };
        if let Some(t) = found {
            self.seek(t);
        }
    }

    /// Moves to the next finer (`1`) or coarser (`-1`) beat divisor.
    pub fn step_divisor(&mut self, direction: i32) {
        let i = DIVISORS.iter().position(|&d| d == self.divisor).unwrap_or(3) as i32;
        self.divisor = DIVISORS[(i + direction).clamp(0, DIVISORS.len() as i32 - 1) as usize];
    }

    /// Heads and slider ends of the visible objects, each with its place on the screen, which
    /// differs in a stack.
    fn snap_places(&self) -> impl Iterator<Item = (&HitObject, Vec2, Vec2)> {
        let shown = self.objects().filter(|(o, d)| !o.is_spinner() && self.opacity(o, d).is_some());
        shown.flat_map(|(o, d)| {
            let end = d.path.as_ref().map(|p| p.end());
            let offset = d.shown_offset;
            [Some(Vec2::from(o.pos)), end].into_iter().flatten().map(move |p| (o, p, p + offset))
        })
    }

    /// The place of a visible circle, slider head or slider end that `at` almost touches, so
    /// that a new object can be put exactly there. Of a stack, it is the place without offset.
    pub fn snap_to_object(&self, at: Vec2) -> Option<Point> {
        let near = self.snap_places().map(|(_, place, shown)| (place, shown.distance(at)));
        let (place, _) = near.filter(|p| p.1 < self.snap_reach).min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(self.clamp_position(Point::new(place.x.round() as i32, place.y.round() as i32)))
    }

    /// Where to move the selection instead of by `moved`, if that puts one of its heads or
    /// slider ends close to one of another object.
    pub fn snap_drag_to_object(&self, moved: Vec2) -> Option<(i32, i32)> {
        let is_selected = |o: &HitObject| self.selection.contains(&o.id);
        let targets: Vec<Vec2> =
            self.snap_places().filter(|(o, ..)| !is_selected(o)).map(|(_, place, _)| place).collect();
        let dragged = self.snap_places().filter(|(o, ..)| is_selected(o)).map(|(_, place, _)| place);
        let pairs =
            dragged.flat_map(|from| targets.iter().map(move |&to| (to - from, (from + moved).distance(to))));
        let (by, _) = pairs.filter(|p| p.1 < self.snap_reach).min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((by.x.round() as i32, by.y.round() as i32))
    }

    /// Converts a cursor position to a playfield point, optionally on the grid.
    pub fn snap_position(&self, at: Vec2, to_grid: bool) -> Point {
        let grid = if to_grid { self.grid_size as f32 } else { 1.0 };
        let axis = |v: f32| ((v / grid).round() * grid) as i32;
        self.clamp_position(Point::new(axis(at.x), axis(at.y)))
    }
}

#[cfg(test)]
mod tests;
