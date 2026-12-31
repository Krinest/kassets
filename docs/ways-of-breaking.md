# How each matter breaks

**Accepted, and made in steps. The first one is there: `into = "splinters"`.** The shards of [glass](#glass) and
`shape:grain` are not made yet: what this page says of them is the plan, [in its order](#in-which-order). [What is
still open](#open-questions) is at the end.

All that is broken [breaks as concrete does](broken.md#how-a-shape-is-broken) when nothing else is said: in lumps, of
the size that the matter says. A crate of boards in lumps looks like stone, and a pane in lumps like a biscuit. **A
matter says what it breaks into, with one word more, `into`**: `"splinters"`, long along the grain, or `"shards"`,
around a star. Without it, the pieces are what they were before the word, to the last bit.

Both are the cells of the lumps around other points, or with a length that is counted otherwise. A piece is still convex
but where the shape is not, a contact is still flat, and [the file](pieces.md#the-file-version-1) does not change.

Out of it: where a thing is hit, what gives way and when. Kassets has no strength. Sheet metal that bends is out too.

**The figures** are of a copy of the rule of the cells, in a few lines and out of Kassets. For the wall of 4 x 3 x 0.2 m of
[`pieces.md`](pieces.md#what-it-takes) it gives 192 pieces, 565 to 570 contacts and 3,976 to 4,016 triangles by three
numbers of chance, where that page says 192, 564 and 3,968. What is reckoned otherwise says `by hand` or `by reading`.

## In a script

```lua
-- crate.kasset: an open crate, each board a part.
local pine = ka.material("pine", { tint = "#b98f5d" })
local raw = ka.material("pine_raw", { tint = "#d8b98a", roughness = 1 })
local timber = ka.matter("timber", { pieces = 0.04, into = "splinters", inside = raw })

local function board(name, long, wide)
	return ka.part(name, { ka.box(long, 0.02, wide):paint(pine) })
end

return ka.model({
	version = 1,
	make = function()
		return ka.part("crate", {
			board("floor", 0.90, 0.56):move(0, -0.01, 0),
			board("front", 0.90, 0.12):turn("x", 90):move(0, 0.06, 0.27),
			board("back", 0.90, 0.12):turn("x", 90):move(0, 0.06, -0.27),
			board("left", 0.52, 0.12):turn("x", 90):turn("y", 90):move(-0.44, 0.06, 0),
			board("right", 0.52, 0.12):turn("x", 90):turn("y", 90):move(0.44, 0.06, 0),
		}, { matter = timber })
	end,
})
```

It has 72 splinters: 42 for the floor, 9 for each long side and 6 for each short one.

| `into` | `pieces` is | For |
|---|---|---|
| Not said | The size of a lump, as today | Concrete, stone, plaster, a brick |
| `"splinters"` | The width of a splinter, across the grain. It is about 8 times as long | Wood |
| `"shards"`, not made yet | The side of a square of the mean area of a shard | Glass, a tile, a plate |

- **It is of each call**, as [`pieces`, `inside` and `seed`](scripts.md#what-a-part-is-made-of) are: `timber` in splinters
  and `timber` in lumps are one matter for the game. Without `pieces`, it is an error, as `seed` is.
- **A script that says `pieces = 0.2` gets what it gets today**, whatever the name of its matter: `timber` does not
  mean splinters by itself, as Kassets reads no meaning in a name. `into = "lumps"` is no word: to say nothing says it.

### The grain is of the shape

**The matter says that it splits along a grain, and the shape has the grain.** One `timber` is for all the boards.

- **It goes along the longest side of the shape as it was made**, before it was moved or turned: the box that
  [the squares](broken.md#how-a-shape-is-broken) are laid over today. So a board that is turned by 37 degrees keeps its
  grain, and nothing is written. Sides that differ by less than a hundredth are as long: X is then taken, before Y,
  before Z.
- **`shape:grain(way)` is to say another one**, and is not made yet: `way` is three numbers as for
  [`:cut`](scripts.md#a-cut), where the shape is now. It is for a square panel, for a stub that is wider than long, and
  for a bar that `ka.swept` draws aslant. `:move`, `:turn`, `:mirror` and `:cut` keep what it said, and `:warp` does not
  bend it.
- **The grain is straight.** A bent board has straight splinters, as one that was sawn. To follow the bend, the shape
  would be broken before it is bent, and its contacts would not be flat any more.

What is done to a shape, and its grain, as long as nothing says another one:

| | |
|---|---|
| `:move`, `:turn`, `:mirror` | They keep it, with the very same splinters. So does a part, or a model that is placed, that is moved or turned |
| `:cut` | What is left has a box of its own, along the same axes. A board that is cut across, and stays the longest that way, keeps its grain. A stub does not: its splinters go across it |
| `:warp` | It is the longest side of what `:warp` gave, along the axes of the part where it was called, and no more those of the shape as it was made: bend a board along an axis, then turn it |
| `:divided`, `:sign`, `:lay`, `:paint` | They move no point: it stays |
| A hole of `ka.extruded` | It takes nothing off the box: the grain goes on on both sides of it |
| Several shapes in one part | [They are not broken](pieces.md#what-is-not-broken): each its own part, with its own grain |
| The light detail | It is another shape, with its own pieces, as for lumps. Where two sides of a round shape are nearly as long, as those of a disc, the grain may go along the other one |
| A node that a game gives a size | The pieces are in the space of the part, as [those of a lump](pieces.md#where-it-is): they are made larger with it, and are not broken again |

**`:lay` does not say the grain, and the grain does not move the pattern.** They are often the same without a word: a board
made along X has [the pattern along X](scripts.md#where-the-pattern-starts), and so its grain. But:

- `:lay` is a look: a turn on each face, and not a way in the shape. The four long faces and the two ends each have their
  own, and what the picture shows along its width is not known: it may be planks, or paint.
- [What a part was made from](pieces.md#parts) says nothing of the look: a wall that is painted again keeps its pieces.
  With the grain read from the pattern, to turn the picture would lose what a game noted.
- A post that is made standing, with a plain tint, would have its splinters across it, and nobody would be told.

The faces inside need nothing more: they are laid as those of [a cut](scripts.md#a-cut), and `:lay` turns them with the
others, by reading. A post that is made along Y and laid with `turn = 90` has its picture along Y inside too.

### Why so, and what was put aside

- **`way = "splinters"`**: in a script, a `way` is three numbers that point somewhere, in `:cut` and in `:sign`. Beside a
  grain, it would be read as its direction.
- **A number, `long = 8`**: it says wood, and never glass, so a name would come beside it. It may be added later, and
  changes nothing of what does not say it.
- **`pieces` with three numbers**: they would be along the axes of a shape, and a matter is for several shapes.
- **`grain` in the matter**: each board that is made along another axis would need a matter of its own.
- **By the name of the matter**, or by its material: the pieces of today would change, and a name would have a meaning.

## Wood

**It is the cells of the lumps, along a grain that is counted 8 times shorter.** The squares are 8 times as long as they
are wide, and so is the distance that tells which point is the nearest. Nothing else is new. Across the grain, a square
is as today: a board that is thinner than its splinters has one in its thickness.

**The ends are aslant by themselves.** Two points that follow each other along the grain are never quite in one line, and
the plane half way between them leans as much more as the grain is shorter. Over 20 numbers of chance, for the plank below
at 0.05 m:

- a face between two splinters that follow each other is at 28 degrees from the grain in the middle case, where a saw
  cuts at 90. A splinter ends in a point or in a chisel;
- where the plank opens across, the ends are 0.21 m apart along it in the middle case, and never under 0.10 m: the
  points are at random in their squares, so no line goes straight across;
- a splinter is 0.33 to 0.63 m long.

What it takes, for a plank of 2 x 0.2 x 0.03 m:

| `pieces` | `into` | Pieces | Contacts | Triangles |
|---|---|---|---|---|
| 0.05 | not said | 160 | 412 | 3,008 |
| 0.05 | `"splinters"` | 20 | 43 to 47 | 336 to 368 |
| 0.03 | `"splinters"` | 56 | 149 to 162 | 1,088 to 1,192 |
| 0.02 | `"splinters"`, two in the thickness | 260 | 1,259 | 8,364 |
| 0.2 | not said | 10 | 9 | 120 |
| 0.2 | `"splinters"` | 1: [it is said](#what-is-refused-and-the-sentences) | | |

It is cheaper than lumps as wide. The limits are those of today, 2,000 cells and
[what an output may take](pieces.md#what-is-not-broken).

- **Large pieces in the middle, thin ones where it gives: the game makes them.** Where a plank gives is not known here.
  The splinters are the least that may come off, and [those that still hold together are one
  body](pieces.md#what-an-engine-does-with-it): around the blow the contacts give way and thin pieces fly; farther, twelve
  splinters that hold are half a plank, with a ragged end.
- **Put aside: splinters of several widths**, wide ones, then thin ones at two places. It was tried: 22 pieces and 424
  triangles, and it looks right when the plank gives at one of the two. Anywhere else, a wide block comes off.
- **Put aside: ends in fibres**, as teeth on one piece. A contact is flat, so ten teeth are twenty contacts, and a piece
  with teeth is not convex: its envelope would be in its neighbour by the length of the teeth, and an engine throws apart
  two bodies that are in each other. Fibres that fly are for the effects of the game.

## Glass

**One shard in the thickness.** A pane in lumps has it already, when its thickness is under one and a half times `pieces`.
Lumps have their points at random in the thickness, so their faces lean a little. `"shards"` has them all half way through
the shortest side of the box: one in the thickness whatever `pieces` says, and each face straight across.

**The points are on rings around a middle, the same rays from one ring to the next**, each a little off. Between two of one
ring the plane goes nearly through the middle: that is a ray. Between two rings it goes across: long shards, that are thin
near the middle and wide far from it, and a small one in the middle. There are as many rays as bring, inside the box, at
least as many points as lumps would have, and a ring for each 8 rays.

For a pane of 1 x 1.2 x 0.006 m with `pieces = 0.2`, over 10 numbers of chance: 32 to 44 shards, 78 to 111 contacts and
572 to 800 triangles, where lumps are 30, 69 and 520.

### The star without the blow

Nobody knows before the game where a pane is hit. **The first crack that is seen where it is hit is drawn by the game**:
the shards are only what falls. What may be done:

| | |
|---|---|
| Long shards at random, without a middle | Never at the wrong place. But each goes another way than its neighbour, which no cells around points give: it is cutting by lines, one after the other, where a side has several neighbours. Another breaking altogether, for less than a star |
| A star in the middle of each pane, or in a corner of it | The cheapest. Ten windows in a street show the same star. **The two are compared on renders before the shards are written** |
| **A star by the `seed`, in the middle half of the pane** | **Recommended**, unless that comparison says another place. Each part has [a number of its own](pieces.md): two panes of one model have two stars. One word, one set, and nothing to choose for a game that does not care |
| Several stars, that a game chooses from | The same, with a `seed` that is a setting: there already |
| Several sets in one file | A version 2 of the file, for what the line above gives |

**Several sets are a possibility, and not the way a pane is made**: they are several outputs of one model, as [for a
wall](pieces.md), and nothing is written for them. A pane says
`ka.matter("glass", { pieces = 0.2, into = "shards", seed = s.star })`, where `star` is a setting from 1 to 4, and a small
script places the four so that a build has them. On a blow, the game takes one of the outputs: the node is the same, the
pieces are at the same place, and only one of the four is ever drawn in pieces.

- **The first piece is not said to be the middle of the star.** Its centre is not the point where the rays meet, and
  that point may be in a hole. The shards are numbered from the middle out, ring after ring, and nothing more is written
  in the file.
- **What it gains is modest, and it is to be known**: on that pane, a blow anywhere is 0.46 m from the only star on
  average, 0.31 m from the nearest of four and 0.25 m from the nearest of eight.
- A game that wants the star under the blow, always, cuts the pane itself: it is a flat outline, and the game has it.

A bottle has its rays through both sides, and each side has its own shards. A star may have its middle in a hole.

**Toughened glass is only a size**: it falls in crumbs, and crumbs are lumps. On that pane, `pieces = 0.03` without `into`
makes 1,320 pieces and 25,984 triangles. Just under 0.025 m it is refused, over 2,000 cells: finer grains are for the
effects of the game.

## Bricks, tiles, boards side by side

**The line: what is seen before it breaks is a part, and what is seen only once it is broken is a way of breaking.** The
joint of a brick is drawn, has a place that the author chose, and is the same on each wall. A splinter is nowhere before.

- **A wall of bricks is then a model**: each brick is a part, in lumps of its own or whole, and what holds it to the next
  one is a fixing, [as is proposed](https://github.com/Krinest/kassets/issues/646). The wall opens along its joints first,
  once the game has a joint bear less than a brick.
- **What it takes**: a wall of 4 x 3 m in bricks of 0.22 x 0.065 m has about 700 of them, by hand, each a node of the
  output, and some 2,000 fixings. It is for the wall that matters. For the others, one shape with a picture of bricks, in
  lumps of the size of two or three bricks, or blocks of some courses, each a part.
- Tiles on a wall are parts, each fixed to the wall. So are boards side by side: each has its own grain, and its nails.
- **`into = "bricks"` is refused.** The cells around points give no bond of bricks: where the rows are shifted by half a
  brick, they are six-sided. And the matter would have to know the width, the height and the start of the joints, which
  the picture has already, and the two would differ.

## The bars in the concrete

**Out.** Bars that are left across a gap are a look, and not a support: nothing hangs from them by itself.
A piece is one closed shape, and what it shows inside is one material. A bar goes through ten of them. When the
wall opens, it holds what it goes through, bends, then lets go: that is a strength, and a metal that bends.

**What a script can do today, without a word more**: the bars are a part, in the wall, with a matter that has no `pieces`,
`ka.matter("steel")`. Nobody sees them until the wall opens; they are then there, straight and whole, across the gap, and
the pieces fall from around them. By reading, a bar inside a closed wall is [held to
it](kassets-toml.md#pieces-that-touch-nothing) for the limit `apart`.

- The bars and the pieces are in each other: the game does not let the ones hit the others.
- They cost their triangles in the intact model too, where nobody sees them: a few bars, of six sides.
- A lump that hangs from its bar is for the game: a fixing at each place where it holds has its `piece`.

## What a game reads

**Nothing new**: the file is in version 1, each table is as it was, and the readers of today read it. The description, the
index and their versions do not change: they have never said the size of the pieces, and do not say `into`.

- [What a part was made from](pieces.md#parts) counts `into`, and the grain that is used, **only when `into` is said**. So
  no number that a game noted changes with this version.
- A fixing finds its piece by its place, as for lumps. A splinter holds a ball of a fifth of its square across the grain,
  as a lump does. The shards near the middle are smaller: a fixing there is more often between two, and it is said.

## What is refused, and the sentences

| | When | |
|---|---|---|
| Another word | The script runs | `"into" of ka.matter is "splinter": "splinters"?` |
| `into` alone | The script runs | `the matter "timber" has "into" and no "pieces": it is broken only once their size is said` |
| A grain of 0, 0, 0, once `:grain` is there | The script runs | `the way goes nowhere: its three numbers are 0` |
| Splinters too large | [Not broken](pieces.md#what-is-not-broken) | `splinters of 0.2 m are too large for it, and leave it in one. Write a smaller size, as half of its width or less` |
| Shards too large, once they are there | Not broken | The sentence of today: a pane that would be one lump stays whole |
| Too many | Not broken | The sentence of today, with the count of what was asked |

- **Splinters leave a shape in one** when it is under one and a half of them across the grain, and under twelve times
  `pieces` along it. It is found without breaking, as today, so `ka validate` says it.
- `"shards"` is another word until it is made: `"into" of ka.matter is "shards": there are "splinters"`.
- **Not said: a grain on a shape whose matter has no splinters.** It does nothing there. The shape is made before a part
  gives it a matter, and a setting may choose between two.
- Not refused: splinters on a cube, or shards on a block. They are what was asked, and `ka render --broken` shows them.

## What is shown

- `ka inspect --json` has `into` in each of `matters[].breaks[]`, `null` when it is not said: two ways that differ by it
  alone would be the same line twice. The text of `ka inspect` is as it was.
- The mean size stays the side of a cube of the mean volume: 0.084 m for the plank at 0.05 m. It is right, and says
  little of a splinter; the window has the three sizes of the one that is chosen.
- `ka render --broken` and the section `Pieces` of the window do not change.

## In which order

1. **`into = "splinters"`, along the longest side: it is there.** Worth a version alone: every crate, door, fence and
   beam, with one word and no new cells.
2. **`into = "shards"`.** Other points, that are in no grid: their neighbours are looked for in another way.
3. **`:grain(way)`.** It may follow, and nobody waits for it. It changes nothing of what does not say it. Until then, a
   stub or a square panel has the grain that its box says.

## Where the code goes

| | |
|---|---|
| `kassets-core`: `solids/broken/cells.rs` | The heart of it. `Cells` counts its distances by a number for each axis, 1 or 1/8 along the grain: in `plane`, `around` and the squares of `Grid`. Multiplied by 1, a number is the same to the bit. For shards, points without squares: `around` then takes them all, from the nearest, 2,000 at most |
| `solids/broken/mod.rs` | `way` and `lines` take the way across from `plane`, and no more from two points, which is right only where all axes count alike. `broken_from` adds `into` and the grain when they are said. `WAY` stays 2 |
| A grain that is along no axis | The points are turned to it for the cells alone, and the shape stays where it is |
| `solids/mod.rs` | `stays_whole`, by the same squares. The grain, in `Made`, beside where the pattern starts |
| `matters.rs` | `into` in `Matter`, `Way` and `BreakFacts`; a sentence in `NotBroken` |
| `engine/breaks.rs` | `into` in `Break`. Nothing in `engine/pieces.rs` |
| `kassets-script`: `api.rs`, `library.rs`, `assemble.rs` | The option, `:grain`, and what is given to `stays_whole` |
| `broken.md`, `scripts.md`, `cli.md` | What they say of concrete, and of the splinters and the rays that are not made |

## The tests

| | What it says |
|---|---|
| `other_pieces_have_another_number` | There today. Its number does not change: without `into`, all is the same to the bit |
| `a_matter_says_what_it_breaks_into` | The words, the two errors, and two ways of one matter that differ by it alone |
| `a_plank_breaks_along_its_grain` | Its pieces are longer along X than across, and closed; the whole volume is there |
| `the_ends_of_splinters_are_not_in_one_plane` | Where a plank opens across, over several numbers of chance |
| `a_turned_plank_has_the_same_splinters` | Turned by 37 degrees, then moved: the same pieces, at another place |
| `the_longest_side_is_the_grain_and_a_tie_is_x` | A post made along Y; a square panel, and one a thousandth longer along Z |
| `what_it_breaks_into_changes_what_it_was_made_from` | Lumps, splinters and shards of one shape, size and number are three |
| `splinters_too_large_leave_a_part_whole` | And it is said by `ka validate`, with nothing broken |
| `any_shape_breaks_into_splinters` | Holes, corners, round shapes and a mirror: closed pieces, and the whole volume |
| `a_cut_and_a_warp_have_the_grain_of_what_they_leave` | A board that is cut across, a stub, and a board that is warped once it stands |
| `a_pane_has_one_shard_in_its_thickness` | Each shard has something of both faces, with `pieces` under the thickness too |
| `a_seed_moves_the_star` | Never out of the middle half |
| `a_star_in_a_hole_is_still_broken` | A pane with a hole where its middle falls |
| `a_grain_that_is_said_is_kept` | Through a move, a turn, a mirror and a cut; as it was said after `:warp` |
| `the_pattern_and_the_grain_do_not_follow_each_other` | `:lay` changes no piece, and `:grain` no picture |
| `splinters_are_read_by_the_reader_of_today` | The file of a crate and of a pane, in version 1, each table looked at |

## Open questions

1. **Is a splinter 8 times as long as it is wide?** Recommended: yes, one number for all, to be judged on a render before
   it ships. At 4 the plank above has 40 pieces, and they look like bricks; at 12 it has three lengths only. After it
   ships, another number gives other pieces, and what games noted of them is lost.
2. **Is the star in the middle of a pane, or in a corner?** A render of each is compared before the second step is
   written.
3. **Do bars that are left across a gap look right when they are straight?** Recommended: one trial with a wall and
   three bars. It needs no code, and says whether anything is missed.
4. **Should `ka validate` say that a matter is in lumps whose name says wood?** Recommended: no. Kassets reads no
   meaning in a name.
