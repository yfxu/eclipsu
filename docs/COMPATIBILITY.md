# Compatibility notes

How closely this editor follows osu!stable, and what each claim rests on.

## Confirmed with real maps

Measured by `crates/core/tests/corpus.rs` on local stable-saved maps.

| Behaviour | Evidence |
| :-- | :-- |
| An unmodified file is saved byte for byte | All 198 files |
| Object times are beat ticks truncated to whole milliseconds | 78,836 of 86,615 objects match when truncated, 45,060 when rounded |
| Slider velocity is narrowed to `f32` before use, so 3/4 beat can be `121.499996292114` | 39,623 of 40,346 slider lengths are on the beat grid to 0.001 px |

| MP3 files start after the encoder padding that LAME or Lavc wrote in the file, and at the first sample if there is none | Objects match the sound equally well in both groups: median lag 23 ms (27 files) and 26 ms (12 files) |
| Hitsounds are found in the map's folder, then in the skin, then in `osu!gameplay.dll` | All 242,340 hitsounds of 173 local maps have a file |
| Saving renames the file to `Artist - Title (Creator) [Difficulty].osu` after one of these was changed, without characters that Windows forbids | Confirmed by a stable user. 172 of 173 local files have this name |
| Changing the base slider velocity leaves the length of sliders alone | Confirmed by a stable user |
| Slower playback keeps the pitch of the song | Confirmed by a stable user |
| Sounds come 23 ms after their object's time in the audio file, so the song offset in the settings can be set to 23. It is 0 by default | Median over 48 songs, `crates/audio/examples/align.rs` |
| Bookmarks are sorted whole milliseconds without duplicates, on the first line of `[Editor]`. Maps without any have no such line | All 122 local files with bookmarks, and the 52 without |
| Polygon circles are centred on the playfield, with settings for the distance snap, the angle and the number of points | Confirmed by a stable user |
| A stream with a chosen number of circles is spread evenly over the slider's duration, with the last one at its end. It follows repeats back and forth | Confirmed by a stable user |
| Moving a slider keeps its head and its end inside the playfield, but a new slider may be drawn to the outside | Confirmed by a stable user |
| Stable opens a difficulty created here, after `F5` in song select | Tested by a stable user |
| Stable opens a map for a new song made here, and an exported `.osz` with an edited break | Tested by a stable user |
| Circles and slider bodies are drawn at 59/64 of the radius in which they can be hit | The hit circle built into stable is 118 of 128 pixels wide, and the source of osu!(lazer) uses the same edge for slider bodies |
| A break starts 200 ms after the object before it ends, and ends when the next object appears | 141 and 142 of the 159 breaks in local maps, within 1 ms. The others were probably moved by hand |
| Stable's exports are called `Artist - Title.osz` in the `Exports` folder next to `Songs` | The 2 local exports |
| A newly placed or pasted object replaces one that starts at the same time | Reported by a stable user |
| A new object is put exactly on a visible circle, slider head or slider end that is close to it | Reported by a stable user, for placed and dragged objects. The distance is a setting, 9 osu! pixels at first |
| Selected objects are outlined at any time, so that `Ctrl+A` shows the whole map | Reported by a stable user |
| Distance snap measures from the end of a slider, not from its head | Distances after sliders are multiples of a tenth of the spacing in 5,827 of 22,102 pairs from the end and 3,818 from the head. Chance gives 3,804 |
| Green lines change the distance of distance snap, although the osu! wiki says that only the base slider velocity counts | 3,967 of 17,926 pairs fit with green lines (chance: 2,721), and 3,295 without (chance: 3,190) |
| If the slider velocity changes between two objects, distance snap uses the one at the new or dragged object | Confirmed by a stable user |
| With distance snap, a dragged object keeps its distance from the one before it, the distance wins over the grid, and objects stop at the playfield's edge | Confirmed by a stable user |

The 23 ms are probably the delay with which stable plays hitsounds, which mappers line up with the music by ear.

About 5% of sliders are longer than their curve and extend past the last point. The share is the same for
linear, Bezier and perfect curves, so it comes from the maps rather than from the curve calculations.

## Based on knowledge of stable, not yet compared with it

- Adding and removing bookmarks can be undone.
- An object 1 ms away counts as being at the same time when another is placed there. One that is still going on, such
  as a slider, stays. Pasting, moving and polygon circles replace nothing.
- The shortest break is 650 ms, which is from memory. The shortest local one is 685 ms.
- An object placed or moved into a break pushes it away, as part of the same undo step. The longer part of the break
  stays, or none if that is shorter than 650 ms. A stable user confirmed that stable does about the same, but not
  whether its limit is in milliseconds or beats.
