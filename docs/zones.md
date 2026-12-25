# Zones

A zone is a piece of a model that the file does not tell apart: the seat of a chair that is one mesh
with one material. It is chosen on the shape, by a click or with a brush. This says what the core
does (`kassets_core::zones`), what was measured, and where it fails. How a zone is drawn, named and
kept is not here.

## A region that grows from a click

The surface is walked from face to face, from the one that was clicked. Each step has a cost:

- **a hollow costs its angle**, so that a right crease costs the same made of one edge or of ten;
- **a round edge costs a twentieth of its angle**, so that the front of a seat goes with its top;
- **the way along the surface costs a little**, 0.2 for the side of a square as large as the loose
  piece. It gives an order to the faces between two hollows.

The region is what costs less than a limit. `Reach` sets that limit, from 0, nothing, to 1, the whole
loose piece. Each value holds those before it.

**The first `Reach`** is where going further takes the least more: the limit around which the area
grows the least, for its size, between 1 % and 60 % of the loose piece. Of two that are as well held,
the smaller one wins. When the area always grows by more than 60 %, no hollow holds anything, and the
piece is taken whole.

The costs of a click are found once. Another reach only reads them.

## The brush

A ball around a point, soft from half its radius. It goes from face to face without leaving the
ball, and stops at those turned more than about 100° from the one under it: neither the back of a
thin plate, nor another surface that is near, is painted. A stroke is the sum of its balls, and is
added to a zone or taken away from it.

## What holds a zone: a weight for each corner of each triangle

From 0 to 1, three for each triangle. Not one for each vertex, and no face is cut.

- **On a smooth mesh**, the corners that share a point have the same weight, and the border is soft:
  as good as one weight for each vertex.
- **On a coarse mesh whose faces share their vertices across a hard edge**, the border has to be on
  that edge, and a vertex there is on both sides. On chairs and boxes made of blocks, a weight for
  each vertex gave an overlap of 0.34 to 0.66 with the piece that was wanted, and a weight for each
  corner gives 1.00.
- **Cutting faces** would only serve a border that goes across a large face. No hollow is there, so
  no region needs it. A brush would: with a ball smaller than a face, it takes the whole face under
  it.

Whoever draws a zone has to give its own vertices to a triangle at the border, or to read the weights
by the rank of the triangle.

## What was measured

Shapes made in code (`tests/shapes`), solids melted into one closed mesh, where each face knows which
solid it came from. Overlap is the area both share over the area of either, with the soft border
counted as it is. The size of the faces is said by the number of cells along the longest side.

The method was set on the first three shapes. The other three were kept aside and only measured.

| Shape, and the piece wanted | Cells | Faces | The first reach, click by click | The best of any reach, for the worst click |
|---|---|---|---|---|
| Armchair, its seat | 70 | 35,456 | 0.94 0.93 0.95 0.94 0.95 0.93, from the front 0.91 0.91 | 0.90 |
| | 40 | 11,424 | 0.93 0.92 0.94 0.91 0.95 0.94, from the front 0.85 0.87 | 0.87 |
| | 25 | 4,480 | 0.80 0.77 0.83 0.78 0.82 0.81, from the front **0.23 0.23** | 0.62 |
| Box on a box, the upper one | 70 | 28,588 | 0.97 0.98 0.95 0.97 0.96 0.95 | 0.99 |
| | 40 | 9,596 | 0.98 0.98 0.98 0.98 0.97 0.98 | 0.98 |
| | 25 | 3,552 | 0.97 0.97 0.97 0.97 0.97 0.97 | 0.97 |
| Cylinder with a groove, the lower part | 70 | 7,104 | 0.99 0.99 0.99 0.99 0.99 | 0.99 |
| | 40 | 2,124 | **0.59** 0.91 **0.59 0.59** 0.98 | 0.71 |
| | 25 | 700 | **0.67** 0.83 **0.58 0.63** 0.90 | 0.61 |
| *Aside:* cushion on a frame, the cushion | 70 | 24,548 | 0.98 0.98 0.98 0.98 0.97 0.98 | 0.97 |
| | 40 | 8,248 | 0.97 0.96 0.97 0.96 0.95 0.96 | 0.97 |
| | 25 | 2,812 | 0.93 0.92 0.91 0.92 **0.62** 0.88 | 0.64 |
| *Aside:* mug, its handle | 70 | 28,376 | 0.97 0.97 0.96 0.97 | 0.96 |
| | 40 | 9,160 | 0.95 0.95 0.88 0.92 | 0.88 |
| | 25 | 3,248 | 0.74 0.75 **0.22 0.62** | 0.39 |
| *Aside:* lamp, its ball | 70 | 9,788 | 0.95 0.95 0.94 0.95 | 1.00 |
| | 40 | 3,116 | 0.91 0.91 0.90 0.90 | 0.99 |
| | 25 | 1,152 | 0.76 0.78 0.76 0.76 | 1.00 |
| Chair of blocks, a seat that comes forward | – | 112 | 1.00 1.00 1.00 | – |

A test measures the table again, to 0.02.

All of these are made by one method and are even. No model made by hand was measured.

## Where it fails

- **Faces larger than the hollow they should show.** With 25 cells, the groove of the cylinder is
  narrower than a face and the handle of the mug is one or two faces thick: the hollow is hardly in
  the mesh any more, and for some clicks no reach finds the piece. The same shapes made of a few large faces with clear edges
  are right.
- **A piece that no hollow closes.** A seat flush with the arms in front goes on into them: from its
  front, the region takes the chair. The brush does the rest.
- **A piece under 1 % or over 60 % of its loose piece** is never the first answer. `Reach` goes to it.
- **A small detail in relief on what was clicked**, once past its hollow, is taken after the rest.

## Models as they are

- Corners at the same place are one, to a hundred-thousandth of the diagonal of the shape. Faces
  whose edges do not match, a large one beside two small ones, touch by their corners.
- Which side is out is told by the way most of the faces of a surface turn. A few that are turned
  over change nothing, and the normals of the file are not read.
- Where more than two faces share an edge, any bend costs its whole angle.
- A face without area or with a corner that is not a number is never walked on. It gets the weights of
  its neighbours at the same places.
- The order of the faces does not count. The way a square is cut in triangles changes the way along
  the surface a little, never the hollows.

## Time

For `n` faces, the skin of a model is made once, by sorting its edges. Each face then has three
neighbours, and a click looks at each a little more than once. On a million faces, a test counts it:
fewer than two looks for each face. The same walk, written as a script, took 0.1 s on a recent
machine, and the search of the first reach 0.1 s: **a click on a million faces should take about
0.2 s**. It is an estimate, the release build was not timed. Another reach is one pass over the
corners, and the brush only looks at the faces it touches.

A surface where thousands of faces share an edge or a point keeps a number of neighbours that
follows the number of faces.
