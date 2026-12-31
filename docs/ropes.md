# What only pulls

**A proposal, for [#651](https://github.com/Krinest/kassets/issues/651): nothing of this page works yet.** It is to be
compared with what a game needs, and accepted, before the code. [What is still open](#open-questions) is at the end.

Made as a bar, the stay of a mast is still stiff once the mast has fallen, and holds up what lies on it. **A rope is a shape
that says that it only pulls**: a cable, a stay, a mooring line, a hose, a chain. It is one function more, `ka.rope`, in
place of [`ka.swept`](scripts.md#the-functions). Its ends need no new word: they are
[fixings](https://github.com/Krinest/kassets/issues/646), `:holds` and `:anchors`, as those of a door. A build has the line,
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

### Why so, and what was put aside

- **`:holds` cannot say the rope itself**: it is one place, and a rope has two or more with a length between them. It says
  each end whole: which part, where, under which name, on which piece.
- **An option of `ka.part`**, `{ rope = … }`, on what `ka.swept` draws: the line would be written twice, once to be drawn
  and once to be said, and the two could differ. A shape that knows its own line cannot.
- **A function that only gives the points of a line that hangs**, for `ka.swept`: nothing would tell a rope from a bar.
- **A slack**, `slack = 0.02`, beside `length`: two ways to say one thing. A script writes `length = 1.02 * far`.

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
- **The line is in even steps between two points**: as many as bring each to 0.25 mm from the true curve, 1 mm in light, as
  [any round shape](scripts.md#the-functions), from 16 to 256: a taut one bends too, once it is slack.
- **The tube is that of the line**: a ring on each point, turned as little as can be from the one before, so nobody says a
  side. It has at least 8 sides, by fours, as `ka.turned`. Its two ends are flat.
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
2. Each [fixing on it](#what-a-fixing-says-of-it) says at how many metres it is: it goes with one side or the other.
3. The two tubes are drawn from the two lines. The ends that are new are closed with a disc, in the same material.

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

### What a fixing says of it

A fixing that is on a rope has one field more at that end, where a part that is broken has `piece`:

```json
{ "id": "stay_top", "between": [
  { "path": ["pole"], "position": [0.06, 5.8, 0], "rotation": [0, 0, 0, 1], "piece": 19, "made_from": "77e2…" },
  { "path": ["stay"], "position": [0.06, 5.8, 0], "rotation": [0, 0, 0, 1], "along": 0 } ] }
```

- **`along` is at how many metres of the line it is**: the nearest place, and the first of two that are as near. An anchor
  has it too. Between two fixings, the rope has the difference of their `along` as its length at rest.
- **So the ends are not in `ropes`**: one may be held by the model, and the other by what places it, in another output.
  `along` then comes from the output that is placed, and the `content` of what places it follows, as for `made_from`.

### Who does not know of it

- **No version changes**: a reader passes over a field that it does not know. The adapter for Unity places a part and its
  mesh, as today, until an issue of its own.
- **A game that knows fixings and not ropes sees a stiff part, held at both ends.** Only `along` tells it otherwise.
- **`ropes` does not wait for the module `destruction`**: a cord sways in a game that breaks nothing. The fixings do. A
  project that breaks nothing may still turn it on: without `pieces` in a matter, nothing is broken. With `false`, a game
  has the line and its two ends, and not what holds them.
- **Without `ka.rope`, the build is that of before, to the byte.** A GLB or an FBX of one model has the tube, as a shape.

## What changes it

| What happens | The rope |
|---|---|
| A setting moves an end | Another [configuration](assemblies.md#the-configuration), with [its own line](#its-shape-at-rest) |
| A variant hides what holds it | The rope stays, and that fixing is left out and said, as any: the end is free. When the rope is hidden, it is not in `ropes` and its fixings go |
| A mirror | The line is in the mirror, as the mesh, and starts at the same end. **A model that holds a rope is always two outputs, plain and `~mirrored`**, as one that has movements: a mirror may exchange the ends of a line whose shape is the same |
| A size | A part of a script has none, and [a file that is corrected](kassets-toml.md#scale) holds no rope. A game that gives one to the node gives it to the width and the metres too |
| [A movement](movements.md) | A door that pulls a hose changes its shape, which a movement refuses. **A rope is let through**: its shape and its line may change along it, and neither is noted. The clip moves the door, the hose is at rest, in the window too, and the game bends it from its fixings. A hand on the setting draws it right. One too short for the whole way is an error at that value, and the movement is refused |

## What is checked

**When the script runs**, an error, on the line of `ka.rope`, or of what is done with it:

| | |
|---|---|
| Too short | `ka.rope: it is 9.5 m long, and its points are 9.8 m apart: a rope only pulls, and is never shorter than its way` |
| Too short in a stretch | `ka.rope: it is 2.9 m long from point 1 to point 2, which are 3.03 m apart: a rope only pulls, and is never shorter than its way` |
| Lengths that are not as many | `ka.rope: it has 3 points and 3 lengths: give one for the whole, or 2, one from each point to the next` |
| A fold tighter than its width | `ka.rope: from point 1 to point 2 it hangs in a fold narrower than itself: put them farther apart across, or say a point at the bottom` |
| Bent, cut or divided | `:warp is not for a rope, whose shape is that of its line: give its points and its length to ka.rope` |
| Something beside it in its part | `the part "stay" holds a rope and another shape: give each its own part` |

**An end on nothing** is what the fixings check already: a part that is not there is an error of the script, and one that is
too far has their sentence, `the fixing "stay_top" is 0.034 m from the part "pole": 0.01 m at most`. The distance to the
rope is to its tube at rest.

**An end that nothing holds is said, and is no warning**, as `free` in `ka inspect`. It is right for a rope that hangs, and
for a model whose cable is tied by what places it.

**When a movement is noted**, once for each rope whose shape it changes:
`the movement "open" pulls the rope "hose", which stays at rest in it: a game bends it from its fixings`.

**`ka inspect` has a table** when there is a rope: its path, its width, its length, and what holds it at how many metres. In
`--json`, it is `ropes`, with the `line` as in the build. In the window, the section of the part says its length and width.

## What it costs

A cable of 10 m, 0.02 m wide, between two points 9.8 m apart, by hand, from how the shapes and the FBX are written:

| | Steps | Sides | Triangles | In the FBX | `line` |
|---|---|---|---|---|---|
| Fine | 60 | 16 | 1,952 | 144 KB | 1.7 KB |
| Light | 30 | 8 | 496 | 38 KB | 0.8 KB |
| Taut, fine | 16 | 16 | 544 | 41 KB | 0.4 KB |

## The order

1. **`ka.rope`, `ropes` and `along`**, with the errors and `ka inspect`, after the fixings. It is worth a version alone:
   stays and cords are no longer bars. A movement that bends a rope is still refused, in the words of today.
2. **A movement lets a rope through**, for hoses. **The window** says the length and the width.
3. **The links of a chain**, and what the adapter for Unity makes of a rope, once a game asks for them.

## Where the code goes

| | |
|---|---|
| `kassets-core`: a new `solids/rope.rs` | The catenary, the steps, the rings that turn the least. `solids/mod.rs`: `Made` keeps the line and the width, and `Place` moves them |
| `kassets-script`: `api.rs`, `library.rs` | `ka.rope`, `length` being a `Kind::Numbers`; the refusals of `:warp`, `:cut`, `:divided`, and that of `ka.part` |
| `assemble.rs`, then `made_of.rs` | The line of each part, in the mirror when its shapes are. `not_broken` has a reason more, that is not said |
| `motions.rs` | `differs` passes over the mesh of a rope |
| `engine/mod.rs`, `engine/text.rs`, `engine/cut.rs` | The field, after `fixings`; `is_symmetric` is false with a rope; `number_of` counts the line. `along` is found where the fixings find a `piece` |

## The tests

| | What it says |
|---|---|
| `a_taut_rope_goes_straight_from_point_to_point` | Without `length`: 17 points, the last at the distance |
| `a_slack_rope_hangs_for_the_length_that_is_said` | The metres of the last point are the length, each point is on the catenary, two ends of other heights too |
| `a_rope_goes_through_each_of_its_points` | The cord and its lamp; one length, then a list |
| `a_rope_shorter_than_its_way_is_refused` | Each sentence of [the checks](#what-is-checked), with its line |
| `the_mesh_of_a_rope_has_a_ring_on_each_point_of_its_line` | Closed, and every corner is at half the width from its point, but the middles of the ends |
| `a_setting_that_moves_an_end_makes_the_line_again` | The same length, another line, then the error past the length |
| `a_build_holds_the_ropes` | The fields above, whole; the FBX has the tube. Without a rope, no field, and the same bytes |
| `a_fixing_on_a_rope_says_how_far_along_it_is` | At both ends, in the middle, for an anchor, and for a rope inside an occurrence |
| `the_ropes_are_there_without_the_module` | `destruction = false`: `ropes` is there, `fixings` is not |
| `a_rope_is_never_broken_into_pieces` | In a part whose matter has `pieces`: `not_broken`, and no sentence |
| `a_rope_in_a_mirror_has_its_line_in_the_mirror` | Two outputs, though the shape is its own mirror, and the same start |
| `a_part_that_a_variant_hides_leaves_the_rope_free` | The rope is there, without that fixing |
| `a_movement_lets_a_rope_change_its_shape` | The clip moves the door alone, and it is said. Another shape is still refused |

## Open questions

1. **Is one round section enough?** Recommended: yes. Nobody asked for a flat strap yet.
2. **Is a stay that is stretched shorter at rest than its way?** By a little. Recommended: say that of the way. The pull is
   a number of the game, by `role` or by `matter`.
3. **Does a rope wait for `destruction`, as the fixings do?** Recommended: no, as [said above](#who-does-not-know-of-it). If
   games that break nothing need what holds a rope, the fixings should leave that module, in their own issue.
4. **Are 16 steps enough for a taut rope that goes slack?** Recommended: yes. A game may put more between them.
