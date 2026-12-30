# Assumptions made while building V2

V2 was built in one go, without asking. Where [V2.md](V2.md) left something open, the choice made is listed here, to
be looked at later. The ones most worth a look come first.

## Worth a look first

1. **Snapping to objects nearby** wins over grid snap but not over distance snap. The user chose 9 osu! pixels, and that
   dragged objects snap too. When several are dragged, the closest pair of a dragged and another object counts.
2. **The playfield uses the skin `User` at first**, so it looks different from V1 right after the update. **Default**
   in the settings brings the look of V1 back.
3. **HP and OD suggestions of AiMod are left out**, although V2.md lists them. As far as known, stable shows them only
   for osu!mania.
4. **The offscreen area of AiMod** is x from -64 to 576 and y from -56 to 424, a 4:3 screen, measured at the visible
   edge of the circle. These numbers are not confirmed.
5. **Pasting by beats says when sliders do not fit.** It counts the sliders whose length in beats changed because the
   slider velocity differs, and leaves them alone.
6. **Clicked links are off** until they are turned on in the settings.

## Tabs

- A map in a preview tab becomes permanent when it is edited or has staged changes.
- A narrow tab has at least 84 points. With more tabs than fit, the row scrolls with the wheel.
- Closing the active tab shows its neighbour. Closing the last one leaves an empty window.
- Tabs that were restored but not opened yet hold only their path and position.
- Files of other game modes open as text.
- Tabs are saved in `~/.local/state/osu-stable-editor/session`.

- `Ctrl+W` closes a tab, as the user asked. In stable it is the normal sample set for additions, which is now on
  `Ctrl+Shift+W`. `Ctrl+F4` and the middle mouse button close tabs too.

## Explorer

- It finds the songs folder as the open dialog does. Folders are sorted by artist and title.
- Files next to the difficulties are listed too, down to six folders deep.
- A filter does not open folders. An open folder shows only the difficulties that fit, unless its own name fits.
- `Tab` from the filter marks the first result. Without a filter it marks the open file. `Space` and `Enter` open files
  as in VS Code.
- It is read again when the window gets the focus and after saving. Nothing watches the disk in between.

## Layout

- The status bar shows position, combo and other details of the selection as well, because V1 had them in the panel
  that is gone. Messages are in its middle, and fade out after 5 seconds.
- There is a light theme in the settings. The playfield stays dark in it, because skins and hit objects are made for that.
  Bright colours of text and thin lines, such as those of `.osu` files, are darker in it.
- A value on the left of the status bar lights up for a moment after a key or the wheel changed it.
- The last 8 background images are kept in memory while their maps are open. While another one is read, the one before
  stays, unless the new map has none.
- Selected objects that are not visible are only outlined, behind the visible ones: circles, and the heads and ends of
  sliders. More than 100 outlines get fainter, so that a whole map shows where most objects are and not one yellow area. They cannot be
  clicked. Spinners are left out.
- Objects fade in from nothing and out to nothing. Before, they appeared and vanished at 15%.
- The banner after saving is there for 1 second and then fades out in 0.4 seconds. If saving failed or something is
  worth knowing, it says so and stays for 4 seconds. Clicks go through it.
- The grid is always visible, as the user asked. `T` only turns snapping to it on and off.
- `Ctrl+F` and `Ctrl+K` do the same. They select what is already in the filter of the explorer, so typing starts a new search. It also works while
  another text field has the keys, but not in a dialog.
- After `Enter` on a folder in the search of the open dialog, the list gets the keys.
- The percentage of the song is only in the tooltip of the time.
- The wheel over any window or open menu never moves the song, even if there is nothing to scroll in it.
- A click on the time copies it as `00:01:000 - `, like `Ctrl+C` with nothing selected.
- The speed goes from 25% to 200%. Its handle snaps to steps of 25%, and other speeds can be typed.
- Values in the status bar change the map at once and not staged, because they are meant to be quick. A new green line
  copies everything else that is in effect. If the song plays, it goes to the beat snap tick nearest to where the popup
  was opened. Existing sliders keep their length, as with the timing window.
- The status bar adds no red lines, because these start a new beat. BPM and meter only change the red line in effect.
- The badge of AiMod is red if there is an error among the messages, and yellow otherwise.
- Selected objects are yellow, as the layout file says. A selected slider edge is therefore blue now. In V1 it was
  yellow.
- `Ctrl+Shift+E` shows the explorer and `Ctrl+Shift+H` the history, as in VS Code or close to it.

## Links

