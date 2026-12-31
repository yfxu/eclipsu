//! Storyboards: reads the sprites and their commands from `.osb` and `.osu` files, and says what
//! each looks like at a time. The format is described on the osu! wiki under "Storyboard".

use std::collections::HashMap;

/// Protects against loops with absurd counts.
const MAX_LOOPED: usize = 200_000;
const MAX_FRAMES: usize = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Background,
    /// Only shown while the player does badly.
    Fail,
    /// Only shown while the player does well.
    Pass,
    Foreground,
    /// In front of the hit objects.
    Overlay,
}

impl Layer {
    fn parse(text: &str) -> Option<Self> {
        Some(match text.trim() {
            "0" | "Background" => Self::Background,
            "1" | "Fail" => Self::Fail,
            "2" | "Pass" => Self::Pass,
            "3" | "Foreground" => Self::Foreground,
            "4" | "Overlay" => Self::Overlay,
            _ => return None,
        })
    }
}

/// Where the position of an image is in it, from 0 to 1.
fn parse_origin(text: &str) -> [f32; 2] {
    match text.trim() {
        "1" | "Centre" => [0.5, 0.5],
        "2" | "CentreLeft" => [0.0, 0.5],
        "3" | "TopRight" => [1.0, 0.0],
        "4" | "BottomCentre" => [0.5, 1.0],
        "5" | "TopCentre" => [0.5, 0.0],
        "7" | "CentreRight" => [1.0, 0.5],
        "8" | "BottomLeft" => [0.0, 1.0],
        "9" | "BottomRight" => [1.0, 1.0],
        // What cannot be read counts as this one too.
        _ => [0.0, 0.0],
    }
}

/// A value that goes from one state to another. `N` numbers change together.
#[derive(Clone, Copy, Debug)]
struct Command<const N: usize> {
    start: f64,
    end: f64,
    from: [f32; N],
    to: [f32; N],
    easing: u8,
}

/// The commands for one property, by the time when they start.
#[derive(Clone, Debug)]
struct Track<const N: usize>(Vec<Command<N>>);

impl<const N: usize> Default for Track<N> {
    fn default() -> Self {
        Self(vec![])
    }
}

impl<const N: usize> Track<N> {
    /// The value at a time. The last command that has started decides. Before the first one, its
    /// first value counts.
    fn at(&self, time: f64) -> Option<[f32; N]> {
        let started = self.0.partition_point(|c| c.start <= time);
        let Some(c) = started.checked_sub(1).map(|i| &self.0[i]) else {
            return self.0.first().map(|c| c.from);
        };
        if time >= c.end {
            return Some(c.to);
        }
        let part = ease(c.easing, ((time - c.start) / (c.end - c.start)) as f32);
        Some(std::array::from_fn(|i| c.from[i] + (c.to[i] - c.from[i]) * part))
    }

    fn sort(&mut self) {
        self.0.sort_by(|a, b| a.start.total_cmp(&b.start));
        self.0.shrink_to_fit();
    }
}

/// Times during which something is on.
#[derive(Clone, Debug, Default)]
struct Switch(Vec<(f64, f64)>);

impl Switch {
    fn is_on(&self, time: f64) -> bool {
        self.0.iter().any(|&(start, end)| start <= time && time < end)
    }
}

/// All commands of a sprite, or those inside of one loop.
#[derive(Clone, Debug, Default)]
struct Commands {
    x: Track<1>,
    y: Track<1>,
    scale: Track<1>,
    stretch: Track<2>,
    rotation: Track<1>,
    colour: Track<3>,
    fade: Track<1>,
    flip_h: Switch,
    flip_v: Switch,
    additive: Switch,
    /// First start and last end.
    span: Option<(f64, f64)>,
    count: usize,
}

fn repeat<const N: usize>(to: &mut Track<N>, from: &Track<N>, shift: f64) {
    to.0.extend(from.0.iter().map(|c| Command { start: c.start + shift, end: c.end + shift, ..*c }));
}

impl Commands {
    fn covers(&mut self, start: f64, end: f64) {
        let (first, last) = self.span.unwrap_or((start, end));
        self.span = Some((first.min(start), last.max(end)));
        self.count += 1;
    }

