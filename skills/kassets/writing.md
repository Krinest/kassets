# Writing a script

## A whole one

```lua
--!strict
-- bench.kasset: a garden bench. Metres, Y up, the front towards +Z.

local wood = ka.material("wood", { tint = "#a47c50", roughness = 0.6 })
local iron = ka.material("iron", { tint = "#3a3d40", roughness = 0.5, metallic = 1 })

local SLAT, GAP, THICK = 0.060, 0.012, 0.022 -- the boards one sits on
local BAR = 0.030 -- the iron under them

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 1.40, { min = 0.60, max = 2.20, group = "Seat" }),
		ka.length("height", 0.45, { min = 0.35, max = 0.55, group = "Seat", note = "From the ground to where one sits" }),
		ka.whole("slats", 6, { min = 4, max = 8, group = "Seat", note = "How deep it is follows" }),
		ka.switch("back", true, { group = "Back" }),
		ka.angle("lean", 12, { min = 0, max = 20, group = "Back" }),
	},

	make = function(s)
		local depth = s.slats * (SLAT + GAP) - GAP
		local under = s.height - THICK
		local slat = ka.box(s.width, THICK, SLAT, { round = 0.004 }):paint(wood)

		-- One side is made, and the other one is its mirror: they cannot differ.
		local x, z = s.width / 2 - 0.12, depth / 2 - BAR
		local leg = ka.box(BAR, under, BAR, { round = 0.003 }):move(x, under / 2, z)
		local rail = ka.box(BAR, BAR, depth - 0.02, { round = 0.003 }):move(x, under - BAR / 2 + 0.002, 0)
		local side = ka.part("side_left", { leg:paint(iron), leg:mirror("z"):paint(iron), rail:paint(iron) })

		local seat = {}
		for i = 1, s.slats do
			local at = (i - 0.5) * (SLAT + GAP) - (depth + GAP) / 2
			table.insert(seat, slat:move(0, s.height - THICK / 2, at))
		end

		local things: { Thing } = { ka.part("seat", seat), side, side:mirror("x"):named("side_right") }
		if s.back then
			-- Made around where it is fixed, then leant, then put in its place.
			local post = ka.box(BAR, 0.44, 0.012, { round = 0.003 }):move(x, 0.20, 0):paint(iron)
			local back: { Thing } = { post, post:mirror("x") }
			for i = 1, 3 do
				table.insert(back, slat:turn("x", 90):move(0, 0.05 + i * 0.10, 0.014))
			end
			table.insert(things, ka.part("back", back):turn("x", -s.lean):move(0, under, -depth / 2 + 0.012))
		end
		return ka.part("bench", things)
	end,
})
```

## The order that works

1. **The frame of the thing**: its width, height and depth in real metres, centred on the ground (`y = 0`), its front
   towards +Z.
2. **The large shapes**, one for each part, in the right place. Draw it. Wrong proportions are never saved by details.
3. **What holds what.** Each part touches or goes into another one. Nothing floats, nothing ends in the air.
4. **The edges, then the small things**: seams, feet, screws, handles.

## What makes it look made

- **No edge is sharp.** 2 to 4 mm of `round` on a board, more on what a hand touches. It is what catches the light.
- **Nothing has no thickness.** A lamp shade, a box, a shelf have an inside.
- **Shapes go into each other by 1 or 2 mm** where they meet. Two faces in the same plane flicker, and a gap is seen.
- **Real sizes.** A seat is at 0.45 m, a table at 0.74, a door is 2.04 high, a board is 18 to 22 mm thick, a tube 20 to
  30.
- **A material has the name of a real one**: `oak`, not `brown`. Use those of the project when they
  exist, written in the same words: two materials of one name that say other things are an error.
- **A picture on a surface is in metres**: `pattern` is how long it is in reality.
- **Planks keep their joints at a corner**, however long a tray or a bench becomes: `:lay({ at = corner })` starts the
  pattern there, and `turn = 90` makes the grain go the other way. `ka api lay` has a bench.

## Parts and names

- **A part is what somebody would point at**: a seat, a leg, a door, a drawer. What is never alone is a shape in it.
- **What it is made of, and breaks into, is not its paint**: that is `ka.matter`, [for a game](engine.md#what-breaks).
- **Names last.** A tint that is put on a part, and what a game attaches to it, are found by its name. Do not rename a
  part of a script that is used, and never give a name that was used to something else.
- `ka.point("light")` is a place without a shape, where a game will attach something, and `ka.volume("reach", 0.6, 1.2, 0.5)`
  the same with a box around it, or a shape. No picture of `ka render` has them. The window does, with Shift P.

## Settings

- What a person would want to change, and nothing else: six good ones are better than twenty.
- Everything that depends on one follows it. `ka validate` tries each at both ends: that is where a script breaks.
- `min` and `max` are what still looks right, not what still runs.
- What is there or not is a switch, and an `if`.

## Movements

A movement is said, never guessed: one setting goes evenly from a value to another in so many seconds, and only parts
move.

```lua
--!strict
-- chest.kasset: a chest whose lid opens and closes, in two movements of one setting.

local pine = ka.material("pine", { tint = "#b08a5c", roughness = 0.7 })

return ka.model({
	version = 1,

	settings = {
		ka.angle("open", 0, { min = 0, max = 100, note = "How far the lid is open" }),
	},

	motions = {
		ka.motion("open", "open", 0, 100, { seconds = 1.5 }),
		ka.motion("close", "open", 100, 0, { seconds = 1 }),
	},

	make = function(s)
		local body = ka.box(0.80, 0.40, 0.45, { round = 0.004 }):move(0, 0.20, 0):paint(pine)
		-- Made around its hinge, then turned by the setting and put at the back of the body, 2 mm into it.
		local lid = ka.part("lid", { ka.box(0.82, 0.04, 0.47, { round = 0.004 }):move(0, 0.02, 0.235):paint(pine) })
		return ka.part("chest", { ka.part("body", { body }), lid:turn("x", -s.open):move(0, 0.398, -0.235) })
	end,
})
```

- **What moves is a part, made around what it turns on, then turned or moved by the setting.** A shape that changes with
  it, a material, a part that comes or goes is refused, with the first value where it is seen.
- An easing is written from the setting: `math.max(s.open * 2 - 1, 0) * 90` starts at the half. An assembly does not copy
  the movements of what it places: it declares its own.
- `ka inspect chest.kasset --motions` lists the parts each one moves, and `ka validate` says why one is refused.
  `ka render chest.kasset --motion open --at 0.7 --output /tmp/chest.png --force` draws the moment 0.7 s after its start.
- **What a file holds is theirs to choose.** `clips = "file"` in `ka.model` writes the movements in the GLB or the FBX of
  `ka export`, each under its name. Without it the file has none: ask before writing it.

## A question to settle

Two handles, three densities: a setting that is there for a review goes in a group that says so, `group = "To settle"`.

1. The person tries it in the window. `ka inspect bench.kasset --trial --json` has what they chose, and `ka render` takes
   `--trial` too.
2. Ask which one it is: what is being tried may not be an answer yet.
3. Write the answer in the script, take the setting away with what the others needed, and `ka validate` each script that
   uses it.

## What costs

`ka inspect bench.kasset` says the triangles of each part.

- What is round costs most: a long tube with a small radius, a skin with many rings. `s.detail` is `"light"` when few
  triangles are wanted: leave out then what is only seen from close. `--detail light` draws it.
- **What is there ten times is a part that is made once**, then copied with `:move` and `:named`: the file holds it once.
  Copies of a shape are joined in the part that holds them.
- `round = 0` on what nobody sees.
