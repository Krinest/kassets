# Mockup of the models made by a script

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strip at the top is
not part of the window: states, theme, size, and the keys.
`index.html#state=error&theme=light&size=small` opens a state directly. It starts from the
[mockup of 0.4](../0.4/README.md), whose choices hold; its states are under `From 0.4`.

The design is in [`docs/scripts.md`](../../scripts.md). This page says what the window does with it.

**Everything can be tried by hand, and the scripts are really run**: `chair.luau`, `caster.luau` and
`shelf.luau` are those of [`docs/scripts/`](../../scripts/). Drag `Width`. Write `s.widht`. Remove a line of
the back. Write a `while true do end`.

## What is false

| | |
|---|---|
| The interpreter | A small reader of Luau written for this page, which knows what these scripts need and little more. It does not check types. Kassets will use the one of Luau |
| The shapes | Made by the page, with the functions of the design. The counts of triangles are its own |
| The textures | Drawn by the page. No picture is read, whatever the script names |
| The light in the hollows | Rough. It comes a moment after a gesture |
| The disk, the other editor, the exports | Nothing is written nor read. `Out of date` is really computed, from the texts and the variants |
| The time to run | Slower than what is expected of Kassets |

## Decisions

**One panel, two sides**

- `Parts | Script` at its top, `Ctrl E`. It is the same model: neither the camera, nor what is chosen, nor the
  trial changes.
- **The script takes 42 % of the window**, from 400 to 600 px, and the model stays beside. 300 px hold no line
  of code. Over the whole window, one would write without seeing.
- A dot on the side where something waits: on `Parts` what is not kept, on `Script` what is not saved.

**The settings, above the parts**

- The controls are those of a part: the name, the slider, the number, the round arrow when it is no longer as
  written. `2 changed`, and a menu: `As written`, `Write them in the script`.
- **Either the settings or the part.** Both do not fit in 300 x 700. Choosing a part folds the settings to
  their title, and opening them lets the part go.
- A setting that did nothing is grey, and still works: `Arm height` without armrests.
- `Detail` is the last one, apart. It is for the eye and has no dot.
- While one drags, the chair follows and the camera waits.

**The script**

- One tab for each script it uses. `caster.luau` has a tab beside `chair.luau`: changing it changes the five
  casters.
- **It is run while one types**, after a quarter of a second of rest.
- **An error takes nothing away.** The last good model stays, with one line over it. The line of the text is
  red, and the message is at the foot, always at the same place: under the line it would push the text while
  one types. A click on either goes there.
- After half a second a run says its time, with `Stop`.
- **A part marks its lines, a line outlines its parts.** From a part, the icon `<>` opens the script there.

**Saved by hand**

- `Save` is there when there is something to save, in the place of `Keep`: `Ctrl S` does what the foot of the
  panel says.
- `Undo` in the message, `Ctrl Z` in the text, the round arrow for the text as saved.
- **Saved elsewhere**: taken at once when the text of the window is as saved, and the lines that changed are
  lit a moment. When it is not, `chair.luau changed on the disk`: `Take it`, or `Keep mine`.
- Closing the tab asks once and shows the lines.
- The text can be opened in one's own editor from here: the window is for a small change, and to see.

**Exports**

- A button in the line over the picture, with the number of those that are out of date. Its list says from what
  and when each was made. `Export` again is one click for one, one for all.
- The button says what will really happen: `Export`, `Replace`, `Save and export`, `Keep and export`.
- What the file cannot hold is said before.

**A folder that nobody asked to run**

- The question is in the place of the picture, when a script is chosen, not when the folder is opened: most
  folders have none, and one answers better in front of what it is about. `Read it` shows the text.
- In the library a script that was never run has a sign in place of its picture.

**Put aside**

- The script and the parts side by side: at 1100 px, 300 px are left for the model.
- A button `Run`: one would forget it, and look at a model that is not the one of the text.
- The message on the line of the error, for the reason above.
- The settings in a window over the view: they would hide what they change.

## What the kit lacks

An editor of code, and a panel that goes from one width to another: see
[`docs/scripts.md`](../../scripts.md#what-the-kit-lacks).

## Not sure

- **A large number of settings.** Ten fit at 960 px high and scroll at 700. As built, forty scroll too, under the
  names of their groups: groups that fold are not there.
- **The lines of a part** are those that were called to make it: for the seat, also the lines of `cushion`,
  which makes the back too. It is right, and may surprise.
- **`Ctrl S` for two gestures**, by the side that is shown. The button says which one, if one looks at it.
- **Trusting a whole project** for one script.
