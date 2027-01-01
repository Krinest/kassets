# Assemblies

An assembly is an object made of other objects: a shelf with its books, a table with its chairs, a street with its
lamps. This page says how it is made, [placed by hand](#places-given-by-hand), and written in a file.

**One to open**: [`corner.kasset`](../assets/demo/corner/corner.kasset), a corner to read in, made of the demo chair, a
bookcase that is made of books, a table and a lamp. `ka assets/demo` shows it with its parts, which are models too.

**What is decided, in short**

| Question | Answer |
|---|---|
| What an assembly is | A script like another. No new kind of file, no new function to declare one. It [may say it](#what-a-script-says-it-is) |
| Source, occurrence | The source is what is repeated: a model with its settings. An occurrence is a part that `:make` gave, wherever it is then put. Kassets notes what it came from |
| Its key | Its name, in the path of the names from the root. It is what the changes and a file hold. Two assemblies inside another one may each have a `box_1` |
| Its identity | What an engine holds it by: its name, unless the script [says the one it had](#the-identity) |
| A configuration | A model with [what differs from its script](#the-configuration). Two ways to ask for the same are one |
| Its label | A text beside the name, that identifies nothing |
| Its mesh | Written once, and shared by nodes. No extension |
| Chance | `ka.random(seed, name, min, max)`: a number that depends on these four, and on no other call |
| Budgets | `triangles` stays what is drawn. `unique_triangles` comes beside it |

Out of it: placing the occurrences in an engine, collisions, physics, what a part does once it is off. Kassets
never owns nor rewrites the scene of a game.

## How it is written

A script asks for another with `require`, makes its part, names it and places it. **What is kept in a name of
Luau is made once**, and its copies share their meshes, in the window and in both formats:

```lua
--!strict
-- A table with four chairs. It runs today, beside docs/scripts/chair.kasset.
local chair = require("./chair.kasset")
local oak = ka.material("oak", { tint = "#a9855a", roughness = 0.55 })

return ka.model({
	version = 1,
	make = function()
		local one = chair:make({ arms = false }) -- Made once: the four chairs are this one.
		local function at(key: string, x: number, z: number, turn: number)
			return one:turn("y", turn):move(x, 0, z):named(key)
		end

		local top = ka.box(1.70, 0.03, 0.80, { round = 0.004 }):move(0, 0.725, 0)
		local foot = ka.box(0.90, 0.71, 0.08, { round = 0.004 }):move(0, 0.355, 0)
		return ka.part("dining", {
			ka.part("table", { top:paint(oak), foot:paint(oak) }),
			at("chair_front_left", -0.42, 0.75, 180),
			at("chair_front_right", 0.42, 0.75, 180),
			at("chair_back_left", -0.42, -0.75, 0),
			at("chair_back_right", 0.42, -0.75, 0),
		})
	end,
})
```

The seat of one chair is `dining/chair_back_left/frame/seat`. It can be tinted alone, and that is kept in a
variant of the table, as [for any part](changes.md#on-the-place).

`:make` called in a loop gives [one mesh](#one-mesh-for-one-source) too: a box made 150 times is written once.
[Both are counted](#two-budgets): what is drawn, and what is held once.

`ka inspect` says [what it is made of](#what-it-is-made-of): each script with its settings, and how many times it is
there. So does [the window](#in-the-window), which opens each of them. `ka.random` gives [a number that belongs to a
name](#repeating-with-a-chance): a book taken away moves no other. [A label](#the-label) is a text to read beside the
name: it may change, and the changes stay.

A [variant](variants.md) of a source [is placed](#with-settings-a-variant-or-a-file) by its name, and so is
[a file](#with-settings-a-variant-or-a-file) of the project: `ka.file("./bench.glb")`.

## One mesh for one source

**Two meshes of a script that are the same to the last bit are one**: same name, same points, normals,
coordinates and triangles, same materials, same mirror. They are compared when the model is put together, in
`assemble.rs`, where the copies of one part already share theirs. The script changes nothing.

- **Why compare, and not remember `:make`.** A `make` may call `math.random`, or read a value that the script
  changed since. To give back the part of before would change models that exist.
- **What it does not save**: the shapes are still made 150 times, in the 5 s and the 2,000,000 triangles
  [of a run](closed-scripts.md#what-bounds-it). A heavy source is kept in a name, as above.
- **The name counts**, so that a mesh never has the name of another part.
- **A mirrored occurrence is a second mesh**, one for all those that are mirrored. No part is written with a
  mirror: [many tools turn it inside out](scripts.md#in-the-code).
- **An occurrence that is changed** has a mesh of its own in a file, when a texture, a tint or a pattern is
  put on it: in glTF the material is on the mesh. Its points are then written twice.

## The occurrence

**An occurrence is a part that `:make` gave.** `:named`, `:move`, `:turn` and `:mirror` keep what it came
from, and so do copies. Kassets notes the script, the settings that were given and the variant. The script
writes nothing for it, and existing scripts have occurrences at once.

- When `make` gives back the part of another model as it is, the occurrence is of the outer one. The other is
  still among [what it is made of](#what-it-is-made-of), with no occurrence of its own there.
- A part of `ka.part` that is copied shares its mesh and is no occurrence: it has no source to open.
- It is not flattened: its parts are under it, with their names, everywhere.

### The key

**The key is the name, and the changes hold the whole path.** Two rows each have a `lamp_1`:

```lua
--!strict
-- street.kasset: two rows of lamps, face to face. It runs today.
local iron = ka.material("iron", { tint = "#3a3d40", roughness = 0.5, metallic = 1 })

local lamp = ka.model({
	version = 1,
	make = function()
		local head = ka.box(0.16, 0.08, 0.40, { round = 0.01 }):move(0, 0, 0.18):paint(iron)
		return ka.part("lamp", {
			ka.turned({ { 0, 0 }, { 0.06, 0 }, { 0.04, 4 }, { 0, 4 } }):paint(iron),
			ka.part("head", { head }):move(0, 4, 0), -- Its pivot is where it is fixed.
			ka.point("light"):move(0, 3.95, 0.30),
		})
	end,
})
local row = ka.model({
	version = 1,
	settings = { ka.whole("lamps", 5, { min = 1, max = 40 }) },
	make = function(s)
		local one, things = lamp:make(), {}
		for i = 1, s.lamps do
			if i ~= 3 then -- One that is not there. The others keep their names, and their places.
				table.insert(things, one:move(12 * (i - 1), 0, 0):named("lamp_" .. i))
			end
		end
		return ka.part("row", things)
	end,
})

return ka.model({
	version = 1,
	make = function()
		local one = row:make({ lamps = 6 })
		local south = one:turn("y", 180):move(60, 0, 5):named("south")
		return ka.part("street", { one:move(0, 0, -5):named("north"), south })
	end,
})
```

`street/north/lamp_1/head` and `street/south/lamp_1/head` are two paths, of one mesh.

- **A key is given, never found.** Kassets does not number the occurrences: a rank that it gave would move the
  others. A number in a key is right as long as it is that of a place, not a count of what is left.
- **Two of one key in one holder** stay what they are for any part: `chair` and `chair#2`, told by their order
  alone, with the warning `same_name`. For occurrences it says what to do:
  `2 occurrences of chair.kasset have this name here: give each its own with :named`, whatever their settings. Of
  several models, it names none. When one of them is no occurrence, it says what it does for any part. An error
  would stop scripts that run today.
- **The same key under two holders is right**, and nothing is said. What a key may be does not change.

### The label

`:named("lamp_1", { label = "Lamp by the door" })`: a text to read, beside the name that the changes hold on to.

- Nothing is kept by it, and two may be the same. Without one, the key is read.
- It is written in the script, and nowhere else. The changes and what an engine attached hold on to the key.
- **Another key is another occurrence.** To rename for the eye is to change the label.
- **Any part may have one**, an occurrence or not: whatever `:named` is called on.
- **It goes with the name it was given with.** `:move`, `:turn`, `:mirror` and copies keep both. A part that is named
  again has the label that is given then, or none: that of the first would say of the second what it is not.
- It is one line of 300 letters at most, in any language, without a control character. An empty one is an error:
  `"label" of :named is "": it is empty`. To have none is to write none.
- `ka inspect` says it [beside the name](cli.md#inspect), and in `parts[].label`.
- **Another label makes an export out of date**, as [any change of the text of a script](scripts.md#an-export-and-what-it-was-made-from)
  does. The file that is written again is the same, to the byte.

In the window, it is [shown in place of the key](window.md#the-label-of-a-part), with the key beside it, and found by the
search of the parts.

Left out: a hidden number for each occurrence, which the script would have to hold and nobody can read; and a
label kept among the changes, which would differ from a variant to another.

### The identity

**When you rename a part that an engine already has, say the name it had**:

```lua
ka.part("mast", { ... }, { id = "post" })           -- it was named "post"
lamp:make():named("lamp_west", { id = "lamp_left" })
ka.point("socket", { id = "light" })
ka.volume("around", 1, 2, 1, { id = "box" })
ka.material("oak_dark", { id = "oak", tint = "#8a5a3c" })
return ka.model({ id = "parts/lamp", version = 1, make = make })  -- the script was parts/lamp.kasset
```

What an engine holds on to is the identity, and not the name. **It is the name, unless `id` says another one.**
Nobody writes one until something is renamed: the old name is then one line that a reader understands.

- **That of a part is the path of the identities from the root of its model**, which is the empty text: `leaf/hinge`.
  A holder that says the name it had keeps those of what it holds.
- **What an occurrence holds is of the model that it places**, with the identities of there: the occurrence is a part
  of the model that places it, `lamp_left`, and its bulb is `bulb`. The identity that the root of a model writes is
  not carried: where it is placed, it goes by its name, or by `:named`.
- `id` is written as a name, without `/`, `#` nor `~`. That of a model is a path from the root of the project, without
  its extension: without one, it is that of its script.
- **It goes with the name it was given with**, as [the label](#the-label) does. `:move`, `:turn`, `:mirror` and copies
  keep it. A part that is named again has the identity that is given then, or else its new name: that of the first
  would make two.
- **Two parts of one identity under one holder are refused** when one of them wrote it, with both lines:
  `in the part "gate", two parts have the identity "post", given at gate.kasset:2 and at gate.kasset:5`. Two that only
  have one name are [a warning](#the-key), as before, and the second identity is `post#2`, as its path. Two
  materials of one identity are refused, with the line of the other.
- That of a material of a file that a script places is the path of the file from the root of the project, `~~`, and its
  key in that file: `parts/bench.glb~~wood`. Its [name in the model](#with-settings-a-variant-or-a-file) goes by what
  else is placed there. No `id` nor name can write it.
- **It is for an engine alone.** The changes, the variants, the looks and the zones go by the paths of
  the names, and no byte of a GLB or an FBX changes. `ka inspect --json` says it, as `id` beside `path`, with the
  `kind` of each part: `part`, `point`, `volume` or `occurrence`. A point is told from an empty group.
- An export says [the parts that are gone](cli.md#export) by their paths: a `peg` that goes from `right` while the one
  of `left` stays is said.

Out of it: guessing that a part was renamed; a part that goes under another holder, which is one that goes and one
that comes.

### The configuration

`lamp:make()` and `lamp:make({ height = 3 })`, when 3 is what the script says, are one lamp. **A configuration is a model
with what differs from its script**, and its key says it:

| Asked for | Key | To read |
|---|---|---|
| `slab:make()`, or a setting as the script says it | `parts/slab` | `slab` |
| `slab:make({ wide = 4, long = 6 })` | `parts/slab#long=6,wide=4` | `slab 6.00 x 4.00 m` |
| `slab:make({ seed = 3, detail = "light" })` | `parts/slab#detail=light,seed=3` | `slab, seed 3, light` |
| `slab:make({ long = 6 }, { variant = "worn" })` | `parts/slab~worn#long=6` | `slab 6.00 m, worn` |
| `ka.file("./bench.glb"):make()` | `bench.glb` | `bench.glb` |
| A model that stays in `yard.kasset`, whose part is `bulb` | `yard:bulb` | `bulb` |

- **A setting counts when the script read it and its value is not the one that the script writes.** Given or not does not
  matter, and one that nothing reads makes no other.
- **When the script then says another value, `slab:make()` is still the same configuration**, with another shape. One that
  asks for 3 stays at 3: it was as the script says, and has a key of its own now. So two that are one can part, and two can
  become one. A setting that is added to a script makes no other.
- **Values are compared on a grid**: a hundredth of a millimetre for a length, a thousandth of a degree for an angle, a
  millionth for a number. 2 m and 2.00001 m are two, 2 m and 2.000001 m are one. The shape is made with the exact value,
  in an export and in the window. Only [the build for an engine](engine.md#the-outputs) makes it with the one that the key
  says.
- **The detail is the one that the model was made with**, given to `:make` or that of what places it. `light` is said,
  `fine` is not.
- **A variant is a configuration by its file**: never one with another, nor with the model without it, were they the same.
  What is given beside it counts when the model would have another value with that variant alone.
- **It begins with [the identity](#the-identity) of the model**, or with the path of a file, with its extension. A model
  that stays in a script and writes no `id` has the identity of that script and the name of its part, and no line, which any
  edit moves. **Two such models whose parts have one name have the same key**: they stay two sources, and an `id` on one of
  them tells them apart.
- The settings go by their names, whatever the order of the script. What would be read as something else is written as in
  an address: `dark%2C old`.
- The name to read has the order of the script, the lengths first. It identifies nothing.
- **With `--variant` or `--trial`, the key of the script that is asked for says the settings they give it**, as `settings`
  does, and not the variant: only one that is placed is said.

Out of it: two that give the same shape by chance, which are two.

[The build for an engine](engine.md) has one output for each, by its key.

### What is kept on an occurrence

| What happens to it | What becomes of its changes |
|---|---|
| It is moved, turned, or its settings are others | They stay. The parts inside that are not there any more [sleep, or are gone](scripts.md#a-part-that-sleeps) |
| Its label changes | They stay |
| Its key changes, or it goes under another holder | They wait, and [are given](changes.md#a-part-that-is-gone) to the new path when it is asked. All that is inside follows |
| It is taken away | They wait, and are there when the key comes back |
| A setting takes it away | They sleep, in silence |
| Another one is added, before or after | Nothing changes |
| **Its key is given to something else** | **That one gets them.** Nothing can tell it. A key that was used is not to be used again |

### Other settings, tried on one

`--set yard/lamp_2:high=4` makes one occurrence again with other settings, and `--set-variant yard/lamp_2=worn-2k4p` with
another variant of its model, [on the command line](cli.md#a-setting-of-one-occurrence), and so do its controls [in the
window](window.md#trying-other-settings-on-one). It is a look at one piece in its place, and not a change of the assembly.

- **The part is made again by its own script, and put where the first was**, under the same key, label and identity. What
  is tried comes over what the assembly gave it: the rest of that stays, its variant and its detail too.
- **Another variant, or none, takes the place of the one that the assembly gave**, and is seen as `:make` would give it:
  its settings, its colours and what it hides. It is under the settings, as [for any
  variant](#with-settings-a-variant-or-a-file): those of the assembly go over it, and what is tried on them over both.
  What a variant that is placed cannot have, its zones among others, is said in the same findings, and only of those
  that the model wears.
- **A variant that is not there any more**, or that cannot be read, is said when a trial has it: the occurrence has the
  one of the assembly, and it is not forgotten. Typed, one that is not there is a wrong command, and one that cannot be
  read is an error, as for one that a script places.
- **The assembly does not follow.** Its script does not know of it: a cable that it hung at the height that it gave the
  lamp stays there. A piece that was put on a point stays where the point was.
- **The others stay as they are**, those of the same `:make` too, and still share their mesh. The one that is tried is
  another entry of [what it is made of](#what-it-is-made-of).
- **Nothing keeps it but the trial** of the window, [with the rest that is tried](changes.md#where-a-trial-is-kept): no variant and no
  export has it. `Keep beside its place` in the window, or [`ka place --setting`](cli.md#place), puts it [beside the place of the
  piece](#its-settings-and-its-variant), which the script does not have to say. For who wants it in the script, the window and
  `ka inspect` say the line to write, `lamp:make({ high = 4 }, { variant = "worn-2k4p" })`, and where. The value is that of
  the run: one that the assembly computes, as `s.high`, is to be put back by hand. So is the name before `:make`, which is
  that of the file, or of the part for a model that stays in its script. `ka export` refuses it, and says the line.
- **An occurrence inside another one** has its key as any, and both may be tried: the inner one is then that of the new
  outer one. One whose part another model gave back as it is takes the settings of the outer one.
- **A root that is not where it was**, as when a setting raises the whole piece, goes where the script would have put it.
- **[A movement](movements.md) of the assembly** takes it along as the others.
- It is made in the time, the memory and the triangles [of the run](#made-and-shown), and the model that has it is under
  the same limits.
- `make` is called once more, after the script gave its part. A piece that draws from `math.random` is then another one,
  and no other piece changes. `ka.random` gives the same.

**A change for all the occurrences of a source** is not a new place in `on`. A material wherever it is does
most of it, and the window [chooses them together](#in-the-window).

## Places given by hand

A loop places twelve crates, and one of them is to be 40 cm further. The script asks for a text beside it, in one line:

```lua
local crate = require("./crate.kasset")
return ka.model({
	version = 1,
	placed = "./yard.placed.toml",
	settings = { ka.whole("crates", 12, { min = 0, max = 40 }) },
	make = function(s)
		local things = { ka.part("slab", { ka.box(16, 0.1, 4) }) }
		for i = 1, s.crates do
			table.insert(things, crate:make():move(1.2 * i - 7.8, 0.05, 0):named("crate_" .. i))
		end
		return ka.part("yard", things)
	end,
})
```

and `yard.placed.toml` says what a hand did, a table for each piece:

```toml
version = 1

# Moved, and turned by 15 degrees.
[[placed]]
key = "yard/crate_7"
at = [1.0, 0.05, 0.3]
turn = 15
was = [0.6, 0.05, 0]

# Taken away.
[[placed]]
key = "yard/crate_9"
gone = true

# One more, on the second one.
[[placed]]
key = "yard/crate_k7m2"
model = "./crate.kasset"
at = [-5.4, 0.85, 0]

# Made with other settings, where the script puts it.
[[placed]]
key = "yard/lamp_2"
settings = { high = 4 }
was = [2, 0.05, 0]
```

**The places are put on once `make` has given its part**, by the [key](#the-key) of each piece. The script runs as
before and knows nothing of them: a cable that it hung on a lamp stays where it was. Then comes what is
[tried](#other-settings-tried-on-one) on a piece, over both: it stays where the hand put it.

| Key | |
|---|---|
| `version` | Of the file, once, at its top: 1. A later one is an error |
| `key` | The path of the piece from the root of the model, as `ka inspect` says it: `yard/crate_7`. Of one more, the path of what holds it, `/`, and a name of its own |
| `at` | Where its pivot is, in metres, in what holds it: `[x, y, z]`, as `:xyz` says it. Without it, a piece stays where the script puts it, and one more is where its model leaves it |
| `turn` | Degrees around the vertical of what holds it, the same way as `:turn("y", …)`, over the turn that the script gave: a crate that lies on its side stays on its side. Its pivot does not move |
| `was` | Where the script put it when it was moved, turned, taken away, or given `settings` or a `variant`. It changes nothing: it is there for Kassets to say when the script moves the piece afterwards, or gives its key to another one. Without it, nothing is said. It is where the script itself puts it, which no setting that the table keeps moves; one written where such a setting raised it is taken too |
| `gone` | `true`: the piece is not there. It goes with neither `at`, `turn` nor `model`. `settings` and `variant` change nothing beside it |
| `model` | One more piece: the path of its model from the folder of the script, with its extension. A `.kasset`, as `require` takes it, or a `.glb`, a `.gltf` or a `.fbx`, as `ka.file` does |
| `settings`, `variant` | Those of its model, written as for `:make`: `settings = { wide = 0.5 }`, `variant = "worn-2k4p"`. Without `model`, they are for the piece that the script places: see [below](#its-settings-and-its-variant). A setting that the model does not have, or a value that it does not take, is no error here as it is with `:make`: it is said, and the nearest value is used |
| `label`, `id` | With `model` only: those of `:named` |
| `meant` | What it is right that the piece goes through or is in the way of, by the paths that the warnings say: `["yard/slab"]`, or `["yard/gate/leaf"]` for the leaf of a gate that opens. `["air"]` when it is right that it touches nothing. It changes nothing in the model, nor in the number of an export once the piece has its table: see [what a piece meets](#what-a-piece-put-by-hand-meets). `ka place --meant` writes it |

**What a hand can move is an occurrence**: a piece that `:make` gave and that the script placed, from `require` or from
`ka.file`, in a loop or not, in a group or not.

- **The others keep all they have**: their places, their keys and their identities. Of three pieces called `crate`, when the
  first is taken away the two others are still `crate#2` and `crate#3`. One that is taken away keeps [its
  identity](#the-identity): one more piece that would have it is refused, as an engine would take it for the first.
- **A piece that is moved is the same one**: its key, its source, its label, the changes that a variant has on it and what
  an engine attached to it.
- **What [holds two parts](fixings.md#the-place-from-each-side) stays where the script put it**: a fixing holds a piece that
  was moved as long as its point is on it. Farther, it is left out, and it is a warning. It goes with a piece that is taken away, and it is said when the other part is
  still there.
- **Those that are added come after those of the script**, in the order of the file. Give each a name that nothing had, and
  that no loop will give: four letters or digits of chance, as `crate_k7m2`, and not `crate_13`.
- **Those of one model, with the same settings, variant and detail, are made once** and are the same. Two calls of `:make`
  are not, when the model calls `math.random`: give each a seed of its own, by a setting.
- **A model that is placed brings its own places.** A town that places the yard has its crates where the hand put them. The
  file of the town cannot move them: they are of the yard, and are moved in the file of the yard.
- **A piece that has an `at` stays there while a [movement](movements.md) of its script would move it**: `crate_2 is placed by
  hand and does not go along the movement "push" any more: the script moves it` is a warning, which `meant = ["push"]`
  accepts. So is it of a crate on a turntable, which still turns, on the spot. One that the script only turns, as a door on
  its hinge, is where it would be: nothing is said of it.
- **All the variants of a model have the same places**, and so have all its settings. A piece that a setting takes away takes
  its place with it, in silence, and both come back together.
- **A model that is placed brings its own settings too**, those that its own file keeps: a town does not change the lamp of
  its yard.
- **It is a file of the script**: any name that ends with `.placed.toml`, in the project, 1 MiB and 10,000 pieces at
  most. A link leads to a file of such a name too. It is watched, it is among the `sources` of [an
  export](scripts.md#an-export-and-what-it-was-made-from), which is out of date when it changes, and it moves with its
  script.
- [`ka place`](cli.md#place) writes it, a piece or several at once with what stands on them, and so does [a hand on the
  picture](window.md#placing-the-pieces-by-hand). Whoever types it does too: each keeps what the
  others wrote. A piece that a gesture brings back where its script puts it, and as turned, loses its table, unless that
  one says something else, as `settings`, `variant`, the path of a thing in `meant`, a key that is not known or a comment:
  it then stays, without a place, and with `turn = 0` when it needs it to be read. A movement goes out of its `meant`: the
  piece goes along it again. The tables are
  put in the order of their keys. Two branches that move two pieces merge without a conflict when each piece has a table, or
  when another table is between the two that are new; two new ones side by side conflict, and both are kept: the marks of
  Git go, and each has its own line `[[placed]]`, which the two sides may have had in common. Until then, the line of the
  conflict is said.
- **A text that something else changed meanwhile is not written over**, and it is said; the window [joins
  both](window.md#placing-the-pieces-by-hand), piece by piece. Only two that are written in the very same instant are not
  told apart: the last one stays.

**What does not go is a warning**, one for each, with its line, `yard.placed.toml:3`, and the rest is put on. The first 100
of a text are said, then how many more there are: `and 50 more: only the first 100 are said`. When a run makes the model
several times, that is the most that one of them had.

| Said | When |
|---|---|
| `"yard/crate_13" is not there with the settings that yard.kasset writes: this place waits for it` | Every setting is as the script writes it, in the fine detail, and there is no such piece. With another setting, nothing is said: it may be the setting that takes it away |
| `slab is drawn by yard.kasset, not placed` | `ka.part` made it. The lines of the script say where it is |
| `door is in shed.kasset: open it to move it there` | It is inside another model |
| `door is in shed, a model that stays in yard.kasset, so you write its place yourself: …` | That model is made in the script itself. No command writes its places: it says the line of its `ka.model` and the file |
| `"shed" is a model that is placed: a piece is added beside it, or in its own places` | One more piece whose key says that a placed model holds it, or one that was put down by hand |
| `with these settings, a part of yard.kasset has the key "yard/crate_13": this piece is left out, and needs another key` | One more piece, when a setting that is not as the script writes it, or the light detail, gives its key to a part of the script. It is no error then: the model would fail for a value that whoever put the piece down may never have seen. It is said, where a piece that is not there is not: no value should take a piece away unseen |
| `yard.kasset moved crate_7 since: it stays where it was put by hand` | The table has `at`, and its `was` is a millimetre or more from where the script puts it now, with every setting as it writes it |
| `yard.kasset moved crate_9 since it was taken away: it may be another piece` | The same with `gone`: a loop that starts sooner, or one more piece of that name before it, gives its key to another one, which is then the one that is not there |
| `yard.kasset moved crate_7 since it was turned by hand: it may be another piece` | The same with `turn` and no `at` |
| `yard.kasset moved lamp_2 since it was changed by hand: it may be another piece` | The same with `settings` or `variant` alone: a script that exchanges two names gives what was kept to the other piece |
| `` `at` holds what is not a number, so this table changes nothing `` | So it is for a number farther than 1,000 km, for `gone` with a place, and for a second table of one key |
| `"onto" is not known here, so it is kept and changes nothing` | A key that this version does not know. The rest of the table is put on |
| `` `meant` is not a list of paths, as ["yard/slab"], so it changes nothing `` | So it is for an empty list. The rest of the table is put on. With `gone`, `meant` changes nothing and is not said: it is there for when the piece comes back |
| `` `settings` is for a piece that is there: with `gone`, it changes nothing `` | So it is for `variant`. The piece stays away |
| `` `label` goes with `model`: on a piece that the script places, it changes nothing `` | So it is for `id`. The rest of the table is put on |
| `lamp_2: the setting "high" is 9: from 2 to 6 is asked for. 6 is used` | A value that its model does not take. So it is for a setting that it does not have, `lamp_2: there is no setting "wide"`, which is left out: `ka validate` ends it with `ka place yard.kasset yard/lamp_2 --setting wide= takes it out`, or with `Take it out of the text` for a name that has a `=` |
| `lamp_2: it has no variant, as in the assembly: …` | A variant that is not there, or that cannot be read, with why. When the script gives one, `its variant is the one of the assembly` |
| `` `variant` is neither a name nor false, so it changes nothing `` | Without `model`. The rest of the table is put on |

The same gesture again writes where the script puts the piece now, in `was`, and it is not said any more: `ka place
yard.kasset yard/crate_9 --away`. When it is another piece, `--as-script` gives it back. `--at` and `--turn` of several that
are there already write nothing: name one alone.

**When no script asks for the file**, `ka validate` and the window say it once: `yard.placed.toml is beside it, and
yard.kasset does not ask for it: write placed = "./yard.placed.toml" in its ka.model`. So it is when Git brings back a
script of before that line. It is looked for beside the script, under its name, and nothing is said when any script of the
project writes a path that leads to it.

**It is an error**, as with `require`, when the file is not there or is not TOML (Git may have it; without the line `placed`,
each piece is where the script puts it: `"./yard.placed.toml": the file is not found. Take the line placed out of the script
when no piece is placed any more, or bring the file back`. The text of another model, that another script asks for or that
has its name, is never proposed in its place), when a model or a variant that it puts
down is not there, when a model fails with the settings that are kept, which are named after what it says,
`too high to stand (with the settings of yard.placed.toml:3)`, when a model would hold itself, when two parts would have one [identity](#the-identity), and when one more
piece has the key of a part of the script, with every setting as it writes it:
`yard.placed.toml:14: "yard/crate_2" is given at yard.kasset:9 too: one of them needs another key`.

**A model that a hand put down and that is renamed since** is looked for under its old name, and no command writes the new one:
`"./block.kasset": the file is not found. If it was renamed, change the line model = "./block.kasset" in yard.placed.toml: yard.kasset requires "./box.kasset"`.
The name at the end is one that the script requires now, when it is near. The only one that it requires may be another
model, and is asked: `… in yard.placed.toml. yard.kasset requires only "./box.kasset": is it that one?`. Else it is a
file of that folder whose name is near, as for a slip: `… in yard.placed.toml: "blok.kasset"?`.

`ka inspect` lists [what is placed by hand](cli.md#inspect), and where the script puts each.

### Its settings and its variant

`settings` and `variant` without `model` are for the piece that the script places under that key, with `at` and `turn` or
without.

- **What the script gives comes first, then what the text says**, one setting at a time, then what is
  [tried](#other-settings-tried-on-one). All of them go over the variant, whichever of the three gave it: `variant = "tall-2k4p"`
  changes no height where the script gives `high`. `variant` takes the place of that of the script, and `variant = false` is
  none, as in [a trial](changes.md).
- **`detail` is no setting there**: without `model`, the piece keeps the detail that the script gives it.
- **The piece is made again as a trial makes it**, before the places are put on: by its own script, under the same key, label
  and identity, and the others of the same `:make` stay as they are. Without `at`, it is where the script puts it.
- **What the assembly computed from it does not follow**: a cable that the script hung at the height that it gave the lamp
  stays there, and so does what stands on a crate that is made higher.
- **What the model does not take is a warning**, and the rest is put on: a setting that it does not have any more, a value
  that is out of its range or of another kind, whose nearest is used, and a variant that is not there, in whose place the
  piece has that of the script. The other settings stay.
- **They are in what an export and a build make**, as the places are.
- A piece that has a table is judged by `ka validate` as one that a hand put, [where it is](#what-a-piece-put-by-hand-meets).

`Keep beside its place`, in [the window](window.md#trying-other-settings-on-one), writes there what is tried, and so does
`ka place yard.kasset yard/lamp_2 --setting high=4 --variant worn-2k4p`. The piece stays where it is seen: when a setting moves
its root, `at` is written again with it. `was` is where the script itself puts it, with a place or without. Typed by hand, `at` is where its pivot is, whatever the settings. `--as-script` takes
the whole table back, and `--setting high=` that setting alone.

### What a piece put by hand meets

`ka validate` says what a hand did not see, and so does [the window](window.md#what-a-placed-piece-meets) once the hand lets
go. These are warnings, never errors: the piece stays where it was put.

| Said | When |
|---|---|
| `crate_7 goes through "yard/shed" by 240 mm` | Some of its triangles go through those of the shed, or it is whole inside a full shape |
| `crate_9 touches nothing: 800 mm over "yard/slab"` | Nothing at all is 5 mm away or less, nor is the ground. The nearest is named, with how high the piece is `over` it or `under` it, along the vertical. When none of the piece is over nor under any of it: `300 mm beside "yard/shed"`, then `and 400 mm over it` when it is higher too, or lower. `800 mm over the ground` when the ground is nearer, and the piece is not over that thing. Of a piece that is alone in its model, nothing is said, nor of one that [a fixing](fixings.md) holds to another thing, which may be 10 mm away. Of one that a hand moved off a fixing, the sentence of the fixing says it, in the same words: `…, or put it back. It touches nothing there: 800 mm over "yard/slab"`. One that stayed while a hand moved what it was fixed to, as a crate whose table went, is said alone, and so is the piece that the point is in |
| `crate_3 is in the way of "yard/gate/leaf", from 0.6 s of open` | It stands where [a movement](movements.md) moves a part: the part that comes first is named, and when it comes, to a tenth of a second from the start |
| `box_rd78 stands on "yard/cart", which the movement "roll" takes away from under it from 0.7 s: put it in the model of what carries it` | At rest, it stands on parts that a movement of the script moves, and it does not go along it: from that moment, to a tenth of a second, none of them is under the middle of its foot any more. What rises under it still holds it up. It stands on what looks up within 5 mm under that middle, by the boxes of the parts, and on what its faces rest on there, or go into from above, as the deck of a cart with a high back, or a hoist that it is sunk in: a slope, or two carts with that middle over the gap between them, are not seen, and a table over a hatch, with its legs on the ground, is said when the hatch slides. What does not move with the movement holds it up all along. What the script itself puts so, and a hand did not move, is not said. A movement longer than 10 s is looked at 100 times, and its moment is said to a second, or coarser when it is longer than 100 s. It is `out_of_motion`, and `meant` takes the movement |
| `box_rd78 stands on "yard/turntable", which the movement "turn" moves under it from 0.1 s: put it in the model of what carries it` | The same, of parts that stay under the middle of its foot, as a floor that turns, or a cart that moves less than it is long: the point of them under that middle goes by more than 5 mm, on all of those that still hold it up |

- **Only the pieces of the text are judged**, each against all the rest: the parts that are drawn, the other pieces, and
  those that a hand put too. Two of them that meet are said once. What the script places is not judged: shapes that go into
  each other are how most models are made.
- **A piece is only told of what its new place adds**: what its script has it go through as deep, leaves as high over
  nothing, or puts in the way of a movement is not said. So a crate that its script sinks in the floor by 10 mm is turned, or
  pushed along a wall, without a word, and is said once it is more than 5 mm deeper. Of a piece of so many triangles that
  its depth would take too long, the hulls of the two are compared instead, along the axes of each and skin by skin: it is
  said without its depth once one is more than 5 mm deeper. A hollow in one skin is full there, as under a tent of one
  piece of cloth, so what a hand pushes into it may not be said; a hollow between skins, as between the boards of a
  shelf, is not. Both of the two that meet are compared
  where the script puts them: a crate that stays while the table under it goes is said to hang. A piece whose settings
  or variant are kept is compared with itself as it is made now, where the script puts it: what a setting alone adds,
  as a leaf that it lifts into a wall, is not said, as the model without it would take another run. Of one more piece, what
  another one of the same model, with the same settings, does by the script in the same thing is not said either, but it is
  told that it touches nothing. What was taken away is not looked at: what it left over nothing is said by
  [`ka place`](cli.md#place), when it goes. A piece that its script puts in the way of a part that moves, and that a
  hand moved, is said in its way once that part comes to it sooner by more than 100 mm, along the way of its point that
  goes the farthest: a lintel over a gate that goes up is pushed aside, or lowered by 20 mm, without a word, and is said
  lowered by 300 mm. What another part or another movement meets of it is said as soon as it is there.
- **A piece is judged whole, and so is what it meets**: a shed is `yard/shed`, whatever it holds, and a part that the
  script draws is itself.
- **The ground is y = 0, and the lowest point of the model too, which no hand lowers.** A piece whose lowest point is there,
  within 5 mm, touches something, though the script draws no floor. The second one is where the window lets a piece fall,
  in a pit or beside a quay. That a piece goes under the ground is not said. What hangs is no ground: that lowest point
  is of all but the ropes, and a crate put down beside a quay does not land where a mooring line sags. In a model that has
  a cellar, it is the floor of the cellar: a piece dragged past the walls lands as deep, and one that stands at y = 0
  touches the ground all the same.
- **5 mm are let through**, along each axis of the piece: a crate put against a wall, or 3 mm in it, goes through nothing.
  So does a lid on its box, or a ring around its post. A piece that goes into several hollows at once, as a table whose legs
  fill four holes, is looked at whole: it may be said though each leg fits, when it is exact or less than 5 mm too large.
- **How deep is the shortest way that takes the piece out**: along the axes of the piece or of what it goes through, or
  across a corner. A lamp that is 40 mm in one of the walls of a yard is said by 40 mm, whether the walls are one part or
  not. When there are too many triangles to find it, no length is said: `crate_7 goes through "yard/shed"`.
- **A crate in a shed goes through nothing**, though it is in its box. Inside is told by a skin that is closed, one whose
  edges all have a face on each side. In a shape that is open, a piece that crosses no triangle goes through nothing: how far
  it is from the shape is judged, as anywhere else.
- **The model is judged as its script is written**: with no other setting and no variant, at rest, then on the way of each
  movement.
- **The movements are those of the script, and those of each model that it places**, wherever it is and in whatever holds it.
  Such a model is run alone, with the settings that it is placed with, once however many times it is placed, as [the build for
  an engine](engine.md) does. What a movement does to the root of such a model is left out, as there. A model that gives back
  that of another one, and has no movement itself, has those of the other one here, where a build has none. When both have
  some, those of the other one are not looked at.
- **What moves is a part with all it holds**, and what a hand put is looked at where it is at rest. One warning for a piece
  and a movement. What the piece goes through before the movement is said once, by `goes through`: of the part that moves
  alone, so a crate in the post of a gate is still said to be in the way of its leaf. When a model moves a part of one that
  it places, and both movements have one name, each warning ends with whose it is: `, a movement of "yard/gate"`.
- **All the way is looked at, and not the noted moments alone**: a box around what is between two of them first, then the
  shapes, at moments between which no point goes farther than 10 mm. The same 5 mm are let through. So what goes 10 mm deep
  or more is always seen; between 5 and 10 mm, it may not be, as two thin sheets that pass flat through each other.
- **A movement that cannot be noted alone is said**, `not_tried`, once for a model: `the movements of "yard/gate" are not
  looked at: a model that stays in the script of another one is not run alone. Give it a script of its own`. So it is for one
  that is [refused](movements.md#what-is-refused), and for a model whose parts, made alone, are not those that are placed.
  No other movement is begun once they have taken a minute in all, and the one that is noted then ends in [its own
  time](movements.md#how-the-places-are-noted). The models that are left are said together, with their number. So are the
  movements whose places cannot be followed, as numbers that are too large.
- **Left out**: two movements at once, which have no common clock; what a movement does to the pieces that it moves itself, or
  that are in what it moves; and what it does to what the script places.
- A model that takes too long to look at has a warning, `not_read`, that says how many of the pieces were looked at where they
  are, and how many on the way of what moves. The shape of a part that moves is made once for all the places of its model, and
  what is far from the triangles of a piece costs nearly nothing. Where some of them are near, the lighter of the two shapes
  is copied at each moment that is looked at: a piece and a part that moves that are both of many thousands of triangles,
  near each other for long, may take all the time.

`meant` in the table of a piece says that it is right so, and it is not said again. `It is right so`, in the window, writes it,
and so does [`ka place --meant`](cli.md#place), whose command ends each of these warnings of `ka validate`:
`crate_7 goes through "yard/shed" by 240 mm. If it is right so: ka place yard.kasset yard/crate_7 --meant yard/shed`.
`--not-meant` takes it back. A piece of the script that has no table gets one that moves nothing, `turn = 0`,
and is judged from then on, as any other, until `--as-script` takes the table away:

```toml
[[placed]]
key = "yard/post_k7m2"
model = "./post.kasset"
at = [2, -0.4, 0]
meant = ["yard/slab"]
```

It takes the paths that the warnings say, to the letter: `"yard/gate"` is not its leaf, and is said to change nothing beside
the path that is met. Between two pieces that a hand put, one of them is enough. A name
that has no effect any more is said, on the line of its table: `` `meant` names "yard/slab", which post_k7m2 neither goes
through nor is in the way of: it changes nothing ``, and a movement that it goes along: `` `meant` names the movement
"roll", which rider goes along: it changes nothing ``. It is not said of what a movement that is not looked at may move.

## What a script says it is

```lua
return ka.model({ version = 1, kind = "assembly", make = make })
```

**`"assembly"` places other models and draws nothing itself. `"asset"` draws, and places no other model.** It is an
intention, so it is checked: a wheel whose shape was copied into the trolley instead of placed is found.

- **It may be left out.** A script that says nothing is judged by nothing, and the window finds what it is from what
  it places. One that draws and places, a table with its chairs, is right: it says no kind.
- **A script that is not what it says has an error**, `wrong_kind`, in [`ka validate`](cli.md#validate), its JSON and
  the window, on the line of its `ka.model`: the author wrote the word for that, as a limit of the project. It names
  the first part that is drawn, or the first model that is placed, and how many they are:
  `the model is said to be an assembly, and draws 2 parts itself, "trolley/deck" first: an assembly places models and draws nothing`.
- **What is drawn is a part that shows a triangle, outside every occurrence**: none of the sources around it is
  another model. What a helper draws for the script, a module that gives no model, is of the script. A group, a
  point, a volume, and a part whose shapes have no triangle are not drawn: an assembly has them.
- **What is placed is an occurrence that the model places itself**, as [the list of the
  window](window.md#the-models-that-place-others) says it: one of another script, one that stays in the script and is
  made there with `:make`, and a file of `ka.file`. A copy of an occurrence is one still. The part that `make` gives
  back as it is from another model places nothing.
- An assembly that places nothing with some settings, or an asset that draws nothing, is right.
- It is judged with each setting and variant that [`ka validate`](cli.md#validate) tries, which says it with them.
- **It changes nothing in the list of the window**, which folds the [pieces of an
  object](window.md#the-objects-and-their-pieces) from what it places. The word is known [with the
  thumbnail](thumbnails.md#what-a-script-places), as what it places is: nothing reads it in the text.
- `ka inspect` gives it in `kind`, and [`ka search`](cli.md#search) in `kinds`. `ka api` has the two words, and
  [`ka new`](cli.md#new) writes `kind = "asset"`.
- **It changes no export**: what is written follows the shapes and the occurrences alone. A wrong word never loses
  anything.

**`standalone = true` says that a model is of use alone, though others place it**: a chair that is also in a room.

```lua
return ka.model({ version = 1, standalone = true, make = make })
```

- It is `true` or `false`, and `false` when nothing is said. Another value is an error, on the line of the `ka.model`.
- It goes with either kind, or with none, and is not checked: only the author knows it. It is of the model that says
  it, not of those that place it, and a variant says what its model says.
- It changes nothing of what is made: not a byte of a file, not a picture.
- It is known [with the thumbnail](thumbnails.md#what-a-script-places) too. `ka inspect` and
  [`ka search`](cli.md#search) say it, in the text and in `standalone`, and `ka api` has it.

Left out: a list of kinds for an engine, or that a project defines; a kind for a file that is no script; a limit by
kind.

## With settings, a variant, or a file

**Settings** are those of `:make`. Each other set of them is another mesh: 40 lamps of 40 heights
share nothing. The budget shows it.

**A variant** is a second argument, as a setting may already be called `variant`:
`chair:make({ width = 0.62 }, { variant = "meeting-room-4k2p" })`.

- It is named by its file without `.toml`, which a rename of the variant
  [does not change](variants.md#the-name-of-the-file). The first argument comes over its settings.
- Its changes are the occurrence *as it is opened*. What is changed on the assembly goes over them all, and
  `"as opened"` there gives the look of the variant.
- Only a variant of that script is taken. The errors:
  `chair.kasset has no variant "meeting": "meeting-room-4k2p"?`, and
  `this model has no variant: only the one that a script gives back has some`.
- What the script does not take of it is a finding, as [in any variant](scripts.md#the-settings-in-a-file). A change
  whose part is not there with these settings is silent: it sleeps.
- **Its zones are not put on**, and it is said: they belong to the shape of the model it was made on.
- **A picture out of the project is not worn**, and it is said. The changes of a trial may have one, but a script
  reaches nothing out of its project, by a variant either. One that is not there is waited for.
- What it hides is hidden, and the assembly does not show it again: `hidden` has no "as opened".
- Its [layers](changes.md#the-layers) are under those of the assembly, which does not change them.
- [`ka validate`](cli.md) judges the model as its script gives it, without what a variant puts on: its textures count in
  what `ka inspect` and an export say.
- A variant of an assembly may be placed too. It goes over those that the assembly places.
- It gives no shape: two occurrences with the same values share their meshes, whatever variant each one wears.

**A file** is a source without settings:
`ka.file("./bench.glb"):make():named("bench_door")`.

- `ka.file` gives a model, so that `:make`, its variant and all the rest are the same words.
  `:make({ width = 1 })` is an error: `bench.glb is a file: it has no settings`.
- Its part is the one at its root, or a part of the name of the file that holds them when there are several.
  Under it are the parts of the file, by [the paths](changes.md#on-the-place) it has alone, with their ranks:
  a node that is hidden counts, as it does when the file is opened.
- A node farther than 1,000 km from what holds it, or stretched more than a million times, is refused:
  `bench.glb: the part "leg" is too far, or is no place`.
- It has the size that the project [corrected](kassets-toml.md#scale).
- Its materials are named after it, always: `wood (bench)`. Kassets cannot ask for another name in a file, and
  one that depends on what is already there would not last. Two of one name in the file keep its order:
  `wood (bench)` and `wood (bench)#2`. Two files of one name in two folders are ranked in the order they are
  placed.
- **An export of a script is refused**, when its [record](scripts.md#an-export-and-what-it-was-made-from) says
  so: `chair.glb is an export of chair.kasset: ask for it with require("./chair.kasset")`. It could be late, or hide a
  circle.
- Its path is written as one of `require`, with its extension: `.glb`, `.gltf` or `.fbx`. It stays in the project,
  and one that is not there says the near one: `"./bnch.glb": the file is not found: "bench.glb"?`.
- It is read once in a run, however many times it is placed, and its occurrences share its meshes, as do
  its nodes that share one. Its [variants](variants.md) are taken by `:make({}, { variant = "red-1a2b" })`, as
  those of a script. Their paths and the keys of their materials are those of the file alone: `wood#2`, `legs`
  for a file of several roots.
- Its pictures are those that it holds, and those of the project that the reader finds: none from elsewhere.

Left out: `require("./bench.glb")`, which the types of an editor could not tell from a script.

**A movement stays that of its piece**: an assembly does not copy [the movements](movements.md) of what it places. Its
own settings may move them, given to `:make`, and it declares its own.

## Repeating with a chance

`math.random` stays as it is: a line of numbers, the same at each run, where one call more moves all those
that follow. What it does not give is a number that belongs to a name. **`ka.random(seed, name, min, max)`**
gives one from `min` up to `max`, which is never reached. The same four give the same number, on every
machine, however many others are asked for.

```lua
--!strict
-- library.kasset: a shelf with books. It runs today, beside docs/scripts/shelf.kasset.
local shelf = require("./shelf.kasset")

local red = ka.material("cover_red", { tint = "#8c2f2b" })
local book = ka.model({
	version = 1,
	settings = { ka.length("thick", 0.03, { min = 0.01, max = 0.04 }) },
	make = function(s)
		local block = ka.box(s.thick, 0.21, 0.14, { round = 0.001 }):move(0, 0.105, 0)
		return ka.part("book", { block:paint(red) })
	end,
})

return ka.model({
	version = 1,
	settings = { ka.whole("books", 12, { min = 0, max = 18 }), ka.whole("seed", 1, { min = 0, max = 9999 }) },
	make = function(s)
		local things = { shelf:make():named("shelf") }
		for i = 1, s.books do
			local key = "book_" .. i
			-- 2, 3 or 4 cm: three meshes, for all the books.
			local one = book:make({ thick = math.floor(ka.random(s.seed, key .. " thick", 2, 5)) / 100 })
			-- On the lowest board, each in its own room of 43 mm.
			table.insert(things, one:move(0.043 * (i - 1) - 0.3655, 0.071, 0.02):named(key))
		end
		return ka.part("library", things)
	end,
})
```

- **The seed is a setting of the script**: it is seen, dragged, and kept in a variant.
- **One more, or one less, changes no other**: neither its thickness nor its place, as each has its own room.
  If each were put against the one before, the places after it would follow, and nothing else.
- **How it is found is part of `version = 1`**: the first 53 bits of the SHA-256 of `<seed>`, a line end and
  the name, as a share of 1. [The whole rule](scripts.md#a-number-of-chance) has numbers to check it. The name
  has 300 letters at most. The seed is a whole number from 0 to 2^53 - 1.
  Errors: `the seed of ka.random is 1.5: a whole number is asked for`,
  `ka.random goes from 5 to 2: "min" is the smallest`.

Left out: `ka.random(seed)`, which would be a line of numbers too, `ka.scatter`, `ka.row` and the like. A
repeat is a `for`.

## Points, pivots, what comes off, volumes

- **Points** exist: `ka.point("light")`, moved with what holds it, under a path that lasts.
- **The pivot of a part is the origin it was made around**, and `:move` on the part takes it along. A shape
  that is moved inside its part leaves the pivot behind.
- **A piece is placed on a point of another one** with `:point` and `:onto`: [a piece on a
  point](scripts.md#a-piece-on-a-point). It stays an occurrence, and its key does not change.
- **Both are seen in the window**, over the picture, [when it is asked](window.md#points-and-pivots).
- **What comes off is a part with a name**, as `head` above: it has its node, its pivot, and what it holds.
  Kassets does not mark it: which parts come off is a rule of the game, and a list of names there says it.
- **A volume** is a shape that is carried and not drawn: `ka.volume(name, shape)` gives a point, placed as a point
  is, that carries the shape as it was given, in its own space. A shape is what `ka.box`, `ka.turned`, `ka.swept`,
  `ka.extruded` and `ka.skin` give, [cut](scripts.md#a-cut) or not, moved, turned, mirrored, bent or divided as any.
  Given three lengths, `ka.volume(name, width, height, depth)`, it is a box around its pivot and along its axes, as
  before. A part holds as many as it needs: a hook, a bench, a part with a hole have several, or a simpler one.
  - It is in no budget of triangles, textures or size of the model, has no material, takes no room in the size of the
    model and is in no picture: the thumbnail, the shadows, the framing, the densities of `ka validate` and every
    judgment of the meshes pass it by. Its shape is still made, and taken from what a script may make, as a mesh is:
    a loop of volumes is refused as a loop of parts is. It is a part among the [`parts`](kassets-toml.md#limits), as
    a point is.
  - An occurrence that carries one turns it with it. In a mirror, its triangles still look out. A flat or open shape
    is a volume too: nothing judges whether it is closed.
  - Its size is that of the file once [the project corrected it](kassets-toml.md#scale), and follows the size of what
    holds it. `ka inspect` says each one, with its size, that of the box around another shape, its triangles and its
    corners. The window [draws its outline](window.md#points-and-pivots) with the points.
  - It has no meaning: what it is for is a rule of the game or of the engine.
- **A point and a volume may say what they are for**, in a word of the project:
  `ka.point("light", { role = "socket" })`. Kassets reads no meaning in it. [The build for an engine](engine.md) and
  `ka inspect --json` say it, and it changes no other file.

### The convex form

`ka.volume(name, shape, { convex = true })` carries the convex form around the shape in place of the shape: the
smallest that holds all its points, whatever the shape is, open or with hollows. A tank, a slope or a rounded hull
needs few faces around it, and an engine that asks for a convex shape refuses the others, or makes its own out of it.

- **It is a volume as any other**: carried and not drawn, in no budget, turned and mirrored with its part, its triangles
  looking out. It is written as a volume is, a plain mesh [when the project says so](kassets-toml.md#export), whose
  normals are those of its faces. Nothing in the file says it is convex: an engine sees it.
- **255 corners at most**, the most that an engine usually takes. More is an error that says how many there are:
  `the convex form of the volume "hull" has 400 corners, and an engine takes 255 at most: give the shape fewer sides`.
- **A face that is flat makes no corner in its middle**: a box is 8 corners however it was divided or turned. The
  points are put on a grid of 2^24 steps from the pivot to the farthest coordinate of the shape, as many as an `f32`
  tells apart there, and a point 64 steps from the form or nearer is on it: 4 to 8 millionths of that coordinate, 4 to
  8 µm for a shape that reaches 1 m from its pivot. A corner that is 8 steps from the form of the others or nearer is
  on an edge or a face, where a rounding moved it, and is taken away. A point of the shape is outside the form by 73
  steps at most. A shape that thin is flat, and a flat shape has no convex form: `the volume "flat" is flat, or nearly:
  it has no convex form`.
- **The same shape gives the same bytes**, on every machine and whatever order its points come in: on the grid, the
  side of a face that a point is on is found exactly, with whole numbers.
- **It is for a shape**: with three lengths, `convex` is an error, as a box is convex already. Cutting a shape with
  hollows into several convex ones is the work of several volumes.

## What the files hold

**Nodes that share a mesh, in both formats.** Both writers do so already.

| | GLB | FBX |
|---|---|---|
| Mesh | One for a source, its settings and its materials. [Several nodes may use it](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html) | One `Geometry`, linked to several `Model` |
| Occurrence | A node with its parts under it | A `Model`, a `Null` when it only holds others |
| Key | The name of the node. The path is that of the tree | The same |
| Point | A node without a mesh | A `Null` |
| Pivot | The origin of the node | The same |
| Volume | A point, with `kassets_volume = [w, h, d]` in its `extras`, for a box. Another shape is a point with its name alone | A `Null`, with a property `KassetsVolume` of three numbers, in centimetres, for a box. Another shape is a `Null` with its name alone |
| Volume, with [`volumes = "meshes"`](kassets-toml.md#export) | A node with a plain mesh, without a material, and `kassets_volume = true` in its `extras` | An object with a plain mesh, without a material, and a property `KassetsVolume` that is a switch, on |
| Lost | The labels, the source, the settings, the layers | The same, and [what an FBX always loses](scripts.md#what-an-fbx-asks) |

- **What shows nothing in the file of another tool is left out**, and a volume on it with it: only a file of
  Kassets has points.
- **A volume that is a mesh is read again as a volume** by Kassets, whoever kept the mark: its mesh is no mesh of the
  model, and it is not drawn. It is read and bounded as any mesh first: the mark only says what it is. A mark that is
  not a switch that is on, or one on a mesh that holds others, is a finding, and the mesh is drawn. Any other tool
  passes over the mark, and reads a plain mesh: an engine without a rule for its name draws it.
- **Without the line, as before**: a box is a point with its sides, which only Kassets reads, and another shape is a
  point with its name alone. It is said once, as what is lost is: `a volume that is not a box is written as its name
  alone`. Nothing more is drawn by another tool. With the line, a box is a mesh of its twelve triangles too.
- **What is lost is said**, a sentence each. `ka export`, and `ka inspect --variant` before it, say
  `the labels are not written: the parts go by their names`: once for a model, and only when a part that is written has
  one. The window says it too, before an export and after it. The source and the settings are not said.
- **Names are not made unique.** `lamp_1` is there twice in the street. Writing the path as the name would
  lose the tree when it is read again. A tool may find one by its name alone, or rename the second.

**Why not `EXT_mesh_gpu_instancing`.**
[It](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Vendor/EXT_mesh_gpu_instancing) writes one
node with a list of places. An occurrence there has no name, no part under it and no material of its own: all
that this page is about. Its text asks for it to be declared as required: a reader that does not know it, as
Kassets today, then refuses the file.

| Program | What its documents say |
|---|---|
| Any reader of glTF | Several nodes may use one mesh: it is in the specification itself. The extension is a choice |
| Blender | [Reads the extension](https://docs.blender.org/manual/en/latest/addons/scene_gltf2.html) as objects that share a mesh. Writes it when asked, for meshes that hold nothing |
| three.js; glTFast, for Unity | [Read](https://threejs.org/docs/pages/GLTFLoader.html) the extension; [so does the other](https://docs.unity3d.com/Packages/com.unity.cloud.gltfast@6.10/manual/features.html), which does not list it among what it writes |
| Godot | The extension [is asked for](https://github.com/godotengine/godot-proposals/issues/8787): still open in December 2026 |
| Unreal, and every reader of FBX | No document was found that says it: to be measured |

## Two budgets

- **Drawn**: each mesh as many times as it is shown. It is `triangles`.
- **Unique**: each mesh once, as the file and the memory hold it. It is `unique_triangles`, with `meshes`,
  their number. `memory_bytes` already counts so.

In text, with invented numbers: `triangles  2,140 drawn, 214 unique, in 2 meshes`. When nothing is shared, one
number says both: `triangles  2,140, in 20 meshes`.

- **`ka inspect`, `ka validate`** have [the two fields](cli.md#inspect-1) beside `triangles`, for a file too. With
  `--variant`, those of `ka inspect` are of the file to be written.
- **A mesh that no part shows** is in neither: a file that Kassets writes does not hold it.
- **`[limits]`** has [a line `unique_triangles`](kassets-toml.md#limits) beside `triangles`, which judges as before.
- **The window** says for [each source](window.md#the-occurrences-of-an-assembly) what one occurrence is and what all of
  them are, and [the two numbers](window.md#what-there-is-to-know) under the whole model, each red over its own limit.

## What it is made of

`ka inspect --json` has [one list, `sources`](cli.md#inspect-1). The lamps of the street are its third entry, after
the street and the row:

```json
{ "key": "street:lamp", "label": "lamp", "script": "street.kasset", "line": 5, "settings": {}, "variant": null, "file": null, "by": 1, "occurrences": 10, "other_settings": [] }
```

- **One entry for each way a source was asked for**, in the order of the parts. The first is the script itself, with
  the settings that the command or the variant gave it.
- **`key` and `label`** are those of [its configuration](#the-configuration): the entries of one model that have one key are
  one source, asked for in several ways, and the window shows them so. What a light model places is light, and is another
  entry than the same in a fine one.
- **`settings` are those that were given**: what is written between the braces of `:make`, once checked, whatever the
  order. One that says the same as its script was given too: `chair:make()` and `chair:make({ arms = true })` are two
  entries, of one key and one mesh. `detail` is among them when it is written there.
- **`variant`** is the one that was given, by its file, or `null`. Its settings are not among `settings`: they are in
  that file. The same source under another variant is another entry.
- **`other_settings`** are those that were not given, in the order of its script, with the values it was made with
  and where each comes from: `variant` or `script`. A value that was given beside a variant comes over it, and is
  in `settings`. That a value given by an assembly was computed from one of its own settings is not said: the line
  that placed it says it. A tray placed with `{ width = 1.2 }` says its length there.
- **`line`** is that of a model that stays in its script, and `null` for the one that a script gives back.
- **`by`** is the entry that asked for it: the one whose part holds it, the first one when there are several. It comes
  before it in the list, and is `null` for the script itself.
- **`occurrences`** are the parts of the whole model that have it as their source, whatever holds them: the row is
  there twice, with five lamps in each. `parts[].source` is the place of that source in the list, and `null` for any
  other part. One whose part another model gave back as it is has 0, and that other one is its `by`.
- **With `--variant`**, it is that of the file to be written, as all the rest: a part that is hidden is not counted.
- A file has no list: `sources` is `null`.
- **In text**: `made of`, a line for each, 40 at most as for the other lists, with what was given and what was not.
  Nothing when the script is alone.

- **`file`** is the file that a source is, for one that [`ka.file`](#with-settings-a-variant-or-a-file) gives, and
  `null` for the others. Its `script` and its `line` are where it is asked for, and the window opens the file.

**What is read again**: a run gives the scripts, the textures, the variants, the files it placed, the [places given by
hand](#places-given-by-hand) and what it looked for; the window watches them, and an export says them in `sources` and
is out of date when one changes. A variant counts there for what it changes: another name, another comment or another
zone is not another export. A file that is placed counts by its bytes, and by the size that the project gives it:
another line of `kassets.toml` is not another export, but the window and the thumbnails make the model again. The files
that hold its data count too, and what it looked for and did not find: a `.bin`, or a picture where the file says it is.
A picture that the reader would find elsewhere by its name is not followed. When a record refused it as an export, that
record is followed. The whole assembly is made again: no part of it is kept from a run to the next, only [the
shapes](scripts.md#speed) that the same numbers gave.

**A circle** is an error already: `street.kasset asks for itself, in a circle`. A model that makes itself stops
at 50.

**Against a script made to do harm**:

| What | Bound |
|---|---|
| Scripts, models inside each other, parts, parts inside each other | As [today](scripts.md#in-the-code): 100, 50, 100,000, 100 |
| Triangles, and memory | 2,000,000 made, counted before they are taken. Those that are shown have [a limit of their own](#made-and-shown) |
| Triangles written again by an export | 2,000,000, for the occurrences that are changed: counted before they are copied |
| Labels | 300 letters each. They count in the memory of a run, and in the 16 MiB of the paths, once for each part that has one |
| Meshes compared | Each is read once for a number, a SHA-256, and those of one number are the same |
| Entries of `sources` | One for a part, and 50 at most for one that models gave back to each other: those before are not noted. Their keys, their scripts and the texts of their settings count in the 16 MiB of the paths |
| `ka.random` | A text of 300 letters: a bounded work, between two looks at the stop |
| A variant that is placed | 8 MiB, read once in a run, through the `Folder` of the project. 100 in a run, with 1,000 pictures in all. What it takes once read is counted in the memory of the run, as 16 times its file |
| What the variants that are placed change | 2,000,000: the changes of each, and the materials of the parts it is on with their layers, each time it is placed. 256 bytes of its file count as a change |
| A file that is placed | [Those of a file](hostile-files.md), through the `Folder` of the project, with the memory and the triangles that are left to the run. 100 in a run, each read once. Its parts, its names and its triangles count as those of the script, and so do its pictures, with those of the variants. A glTF is read in the thread of the script, bounded by its size and what it unpacks. An FBX is read in a thread of its own, for the time that is left to the run: one that takes longer is left to itself, and counts with the scripts that are left until it ends, two at most |
| A text of [places given by hand](#places-given-by-hand) | 1 MiB, through the `Folder` of the project, and 10,000 pieces. What it takes once read is counted in the memory of the run, as 16 times its file. The models that it puts down are among the 100 scripts and the 100 files of the run, and count as those of the script |

### Made and shown

**A run makes 2,000,000 triangles at most, and its model shows 10,000,000 at most**, which is 280 demo chairs. The two are
counted apart, and the error says which one it is: `it would make 4,608 triangles, and 1,200 may still be made`,
`the part "street" shows 12,000,000 triangles: 10,000,000 at most`.

- **A shape in another part is made again there**, as is a mirrored part, or one that is warped: each is a mesh of its
  own. Only a part that is copied is shown again for nothing.
- **What goes by the triangles that are shown** is the light, which draws each of them in 192 maps, the size of the
  model, how its pictures lie, and the search for the same parts, which has its own bounds.
- **Past 4 million shown**, there are no [masks](masks.md#time-and-memory), and the faces that [share a
  plane](cli.md#what-shares-a-plane) are not looked for. Both are said.
- **A file holds each mesh once.** A changed occurrence has [points of its own](#one-mesh-for-one-source): past 2,000,000
  triangles written again, the export is refused.
- A file may show 50 million: what a script gives can be read again.

10,000,000 was measured in the CI, on a computer without a graphics card: a script made such a model in 0.3 s, it was
checked and ready to be drawn in 6 s, and its file, 72 MB, was written in 1 s. What is long there is what a card does:
the light took four minutes and a picture 42 s, drawn by the processor, with 2.7 GB of memory.
`gh workflow run try --ref <branch> -f action=test -f package=kassets-render -f test=what_the_most_that_is_shown_costs`
writes the numbers again.

## In the window

What is done is said in [`window.md`](window.md#the-occurrences-of-an-assembly):

- **The list of the parts** has a sign on an occurrence, with its key, and the name of its source in grey. It comes
  folded.
- **A part that has a label** is read by it, with its key beside: `Lamp by the door · lamp_1`.
- **An occurrence that is chosen** says its source, with `Open` for the script, and `All 10 of them`, which chooses
  those of that [configuration](#the-configuration). [`×5`](same.md) stays.
- **Its `Settings` are all those of its script**, in a section of their own, with the values it was made with and where
  each comes from: the assembly, the variant, or its script. `<>` goes to the line of one that the assembly gave. Those
  of one occurrence are [tried there](window.md#trying-other-settings-on-one), in its place, and so is another variant;
  those of several are read.
- **`Open as placed`** opens its script with these values, tried and not written, and the variant it was given.
- **`Place`** is the mode where a hand [moves, turns and takes away](window.md#placing-the-pieces-by-hand) the pieces. The
  text of the [places](#places-given-by-hand) is what it writes.
- **`Made of`**, under the numbers of the whole model: each source, how many times, its triangles once and in
  all. Each triangle is of one source only, the nearest around it.
- **The list of the library** has the whole [objects](window.md#the-objects-and-their-pieces), each with what it places
  folded under it, and says it under a script too, `wheel · handle · +2`; `Used by`, in the panel, the models that
  place the one shown. It is read with the thumbnail: see [`window.md`](window.md#the-models-that-place-others).
