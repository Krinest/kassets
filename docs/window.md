# The window

## The models

| | Mouse | Keys |
|---|---|---|
| Open a folder | The name of the folder | Ctrl O |
| Another model | Click | ↑ ↓, Page Up, Page Down, Home, End |

The list has the keyboard when a folder opens, and Tab goes from it to the picture.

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
| Eye level, or back to where the camera was | The bar | E |
| Sizes, with something of a known size beside the model | The bar | S |

A named view is the one of `ka render --view`, for the shape the picture has: it is framed again when
the window changes size. Once the model is turned, moved or brought closer by hand, no view is chosen
and the camera keeps its distance.

The camera never goes under the ground, which is at the lowest point of the model.

## Eye level

The model as someone sees it: from 1.6 m above its ground and 3 m away, with a field of view of 60°.
The bar unfolds these three numbers. The mouse and the keys hold them too, around the model, whose
middle is always looked at:

| | Mouse | Keys |
|---|---|---|
| Around the model | Drag to the side | ← → |
| Height of the eyes | Drag up and down | ↑ ↓ |
| Distance on the ground | Wheel | + − |

The numbers stay when the model changes: a small object looks small. Move, Centre and the view from
the top have no meaning there and do nothing. Leaving comes back to where the camera was.

`ka render --view eye-level`, given the three numbers of the bar as `--eye-height`, `--distance` and
`--fov`, makes the same picture, from three quarters.

What is typed in a field is for that field: the keys of the picture come back once the picture is
clicked. A number out of its limits is brought back to them: 0.1 to 10 m, 0.3 to 100 m, 10 to 120°.

## Sizes

The width, the depth and the height of the model, those of `ka inspect`, on the sides that face the
camera. A line too short to be read, or a side that is seen from its end, has none.

Someone of 1.75 m stands beside the model, or a drink can of 11.5 cm when the model is under 50 cm.
It is not a part of the model: it is not in its sizes nor in its triangles. The camera steps back
for both to be seen, but not at eye level, where the numbers hold it.

The lines and the figure are of the window: `ka render` makes the picture of the model alone.

## Keyboards

The digits of a French keyboard work without Shift, but for 6, whose key is the minus.
