# The same objects

An object that is there several times is known as such, whatever made the file: five casters, two
armrests. In [the window](window.md#the-parts), one of them chooses them all, and
[`ka inspect`](cli.md#the-objects-that-are-the-same) names them. Nothing of it is written in the model, nor
with what is tried on it: each object keeps its own changes.

## What is the same

Two objects are the same when a move, a turn, and a mirror if one is needed, lay all the triangles of
one on those of the other, with the same material on each.

- **The place does not matter**, nor whether it is on the object or in its points, as a tool that
  applies it writes it. A size does: a caster twice as large is another one.
- **Neither do the mesh, the order and the cut.** Two objects that share a mesh are the same, and so are
  two copies of it, written in another order, with their vertices apart or not. A square may be cut
  along its other diagonal: in the demo chair, that is what 266 of the 1620 triangles of one armrest are
  to the other one.
- **What an object holds counts with it.** The same post with its pad in another place is not the same,
  and an object that only holds another one is not that one.
- **A mirrored one is the same, and said to be so**, as a left armrest is of the right one. An object
  that is its own mirror, as a wheel, never is.
- **The material is the one of the file.** A copy of a material under another name is another material.

A point may be a thousandth of the reach of the object away, which is how far it goes from its centre.
The normal of a corner may be some thirty degrees away: a tool computes it from the triangles, and
those of the two armrests are ten degrees apart where the squares are cut otherwise. So soft edges are
told from sharp ones, but a round of many sides that is smooth is the same as one that has faces.

The colours of the corners have to be the same too, to one part in 256. White is the same as none.

What is not looked at: the coordinates of the textures. Two boxes that show two places of one picture
are the same here.

## What it costs

It is computed once for a model, away from the window, the first time that one of its parts is chosen.
`ka inspect` computes it each time.
What tells objects apart at a low cost comes first:

1. The triangles of each material and the tree of what each one holds. An object that is alone there
   costs nothing more.
2. The same meshes are compared by their places alone.
3. The others, by their area and by how far they go from their centre, then point by point with at most
   256 others that are nearly as large.

A file may be made for this to last. So the looks are counted, for a comparison and for the model, and
an object of more than 1.5 million triangles is only the same as those that show the same mesh. Past
that an object may be missed, or be said mirrored when it is its own mirror. It is never said to be the
same without having been compared, and `ka inspect` says when a limit was reached.

Measured on the machine of the CI, without the optimizations of a release: the demo chair in 10 ms;
ten thousand objects, a thousand of them the same wheel with its place in its points, in 1.1 s; two
copies of a mesh of a million triangles in 4.8 s.
