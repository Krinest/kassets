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
- **When you rename a part that an engine already has, say the name it had**: `:named("bench_east", { id = "bench_3" })`,
  `ka.part("mast", { ... }, { id = "post" })`. The same `id` on `ka.point`, `ka.volume`, `ka.material`, and on
  `ka.model` with the path its script had, as `"parts/bench"`. Without it, the identity is the name: write one only
  once something is renamed. `ka inspect <model> --json` says it as `id`.
- **A variant that was kept can be placed**, by the name of its file in `kassets/variants/`, without `.toml`:
  `chair:make({ width = 0.62 }, { variant = "meeting-room-4k2p" })`. The settings given come over its own.
- **A model file of the project can be placed**: `ka.file("./bench.glb"):make():named("bench_door")`. It has no
  settings, keeps the paths of its parts and the size that the project corrected, and its materials are named after it:
  `wood (bench)`. An export of a script is refused: ask for the script with `require`, with its extension.
- **Chance belongs to a name**: `ka.random(seed, name, min, max)` always gives the same number for the same words. One
  thing less moves no other. `math.random` moves all those that follow.
- **To make each one different inside**, give it a seed of its own: the model has a `seed` among its settings, and is
  asked for with `one:make({ seed = math.floor(ka.random(s.seed, key .. " seed", 0, 10000)) })`. Each seed that changes
  its shape is another mesh. A few of them, shared by all, often look as good as one for each.
- **A material is known by its name.** Two that wear other pictures need two names, `wood_worn_1` and `wood_worn_2`: make
  the few there are, and choose one by a number of chance.
- **Give each its own room**, rather than against the one before.
- **To put a piece on another one, use their points**, and do not write a length a second time:
  `tap:make():onto("in", one:point("out"))` puts the point `in` of the tap on the point `out` of `one`. Place `one`
  first: a point is read where the part is then. `{ facing = true }` is for two faces that look at each other, and
  `{ turn = -s.open }` opens a door on its hinge: `:turn` on a point goes around the origin of the model, not around the
  point. `one:point("out"):xyz()` gives `{ x, y, z }` to count with. Give a model a point wherever something goes, as `tree`
  above: the game that loads the file finds it too.

`ka inspect meeting_place.kasset` says what it is made of, how many times each is there, and two numbers of triangles:
those that are drawn, and those that the file holds.
To choose a setting of one of them in its place, `ka render meeting_place.kasset --set meeting_place/bench_3:width=0.9`
tries it without a change of the script, and `ka inspect` with the same `--set` says the line to write.
`--set-variant meeting_place/bench_3=worn` does the same with another variant of the bench. The assembly does not follow: what it computed from the width that it gave stays.
To move one piece without touching the loop that made it, `ka place meeting_place.kasset meeting_place/bench_3 --by 0.4,0,0`:
it writes the place in a text beside the script, and adds the line that asks for it. What stands on the piece, or
is sunk in it as a plant in its pot, goes with it, and is said: `--alone` leaves it.
`--by 1.5,0,0 --repeat 3` leaves the piece and puts down three more, each 1.5 m farther than the one before, from pivot
to pivot: longer than the piece, or they go into each other.
Of a pile, move only the lowest one: moving each crate in its turn moves those above several times.
`--turn` counts from what the script says, not from the last turn: the same command twice changes nothing.
`ka place` also turns a piece, takes it away, puts one more down on another, and gives a piece back to its
script: `ka place --help` says how.
Then run `ka validate meeting_place.kasset`: it says what the piece goes through, or that it touches nothing. When that is
right, run the command that ends the warning: `ka place` with `--meant` and the path that the warning says,
`meeting_place/tub`. It refuses a path that the piece does not meet, and says what it meets. `--not-meant` takes it back.
In the window, `Alone` (O) shows one occurrence by itself, with the settings the assembly gave it.
