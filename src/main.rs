//! Lightweight osu!standard beatmap editor.

// The only exceptions are the OpenGL code in `rendering::sliders` and `rendering::glass`.
#![deny(unsafe_code)]

mod aimod;
mod app;
mod export;
mod history;
mod import;
mod input;
mod keymap;
mod layout;
mod links;
mod recovery;
mod rendering;
mod session;
mod settings;
mod sounds;
mod ui;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    if path.as_deref() == Some(links::ARGUMENT.as_ref()) {
        std::process::exit(links::open(&std::env::args().nth(2).unwrap_or_default()));
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        // Used to merge the overlapping parts of each slider body.
        depth_buffer: 24,
        viewport: egui::ViewportBuilder::default()
            .with_app_id("osu-stable-editor")
            .with_inner_size([1203.0, 802.0])
            .with_min_inner_size(layout::MINIMUM),
        ..Default::default()
    };
    eframe::run_native(
        "osu! editor",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, path.as_deref())?))),
    )
}

/// Starts another program without waiting for it.
fn start(mut command: std::process::Command) -> std::io::Result<()> {
    use std::process::Stdio;
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    // Otherwise it stays in the list of processes after it ends.
    std::thread::spawn(move || child.wait());
    Ok(())
}