    /// Reads a line such as `F,0,1000,2000,0,1`. Those with other letters are skipped.
    fn read(&mut self, fields: &[&str]) {
        let number = |i: usize| fields.get(i).and_then(|f| f.trim().parse::<f64>().ok());
        let (Some(kind), Some(start)) = (fields.first(), number(2)) else { return };
        // Without an end, it happens at once.
        let end = number(3).unwrap_or(start).max(start);
        let easing = number(1).unwrap_or(0.0) as u8;
        let values: Vec<f32> = (4..fields.len()).map_while(number).map(|v| v as f32).collect();
        let time = (start, end, easing);
        let is_read = match kind.trim() {
            "F" => add(&mut self.fade, time, &values),
            "S" => add(&mut self.scale, time, &values),
            "V" => add(&mut self.stretch, time, &values),
            "R" => add(&mut self.rotation, time, &values),
            "C" => add(&mut self.colour, time, &values),
            "MX" => add(&mut self.x, time, &values),
            "MY" => add(&mut self.y, time, &values),
            "M" => {
                let part = |from: usize| values.iter().skip(from).step_by(2).copied().collect::<Vec<_>>();
                let pairs = values.len() / 2;
                add(&mut self.x, time, &part(0)[..pairs]) && add(&mut self.y, time, &part(1)[..pairs])
            }
            "P" => {
                let switch = match fields.get(4).map(|f| f.trim()) {
                    Some("H") => &mut self.flip_h,
                    Some("V") => &mut self.flip_v,
                    Some("A") => &mut self.additive,
                    _ => return,
                };
                // Without a duration it stays on, as a property of the image.
                switch.0.push(if start < end { (start, end) } else { (f64::NEG_INFINITY, f64::INFINITY) });
                true
            }
            _ => false,
        };
        if is_read {
            // Short forms list several steps, which follow each other.
            let size = match kind.trim() {
                "V" | "M" => 2,
                "C" => 3,
                _ => 1,
            };
            let steps = (values.len() / size).saturating_sub(1).max(1);
            self.covers(start, start + (end - start) * steps as f64);
        }
    }

    /// Adds the commands of a loop, whose times count from its start.
    fn add_loop(&mut self, start: f64, count: usize, inner: &Self) {
        let Some((first, last)) = inner.span else { return };
        let length = last - first;
        let count = if length > 0.0 { count.clamp(1, 1 + MAX_LOOPED / inner.count.max(1)) } else { 1 };
        for i in 0..count {
            let shift = start + length * i as f64;
            repeat(&mut self.x, &inner.x, shift);
            repeat(&mut self.y, &inner.y, shift);
            repeat(&mut self.scale, &inner.scale, shift);
            repeat(&mut self.stretch, &inner.stretch, shift);
            repeat(&mut self.rotation, &inner.rotation, shift);
            repeat(&mut self.colour, &inner.colour, shift);
            repeat(&mut self.fade, &inner.fade, shift);
            for (to, from) in [
                (&mut self.flip_h, &inner.flip_h),
                (&mut self.flip_v, &inner.flip_v),
                (&mut self.additive, &inner.additive),
            ] {
                // Those that are always on do not have to be repeated.
                let repeated = from.0.iter().filter(|s| i == 0 || s.0.is_finite());
                to.0.extend(repeated.map(|s| (s.0 + shift, s.1 + shift)));
            }
        }
        self.covers(start + first, start + first + length * count as f64);
    }

    fn sort(&mut self) {
        self.x.sort();
        self.y.sort();
        self.scale.sort();
        self.stretch.sort();
        self.rotation.sort();
        self.colour.sort();
        self.fade.sort();
    }
}

/// Returns whether there were enough values.
fn add<const N: usize>(track: &mut Track<N>, time: (f64, f64, u8), values: &[f32]) -> bool {
    let (start, end, easing) = time;
    let (steps, _) = values.as_chunks::<N>();
    let length = end - start;
    match steps {
        [] => return false,
        [only] => track.0.push(Command { start, end, from: *only, to: *only, easing }),
        _ => track.0.extend(steps.windows(2).enumerate().map(|(i, step)| {
            let start = start + length * i as f64;
            Command { start, end: start + length, from: step[0], to: step[1], easing }
        })),
    }
    true
}

#[derive(Clone, Debug)]
struct Animation {
    /// In milliseconds.
    delay: f64,
    /// Whether it stops at the last image.
    once: bool,
}

/// An image, or an animation of several ones.
#[derive(Clone, Debug)]
pub struct Sprite {
    pub layer: Layer,
    origin: [f32; 2],
    position: [f32; 2],
    /// Places in [`Storyboard::files`].
    files: Vec<u32>,
    animation: Option<Animation>,
    commands: Commands,
    /// When it is there, from its first command to the end of its last one.
    pub start: f64,
    pub end: f64,
}

