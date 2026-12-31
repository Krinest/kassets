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

1. **The frame of the thing**: where the ground is (`y = 0`), its width, height and depth in real metres. An object that
   stands is centred on the ground, its front towards +Z.
2. **The large shapes**, one for each part, in the right place. Draw it. Wrong proportions are never saved by details.
3. **What holds what.** Each part touches or goes into another one. Nothing floats, nothing ends in the air.
4. **The edges, then the small things**: seams, feet, screws, handles.

## What makes it look made

- **No edge is sharp.** 2 to 4 mm of `round` on a board, more on what a hand touches. It is what catches the light.
- **Nothing has no thickness.** A lamp shade, a box, a shelf have an inside.
- **Shapes go into each other by 1 or 2 mm** where they meet. Two faces in the same plane flicker, and a gap is seen.
- **Real sizes.** A seat is at 0.45 m, a table at 0.74, a door is 2.04 high, a board is 18 to 22 mm thick, a tube 20 to
  30. When you do not know one, say so.
- **A material has the name of a real one**: `oak`, not `brown`. Use those of the project when they
  exist, written in the same words: two materials of one name that say other things are an error.
- **A picture on a surface is in metres**: `pattern` is how long it is in reality.
- **Planks keep their joints at a corner**, however long a tray or a bench becomes: `:lay({ at = corner })` starts the
  pattern there, and `turn = 90` makes the grain go the other way. `ka api lay` has a bench.

## Parts and names

- **A part is what somebody would point at**: a seat, a leg, a door, a drawer. What is never alone is a shape in it.
- **What a part is made of is its matter**, whatever it is painted with, when a game asks for it:
  `ka.matter("concrete", { pieces = 0.25, inside = raw })`, given as `{ matter = concrete }` to `ka.part`. What the part
  holds has it too, but for a model that is placed, whose own script says its own. One name is one matter for the game, and
  each call says how it breaks: with `seed` or `pieces` a setting, two walls break in two ways. A part
  that is to be broken holds closed shapes, as many as it needs, and each breaks alone. The project turns it on, with `destruction = true` under `[modules]` in
  `kassets.toml`: ask before writing that line. `ka api matter` has a wall. Once it is on, `ka inspect chest.kasset --pieces`
  says how many pieces each part gives, or why it is not broken, and `ka render` draws them
  away from each other with `--broken 0.3`. The window draws them apart by hand, under `Pieces`.
- **Wood breaks in splinters**: `into = "splinters"` beside `pieces`, which is then their width. They go along the longest
  side of each board as it was made: make it along X, Y or Z, then turn it, and never aslant by its points. For a pole or
  a leg, `pieces` is half of its width. A door is a shape for each board. Plywood and a stump are lumps: no `into`.
- **What holds two parts together is a point that says it**, for a game that breaks them: a door has two hinges,
  `ka.point("hinge", { role = "hinge" }):holds("frame", "leaf")`, moved to its place and each `:named`. The point is in both
  parts, or 0.01 m from their surface at most. What stands in the ground is anchored: `ka.point("foot"):anchors("post")`.
  Kassets knows no strength, and finds none by itself. It asks for `destruction` as the pieces do. `ka api holds` has a
  gate, and `ka inspect gate.kasset` says how far each one is.
- **A cable, a stay or a cord is a rope, never a bar**: `ka.rope({ top:xyz(), foot:xyz() }, { width = 0.012 })`, alone in
  its part, taut, or hanging with a `length` longer than its way. Over a hook and down, it has two points there, as far apart
  as it is wide. Its ends are the points that hold it, with `:holds` and
  `:anchors`. `ka api rope` has a mast.
- **Names last.** A tint that is put on a part, and what a game attaches to it, are found by its name. Do not rename a
  part of a script that is used, and never give a name that was used to something else.
- A number in a name is that of a place, not a count of what is left: with one less, the others keep theirs.
- **What moves is a part made around what it turns on**, then put in its place: a door around its hinge.
- `ka.point("light")` is a place without a shape, where a game will attach something. The window shows it with
  Shift P; no picture of `ka render` does. `ka.volume("reach", 0.6, 1.2, 0.5)` is the same with a box around it, for
  whatever the game makes of it: it is never drawn, and counts in no budget of triangles, textures or size; it is a
  part among the `parts` of `[limits]`, as a point is. Given a shape, it carries that shape, or with
  `{ convex = true }` the convex form around it, of 255 corners at most, for an engine that asks for one.

## Settings

- What a person would want to change, and nothing else: six good ones are better than twenty.
- Everything that depends on one follows it. `ka validate` tries each at both ends: that is where a script breaks.
- `min` and `max` are what still looks right, not what still runs.
- What is there or not is a switch, and an `if`.

## Movements

A movement is said, never guessed: one setting goes evenly from a value to another in so many seconds, and only parts
move. It is `ka.motion(name, setting, from, to, { seconds })`, in `motions` of `ka.model`. `ka api motion` has its
mistakes.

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

- **What moves is a part, turned or moved by the setting.** A shape that changes with it, a material, a part that
  comes or goes is refused, with the first value where it is seen.
- An easing, or a leaf that starts later, is written from the setting: `math.max(s.open * 2 - 1, 0) * 90` starts at
  the half. An assembly does not copy the movements of what it places: it declares its own.
- `ka inspect chest.kasset --motions` lists them with the parts each one moves, and `ka validate` says why one is
  refused. `ka render chest.kasset --motion open --at 0.7 --output /tmp/chest.png --force` draws the moment 0.7 s after
  its start: look at it as at any picture.
- **What an export holds is theirs to choose.** `clips = "file"` in `ka.model` writes the movements in the GLB or the
  FBX, each under its name. Without it the file is the same as without movements, and the window and `ka render` play
  them all the same: an engine often moves the object by its own code, so ask before writing it.

## A question to settle

Some settings are there for a review: three densities, two handles, and one of them to choose. They are not what the
person will want to change later.

1. Write it in a group that says so, `group = "To settle"`. When several scripts share the answer, write it in the
   module they share, and say which scripts those are.
2. The person tries them in the window. Read what they chose: `ka inspect bench.kasset --trial --json` has the values, and
   `ka render bench.kasset --trial --output /tmp/bench-trial.png --force` the picture.
3. Ask which one it is: what is being tried may not be an answer yet.
4. Write the answer in the script or the module, and take the setting away with what the others needed. `ka validate`
   each script that uses it. Draw one again.
5. What was tried, or kept in a variant, still names the setting: the window says so, and the person takes it away with
   `Forget it`.

## What costs

`ka inspect bench.kasset` says the triangles of each part.

- What is round costs most: a long tube with a small radius, a skin with many rings. `s.detail` is `"light"` when few
  triangles are wanted: leave out then what is only seen from close. `--detail light` shows it:

```sh
ka render bench.kasset --detail light --output /tmp/bench-light.png --force
```

- **What is there ten times is a part that is made once**, kept in a name, then copied with `:move` and `:named`: the file
  holds it once. Copies of a shape are not shared: they are joined in the part that holds them.
- `round = 0` on what nobody sees.
