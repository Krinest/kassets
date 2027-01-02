# The pieces that a build holds

What [a matter](scripts.md#what-a-part-is-made-of) breaks into pieces is in [the build](engine.md), in a file that a game
can read by itself: `pieces/yard.pieces`, beside `models/yard.fbx`. How the pieces are made is in
[`broken.md`](broken.md).

It is there in a project that [turns `destruction` on](kassets-toml.md#modules), for an output that has a part to break.
Everything else in the build is what it was: the intact model is the same, to the byte, and has no object for a piece.

- **One file for each output, whatever holds it.** Ten walls that are ten occurrences of one model have one file, and
  break alike. A setting that is the `seed` of the matter gives a file for each of its values, and walls that break
  otherwise. It is read with the description that names it, in one go.
- **Two parts of one output break in two ways**, even when their shapes are the same: [the number of
  chance](scripts.md#a-number-of-chance) of a part is `sha256("{seed}\n{id}")`, its first 53 bits, with the `seed` of its
  matter and its identity in the output. So they share nothing. A wall that is to be there once is a model that is placed.
- **A piece has no identity.** Its number is its place, and another size, or another shape, breaks the part in another way.
  **What a game notes of a piece or of a contact is its number in its part**, which is its row less the first one of the
  part, with the `id` of the part and [what it was made from](#parts): a part that is added before moves the rows, and
  changes none of the three. While what it was made from is the same, so are these numbers.
- **What a script calls `inside` is there without being on the intact model**: the index has it among the `materials`. A
  variant changes the outside of the pieces as it changes the part, and never that one.

## What an engine does with it

- **Until a part is hit**, it is its mesh of the FBX and one collider. [The cracks](#cracks) can already be drawn on it.
- **Once it is hit**, the pieces that still hold together are one mesh: the [runs](#runs) of all of them, but those
  whose contact is between two of them. What is drawn is closed. In one shape, it has
  no face that nobody sees, but [a few that are too thin](#runs) to be a contact. Across
  [several shapes](broken.md#several-shapes), the end of a plank that is sunk in its post is drawn, and so are two faces
  that touch.
- **What comes off** is an object, with the runs of its pieces in the same way and their envelopes to collide with.
- Which contact gives way, and when, is for the game to say: it has their areas and the volumes. Kassets knows no strength.

## Where it is

The points are in the space of the node of the part, [as those of its mesh](engine.md#outputsnamejson): the node whose
`id` the part says. Metres, Y up, right-handed. The corners of a triangle turn anticlockwise as it is seen from outside.
A size or a turn of the node, and a movement of it, count for the pieces as for the mesh. An output [in a
mirror](engine.md#in-a-mirror) has its pieces in the mirror, and no size is below 0.

**A point of the intact shape is the same in the pieces**: its place, its normal, its place on the picture. Two pieces of
one shape that touch have the same points along their contact, to the last bit. Those of two shapes have not.

## The file, version 1

Little endian. Every number takes 4 bytes, from a place that is a multiple of 4: `u` is a whole number from 0, `f` is a
float of 32 bits. Nothing is packed, and no table needs another one to be read.

A reader refuses a file whose first bytes are others, or whose version it does not know. The version is that of this file:
that of the build does not change with it.

| Byte | | |
|---|---|---|
| 0 | 4 bytes | `KAPC`, in ASCII |
| 4 | u | The version, 1 |
| 8 | u | The bytes of the whole file |
| 12 | 13 times u, u | For each table, in the order below: the byte where it begins, and how many rows it has |
| 116 | | The tables, one after the other |

| | Table | Bytes of a row | A row |
|---|---|---|---|
| 0 | [parts](#parts) | 56 | id (u, u), pieces (u, u), contacts (u, u), made from (32 bytes) |
| 1 | materials | 8 | id (u, u) |
| 2 | [pieces](#pieces) | 40 | volume (f), centre (f, f, f), runs (u, u), points of the envelope (u, u), triangles of the envelope (u, u) |
| 3 | [runs](#runs) | 24 | points (u, u), triangles (u, u), material (u), contact (u) |
| 4 | [contacts](#contacts) | 44 | two pieces (u, u), area (f), centre (f, f, f), direction (f, f, f), cracks (u, u) |
| 5 | [cracks](#cracks) | 24 | from (f, f, f), to (f, f, f) |
| 6 | points | 12 | f, f, f |
| 7 | normals | 12 | f, f, f, of length 1: a row for each point |
| 8 | places on the picture | 8 | f, f: a row for each point |
| 9 | triangles | 12 | three points (u, u, u), from the first one of their run |
| 10 | points of the envelopes | 12 | f, f, f |
| 11 | triangles of the envelopes | 12 | three points (u, u, u), from the first one of their envelope |
| 12 | texts | 1 | UTF-8. Then as many 0 as bring the file to a multiple of 4 |

`(u, u)` is a range: its first row in the table that it is of, and how many rows. That of an `id` is in the texts: its first
byte, and how many. A piece, a material or a contact that is named by one number is a row of its table, from 0.

**The ranges of a table follow each other**, in the order of the rows that name them: the first begins at 0, each begins
where the one before ends, an empty one too, and the last ends with the table. So no row is of two, nor of none. Only the
texts are in no order.

### Parts

One for each part that is broken, in the order of the nodes. `id` is that of its node in the description, the empty text for
the root. Its pieces and its contacts follow each other.

**Made from** is a SHA-256 of what the pieces come from: the shape and where it is in its part, the size of the pieces,
the number of chance, and how Kassets breaks a shape. A part of several shapes counts each of them, in their order, and
how their pieces are settled, with whether two of them go into each other, by their boxes. When a matter says
[`into`](scripts.md#what-a-part-is-made-of), three more things count: that word, the axis of the grain, and how long a
splinter is. The number of a part in lumps has none of them, and is what it was before there was such a word. While the
number is the same, so are the pieces and the contacts, in the same order. It goes to the last bit, as the pieces do: a
width of `0.15` and one of `0.05 + 2 * 0.05` are two. It says nothing of the materials: a wall that is painted again
keeps it. It is that of a script that says the same, on any machine.

**Nothing says whether a part is in lumps or in splinters.** The matter is what a game goes by: give two names to what
it treats in two ways. The length of a piece is that of its envelope.

### Pieces

The volume is in cubic metres. [What two shapes of a piece share](broken.md#several-shapes) is counted once. The centre
is that of the volume, where a body turns around. The envelope is convex,
closed, of 255 points at most, and holds the piece to a few micrometres. **In a part of [several
shapes](broken.md#several-shapes), a piece may stand out of it**: no envelope is in another one there, and what is drawn is
not cut. Its triangles turn as those of the piece,
anticlockwise from outside. **Some are very thin: go by the points, and not by the planes.** A plane that is found again
from three points of 32 bits may pass some millimetres away from the others. Each of its points is there once: two
triangles that touch name the same ones. That is up to 506 triangles, on a piece that is round: an engine that takes
fewer, as Unity with 255, is to be given a simpler form of that one. How many it has is in its row.

### Runs

Triangles of a piece that have one material and are on one side of it, **with points of their own**: to leave a run out
is to leave out its points and its triangles, and nothing else is to be counted again. A piece may have several on its
outside with one material, as of a face and of a cut that are painted alike: the two are no key.

| `contact` | |
|---|---|
| A row of the contacts | The run is all that the piece has of that contact, inside the shape |
| `0xFFFFFFFF` | On the outside: a face that the intact part shows |
| `0xFFFFFFFE` | Inside, and no contact: too thin, or between two bits of one piece. It is always drawn: nobody sees it, and it closes the piece |

`material` is a row of the materials, whose `id` is one of those of [the index](engine.md#indexjson), as in the
`materials` of a mesh. The places on the picture are those of the FBX, where V goes up, from the bottom of the picture: they
are read with the pictures of the material as they are. An FBX may have two sets, when its shape has [a
sign](scripts.md#a-sign-with-a-material-of-its-own): these are the first.

A mesh of some pieces, whole or not, is then:

```text
for each piece, for each of its runs:
    if its contact is a row of the contacts, and both pieces of that contact are in the mesh: pass over it
    add its points, its normals and its places on the picture
    add its triangles, each corner moved by how many points were there before
```

### Contacts

A flat face that two pieces share, the lower number first. Two that meet in several places, around a
hole, or in several planes have one for each. The area is in square metres, the centre is that of the face, and the
direction, of length 1, goes across it from the first piece to the second. The cracks of a contact follow each other.

- **A contact between two shapes of a part has no triangles.** The two touch, as a plank on its post, and nothing was cut
  there: no run names this contact, it has no cracks, and each of the two pieces is closed without it. It is read as any
  other one, with its area, and it holds as any other one. Nothing is left out of a mesh of the two. Its area is that of the
  envelopes where they are the nearest, seen along its direction: about right for boards, and up to four times too large for
  a bolt.
- **A contact stays where a cut took its place away.** Only envelopes are cut, so the ends of two of them may be some
  millimetres apart where what is drawn still touches.
- **A part may begin in several groups.** Shapes that are more than a millimetre apart have no contact: six slats are six
  groups before any blow. A game that drops what no anchor holds drops them at the first one.
- **A contact has no least area.** Only a face narrower than 0.002 mm is none: two pieces may hold by a corner, under a
  square millimetre. A game that divides by the area, or that counts the neighbours of a piece, says what it takes for
  nothing.
- **They are inside a part, and never between two.** The file says nothing of what holds a door to its frame, each a part,
  nor a wall to the ground: a script says it with [a fixing or an anchor](fixings.md), which names the piece
  that carries it in the description of the output. What is to hold by its contacts is in one part. What only lies on
  another part is [a rest](#what-rests-on-another-part).

### Cracks

The sides of a contact that are on the outside of the shape, each from a point to another: lines to draw on the intact part
before anything comes off. A contact that is deep inside has none.

## What rests on another part

A wall of courses, each a part tied to the one under it in a few places, is broken in a game that walks from the ground:
the block between two gaps has no tie of its own, and lies on the course below. **The description of the output says,
for each two parts that both break, the pieces that touch**, in `rests`, after [`fixings`](fixings.md#in-the-build):

```json
"rests": [
  { "between": [
      { "path": ["course_0"], "made_from": "9b0c…" },
      { "path": ["course_1"], "made_from": "41d7…" } ],
    "pieces": [[0, 0, 0.05, -0.4, 0.125, 0, 0, 1, 0], [1, 0, 0.0125, -0.175, 0.125, 0, 0, 1, 0], …] }
]
```

The numbers are only an example.

| Field | |
|---|---|
| `between` | The two parts, the first one first in the order of the nodes: `path` and `made_from` as those of [an end of a fixing](fixings.md#in-the-build). A part of a model that is placed is there through its occurrences |
| `pieces` | A row for each two pieces that touch: the number of the piece in the first part, then in the second, the area in square metres, the centre, and the direction from the first piece to the second. The area is in the space of the root of the output, the size of the place that it is given not counted. The centre and the direction are in the space of the node of the first part, in a mirror too. The direction is of length 1 there; in the world, it is what that node makes of it as a vector, brought back to a length of 1, as `TransformVector` in Unity: with a size that is not the same along the three axes, neither as a direction, which leaves the size out, nor as a normal |

- **A rest is not a tie.** It bears what is over it, and holds nothing aside nor up. **Every direction is there**: an output
  may be placed turned, and only the game knows where up is. The second piece lies on the first where the direction goes up
  in the world, and the first on the second where it goes down. A game that walks from the anchors takes a part that lies on one
  that stands, by a direction that goes up enough in its world, as standing, and lets it fall when that one falls. It is
  never to be glued by it: a crate that is hit is not to pull the ones over it up. Which direction is enough, the weights and
  what gives way are for the game.
- **They are found as [the contacts across two shapes](broken.md#several-shapes) of one part**: from the envelopes, up to 1 mm
  apart, along the plane that parts them the best, with the area seen along it. A face on a face has its area; an edge on
  a face, as a roof on the top of a wall or a round log on a floor, a band of a millimetre or so; two edges across each
  other, or corners, nothing. A piece that touches several pieces is in a row for each. They are found in the space of the
  output as it is made: where it is placed, and how far from the origin of what places it, changes nothing of them, to the
  byte.
- **A strip narrower than 2 mm is no rest where one of its two pieces rests by more on the other part, beside it.** Two
  shapes of a part that go into each other, as the blocks of a course laid a millimetre into the next ones, share a strip,
  and the first of the two keeps it: a lintel that ends over such a joint would stand on the strip at one end, and not at
  the other. So each end stands on the block under it alone, in a mirror too. Beside is within 2 mm, by the boxes of what
  the two rests share. A thing that narrow that rests by nothing else beside it, as a plate on its edge or a round log,
  keeps it, even on a slab that carries a crate of its part further away.
- **Two pieces that go into each other rest only where the way out is no guess.** Up to 1 mm, always. Deeper, up to 25 mm,
  as a course laid in its mortar or a log sunk in a floor, only where every way out that is more than 30° aside from the
  shallowest is at least 3 times as deep. Past that, nothing. A block sunk 2 cm in a course 25 cm wide rests on it; sunk 2 cm
  over 3 cm of the edge of another one, it could be beside it as well, and rests on nothing. The envelopes alone cannot tell
  a beam sunk 2 cm in a wall from a block sunk 2 cm in a slab: the beam rests along its length, which no game takes for up,
  and sunk 10 cm, on nothing. Say what holds a beam in a wall or in a notch [with a fixing](fixings.md). The build says
  nothing of what is left out so, as a building with its beams in its walls is right; [`ka inspect
  --pieces`](cli.md#inspect) says how many two parts go too deep, and the deepest. **In lumps, each two pieces are judged
  alone**: where a joint of the lumps meets the face, the way out is a guess, and a course in lumps that is sunk loses some
  of its area there, up to about a tenth, by estimate, at 2 cm.
- **Two parts that nearly touch rest on nothing**: a block laid 2 mm too high falls in a game. The build says nothing of
  it, as a gap is right in most models; `ka inspect --pieces` says how many two parts are from 1 to 5 mm apart across a
  face, where they would rest once brought together, and the nearest. Two parts that rest on each other elsewhere, that a
  fixing holds, or that go too deep into each other somewhere, are not counted.
- **Only between two parts that both break.** Inside a part, it is a contact, and holds. A part that does not break is one
  body, whose collider the engine rests on what is under it; its hull would lie too, as that of a table fills the space
  under its top. Two parts that touch by nothing that is broken have no entry.
- **Between two outputs**, as a crate on the slab of a yard, it is in the description of what places both, as a fixing is;
  ten occurrences of a model say what rests inside it once, in that model. So the `content` of the yard changes when the
  crate breaks in another way.
- **Only there when `destruction` is on and there is one.** Without it, the description is the same, to the byte, as
  before there were any.
- **Too many pieces at one place stop the build**, with the two parts whose pieces are the most often near each other and
  what to do: put the parts apart, or give them larger pieces. It is [counted](hostile-files.md#what-bounds-a-reading), and a
  game never takes a part of the list for the whole.

## What it takes

A wall of 4 x 3 x 0.2 m in pieces of 0.25 m has 192 pieces, 564 contacts and 3,968 triangles, and takes about 440 KB. Half
of it is the points. The count goes with the square of the size of the pieces for a wall: twice as large, a quarter.

## What is not broken

It is said, with the part and why, but for [a rope](ropes.md#what-breaks-of-it), which a game cuts where it chooses, and the build is made without its pieces, with the part among
[`not_broken`](engine.md#outputsnamejson): a part with an open shape, a file, one that holds only models
that are placed, one of a single shape that its pieces, or its splinters, are too large for, one whose shapes stay in
one, as they go far into each other or are too small to come off alone, and what
[cannot be broken](broken.md#what-is-refused), as too many pieces. So is a part that a variant hides
some of, or puts a texture on: the pieces would not look like it, and it is said which, on which material. A colour, a
roughness and a metal of a variant are on the pieces.

**All the parts of an output have one limit together**, that of [the shapes of a script](scripts.md#the-shapes): 2,000,000
triangles and 1 GiB, counted as the work is done, what is let go included, and [the looks](hostile-files.md#what-bounds-a-reading)
that the pieces of several shapes take to be parted from each other. **A wall takes about four times the triangles
that its pieces have**: the one above, some 14,800, so that about 135 of them fit, one more or one less as each breaks in
its own way. The part that goes past it stops the build, before the next one is broken, and the sentence names it, with
how many fit: a larger size makes fewer pieces, and a part that is a model of its own is another output, with a limit of
its own.

**A part that goes past it alone is one that cannot be broken**: it is said as the others are, takes nothing from them,
and the build is made. When its shape alone has too many triangles, that is what is said: a size of the pieces seldom
mends it, and a larger length in [`:divided`](scripts.md#a-shape-divided) does. That is so of eight parts of an output.
Another one stops the build: to find that one is too heavy takes as long as to break all that may be.

`ka inspect --pieces`, `ka render --broken` and [the window](window.md#what-a-model-breaks-into) have the same limit, for
the parts of each model as in a build: a large building that places a hundred models is broken as its build is. What
two models share is broken once, and taken from the limit of the first. `ka inspect` counts what comes before the part
that goes past it, and [says where it stopped](cli.md#inspect); the two others draw nothing. What they draw has [a limit
of its own](cli.md#a-model-in-its-pieces).

**The parts are broken at once, on the cores that are spare**, two at a time in a build of the window, the longest
first. They are then counted in their order, as if they were broken one after the other: the pieces, the part that
goes past the limit and the sentences are the same, to the byte, on one core as on sixteen.

All of them take the triangles and the memory from the one limit as they go, what they made so far included. One
that finds too little left waits for another to give back what it took, and is begun once more. Those that come before
it are then broken first, and what was made for those after it is given back. So what is made for nothing is never more
than the limit holds at one time. While the parts are counted, what was made for those that come after is held beside:
twice the limit at most, as when a part is tried alone.

What a command before broke is [taken from the cache of the user](broken.md#what-the-next-command-takes), and takes from
the limit what breaking it took: the file is the same, to the byte. Reading it takes some four times its file for a
moment, besides the limit: 256 MiB of them at most at once, and a part that finds no room is broken. The first command
on a large folder writes what it breaks there, some 220 bytes for each triangle of a piece: hundreds of megabytes for a
large building, by estimate, and 2 GiB of the disk at most.

A build that is stopped while it breaks a part ends within a second, and writes nothing.
