# osu-stable-editor

A lightweight osu!standard beatmap editor for Linux that follows the osu!stable editor.
See [DESIGN.md](DESIGN.md) for the goals.

```sh
cargo run --release -- "path/to/map.osu"
```

Building needs the ALSA headers (`libasound2-dev`).

Without a path it opens a file browser in your songs folder. Set `OSU_SONGS_DIR` if it is not found.

## Status

Phases 1 and 2 of the [roadmap](DESIGN.md) are done: loading, saving, display, selection, placement, moving, deleting.
From later phases, undo, beat snapping, slider geometry and editing, stacking, copy and paste, and playback of the song and hitsounds are done as well.
Hitsounds, timing lines and the song setup can be edited too, and selections can be flipped, rotated, scaled and reversed. Distance snap works as well. **File → New difficulty** makes a blank or copied difficulty next to the open one. **File → New beatmap**, or dropping a song on the window, makes a map for a new song.

Breaks, the preview point and the background image can be edited, and **File → Export as .osz** packs the map into the
`Exports` folder next to your songs folder. **File → Import .osz**, or dropping such a file on the window, unpacks a
downloaded map into the songs folder and opens it. If the editor stops with unsaved changes, it offers to restore them the next
time.

Version 2 works more like an IDE:

- Several maps are open in tabs, with a file explorer beside them. Images, songs and text files open as tabs too, and text can be edited there.
- **AiMod** checks the open map, and the **history** keeps a version of every save that can be compared and restored.
- Objects that are pasted into a map with another timing keep their beats.
- The playfield can look like one of your osu! skins.
- The window can be dark or light.
- The playfield can be shown as with Easy, Hard Rock or Hidden, also while editing.
- Clicked `osu://edit` timestamps jump in the open map, if this is turned on in the settings.

**Settings** in the menu bar holds settings that stable does not have, in sections. They are saved in
`~/.config/osu-stable-editor/settings.conf`.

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
