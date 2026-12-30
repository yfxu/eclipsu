# Progress and next steps

For picking up the work in a new session. Last updated 2026-12-29.

Read first: [DESIGN.md](../DESIGN.md) (goals and phases), [COMPATIBILITY.md](COMPATIBILITY.md) (what is known about
stable, and what is only assumed), [KEYBINDINGS.md](KEYBINDINGS.md) (shortcuts, and those still missing).

## State

Everything below works. All 289 tests pass, clippy is clean, and the release build is current.

**V2 is built** in the git branch `v2`, and `master` still has V1. The user has tried it, and the first
round of findings is fixed.

| Phase | Done | Missing |
| :-- | :-- | :-- |
| 1 Foundation, 2 Basic editor | All | |
| 3 Timing and sliders | Slider editing, snapping, stacking, timing window (`F6`) | |
| 4 Editing workflow | Undo, copy and paste, flip, rotate, scale, reverse, polygon circles, slider to stream | |
| 5 Audio and hitsounds | Song and hitsound playback, volumes, hitsound editing | |
| 6 Advanced | Song setup (`F4`), combo colours, choosing the colour of a combo, new difficulty, background image, distance snap, bookmarks, map for a new song, breaks, preview point, `.osz` export and import, recovery after a crash | |
| V2, see [V2.md](V2.md) | Tabs, explorer, denser layout, clickable timestamps, pasting by beats, AiMod, version history, other files as tabs, skins | HP and OD suggestions of AiMod |
| 7 Compatibility and optimisation | Checks against real maps | See "Open points" |

## Next steps

1. The user goes through [ASSUMPTIONS.md](ASSUMPTIONS.md), which lists what was decided without asking.
2. When the user is happy with it, `v2` is merged into `master`.

These were never part of V2:

1. Commands to resnap all notes, move all notes in time, and recalculate slider lengths.
2. Snaking sliders and hit animations.
3. `Ctrl+L` (revert to saved) and `Ctrl+N` (clear all notes).
4. The points below.

## Open points

- Stable opens a new difficulty made here, but only after `F5`. It would be nice if it found it by itself.
- A map with many kinds of edits has not been opened in stable yet.
- The savings of the 30 fps option were not measured on the real screen.
- Clicked links were only tested in a temporary home folder with a stand-in for osu!, not with a browser.
- Skins were compared with stable only from memory, spinners least of all.
- Memory is about 140 MB with a small map open. The goal is under 100 MB idle and under 200 MB in typical use.

## Decisions by the user

- Mapset Verifier is out of scope for V2. The checker covers what stable's AiMod does.
- Tempo tapping is out of scope. It was built and removed again. So is the metronome, which mostly helps with tapping.
- Windows that edit map settings (timing, song setup) stage their changes until **Apply**, and warn before losing them.
- Settings that stable does not have go in the separate **Settings** window. It has a list of sections on the
  left: behaviour, appearance, audio and performance. Each fits without scrolling.
- The user knows stable well: ask about its behaviour instead of guessing, and record the answer in COMPATIBILITY.md.

## Where things are

- `crates/core/src/beatmap/`: the `.osu` model. Lines that were not edited are written back unchanged.
- `crates/core/src/editor/`: editing logic, one file per topic. Every change goes through `Editor::commit` and is one
  undo step. Changes shown before they are applied are `Previews`. Staged timing is a `TimingDraft`.
- `crates/audio/`: decoding, time stretching, mixing and playback.
- `src/app.rs`: runs each `Action`, dialogs and views. `src/app/tabs.rs`: tabs, and what belongs to one map (`MapTab`).
  `src/app/panels.rs`: the regions of the window. `src/keymap.rs`: shortcuts. `src/input.rs`: actions and the wheel. `src/ui/`: windows, explorer and views of
  other files. `src/rendering/`: playfield, timeline, slider bodies and skins.
- `src/layout.rs`: sizes and colours. A test compares them with `docs/v2-layout.toml`, so change that file first.
- `src/aimod.rs` and `src/history.rs`: the lower panel. The rules are in the core, in `editor/aimod.rs` and
  `editor/versions.rs`.
- `src/links.rs`: clicked `osu://` links. `src/session.rs`: the tabs of the last start.
- `src/recovery.rs`: copies of unsaved changes. `src/export.rs` and `src/import.rs`: `.osz` packages.
- `src/app/tests.rs`: drives the whole interface without a real window.

## Checking a change

```sh
OSU_CORPUS="$HOME/.local/share/osu-wine/osu!/Songs" scripts/check.sh   # everything below, partly in parallel
scripts/window.py copy-of-a-map.osu 'key F4' 'shot /tmp/a.png'         # a look at the real window
scripts/measure.sh copy-of-a-map.osu                                   # time for each part of a frame
```

The first runs `cargo test`, `cargo clippy`, `cargo fmt --check` and the release build. The user restarts the editor to
get a new build, so it has to be current after each change.

- Always pass `--workspace`. Other feature sets rebuild the dependencies.
- The real maps are only read. Never write to the songs folder.
- `scripts/window.py` uses temporary folders for settings, recovery files and exports. Open a copy of a map with it.
- The project is in a local git repository without a remote. Each finished change is one commit.
- Update the README, KEYBINDINGS.md, COMPATIBILITY.md and this file with each feature.