- Breaks can be changed by dragging their ends, as confirmed by a stable user. That the ends snap to the beat is
  assumed.
- A polygon starts at the top and goes clockwise, one circle per beat snap tick, and may leave the playfield.
- A stream by distance snap has one circle per beat snap tick and ends where the slider's path does, so it takes
  another time than the slider unless the spacing is 1x. Distances are measured along the curve.
- Stream circles on a slider's edges take the hitsounds of these edges. The others get only the slider's sample sets.
- With several objects dragged, distance snap applies to the first one. It does nothing after a spinner, during
  another object, or for the control points of a slider.
- Slider bodies: the combo colour lightened in the middle, a little darker at the edge and 70% opaque, as in
  osu!(lazer)'s copy of stable's sliders.
- Curve flattening: Bezier tolerance, 50 steps per Catmull segment, one arc segment per 8 px.
- Perfect curves with more than three points are treated as Bezier.
- Stacking, for formats before and from v6.
- Combo colours: the first combo uses `Combo2`. Spinners end a combo but never advance the colour.
- Slider end times are truncated to whole milliseconds.
- New sliders are cut to the longest length on the beat grid.
- Changing a control point fits the slider's length to its curve again, on the beat grid. Lengths set by
  other tools are lost at that point, but not when the slider is only moved.
- Adding or removing a control point picks the curve type again. Catmull and multi-point linear sliders
  keep theirs.
- Not from stable: a control point has Catmull as a third state. Files store the curve type per slider, not per point.
- Repeats added to a slider with edge hitsounds use the slider's own hitsound and sample sets.
- A spinner counts as number 1 in a copied timestamp.
- Within a map, pasted objects keep their distances in whole milliseconds and sliders keep their length, so they can be
  1 ms off the beat, or off the grid where the slider velocity differs.
- Flips and quarter turns are around the playfield's centre, as in the osu! wiki. Objects may end up outside the
  playfield after rotating or scaling, as confirmed by a stable user.
- Scaled sliders get the longest length on the beat grid that fits the new curve, as confirmed by a stable user.
- Reversing keeps new combos at the same places in the pattern (confirmed by a stable user), and swaps the hitsounds of slider ends (see below for a single slider). Sliders
  keep their length, so they end at another time if the velocity differs at their new place. A curve that goes on
  after the slider's end is cut there. Whole pixels move about 1 in 600 real sliders by more than 3 px.
- Maps in formats before v5 are not shifted by 24 ms, as stable is said to do.
- Hitsounds follow the osu! wiki's file format page: sample sets, indexes, and a custom file replacing all
  other sounds of its object.
- Hitsound changes to a whole slider apply to its body and all edges. An addition counts as on if all edges
  have it, because the body often differs in real maps (6,609 local sliders have a whistle on every edge but
  not on the body).
- Changing a slider's hitsound writes the sounds and sets of every edge, as in all local maps that have any.
- New timing lines copy the volume, sample set, kiai and velocity in effect at that time. Red lines come before
  green ones at the same time, as in all 224 such pairs in local maps.
- Changing a line leaves the objects alone unless an option in the timing window is on. All are off at first,
  as in the wiki's screenshot of stable. Keeping objects on their beats also moves the green lines, and
  sliders keep their length when the velocity changes, both as confirmed by a stable user. Bookmarks and the
  preview time are not moved.
- Timing points up to 5 ms after an object still decide its hitsounds.
- Hitsounds quieter than 8% are played at 8%.
- Slider ticks closer than 10 ms to the end are left out, and before format v8 their distance ignores slider
  velocity.
- AiMod follows the messages on the osu! wiki. Its limits that the wiki does not give are in
  [ASSUMPTIONS.md](ASSUMPTIONS.md).
- Skins: 128 pixels are a full circle, numbers are drawn at 0.8 of their size and overlap by 2 pixels less if the skin
  does not say, an approach circle starts at 4 times its size, and the sizes and speed of spinners.
- The normal hitsound is always played, even if a skin turns `LayeredHitSounds` off.

## Deliberate differences

- The background image fills the whole area around the playfield. Its position in the file is ignored, and videos are
  not shown. The settings can hide or dim it, or replace it by one colour from black to white.
- Storyboards are off by default. If shown, they fill 640 by 480 osu! pixels, or 854 by 480 with `WidescreenStoryboard`.
  The Pass layer is always shown and the Fail layer never. Commands that wait for a trigger (`T`) are skipped. Hard Rock
  does not turn them upside down. The background image is left out if the storyboard uses the same file.
