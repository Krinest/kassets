# An object made of others

A script asks for another one with `require`, makes its part, gives it a name and puts it somewhere:

```lua
--!strict
-- meeting_place.kasset: benches around a tree tub. bench.kasset is beside it.

local bench = require("./bench.kasset")

local clay = ka.material("clay", { tint = "#a5644a", roughness = 0.8 })

return ka.model({
	version = 1,

	settings = {
		ka.whole("benches", 4, { min = 2, max = 6 }),
		ka.length("room", 1.70, { min = 1.60, max = 3.00, note = "From the middle to each bench" }),
		ka.whole("seed", 1, { min = 0, max = 9999, note = "Another number, benches put otherwise" }),
	},

	make = function(s)
		local one = bench:make({ width = 1.20 }) -- Made once: all of them are this one.
		local tub = ka.turned({ { 0, 0 }, { 0.34, 0, 0.01 }, { 0.42, 0.50, 0.01 }, { 0.38, 0.50, 0.01 }, { 0.36, 0.42 }, { 0, 0.42 } })
		local things: { Thing } = {
			ka.part("tub", { tub:paint(clay), ka.point("tree"):move(0, 0.42, 0) }),
		}
		for i = 1, s.benches do
			local key = "bench_" .. i
			-- Nobody puts a bench quite straight. The number belongs to the name.
			local crooked = ka.random(s.seed, key .. " crooked", -4, 4)
			-- Turned towards the middle, moved away from it, then around it.
			local around = (i - 1) * 360 / s.benches
			table.insert(things, one:turn("y", 180 + crooked):move(0, 0, s.room):turn("y", around):named(key))
		end
		return ka.part("meeting_place", things)
	end,
})
```

- **Each thing is a script of its own**, checked and looked at alone first. An assembly only places.
- **Make it once, copy it many times.** `one` is one mesh in the file, however many benches there are. Another set of
  settings is another mesh: three kinds of books, not forty.
- **The name is the key.** What is changed on `bench_3` stays on it when a fifth one comes. For a text to read, give a
  label: `one:named("bench_3", { label = "The one in the shade" })`.
- **A variant can be placed**, by the name of its file in `kassets/variants/`, without `.toml`:
  `bench:make({ width = 0.90 }, { variant = "bench-no-back" })`. The settings given come over its own.
- **A model file of the project can be placed**: `ka.file("./bench.glb"):make():named("bench_door")`. It has no
  settings, and its materials are named after it: `wood (bench)`. An export of a script is refused: ask for the script.
- **Chance belongs to a name**: `ka.random(seed, name, min, max)` always gives the same number for the same words. One
  thing less moves no other. `math.random` moves all those that follow.
- **To make each one different inside**, give its model a setting `seed`. Each seed that changes its shape is another
  mesh: a few of them, shared by all, often look as good as one for each.
- **To put a piece on another one, use their points**, and do not write a length a second time:
  `tap:make():onto("in", one:point("out"))` puts the point `in` of the tap on the point `out` of `one`. Place `one`
  first: a point is read where the part is then. `{ facing = true }` is for two faces that look at each other, and
  `{ turn = -s.open }` opens a door on its hinge. Give a model a point wherever something goes, as `tree` above.

- **Two occurrences hold together by a point of one of them**, when a game breaks things:
  `left:point("plate"):named("bolt_left"):holds("deck", "caster_left")`, put beside them. The names are those that they
  have here, and `"caster_left/wheel"` is a part of one. What a model holds inside is said once, in its own script.

`ka inspect meeting_place.kasset` says what it is made of, how many times each is there, and two numbers of triangles:
those that are drawn, and those that the file holds. [One piece](placing.md) is moved without touching its loop, and
then stays there: it does not go along a movement of the script any more, which `ka validate` says.
