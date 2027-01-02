# Mockup of finding one's way in a large model

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strips are not part of the
window: the states of each part, the theme and the size, 1280 x 800 or 1000 x 640. `index.html#state=marks-a`
opens a state of a part and goes to it (`marks`, `list`, `near`, `where`, then `today`, `foot`, `a` or `b`);
`&theme=light` and `&size=small` as the strips. It can be tried by hand. The look of the
[mockup of the exports](../exports/README.md) holds; the yard, its three sheds and its wall are made for it, in
simple shapes.

Four things that lose whoever works on a large model, each with the window of today, then what is proposed. Where
two ways are worth it, A is the one to take first.

**Accepted**: A in parts 1 to 3, and the link of part 4. Each B is put aside.

## The keys

| | Keys |
|---|---|
| Go from one control to the next: the lines of `Fixings`, the titles, the search, the marks, the bar | Tab, Shift Tab |
| From a line of a list to the next | ↑ ↓, Home, End |
| Choose a line, follow a link, open or fold a title | Enter, or Space |
| Let go of what is chosen, fold the list of B, empty the search | Escape |
| The whole model again, in part 3 | 0, or `Centre` in the bar |

A line of `Fixings` that has the keyboard lights its mark, as the pointer does.

## 1. The names of the marks

**Today.** [`marking.rs:30`](../../../crates/kassets/src/window/view/marking.rs) `MOST_NAMED = 12`: up to 12 points
or fixings, each has its name under it (line 403), wherever the others are. At 12 they cover each other and the
model, and at 1000 x 640 eleven are enough to hide it. A name is `read_shortly` (line 507): three `latch` of three
sheds that are placed say nothing of whose each is.

**A, advised: no name over another.** The names are laid out one by one: the one that is lit, then the one under
the pointer, then the nearest. Each goes under its point, as today; where that is taken, over it, then at its right,
then at its left. A name that would be over another name or another mark is not read: its frame stays, and its
name comes under the pointer. All the names together cover a twentieth of the picture at most, so that the model
stays seen in a small window. A name that is on several marks says whose each is: `latch · shed_2`, as the label
of a part has its key after it. The limit of 12 is gone: it is the room that decides.

- Cost: **middle**. The room of each name is already laid out before it is painted (line 510); what is added is a
  test against the rectangles already placed, four places to try and a sum of the areas. The name of the
  occurrence is known of the tree, as for [the label of a part](../../window.md#the-label-of-a-part).
- Not sure: **a twentieth** is a guess, tried on this yard only. The names move when the camera turns: they fade
  (`HOVER`, as today) where they go, and a name that jumps from under to over its point may be unpleasant while
  the model turns. It may be better to keep the places of the names of the last image while a hand turns it.

**B, put aside: the names at the edges**, in two columns, each with a line to its mark. All are read and none is
over the model, but the lines cross the model, the eye goes from the name to the mark and back, and it is new to
draw. Cost: **large**.

## 2. The list of the parts beside a long panel

**Today.** [`panel.rs:708`](../../../crates/kassets/src/window/view/panel.rs) `list_height`: for a part, the list
has what the look leaves, down to a row, and nothing at all where not even a row is left (lines 716 to 722). With a
long look, the list is gone until the part is let go; the search still counts what it finds, `3 found`, and shows
none. A title that is opened at the foot of the panel unfolds under itself, its lines out of sight.

**A, advised: three rows at least.** For a part too, the list keeps `LIST_LEAST` (line 52), three rows, with the
row of the part in sight; the look scrolls under it, with its titles at the foot as today. A search that is typed
gives the list back its share of the whole model, `LIST_SHARE`, with what it finds; Escape in the search gives the
look its room again. A title that a hand opens glides to the top, as many of its lines under it as fit.

- Cost: **small** for the list: one case more in `list_height`, and the search as a second case.
- Not sure: **the title at the foot.** [`sections.rs:394`](../../../crates/kassets/src/window/view/sections.rs)
  means to glide already: it does not when at least `NEAR_FOOT` of the section seems in sight (line 407), which a
  title that waits in the stack of the foot may seem to be while it is not. It may be a fault to mend, with a test
  that opens the last title of a long panel, more than something to decide. In a window of 640, three rows leave
  the look 84 px less.

**B, put aside: the list folds to its path**, `shed_2 / beam / hook`, over the look. A click on it, or a search
that is typed, unfolds the list over the look, and Escape folds it. The look keeps all its room, but the list is
one more gesture away, and it is a layer that the panel has nowhere else. Cost: **middle**.

## 3. Going near what is under a roof

**Today.** [`near.rs:24`](../../../crates/kassets/src/window/pose/near.rs) `come_near`, from
[`fixings.rs:815`](../../../crates/kassets/src/window/view/fixings.rs) and
[`knowing.rs:843`](../../../crates/kassets/src/window/view/knowing.rs): the camera frames the bounds of the thing
from `PITCH`, 25° above (line 17), on its side of the model. What is under a roof is seen through the roof: the mark
is there, the thing is not.

**A, advised: under the roof.** When something of the model is between the camera and the thing, and above it,
the camera comes in under it, at the height of the thing, looking across, and
[`Inside`](../../window.md#the-light-of-the-inside) is on until the camera leaves it, by a hand, `Centre` or another
line. A line at the top of the picture says it. What is seen is the model, and the light exists.

- Cost: **middle to large**. What is between is the ray that a click casts already, from the camera to the middle
  of the thing. Where the camera goes inside is new: as far from the thing as the room lets it, found by rays too.
- Not sure: **a small room**, a cupboard or a crate, leaves the camera no room to see the thing whole: it would be
  as close as the wall behind it. Turning `Inside` on by itself changes a kept light; it is given back as it was,
  but whoever turns it off meanwhile may be surprised. What is between may be a wall and not a roof: then another
  side is tried first, and it is only under when no side is free. This is the one I doubt the most.

**B, put aside: the roof fades.** The camera goes where it goes today, and what is between it and the thing fades
until the camera moves. It works from every side, but the picture is not the model any more, and fading a part is
new to draw. Cost: **large**.

## 4. A warning that names a place

**Today.** [`several.rs:339`](../../../crates/kassets-core/src/solids/broken/several.rs) `said_in` writes the
shapes of a part by their places in the script, `in its shape 125, the envelope of a piece has 480 corners`, and
[`breaking.rs:1865`](../../../crates/kassets/src/window/view/breaking.rs) shows it as text under `Cannot be broken`.
Nobody can see which one is the 125th of 140 shapes.

**Proposed: the shape is a link.** A click on `shape 125` chooses the part, goes near that shape and outlines it
as a piece that is chosen is outlined, the shapes beside it thinly. `<>` at the end of the line goes to the line of
the script that made it, as [`<>` of a part](../../window.md#from-a-part-to-its-lines-and-back) goes to those of its
shapes. Two shapes are two links; `and 3 more` chooses them all.

- Cost: **middle**. The numbers of the shapes are in `said_in` and lost in the text: the refusal has to keep them
  beside it. Where a shape is, is known to the breaking; its line is known to the script (a part already marks the
  lines of its shapes).
- Not sure: a shape that is hidden, or that is inside another part, is outlined through what covers it, as the
  neighbours of a piece are: part 3 may apply to it too. The same is worth it for what `ka validate` and `ka
  inspect --pieces` say of a piece by its number: only this one is drawn.
- One way only: the other, words for where the shape is (`the fifth stone on the wall`), has nothing to say them
  with.

## What is left out

- A new screen, a setting, a number of names to choose: nothing of it is needed.
- The points of `Points` follow the same rule as the fixings in part 1; only the fixings are drawn.