- Spinners always fade out in 100 ms, whatever the fade-out duration in the settings is. The user says that stable does this.
- Unsaved changes are copied to `~/.local/state/eclipsu/recovery` (other systems: see the [README](../README.md)) after 5 seconds, and offered when the
  difficulty is opened after a crash. Staged changes in a window are not included.
- A chosen background is copied next to the map and never replaces a file. It changes only the open difficulty.
- An export contains every file in the map's folder, except hidden ones and packages. Unsaved changes have to be
  saved first. It replaces an older export of the same name.
- The skin for hitsounds is chosen in the settings and is `User` at first. It does not follow stable's setting.
- The look of the playfield comes from a skin chosen in the settings, `User` at first. Of its animations only
  those of the slider ball and the follow points are used. `hitcircleselect` is not, and the timeline keeps this editor's look.
- Objects pasted into a map with other red lines keep their beats instead of milliseconds.
- `Ctrl+N` makes a new difficulty, and `Ctrl+Shift+N` a new beatmapset.
- `Ctrl+W` closes a tab. In stable it is the normal sample set for additions, which is `Ctrl+Shift+W` here.
- `Ctrl+Tab` switches tabs. In stable it is live mapping mode, which this editor does not have.
- Not in stable: `Alt` on control points and slider ends, `Ctrl+=` and `Ctrl+-` for the slider velocity, merging
  sliders, tumours, and pens. See [KEYBINDINGS.md](KEYBINDINGS.md#slider-velocity). Merged sliders and tumours are
  ordinary Bezier sliders in the file, and have not been opened in stable yet.
- AiMod runs by itself, each kind of message can be hidden, and HP and OD suggestions are left out.
- Every save is kept in the version history, in `~/.local/share/eclipsu/history`.
- Clicked `osu://edit` links can go to this editor instead of osu!. This is off by default.
- `Shift` + click selects a range of objects.
- The playfield can be shown with Easy, Hard Rock and Hidden. Sizes, times and the flip are those of the osu! wiki, and
  the fading of Hidden is that of osu!(lazer). Hidden has no approach circles, not even on the first object. Stacks are
  computed again. HP and OD are left out, because nothing shows them. AiMod and breaks always use the map's own values.
- A slider that is reversed alone keeps its hitsounds at their times. The settings can turn this off.
- Combo colours are chosen with the dots under **New combo**, and not in a menu. A colour goes to the whole combo of a
  selected object, which starts no new combo there. Later combos shift, as confirmed by a stable user.
- While the song plays, the wheel goes back twice as far as forward. The settings can change this.
- All shortcuts can be changed or removed in the settings.
- Selected objects are outlined at any time, and pointing at a slider shows its control points.
- **File → Import .osz** unpacks a map into a new folder in the songs folder, named like the file, and opens it. If the
  folder exists, nothing in it is changed and its map is opened. osu! finds the new map by itself or after `F5` in the song
  selection (assumed). The package itself stays where it is.
- Playback can show 30 frames per second to save power. This is off by default.
- A map for a new song gets the folder `Artist - Title`, with a copy of the song called `audio.mp3` (or `.ogg`,
  `.wav`). It is created only after the names were entered. It has no timing, and the settings that are assumed to be
  stable's defaults.
- Keeping objects inside the playfield can be turned off in the settings, with and without distance snap.
  It is on by default, as in stable.
- Distance snap can use the slider velocity at the previous object instead of the new one. This is off by default.
- A new difficulty is written to disk at once, with `BeatmapID:0`. A blank one keeps red and green lines,
  bookmarks and the song setup, but no breaks. A stable user confirmed
  the lines and bookmarks. The rest was not compared with stable.
- A file is not renamed if another one already has the new name. It is saved under its old name.
- Tapping the tempo and the metronome are out of scope.
- Song setup writes only the lines of settings that were changed.
- Song setup has no audio tab. The timing window sets samples and volumes.
- The timing window stays open next to the editor and has Apply and Close instead of OK and Cancel.
- The last red line cannot be deleted.
- How long objects stay visible after they end can be set in the settings. The default, 700 ms, is
  meant to match stable but was not measured.
- Spinners sound only at their end. The spinning sound is not played.
- Without a stable install, only the map's own hitsounds can be heard.
- Slider length can be changed without touching the control points, with `Shift` on the timeline.
- Objects cannot be pasted between two running editors, or to and from stable. Only timestamps can.
- 1/24 and 1/32 beat snap are available.
- Saving stops with a question if another program (such as Mapping Tools) changed the file.
- Files that are not valid UTF-8 are refused, because saving them would damage them.
- Saving keeps the file's format version. Stable always upgrades it.
- Placing an object at the time of an existing one keeps both.