/// What a sprite looks like at some time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// Place in [`Storyboard::files`].
    pub file: usize,
    /// Where its origin is, in a field of 640 by 480. Wide screens show more on the left and right.
    pub position: [f32; 2],
    /// The origin in the image, from 0 to 1.
    pub origin: [f32; 2],
    pub scale: [f32; 2],
    /// Clockwise, in radians.
    pub rotation: f32,
    /// From 0 to 1.
    pub colour: [f32; 3],
    pub opacity: f32,
    pub flip: [bool; 2],
    /// Whether it makes brighter what is behind it.
    pub additive: bool,
}

impl Sprite {
    /// `None` if nothing of it can be seen.
    pub fn at(&self, time: f64) -> Option<State> {
        if time < self.start || time >= self.end {
            return None;
        }
        let c = &self.commands;
        let opacity = c.fade.at(time).map_or(1.0, |v| v[0]).clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return None;
        }
        let scale = c.scale.at(time).map_or(1.0, |v| v[0]);
        let stretch = c.stretch.at(time).unwrap_or([1.0; 2]);
        let scale = [scale * stretch[0], scale * stretch[1]];
        if scale[0] == 0.0 || scale[1] == 0.0 {
            return None;
        }
        let place = |track: &Track<1>, own: f32| track.at(time).map_or(own, |v| v[0]);
        let colour = c.colour.at(time).unwrap_or([255.0; 3]);
        Some(State {
            file: self.files[self.frame(time)] as usize,
            position: [place(&c.x, self.position[0]), place(&c.y, self.position[1])],
            origin: self.origin,
            scale,
            rotation: c.rotation.at(time).map_or(0.0, |v| v[0]),
            colour: colour.map(|v| (v / 255.0).clamp(0.0, 1.0)),
            opacity,
            flip: [c.flip_h.is_on(time), c.flip_v.is_on(time)],
            additive: c.additive.is_on(time),
        })
    }

    fn frame(&self, time: f64) -> usize {
        let Some(animation) = &self.animation else { return 0 };
        let frame = ((time - self.start) / animation.delay).max(0.0) as usize;
        let count = self.files.len();
        if animation.once { frame.min(count - 1) } else { frame % count }
    }

    /// Places in [`Storyboard::files`] of all its images.
    pub fn files(&self) -> impl Iterator<Item = usize> {
        self.files.iter().map(|f| *f as usize)
    }
}

/// A sound that plays at some time.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub time: f64,
    pub file: String,
    /// From 0 to 1.
    pub volume: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Storyboard {
    /// In the order in which they are drawn.
    pub sprites: Vec<Sprite>,
    /// As written, relative to the map's folder.
    pub files: Vec<String>,
    pub sounds: Vec<Sound>,
}

/// A command that contains others.
enum Group {
    Loop {
        start: f64,
        count: usize,
        commands: Box<Commands>,
    },
    /// Happens only while playing, so it is skipped.
    Trigger,
}

#[derive(Default)]
struct Reader {
    out: Storyboard,
    places: HashMap<String, u32>,
    sprite: Option<Sprite>,
    group: Option<Group>,
}

impl Reader {
    fn file(&mut self, name: &str) -> u32 {
        if let Some(&place) = self.places.get(name) {
            return place;
        }
        let place = self.out.files.len() as u32;
        self.out.files.push(name.into());
        self.places.insert(name.into(), place);
        place
    }

    fn end_group(&mut self) {
        if let (Some(Group::Loop { start, count, commands }), Some(sprite)) =
            (self.group.take(), &mut self.sprite)
        {
            sprite.commands.add_loop(start, count, &commands);
        }
    }

    fn end_sprite(&mut self) {
        self.end_group();
        // Without commands it is never shown.
        if let Some(mut sprite) = self.sprite.take()
            && let Some((start, end)) = sprite.commands.span
        {
            sprite.commands.sort();
            (sprite.start, sprite.end) = (start, end);
            self.out.sprites.push(sprite);
        }
    }