- With several editors open, the one that was started or focused last gets the link.
- While a question is open, a link does nothing but say so.
- An unfinished drag is dropped when a link jumps.
- Without a large desktop environment, `xdg-mime` ignores programs whose path has spaces or other unusual characters.
  Turning links on then fails with a message, and changes nothing.
- The desktop file has the path of the program that turned links on. If the program moves, turn it off and on again.

## Pasting between maps

- The beats are used if the red lines differ in time or BPM. Within a map, between difficulties with the same red
  lines, and if one map has no red line, milliseconds are kept as in V1.
- Object times are whole milliseconds. They are first moved to the nearest tick of 1/16, 1/12, 1/9, 1/7 or 1/5, if
  one is at most 1.1 ms later or 0.6 ms earlier. Objects that are off the beat stay off by the same part of a beat.
- The first object goes to the current time. The distances of the others are counted in beats from there, over all red
  lines of both maps.
- The end of a spinner moves by beats too.
- `Ctrl+D` still counts in milliseconds.

## AiMod

- It runs 1.5 seconds after the last change, for the active tab only. Files are looked at in the background.
- "Too close in time" means less than 10 ms after the end of the object before.
- Snapped means at most 1 ms away from a tick of 1/16, 1/12, 1/9, 1/7 or 1/5. Objects on 1/24 or 1/32 are therefore
  reported, although this editor has these divisors.
- Spacing may differ by 10% or 3 pixels, and is not checked from one combo to the next.
- A spinner is taken to appear 400 ms before its start.
- The bitrate is estimated from the size and length of the song.
- Difficulties are recognised by their names, such as Easy or Hard.
- The largest upload is taken to be 5 MB plus 10 MB for each minute, and at most 100 MB.
- The wording follows the osu! wiki.

## Version history

- Versions are in `~/.local/share/osu-stable-editor/history`, compressed. Nothing is recorded before the first save. At
  that point the file from before is kept as **Original**.
- After a rename, the history is found by the content, then by the difficulty's id on the osu! website, then by the
  file name. This only looks at histories whose own file is gone, so a copy starts a new one.
- With more than 1000 versions of a difficulty, the oldest ones without a name are removed.
- If a version cannot be written, the map is saved anyway and a message says so.

## Other files

- `.osu` and `.osb` files have colours by meaning, after the osu! wiki: times, positions, types, sounds, and red or green
  for timing lines. Combo colours are shown in their own colour, made lighter if it could not be read.
- Text can be edited up to 2 MB, and shown up to 64 MB. Files that are not UTF-8 are only shown, because saving would
  change what cannot be read. The ends of lines stay as they were.
- The text of an open map is the one on disk, without unsaved changes. Once it is saved, the map's own tab reads it again,
  which forgets its steps for undo. If that tab has unsaved changes, it stays as it is, and saving it asks first.
- Saved text of maps is in the version history. Unsaved text is lost if the editor crashes, unlike changes to maps.
- The waveform shows the loudest points of 2048 to 4096 parts of the song.
- Playing an audio file pauses nothing else, because only the active tab can play.

## Skins

- The `@2x` images are used once a circle on screen is larger than 128 pixels, and stay in use from then on. Spinners
  always use the normal ones, because they are large.
- Slider bodies have the colours and opacity of osu!(lazer)'s copy of stable's sliders, also without a skin.
- Slider bodies can look like frosted glass instead, which stable does not have. It is off at first. The cheaper kind
  hides objects under a slider, because only the background and the grid are blurred, once per frame.
- Combo numbers are drawn at 0.8 of their size.
- A spinner is drawn in the old style if the skin has a `spinner-background`, even an empty one. It turns at 477 turns
  per minute, as with auto. Its sizes are from memory of stable.
- A grey slider ball no larger than a circle, such as osu!'s own, takes the combo colour and lies on a black disc, as a
  stable user described. A skin's own `sliderb-nd` replaces the disc. Larger grey ones are a glow and stay as they are,
  unless the skin asks for the combo colour.
- The slider ball turns in the direction in which it moves, and its animation is as fast as in osu!(lazer). The image
  `hitcircleselect` is not used.
- Follow points and the follow circle are on at first and can be turned off. Their times and sizes are those of
  osu!(lazer), except that the circle does not pulse at slider ticks and its image is not animated.
- Slider bodies have a faint shadow up to the size of a full hit circle, 25% black at the border, as in osu!(lazer)'s copy
  of stable's sliders.
- Slider ticks are drawn only with a skin, because V1 had none.
- A skin's combo colours are also used on the timeline. They are never written into the map.
- Changed images are read after the skin is chosen again or the editor is restarted.
