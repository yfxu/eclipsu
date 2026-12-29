//! Lightweight osu!standard beatmap editor.

// The only exception is the OpenGL code in `rendering::sliders`.
#![deny(unsafe_code)]

mod app;
mod export;
mod input;
mod recovery;
mod rendering;
mod session;
mod settings;
mod sounds;
mod ui;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        // Used to merge the overlapping parts of each slider body.
        depth_buffer: 24,
        viewport: egui::ViewportBuilder::default()
            .with_app_id("osu-stable-editor")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([480.0, 360.0]),
        ..Default::default()
    };
    eframe::run_native(
        "osu! editor",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, path.as_deref())?))),
    )
}
