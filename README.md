# eclipsu

A lightweight osu!standard beatmap editor for Windows, Linux and macOS that follows the osu!stable editor.
See [DESIGN.md](DESIGN.md) for the goals.

## Building

1. Install a current stable Rust, 1.96 or later, with [rustup](https://rustup.rs).
2. Install what your system needs besides:

   | System | Needs |
   | --- | --- |
   | Debian, Ubuntu, Mint | `sudo apt install build-essential pkg-config libasound2-dev` |
   | Fedora | `sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel` |
   | Arch | `sudo pacman -S --needed base-devel alsa-lib` |
   | Windows | Visual Studio Build Tools with **Desktop development with C++** |
   | macOS | `xcode-select --install` |

3. Build it in the folder of this repository:

   ```sh
   cargo build --release
   ```

The program is then `target/release/eclipsu`, or `target\release\eclipsu.exe` on Windows. The first build takes some
minutes, later ones less. If the computer runs out of memory, build fewer parts at once with `cargo build --release -j 2`.

To build and start it at once, with or without a map:

```sh
cargo run --release -- "path/to/map.osu"
```

## Songs folder

The songs folder of osu! is searched in the usual places. If it is not found, choose it under **Settings → Folders**.
The variable `OSU_SONGS_DIR` works too.

## Differences between the systems

- Clicked `osu://edit` timestamps only open here on Linux. Pasting them works everywhere.
- On macOS, Cmd does what Ctrl does elsewhere.
- The packages are not signed. Windows and macOS ask before they start the editor for the first time. On macOS, allow it
  under **System Settings → Privacy & Security**.

## Status

Phases 1 and 2 of the [roadmap](DESIGN.md) are done: loading, saving, display, selection, placement, moving, deleting.
From later phases, undo, beat snapping, slider geometry and editing, stacking, copy and paste, and playback of the song and hitsounds are done as well.
Hitsounds, timing lines and the song setup can be edited too, and selections can be flipped, rotated, scaled and reversed. Distance snap works as well. **File → New difficulty** makes a blank or copied difficulty next to the open one. **File → New beatmapset**, or dropping a song on the window, makes a map for a new song.

Breaks, the preview point and the background image can be edited, and **File → Export as .osz** packs the map into the
`Exports` folder next to your songs folder. **File → Import .osz**, or dropping such a file on the window, unpacks a
downloaded map into the songs folder and opens it. If the editor stops with unsaved changes, it offers to restore them the next
time.

Version 2 works more like an IDE:

- Several maps are open in tabs, with a file explorer beside them. Images, songs and text files open as tabs too, and text can be edited there.
- **AiMod** checks the open map, and the **history** keeps a version of every save that can be compared and restored.
- Objects that are pasted into a map with another timing keep their beats.
- The difficulties of the open mapset are listed below the explorer. `Ctrl+O`, then up and down, switches between them.
- Timing lines can be changed in the lower panel without opening the timing window.
- The slider velocity changes with `Ctrl+=` and `Ctrl+-`, or by dragging the end of a slider with `Alt`. Other sliders keep theirs.
- Control points can be made Catmull, and `Alt` lets a slider end off the beat.
- Sliders can be **merged**, and get **tumours** with a preview on the playfield.
- A button opens the page of the open difficulty on the osu! website.
- **Pens** draw over the playfield, for guides that are not part of the map.
- The timeline can show the waveform of the song, and the playfield the storyboard. Both are off at first.
- The playfield can look like one of your osu! skins.
- The window can be dark or light.
- A **toolbar** has new difficulties and beatmapsets and everything in the Edit menu.
- The playfield can be shown as with Easy, Hard Rock or Hidden, also while editing.
- Clicked `osu://edit` timestamps jump in the open map, if this is turned on in the settings.

**Settings** in the menu bar holds settings that stable does not have, in sections. They are saved in `settings.conf`:

| System | Folder |
| --- | --- |
| Linux | `~/.config/eclipsu` |
| Windows | `%LOCALAPPDATA%\eclipsu` |
| macOS | `~/Library/Application Support/eclipsu` |

On Windows and macOS, the version history and the copies of unsaved changes are there as well.

- [Progress and next steps](docs/PROGRESS.md)
- [Keybindings](docs/KEYBINDINGS.md)
- [Compatibility notes](docs/COMPATIBILITY.md)
- [Plan of version 2](docs/V2.md) and the [assumptions](docs/ASSUMPTIONS.md) made while building it

## Layout

- `crates/core`: beatmap model and editing logic. No dependencies, so its tests build in seconds.
- `src`: window, input and rendering (egui with OpenGL).

## Tests

```sh
cargo test --workspace
# Also check real maps (colon-separated folders):
OSU_CORPUS="$HOME/.local/share/osu-wine/osu!/Songs" cargo test -p osu-core -- --nocapture
```

## Releases

Set the version in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and commit both. A tag with the same version, such as
`v0.2.0`, then builds the packages for all systems, checks everything and publishes a release. Started by hand, the
**Release** workflow only builds the packages. `scripts/package.sh <target>` builds one of them.

## Licence

[MIT](LICENSE). The packages contain a list of the licences of the libraries.
