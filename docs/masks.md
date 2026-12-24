# Masks

A layer covers a part where its mask says so. Four masks are told from the shape: the edges, the
hollows, what looks up, and patches. This says what the core gives (`kassets_core::masks`), what a
shader does with it, what was measured, and where it fails. How a layer is drawn, named and ordered
is not here.

## What is an edge, and what is a hollow

An edge is where the surface turns outwards, a hollow where it turns inwards. Under 25° it is
neither, from 60° it is one in full, and in between its mask is weaker.

- **What turns is added up over a short way**, straight across the bend, through the narrow faces
  beside it. A bend beside it counts in full up to 0.5 % of the diagonal of the model for an edge, then
  less and less, and for nothing from 0.9 %. For a hollow, 1.3 % and 1.9 %. So a bevel, or a round edge
  of twenty faces, is one edge, and a wide cylinder has none. A sharp bend is one whatever is beside it.
- **A bend that hardly turns takes little from those beside it**: at most twice what a round would turn
  over that way, if it bent everywhere as there. The side between the two triangles of a square is no
  edge because one is near.
- **Where two pieces meet without sharing a point**, the hollow is the line where their faces cross.
  A piece that only stands on another counts too, up to 0.03 % of the diagonal apart. What is left of
  an edge inside another piece, or on it, is taken away: the foot of a box on a table is a hollow, not
  an edge. This is most of the hollows of furniture made of boards, so it is worth its cost.
- The corners are joined by their places and the normals of the file are not read, as for the
  [zones](zones.md). All the parts of the model are looked at together: a leg and a seat are often
  two of them.

## What is kept: a distance, not a mask

A value for each corner would cover a box of twelve triangles: all its corners are on an edge. Lines
drawn at the sides of the faces would be ten on a bevel, and could not go on through small faces. So
there are two things:

- **for each corner of each triangle, how far it is from the nearest edge and hollow**, a byte each.
  Between them it is even, and right to about half of a small face;
- **for a face with a side longer than a quarter of the reach, or crossed by another piece, the lines
  that are near it**, 256 at most. The distance to them is exact at each place of the face.

The distances go up to the **reach**, 3 % of the diagonal of the model. A fade is a length up to that,
half of it to begin with: 2 cm for a chair. It is a number the shader divides by, so moving it
computes nothing.

**The length follows the model, not the part.** With one for each part, the same chair would look
otherwise in one mesh or in ten, and a line would change its width from a seat to its leg. The price
is that a screw is an edge all over.

## What a shader does

For each corner: two numbers. For each triangle: where its lines begin. For each line: two ends, its
kind, and what a weak one adds to the distance.

```
own = lines of this triangle
if own is empty:  away = the numbers of the corners, between them, × reach
else:             away[kind] = min over own of (distance to the segment + late), reach at most

e = clamp(1 - away.edge / length, 0, 1)      h = clamp(1 - away.hollow / length, 0, 1)
edge   = e > h ? e (e - h) / (e (1 - h) + h (1 - e)) : 0
hollow = h > e ? h (h - e) / (h (1 - e) + e (1 - h)) : 0
```

`layers.wgsl` does this. Neither is ever where the other is: at the same distance from both, there is nothing. The segments are
in the space of the model. `Masks::at` does the same, and says what a picture should show.

**From above** needs nothing computed. `up` is the height of the normal, of length 1:

```
from above = smoothstep(0.35, 0.95, up)
```

**Patches** neither, only the place in the space of the model, so they do not turn with the camera.

```
p = place / (3 × reach)
patches = smoothstep(0.42, 0.62, 0.7 noise(p) + 0.3 noise(2.7 p))
```

`noise` gives a number to the eight whole places around, and mixes them by `t² (3 - 2t)` along each
axis. The number of `(x, y, z)`, in whole numbers of 32 bits that wrap around:

```
m = x × 1597334673 ^ y × 3812015801 ^ z × 2798796415
twice:  m = (m ^ (m >> 16)) × 0x045d9f3b
m = m ^ (m >> 16)
number = (m >> 8) / 16777216
```

For a reach of 0.04, `patches` is 1 at (0.1, 0.2, 0.3), 0.3684 at (-0.4, 0.7, 0.05), 0 at
(0.33, -0.21, 1.4) and 0.0724 at (-1.1, 0, 0.7).

## What was measured

On boxes, against the exact distance: no error with 12 triangles or 1,014, whichever way the squares
are cut, and less than 5 mm on a bar of one metre whose faces are 5 mm. The hollow between two boxes
is right to 0.3 mm whether they share their corners, touch, are 0.1 mm apart, or go into each other
by 1 mm or 9 cm.

On the smooth shapes of the [zones](zones.md), nothing says what is right. This is how much of the
area is more than half an edge or a hollow, and how many lines a face has in the mean. A test measures
it again.

