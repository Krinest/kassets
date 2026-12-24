# The window

## The models

| | Mouse | Keys |
|---|---|---|
| Open a folder | The name of the folder | Ctrl O |
| Another model | Click | ↑ ↓, Page Up, Page Down, Home, End |

The list has the keyboard when a folder opens, and Tab goes from it to the picture.

The one before stays, and can be turned, until the next one is ready. It is dimmed, and the name of
the next one is said, only when that takes more than 120 ms. With a key held down, the models that are
ready in time are seen on the way, and the others are given up.

A model that cannot be read has a page in place of its picture: which file, where in it, why, and what
to do about it. Its mark in the list stays while the folder is open, until it is read.

A model without some of its textures is shown with a grey checker in their place, and marked in the
list too. A notice over the picture unfolds to the paths that were looked for, and to what else there
is to know of the model.

## The picture

What is done on the picture of a model. The keys work from the picture, its bar and the list, which
keeps those above for itself.

| | Mouse | Keys |
|---|---|---|
| Turn | Drag | ← → ↑ ↓: the camera goes where the arrow points |
| Move | Drag with the right or the middle button, or with Shift | Shift ← → ↑ ↓ |
| Closer, further | Wheel, toward the pointer | + − |
| Turn the light | Drag with Ctrl | L, Shift L |
| Centre: the whole model, from the same side | Double click | 0 |
| Three quarters, front, right, back, left, top | The bar | 1 to 6 |

A named view is the one of `ka render --view`, for the shape the picture has: it is framed again when
the window changes size. Once the model is turned, moved or brought closer by hand, no view is chosen
and the camera keeps its distance.

The camera never goes under the ground, which is at the lowest point of the model.

The digits of a French keyboard work without Shift, but for 6, whose key is the minus.

## The times

With `KASSETS_TIMES=1` in the environment, the window writes on the error output:

- `picture: 1960 x 1508 in 4.10 ms, 0.60 of them in the interface`: a picture of the model, once the
  card has drawn it, and the part of that time that the thread of the window gave to it;
- `interface: stopped for 6.3 ms at most while chair came, in 840 ms`: from the choice of a model to its
  first picture, the longest time during which the window could not have answered. What is only spent
  to measure is left out.
