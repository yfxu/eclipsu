# Progress and next steps

For picking up the work in a new session. Last updated 2026-12-31.

Read first: [DESIGN.md](../DESIGN.md) (goals and phases), [COMPATIBILITY.md](COMPATIBILITY.md) (what is known about
stable, and what is only assumed), [KEYBINDINGS.md](KEYBINDINGS.md) (shortcuts, and those still missing).

## State

Everything below works. All 346 tests pass, clippy is clean, and the release build is current.

**V2 is built.** The user tries each build. All work goes into `master`; the branch `v2` was deleted on 2026-12-31.

Windows, macOS and GitHub Actions support is written, but only partly tried: see "Before the public release".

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
2. The points in the next section.

### Notes of the user from 2026-12-30

All are done, but the user has not tried them yet. What was decided without asking is in
[ASSUMPTIONS.md](ASSUMPTIONS.md#notes-of-2026-12-30). To decide by the user:

- Whether Song setup and the timing window should always be attached to the lower panel. It is an option now
  (**Settings → Behaviour**).
- Storyboards lack videos, triggers and the Fail layer.

### Additions to stable from 2026-12-30

Done, but not tried by the user yet: `Alt` on control points and slider ends and while drawing sliders, Catmull points,
keys for the slider velocity, merging
sliders, tumours, drawing on the playfield, **Show current** in the timing tables, and buttons for the history, the timing
lines and the beatmap page. All that a held key changes is one undo step. What was decided without asking is in [ASSUMPTIONS.md](ASSUMPTIONS.md#additions-to-stable-2026-12-30).

### Before the public release

The user wants to share the editor with friends. Decided: MIT licence, Windows and Linux (macOS if possible), releases
built by GitHub Actions, and the name `eclipsu`, chosen on 2026-12-30. The
repository on GitHub is still called `idesu`. The first start under the new name moves the settings, the history and
the link handler from `osu-stable-editor` (`folders::follow_rename`).

- The workflows in `.github/workflows` have never run. The first push runs `check.yml`: look at its result.
- Real Windows, sound on Windows, and running on macOS at all are untested. From Linux, only
  `scripts/other-systems.sh` was used, and one look at the Windows window in Wine.
- `scripts/package.sh` was changed after the last full package was built, to keep local paths of the Rust sources out
  of the program. Build one package again and search it for the home folder.
- Shortly before the repository becomes public, and only after asking again: replace the author's address in the whole git
  history with their GitHub no-reply address, and force-push. All old commit ids change.
- An icon and a desktop entry, `--version` and `--help`, clicked links on Windows and macOS (Linux only so
  far), and a cleanup of these documents.

These were never part of V2:

1. Commands to resnap all notes, move all notes in time, and recalculate slider lengths.
2. Snaking sliders and hit animations.
3. Stable's `Ctrl+L` (revert to saved) and `Ctrl+N` (clear all notes). `Ctrl+N` makes a new difficulty here.
4. The points below.

## Open points

- Stable opens a new difficulty made here, but only after `F5`. It would be nice if it found it by itself.
- A map with many kinds of edits has not been opened in stable yet.
- The savings of the 30 fps option were not measured on the real screen.
- Clicked links were only tested in a temporary home folder with a stand-in for osu!, not with a browser.
- Skins were compared with stable only from memory, spinners least of all.
- Memory is about 140 MB with a small map open. The goal is under 100 MB idle and under 200 MB in typical use.

- The clicks for changed values were never listened to, only seen to open the sound device. The user has to judge the
  sound and the volume.
- The volume popup, "Clicked timestamps open here" and single keybinds have no right click to reset them.

## Decisions by the user

- Mapset Verifier is out of scope for V2. The checker covers what stable's AiMod does.
- Tempo tapping is out of scope. It was built and removed again. So is the metronome, which mostly helps with tapping.
- Windows that edit map settings (timing, song setup) stage their changes until **Apply**, and warn before losing them.
- Settings that stable does not have go in the separate **Settings** window. It has a list of sections on the
  left: behaviour, appearance, objects, audio, performance, folders and keybinds. A right click
  on a setting resets it to its default: new ones get this through `resettable` in `src/ui/settings_window.rs`.
- The user knows stable well: ask about its behaviour instead of guessing, and record the answer in COMPATIBILITY.md.

## Where things are

- `crates/core/src/beatmap/`: the `.osu` model. Lines that were not edited are written back unchanged.
- `crates/core/src/editor/`: editing logic, one file per topic. Every change goes through `Editor::commit` and is one
  undo step. `velocity.rs` changes the velocity of single sliders, `shapes.rs` merges them and adds tumours.
  Changes shown before they are applied are `Previews`. Staged timing is a `TimingDraft`.
- `crates/audio/`: decoding, time stretching, mixing and playback.
- `src/app.rs`: runs each `Action`, dialogs and views. `src/app/tabs.rs`: tabs, and what belongs to one map (`MapTab`).
  `src/app/panels.rs`: the regions of the window. `src/keymap.rs`: shortcuts. `src/input.rs`: actions and the wheel. `src/ui/`: windows, explorer and views of
  other files. `src/rendering/`: playfield, timeline, slider bodies and skins.
- `src/layout.rs`: sizes and colours. A test compares them with `docs/v2-layout.toml`, so change that file first.
- `src/aimod.rs` and `src/history.rs`: the lower panel. The rules are in the core, in `editor/aimod.rs` and
  `editor/versions.rs`.
- `src/links.rs`: clicked `osu://` links. `src/session.rs`: the tabs of the last start.
- `src/folders.rs`: where settings, songs and skins are on each system. `src/links_elsewhere.rs` stands in for
  `src/links.rs` outside Linux. `src/feedback.rs` and `crates/audio/src/click.rs`: the clicks for changed values.
- `src/recovery.rs`: copies of unsaved changes. `src/export.rs` and `src/import.rs`: `.osz` packages.
- `src/app/tests.rs`: drives the whole interface without a real window.

## Checking a change

```sh
OSU_CORPUS="$HOME/.local/share/osu-wine/osu!/Songs" scripts/check.sh   # everything below, partly in parallel
scripts/window.py copy-of-a-map.osu 'key F4' 'shot /tmp/a.png'         # a look at the real window
scripts/measure.sh copy-of-a-map.osu                                   # time for each part of a frame
scripts/other-systems.sh                                               # Windows and macOS, only before a push
```

The first runs `cargo test`, `cargo clippy`, `cargo fmt --check` and the release build. The user restarts the editor to
get a new build, so it has to be current after each change.

- Always pass `--workspace`. Other feature sets rebuild the dependencies.
- The real maps are only read. Never write to the songs folder.
- `scripts/window.py` uses temporary folders for settings, recovery files and exports. Open a copy of a map with it.
- The remote is a private GitHub repository. Commit and push only when the user asks.
- Do not build for Windows or macOS during local development. Run `scripts/other-systems.sh` before a push instead.
- `scripts/measure.patch` must still apply: `git apply --check scripts/measure.patch`. Otherwise repair it.
- The laptop has frozen during builds. Keep `CARGO_BUILD_JOBS` at about 4.
- Update the README, KEYBINDINGS.md, COMPATIBILITY.md and this file with each feature.
