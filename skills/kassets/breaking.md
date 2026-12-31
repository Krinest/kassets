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

- **What comes apart is one part, with a closed shape for each board or brick**, 1 mm into the next ones. Shapes that are more
  than 1 mm apart do not hold together: slats side by side need a board across them, in the same part.
- **What moves, or comes off whole, is a part of its own**, held by a point: a lid, a handle, a gutter.
- **What a part holds has its matter**, but for a model that is placed, whose script says its own. To keep a handle whole in a
  door that breaks, give it a matter without `pieces`, as the lid here.

## What it breaks into

| `ka.matter("timber", …)` | |
|---|---|
| `{ pieces = 0.25 }` | Lumps of 0.25 m, as concrete, whatever its name. Plywood and a stump too |
| `{ pieces = 3 }`, larger than each shape | Its shapes, whole: boards, bricks |
| `{ pieces = 0.04, into = "splinters" }` | Splinters 0.04 m wide. For a pole or a leg, half of its width |
| Nothing | It stays whole. So does glass: the game breaks it where it is hit |

- **Splinters go along the longest side of each shape as it was made**: make it along X, Y or Z, then turn it, and never aslant
  by its points.
- `inside` is the material that a break shows. `ka api matter` has a wall.

## What holds it

- **Two parts are held by a point that says it**, `:holds("frame", "leaf")`, one for each place, each `:named`. It is in both
  parts, or 0.01 m from them at most, and not on the joint of two boards: one piece carries it.
- **What stands in the ground, or on a wall that is not in the model, is anchored**: `ka.point("foot"):anchors("post")`. An anchor
  holds one piece: give a wall one for each half metre.
- Kassets knows no strength: what gives way, and what falls then, is for the game. `ka api holds` has a gate.
- **A cable, a stay or a cord is a rope, never a bar**: `ka.rope({ top:xyz(), foot:xyz() }, { width = 0.012 })`, alone in its
  part, taut, or hanging with a `length` longer than its way. Points hold its ends, with `:holds` and `:anchors`. Over a hook
  and down, it has two points there, as far apart as it is wide. `ka api rope` has a mast.

## Look at it broken

```sh
ka inspect hutch.kasset --pieces
ka render hutch.kasset --broken 0.3 --output /tmp/hutch.png --force
```

The first one breaks it, and says what `ka validate` cannot: how many pieces each part gives or why it gives none, what touches
nowhere, and which piece carries each point.