| Shape | Cells | Edge | Hollow | Lines for each face |
|---|---|---|---|---|
| Armchair | 70 | 2.1 % | 4.3 % | 2.8 |
|  | 40 | 2.3 % | 2.8 % | 2.7 |
|  | 25 | 2.3 % | 2.1 % | 3.3 |
| Box on box | 70 | 1.6 % | 2.1 % | 2.5 |
|  | 40 | 3.1 % | 1.8 % | 2.0 |
|  | 25 | 2.2 % | 0.1 % | 1.8 |
| Grooved cylinder | 70 | 2.3 % | 0.6 % | 1.5 |
|  | 40 | 0.2 % | 0.0 % | 0.8 |
|  | 25 | 1.2 % | 0.0 % | 2.2 |
| Cushion on frame | 70 | 2.3 % | 7.7 % | 4.0 |
|  | 40 | 2.2 % | 4.7 % | 3.1 |
|  | 25 | 0.9 % | 0.5 % | 2.0 |
| Mug | 70 | 1.7 % | 2.8 % | 2.5 |
|  | 40 | 4.5 % | 3.7 % | 4.1 |
|  | 25 | 14.4 % | 1.5 % | 6.4 |
| Lamp | 70 | 5.2 % | 1.3 % | 2.4 |
|  | 40 | 7.7 % | 0.3 % | 2.4 |
|  | 25 | 5.7 % | 0.1 % | 2.7 |

A gentle round is worn the same all along. This is the mean of the mask over a round and, between
brackets, its least and its most along the line, when the faces get wider and narrower by more than
half. The rim turns by 90°, and the bottom of the groove by 120°.

| Radius, share of the diagonal | 8 pieces | 20 pieces | 100 pieces |
|---|---|---|---|
| Rim, 1 % | 0.95 (0.93 to 0.96) | 0.97 (0.97 to 0.98) | 0.98 (0.98 to 0.99) |
| Rim, 1.5 % | 0.72 (0.68 to 0.75) | 0.76 (0.75 to 0.77) | 0.77 (0.77 to 0.77) |
| Rim, 2 % | 0.40 (0.36 to 0.42) | 0.41 (0.40 to 0.42) | 0.43 (0.43 to 0.43) |
| Rim, 3 % | 0.04 (0.01 to 0.08) | 0.05 (0.03 to 0.06) | 0.08 (0.07 to 0.08) |
| Groove, 2 % | 0.91 (0.89 to 0.93) | 0.96 (0.96 to 0.97) | 0.99 (0.99 to 0.99) |
| Groove, 3 % | 0.75 (0.74 to 0.80) | 0.87 (0.86 to 0.88) | 0.91 (0.91 to 0.91) |
| Groove, 4 % | 0.50 (0.44 to 0.56) | 0.56 (0.54 to 0.57) | 0.61 (0.61 to 0.62) |

From a radius to one larger by 0.1 % of the diagonal, no mean moves by more than 0.14. It was 0.56
when a bend counted in full or not at all.

## Where it fails

- **A round edge cut in very few faces**, wider than the way that is looked at. Its bends are then
  judged one by one, and are too gentle: with 25 cells, the box on a box hardly has a hollow left.
- **The lips of a narrow groove.** Where an edge and a hollow are nearer to each other than about 1 % of
  the diagonal, each takes from the other, and the wear of the lip still varies with the faces.
- **A wide round edge** is weak from a radius of about 2 % of the diagonal, and none past 3 %: it is a
  curved surface. The cushions of the armchair have no edge.
- **A thin round bar is an edge all over**: a leg under about 4 % of the diagonal thick, more or
  less. Nothing near it tells it from a round edge.
- **A few hundred lines on one face.** Past 256, the farthest are lost: hundreds of pebbles on a floor
  of two triangles.
- **Large and small faces side by side whose corners do not match**: a hollow is found there, an edge
  is not.
- A piece that goes through itself, a sheet that is doubled and folded, and more than eight faces
  around one edge give no line there.
- **A model that is turned in its file**, by less than a quarter: the box around it is another one, and
  the lengths follow it. The same chair gets lines a little wider or thinner.
- No model made by hand was measured.

## Time and memory

`Masks::new` makes them once for a model, on the thread that calls it: away from the window. It asks
all along whether they are still wanted, and stops when they are not. Only the joining of the corners
does not ask.

For `n` faces: the skin is made by sorting, as for the zones; each bend looks at 128 faces at most on
each side, and stops once it is one in full; the pieces are put in a tree of boxes, and each face
looks for those it meets there; the distances go from point to point, the nearest first. On a million
faces, a test counts it: fewer than 80 looks for each face. A script that does the same took 1.6 s for
240,000 faces. The release build was not timed.

It keeps **10 bytes for each triangle**: 6 for its corners and 4 for where its lines begin. Then 4 for
each line of a face, and 32 for each line. A million small faces take 10 MB. A model whose parts share
a mesh pays for each part, as each may touch something else.

What a [hostile file](hostile-files.md) can ask for is bounded: 4 million triangles, past which there
are no masks; 400 looks for each face to find what meets, and two lines; 32 lines for each face in the
mean. Past these, some lines are missing.