    fn read_line(&mut self, line: &str) {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with("//") {
            return;
        }
        let text = line.trim_start_matches([' ', '_']);
        let depth = line.len() - text.len();
        let fields = split(text);
        match depth {
            0 => {
                self.end_sprite();
                self.read_object(&fields);
            }
            1 => {
                self.end_group();
                let number = |i: usize| fields.get(i).and_then(|f| f.trim().parse::<f64>().ok());
                match fields[0].trim() {
                    "L" => {
                        let (start, count) = (number(1).unwrap_or(0.0), number(2).unwrap_or(1.0) as usize);
                        self.group = Some(Group::Loop { start, count, commands: Box::default() });
                    }
                    "T" => self.group = Some(Group::Trigger),
                    _ => {
                        if let Some(sprite) = &mut self.sprite {
                            sprite.commands.read(&fields);
                        }
                    }
                }
            }
            _ => match (&mut self.group, &mut self.sprite) {
                (Some(Group::Loop { commands, .. }), _) => commands.read(&fields),
                (Some(Group::Trigger), _) => {}
                (None, Some(sprite)) => sprite.commands.read(&fields),
                _ => {}
            },
        }
    }

    fn read_object(&mut self, fields: &[&str]) {
        let text = |i: usize| fields.get(i).map_or("", |f| f.trim());
        let number = |i: usize| text(i).parse::<f64>().ok().filter(|n| n.is_finite());
        let is_animation = match text(0) {
            "4" | "Sprite" => false,
            "6" | "Animation" => true,
            "5" | "Sample" => {
                if let Some(time) = number(1) {
                    let volume = (number(4).unwrap_or(100.0) / 100.0).clamp(0.0, 1.0) as f32;
                    self.out.sounds.push(Sound { time, file: text(3).trim_matches('"').into(), volume });
                }
                return;
            }
            _ => return,
        };
        let Some(layer) = Layer::parse(text(1)) else { return };
        let name = text(3).trim_matches('"');
        let (files, animation) = if is_animation {
            let count = number(6).unwrap_or(1.0).clamp(1.0, MAX_FRAMES as f64) as usize;
            let delay = number(7).unwrap_or(0.0).max(1.0);
            let (stem, extension) = name.rfind('.').map_or((name, ""), |dot| name.split_at(dot));
            let names: Vec<String> = (0..count).map(|i| format!("{stem}{i}{extension}")).collect();
            let files = names.iter().map(|n| self.file(n)).collect();
            (files, Some(Animation { delay, once: matches!(text(8), "1" | "LoopOnce") }))
        } else {
            (vec![self.file(name)], None)
        };
        self.sprite = Some(Sprite {
            layer,
            origin: parse_origin(text(2)),
            position: [number(4).unwrap_or(320.0) as f32, number(5).unwrap_or(240.0) as f32],
            files,
            animation,
            commands: Commands::default(),
            start: 0.0,
            end: 0.0,
        });
    }
}

/// Splits at commas, but not inside of quotes.
fn split(line: &str) -> Vec<&str> {
    let mut quoted = false;
    line.split(|c| {
        quoted ^= c == '"';
        c == ',' && !quoted
    })
    .collect()
}

/// Puts in the values of variables, which start with `$`.
fn fill_in<'a>(line: &'a str, variables: &[(&str, &str)]) -> std::borrow::Cow<'a, str> {
    if variables.is_empty() || !line.contains('$') {
        return line.into();
    }
    variables.iter().fold(line.to_string(), |line, (name, value)| line.replace(name, value)).into()
}

impl Storyboard {
    /// Reads the shared `.osb` file, which may be empty, and then the lines of the `[Events]` section of
    /// a difficulty. Those are drawn in front.
    pub fn read<'a>(osb: &str, events: impl IntoIterator<Item = &'a str>) -> Self {
        let mut reader = Reader::default();
        let mut section = "";
        let mut variables: Vec<(&str, &str)> = vec![];
        for line in osb.lines() {
            if line.starts_with('[') {
                section = line.trim();
                // Longer names first, because others can be their beginnings.
                variables.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
            } else if section == "[Variables]" {
                variables.extend(line.trim().split_once('=').filter(|(name, _)| name.starts_with('$')));
            } else if section == "[Events]" {
                reader.read_line(&fill_in(line, &variables));
            }
        }
        reader.end_sprite();
        events.into_iter().for_each(|line| reader.read_line(line));
        reader.end_sprite();
        let mut out = reader.out;
        // Sprites keep their order within a layer.
        out.sprites.sort_by_key(|s| s.layer);
        out.sprites.shrink_to_fit();
        out.sounds.sort_by(|a, b| a.time.total_cmp(&b.time));
        out
    }

    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty() && self.sounds.is_empty()
    }

    /// Whether it shows an image itself, and so takes the place of the background with that name.
    pub fn uses(&self, name: &str) -> bool {
        let plain = |n: &str| n.replace('\\', "/").to_lowercase();
        let name = plain(name);
        self.files.iter().any(|f| plain(f) == name)
    }
}

