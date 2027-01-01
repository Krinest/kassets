# What holds two parts together

A door is held in its frame by two hinges and a lock. The hierarchy does not say it: it is what moves
with what, and not what holds what. **A fixing says that two parts are held together, at one place, under a
name.** Two parts may have several.

It is **[a point](assemblies.md#points-pivots-what-comes-off-volumes) that says what it holds**, with one word more, `:holds`.
A build has it in the description of the output, from each side, with the piece that carries it once a part is broken.
**An anchor** is a fixing with one end in the model, `:anchors`: what is at the other end, the ground or a wall of the
game, is outside. It belongs to [the module `destruction`](kassets-toml.md#modules).

Out of it: what a fixing resists, when it gives way, what falls and what stays up. Kassets has no strength. A
crate that only rests on another one is not fixed to it: that is [a rest](pieces.md#what-rests-on-another-part), which
the build says once both break. A plate that is welded all along takes several fixings, one for each place.

## In a script

```lua
-- gate.kasset: a leaf on two hinges.
local oak = ka.material("oak", { tint = "#8a5a3c" })
local timber = ka.matter("timber", { pieces = 0.2 })

return ka.model({
	version = 1,
	make = function()
		local post = ka.part("post", { ka.box(0.12, 1.4, 0.12):paint(oak) }, { matter = timber })
		local leaf = ka.part("leaf", { ka.box(1, 1, 0.04):move(0.5, 0, 0):paint(oak) }, { matter = timber })
		local hinge = ka.point("hinge", { role = "hinge" }):holds("post", "leaf")
		return ka.part("gate", {
			post:move(0, 0.7, 0),
			leaf:move(0.065, 0.7, 0), -- 5 mm from the post.
			hinge:move(0.0625, 1.1, 0):named("hinge_top"),
			hinge:move(0.0625, 0.3, 0):named("hinge_low"),
		})
	end,
})
```

- **`point:holds(one, other)`** gives the same point, that holds these two parts. They are written as
  [`:point`](scripts.md#a-piece-on-a-point) finds a point: the names from the part that the point is in, `"left/leaf"`, or
  a name alone when no other part under it has it.
- **`point:holds(one)`** holds that part to the one that the point is in: a leaf, in a part that draws the frame itself.
- **The two are the parts that draw**, and not a group around them. What a group holds together is said part by part.
- `:move`, `:turn`, `:mirror`, `:named` and copies keep what it holds. `:holds` again says other parts. What
  `part:point("hinge_top")` reads is a place only: its names were those of another part.
- The names are looked for when the point is put in a part, by `ka.part`. So a leaf that a setting takes away takes its
  fixings away in the same `if`, or it is an error.
- A part that draws and a group may have one name: a name alone is that of the part that draws, when the group is not
  beside the point. What is there is found first, by its path: beside a group `leaf` that holds a part `leaf`, it is
  `"leaf/leaf"`. A whole path is what it says, whoever else has its name.

### Between two occurrences

A model has the points where it is to be fixed. What places it says what they are fixed to:

```lua
-- trolley.kasset: caster.kasset draws its fork in the part it gives, with a point "plate" on top, at 0.2 m.
local caster = require("./caster.kasset")

return ka.model({
	version = 1,
	make = function()
		local under = ka.point("under", { role = "bolt" }):move(-0.3, -0.02, 0)
		local deck = ka.part("deck", { ka.box(0.8, 0.04, 0.5), under }):move(0, 0.22, 0)
		local left = caster:make():onto("plate", deck:point("under")):named("caster_left")
		return ka.part("trolley", {
			deck,
			left,
			left:point("plate"):named("bolt_left"):holds("deck", "caster_left"),
		})
	end,
})
```

- The name of an occurrence is the part that its model gives. One inside is `"caster_left/wheel"`, found as
  `:point` finds a point there: when it is renamed in that model, it is an error here, with the nearest name.
- **The fixing is of the assembly that says it**, and the models that it joins know nothing of it: a caster that is
  placed elsewhere is free there. Two panels of a fence, two occurrences of one model, are joined in the same way.
- **What a model holds inside is said once, in that model.** Ten gates have twenty hinges, and nothing more is written.

### What holds to the outside

A post stands in the ground, and the ground is of the game. A wall is held by the slab of a level that no script knows:

```lua
ka.part("fence", {
	post:move(0, 0.7, 0),
	ka.point("foot", { role = "footing" }):anchors("post"),
})
```

- **`point:anchors(part)`** says that this part is held there by something that is not in the model. The name is found as
  that of `:holds`. **`point:anchors()`** is for the part that the point is in, as a wall that is one part.
- **Once the part is broken, an anchor is that of one piece**: a wall has one for each length of its foot that is to stay, as
  each half metre. One is enough for a post.
- **An occurrence may be anchored by what places it**, as it may be held: `wall:point("foot"):named("foot_west"):anchors("wall_west")`.
  An anchor that the model says itself is that of each of its occurrences.
- **Nothing says where it holds in the world, nor to what.** The game knows where it puts each occurrence, and finds what is
  there. Kassets makes no anchor by itself: neither of a part that touches the ground, nor of a contact.
- `:holds` after `:anchors`, or the other way round, takes the place of what was said before.
- `:holds("wall")` is another thing: it holds the wall to the part that the point is in.

## The place, from each side

The point is somewhere in the model as the script gives it. Kassets keeps that place **twice: in the space of the node of
each part**, as the points of [its mesh](engine.md#outputsnamejson). Once a part has moved, or is gone, the place on the
other one is still right.

| What happens | The fixing |
|---|---|
| The hierarchy: a part, or the point, is under another one | Changes nothing: the names are followed, then the places are found. A part that is under another is held by nothing until it is said |
| A part alone is moved, by a setting or by a number written by hand | Its place on that part is another one. Farther than [the tolerance](#how-far-a-part-may-be), the fixing is left out, and it is said |
| A mirror | The point goes where the mirror puts it, [with its +Z and its +Y](scripts.md#a-piece-on-a-point). An output `~mirrored` has its own places. One that is its own mirror is written once |
| A size, of a file that the project [corrected](kassets-toml.md#scale) | The place is in the space of the node, before that size, as its mesh is. The turn has no size |
| A variant that hides one of the two parts | The fixing [is left out](#what-is-left-out), and it is said. The point stays, as a point, when it is seen |
| A setting that opens the door | Another configuration, with its places. For a point on the axis of the hinge, only its turn on the leaf is another one. A latch is there only while the door is closed: `if s.open == 0 then table.insert(things, latch) end` |
| [A movement](movements.md) | Nothing is noted along it: the two places are those of the model at rest, and they part when a leaf slides. A latch that is there only while the door is closed goes as the movement plays, and is no error: the build has it when the model at rest has it, and the game lets it go. So for all but what holds [a rope](ropes.md) |
| A piece that [a hand moved](assemblies.md#places-given-by-hand), in the window or with `ka place` | The point stays where the script put it: its place on the piece is another one. Too far, the fixing [is left out](#what-is-left-out) as above, and it is a warning: the script moves the piece, and what it computes from it follows, or `--as-script` puts it back. `ka place` and the window say it at once, or that they could not look |
| A piece that a hand took away | Its fixings [are left out](#what-is-left-out), and it is said once for each. When both ends went, or the only one, or the point with its piece, nothing is said: there is nothing left to hold |
| A piece that a hand put down | Changes nothing: a name of the script of that model never means it. A model that places it sees it as any other part: a name alone may then have two, which is an error. Write the path |
| [Other settings tried](assemblies.md#other-settings-tried-on-one) on a piece | The names are followed in the piece as it is then. When it has no such part any more, that trial is refused, with the sentence of the script. When two are tried at once, a name alone that one has no more may be found in the other: write the path |
| A hand that moves a part in the scene of the engine | Kassets does not see it. The game has the two places, and how far they now are |

The turn is kept with the place. **Kassets reads no meaning in it.** The project says which axis is that of a hinge: +Y,
which is up in a point that nobody turned, is the simplest. Both places are found from the numbers of the script, in 64
bits, and rounded once to be written.

## What a game notes

**The identity of a fixing is that of its point**: `hinge_top`, or `left/hinge_top` under a part `left`. In a scene, it is
what a part is held by: the identities of the occurrences on the way, then that one. The hinge of the third gate and that
of the fourth are `gate_3`, `hinge_top` and `gate_4`, `hinge_top`.

| What changes | What a save finds |
|---|---|
| A fixing is added, before or after; the list has another order | The same |
| The point is renamed, `hinge_upper`, with `id = "hinge_top"` | The same. Without `id`, one that went and one that came |
| A part that it holds is renamed, with its `id` | The same, and `path` is the same too |
| It holds another part, or is elsewhere | The same fixing, with other ends |
| The part is broken in another way | The same fixing. Its piece has another `made_from`, and what was noted of the pieces is lost, as [without fixings](pieces.md) |

So a game notes: the fixing, by its identity, and that it gave way. For one end, **its `path`, and never its rank alone**:
`0` and `1` are the order that `:holds` gave, and an author may write the two names the other way round. A reader that
finds the `path` it noted at the other rank puts the state there. When neither end has it, as the fixing holds another
part now, what was noted of that end is dropped.
**Never the row of a fixing in the list, nor a piece without its `made_from`.**

## In the build

One field more in the description of an output, after `movements`:

```json
"fixings": [
  { "id": "hinge_top", "between": [
    { "path": ["post"], "position": [0.0625, 0.4, 0], "rotation": [0, 0, 0, 1], "piece": 5, "made_from": "9b0c…" },
    { "path": ["leaf"], "position": [-0.0025, 0.4, 0], "rotation": [0, 0, 0, 1], "piece": 20, "made_from": "41d7…" } ] },
  { "id": "foot", "to": "outside", "anchored":
    { "path": ["post"], "position": [0, -0.7, 0], "rotation": [0, 0, 0, 1], "piece": 0, "made_from": "9b0c…" } }
],
"fixings_left_out": [
  { "id": "hinge_low", "reason": "too_far",
    "what": "the fixing \"hinge_low\" is 0.034 m from the part \"leaf\": 0.01 m at most. Move the point, or name the part that it is on" }
]
```

The numbers of the pieces are only an example. The bolt of the trolley has `["deck"]` at `[-0.3, -0.02, 0]`, and
`["caster_left", ""]` at `[0, 0.2, 0]`: no part there has a matter, so there is no piece.

| Field | |
|---|---|
| `fixings` | Those that hold, in the order of the nodes. Only there when `destruction` is on and the script says one: `[]` when none holds, also when a hand took away all that they held |
| `fixings[].id` | That of the node of its point, which has its name, its label, its `role` and its place in what holds it |
| `fixings[].between` | Of a fixing: its two ends, in the order of the script. With one name, the part that the point is in comes second |
| `fixings[].anchored`, `to` | Of an anchor, in the place of `between`: its one end, and `"outside"` |
| `path` of an end | The part. The `id` of a node of this output; when it is an occurrence, then the `id` of a node of the output that it places, and so on. The last one is a part that draws, `""` for a root |
| `position`, `rotation` of an end | The place, in the space of that last node |
| `piece` of an end | The number of the piece that carries it, **in its part**, from 0: that of the row in the file is this one and the first piece of the part. Not there when the part has no pieces |
| `made_from` of an end | [What the part was made from](pieces.md#parts), in 64 lowercase hexadecimal digits. There with `piece` |
| `fixings_left_out` | [Those that do not hold](#what-is-left-out). Only there when there is one |

- **An anchor has no `between`.** A reader that looks for two ends finds no list, and not a list that is one short: what
  has one end on purpose and what lost one are never the same text. `to` says it in a word, for who reads the file.
- **What is in `fixings` holds.** Each end is on its part, and has its piece when that part is broken. There is no end
  without one, so nothing there is to be checked again.
- **Why the description, and not the file of pieces.** A fixing is there without any piece, and joins the parts of two
  outputs: the trolley has no file of pieces. A table more in that file would make it a version 2, which the readers of
  today refuse. In the description, a field that is not known is passed over. In both, the two could differ.
- **No version changes**: that of the build stays 1, and so does that of the pieces. A reader that does not know of
  fixings sees the points that it saw.
- **`role` makes no fixing.** A point whose `role` is `hinge` and that is not in `fixings` holds nothing: it is a place, or
  its fixing was left out.
- **`made_from` ties the two files.** A reader that finds another one in the pieces has files of two builds. It takes none
  of it, and keeps what it had: the number of a piece is of another break, and the place alone may be on a piece that is not
  the right one.
- **What a placed part breaks into is in what places it**, by `piece` and `made_from`. So when the caster breaks in
  another way, the `content` of the trolley changes too, for its fixings alone. It is one of the two exceptions to
  [what `content` says](engine.md#indexjson), with [what rests](pieces.md#what-rests-on-another-part) on another part.
- **Without a fixing, the build is the same to the byte** as before there were any. The FBX and the file of pieces are
  always those of the same script without `:holds`.

### What is left out

| `reason` | |
|---|---|
| `too_far` | The point is [too far](#how-far-a-part-may-be) from one of its parts, or from both, or one of them has no triangle, as a mesh of a file that is made of lines |
| `hidden` | A variant hides one of its parts, or the point itself, whose `id` is then no node of the output |
| `moved_by_hand` | The same distance, when the script alone has it hold: a hand moved a part of it, or its point |
| `taken_away` | A hand took one of its two parts away, and the other is there |

- **It never holds, whether its part is broken or not**: it would look like a good one in the game, and nobody would know.
- The build is made without it. `what` is the sentence that the command says too, to be read and not taken apart.
- The point is still a node, when it is seen.

### Without the module

With `destruction = false`, the descriptions are those of the same script without `:holds`, to the byte, but for what holds
a rope: it is in [`ties`](ropes.md#what-a-rope-is-tied-to) whatever the module says. **`index.json` says what was left out on
purpose**: `left_out` has `fixings`, the outputs whose script says one that is not on a rope, beside `destruction`, those
that [have something to break](engine.md#indexjson).

```json
"left_out": { "destruction": [], "fixings": ["trolley"] }
```

So a reader that had fixings and finds none looks there **before it takes anything away**: an output that is named has
them still in its script, and the project chose to leave them out; one that is not named does not say them any more, but
for those that are in its `ties`.

### What a game does with it

Until a part is hit, the fixing joins two bodies. Once the leaf is broken, the pieces that still hold together are bodies,
and the hinge is of the one that has its `piece`. **When a corner of the leaf comes off with the low hinge, the top one
still holds the rest**: each end has its own piece, and the game follows [the contacts](pieces.md#contacts) from there.

| What a game asks | Where it is |
|---|---|
| Which bodies does it join? | `path`, then `piece` |
| Where, and around which axis? | `position`, `rotation`, on each side |
| Is it a hinge or a bolt? | `role`, on the node of `id` |
| Is a body still held to the ground? | It has an anchor: it is held while one of its pieces has the `piece` of one |
| Does the wall still stand? | Its own count, from the fixings, [the contacts](pieces.md#contacts) and [what rests](pieces.md#what-rests-on-another-part) on what |
| What does it bear? | Its own numbers, by `role` and by the `matter` of the parts |

A rope is not a fixing: its ends are at two places, with a length between them. Each of them is one, and a list beside
`fixings` says where on the rope it is: [`ties`](ropes.md#what-a-rope-is-tied-to).

## How far a part may be

**A point is on a part when it is in its shape, or 0.01 m from its surface at most.** It is measured to the triangles,
never to a centre or a corner, in metres, once the part has its size. It is a tolerance to place a point, one for
all, and not how wide a weld is.

- A hinge is in the play between a leaf and its frame, some millimetres from both: 0 would refuse the plain case.
- It is [the least size of the pieces](scripts.md#what-a-part-is-made-of): it never reaches farther than one is large.
- **It never crosses an opening of more than 0.02 m**: in the middle of one, a point is too far from both sides. A window,
  a hatch, a hole for a pipe are larger. A narrower slot is play, and the nearest side has it.
- It is the same for a whole part and for a broken one: another size of the pieces never undoes a fixing.
- It is counted to the micrometre, which is what the numbers of a mesh are worth.
- An open shape has no inside, and only its surface counts. A part of several shapes is as near as the nearest. Triangles
  are of one shape when they share a side: a closed one keeps its inside, whatever touches it at a corner. An open skin
  that shares a whole side with it opens it, and a closed room that looks inward undoes a shape that is in it.

### Which piece carries it

Each end is found alone, among the pieces of its part, once it is known to be on that part.

1. **The piece whose shape holds the point, first, whatever else is near**, even another piece at 0.005 mm. A point on the
   surface of a piece, to the micrometre, is not in it.
2. Else **the nearest one**, by the distance to its surface. **Never by the nearest centre**: that of a long piece is far
   from its end, and its small neighbour would be taken.
3. **Among pieces of the same rank, that all hold it or that are as near to 0.01 mm, the lowest number.** Two points of a
   shape nearer than that [are made one](broken.md#how-a-shape-is-broken), so nothing tells which side of a crack such a
   point is on.

**It is ambiguous when another piece is less than 1 mm farther than the one that is taken**, and it is said. The answer is
the same at each build, but a hair decides it: the author moves the point, or changes the `seed` when one shape is broken there. It holds all the same,
and the description says nothing of it, as a game could do nothing about it. A cell holds a ball of a fifth of its square,
about 2 mm for pieces of 0.01 m: a higher number than 1 mm would warn everywhere in small ones.

## What is checked

**When the script runs**, an error, on the line of `:holds`, or of `ka.part` for two of one name. Nothing is made:

| | |
|---|---|
| A part that is not there | `the fixing "hinge_top" holds "laef", and the part "gate" has no part "laef": "leaf"?` |
| Several of that name | `the fixing "hinge_top" holds "leaf", and the part "gate" has 2 parts "leaf": the path tells which, as "left/leaf" or "right/leaf"` |
| A part and itself | `the fixing "hinge_top" holds "leaf" and itself: a fixing is between two parts` |
| A group, a point or a volume | `the fixing "hinge_top" holds "left", which draws nothing itself: name a part that it holds` |
| A group, or a placed model, with parts that draw | `the fixing "p" holds "caster_left", which draws nothing itself: name the part that it holds: "caster_left/wheel"`. With several, three of them by their paths, then how many more: `name a part that it holds: "caster_left/a", "caster_left/b", "caster_left/c" or 2 more` |
| One name, in a part that draws nothing | `the fixing "hinge_top" holds "leaf" to the part that it is in, "gate", which draws nothing itself: name two parts` |
| No point | `:holds is for a point, and "leaf" is a part: put a point in it, or beside it` |
| A part that its file makes flat | `the fixing "hinge_top" holds "leaf", which is flattened by what holds it: it has no place there` |
| A model that is a point | `the fixing "hinge_top" is a whole model, and in no part: hold it in a part` |
| Two of one name in one part | `in the part "gate", two parts are named "hinge", and one is a fixing: give each its own name with :named` |

They say `the anchor` for an anchor. The last one is a warning for any other two, `same_name`. Here `hinge#2` would be
another one once one is added before.

**In `ka validate`**, with each setting and variant that it tries, in a project that turns `destruction` on. Nothing is
broken for it:

| | | |
|---|---|---|
| Too far from one part | Error, `holds_nothing` | `the fixing "hinge_top" is 0.034 m from the part "leaf": 0.01 m at most. Move the point, or name the part that it is on` |
| From both | Error, `holds_nothing` | `the fixing "hinge_top" is on neither of its parts: 0.034 m from "post" and 0.41 m from "leaf", 0.01 m at most` |
| A part of a file that has none | Error, `holds_nothing` | `the fixing "hinge_top" holds the part "leaf", which has no triangle` |
| A hand took a part away | Warning, `fixing_left_out` | `the fixing "strap" is left out: a hand took "crate_7" away` |
| A hand moved a part too far | Warning, `fixing_left_out` | `the fixing "strap" is left out, as a hand moved "crate_7": it is 1 m from the part "crate_7", 0.01 m at most. Move it in the script, or put it back: ka place yard.kasset yard/crate_7 --as-script`. When that piece touches nothing where it is, [`ka validate`](cli.md#validate) and the window end it with where it hangs: `. It touches nothing there: 800 mm over "yard/slab"` |
| [Too much to look at](hostile-files.md#what-bounds-a-reading) | Warning, `not_read` | `its 5,000 fixings are not looked at, as that takes too long, and a build that has them is refused: hold parts of fewer triangles, or say fewer fixings on them. The heaviest is "wall", of 1,000,000 triangles` |
| The same, for all the models together | Warning, `not_read` | `the fixings are not looked at, as those of all that is placed take too long together, and a build may be refused: check the models one by one, or run ka export --all --plan in their project` |

The first three are errors, as a script that [is not what it says](assemblies.md#what-a-script-says-it-is): the author wrote that it
holds. They do not stop a build, which [leaves the fixing out](#what-is-left-out) and says it. Without a line for the
module, `ka validate` says `module_not_said`, and a build stops, as for [pieces](kassets-toml.md#modules). With `false`,
`ka validate` says nothing. **What holds [a rope](ropes.md#what-is-checked) asks for no line**, and one that is too far is said
whatever the module says.

**In a build and its plan**, among [what is lost](engine.md#what-is-lost), and in `ka inspect --pieces` as warnings:

| | |
|---|---|
| Too far | The sentences above, `holds_nothing` |
| Between two pieces | `between_pieces`: `the fixing "hinge_top" is between the pieces 4 and 9 of the part "leaf", and goes with 4: move the point, or give the matter another seed`. Where two shapes of a part go into each other, no seed helps: move the point into one of them |
| A part is hidden | `fixing_left_out`: `the fixing "hinge_top" is left out: the part "leaf" is hidden` |
| The point is hidden | `fixing_left_out`: `the fixing "hinge_top" is left out: its point is hidden` |
| A hand took a part away, or moved it too far | `fixing_left_out`: `the fixing "strap" is left out: a hand took "crate_7" away`, or that it moved it, without the command |
| `destruction = false`, for a build | `2 fixings, "hinge_top" first, are left out, as kassets.toml says destruction = false` |

**Fixings that take too long to look at stop a build and its plan**: `its 5,000 fixings take too long to look at`, with what
mends it as above. One that was not looked at is never said to be too far. The limit is that of each model for its own
fixings, in a build as in the commands: what one of them refuses, the other does, but for the limit of all the models
together, which only the commands have. A model that is placed is named, `the 40 fixings of "yard/gate" are not looked at`,
and ten occurrences of it are looked at once. **What is known of the others is still said**: a hinge of the yard that is too
far is an error beside it. Nothing is said of any for the limit of all together, or when
[their names](hostile-files.md#what-bounds-a-reading) take too much.

`ka inspect` lists those of such a model as `not looked at`, says it as `ka validate` does, and goes on with the rest.
With `--pieces`, when it is the pieces that take too long, it has the fixings without their pieces, and says so: that
limit is one for the whole model there, and one for each output in a build, which may be refused or not. **`ka validate`
never looks for the pieces**, and says nothing of it.

An end on a part that [cannot be broken](pieces.md#what-is-not-broken) has its place and no `piece`: nothing more is said.

## What is shown

- `ka inspect` has a table when there is a fixing: its path, its `role`, and its parts, each with how far it is.
  `--pieces` adds the pieces. In `--json` it is [`fixings`](cli.md#inspect-1).
- `ka export --engine`, and its plan, say each one that is left out.
- The window [lists them](window.md#what-holds-two-parts-together), marks them on the picture, and lights what they hold.

## For whoever makes Kassets

To use what this page says, none of this is needed.

### Why so, and what was put aside

- **A point already says the most of it**: a name, an `id`, a label, a `role`, a place, a turn, what a mirror does, a
  mark in the window. What it lacks is what it holds. `role` is the free word that tells a hinge from a weld.
- **`ka.fixing(name, one, other, …)`**, a thing of its own: it would need all that a point has, said twice, and a place in
  each list, each file and each view.
- **An option of `ka.point`**, `holds = { … }`: a point read with `:point` could not have it, and between occurrences the
  place comes from such a one.
- **Parts given as values**, `:holds(post, leaf)`: a part is a value, and a copy that is moved is another one. Nothing
  tells which of ten copies is meant. A name does.
- **Two points, one on each side**: they would have to meet, and somebody would have to say when they do not.
- **To find the fixings from what touches**: a leaf in its frame touches it all along, or nowhere.
- **A name for the ground**, `:holds("wall", "outside")`: a part may have that name, and a reader of the script would look
  for it.
