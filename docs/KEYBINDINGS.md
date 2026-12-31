# Keybindings

Source: the osu! wiki's [keyboard shortcut reference](https://osu.ppy.sh/wiki/en/Client/Keyboard_shortcuts)
and [compose page](https://osu.ppy.sh/wiki/en/Client/Beatmap_editor/Compose), read on 2026-12-28.
They are defined in `src/keymap.rs`. These are the defaults: **Settings → Keybinds** changes them.
On macOS, Cmd does what Ctrl does here.

## Implemented

| Shortcut | Action |
| :-- | :-- |
| `1` `2` `3` `4` | Select, circle, slider, spinner |
| `Ctrl+O` | Go to the list of difficulties, see [below](#difficulties) |
| `Ctrl+S` | Save |
| `Ctrl+Shift+I` | Import a beatmap |
| `Ctrl+N` / `Ctrl+Shift+N` | New difficulty / new beatmapset |
| `Ctrl+Shift+O` | Open or close the settings |
| `Ctrl+F` or `Ctrl+K` | Search songs: go to the filter of the explorer, and show the explorer if it is hidden. `Enter` there goes to the first result |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+W` or `Ctrl+F4` | Close the tab. A middle click on the tab does too |
| `Ctrl+Shift+E` | Show or hide the explorer |
| `Ctrl+Shift+A` | Show or hide AiMod |
| `Ctrl+Shift+H` | Show or hide the version history |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo. Undoing a deletion selects again what was selected. What a held key changes until it is released is one step |
| `Ctrl+A` / `Delete` | Select all / delete |
| `Ctrl+X` / `Ctrl+C` / `Ctrl+V` | Cut / copy / paste at the current time |
| `Ctrl+D` | Clone the selection one measure and one tick after it ends |
| `Space` or `C`, `X` | Play or pause, play from the start |
| `Ctrl+Up` / `Ctrl+Down`, with `Shift` | Playback speed by 25%, by 5%, when nothing is selected |
| `Q` | New combo |
| `Alt+Q` | Next combo colour, see [below](#combo-colours) |
| `W` / `E` / `R` | Whistle / finish / clap |
| `Shift` + `Q` `W` `E` `R` | Sample set: automatic, normal, soft, drum |
| `Ctrl` + `Q` `E` `R`, `Ctrl+Shift+W` | Sample set of the additions: automatic, soft, drum, and normal |
| `Ctrl+G` | Reverse the selection. A single slider keeps its hitsounds at their times, unless the settings say otherwise |
| `Ctrl+H` / `Ctrl+J` | Flip the selection horizontally / vertically |
| `Ctrl+.` / `Ctrl+,` | Rotate the selection by 90° clockwise / anticlockwise |
| `Ctrl+Shift+R` / `Ctrl+Shift+S` | Rotate / scale the selection by any amount. `Enter` applies, `Esc` cancels |
| `Ctrl+Shift+D` | Create a polygon of circles from the current time. `Enter` applies, `Esc` cancels |
| `Ctrl+Shift+F` | Convert the selected slider to a stream. `Enter` applies, `Esc` cancels |
| `Ctrl+Shift+M` | Merge the selected sliders into one, see [below](#merging-sliders-and-tumours) (not in stable) |
| `Ctrl+=` / `Ctrl+-`, with `Shift` | Slider velocity by 0.01x, by 0.1x, see [below](#slider-velocity) (not in stable) |
| `T`, hold `Shift` | Grid snap, temporary toggle. The grid stays visible |
| `Y`, hold `Alt` | Distance snap, temporary toggle |
| `Alt+wheel` on the playfield, with `Shift` | Distance spacing by 0.1x, by 0.01x |
| `G`, `Ctrl+1`–`4` | Cycle grid size, set grid size |
| `L` | Lock notes |
| `J` / `K` | Nudge selection one tick back / forward |
| `Ctrl+arrows` | Nudge selection by 1 pixel. Without a selection, left/right jumps between bookmarks |
| `Left` / `Right`, with `Shift` | Seek one tick, four ticks |
| `Up` / `Down` | Next / previous timing point |
| `Esc` | Close the front window, or cancel. See [below](#to-check-against-stable) |
| `F4` | Song setup |
| `F6` | Timing and control points |
| `Ctrl+P` / `Ctrl+Shift+P` | Add a red / green line at the current time |
| `Ctrl+I` | Delete the line in effect at the current time, except the first red one |
| `Ctrl+B` / `Ctrl+Shift+B` | Add a bookmark at the current time / remove the nearest one less than 2 seconds away |
| `Alt+Up` / `Alt+Down` | Master volume by 5% |
| `Z` / `V` | First / last object. Again: start / end of the song |
| `Shift+1`–`9` | Beat snap divisor |
| Wheel, with `Shift` | Seek one tick, four ticks. Further backward while the song plays, twice as far unless the settings say otherwise |
| `Ctrl+wheel` / `Alt+wheel` on the timeline | Beat snap divisor / timeline zoom. Up shows a shorter time, with more room between objects |
| Right click | Delete (select tool), and the whole selection if the object is a part of it. Toggle new combo (other tools), finish a slider or spinner |

### Changing the keys

In **Settings → Keybinds**, click a key and press the new one. `Esc` keeps the old one, and a right click removes
it, so that a command can have no key at all. Each command can have two. Changes are staged until **Save keys**, which is
not possible while two commands have the same key. **Reset all to default** is staged too.

`Esc`, `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, the mouse, the wheel and keys inside of windows and lists cannot be changed.

### Tabs and explorer

| Mouse | Action |
| :-- | :-- |
| Click a file | Open it in the preview tab, which the next click uses again. Its name is in italics |
| Double click a file or the preview tab | Open it in a tab of its own, or keep the tab |
| Right click a file | Edit an `.osu` file as text, or show the file in the file manager |
| Drag a tab | Move it to another place in the row. `Esc` cancels |
| Wheel on the tabs | Scroll, if there are more than fit |
| Drag the edge of the explorer or lower panel | Change its size |

Editing a file in the preview tab keeps the tab.

While typing in a text file, `Ctrl+S`, `Ctrl+W`, `Ctrl+Tab` and the search keep working. The other keys go to the text, such
as `Ctrl+Z` for its own undo.

| Keys in the explorer | Action |
| :-- | :-- |
| `Tab` or `Shift+Tab` | Switch between the filter and the list |
| `Up` / `Down` in the list | Mark another file or folder |
| `Space` or `Enter` on a folder | Open or close it |
| `Space` on a file | Open it in the preview tab. The list keeps the keys |
| `Enter` on a file | Open it in a tab of its own, which gets the keys |
| `Right` / `Left` in the list | Open the folder / close it, or go to the folder around it |
| `Esc` | Leave the explorer |

### Difficulties

The list below the explorer has the difficulties of the open mapset. A click on its title folds it.

| Keys after `Ctrl+O` | Action |
| :-- | :-- |
| `Up` / `Down` | Open the difficulty above or below in the preview tab, at the same time of the song |
| `Enter` | Keep the tab, and leave the list |
| `Esc` | Leave the list |

All other shortcuts keep working. A click opens a difficulty too, and a double click keeps its tab.

### Dialogs for files

These choose a song, a background, a beatmap to import or the songs folder.

| Keys | Action |
| :-- | :-- |
| `Tab` | Switch between the search and the list. It starts in the list |
| `Up` / `Down` in the list | Mark another file or folder. |
| `Left` or `Backspace` in the list | Leave the folder. It is marked in the one above |
| `Right` in the list | Go into the marked folder |
| `Enter` | Take what is marked |
| Letters in the search | Filter the list. The arrow keys move the text cursor |

### Distance snap

While it is on, a new object goes to the distance from the end of the object before it that fits the time between
them. A dragged object keeps that distance too. The distance wins over grid snap. The status bar shows the spacing, from
0.1x to 6x, and changes it.

The button turns red if the distance leads out of the playfield. Objects then stop at the edge, unless **Keep objects
inside the playfield** is turned off in the settings.

Where the slider velocity changes between two objects, the one at the new or dragged object counts, as in stable.
The settings can switch this to the previous object's velocity.

### Selecting

On the playfield and the timeline alike. A range can start in one and end in the other. Where objects overlap, the mouse
takes a selected one first, and otherwise the one on top.

| Mouse | Action |
| :-- | :-- |
| Click, `Ctrl` + click | Select one object, add or remove one |
| `Shift` + click | Select every object from the last clicked one to this one. With `Ctrl`, keep the rest selected |
| Drag beside the objects | Select the objects in that area or time |
| Drag an object | Move the selection. `Shift` switches grid snap on the playfield and turns off beat snap on the timeline |

### Editing a slider

Point at a slider to see its control points, or select it to keep them. The points of a slider that is not selected can
be dragged at once, except for the first one: dragging there moves the whole slider. In a selection of several objects,
the slider under the mouse shows its points too. Dragging one of them, except for the first, selects only that slider.

| Mouse | Action |
| :-- | :-- |
| Drag a control point | Move it, also the first one. Beside the control points, the head, body and end move the whole slider |
| `Ctrl` + click the body, or a place without an object | Add a control point there to the only selected slider. It can be dragged right away |
| Double click or `Ctrl` + click a control point | Switch it from white to red (a corner), to green (Catmull), and back to white. Green changes the whole slider, see below. The first and last ones stay as they are |
| Right click a control point | Remove it, or turn a red one white. On the first one it deletes the slider |
| Drag the end on the timeline, where the cursor changes | Add or remove repeats, or change a spinner's end |
| `Shift` + drag the end on the timeline | Change the length in beat snap ticks (not in stable) |
| `Alt` while drawing or finishing a slider, or + drag a control point | The slider ends at its last control point, and not on a beat snap tick (not in stable) |
| `Alt` + drag the end on the timeline | Change the duration and keep the shape, by changing the slider velocity. With `Shift` too, the end leaves the beat snap ticks (not in stable) |

A `.osu` file has one curve type per slider, so one green control point makes the whole slider a Catmull curve. The
red points it had come back when a click ends that, unless they were moved meanwhile.

### Slider velocity

`Ctrl+=` and `Ctrl+-` change the velocity of the selected sliders, or with nothing selected the one at the current time.
The sliders last as long as before, so they get longer or shorter. `Alt` + drag changes the duration instead.

Both use the green line at the slider, or add one. All other sliders keep their velocity: where it would change,
another green line is added. Everything is one undo step. Both are refused while the timing window has staged changes.

### Merging sliders and tumours

These are in the **Edit** menu and the toolbar. Stable has neither.

**Merge sliders** makes one slider of the selected ones. Each has to start where the one before it ends, up to 5 osu!
pixels away, and none may have repeats. The new slider has the velocity, combo and body hitsound of the first one, and
the end hitsound of the last one.

**Slider tumours** opens a window for the shape, side, number and size of the tumours, and the part of the slider that has
them. The playfield shows the result right away. `Enter` applies, `Esc` cancels. The slider velocity goes up so that
the slider lasts as long as before, unless that is turned off.

### Drawing

**View → Draw on the playfield**, or the pen in the toolbar, opens a window with pens.

| Mouse | Action |
| :-- | :-- |
| **Brush**: drag | Draw by hand |
| **Line**: drag | Draw a straight line |
| **Curve**: drag, then move and click | Draw a line, then bend it |
| Right click a line | Remove it |
| **Edit map** | The mouse edits the map again. The drawing stays |

**Undo** removes the last line and **Clear** all of them. The drawing stays when the window is closed. It belongs to its tab
and is never saved.

### Combo colours

The dots under **New combo** are the map's combo colours, with a ring around the current one. A click gives the combos
of the selected objects that colour, and any object stands for its whole combo. As in stable, the combos after them
shift too. With nothing selected, the next object starts a new combo in that colour. A second click takes that back.
`Alt+Q` goes through the colours in the same way.

### Hitsounds

The keys, the buttons on the right and the lists on the left change all selected objects. For a slider that
means its body and every edge. With nothing selected they apply to the objects placed next, and stay on.

To change one edge of a slider, select the slider, then click its head, a repeat or its end on the timeline.
Clicking its head or tail on the playfield selects every edge in that place, so with repeats it can be
several. Selected edges get a red outline. Click them again, or click the slider's body, to go back to the
whole slider.

### Status bar

| Mouse and keys | Action |
| :-- | :-- |
| `−` / `+` | Step the beat snap, grid size or distance spacing. The spacing changes by 0.1x, with `Shift` by 0.01x |
| Click the beat snap or grid size | Choose one from a list |
| Click the spacing | Type it. `Enter` takes it, `Esc` keeps the old one |
| Click SV, BPM, meter, sample set, volume or the kiai star | Change it in a popup |
| Custom set in the sample set's popup | Choose the hitsound files: 0 are the default ones, 1 the map's, and 2 and up those with that number |
| `Enter` in the popup | Change the timing line that is in effect. Without a green line, SV gets a new one |
| `Shift+Enter` in the popup | Save it as a new green line at the current time. Not for BPM and meter |

These changes apply at once, as one undo step. They are refused while the timing window has staged changes.

### Mods

**EZ**, **HR** and **HD** beside the speed show the map as with Easy, Hard Rock and Hidden, during playback and while
paused. They apply to all tabs, are off at every start, and never change the file. They have no keys at first, but can
get some in **Settings → Keybinds**.

The map can be edited meanwhile. Hard Rock shows it upside down, so everything goes the other way in the file: what is
moved up on the screen moves down there. The position in the status bar is that of the file. With Hidden, objects can
be clicked even when they have faded out.

### Playback speed

Drag the handle beside the seek bar. It snaps to steps of 25%, with `Shift` to 5%. A double click goes back to 100%. A
click on the number lets you type any whole percentage from 25 to 200.

### Timing window

| Mouse and keys | Action |
| :-- | :-- |
| Click, `Ctrl` + click, `Shift` + click | Select one line, add or remove a line, select up to a line |
| Click the coloured dot | Go to the line's time |
| Double click a value | Type another one. `Enter` takes it, `Esc` keeps the old one. Kiai is turned on or off |
| `−` / `+` for the offset | 2 ms. `Ctrl`: 1 ms, `Shift`: 10 ms |
| `−` / `+` for the BPM | 1 BPM. `Ctrl`: 0.25, `Shift`: 5 |
| **Show current** | Select the line in effect at the current time, and scroll to it |
| `Ctrl+A` / `Delete` | Select all lines / delete the selected ones, if the window was clicked last |

Changes apply to all selected lines. A new offset moves all of them by the same distance.

Changes are staged, shown in yellow, until **Apply** puts them into the map as one undo step. `Ctrl+P`,
`Ctrl+Shift+P` and `Ctrl+I` are staged too while the window is open. If the window was clicked last, `Ctrl+Z`
and `Ctrl+Y` undo and redo staged changes. Closing the window, opening another map or quitting asks first if
changes would be lost.

### Timing tab

The **Timing** tab of the lower panel has the same table, also with **Show current**. Its changes apply at once, and each is one undo step. It opens
with **View → Timing lines** or its button in the top right corner, and can get a shortcut in the settings.

### Song setup

Changes are staged until **Apply**, as in the timing window. **Settings → Behaviour** can attach both windows to the
lower panel.

### Breaks

**Edit → Insert break** fills the gap at the current time. Drag the ends of a break on the timeline to change it, and
hold `Shift` to ignore the beat snap.

### Pasting

Pasted objects replace those that start at the same times.

`Ctrl+C` puts a timestamp such as `01:26:101 (1,2,3) - ` on the system clipboard and keeps the complete
objects inside the editor. `Ctrl+V` pastes those objects. If a different timestamp was copied since then,
for example from a modding post, it goes to that time and selects the objects instead.

Within a map and between difficulties with the same red lines, pasted objects keep their distances in milliseconds.
In a map with other red lines they keep their beats. Sliders keep their shape and length in pixels. If that makes them
last another number of beats there, a message says how many.

### Copying the time

A click on the time in the bottom left corner copies it, such as `01:26:101 - `.

## Agreed with a stable user from memory

Whistle, finish and clap stay on after placing an object, and apply to the body of a whole slider too.
Clicking the head or end of a selected slider on the playfield selects all edges in that place,
and the timeline selects single ones. Wheel down seeks forward, `Up` goes to the next timing point, and `Ctrl+arrow` nudges by one osu! pixel.

## To check against stable

- **`Esc`.** Stable leaves the editor. Here it closes a menu or dialog, cancels a placement, closes the front window, or
  clears the selection, in this order. Each press does one of them.
- **`Ctrl+D`.** The wiki says "1 measure after last selected object", but stable was seen to add one more tick.
  Whether it counts from the start or the end of that object is unknown. Here it is the end.
- **`Ctrl+Up` / `Ctrl+Down`** change the speed in stable and also nudge the selection. Here the selection wins.

## Not implemented yet

| Shortcut | Phase |
| :-- | :-- |
| `F3` (timing tab) | 6 |
| `Ctrl+L`, `Ctrl+N`, double click | 6 |
