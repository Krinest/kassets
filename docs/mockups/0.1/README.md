# Mockup of the first window (0.1)

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strip at the
top is not part of the window. It gives the states, the theme, the size, the window without tabs,
and the keys. `index.html#state=eye&theme=light&size=small` opens a state directly.

The picture is real 3D, drawn by a few lines of WebGL on neutral objects made for this file. It
shows how the camera moves, not what the renderer will look like. Reading times are simulated.

## Decisions

- **The library is the list and the view, side by side.** One click or ↑ ↓ shows a model. Two
  clicks or Enter open it in a tab: the list slides away and the model stays where it was.
- **The name of the folder is the button that changes it.** There is no top bar: with no search in
  0.1, it would be empty.
- **All that acts on the picture is in one bar under it.** Nothing permanent covers the model.
- **Eye level is a way to look, not a page.** It unfolds three number fields. The same values are
  held by the mouse: up and down for the height, the wheel for the distance. They stay when the
  model changes, so a small object looks small. The distance goes from the eye to the centre of
  the object, measured on the ground, and the eye looks at that centre.
- **The reference comes with the sizes.** A person of 1.75 m, or a can of 11.5 cm for an object
  under 50 cm. It has its own shadow, and the picture of the model does not change.
- **The background of the picture is the same in both themes**, since the same request must give
  the same picture (`docs/design.md`, rule 4).
- **While a model loads**, the last one stays, dimmed, and can still be turned. The dimming waits
  120 ms, so that a fast model does not blink.
- **A model that cannot be read** takes the place of the picture: which file, why, what to do. The
  list keeps a mark on it. A missing texture is a grey checker, with a notice that unfolds to the
  paths.
- The first model found is shown at once, so an opened folder never shows an empty view.
- The keys are in the tooltips of the buttons, and nowhere else in the window.

## What comes next, and where

| Version | What | Where |
|---|---|---|
| 0.2 | Search | A field between the name of the folder and the list, in the same column |
| 0.2 | Thumbnails | At the left of each row, which is already high enough (46 px). The column can be widened, and becomes a grid |
| 0.2 | Categories | They replace the folder on the second line, and group the list |
| 0.3 | The chosen part | A panel of 300 px at the right of the view, which gets narrower. At 1100 px wide it leaves 800 px in a tab, 500 px in the library, where the bar then has to fold its views into a menu |

## What the kit lacks

- `Segmented` takes four words at most, and always has one chosen. The named views are six, and
  none is chosen once the model has been turned by hand.
- `Tabs` has no icon, no closing, and no tab that comes or goes.
- A number field with its unit, two buttons, the arrow keys and the wheel. No slider is needed in
  0.1, so #36 can stay in 0.3.
- `ProgressRing` exists only around a button. Here it stands alone, in a row and in the notice.
- A focus ring for a list where the keys move the choice.
- The page of an empty state (icon, title, path, buttons): `EmptyLine` is a line.

The view itself, its lines of size and their labels belong to Kassets, not to the kit.

## To settle

- **Tabs are in #27, for 0.2**, while #8 asks for them here. I would bring opening and closing a
  tab into 0.1, and leave finding them again at the next start in 0.2. Without them, the row goes
  and nothing else moves: the `Tabs` button of the strip shows it.
- **Sharp or smooth pixels** (#13) and **what `ka inspect` says** (#14: triangles, parts,
  materials) have no place in the window: none of #17 to #20 asks for one. If they are wanted in
  0.1, the first is a button of the bar, and the second unfolds from the name of the model.
