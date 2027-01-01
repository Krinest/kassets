# A shape broken into pieces

A script asks for it with [a matter](scripts.md#what-a-part-is-made-of), and [the build for an engine](engine.md) makes
the pieces: how they are written there is in [`pieces.md`](pieces.md). `ka inspect --pieces` [counts them](cli.md#inspect)
before there is a build, `ka render --broken` [draws them](cli.md#a-model-in-its-pieces), and the window
[shows them](window.md#what-a-model-breaks-into), drawn apart by hand. In Rust, it is `Solid::broken`, in `kassets-core`.

A closed shape is broken into pieces before a game runs: a wall, a size for the pieces, what they are, a number
of chance. The same four give the same pieces, to the last bit, in the same order. They are lumps, or
[splinters](#in-splinters).

## What a piece is

- **A closed shape of its own, where it was in the whole.** What was outside keeps its corners, its picture, its light
  and its material. The faces inside are flat, laid in metres as those of [a cut](scripts.md#a-cut), and have a mark of
  their own: they get another material.
- **An envelope**: a convex form around it, of 255 corners at most, that holds it to a few micrometres.
- **Its volume and its centre.**

Between the pieces are **the contacts**, each a flat face that two of them share:

- its two pieces, its area, its centre, and the direction from the first piece to the second;
- **its cracks**: the sides of its outline that are on the outside of the shape. They are drawn on the wall before any
  piece comes off. A contact deep inside has none.

Two pieces that meet in several places, as on both sides of a hole, or in several planes, have a contact for each. Each
triangle inside a piece says which contact it is of: pieces that still hold together are drawn without what is between
them.

Nothing here knows of a game, a damage or a strength.

## How a shape is broken

1. **Points at random.** A grid is laid over the box of the shape as it was made, before it was moved or turned: each
   side is cut in as many squares as brings them the nearest to the size, one at least. Each square has a point, a fifth
   of the square away from its sides, by the numbers of [`ka.random`](scripts.md#a-number-of-chance). So two points are
   never nearer than two fifths of a square, and no cell is a sliver.
2. **Cells.** The cell of a point is all that is nearer to it than to the others. The planes between cells are half way
   between two points.
3. **The outside is shared out**, each face cut along those planes. Faces that lie in one plane, with one mark, and whose
   picture and light go on, are filled again as one: a flat face has as few triangles as its outline asks.
4. **What two cells share inside is made once, for both.** So two neighbours have the same points along their contact.
   A point that is taken off, as it is on a straight line or nearer than 0.01 mm to another one, is taken from
   all the pieces at once: side by side, they are the whole, without a seam.
5. **A cell may be in several bits**, where the shape has a hole or a corner. Each bit is a piece, unless it is too small.
6. **A bit that is too small goes with its neighbour**, the one that it shares the most area with: the two are one piece,
   with nothing between them. It is too small under 1/20 of the mean volume of what the cells hold: the volume of the
   shape, by the number of cells that have some of it. The least bit goes first, and again until none is too small, but
   for one that touches nothing: it is a piece as it is.

A cell is never a sliver, but what it has of the shape may be: a corner of it that comes out of a hole is a few
millimetres. 1/20 is far under the least cell of a box, which has about a half of the mean: no bit of a box is joined.
It is not a share of a whole square, as a cell has little of a thin pipe: all its bits would be too small.

A piece that a bit went with may have a corner that goes in: its envelope holds both, and is a little more in its
neighbours. The largest contact is where a bit stands out the least.

The pieces are in the order of the squares, along X, then Y, then Z: one that bits went with keeps its place. The contacts
are in that of their pieces.

This is how concrete breaks. The rays of glass and the bars in the concrete are not made.

### In splinters

A matter that says [`into = "splinters"`](scripts.md#what-a-part-is-made-of) breaks as wood does. **It is all of the
above, with a length that counts 8 times less along the grain**: a square is 8 times as long that way, and so is the
distance that says which point is the nearest. Across it, a square is of the size that is asked for.

- **The grain is the longest side of the box of the shape as it was made**, before it was moved or turned. Sides that
  are shorter by less than a hundredth are as long: X is taken before Y, before Z.
- **The ends are in no row**: each column of squares along the grain starts at another place, taken by chance from the
  same number, over the length of one square. What is cut off at one end of the box is left to the square at the other
  one: a column has as many squares as the others, and the two at its ends are a half to one and a half as long. Two
  points that follow each other there are never nearer than three tenths of a square.
- The ends are aslant by themselves: two points that follow each other are never quite in one line along the grain, and
  the plane between them leans the more for it.
- Everything else holds: closed pieces, flat contacts, the same points on both sides, the limits below. In Rust, it is
  `Pieces { size, into }` in place of the size.

[Why so, and what each thing done to a shape makes of its grain](ways-of-breaking.md#the-grain-is-of-the-shape).

## Several shapes

[A part](scripts.md#what-a-part-is-made-of) may hold several shapes, as a crate of planks or a beam and its plates. **Each
breaks alone**, as above, with its own points, by a number of chance of its own, and its own grain. That
number goes by its rank: a shape that is added, taken away or moved in the list gives other pieces to those behind it,
and the part is [made from something else](pieces.md#parts). One that the pieces are too large for is one piece. Then the
pieces of all of them are settled:

1. **A small shape goes with what it touches the most**: one that is one piece, under 1/20 of the mean volume of itself
   and of the pieces that are more than twice as large, as a bolt. It adds nothing to the envelope of that piece.
   Forty bolts are as small as four: they do not count for each other.
2. **No envelope is in another one.** Where two of them go into each other, one is cut by a face of the other: the
   shallowest cut that parts them, and that leaves each four fifths of its envelope at least, all its cuts counted, in
   255 corners at most. Where there is none, as for a beam through its plate, the two are one piece, and its envelope is
   around both. Two pieces of one shape are parted too, as those of a ring.
3. **What touches across two shapes is a contact**, up to a millimetre apart. It has an area, a centre and a direction, and
   no crack, as nothing is cut there.
   **Shapes with a wider gap do not hold together**: give the part a board that touches them all, as the ledges of a door, or
   give each its own part and a fixing. `ka inspect --pieces` and a build [say it](cli.md#inspect-1), `in_several`.
4. **Shapes that go through each other may be most of the part in one piece**: the boards of a crate through its battens.
   When one piece holds bits of several shapes and more than half of the volume of the part, and none of its bits does
   alone, `ka inspect --pieces`, a build and the window say it, `hardly_breaks`:
   `the part "crate" breaks into 7 pieces, but one is 92% of it: 8 of its shapes go through each other. Make them touch, or give each a part of its own`.
   Boards that stop at the battens, face against face, break as they are. A piece that one of its bits is most of, as a
   plate that stays whole with a beam through it, is not said: it would be as large if they touched.

- **A piece is then made of bits**, each a closed shape of its own. **What is drawn is not cut**: side by side, they are the
  part as it was, and a plank that comes off shows the 2 mm that were in the post.
- **The matter of a piece is counted once**: what its bits share, where their shapes go into each other, is taken off its
  volume, and its centre follows. It is measured on columns along Y, over the place where their boxes meet: 256 of them
  at least along X and along Z, with a line at each corner of a bit there, however many they are. That of boxes along
  the axes is exact, that of round shapes near it. Where a bit is crossed an odd number of times, as a shape that is not
  closed or whose skins cross, that column counts nothing of it. What two pieces share, as a plank and its post, is in
  both. A piece whose shapes only touch has the sum of its bits, to the last bit. A piece is never more than the sum of
  its bits, nor less than the largest of its shapes, the sum of its bits of that shape; its centre moves only when what
  is taken off is more than nothing. A look is a triangle over a column: they are taken from [those of the
  parts](hostile-files.md#what-bounds-a-reading) of several shapes, and one slab of columns along Z takes 2^20 of them at
  most, about a million. Past either, the volume is the lesser of the sum of its bits and of its envelope, and never less
  than its largest shape; its centre is that of its bits.
- A piece of several shapes, or one that was cut, may stand out of its envelope.
- The faces inside a shape have the material that the matter says, or else that of this shape.
- What is in the hollow of a piece is parted from it, or is one piece with it, as an envelope has no hollow: the pages of a
  book go with the cover. Give each its own part where that is not wanted.
- The pieces are in the order of the shapes in the script. One of several bits is where its first one is.

## What is refused

| | |
|---|---|
| A shape that is not closed | Nothing says what is inside it. One keeps its whole part from being broken |
| More than 2,000 cells, for all the shapes of a part | Known before anything is made. 300 are usual. A cell in several bits counts once |
| More triangles or memory than [what is left for the shapes](scripts.md#the-shapes) | As soon as it is known, while the outside is shared out, then before the pieces are filled. [A build](pieces.md#what-is-not-broken) has one such limit for all the parts of an output, and a command one for all those of a model. The faces of a shape that has a bit too small are filled twice, and count twice |
| A size under 1 mm | Points that are 0.01 mm apart become one |
| An outline of more than 1,000 points, its holes included, or a face whose outlines have more than 10,000 | As for [a cut](scripts.md#a-cut): those on a line are left out of the first count, and not of the second |
| A piece whose envelope has more than 255 corners | The most that an engine usually takes. In a part of several shapes, those of the piece are named by their places in the script: `in its shapes 2 and 3, the envelope of a piece has 480 corners` |
| More than 2,000 shapes in a part | Each is a piece at least, so no size makes fewer: share them out among several parts |
| Pieces of several shapes that take too long to be parted from each other | Each two whose boxes meet are clipped by each other, which [is counted](hostile-files.md#what-bounds-a-reading) once the shapes are broken. A wall of 2,000 bricks takes less than a hundredth of it, and hundreds of round shapes at one place go past it: put them apart, give them fewer sides, or share them out among several parts |

A shape that goes through itself is not told: telling it costs more than breaking it. Its pieces are closed, or it is
refused, but some of them are in others.

By a rare chance the points do not fit: four planes meet almost at one place, and rounding says two things of it. Other
points are then taken, by the same number, so the result is still the same everywhere: eight times at most, and the first
reason is said. What no other points would mend, as too many corners, is refused at once.

Whoever asks for the pieces may stop it: it ends within a second, and gives nothing. In Rust, it is `Solid::broken_while`.

## What the next command takes

**What a part is broken into is kept in the cache folder of the user**, `kassets/pieces/` beside
[the thumbnails](thumbnails.md#where-they-are-kept). The build, `ka inspect --pieces` and `ka render --broken` then take
it without breaking the part again, a build made from the window too. What [the window
shows](window.md#what-a-model-breaks-into) in pieces is broken as it was: it neither takes nor keeps.

- **It is found by all that the pieces are made from**: each point of the shapes of the part and each of their faces, to
  the last bit, and how they are put together; where they are in the part, and how they were made, their pictures
  included; the size of the pieces, whether they are splinters, the number of chance, how Kassets breaks a shape, and the
  build of Kassets, by its version and by the file of its program. Nothing of the project is read to prove it, so it
  holds for a script, a file and a project that is not trusted alike: a part whose shapes did not change keeps its
  pieces when another part of the model changed. What they wear is drawn again: a wall that is painted again keeps them.
- **What is said is the same, to the byte**: a part that is taken takes what breaking it took from [the
  limit](pieces.md#what-is-not-broken) of the parts that are broken together, so what fits, what is refused and the
  sentences are those of a command without the cache, on one core as on sixteen. Why a part gives no pieces of its
  own fault is kept too, with what breaking it took, and said again without breaking it; nothing is kept of a part
  that the limit refused or that was stopped. Of the part that goes past the limit with the others, what it makes
  alone is kept: the next command knows that it goes past without breaking it.
- **A part that is broken in some milliseconds is not kept**: its triangles and 20 for each cell are 2,000 at least,
  about a hundred cells.
- **The cache may be deleted at any time.** An entry that is cut, changed, of another version or too large is as if it
  was not there, and is written again. An entry is written beside, then put in its place, so two commands at once
  keep one or the other whole. A folder that cannot be written, or a disk that is full, keeps nothing, silently.
- **2 GiB at most**, the last used kept first, as [the thumbnails](thumbnails.md#where-they-are-kept) are: past it, the
  ones used the longest ago go, down to nine tenths. An entry is 256 MiB at most. It holds the triangles of each bit of
  each piece as they are made, some 220 bytes for each, by estimate: about a megabyte for a wall of 192 pieces, and some
  100 MB for the largest part that the limit lets a command break, some 500,000 triangles of pieces.
- **What it costs**: a number of the shapes of each part, and a file to read for each, whose SHA-256 is checked, on the
  cores that break the parts. What is made is written on the core that broke it.
