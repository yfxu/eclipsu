//! Reads how loud a song is in the background, and draws it on the timeline.

use egui::{Color32, Context, Mesh, Painter, Rect, pos2};
use osu_audio::waveform::{Detail, read_detail};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

#[derive(Default)]
pub struct SongWave {
    /// The song that is shown or being read.
    file: Option<PathBuf>,
    reading: Option<Receiver<Result<Detail, String>>>,
    cancelled: Arc<AtomicBool>,
    shown: Option<Detail>,
}

impl Drop for SongWave {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl SongWave {
    /// Reads a song if it is another one than before, without waiting for it. Returns why it could
    /// not be read, once.
    pub fn follow(&mut self, ctx: &Context, file: Option<&Path>) -> Result<(), String> {
        if self.file.as_deref() != file {
            // Stops reading the one before.
            *self = Self::default();
            self.file = file.map(Path::to_path_buf);
            if let Some(file) = self.file.clone() {
                let (send, reading) = channel();
                let (ctx, cancelled) = (ctx.clone(), self.cancelled.clone());
                self.reading = Some(reading);
                std::thread::spawn(move || {
                    if send.send(read_detail(&file, &cancelled)).is_ok() {
                        ctx.request_repaint();
                    }
                });
            }
        }
        let result = match self.reading.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return Ok(()),
            Some(Err(TryRecvError::Disconnected)) => Err("it is damaged".into()),
            Some(Ok(result)) => result,
        };
        self.reading = None;
        self.shown = Some(result?);
        Ok(())
    }

    pub fn shown(&self) -> Option<&Detail> {
        self.shown.as_ref()
    }
}

/// Draws the part of a song that is in `area`. The time at the left edge is `from`, in milliseconds
/// of the file, and `zoom` is in points per millisecond.
pub fn paint(painter: &Painter, wave: &Detail, area: Rect, from: f64, zoom: f32, colour: Color32) {
    if wave.loudest <= 0.0 {
        return;
    }
    // Always whole groups of the same parts, or the picture would flicker while it moves.
    let mut group = 1;
    while (group as f64 * wave.part) as f32 * zoom < 1.0 {
        group *= 2;
    }
    let step = group as f64 * wave.part;
    let to = from + f64::from(area.width() / zoom);
    let first = (from / step).floor().max(0.0) as usize;
    let last = ((to / step).ceil().max(0.0) as usize + 1).min(wave.parts.len().div_ceil(group));
    let mut mesh = Mesh::default();
    for i in first..last {
        let end = ((i + 1) * group).min(wave.parts.len());
        let parts = &wave.parts[i * group..end];
        let (low, high) = parts.iter().fold((0.0_f32, 0.0_f32), |a, p| (a.0.min(p.0), a.1.max(p.1)));
        let x = area.left() + ((i as f64 + 0.5) * step - from) as f32 * zoom;
        // A thin line stays where it is silent.
        let height = |value: f32| area.center().y - value / wave.loudest * area.height() / 2.0;
        mesh.colored_vertex(pos2(x, height(high) - 0.5), colour);
        mesh.colored_vertex(pos2(x, height(low) + 0.5), colour);
        if i > first {
            let n = mesh.vertices.len() as u32;
            mesh.add_triangle(n - 4, n - 3, n - 2);
            mesh.add_triangle(n - 3, n - 2, n - 1);
        }
    }
    painter.add(mesh);
}