/// The name of the shared file for a map called `Artist - Title (Creator) [Difficulty].osu`.
pub fn shared_name(map: &str) -> Option<String> {
    let name = map.strip_suffix(".osu")?;
    Some(format!("{}.osb", name[..name.rfind(" [").unwrap_or(name.len())].trim_end()))
}

/// How far a movement has come, with the numbers that storyboards use. `t` goes from 0 to 1.
fn ease(easing: u8, t: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let power_in = |n: i32| t.powi(n);
    let power_out = |n: i32| 1.0 - (1.0 - t).powi(n);
    let both = |f: &dyn Fn(f32) -> f32| {
        if t < 0.5 { f(t * 2.0) / 2.0 } else { 1.0 - f(2.0 - t * 2.0) / 2.0 }
    };
    let elastic_out =
        |t: f32, wave: f32| (2.0f32).powf(-10.0 * t) * ((wave * t - 0.075) * TAU / 0.3).sin() + 1.0;
    let expo_in = |t: f32| if t <= 0.0 { 0.0 } else { (2.0f32).powf(10.0 * (t - 1.0)) };
    let circ_in = |t: f32| 1.0 - (1.0 - t * t).max(0.0).sqrt();
    const BACK: f32 = 1.70158;
    let back_in = |t: f32, s: f32| t * t * ((s + 1.0) * t - s);
    let bounce_out = |t: f32| {
        let part = |shift: f32, rest: f32| 7.5625 * (t - shift) * (t - shift) + rest;
        match t * 2.75 {
            x if x < 1.0 => part(0.0, 0.0),
            x if x < 2.0 => part(1.5 / 2.75, 0.75),
            x if x < 2.5 => part(2.25 / 2.75, 0.9375),
            _ => part(2.625 / 2.75, 0.984375),
        }
    };
    if t >= 1.0 {
        return 1.0;
    }
    match easing {
        1 | 4 => power_out(2),
        2 | 3 => power_in(2),
        5 => both(&|t| t.powi(2)),
        6 => power_in(3),
        7 => power_out(3),
        8 => both(&|t| t.powi(3)),
        9 => power_in(4),
        10 => power_out(4),
        11 => both(&|t| t.powi(4)),
        12 => power_in(5),
        13 => power_out(5),
        14 => both(&|t| t.powi(5)),
        15 => 1.0 - (t * PI / 2.0).cos(),
        16 => (t * PI / 2.0).sin(),
        17 => (1.0 - (t * PI).cos()) / 2.0,
        18 => expo_in(t),
        19 => 1.0 - expo_in(1.0 - t),
        20 => both(&expo_in),
        21 => circ_in(t),
        22 => 1.0 - circ_in(1.0 - t),
        23 => both(&circ_in),
        24 => 1.0 - elastic_out(1.0 - t, 1.0),
        25 => elastic_out(t, 1.0),
        26 => elastic_out(t, 0.5),
        27 => elastic_out(t, 0.25),
        28 => both(&|t| 1.0 - elastic_out(1.0 - t, 1.0)),
        29 => back_in(t, BACK),
        30 => 1.0 - back_in(1.0 - t, BACK),
        31 => both(&|t| back_in(t, BACK * 1.525)),
        32 => 1.0 - bounce_out(1.0 - t),
        33 => bounce_out(t),
        34 => both(&|t| 1.0 - bounce_out(1.0 - t)),
        _ => t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(commands: &str) -> Sprite {
        let text = format!("[Events]\nSprite,Foreground,Centre,\"a.png\",100,50\n{commands}");
        let board = Storyboard::read(&text, []);
        assert_eq!(board.sprites.len(), 1);
        board.sprites[0].clone()
    }

    #[test]
    fn values_move_between_their_commands() {
        let sprite =
            one(" F,0,1000,2000,0,1\n F,0,3000,4000,1,0\n MX,0,1500,,300\n S,0,1000,,0.5\n V,0,1000,,2,1");
        assert_eq!((sprite.start, sprite.end), (1000.0, 4000.0));
        assert_eq!((sprite.at(999.0), sprite.at(1000.0), sprite.at(4000.0)), (None, None, None));
        let s = sprite.at(1250.0).unwrap();
        assert_eq!(
            (s.opacity, s.position, s.scale),
            (0.25, [300.0, 50.0], [1.0, 0.5]),
            "before the first MX"
        );
        assert_eq!(sprite.at(2500.0).unwrap().opacity, 1.0, "it stays between two commands");
        assert_eq!(sprite.at(3750.0).unwrap().opacity, 0.25);
        assert_eq!((s.origin, s.colour, s.additive), ([0.5; 2], [1.0; 3], false));
    }

    #[test]
    fn short_forms_list_several_steps() {
        let sprite = one("_M,0,0,100,0,0,10,20,30,40\n_C,0,0,100,255,0,0\n_P,0,0,,A\n_P,0,50,100,H");
        assert_eq!(sprite.end, 200.0);
        let at = |t: f64| sprite.at(t).unwrap();
        assert_eq!((at(50.0).position, at(150.0).position), ([5.0, 10.0], [20.0, 30.0]));
        assert_eq!(at(150.0).colour, [1.0, 0.0, 0.0]);
        assert_eq!([20.0, 60.0, 120.0].map(|t| at(t).flip[0]), [false, true, false]);
        assert!(at(199.0).additive);
    }

    #[test]
    fn loops_repeat_and_triggers_are_skipped() {
        let sprite = one(
            " L,1000,3\n  F,0,0,100,0,1\n  F,0,100,200,1,0\n T,HitSoundClap,0,9000\n  F,0,0,5000,1\n R,0,1100,,2",
        );
        assert_eq!((sprite.start, sprite.end), (1000.0, 1600.0));
        for start in [1000.0, 1200.0, 1400.0] {
            assert_eq!(sprite.at(start + 50.0).unwrap().opacity, 0.5);
            assert_eq!(sprite.at(start + 100.0).unwrap().opacity, 1.0);
        }
        assert_eq!(sprite.at(1500.0).unwrap().rotation, 2.0);
        let absurd = one(" L,0,2000000000\n  F,0,0,1,0,1");
        assert!(absurd.commands.fade.0.len() <= MAX_LOOPED + 1);
    }

    #[test]
    fn layers_variables_animations_and_sounds() {
        let osb = "[Variables]\n$a=1\n$ab=200\n[Events]\n//Storyboard Layer 3\nSprite,3,1,\"front.png\",0,0\n\
            \u{20}F,0,0,$ab,$a\nAnimation,Background,TopLeft,\"sb\\x.y.png\",0,0,3,50,LoopForever\n F,0,100,1000,1\n\
            Sprite,Pass,Centre,\"never.png\",0,0\nSample,70,0,\"a,b.wav\",50\n";
        let events = ["0,0,\"BG.jpg\",0,0", "Sprite,Background,Centre,\"bg.JPG\",0,0", " F,0,0,10,1"];
        let board = Storyboard::read(osb, events);
        let layers: Vec<Layer> = board.sprites.iter().map(|s| s.layer).collect();
        assert_eq!(layers, [Layer::Background, Layer::Background, Layer::Foreground]);
        assert_eq!(board.sprites[2].at(199.0).unwrap().opacity, 1.0);
        let file = |t: f64| board.files[board.sprites[0].at(t).unwrap().file].as_str();
        assert_eq!([file(100.0), file(160.0), file(260.0)], ["sb\\x.y0.png", "sb\\x.y1.png", "sb\\x.y0.png"]);
        assert_eq!(board.sounds, [Sound { time: 70.0, file: "a,b.wav".into(), volume: 0.5 }]);
        assert!(board.uses("BG.jpg") && !board.uses("other.jpg"));
        assert_eq!(shared_name("A - B [x] (C) [D].osu").unwrap(), "A - B [x] (C).osb");
    }

    #[test]
    fn easings_start_at_0_and_end_at_1() {
        for easing in 0..=34 {
            assert!(ease(easing, 0.0).abs() < 2e-3, "{easing}: {}", ease(easing, 0.0));
            assert!((ease(easing, 0.9999) - 1.0).abs() < 0.03, "{easing}: {}", ease(easing, 0.9999));
            assert!((0..100).all(|i| (-0.6..1.6).contains(&ease(easing, i as f32 / 100.0))), "{easing}");
        }
        assert_eq!((ease(1, 0.5), ease(2, 0.5), ease(5, 0.25)), (0.75, 0.25, 0.125));
    }
}
