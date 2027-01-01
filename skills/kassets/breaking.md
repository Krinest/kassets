# What a game breaks, holds and hangs

**The person turns it on**, with this in `kassets.toml`: ask before writing it. A rope alone does not need it.

```toml
[modules]
destruction = true
```

```lua
--!strict
-- hutch.kasset: a box that comes apart board by board, and its lid on two hinges.

local pine = ka.material("pine", { tint = "#b08a5c", roughness = 0.7 })
local timber = ka.matter("timber", { pieces = 3 }) -- Larger than each board: they come off whole.
local whole = ka.matter("timber") -- Without pieces: the lid never breaks.

return ka.model({
	version = 1,

	make = function()
		-- Each board goes 1 mm into the next ones: that is what holds them.
		local floor = ka.box(0.60, 0.02, 0.40):move(0, 0.01, 0):paint(pine)
		local side = ka.box(0.596, 0.30, 0.02):move(0, 0.169, 0.188):paint(pine)
		local short = ka.box(0.02, 0.30, 0.358):move(0.286, 0.169, 0):paint(pine)
		local lid = ka.part("lid", { ka.box(0.60, 0.02, 0.40):move(0, 0.01, 0.20):paint(pine) }, { matter = whole })
		local hinge = ka.point("hinge", { role = "hinge" }):holds("body", "lid")
		return ka.part("hutch", {
			ka.part("body", { floor, side, side:mirror("z"), short, short:mirror("x") }, { matter = timber }),
			lid:move(0, 0.321, -0.20),
			hinge:move(0.20, 0.32, -0.19):named("hinge_right"),
			hinge:move(-0.20, 0.32, -0.19):named("hinge_left"),
		})
	end,
})
```

## Which parts there are

- **What comes apart by its joints is one part, with a closed shape for each board or brick**, 1 mm into the next ones. More
  than 1 mm apart, they do not hold: slats side by side need a board across, in that part.
- **What moves, or lets go by its nails, is a part of its own**, held by a point: a lid, a handle, a gutter. The planks of a
  fence are a part each, with a point for each nail.
- **What a part holds has its matter**, but for a model that is placed. To keep a handle whole, give it one without `pieces`,
  as the lid here. A pane in a shelf is a part with `ka.matter("glass")`, or it breaks as timber.

## What it breaks into

| `ka.matter("timber", …)` | |
|---|---|
| `{ pieces = 0.25 }` | Lumps of 0.25 m, whatever its name |
| `{ pieces = 3 }`, larger than each shape | Its shapes, whole. A small one, as a bolt or a thin slat on a beam, stays on what it touches: make it a part. Two that go deep into each other are one piece |
| `{ pieces = 0.04, into = "splinters" }` | Splinters 0.04 m wide. For a pole or a leg, half of its width |
| Nothing | It stays whole. So does glass: the game breaks it where it is hit. It is in a build only with `destruction = true` in `kassets.toml` |

- **Splinters go along the longest side of each shape as it was made**: make it along X, Y or Z, then turn it.
- **A splinter is 8 times as long as it is wide**: a post breaks across only with a size under a twelfth of its length,
  0.09 for a post of 1.08 m. Over it, it splits from end to end.
- `inside` is the material that a break shows.

## What holds it

- **Two parts are held by a point that says it**, `:holds("frame", "leaf")`, one for each place, each `:named`. It is in both
  parts, or 0.01 m from them at most, and not on the joint of two boards: one piece carries it. A latch
  goes in the `if` of the closed door, `if s.open == 0`, also when the door has a movement. A gate that slides
  is held to its rail by a point that goes with it, `{ role = "slider" }`.
- **What stands in the ground, or on a wall that is not in the model, is anchored**: `ka.point("foot"):anchors("post")`. An anchor
  holds one piece: give a wall one for each half metre.
- What gives way is for the game.
- **A cable, a stay or a cord is a rope, never a bar**: `ka.rope({ top:xyz(), low:xyz() }, { width = 0.012 })`, alone in its
  part, taut, or hanging with a `length` longer than its way. With a lamp: `top:anchors("cable")`,
  `low:holds("cable", "lamp")`. Over a hook, it has two points, as far apart as it is wide.

`ka api matter` has a wall, `ka api holds` a gate, `ka api rope` a mast.

## Look at it broken

```sh
ka inspect hutch.kasset --pieces
ka render hutch.kasset --broken 0.3 --output /tmp/hutch.png --force
```
