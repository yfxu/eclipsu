//! Automatic stacking of overlapping objects.

use super::HitObject;
use super::path::Vec2;

const STACK_DISTANCE: f32 = 3.0;

/// What stacking needs to know about an object.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub start: f64,
    pub end: f64,
    pub head: Vec2,
    /// Position at `end`: the head again after an even number of slides.
    pub tail: Vec2,
    /// Position at the far end of the curve, whatever the number of slides.
    pub path_end: Vec2,
}

/// Returns each object's stack height. `window` is preempt time times leniency.
pub fn stack_heights(objects: &[HitObject], bodies: &[Body], window: f64, version: i32) -> Vec<i32> {
    if version >= 6 { current(objects, bodies, window) } else { legacy(objects, bodies, window) }
}

fn near(a: Vec2, b: Vec2) -> bool {
    a.distance(b) < STACK_DISTANCE
}

fn current(objects: &[HitObject], b: &[Body], window: f64) -> Vec<i32> {
    let mut h = vec![0; objects.len()];
    for first in (1..objects.len()).rev() {
        // `i` walks down the stack while `n` scans all earlier objects.
        let mut i = first;
        if h[i] != 0 || objects[i].is_spinner() {
            continue;
        }
        let from_slider = objects[i].is_slider();
        for n in (0..first).rev() {
            if objects[n].is_spinner() {
                continue;
            }
            let gap = b[i].start - if from_slider { b[n].start } else { b[n].end };
            if gap > window {
                break;
            }
            if from_slider {
                if near(b[n].tail, b[i].head) {
                    h[n] = h[i] + 1;
                    i = n;
                }
                continue;
            }
            if objects[n].is_slider() && near(b[n].tail, b[i].head) {
                // Objects on a slider's end shift down-right instead of moving the slider.
                let offset = h[i] - h[n] + 1;
                for j in n + 1..=first {
                    if near(b[n].tail, b[j].head) {
                        h[j] -= offset;
                    }
                }
                break;
            }
            if near(b[n].head, b[i].head) {
                h[n] = h[i] + 1;
                i = n;
            }
        }
    }
    h
}

/// The algorithm used for format versions before 6.
fn legacy(objects: &[HitObject], b: &[Body], window: f64) -> Vec<i32> {
    let mut h = vec![0; objects.len()];
    for i in 0..objects.len() {
        if h[i] != 0 && !objects[i].is_slider() {
            continue;
        }
        let mut end = b[i].end;
        let mut slider_stack = 0;
        for j in i + 1..objects.len() {
            if b[j].start - window > end {
                break;
            }
            if near(b[j].head, b[i].head) {
                h[i] += 1;
                end = b[j].end;
            } else if near(b[j].head, b[i].path_end) {
                slider_stack += 1;
                h[j] -= slider_stack;
                end = b[j].end;
            }
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Beatmap;

    fn heights(lines: &str, version: i32, tails: &[(usize, f32, f32)]) -> Vec<i32> {
        let text = format!("osu file format v{version}\n[HitObjects]\n{lines}");
        let map = Beatmap::parse(text.as_bytes()).unwrap();
        let mut bodies: Vec<Body> = map
            .objects
            .iter()
            .map(|o| {
                let head = Vec2::from(o.pos);
                let t = f64::from(o.time);
                Body { start: t, end: t, head, tail: head, path_end: head }
            })
            .collect();
        for &(i, x, y) in tails {
            bodies[i].tail = Vec2::new(x, y);
            bodies[i].path_end = Vec2::new(x, y);
        }
        stack_heights(&map.objects, &bodies, 500.0, version)
    }

    #[test]
    fn circles_stack_towards_the_first() {
        assert_eq!(heights("9,9,0,1,0\n9,9,100,1,0\n9,9,200,1,0\n", 14, &[]), [2, 1, 0]);
        assert_eq!(heights("9,9,0,1,0\n9,9,900,1,0\n", 14, &[]), [0, 0]);
        assert_eq!(heights("9,9,0,1,0\n9,9,100,1,0\n9,9,200,1,0\n", 5, &[]), [2, 1, 0]);
    }

    #[test]
    fn circles_on_a_slider_end_shift_down() {
        let lines = "0,0,0,2,0,L|50:0,1,50\n50,0,100,1,0\n50,0,200,1,0\n";
        assert_eq!(heights(lines, 14, &[(0, 50.0, 0.0)]), [0, -1, -2]);
    }
}
