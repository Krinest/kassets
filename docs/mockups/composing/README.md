# Mockup of a scene composed by hand

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strip at the top is
not part of the window: states, theme and size, then the same gesture on the command line.
`index.html#state=wall&theme=light&size=small` opens a state directly. The look of the
[mockup of the scripts](../scripts/README.md) holds.

**Everything can be tried by hand.** Drag `crate_7`, one of twelve that a loop places. Put it on another crate, then
move the one below. Push it in the shed, or in front of the gate. Put a barrel down. Undo, save, give up. `Script`
shows the text as it changes.

| | Mouse | Keys |
|---|---|---|
| The mode, or no longer | `Place` | G |
| Move a piece | Drag it; with Alt, it lines up with nothing | Arrows, 10 cm; with Alt, 1 cm |
| Raise it, lower it | Its `Y`, in the panel | Page Up, Page Down |
| Turn it | The handle of its ring | R; Alt R, the other way |
| Take it away | `Take away` | Delete |
| One more beside it | `Repeat` | Ctrl D |
| Turn the camera, move it | Drag beside the pieces; with Shift | |

## What is false

| | |
|---|---|
| The script | It is not run: the page has its crates, and its text beside them. It cannot be typed in |
| What a piece meets | Boxes, and nothing finer. The shed is a full one: a crate cannot be in it |
| The slab | It holds everything, past its edges too |
| Lining up | Within 9 cm, however far the camera is. The window would count pixels |
| The movement of the gate | Made by the page. What stands in its way is looked for every 3 degrees |
| The list of `Put down` | Four models. That of the window would be the one of the library, with its search |
| The disk, the command line | Nothing is written nor run. `Saved` is lost with the page |

## Decisions

**The text**

- **What a hand places is in `yard.placed.toml`**, that the script asks for in one line. The first move adds that line.
  The loop is never touched.
- One table for each piece, sorted by key. `was` is where the script had it: a script that moves it since is said, and
  the piece stays where it was put.
- One more piece has a key that no loop gives, `barrel_k7m2`.
- **`Save`, and not `Keep`**: it is a text of the script, not a variant. `Give up` gives the places as saved, and has its
  `Undo`.
- The tab is only read here. The panel has the numbers.

**The hand**

- **A mode**, since a drag turns the camera: a crate under the pointer must not move by accident.
- What is dragged rests on what is under its middle, the slab or a lid. What stands on it goes along.
- It lines up with the sides and the middle of what is less than 3 m away. A line says with which, and how far.
- A gesture is a step of the history. Escape gives back the piece that is held.

**What is said**

- One line over the picture, as for a script that is wrong, and the piece has a colour: red through another, amber for
  the rest. **Nothing is refused.**
- `It is right so` writes it beside the place, and it is not said again.
- In front of the gate, the way that it sweeps is drawn, and `See it` opens it.
- `Only the piece moved: yard.kasset does not follow`, in the words of
  [what is tried on one piece](../../window.md#trying-other-settings-on-one).

## Put aside

- A second view for the plan: `Top` is the same camera, and the same hand.
- Arrows along the three axes on the piece: they hide it, and the floor is where it goes nearly always.
- Saving at each move: Git and an agent would read a crate half way.
- A group: it would change the keys of what it holds.

## Not sure

- **`Save` for the places and `Keep` for a tint**, when both wait in one panel. The page only has the first.
- **The handle of the ring** is small, and may be behind the piece below. R does the same.
- **Several pieces chosen at once** are not in the page.
- The places not saved have a dot on `Script`, though a hand made them on the picture.
