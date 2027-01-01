# What only pulls

**The first step of [the order](#the-order) works, [#651](https://github.com/Krinest/kassets/issues/651)**: `ka.rope`, the
line in the build, `ties`, the checks, `ka inspect` and [the window](window.md#what-only-pulls). In Unity, [a game reads
them, and a sample hangs a rope](unity.md#the-ropes). What a movement does to a rope and the links of a chain are later
steps, and say so where they are.

Made as a bar, the stay of a mast is still stiff once the mast has fallen, and holds up what lies on it. **A rope is a shape
that says that it only pulls**: a cable, a stay, a mooring line, a hose, a chain. It is one function more, `ka.rope`, in
place of [`ka.swept`](scripts.md#the-functions). Its ends need no new word: they are
[fixings](fixings.md), `:holds` and `:anchors`, as those of a door. A build has the line,
for a game to bend.

Out of it: how it swings, what it bears, when it gives way. That is the game's. So is a rope that lies on the ground or on a
beam at rest: Kassets hangs it between its points, and knows nothing of what is under it.

## In a script

```lua
-- mast.kasset: a mast, and a stay that goes down to the ground.
local grey = ka.material("grey", { tint = "#8d9096", roughness = 0.4, metallic = 1 })
local timber = ka.matter("timber", { pieces = 0.3 })
local wire = ka.matter("wire")

return ka.model({
	version = 1,
	make = function()
		local pole = ka.turned({ { 0, 0 }, { 0.06, 0 }, { 0.06, 6 }, { 0, 6 } })
		local top = ka.point("stay_top", { role = "shackle" }):move(0.06, 5.8, 0)
		local foot = ka.point("stay_foot", { role = "stake" }):move(3, 0, 0)
		local stay = ka.rope({ top:xyz(), foot:xyz() }, { width = 0.012 }):paint(grey)
		return ka.part("mast", {
			ka.part("pole", { pole:paint(grey) }, { matter = timber }),
			ka.part("stay", { stay }, { matter = wire }),
			top:holds("pole", "stay"),
			foot:anchors("stay"), -- Its other end is outside: the ground is of the engine.
		})
	end,
})
```

- **`ka.rope(points, { width, length })`** gives a shape, a round tube along a line that hangs through these points, two at
  least. It is painted, moved, turned and mirrored as any. `width` is across it, in metres.
- **`length` is that of the rope at rest**, in metres. Without it, the rope is taut: straight from each point to the next.
- **The part that holds the shape is the rope**: its name, its `id`, its label and its matter are those of the rope. It
  draws nothing else, and may hold points.
- **An end is where a fixing is.** `top:holds("pole", "stay")` is on the pole and on the rope, at one place. The place is
  written once: the rope reads it with `:xyz()`.
- **A ring that slides is a fixing too**, in the middle of a rope: its `role` says that it slides, and its `along` is that of
  the rope at rest. Where it goes once the rope moves is the game's.
- **An end that nothing holds hangs free**: no word says it. A rope that hangs from a hook is
  `ka.rope({ { 0, 3, 0 }, { 0, 1, 0 } }, { width = 0.02 })`, with one fixing, at its top.

### Several places along it

A lamp hangs in the middle of a cord, between two posts:

```lua
local left = ka.point("cord_left"):move(-3, 4, 0)
local middle = ka.point("cord_middle"):move(0, 3.6, 0)
local right = ka.point("cord_right"):move(3, 4, 0)
local cord = ka.rope({ left:xyz(), middle:xyz(), right:xyz() }, { width = 0.012, length = 6.1 })
return ka.part("street_lamp", {
	post:move(-3.05, 0, 0):named("post_left"), -- A part that was made before, 0.1 m thick.
	post:move(3.05, 0, 0):named("post_right"),
	ka.part("cord", { cord:paint(black) }),
	lamp:make():onto("ring", middle):named("lamp"),
	left:holds("post_left", "cord"),
	middle:holds("lamp", "cord"),
	right:holds("post_right", "cord"),
})
```

- **The rope goes through each point, and hangs between two.** A cable over three posts is written in the same way.
- **One `length` is that of the whole**, shared by the distances between the points. A list gives one for each stretch:
  `length = { 3.03, 3.07 }`.
- Whether it is tied there or runs through a ring is for the project to say, by the `role` of the point.

### Between the pieces of an assembly

The rope is of the assembly that ties it, as a fixing is. Here from a boat to a post, two models that know nothing of it:

```lua
local bow, ring = boat:point("bow"), post:point("ring")
local line = ka.rope({ bow:xyz(), ring:xyz() }, { width = 0.03, length = 7 })
-- In the list of the part that holds both:
ka.part("line", { line:paint(hemp) }),
bow:named("line_bow"):holds("boat", "line"),
ring:named("line_ring"):holds("post", "line"),
```

When the quay is of the engine, the second is `:anchors("line")`. An assembly may also hold the free end of a rope that is
in a model, as `"crane/cable"`.

## Its shape at rest

**Kassets draws it, from the points and the length.** A line that hangs by its own weight is a catenary. That of a given
length is found step by step: nobody should write it in each script.

| The length, against the distance between two points | |
|---|---|
| None, or the same to 0.01 mm | Taut: a straight line, whose length is the distance |
| More | It hangs. A cable of 10 m between two points of one height, 9.8 m apart, comes down by 0.86 m (by hand) |
| Less | [An error](#what-is-checked): it only pulls, so it is never shorter than its way |

- **The length that is said wins, always**, and what is drawn follows. Nothing is counted back from the drawing.
- **When a setting moves an end, the line is found again.** A `length` that is a number stays: the rope goes tighter, then
  is an error once it is too short, which `ka validate` finds as it tries the settings. To follow, it is counted by the
  script.
- **It hangs along -Y, in the space where `ka.rope` is called.** A part that is turned afterwards turns the line with it. A
  rope that must hang in a leaning thing is made where that thing already leans, from points read with `:point`.
- The weight that it carries is not known: the lamp above pulls its cord down because the script says where it hangs.
- **The line is in even steps between two points**: as many as bring each to 0.25 mm from the true curve where it bends the
  most, 1 mm in light, as [any round shape](scripts.md#the-functions), from 16 to 256: a taut one bends too, once it is slack.
- **The tube is that of the line**: a ring on each point, turned as little as can be from the one before, so nobody says a
  side. It has at least 8 sides, by fours, as `ka.turned`. Its two ends are flat.
- **At a point of the script, a turn is cut as the corner of a picture frame**, as [`ka.swept`](scripts.md#the-functions)
  does, up to 150 degrees: the tube keeps its width on both sides. The rings that are near lean with the cut.
- **A rope that goes up over a hook and down is written with two points on the hook**, as far apart as the rope is wide.
- `:warp`, `:cut` and `:divided` are refused on it: they change the skin, and not the line.

## What a game bends

| | What it needs in the build | In Unity, by its documentation | |
|---|---|---|---|
| **Bones** | A node for each, a weight for each corner, a skin in the FBX: Kassets writes none of them | [`SkinnedMeshRenderer`](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityengine/mesh/bindposes): an object for each bone, 61 for the cable of 10 m below. It can also be set by a script | The number of bones is frozen when the model is made. A rope that is cut needs two skeletons |
| **A line with a width** | Some kilobytes in the description | A tube that a script [makes and changes at each image](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityengine/mesh). Or a [`LineRenderer`](https://docs.unity.com/en-us/engine/6000.0/manual/visual-effects/lines-trails-billboards/rendering-lines/class-line-renderer/line-renderer-properties), a strip that faces the camera and may have normals for the light: enough from afar | The game chooses how many points it moves, and how fine it draws |
| **A mesh cut in links** | A node and a mesh for each | An object for each, that the game places | Stiff bits, with gaps where it bends. Right for a chain alone |

**Recommended: the line.** It is the least to write and to read, and serves a tube, a strip and a simulation alike, in any
engine. A game that wants bones makes them from it: each ring of the mesh is on a point of the line.

**The mesh at rest stays in the model**, as that of any part. So an engine that knows nothing of ropes shows it as today,
right at rest. A game that knows hides it when the rope first moves, and draws its own with the same material. In Unity, a
script reads an imported mesh only when [its import says so][read]: one reason more to draw from the line.

[read]: https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/asset-types/models/importing/fbximporter-model

### A chain

| | |
|---|---|
| **A picture on the tube** | Nothing to make: a material with a picture of links. Right for a thin one, or from some metres. From near, it is a tube |
| **Links, one mesh many times** | Right from near. For 10 m with a link each 0.04 m: 250 nodes, and 36,000 triangles drawn if a link has 144. One mesh in the file. A game can draw them [together](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityengine/graphics/rendermeshinstanced), 511 at once by default |

Recommended: the picture first. The links come [in an issue of their own](#the-order): a chain is the same rope, with the
same line, and its entry in the build would then name the nodes of its links, in their order.

### What breaks of it

A rope is never broken into pieces before the game runs: **it is cut where the game chooses**. It has the line for that:

1. The place is a number of metres from the start, between two points. The line is now two, that end there. Their lengths at
   rest are that number, and what is left of the whole.
2. Each [tie](#what-a-rope-is-tied-to) says at how many metres it is: it goes with one side or the other.
3. The two tubes are drawn from the two lines. The ends that are new are closed with a disc, in the same material.

**The metres are always those of the rope as it was made**, from its start, whatever was cut since. A game keeps, for each
bit, the metres where it starts and where it ends. A rope of 10 m that is cut at 3 m, then at 7 m, is three bits: from 0
to 3, from 3 to 7 and from 7 to 10, so 3, 4 and 3 m. A lamp tied at 5 m is on the middle one, as 5 is between 3 and 7. A cut
right on a tie, at 5 m, is the game's to decide: Kassets says no side.

When the pole breaks instead, the rope is whole, and its end goes with the `piece` that the fixing names. **A game notes the
`id` of the rope and the metres, never the row of a point**: another detail has other points. A rope whose `length` was
changed since is cut at the same metres, or no more when it is now shorter than that.

A matter still says what a rope is made of. When it asks for `pieces`, none are made of the rope, which is among
[`not_broken`](engine.md#outputsnamejson) for a game that knows no rope, and no sentence is said.

## In the build

One field more in [the description](engine.md#outputsnamejson) of an output, after `fixings`. For the mast, 3 points of 17:

```json
"ropes": [
  { "id": "stay", "width": 0.012, "line": [
    [0.06, 5.8, 0, 0], [0.24375, 5.4375, 0, 0.4064115], …, [3, 0, 0, 6.502584] ] }
]
```

| Field | |
|---|---|
| `ropes` | In the order of the nodes. Only there when there is one |
| `ropes[].id` | That of the node of its part, which has its name, its label, its `matter`, its place, and its mesh at rest |
| `ropes[].width` | Across it, in metres |
| `ropes[].line` | Its points, from the start to the end in the order of the script: `x`, `y`, `z` in the space of that node, as those of its mesh, then **how many metres of rope there are before it**. The first has 0, and **the last has the length at rest** |

The metres are those of the true curve: in straight lines, the cable of 10 m is 0.05 mm shorter (by hand).

### What a rope is tied to

**What holds a rope is always there, whatever [`destruction`](kassets-toml.md#modules) says**: a cord sways in a game that
breaks nothing. One field more, `ties`, after `ropes`, in the output that declares the fixing with `:holds` or `:anchors`:
one line for each end of a fixing that is on a rope.

```json
"ties": [
  { "id": "stay_top", "rope": { "path": ["stay"], "along": 0, "position": [0.06, 5.8, 0] },
    "other": { "path": ["pole"], "position": [0.06, 5.8, 0], "rotation": [0, 0, 0, 1] } },
  { "id": "stay_foot", "rope": { "path": ["stay"], "along": 6.502584, "position": [3, 0, 0] }, "to": "outside" }
]
```

| Field | |
|---|---|
| `ties` | In the order of the points, then of their ends. Only there when a fixing that holds is on a rope |
| `ties[].id` | That of the point, as in [`fixings`](fixings.md#in-the-build) |
| `ties[].rope` | The rope: `path`, as that of the end of a fixing, and `along`, at how many metres of its line the point is, and `position`, the point of the line there, in the space of the node of the rope |
| `ties[].other` | What is at the other end: its `path`, `position` and `rotation`, as in `fixings`. Another rope has a line of its own |
| `ties[].to` | `"outside"`, for an anchor, in the place of `other` |

- **No `piece`, no `made_from`, no strength**: what breaks is in `fixings`, which stays as it is, only with the module, with
  the same `id`. A game that has both joins them by the `id`, and never makes two constraints of one.
- **`along` is the nearest place on the line at rest.** Between two ties, the rope has the difference of their `along` as
  its length at rest. A ring that slides has that first `along` only.
- **What holds a thick rope may be on its skin**, half its width from the line: a game keeps the way from
  `rope.position` to `other.position`, each brought to the world from its own node, or the rope jumps by as much when it is
  first hung. For a cord it is nothing.
- **A place that is as near to two bits of the line is said**, when the line comes back on itself or crosses itself: the
  build and `ka inspect` give a warning, `the fixing "lamp_ring" is as near to the rope "cord" at 2.5 m and at 7.5 m, and
  takes 2.5 m: move the point to one of them`, and the tie has the first. Two bits that follow each other around one
  point of the line are one place, and nothing is said. So are the two ends of a closed rope, tied where it closes.
- **So the ends are not in `ropes`**: one may be held by the model, and the other by what places it, in another output.
  The tie is in the output that says it, and `along` is read on the line of the output that is placed.
- **A fixing that is left out is no tie**: its end is free, and it is said as any fixing that is left out, with the module
  or without it.

### Who does not know of it

- **No version changes**: a reader passes over a field that it does not know. The adapter for Unity places a part and its
  mesh, as today, and gives the rest to [a game that asks for it](unity.md#the-ropes).
- **A reader that does not know ropes shows the rope at rest**, as a part. It is not to make of it a bar that holds in
  compression: a game that reads `fixings` and not `ropes` sees a stiff part held at both ends, and the stay would hold up
  the mast it should only pull.
- **`ropes` and `ties` do not wait for the module `destruction`**: a cord sways in a game that breaks nothing. The fixings
  do. With `false`, a game has the line, its ties, and not what is needed to break them.
- **So a rope and what holds it ask for no line of the module**, and what a build says that it leaves out counts them not:
  neither its sentence, nor `left_out` of [the index](engine.md#indexjson).
- **Without `ka.rope`, the build is that of before, to the byte.** A GLB or an FBX of one model has the tube, as a shape.

## What changes it

| What happens | The rope |
|---|---|
| A setting moves an end | Another [configuration](assemblies.md#the-configuration), with [its own line](#its-shape-at-rest) |
| A variant hides what holds it | The rope stays, and that fixing is left out and said, as any: the end is free. When the rope is hidden, or each of its materials, it is not in `ropes` and its fixings go |
| A hand [moves a piece](assemblies.md#places-given-by-hand) that holds it | The line stays as the script made it. The fixing is then too far from the piece, and it is said, [as a warning](fixings.md#what-is-checked): the end is free. Moved in the script, whose rope reads its points with `:xyz()`, the rope follows. So it is, in other words, when the piece is taken away, or the rope itself: that is said whatever the module says |
| A mirror | The line is in the mirror, as the mesh, and starts at the same end. **A model that holds a rope is always two outputs, plain and `~mirrored`**, as one that has movements: a mirror may exchange the ends of a line whose shape is the same |
| A size | A part of a script has none, and [a file that is corrected](kassets-toml.md#scale) holds no rope. A game that gives one to the node gives it to the width and the metres too |
| [A movement](movements.md) | **Refused in this version**, in a sentence of its own: only the line at rest is written, and nothing says how it goes along a movement. A door that pulls a hose waits for [the second step](#the-order). A tie that comes or goes along it is refused too: `ties` says those at rest |

## What is checked

**When the script runs**, an error, on the line of `ka.rope`, or of what is done with it:

| | |
|---|---|
| Too short | `ka.rope: it is 9.5 m long, and its points are 9.8 m apart: a rope only pulls, and is never shorter than its way` |
| Too short in a stretch | `ka.rope: it is 2.9 m long from point 1 to point 2, which are 3.03 m apart: a rope only pulls, and is never shorter than its way` |
| Lengths that are not as many | `ka.rope: it has 3 points and 3 lengths: give one for the whole, or 2, one from each point to the next` |
| A fold tighter than its width: the least radius of the curve is under half of it | `ka.rope: from point 1 to point 2 it hangs in a fold narrower than itself: put them farther apart across, or say two points at the bottom, as far apart as it is wide` |
| A turn of more than 150 degrees at a point | `ka.rope: the line turns back at point 2: say two points there, as far apart as it is wide` |
| Two points at one place | `ka.rope: points 1 and 2 are 0.0004 m apart: a rope goes from one place to another, 1 mm at least` |
| Bent, cut or divided | `:warp is not for a rope, whose shape is that of its line: give its points and its length to ka.rope` |
| Something beside it in its part | `the part "stay" holds a rope and another shape: give each its own part` |

**An end on nothing** is what the fixings check already: a part that is not there is an error of the script, and one that is
too far has their sentence, `the fixing "stay_top" is 0.034 m from the part "pole": 0.01 m at most`. The distance to the
rope is to its tube at rest. **It is said whatever `destruction` says**, by `ka validate` and by `ka inspect`: without that
fixing, the rope falls in any game.

**An end that nothing holds is said, and is no warning**, as `free` in `ka inspect`. It is right for a rope that hangs, and
for a model whose cable is tied by what places it. An end is held by what is 0.01 m from it at most, along the line, at
either of [two places as near](#what-a-rope-is-tied-to): a closed rope tied where it closes is held at both ends.

**When a movement is noted**, it is refused when it changes a rope:
`the movement open pulls the rope hose at open = 22.5: a movement that changes a rope is not noted yet. Hold the rope to parts that it does not move`.

**`ka inspect` has a table** when there is a rope: its path, its width, its length, how far it hangs, and what holds it at
how many metres. In `--json`, it is `ropes`, with the `line` as in the build. No end is said to be free when a fixing on
the rope [is not looked at](hostile-files.md#what-bounds-a-reading). [The window](window.md#what-only-pulls) says the same
in the panel of the rope.

## What it costs

A cable of 10 m, 0.02 m wide, between two points 9.8 m apart, by hand, from how the shapes and the FBX are written:

| | Steps | Sides | Triangles | In the FBX | `line` |
|---|---|---|---|---|---|
| Fine | 60 | 16 | 1,952 | 144 KB | 1.7 KB |
| Light | 30 | 8 | 496 | 38 KB | 0.8 KB |
| Taut, fine | 16 | 16 | 544 | 41 KB | 0.4 KB |

A stay that hangs a little, from 10 m up to 1 m across and 10.06 m long, has 64 steps, fine: its bottom is past its end, and
where it bends the most on its way its radius is 12.7 m.

## The order

1. **`ka.rope`, `ropes` and `ties`**, with the errors and `ka inspect`, after the fixings. It is worth a version alone:
   stays and cords are no longer bars. A movement that changes a rope is refused, in a sentence of its own.
2. **A movement lets a rope through**, for hoses: its shape and its line may change along it, and neither is noted. The
   clip moves the door, the hose is at rest, in the window too, and the game bends it from its ties. One too short for the
   whole way is an error at that value.
3. **The links of a chain**, once a game asks for them.

## What was decided

1. **One round section.** Nobody asked for a flat strap yet.
2. **A stay that is stretched is said with the length of its way.** The pull is a number of the game, by `role` or by
   `matter`.
3. **A rope does not wait for `destruction`**, and neither does what it is tied to: [`ties`](#what-a-rope-is-tied-to).
4. **16 steps for a taut rope**, which may go slack. A game may put more between them.
5. **The links of a chain come later**, and **the `length` that is said wins**.

## For whoever makes Kassets

To use what this page says, none of this is needed.

### Why so, and what was put aside

- **`:holds` cannot say the rope itself**: it is one place, and a rope has two or more with a length between them. It says
  each end whole: which part, where, under which name, on which piece.
- **An option of `ka.part`**, `{ rope = … }`, on what `ka.swept` draws: the line would be written twice, once to be drawn
  and once to be said, and the two could differ. A shape that knows its own line cannot.
- **A function that only gives the points of a line that hangs**, for `ka.swept`: nothing would tell a rope from a bar.
- **A slack**, `slack = 0.02`, beside `length`: two ways to say one thing. A script writes `length = 1.02 * far`.

### Where the code goes

| | |
|---|---|
| `kassets-core`: a new `solids/rope.rs` | The catenary, the steps, the rings that turn the least. `solids/mod.rs`: `Made` keeps the line and the width, and `Place` moves them |
| `kassets-script`: `api.rs`, `library.rs` | `ka.rope`, `length` being a `Kind::Numbers`; the refusals of `:warp`, `:cut`, `:divided`, and that of `ka.part` |
| `assemble.rs`, then `made_of.rs` | The line of each part, in the mirror when its shapes are. `not_broken` has a reason more, that is not said |
| `motions.rs` | `differs` refuses a change of a rope in a sentence of its own |
| `engine/mod.rs`, `engine/text.rs`, `engine/cut.rs` | The fields, after `fixings`; `is_symmetric` is false with a rope; `number_of` counts the line. `engine/tied.rs` finds `ties` and `along`, with the module or without |

### The tests

| | What it says |
|---|---|
| `a_taut_rope_goes_straight_from_point_to_point` | Without `length`: 17 points, the last at the distance |
| `a_slack_rope_hangs_for_the_length_that_is_said` | The metres of the last point are the length, each point is on the catenary, two ends of other heights too |
| `a_rope_goes_through_each_of_its_points` | The cord and its lamp; one length, then a list |
| `a_rope_shorter_than_its_way_is_refused` | Each sentence of [the checks](#what-is-checked), with its line |
| `the_mesh_of_a_rope_has_a_ring_on_each_point_of_its_line` | Closed, and every corner is at half the width from its point, but the middles of the ends |
| `a_setting_that_moves_an_end_makes_the_line_again` | The same length, another line, then the error past the length |
| `a_build_holds_the_ropes` | The fields above, whole; the FBX has the tube. Without a rope, the fields of before |
| `a_rope_that_turns_at_a_point_keeps_its_width` | Over a beam as wide as the rope: each corner is at half the width from the line, and the tube holds what a straight one does |
| `a_rope_goes_straight_down` | And up: as wide along both axes |
| `a_steep_rope_whose_bottom_is_past_its_end_has_the_steps_it_needs` | 64, by where it bends the most on its way |
| `a_rope_with_both_ends_at_one_place_has_two_places_there` | At 0, and at its length |
| `the_metres_of_a_rope_are_rounded_as_its_places` | To the micrometre |
| `a_fixing_on_a_rope_says_how_far_along_it_is` | At both ends, in the middle, for an anchor, on the skin of a thick rope, and for a rope inside an occurrence |
| `a_cord_alone_asks_for_no_module` | No line, or `false`: nothing is asked nor left out. What stands beside it is counted alone |
| `a_tie_that_is_too_far_is_said_whatever_the_module_says` | Once, by `ka validate` and by `ka inspect` |
| `ka_inspect_says_how_far_a_rope_hangs` | In its text and in `hangs`, the number of the window; not for a taut one |
| `an_end_that_is_held_near_it_is_not_free` | 5 mm from the end |
| `a_rope_whose_fixings_are_not_looked_at_is_not_said_to_be_free` | Those of its model alone, or all of them |
| `a_closed_rope_tied_where_it_closes_is_not_free` | At 0 and at its length, which are one place: no warning |
| `a_closed_rope_tied_where_it_closes_has_one_place` | In a build: nothing is said of the knot |
| `a_rope_hangs_under_the_straight_line_between_its_ends` | Level, steep, taut, straight down, and on its side |
| `a_steep_rope_hangs_across_its_line_and_not_under_it` | Stays with a little slack, one that goes under its lower end, and a taut one to the side of its ends |
| `the_panel_of_a_rope_says_its_length_and_what_holds_it` | In the order of the metres |
| `a_rope_is_said_in_the_units_of_inspect` | Its width, length, hang and ties, as `ka inspect` writes them |
| `a_tie_undone_by_a_hand_is_said_so_before_it_is_saved` | Its line and the title over the ties, then given back |
| `a_tie_undone_is_said_so_with_fixings_folded` | The same without the list of `Fixings` |
| `a_free_end_is_said_and_is_no_fault` | With a tie, with one that is too far, and without any |
| `an_end_is_not_said_to_be_free_before_it_is_known` | While the fixings are looked for |
| `an_end_is_not_said_to_be_free_of_the_model_before` | Free in it, tied in the one that is read again |
| `a_rope_that_is_shown_again_is_said_to_be_free` | Nothing holds it: hidden, then another part, then shown again |
| `a_tie_that_is_pressed_leads_to_its_part` | The camera, what is lit, and the rope that stays chosen |
| `the_tie_that_is_pressed_is_said_to_be_chosen` | Until Escape, and the others are not |
| `a_rope_is_said_where_the_module_is_off` | And where nothing is said of it: the others are counted alone |
| `a_place_on_two_bits_of_a_rope_is_said_in_the_window` | Under `Fixings`, then under `Rope` |
| `the_mark_of_a_fixing_on_a_rope_is_on_its_line` | One on the skin of a thick rope is where one on its line is |
| `with_points_the_dot_of_a_fixing_beside_its_rope_takes_a_click` | 15 cm over the line, it chooses the fixing, and not the rope |
| `the_mark_of_a_fixing_between_two_ropes_is_on_the_one_that_is_chosen` | Two thick ropes that touch, each chosen in turn |
| `the_ties_of_a_rope_are_there_without_the_module` | `destruction = false`: `ropes` and `ties` are there, `fixings` is not; with it, `fixings` is as it was |
| `a_place_on_two_bits_of_a_rope_is_said` | A line that comes back on itself: the warning, and the first place. A corner of the line is one place |
| `a_rope_that_is_cut_twice_keeps_its_metres` | 10 m, cut at 3 then at 7, by the numbers of a build: 3, 4 and 3, and the tie at 5 m on the middle one |
| `a_rope_is_never_broken_into_pieces` | In a part whose matter has `pieces`: `not_broken`, and no sentence |
| `a_rope_in_a_mirror_has_its_line_in_the_mirror` | Two outputs, though the shape is its own mirror, and the same start |
| `a_rope_in_a_mirror_has_its_ties_in_the_mirror` | The same metres, and the places in the mirror |
| `a_wall_beside_a_rope_is_seen_in_a_mirror_as_it_is_built` | What shows the pieces without a build has those of the build |
| `a_part_that_a_variant_hides_leaves_the_rope_free` | The rope is there, without that tie |
| `a_rope_whose_material_is_hidden_is_not_said` | Neither by a build nor by `ka inspect`, and so not free |
| `a_movement_that_changes_a_rope_is_refused` | Its sentence; a rope that a movement does not change is let through |
| `a_part_that_comes_before_a_rope_does_not_pull_it` | It is said to come, and the rope is not blamed |
