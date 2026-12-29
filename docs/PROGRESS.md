# Progress and next steps

For picking up the work in a new session. Last updated 2026-12-29.

Read first: [DESIGN.md](../DESIGN.md) (goals and phases), [COMPATIBILITY.md](COMPATIBILITY.md) (what is known about
stable, and what is only assumed), [KEYBINDINGS.md](KEYBINDINGS.md) (shortcuts, and those still missing).

## State

Everything below works. All 191 tests pass, clippy is clean, and the release build is current.

| Phase | Done | Missing |
| :-- | :-- | :-- |
| 1 Foundation, 2 Basic editor | All | |
| 3 Timing and sliders | Slider editing, snapping, stacking, timing window (`F6`) | |
| 4 Editing workflow | Undo, copy and paste, flip, rotate, scale, reverse, polygon circles, slider to stream | |
| 5 Audio and hitsounds | Song and hitsound playback, volumes, hitsound editing | |
| 6 Advanced | Song setup (`F4`), combo colours, new difficulty, background image, distance snap, bookmarks, map for a new song, breaks, preview point, `.osz` export, recovery after a crash | |
| 7 Compatibility and optimisation | Checks against real maps | See "Open points" |

## Next steps

The user is planning a V2 with tabs and a file explorer. The plan is in [V2.md](V2.md), and nothing of it has been
started. It begins with step 1, tabs, in a separate git branch. What follows is not part of it.

1. Commands to resnap all notes, move all notes in time, and recalculate slider lengths.
2. Follow points, snaking sliders and hit animations.
3. `Ctrl+L` (revert to saved) and `Ctrl+N` (clear all notes).
4. The points below.

## Open points

- Stable opens a new difficulty made here, but only after `F5`. It would be nice if it found it by itself.
- A map with many kinds of edits has not been opened in stable yet.
- A map made for a new song, a break edited here, and an exported `.osz` have not been opened in stable yet.
- The savings of the 30 fps option were not measured on the real screen.
- What stable does when objects are pasted onto others is not known.
- Memory is about 127 MB with a small map open. The goal is under 100 MB idle and under 200 MB in typical use.

## Decisions by the user

- Mapset Verifier is out of scope for V2. The checker covers what stable's AiMod does.
- Tempo tapping is out of scope. It was built and removed again. So is the metronome, which mostly helps with tapping.
- Windows that edit map settings (timing, song setup) stage their changes until **Apply**, and warn before losing them.
- Settings that stable does not have go in the separate **Editor settings** window.
- The user knows stable well: ask about its behaviour instead of guessing, and record the answer in COMPATIBILITY.md.

## Where things are

- `crates/core/src/beatmap/`: the `.osu` model. Lines that were not edited are written back unchanged.
- `crates/core/src/editor/`: editing logic, one file per topic. Every change goes through `Editor::commit` and is one
  undo step. Changes shown before they are applied are `Previews`. Staged timing is a `TimingDraft`.
- `crates/audio/`: decoding, time stretching, mixing and playback.
- `src/app.rs`: runs each `Action`, dialogs and views. `src/input.rs`: shortcuts. `src/ui/`: windows.
  `src/rendering/`: playfield, timeline and slider bodies.
- `src/recovery.rs`: copies of unsaved changes. `src/export.rs`: `.osz` packages.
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
