# Models made by a script

This is a design. Of it, the [functions](#the-functions), which [give a model](#in-the-code), the
[writing of a GLB](#export), [a model with its changes](#a-model-with-its-changes) and [the list of the trusted
projects](#the-list-of-the-trusted-projects) are built. So are [the settings in a variant and in a
trial](#settings-changes-and-variants), and [some of the commands](#the-command-line): `ka api`, `new`, `inspect`,
`render`, `validate`, `export` with [its records](#an-export-and-what-it-was-made-from), and `trust`. [The window
shows such a model](window.md#a-model-made-by-a-script), changes [its settings](window.md#its-settings) and shows
[its text](window.md#the-script-beside-its-model), which can be written. It [starts one](window.md#starting-a-script) too. The rest of the window is in
[its mockup](mockups/scripts/README.md), which runs the scripts of this page.

**A model is a script.** The script says the settings, and makes the parts from them. The tree of parts
is what it gives. A GLB or an FBX is what it exports: a consequence, linked to it, never the subject. A
file without a script is still read, looked at and changed as today.

[`shelf.kasset`](scripts/shelf.kasset), whole:

```lua
--!strict
-- A shelf: two sides, and as many boards as asked.

local birch = ka.material("birch", { tint = "#cdb48a", roughness = 0.6 })
local THICK, LOW = 0.022, 0.06

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.80, { min = 0.40, max = 1.20 }),
		ka.length("height", 1.20, { min = 0.40, max = 2.20 }),
		ka.length("depth", 0.28, { min = 0.18, max = 0.45 }),
		ka.whole("boards", 4, { min = 2, max = 8 }),
	},

	make = function(s)
		local side = ka.box(THICK, s.height, s.depth, { round = 0.002 }):move(s.width / 2, s.height / 2, 0):paint(birch)
		local board = ka.box(s.width - THICK, THICK, s.depth - 0.01, { round = 0.002 }):paint(birch)

		local things = { ka.part("side_left", { side }), ka.part("side_right", { side:mirror("x") }) }
		for i = 1, s.boards do
			local y = LOW + (i - 1) * (s.height - LOW - THICK) / (s.boards - 1)
			table.insert(things, ka.part("board_" .. i, { board:move(0, y, 0) }))
		end
		return ka.part("shelf", things)
	end,
})
```

The demo chair is [`chair.kasset`](scripts/chair.kasset), which uses [`caster.kasset`](scripts/caster.kasset).

## Words

| Word | Meaning |
|---|---|
| Script | A `.kasset` file, which makes a model. A `.luau` file is a helper, which serves the scripts |
| Setting | What a script lets one choose: a width, with or without armrests |
| Model | What a script makes, or what a file holds |
| Part | A piece of the model that has a name. As today |
| Export | A GLB or an FBX written from a script |
| Variant, Trial, Layer | As today |

- **A script is saved, a variant is kept.** Two verbs, for two things that are not in the same file.
- A model without a variant is `As written` when it has a script, `As opened` otherwise.
- `docs/changes.md` calls "settings" the texture, the tint and the rest of a change. It should say
  "values", so that a setting is one thing only. The files do not change.
- Put aside: "generator" and "parameter" (words of a programmer), "recipe" (a picture, to be explained),
  "source" (already the files that are read), "build" (what is done, and never seen).

## The files

```text
furniture/chair.kasset                      the script, and the model
furniture/caster.kasset                     a script it uses, and a model too
furniture/textures/fabric_basecolor.png
furniture/chair.glb                       an export
kassets/variants/meeting-room-4k2p.toml   as today
kassets/exports/chair-9d1c.toml           what chair.glb was made from
```

**A script is anywhere in the project.** Its folder gives its category. Its name is the one of the file.

**The model is the script.** A file is what a script exported, or something that lies there: in a project that
has a script, those that none made are apart, in [`Files`](window.md#the-files). Without a script, the files are the
models.

- **A model is a `.kasset` file**, and a `.kasset` file is a model: the extension alone says it, and no text is
  read for it. Its text is Luau, which ends with `return ka.model({ … })`, or with what gives a model.
- **A helper is a `.luau` file**: what scripts share, which gives no model. It is not listed. `ka validate` names
  them.
- `chair.kasset` and `chair.luau` side by side are a model and a helper: one line in the list, no conflict.
- **A `.luau` file that ends with `return ka.model(…)` is said**, and never read as a model: the folder says it
  once in [its notes](window.md#checking-the-project), `ka validate` and `ka search` say it as a warning, and a command
  given one stops with `rename it to chair.kasset`. Kassets renames nothing. [Moving a project of
  before](moving-to-kasset.md) says what to do.
- A `.kassets` file is said too, with the right name.
- Put aside: a model told by its text (the rules grew with each way to write one, and some were never told), an
  extension that ends in `.luau` (`.ka.luau`: the helpers and the models could not be told apart by their name),
  a folder for scripts (away from their textures), a first line to write (one forgets it).

**A script uses another** with the `require` of Luau, by a path from its own folder:

```lua
local caster = require("./caster.kasset")
local wheels = caster:make({ wheel = s.wheel, detail = s.detail })
```

- The path is written with `./` or `../`, and it stays in the project. **A model is asked for with its extension**:
  `require("./caster.kasset")`. Without one, `require("./common")` is the helper `common.luau`, never a model:
  when there is no `common.luau` and there is a `common.kasset`, the error says to write
  `require("./common.kasset")`. No alias, no `.luaurc`: read by nobody, it would change what a path means.
- A `.kasset` that is asked for and gives no model is an error, on the line where it ends.
- What another script gives is a model: `:make` takes settings and gives its part, as many times as wanted. It takes
  [one of its variants](assemblies.md#with-settings-a-variant-or-a-file) too, by its file:
  `caster:make({}, { variant = "worn-7c1e" })`.
  A helper gives what it returns.
  Without `detail`, that part has the one of the script that asks.
- Each file runs once in a run. A script that asks for itself is an error, on the line that asks.
- A model file of the project is [placed](assemblies.md#with-settings-a-variant-or-a-file) by `ka.file("./bench.glb")`,
  with its extension, and not by `require`. It is a model of no settings, read once in a run.

**Textures** are written, file by file, by their path from the folder of the script. Nothing is guessed: a
file that comes beside later changes nothing. It is the rule of [the changes](changes.md#a-texture). A
picture that is not there is an error, on the line of its material, with the name that may be the right one.

#### A model given through a module

What the models of a project share may be in a helper, which gives them:

```lua
-- common.luau: a helper, as its name says
local M = {}
function M.model(make)
	return ka.model({ version = 1, make = make })
end
return M

-- stool.kasset: a model, as its name says
local common = require("./common")
return common.model(function()
	return ka.part("stool", { ka.box(0.4, 0.45, 0.4) })
end)
```

- A `.kasset` gives the model that it ends with, wherever it was made: by a helper, or by another `.kasset`,
  `return require("./stool.kasset")`. Nothing of its text is read to list it.
- A call to the `:make` of a model gives a part: a `.kasset` that ends so gives no model, which is an error on the
  line where it ends.
- When a helper changes, the scripts that use it are told again.

### An export, and what it was made from

Each export has a file of its own, as a variant has: its record. Two people who each export write two files.

```toml
version = 1
file = "furniture/chair-meeting-room.glb"
script = "furniture/chair.kasset"
variant = "meeting-room-4k2p"
detail = "fine"
made = "5b1e…"
content = "c07a…"
size = 48212
sources = [
  "furniture/caster.kasset",
  "furniture/chair.kasset",
  "furniture/textures/fabric_basecolor.png",
]

[settings]
width = 0.62
```

| Key | Value |
|---|---|
| `file` | Where it was written, from the root of the project. The format is its extension. In [a folder of the models](kassets-toml.md#export) out of the project, it starts with `..`, and is understood only under that folder |
| `script`, `variant` | What it was made from. A variant is said by its file, without `.toml`. Without `variant`, the model as written |
| `[settings]` | Those given on the command line, when there are, as [a variant says them](#the-settings-in-a-file) |
| `detail` | `fine` or `light` |
| `made` | A number made from all that went in: the scripts, the textures, the settings and the changes of the variant, the detail, and the version of the shapes of Kassets and of its writing |
| `content` | The SHA-256 of the written file, to find it once it was moved |
| `size` | The bytes of that file: only those of this size are read to find it |
| `sources` | The files that went in, by path: the scripts, their textures, those of the project that the variant puts on, the variants and the files that the scripts place, and the [places given by hand](assemblies.md#places-given-by-hand). One that the script looked for and did not find is there too |
| `pictures` | Those of an FBX, which are beside it, by their path from its folder: `chair_textures/fabric-0f3a….png`. A GLB holds its own, and has no such key |
| `part_paths` | The paths of the parts that were written, those that have a name, as an engine finds them in the file: the next export says those that are no longer there. A model without names has no such key, nor has a record of before 1.5 |
| `parts` | What a Kassets before 1.5 wrote: the names of the parts, each once. The next export compares those names, says the ones that are no longer there, and writes `part_paths` in their place. One of 1.1 has neither |

What Kassets does not know in a record stays when it is written again, and so do the comments. One of a
later `version`, the one of [the changes](changes.md#how-it-is-written), is not read, and not touched: the file it
says is not exported again until Kassets is updated.

- **It is out of date when `made` is no longer the same.** Only what is saved and kept counts: a text that
  is being written changes no export. Dates are not looked at, as Git does not keep them.
- **It is out of date too when one of its `pictures` is not there**, beside the file wherever it was moved:
  exporting it again puts it back. Only that they are there is looked at.
- **No script is run to know it**: `sources` says what to read again. A file that comes later and that the script
  never looked for went in nothing.
- `made` is the same on another machine: it holds no whole path. The name of a variant does not count, only
  what it changes. When Git changes the ends of the lines of a script on another system, it is another file, and
  its exports are out of date there: `*.kasset text eol=lf` and `*.luau text eol=lf` in `.gitattributes` avoid it.
- What the [places given by hand](assemblies.md#places-given-by-hand) say is `meant` does not count: it changes nothing
  in the model.
- Two things are not seen: a texture of a variant that is out of the project, which is said when it is
  exported, and a link of the project that now leads to another file.
- **It is never written again by itself.** It is said, and one click or `ka export --all` does it.
- **Nothing of the project is written in the exported file**, only that Kassets wrote it. glTF has a place for it (`extras`), and FBX too. But it is
  lost by the next tool that writes the file, and a file that is given away would tell the paths of a
  project.
- An export is under its script, not in `All`: the same chair would be there three times. Its file without
  its record is a file as another. So is one that was changed since, one that several records say is theirs,
  and one whose script is not in the opened folder or may not run: nothing else would show it.
- By default it is beside the script: `chair.glb`, `chair-meeting-room-light.glb`, or in [the folder of the
  models](kassets-toml.md#export) that the project names. Its name does not say the settings of `--set`: an export
  with others is not written over without `--to`.
- **Only the export of the same script and variant is written over**, and only while its file is the one that was
  written. The model of somebody, the export of another variant, or a file that was changed since are left, and
  it is said. So is a name that only differs from another by its case.
- **The pictures of an FBX are written first.** Their names hold a number of their content, so those of the
  export of before are not touched, and stay: something else may use them by now. One whose name is taken by
  other bytes was changed by somebody: it is left, nothing is written, and it is said.
- **The file is then written, then its record**: all of them, or none. When the second cannot be, the file of before comes back. A
  machine that stops between the two leaves a record that says another content: exporting the same again mends it.
- One that was moved is found by its `content`, and its record follows it with `--all`. When several files hold it,
  or none does, it is said and nothing is guessed.
- `ka export --to` can write out of the project, and out of its folder of the models. It then leaves no record, as the path would be the one of
  a machine: nothing says that such a file is out of date.

## The functions

**Metres, right-handed, Y up, the front towards +Z, degrees, `#rrggbb`.** It is the description of a model
[as it is today](design.md#the-description-of-a-model), and the words of [the changes](changes.md#the-settings)
for a material.

**A point faces +Z**, as the front of a model does, and what is attached to it takes the turn of the point: a lamp, a
door or a hand looks where its +Z goes, after a `:turn` or a `:mirror` as well. [The window](window.md#points-and-pivots)
draws it as an arrow. In Unity, with the settings that it gives to an FBX by itself, X is mirrored and Z stays: the
forward of the object is the +Z of the point. With `Bake Axis Conversion` on, or another rule of import, the model is
turned by half a circle, and it is the -Z. A GLB is left to its reader.

**Everything is a value.** `:move` gives another shape and leaves the first as it is, so one armrest makes
two. What is done is done in the order it is written.

| Settings | |
|---|---|
| `ka.length(name, value, options)` | Metres. `min` and `max` are asked for |
| `ka.angle`, `ka.number` | Degrees, or a number without a unit. The same |
| `ka.whole(name, value, options)` | A whole number. The limits may be absent |
| `ka.switch(name, value, options)` | `true` or `false` |
| `ka.choice(name, value, choices, options)` | One of a list of words. `colours` gives some a colour |
| Options | `min`, `max`, `group`, `note` |

- What is shown is made from the name: `back_height` is `Back height`. So are the words of a choice: `oiled_oak` is
  `Oiled oak` in the window, and `oiled_oak` everywhere else. A label beside it would be a second name to keep. `group` is a title over the settings that follow, `note` one line when it is pointed at.
- A choice may say a colour for some of its words, whatever it is called:
  `ka.choice("wood", "oak", { "oak", "walnut" }, { colours = { oak = "#b98f5d" } })`. A colour is written as for a
  material. The window shows it before the word, in the field and in the menu. It is only for the eye: the word
  stays the only name, in the script, in `--set`, in the variants and in the exports, and a colour changes no
  model. One for a word that is not a choice is an error. The words and their colours are values like the others: a
  module can give them to many scripts. Kassets has no palette of its own.
- **A setting that the script did not read is grey by itself.** Without armrests, nobody asked for their
  height. Kassets sees which ones `make` read, so there is no condition to write.
- `s.widht` is an error that proposes `width`, and not an empty value.
- A name is made of letters, digits and `_`, as it is read by `s.name`. None is called `detail`.
- A value out of the limits is an error that says them, whoever gives it: the command, another script, or
  the script itself for its own.
- `s.detail` is always there: `"fine"` or `"light"`. Round shapes follow it by themselves, 0.25 mm or 1 mm
  from the true curve; the script leaves out what the light one does not need. It is not a setting: it is
  chosen for an export and for the eye, and is never kept.

| Parts and materials | |
|---|---|
| `ka.model({ version, id, settings, kind, standalone, motions, clips, placed, picture, make })` | The model. `id = "parts/lamp"` is the path its script had, once it is moved or renamed: [its identity](assemblies.md#the-identity), which an engine holds it by. `make` takes the settings and gives one part. `motions` are [its movements](movements.md), in their order. `clips = "file"` writes them as [the clips of its GLB or its FBX](movements.md#the-clips-of-an-export) when it is exported: without it, none is written. `placed = "./yard.placed.toml"` names a text that gives other places to the pieces that `make` places: [places given by hand](assemblies.md#places-given-by-hand). `kind` is `"asset"` or `"assembly"`: [what it says it is](assemblies.md#what-a-script-says-it-is), which is checked. `standalone = true` says that it is [of use alone](assemblies.md#what-a-script-says-it-is) though others place it. `picture = { density = 512, settings = { { lid = true } } }` asks for [one picture](one-picture.md) of so many texels by metre, that the script as written shares with those settings: `ka inspect` lays it, `ka validate` judges it, and a GLB or an FBX is written in it, with the picture of its distances beside. `distances = 32` gives the texels by metre of [its distances](one-picture.md#how-far-from-an-edge-and-a-hollow), from 1 to 4096: a quarter of `density` without it. A file placed with `ka.file`, in the script as written or in one of those settings, gives no picture |
| `ka.motion(name, setting, from, to, { seconds })` | [A movement](movements.md): the setting, a length, an angle or a number, goes evenly from one value to the other in so many seconds, and only the places of the parts change |
| `ka.part(name, list, { apart, id, matter })` | A part, and what it holds: shapes and parts. `id` is the name it had, once it is renamed: [its identity](assemblies.md#the-identity). `apart = 0.03` is how far, in metres, a piece of it, or of what it holds, may be [from the nearest one](kassets-toml.md#pieces-that-touch-nothing), where the project has a limit `apart`: a wheel with its play. A copy says the same, and no export does. `matter` is [what it is made of](#what-a-part-is-made-of) |
| `ka.point(name, { id, role })` | A part that holds nothing: a place to attach something to. `role = "socket"` is [what it is for](assemblies.md#points-pivots-what-comes-off-volumes), in a word of the project |
| `ka.volume(name, shape, options)` | A point that carries a shape, which is [not drawn](assemblies.md#points-pivots-what-comes-off-volumes). `convex = true` carries [the convex form around it](assemblies.md#the-convex-form). Given three lengths, `ka.volume(name, width, height, depth)`, a box around it. `id` as for a part, `role` as for a point |
| `ka.matter(name, { id, pieces, inside, seed })` | [What a part is made of](#what-a-part-is-made-of), which is no material |
| `ka.material(name, options)` | `id`, `texture`, `pattern`, `tint`, `roughness`, `metallic`, `opacity`, `cutout`, `glow`, `strength`, `engine` |

| Shapes | |
|---|---|
| `ka.box(width, height, depth, { round })` | A box around its middle, with round edges |
| `ka.turned(points, { sides })` | A line of `{ radius, height }`, turned around Y |
| `ka.swept(points, { side, width, height, round, ends })` | A bar along a line. `side` is the way its width goes. `width` and `height` are numbers, or lists of them along the line |
| `ka.extruded(ring, height, { holes, round })` | A flat outline, made thick, with its holes |
| `ka.skin(rings, { open, flip })` | A skin over rings of as many points. `flip` takes the other side of [an open one](#the-outside-of-an-open-skin) as its outside |
| `ka.ring(width, depth, y, { soft, taper, sides })` | The points of a ring: an ellipse when `soft` is 2, a square with round corners above |

| Numbers | |
|---|---|
| `ka.random(seed, name, min, max)` | [A number of chance](#a-number-of-chance) that belongs to a name, from `min` up to `max`, which is never reached |

| On a shape or a part | |
|---|---|
| `:move(x, y, z)`, `:turn(axis, degrees)`, `:mirror(axis)` | Placed otherwise, around the origin |
| `:paint(material)`, on a shape | |
| `:warp(function)`, on a shape | Each point goes where the function says |
| `:cut(point, way, { inside })`, on a shape | What is on the side that `way` points to is taken off, by the plane through `point`: [a cut](#a-cut). `nil` when nothing is left |
| `:sign(image, point, way, width, { height, turn })`, on a shape | The same shape, with [an image laid](#a-sign) at `point`, seen from `way`, `width` metres wide. A [material](#a-sign-with-a-material-of-its-own) in place of the image has a `height` |
| `:divided(length)`, on a shape | The same shape, with points enough for `:warp` to bend it: [no side of a triangle is longer](#a-shape-divided) than `length` |
| `:lay({ at, turn })`, on a shape | The same shape, with the pattern of its material [starting](#where-the-pattern-starts) at a point, and turned |
| `:named(name, { label, id })`, on a part | The same under another name, for a copy. [`label`](assemblies.md#the-label) is a text to read beside it, and [`id`](assemblies.md#the-identity) the name it had |
| `:point(path)`, on a part | [The point](#a-piece-on-a-point) of that name that the part holds, where the part is as it is placed |
| `:onto(name, point, { facing, turn })`, on a part | The same, placed so that its own point of that name is on the other. `facing = true` turns it by half a circle, for two faces that look at each other, and `turn` by as many degrees, [as a hinge](#a-hinge) |
| `:xyz()`, on a point | Its place, `{ x, y, z }`, to count with. Of another part, that of its pivot |

- **The last number of a point is a radius**, in `turned` and in `swept`: `{ 0.049, 0.070, 0.004 }` is a
  corner rounded by 4 mm. It is what makes a thing look made rather than drawn. That of the first and of
  the last point is not looked at.
- **Faces are smooth under 40 degrees**, and sharp above, weighted by their area. What a radius made round
  is always smooth, as is what is `turned` without `sides`. The outside is found by the volume: nobody
  thinks of the way a ring turns. A skin that is left open [keeps its own](#the-outside-of-an-open-skin).
- **The picture is in metres on every shape**, so `pattern = 0.128` is 12.8 cm on the seat and on the
  armrest. After `:warp`, it is laid again on the shape as it became, except on what is left of a cut.
  [`:lay`](#where-the-pattern-starts) says where a pattern starts.
- **A number that makes nothing is an error**, and is never replaced by another one: a radius larger than
  its corner says how much room there is.
- **A cushion is not a function.** It is some forty lines of Luau over `ring`, `skin` and `warp`, in the chair.
  A function would have needed a dozen options, and would have been wrong for the next cushion.
- A repeat is a `for`. A thing that is there or not is an `if`.
- Materials that have the same name and say the same are one. The same name that says something else is an
  error with both lines: a change is put on a material by its name.
- The pictures of a material are `color`, `normal`, `roughness`, `metallic`, `occlusion`, or
  `occlusion_roughness_metallic` for three in one. A picture and a value for the same thing, as `tint` with
  `color`, is an error: one of them would be lost. Without either, a colour is a light grey, `roughness` is 0.7
  and `metallic` 0. `pattern` is 1 when it is absent.
- **`opacity`**, from 0 to 1, is how much of what is behind is hidden, the same all over: `BLEND` in a GLB. 1 is
  the same as saying nothing. With the picture `color`, its alpha is then not looked at. **`cutout`**, over 0
  and up to 1: a point is there when the alpha of the picture `color` is at least that number, and is not there
  at all otherwise: `MASK` in a GLB. Nothing is sorted, so it costs an engine much less. One or the other, and
  `cutout` needs the picture `color`; one without alpha cuts nothing, which `ka validate` says. A pane is
  `opacity`, better drawn as a thin closed box than as an open skin: it is seen from both sides, once from
  each. A wire mesh or a worn mark on a floor is `cutout`. A hole one can put a hand in is a hole of
  `ka.extruded`.
- **`glow`** is the colour of the light that a material gives off, as a lamp or a screen does, written as a `tint`
  is. **`strength`**, from 0 to 1000, is how strong it is: 1 without saying it, and over 1 for a light that dazzles,
  which a GLB says in `KHR_materials_emissive_strength` and an FBX in `EmissiveFactor`. `strength` without `glow` is an
  error. A material that says no `glow` is the same as before, to the byte. The light is its own: it does not fall
  on what is around, and there is no halo, nor a picture that says where it glows. A lamp that is on or off is a
  setting, `ka.switch("lit", false)`, that gives its part one material or the other.
- **`engine`**, from 0 to 1, is [a number for the shader of an engine](one-picture.md#a-number-for-the-engine), that
  Kassets writes and never reads: in the alpha of the picture of occlusion, roughness and metal of [one
  picture](one-picture.md). An export without `picture` has no place for it, and says so.
- The function of `:warp` only gives back numbers. A shape, a part or a material that is made in it is an error.
- Options and lists are plain ones: a name that is not known, a hole in a list or a metatable is an error.

**The names of the parts are made to last.** A script names them, so an export or another order changes
nothing. Two parts of the same name in the same place are `leg` and `leg#2`, as in a file; `ka inspect` and
`ka validate` say it, since their order alone tells them apart. A name is one line of 100 letters at most, without `/`, `#`
nor `~`, which [the path of a part](changes.md) is written with.

### A setting that moves

A part turns around its pivot, the origin it was made around. To judge how a setting moves the model,
[the window plays it](window.md#playing-a-setting): from its `min` to its `max` and back, until it is
stopped. The script says nothing more. [`barrier.kasset`](scripts/barrier.kasset), whole:

```lua
--!strict
-- A barrier: an arm that a setting raises, and at its end a sign that hangs level.

local white = ka.material("white", { tint = "#e8e6df", roughness = 0.5 })
local red = ka.material("red", { tint = "#b3302b", roughness = 0.45 })
local steel = ka.material("steel", { tint = "#8d9096", roughness = 0.35, metallic = 1 })
local HIGH, LONG = 0.95, 2.4

return ka.model({
	version = 1,

	settings = {
		ka.angle("open", 0, { min = 0, max = 90, note = "How far the arm is raised" }),
	},

	make = function(s)
		local post = ka.box(0.16, HIGH, 0.16, { round = 0.01 }):move(0, HIGH / 2, 0):paint(steel)
		-- Made around its pivot, where it hangs: turned back as much as the arm is turned, it stays level.
		local sign = ka.part("sign", { ka.box(0.36, 0.36, 0.02, { round = 0.005 }):move(0, -0.24, 0):paint(red) })
		-- Made around its pivot too, the hinge at the top of the post.
		local arm = ka.part("arm", {
			ka.box(LONG, 0.07, 0.07, { round = 0.005 }):move(LONG / 2, 0, 0):paint(white),
			sign:turn("z", -s.open):move(LONG - 0.05, 0, 0.06),
		})
		return ka.part("barrier", { ka.part("post", { post }), arm:turn("z", s.open):move(0, HIGH, 0) })
	end,
})
```

- **A part that stays level is turned back as much**, inside the one that turns: the sign hangs from the end
  of the arm, and is turned the other way.
- **A movement that the script declares**, [`ka.motion`](movements.md), is noted once, to be played and exported
  without the script.
- How long a movement takes in a game is said by the game: the window takes 2 seconds each way, slow at both
  ends, and keeps nothing of it.

### The shapes

In Rust, `kassets_core::solids`. Every one of them is a skin over rings. What is left of [a cut](#a-cut) is plain
triangles, that keep what the skin gave them.

| | |
|---|---|
| Ends | `turned`, `swept`, `extruded` and `skin` are closed flat. `open` leaves the `"start"`, the `"end"` or `"both"`. A skin whose last ring is its first one, or a `turned` line that comes back to where it starts, has no end |
| `turned` | `sides` is found from the largest radius: at least 8, by fours. When it is written, the angle tells whether its sides are seen: 6 of them are a nut |
| `swept` | The section stays across the line, its width towards `side`, which cannot be the way of the line. A corner without a radius is cut as the corner of a picture frame, up to 150 degrees. The lists go from the start to the end by regular steps. `ends` rounds both ends, which go past the line by as much |
| `extruded` | From the height of the outline up. It may turn in on itself, as an L does. `holes` are rings in its plane, whichever way they turn, that go through it: a hole is 0.01 mm at least from the outline and from the others, and in no other one. `round` rounds their rims too, so a hole is wider at its ends. An outline that turns in on itself has 1,000 points at most, and one with holes as many, its holes included |
| `ring` | 64 points, 20 in light, closer to each other in the corners: rings of any size match. `soft` goes from 1 to 100. `taper` is the share by which it is wider in front |
| Size | A side is 0.01 mm at least, a number 1,000 km at most. Points of a ring under 0.002 mm apart are one |
| Budget | 2,000,000 triangles and 1 GiB for what a run makes, taken before each shape is made. A shape that is thrown away does not give them back. What a model shows has [a limit of its own](closed-scripts.md#what-bounds-it) |

#### The outside of an open skin

**A closed shape holds a volume, whose sign says which side is out**, before `:warp` as after it. An open one
holds none: it is closed flat, from the middle of each hole to its rim, for that sign to be read. The volume is
that of the triangles that are drawn, its closed ends included.

- **That is right when it is made**, as long as the skin does not cross the flat piece that closes it. So it is for
  rings that are flat, as those of `ka.ring`, when the skin stays on one side of its hole. When the rim itself is
  bent more than the skin rises over it, nothing in its points says which side was meant: make it flat, then
  `:warp` it, or leave it closed.
- **A skin that goes through that flat piece says it**, as a rim that rolls in and goes back out under itself:
  `ka validate`, its JSON and the window have a warning, `side_not_sure`, with the line of `ka.skin`. Only its
  triangles are looked at: a dome, a tube, a bell or a bowl whose rim rolls without coming back through say
  nothing. `flip = true` takes the other side, `flip = false` the one that was found: once it is written, nothing
  more is said. It is the author who says it, as nothing else guesses: what is right keeps its bytes, and the
  order of the rings is not used. On a closed skin, `flip` is an error.
- **`:warp` keeps that side**, the one that `flip` took too, and so do `:mirror` and `:cut`. A function that bends, stretches or turns leaves it out, however far it goes. One
  that mirrors turns the triangles, and the outside stays out. Bent then mirrored is also seen.
- **The function tells, not the points**: a dome bent into a bowl has the points of the dome in a mirror. So for an
  open skin it is asked for up to 8 points more, beside the skin, after all the others. One that fails there is asked
  on the other side, and it is never an error. `math.random` in such a function is called as many times more.
- **When these places do not agree**, or none of them tells, the sign of the volume is read again: the function
  mirrors one half only, flattens the skin onto a sheet, or knows no point beside it. Then the side may be the wrong
  one. A skin flattened to no thickness is refused.

**A closed shape is wrong when it crosses itself**: `:warp` moves its points and nothing between them, so a
strong bend can push a wide flat end through the skin, and the volume may then say the other side.

**How the picture lies.** Where the skin goes along, the picture goes round it, up along the rings. Where it
closes in by more than 50 degrees, and on the ends, it is laid flat, its right as near as it can be to +X. It
is never seen in a mirror, `:mirror` included. Round a shape, the pattern of its material is stretched so
that it holds a whole number of times, by a half at most: no seam is seen there. Round a hole too, by itself. **When less than three
quarters of a pattern go round**, as on a thin bar with a pattern of 1 m, the picture keeps its metres. It then
has a seam, along the line where the shape starts. What goes round is the mean of the rings that are laid
together: a cone is laid in one way from end to end. A box that is told [where the pattern
starts](#where-the-pattern-starts) keeps its metres too.

#### Where the pattern starts

The shape chooses where a pattern starts, often its middle: when a length changes, the joints of the planks slide under
a rim that did not move. `shape:lay({ at, turn })` says it:

```lua
local top = ka.box(s.width, 0.02, 0.40):lay({ at = { -s.width / 2, 0.01, 0.20 } })
```

- **`at` is a point of the shape, where it is now. Each piece of the picture is moved whole, for a pattern to start at
  its place that is the nearest to that point**: at a corner, the faces that share it all start there, and what is so far
  from it is the same of the pattern whatever the lengths are, that of the pattern too, which a variant may change. A
  piece is what is laid together: what goes round, an end, the face of a cut.
- **Out of the shape, a flat face goes on to `at`**: the pattern is where it would be if it had started there. On what goes
  round, it is the face whose plane passes the nearest to `at`, and the others follow it. So [several
  walls](#a-pattern-over-several-shapes) start at one point. Round a drum or a pipe, which has no flat face, the pattern
  starts at the place that is the nearest to `at`.
- **`turn` is in degrees, the other way to a clock as each face is seen from outside**, around where the pattern starts,
  or where the shape starts it without `at`. On a box, the pattern lies along X on the four faces that have X, and
  `turn = 90` makes the grain go across. A plank is best made along X, laid, then turned.
- **No place is made**: it is the pattern that moves. A shape that never calls `:lay` is as
  before, to the byte. One of the two is needed; given both ways, in two calls, the last call is right and is not added
  to the first.
- **With `at`, what goes round and has a flat face keeps its metres**, and is not stretched: a box, a board, a bar with
  flat sides. Its pattern does not meet itself: it has a seam along the line of the shape that is the farthest from
  the start. On a box laid from a corner, it is the edge across.
- **Round a drum, a pipe or a hole, the pattern still meets itself** wherever it starts, and once turned by 90, 180 or 270
  degrees. With any other `turn`, it has a seam there too, or along the line where the shape starts without `at`.
- A face is flat when its edges are sharp. When they are round, it is when it takes more than about a seventh of what is
  laid together.
- **What is done afterwards keeps it.** The pattern goes with a shape that is moved or turned; in a mirror, it leans as the
  shape does, and is not reversed. What is left of a cut keeps its pattern, and the face of the cut is laid by the same
  rule. `:warp`, which lays the picture again, lays it from where its function moves `at`: the function is asked for that
  point too.
- A [sign](#a-sign) stays where it is: only the pattern under it moves.

##### A pattern over several shapes

For bricks to go on from one wall to the next, each wall starts at the same point, said where that wall is:

```lua
local brick = ka.material("brick", { texture = { color = "./brick.png" }, pattern = 0.4 })

return ka.model({
	version = 1,
	make = function()
		local walls, x = {}, 0
		for i, long in { 1.0, 0.5, 1.0 } do
			-- The start is the left end of the first, in front: `x` further to the left for this one.
			local wall = ka.box(long, 0.8, 0.2):move(long / 2, 0.4, 0):lay({ at = { -x, 0, 0.1 } })
			walls[i] = ka.part("w" .. i, { wall:paint(brick) }):move(x, 0, 0)
			x += long
		end
		return ka.part("row", walls)
	end,
})
```

- **They go on in front and above, whatever their lengths are**: `at` is in the plane of these faces.
- **Behind, they go on when each length is a whole number of half patterns**, as the pattern comes there round the end of
  each wall. Of other lengths, the bricks break at each joint behind.
- A wall that turns a corner is another row: it starts at the corner, which is then `at` for the walls on both sides.

#### A cut

`shape:cut(point, way, { inside })` keeps what is on the side that `way` does not point to. With
[`ka.random`](#a-number-of-chance), a script makes the pieces of something broken by itself: each is a few cuts.
Kassets has no word for it.

- **A closed shape stays closed**: the cut is a flat face, of the material `inside`, or of that of the shape without
  it. Where the plane meets a hollow, that face has a hole: a cut pipe shows its thickness. It may be in several
  pieces. An open shape stays open there.
- **A cut that takes nothing gives the same shape. One that takes all gives `nil`**, which is no mistake: a script
  that cuts by chance looks at what it got. Nearer to the plane than 0.01 mm, a point is on it: a plane along a
  face, an edge or a point leaves no sliver.
- **The picture keeps its place on what is left**, stretched as it was round the whole shape, and is laid flat in
  metres on the cut, as on an end. The rim of the cut is sharp. Elsewhere each point keeps the normal of the whole
  shape, and a new point takes that of its side.
- **Two pieces of one cut fit**: what one plane leaves on one side and on the other have the same points along it, to
  the last bit, the same picture there and the light of the whole shape. Put side by side, they are seen as the shape
  that was not cut.
- **`:paint` paints the shape**: a cut that was given `inside` keeps it, one that was not is painted with the rest.
- **`:warp` after a cut moves the points there are**, finds the normals again from the faces, and leaves each point
  where it was on the picture, which stretches with it: a piece that is bent alone has a light of its own. What is to
  fit is bent first, then cut.
- **Shapes that go into one another and are cut by the same plane have two faces in one place**, and the edges of one
  are seen through the other. What is to be cut is made of plain shapes: a box, not two boxes in each other.
- Where it is cut, an outline with its holes has 1,000 points at most, those that are on a line to the micrometre
  left out, and all of them together 10,000. A shape that crosses itself, as a strong `:warp` may make it, is refused
  there with a sentence. A cut takes as many triangles of the budget as the shape has, before it is made.

Twenty pieces of a shelf, each the shelf cut by the planes half way to the ten nearest of twenty points, take
8 ms on CI, and 25 ms when its edges are round.

#### A sign

`shape:sign(image, point, way, width, { turn })` lays an image at one place of a shape: a number on a crate, a label
on a drum. `image` is a PNG or a JPEG of the project, 8,192 pixels on a side at most, and 8,184 when the model asks for
[one picture](one-picture.md#a-sign), whose margin takes 4 on each side; its height is that of the image
for `width`. Its middle is where the line from `point` along `way` meets the shape, 1 cm away at most.

- **It is part of the surface**: its outline is cut in the faces it covers, as [a cut](#a-cut) cuts them. The shape
  stays closed and as large, and around the sign nothing moves: a point that is added takes the place, the normal and
  the picture of the side or of the face it is on.
- **It is laid on the picture of the shape**, in metres: flat on a face, around a turned shape as a label is. Its top
  goes along the axis of a turned shape, else up, else away on a face that looks up or down; `turn`, in degrees, turns
  it the other way to a clock as it is seen.
- **Its width and its height are those of the surface where it is laid.** Around a turned shape that gets wider or
  narrower under it, a bottle or a pot, the sign gets wider or narrower there with it, its top along the axis. There,
  the picture of each face between two rings is laid as two triangles, each in the metres of one ring: the sign is
  as wide as asked over the faces it covers whole, and over those it covers in part, wider or narrower by a quarter of
  the difference between the widths of a face on these two rings at most. A 3 cm sign on a pot of six sides, of 12 cm
  radius at its foot and 7 cm at its top, is 3.5 cm wide at its middle; more sides or more rings bring it nearer.
- **Its material is that of the faces under it**, with the image for colour, on a second set of coordinates, and it
  hides what is under them: it is opaque even on a glass or a cutout, gives off no light even on a `glow`, and only
  its relief, roughness and metal are those of the surface. Without `picture` in `ka.model`, its alpha is not looked
  at, and an export says so. In [one picture](one-picture.md#a-sign), it is laid pixel for pixel, and what is under it
  shows where it is seen through, drawn so before the export too.
- **It may lie along an edge**, as high as a drum or as wide as a face, or beside another sign: the faces across take
  the same points there, and keep their material, their normals and their picture.
- **It is refused with a sentence** where it would not be one piece: over an edge, over the seam where the picture of
  the shape starts, over another sign, out of the shape. A shape is signed before [`:warp`](#a-shape-divided), which
  bends the sign with the rest; a shape bent already is refused. An outline that passes nearer than a hundredth of a
  millimetre to a point of the faces is taken to pass on it. One that would leave a piece of a face thinner than two
  micrometres, which places rounded to the micrometre would make flat, is refused with how far from the point there it
  has to pass. A label all round a shape that is not as high as it meets itself at the seam: it is refused, a little
  narrower it is laid.
- A run lays 1,000 signs at most. A sign takes as many triangles of the budget as the shape has, before its faces are
  made, and 18 for each face its outline crosses or touches.

##### A sign with a material of its own

`shape:sign(material, point, way, width, { height, turn })` lays a material in place of an image, for what changes from
one object to the next, a number on a door:

```lua
local number = ka.material("number", { tint = "#ffffff" })
door = door:sign(number, { 0, 0.5, 0.02 }, { 0, 0, 1 }, 0.20, { height = 0.10 })
```

- **The model stays shared.** It says where the number is and not which one: the material keeps its name, and the engine
  gives its picture, or a [variant](variants.md) gives another one to each occurrence.
- **Its coordinates cover the whole of that picture**, from 0 to 1, in the first set, the one that an engine reads. Those
  in metres are in the second one, as the surface has them. A material with a `texture` shows it whole there: the first
  set is then multiplied by its `pattern`, which the material divides by.
- **`height` is needed**: there is no image to read it from. An image is given none, as it has its own.
- It is the material as it is said, and takes nothing of what is under it: its opacity, its light and its roughness are
  its own.
- In [one picture](one-picture.md#a-sign), it is kept apart. `sign_texels` does not judge it: its picture is not known.
- All the rest, where it may lie and what it costs, is as for an image.

#### A shape divided

`shape:divided(length)` gives the same shape, with points enough for `:warp` to bend it: `:warp` moves the points there
are, and a box has some at its edges only. No side of a triangle is longer than `length`, in metres, in light as in
fine: the script says which one it wants with `s.detail`. A sheet of metal can then be dented.

- **No crack.** Each side of the shape is cut in as many equal pieces as it takes for none to be longer than half the
  length, and that is decided by the side alone, from the lower of its points, as where a cut crosses it: the two
  faces on either side have the same points there, to the last bit. Inside a face, the points are on rows across it,
  from the corner in front of its shortest side to that side, each row cut as finely, and the triangles that join two
  rows are not longer than the length. A long thin face makes few triangles.
- **The shape does not move**: same surface, same volume, same picture, same seams and same sharp edges. A point that
  is added takes the light and the place on the picture of the side or of the face it is on: a round face does not
  become rounder. What is inside a face stays smooth once it is bent.
- **What it gives is plain triangles**, as what is left of [a cut](#a-cut): `:warp` and `:cut` take it as they take
  that. Divided, bent then cut, or cut, divided then bent, a closed shape stays closed.
- **How many triangles it makes is known before**: two rows that follow each other are joined by as many triangles as
  they have pieces together, less one at each end they share. Over [the budget](#the-shapes), it is refused with that
  number, and nothing is made; far over, with the number it makes at least, one for each row.

### A piece on a point

A piece is placed on a point of another one, wherever that one was put. The length of the pipe is written once:

```lua
local pipe = require("./pipe.kasset")
local tap = require("./tap.kasset")

return ka.model({
	version = 1,
	settings = { ka.length("long", 1.2, { min = 0.3, max = 3 }) },
	make = function(s)
		local one = pipe:make({ long = s.long }):turn("y", 30):move(0, 0.8, 0)
		local out = one:point("out")
		return ka.part("line", { one, tap:make():onto("in", out):named("tap") })
	end,
})
```

- **`part:point(path)` reads where that value is.** A part is never changed by what is done to it, so
  `one:move(1, 0, 0)` after the line of `out` gives another pipe, and leaves `out` at the end of the first: place the
  part, then read its point. To move the two together, put them in one part and move that one.
- What it gives is a point as `ka.point` gives, that nothing holds yet: it is moved, turned and named, and put in a
  part it is a point of that part. It keeps the name, the label, the `id` and the `role` of the one it was read from.
- `path` is the names from the part down to the point, as the script gave them: `"rack/tap/in"`. A name alone finds the
  point wherever it is under the part. When several have it, the one that the part holds itself is meant, or else it is
  an error that says their paths. Two of one name in one part are an error too, `the part "rail" has 2 points "end": only
  their order tells them apart, give each a name of its own`: the first of them is not taken for the other. In what is
  not yours to name, the second is `end#2`, as in any path.
- **A point that is not there with these settings is an error** that says the nearest name:
  `the part "pipe" has no point "outt": "out"?`.
- **`part:onto(name, point)`** gives the two points one place, one +Z and one +Y. Where the part was before does not
  matter. It stays the occurrence it was, with [its key](assemblies.md#the-key).
- **`{ facing = true }` turns the part by half a circle around the +Y of the point it goes to**, for two faces that look
  at each other, and **`{ turn = degrees }` by that many around the same +Y**, by the right hand, as `:turn("y", degrees)`
  does. With both, it is turned by their sum.
- **In a mirror, a point is where the mirror puts it**, with its +Z and its +Y mirrored. The third axis follows from
  these two, so nothing that is placed on a point is mirrored by it. A part that is mirrored, then placed with `:onto`,
  stays mirrored.
- The size of what holds a point, as that of a file that the project [corrected](kassets-toml.md#scale), moves the point
  and does not change what is placed on it.
- A [volume](assemblies.md#points-pivots-what-comes-off-volumes) is found as a point is, and so is a part that holds
  nothing. [A file](assemblies.md#with-settings-a-variant-or-a-file) gives the points that Kassets reads in it: those of
  [the files it wrote](#a-model-with-its-changes).
- A turn that is undone leaves nothing: a piece with no turn between it and the point is not turned at all.
- Pieces are placed in the order of the script, once. Nothing holds them together afterwards, and nothing says whether
  they go together: that is a rule of the project.

#### A hinge

A door hangs from its post by a point of each, and `turn` opens it. [`gate.kasset`](scripts/gate.kasset), whole:

```lua
--!strict
-- A gate: a door that hangs from a post by a point of each, wherever the post stands.

local steel = ka.material("steel", { tint = "#8d9096", roughness = 0.35, metallic = 1 })
local oak = ka.material("oak", { tint = "#b98f5d", roughness = 0.6 })

return ka.model({
	version = 1,

	settings = {
		ka.angle("open", 0, { min = 0, max = 90, note = "How far the door is open" }),
	},

	motions = { ka.motion("open", "open", 0, 90, { seconds = 2 }) },

	make = function(s)
		local post = ka.part("post", {
			ka.box(0.1, 2, 0.1, { round = 0.004 }):move(0, 1, 0):paint(steel),
			ka.point("hinge"):move(0.06, 0, 0),
		}):move(-0.5, 0, 0)
		local door = ka.part("door", {
			ka.box(0.8, 1.9, 0.04, { round = 0.004 }):move(0.4, 1, 0):paint(oak),
			ka.point("hinge"),
		})
		return ka.part("gate", { post, door:onto("hinge", post:point("hinge"), { turn = -s.open }) })
	end,
})
```

- **`:turn` on a point goes around the origin of the model**, as on all that is placed, and not around the point:
  `post:point("hinge"):turn("y", -s.open)` carries the hinge around that origin, and the door with it, away from its
  post. Write `{ turn = -s.open }` in `:onto`.
- **A turn of the door before `:onto` does nothing**: `:onto` gives it that of the point.
- `turn` goes around the +Y of the point. A hinge that lies along another way is a point whose +Y is along it: that of a
  lid that opens upwards is `ka.point("hinge"):turn("z", 90)`, in the box and in the lid.
- [The movement](movements.md) is declared as any other: only the door moves along it.

### What a part is made of

A material is how a surface looks. **A matter is what a part is made of**: a wall is concrete, painted or not.

```lua
local raw = ka.material("raw", { tint = "#8c8379", roughness = 1 })
local concrete = ka.matter("concrete", { pieces = 0.25, inside = raw })

return ka.part("wall", { body, sign }, { matter = concrete })
```

- **The name is what a game finds its own numbers by.** Kassets knows no strength, no damage and no weight.
- **`pieces` is the size of the pieces that the part is broken into**, in metres, 0.01 at least: smaller ones are dust.
  `inside` is the material of the faces that a break shows, that of the shape without it. `seed`, a whole number as that
  of [`ka.random`](#a-number-of-chance), gives other pieces: without it, it is 0, so they are always the same. Without
  `pieces`, a matter is a name only, and `inside` or `seed` is then an error: it would do nothing.
- **What a part holds has its matter**, unless it says its own. A point and a volume have none.
- **Nothing says that a part has none.** To keep one whole in a part that is broken, give it the matter without `pieces`,
  `ka.matter("concrete")`: it is still concrete for the game.
- **It stops at a model that is placed**, a file too: that model is one output for an engine, the same wherever it is
  placed, so what places it cannot change what it is made of. Say it in the script of that model. `matter` given to
  `:make` is an error that says so, and a matter with `pieces` on a part that holds nothing but such models is a warning.
- **Pieces that are too large leave a part in one**, as those of 3 m do of a wall of 2 m: it is a warning, as nothing of it
  can come off. Half of its longest side or less gives several. A crumb is
  no piece, so a thin pole on a disc may stay in one all the same: the build says it, and `ka validate`, which breaks
  nothing, does not.
- It is written once, in a `.luau` that several scripts ask for with `require`, as the materials are. `id` is the name it
  had, once it is renamed, as for a material. One name has one `id`, and one `id` has one name, or it is an error with the
  line of the first.
- **How it breaks is of each call.** `pieces`, `inside` and `seed` may differ from one `ka.matter("concrete", …)` to
  another: it is one matter for the game. So a wall whose `seed` or `pieces` is a setting is placed twice in a street, and
  each breaks in its own way.
- **It changes nothing else**: neither a shape, a picture, [a key](assemblies.md#the-key), nor an export of one model. A
  [movement](movements.md) does not change it.
- `ka inspect` says the matter of each part.

**The pieces are for a project that turns `destruction` on**, in [`kassets.toml`](kassets-toml.md#modules). A script is
understood either way. Where it is on, [the build for an engine](engine.md#what-is-broken) has them, and `ka validate` says which parts cannot be broken, but for too many pieces: `ka inspect --pieces` says that. A part that is broken is one closed
shape that a script makes. Two boxes in one part are two shapes: give each its own part. A [sign](#a-sign) is no shape
more, as it is cut in the faces of the one it lies on.

A wall with a window is one shape: an outline with a hole, drawn on the ground, made thick, then stood up.

```lua
-- window.kasset
local concrete = ka.matter("concrete", { pieces = 0.25 })

return ka.model({
	version = 1,

	make = function()
		-- 4 m wide and 3 m high. The third number of a corner is its height once the wall stands.
		local wall = { { 0, 0, 0 }, { 4, 0, 0 }, { 4, 0, 3 }, { 0, 0, 3 } }
		local window = { { 1.5, 0, 1 }, { 2.5, 0, 1 }, { 2.5, 0, 2.2 }, { 1.5, 0, 2.2 } }
		-- 0.2 m thick. Turned so, its foot is on the ground, its front at 0 and its back behind.
		local standing = ka.extruded(wall, 0.2, { holes = { window } }):turn("x", -90)
		return ka.part("wall", { standing }, { matter = concrete })
	end,
})
```

- **What is of several parts is held together by the game.** A crate of six boards is six parts, each with its pieces,
  and [no contact goes from one to another](pieces.md#contacts).
- **It breaks as concrete does, whatever its name**: a wall of bricks does not break along its joints. For that, each
  brick is a part.

### A number of chance

`ka.random(seed, name, min, max)` depends on these four, and on no other call. `math.random` is a line of
numbers: one call more moves all those that follow. [The books of a shelf](assemblies.md#repeating-with-a-chance)
show what it is for.

- `seed` is a whole number from 0 to 9007199254740991, which is 2^53 - 1. `name` is one line of 300 letters at most.
  `min` and `max` are finite, and `min` is not over `max`.
- **How it is found does not change**, as it is a part of `version = 1`. It can be computed again in any language, with
  numbers of 64 bits (IEEE 754) that are rounded to the nearest:

1. The text is the seed in decimal digits, `1` and never `1.0` nor `1e3`, a line end (the byte 10), then the name, in
   UTF-8 as it is written. Nothing comes after it.
2. Its SHA-256 is read from its first byte, the highest bit of each byte first. The first 53 bits are a whole number:
   that of the first 14 hexadecimal digits, divided by 8 and rounded down.
3. `share` is that number divided by 2^53. It is exact, from 0 up to 1, which is never reached.
4. The number is `min + share * (max - min)`, rounded after each of the three operations. When `max - min` is too large
   for a number, all is done with the halves of `min` and `max`, and the result is doubled.
5. When this was rounded up to `max`, it is the number just before `max`. When `min` and `max` are the same, it is that
   one.

For the first line below: `printf '1\nbook_1 thick' | sha256sum` starts with `871a48aa967a06`, which is
38028021257894406. Divided by 8, it is 4753502657236800.

| | |
|---|---|
| `ka.random(1, "book_1 thick", 0, 1)` | `0.5277448097681159` |
| `ka.random(1, "book_1 thick", 2, 5)` | `3.5832344293043477` |
| `ka.random(1, "book_2 thick", 2, 5)` | `2.7786512503907423` |
| `ka.random(2, "book_1 thick", 2, 5)` | `4.896717815896824` |
| `ka.random(0, "", 0, 1)` | `0.6021594504285696` |
| `ka.random(0, "a", -1, 1)` | `-0.8966212190027252` |
| `ka.random(9007199254740991, "étagère", -10, 10)` | `-9.856275944256456` |

### In the code

`kassets_script::model` runs a script and gives the `Model` that a reader gives. What shows a model, puts
changes on it or writes it does not see where it comes from. Beside it come the settings with their values,
those that `make` read, and the time taken by the scripts and by the shapes. The files that were used come
too, even when the script fails: scripts, textures, variants and files that are placed, places given by hand, and those
that were not found. They are what to look at to know that the model is no longer the right one.

- **One table says every function** (`api.rs`): what it takes, its options, their units and limits, and a
  sentence for each, with the mistakes that are easily made and a script that uses it. The check comes from it,
  and so does all that `ka api` says. A test compares it with what the interpreter gives to a script, both
  ways. Others run every script and every mistake it shows.
- A part that is there twice is two parts that share their shapes. One that is mirrored holds mirrored shapes
  and is not itself mirrored: many tools turn such an object inside out.
- Two parts that were made apart share their mesh too when it is
  [the same to the last bit](assemblies.md#one-mesh-for-one-source): a `:make` in a loop gives one mesh.
- `Made::made_of` says the calls to `:make` that gave each part, which its copies keep:
  [what an assembly is made of](assemblies.md#what-it-is-made-of) comes from it. It holds the labels too.
- A part has one surface for each material, in the order they are first met.

| What | At most |
|---|---|
| Things in a part, parts in a model | 100,000 |
| Parts inside each other | 100 |
| Models made inside each other | 50 |
| Settings of a model, words of a choice, calls to `ka.model` | 1,000 |

### Later, and not in the first set

| | Why it waits |
|---|---|
| Unions, and one shape taken from another | The demo chair needs none: shapes go into one another. They need a library of solids, and give poor edges on a light model. A cut by a plane is there |
| Boxes for collisions | A box for each part is easy to compute, and each engine wants it in its own way. With the first who needs it |
| `:smooth(degrees)` | Until 40 is wrong for something |
| Settings that are a text or a colour | The colour of a part is changed in the window already |
| Bones, animation, scenes | |

### The demo chair

[`chair.kasset`](scripts/chair.kasset) and [`caster.kasset`](scripts/caster.kasset) make the chair of
`assets/demo`, with the same names of parts, that is made today by [`build.py`](../assets/demo/build.py).
Ten settings:

| Settings | What is seen |
|---|---|
| As written | 0.687 x 1.057 x 0.671 m, 35,660 triangles; 11,968 in light |
| `arms = false` | Both armrests go away, with their height |
| `width = 0.62` | 0.806 m wide. The armrests, the bar and the star follow; the casters keep their size |
| `base = "legs"` | Four legs in place of the star, the casters and the gas lift. 18,748 triangles |

The figures are those of the tests, but for the width of 0.806 m, which is of the reader of the mockup: that one
cuts round things a little otherwise. The tests also run the three scripts of this page with each setting at its
lowest and at its highest. The CI checks those scripts, and those that `ka api` shows, against [its
types](#in-an-editor), in strict mode.

[`corner.kasset`](../assets/demo/corner/corner.kasset) puts that chair in a corner to read in: it is the example of an
[assembly](assemblies.md).

## Closed in

A script is a program, and it comes with a folder that somebody else made. Two walls: it is run only when
that is asked, and it can reach nothing.

### When it runs

**A folder that was just opened runs nothing.** Its scripts are listed, with a sign in place of their
picture. When one is chosen, the place of the picture asks: `Run the scripts of workshop`, or `Read it`.

- It is asked for the whole project, once. File by file, one would click without reading.
- **What is remembered is the real path of the root of the project**, in the state folder of the user. It
  is never in the project: a folder does not say of itself that it can be trusted.
- What comes later in this project, by `git pull` too, runs without a question. That is the price, and the
  reason for the second wall. `ka trust --remove` takes it back.
- On the command line, a script that is named is run: naming it is asking, for that script and those it
  requires, and nothing is remembered. A command on a folder runs its scripts when the project is trusted,
  or with `--trust` for that time only.

### The list of the trusted projects

`kassets/trusted.toml`, in the state folder of the user (XDG), written for them alone:

```toml
version = 1
projects = [
  "/work/workshop",
]
```

`version` is raised for any change that an older Kassets would read as more than what was allowed.

**What is trusted is a path**, as in other tools: the one of [the root of the project](variants.md#the-root-of-the-project),
once every link is followed, to the letter.

| | |
|---|---|
| A link to a trusted project | The same project |
| A folder of a trusted project | The same project, whatever was put there, a clone of another repository too |
| A folder that was trusted, in a repository where nothing of Kassets is kept | The project is the repository: it is asked. The yes to the folder does not grow |
| A folder of a trusted project, opened, when it has a `kassets.toml`, a `kassets/variants/`, a `kassets/views/`, a `kassets/looks/`, a `kassets/references/`, a `kassets/exports/` or a `.git` of its own | Another project: it is asked |
| The folder around a trusted project | Another project. When something of Kassets comes there, or a `.git` when the project keeps nothing, it becomes the root, and it is asked |
| A project that was moved | Asked again |
| **Another folder that comes at the same path** | **Trusted.** What a project holds changes all the time, and nothing in it says that it is still the same one. `ka trust --remove` works on a folder that is gone |
| A trusted path that becomes a link | What it leads to is asked |
| Another case on a disk that does not mind it, a second mount | Another path: it is asked |

**Some projects are never remembered**, and it is said why. They can still be run once, with `--trust` or by
the name of a script:

- the home folder, and what holds it, `/` among them: all that is ever downloaded would be trusted. One
  `kassets.toml` left in the home is enough to make it the root of a folder in it;
- a folder where every user writes and removes only what is theirs, as `/tmp`;
- a path that is not UTF-8: a text that stands for it could stand for another one;
- a project that holds the state folder of the user: it could have brought the list with it.

**Every doubt answers no.** When the list is not whole, is larger than 1 MiB, cannot be read, is a link,
belongs to another user, can be written by others, or is of another version, nobody is trusted, and it is
said. A yes sets a damaged list aside (`trusted.toml.damaged`) and starts a new one. In the other cases the
yes is refused. Without a `HOME`, there is no list.

It is written whole or not at all, by one Kassets at a time. On a disk that has no lock, it is not written:
a removal could be lost.

**What it does not close.** Who sets the environment of the user, or writes in their files, already runs
what they want. A folder that comes with a state folder beside the project, and a file that sets
`XDG_STATE_HOME` to it for another tool, is that: the tool asked before it took that file.

In the code, `Trust` of `kassets-core` holds the list. What runs a script takes a `Runnable`, which only that
module makes: from a trusted project, from `--trust`, or from the name typed on the command line. So the
check cannot be forgotten.

### What it can reach

[`mlua`](https://docs.rs/mlua/0.12.3) 0.12.3, with its feature `luau`, holds the interpreter. It is a
dependency of weight: C++ that is compiled with Kassets.

| | Given by the interpreter | To be done by Kassets |
|---|---|---|
| Files, network, programs | Luau has no `io`, no `package`, no `loadfile`; its `os` only tells the time ([sandbox](https://luau.org/sandbox)) | `require` and the textures are read by Kassets, in the project only, links followed and checked |
| One script that changes the functions of another | `Lua::sandbox` makes them read only | |
| Time | `Lua::set_interrupt` is called at each call and each turn of a loop, and can stop the script | 5 s in all, and `Stop` before that |
| A long function of the library | The search of a text calls the interrupt too (`lstrlib.cpp`). Others do not | A limit on the sizes given to `string.rep`, `table.create` and the like |
| Memory | `Lua::set_memory_limit` for what the script holds | A limit in bytes and in triangles for the shapes, counted before each is made |
| Where it stopped | The line and the calls (`Lua::traceback`, `Lua::inspect_stack`) | |

It runs on a thread of its own. A fault of the interpreter itself would still take the window away with it:
a process apart would not. It is not done at first, and nothing in this design prevents it.

### The same result everywhere

The same script, the same settings and the same version of Kassets give the same model on every machine.
Two people on one project and the pictures of the CI rely on it. (`made` does not: it is a number of what
goes in.) Luau does not promise it:

| What differs | What is done |
|---|---|
| `math.random` starts from an address and the time (`lmathlib.cpp`) | It starts from a number that is always the same, and `math.randomseed` is taken away. [`ka.random`](#a-number-of-chance) has no start: it is made from what it is given |
| `os`, `gcinfo` | Taken away |
| `math.sin`, `exp`, `pow`… are those of each system, and the compiler computes some of them in advance | Replaced by those of a Rust library, `^` included, in the interpreter as in the compiler: [how](closed-scripts.md#the-same-thing-each-time) |
| `pairs` over tables or functions as keys goes in the order of their addresses, and `tostring` shows it | `tostring` gives no address. An order that depends on such keys is not found by Kassets: it is said in the document of the functions |
| A processor that multiplies and adds at once | Not verified on ARM |

`version = 1` is the one of the functions. It is raised when one of them changes what it gives, and a script
of a later version is not run, with a sentence that says so.

## Settings, changes and variants

One model is made in this order: **the settings, then the script, then the changes on top.**

A variant holds both, and only what differs:

```toml
version = 1
name = "Meeting room"
model = "furniture/chair.kasset"
content = "1f0b…"

[settings]
base = "legs"

[[change]]
on = { object = "chair/frame/seat", material = "fabric" }
texture = { color = "leather/leather_tan_02.png" }
```

| Gesture | Where it is written |
|---|---|
| A setting is dragged, a part is tinted | The trial, as today, and nowhere else |
| `Keep` | A variant. Never the script |
| `Save` | The script, and only its text |
| `Write them in the script`, in the menu of the settings | The values become those of the script, in its text, which is then not saved. The settings of the trial go away |
| The texture, the tint, the layers of a part | **Never in the script.** They stay in a variant |

- **Why changes never go into the script**: to write `paint(fabric)` otherwise in a program, one must know
  what `fabric` is used for elsewhere. A setting is one number on one line, and can be written rightly. Who
  wants the leather in the script writes it there.
- `Write them in the script` only replaces a value that is written as such. `ka.length("width", WIDE, …)`
  is left alone, and said: [how it is found](#settings-written-in-the-text).
- **The names of the parts are the thread.** A change says `chair/frame/seat`, and the script says that
  name.
- **A part that the settings take away keeps its changes, in silence.** Without armrests, their leather
  waits; with them again, it is there. [How it is told from one that is gone](#a-part-that-sleeps).
- `content` is the SHA-256 of the script alone. It serves to find it once it was moved, and nothing else.
- [Trials](changes.md#where-a-trial-is-kept) get `[settings]` as well. A text that is not saved is not a
  trial: it is [kept in the state folder too](#a-text-that-is-not-saved), as a text.

### The settings in a file

- **Only what differs from the script is written.** A setting that is not there is the one of the script, also
  when the script changes it later.
- **What was written stays, also when the script comes to say the same.** With `width = 0.62` kept, a script
  that goes from 0.50 to 0.62 changes nothing, and one that then goes to 0.70 leaves this variant at 0.62.
  The line goes away when the setting is given the value of the script by hand. A setting that was at the value
  of the script when the variant was kept has no line: it follows the script.
- **A number is written as a person does**: `0.45`, not `0.449999988`, and `4` for a whole one. What a file
  says is read as it is.
- **The order is the one of the script**, and what is there does not move: a new setting goes after the one it
  follows. The lines that say the same are not touched, to the byte.
- **What the script does not take is said, and stays in the file**:

| In the file | What the model is made with |
|---|---|
| A number out of the limits | The nearest limit |
| `2.7` for a whole number | The nearest whole number |
| A number for a switch, a word that is not a choice any more | The value of the script |
| A setting the script does not have | Nothing. The name that may be the right one is told |
| What no setting can be: a list, `nan`, a name with a space | Nothing |

A value that is typed on the command line is another thing: a name or a value that the script does not take is
an error.

**An older Kassets keeps `[settings]` and shows nothing of it**, as all it does not know. So `version` is not
raised. It may say that a variant was changed since its trial began, as it does not count the settings.

### Settings written in the text

`Write them in the script` changes the values of the settings in the text, and nothing else in it.

- **A value is written as such** in a call of `ka` by its name, with the name of the setting and a value that are
  both plain: `ka.length("width", 1.20, …)`, `-5`, `true`, `'star'`. One that is computed is not, were it `(1.2)` or
  `2 * 0.6`, nor one that comes from another script. What is in a comment or in a text is not looked at.
- **The place is proven, never guessed.** The new text is run as it is written. It is taken only when it gives the
  settings that were tried, with the same limits, the others as they were, and the same model to the last point. So
  the right one of two models that both have a `width` is found, and a setting that two of them share is left when
  the other would change too.
- What is left stays tried. When all is left, the text does not change.
- **A number is written as a person does**, with as many digits after the point as there were at least: `0.90` over
  `0.80`, `1.25` over `1`. A word keeps the quotes that were there.
- It is only for the model without a variant: the settings of a variant are its own, and stay in its file.
- After 10 s, or 40 runs of the script, what is not found yet is left.

In the code, `values` of `kassets-core` reads the text, and `inscribe` of `kassets-script` runs it.

### A part that sleeps

A change whose part is not there is one of a part that sleeps, or of one that is gone. The names alone do not
tell them apart: the script does. **It is only run when a change does not find its part**, in the
background:

1. what was made to be shown is remembered, for one text of the script: a part that was seen once sleeps;
2. for what is still not found, the script is run as it is written;
3. then with the settings of each variant and each trial that still misses a part, each settings once.

What none of these gives is gone, and [the parts that may be it](changes.md#a-part-that-is-gone) are proposed
as today, among those that are shown.

- **The limit**: a part that only comes with a setting that nobody keeps, and that was not shown since the
  window was opened, is said to be gone. A lamp is off in the script, was lit in a trial, tinted, then put out:
  the next day nothing remembers it. Its changes are still there, and come back with it.
- When the script does not run, or more than 20 runs would be needed, nothing is said of these parts.
- An object that sleeps is not looked at for the material it wears: that is seen once it is back.

In the code, `Sleeping` of `kassets-script` runs the script, and `lost_but` of `kassets-core` takes what it
knows.

## The window

The [mockup](mockups/scripts/README.md) shows it, and says why. [The script is there
beside its model](window.md#the-script-beside-its-model), and is [written there](window.md#writing-it). In short,
with what is still to come:

- **`Parts | Script`, at the top of the panel** (`Ctrl E`). The same model, the same view; a dot on the side
  that has something not saved or not kept.
- **Parts**: the settings above, the parts under them. The panel is 300 px, so it is either the settings or
  the part that is chosen: the other one folds to its title. This is [there](window.md#its-settings); the rest
  of this list is not yet.
- **Script**: the panel widens to 42 % of the window, 600 px at most, and the model stays beside. One tab for
  each script it uses.
- **What is typed is run at once.** On an error, the last good model stays, with a line over it that says so;
  the message is at the foot of the text, and [leads to its line](window.md#where-it-is-wrong).
- **A part leads to its lines, and a line to the parts it makes.** Kassets [notes the calls that led to each
  shape](#the-lines-of-a-part). It is built: see [`window.md`](window.md#from-a-part-to-its-lines-and-back).
- **Saved by a button** or `Ctrl S`, with its `Undo`. What another editor saves is seen at once. When the
  text of the window is not saved either, it asks: `Take it`, or `Keep mine`.
- **`Export`** is in the line over the picture, with the number of those that are out of date. It is built: see
  [`window.md`](window.md#exporting-a-script).

### A text that is not saved

It is kept in `kassets/texts/`, in the state folder of the user (XDG), a file for each script, for them alone. It
is TOML: the real path of the script, the model it was typed beside, the whole text, and the SHA-256 of the file it
was typed over, which tells whether that file changed meanwhile. The [places given by
hand](assemblies.md#places-given-by-hand) of a model are such a text too.

- Its `version` is `1`. It is raised when one of these changes its meaning, and only then.
- It is written a moment after the last key, and twice a second at least under a hand that does not rest. It is
  written whole or not at all, and removed once the text is saved or given up. What the disk refuses is [tried
  again](window.md#what-is-tried-is-not-lost).
- **None is ever removed for its age**, for a text is work. There are 200 at most: one more is not kept, which is
  said once, and stays in the window. A text has 1 MiB at most, as a script.
- The file is read as one that anybody could have written: a damaged one is renamed beside and said, one of a
  later version is left, and no other text of that script is kept until Kassets is updated: it is said, and what is
  typed stays in the window. It gives a text to show, and no right: a text of a project that is not trusted is shown,
  and not run.
- **One whose script is gone is not lost**: it is [said when the folder is opened](window.md#a-text-without-its-script),
  and `Save` makes the file again, over nothing.
- Two windows that type in the same script do not see each other's text: the last to write is kept there. On the
  file of the project, `Save` asks as for any other tool.

In the code, `kassets_core::typed` compares and saves the texts, and `kassets_core::unsaved` keeps them. A
`Runnable` carries those the window gives; the command line and the exports give none.

### The lines of a part

When a script makes a shape or a part, or names one, Kassets looks at the calls that run: the script and the line of
each, from the innermost, 100 deep at most and each line once. What is made at the same place shares one list. The
script [sees nothing of it](closed-scripts.md#the-doors), and the model is the same.

`Made::lines` gives them, for a part as for its shapes of one material, with the SHA-256 of each text that ran: this is
how the window knows that a text it shows is not that one any more.

In the tests of the CI, which are little optimised, a model of ten thousand parts, each made ten calls deep, takes 0.82 s
instead of 0.72: some 5 µs each time. On the demo chair, which takes 0.1 s there, it is not seen.

## The command line

| Command | |
|---|---|
| `ka api [name] [--json \| --luau]` | The functions: all of them in one page, one with an example, or the types for an editor |
| `ka new <file.kasset>` | A script that runs, with one setting and one part |
| `ka inspect <script> [--set name=value]... [--detail light] [--variant <name>]` | As for a file, with the settings, their limits and the exports |
| `ka render <script> [--set name=value]... [--detail light] [--variant <name>]` | As for a file |
| `ka validate <script or folder> [--trust]` | Runs it as written, then each setting at its limits, each choice and each switch, one at a time |
| `ka export <script> [--to <file>] [--set …] [--variant …] [--detail …]` | Writes the file and its record |
| `ka export --all [--check \| --trust]` | Writes again those that are out of date. `--check` only says them, with the code 1 |
| `ka export --all --plan`, `ka export --all --engine` | What [an engine gets](engine.md#what-an-engine-gets): said, then written |
| `ka engine set <script> always\|on-demand\|never [--variant …]` | Whether it gets that model |
| `ka trust [<folder>] [--remove]` | [See above](#when-it-runs) |

`ka api` comes from [one table in the code](#in-the-code). The functions, their check, the text, the JSON and the
types are made from it, so none can say something else.

`api`, `new`, `inspect`, `render`, `validate`, `export` and `trust` are built: [`cli.md`](cli.md#a-script) says them whole.
`inspect` does not say the exports yet.

**From nothing to a chair**, for an agent who never saw Kassets:

```text
ka api                                              what exists, in one page
ka new chair.kasset                                 a script that runs
ka render chair.kasset --output chair.png           what it looks like
ka render chair.kasset --set arms=false --output …  the same without armrests
ka render chair.kasset --set arms=false --beside chair.kasset --output …
                                                    without them, beside the chair as it is written
ka validate chair.kasset                            all its limits
ka export chair.kasset --to chair.glb
```

An error says the file, the line, what is wrong and what may be right:

```text
error: chair.kasset:78: there is no setting "widht": "width"?
```

Under `--json` it has `line` and `file`. The code is 1, as for a file that cannot be shown. A value of `--set` that
the script does not take is a wrong command: the code is 2.

### In an editor

`ka api --luau` writes the types of `ka` for the tools that read Luau. They then find errors before a run, and
complete the names:

```
ka api --luau >ka.d.luau
luau-lsp analyze --platform=standard --definitions=ka.d.luau common.luau
```

[`luau-lsp`](https://github.com/JohnnyMorganz/luau-lsp) works in several editors. There, the file goes in
the setting `luau-lsp.types.definitionFiles`, and `luau-lsp.platform.type` is `standard`. The file is written
again after an update of Kassets. A script needs none of it, and Kassets reads neither.

**A `.kasset` is Luau under another name**, and the tools only know `.luau` by themselves. `ka new` writes nothing
for them: two lines do it, once for a project.

- In VS Code, `.vscode/settings.json` gives it the language of Luau: `"files.associations": { "*.kasset": "luau" }`.
- On GitHub, `.gitattributes` colours it as Luau: `*.kasset linguist-language=Luau`, with
  `*.kasset text eol=lf` for [its exports](#an-export-and-what-it-was-made-from).

What the tools of Luau do not do with it, as `luau-lsp` 1.71.0 does: `luau-lsp analyze chair.kasset` refuses to open
the file, and `require("./chair.kasset")` is an `Unknown require` for it, as it looks for `chair.kasset.luau`. The
types of what a model gives through `require` are so unknown to it: Kassets knows them when it runs. What an editor
does with `files.associations` beside it was not tried.

What a value may be has a name, for the functions one writes: `Shape`, `Part`, `Thing` (one or the other),
`Material`, `Setting`, `Model`, `Colour`, `Path`, `Point`, `Way`, `Ring`, `Axis`, `Detail`, `Settings` (what
`make` is given) and `Values` (what `:make` is given).

| `--!strict` finds | Only a run finds |
|---|---|
| A function, an option or a picture that does not exist: `ka.bxo`, `{ rond = 0.1 }` | A number out of its limits, a radius that has no room |
| What is missing: `ka.box(1, 1)`, a setting without `min` | A point with too few numbers: a list of Luau has no length |
| A value of another kind, a word that is not one of the list: `:turn("up", 90)` | A colour that is not one, a file that is not there |
| A function of a part on a shape, `.move` for `:move` | `print`, `os` and what else Luau has and [a script has not](closed-scripts.md#the-doors) |
| What is no list where one is asked for | Something else than a shape or a part in the list of `ka.part` |
| `make` or the function of `:warp` that gives back something else | **`s.widht`**, unless the settings are given a type |

**The names of the settings are texts given to a function, and no type can be made from them** that both checkers
of Luau read. So `s` may hold anything, until one says what it holds:

```lua
make = function(s: { width: number, arms: boolean })
```

`s.widht` is then found, and `s.arms * 2` too. Nothing says that this type and the settings are the same: a run
does. Two more things to know: a list that is filled with shapes and with parts is written
`local things: { Thing } = {}`, and options are written where they are given: the new checker refuses those that
were kept in a variable, right or not.

**The CI checks with `luau-lsp`, and not with the `luau-analyze` of Luau**: that one takes no file of
definitions in 0.748, the version that Kassets is built with. `tools/luau-lsp.sh` takes version 1.71.0,
which holds Luau 0.750, by its number and its SHA-256. The scripts are checked by both of its checkers of types,
the old one and the new one, as an editor may use either.

## Export

**GLB first, FBX right after**, both static: the tree, the shapes, the materials, the pictures.

GLB comes first because it is open and written whole in one specification, holds roughness and metal, and is
read back by Kassets: an export that is read again must be the same model. FBX is what several engines read
best, so it does not wait for the rest.

**The writing of a GLB is there**: `kassets_core::glb::write` takes any model, says what the file does not hold
as the model does, and does not replace a file that Kassets did not write. `kassets_core::export::as_seen` puts
the changes of a variant or a trial on the model before: see [below](#a-model-with-its-changes). So is
[the command](cli.md#export), and [the button of the window](window.md#exporting-a-script), with the pictures
inside the file. **So is [that of an FBX](#what-an-fbx-asks)**, with its pictures beside it: a name that ends with
`.fbx` asks for it.

| | GLB | FBX |
|---|---|---|
| Units | Metres, Y up | Centimetres, Y up, said in `GlobalSettings` |
| Pictures | Inside, or in `<name>_textures/` beside it | In `<name>_textures/`, the same way |
| Roughness, metal | As they are, in one picture for both | [No place of their own](#what-an-fbx-asks) |
| A tint over a picture | [A new picture](#a-model-with-its-changes) | A new picture |
| Layers | Not at first, and it is said before the export | The same |
| [Zones](zones.md) | An object of their own. Their soft edge is lost, and it is said | The same |
| [Labels](assemblies.md#the-label) | Not written, and it is said | The same |

What an engine needs of a whole project, its models apart and a description of them, is
[the build](engine.md): another thing than these files.

An export is made from what is saved and kept. When something is not, the button says `Save and export` or
`Keep and export`: a file whose script exists nowhere could never be made again. When both wait it says the first,
and does both.

### A model with its changes

What is written is what is seen, for the model of a script as for that of a file. The sources are only read.

- **A texture** takes the place of the pictures it [replaces](changes.md#a-texture). If one of its files cannot
  be read, the part is as it was opened, and the file is said.
- **A tint over a picture is a new picture**, by [the formula of the changes](changes.md#a-tint), made once for
  all that wear it.
- **`pattern` is in the texture coordinates of the surface**, and not in the transform that a material may make
  of them: every tool reads the first, and the parts of one wood keep one material. A surface that is
  shared by two parts with two patterns is written twice. Coordinates that no picture reads any more give their
  place.
- **A material worn in two ways is two materials.** The one that nothing precise was said of keeps its name; one
  that stands out is `Wood - seat`, after the first part that wears it, then `Wood - seat 2`. A colour that
  changes does not change a name.
- **The colours of the corners of a model that was read are written** with its shapes, in `COLOR_0` of a GLB and
  in a `LayerElementColor` of an FBX. Under a tint, or the colour of a texture, only their opacity is left, and
  nothing when it is whole. A script gives none.
- **A hidden part is not there**, nor is what held only that. One whose materials are hidden, and which holds
  parts that are seen, is an empty node.
- **A part that shows nothing and holds nothing is a point**, and is written. Kassets reads it again from a file
  of its own only: elsewhere it may be a bone or a camera.

What a file cannot hold is said, each in a sentence:

| What is seen | What is written |
|---|---|
| Layers | Nothing |
| The soft seam of a texture laid along the three axes, where a surface faces two of them | An edge |
| The metal set on a glass | The metal of the model |
| A texture with a length of its own on a material with holes | It is laid as the holes: the two are one picture |
| A roughness that is worn over a metal laid another way, or the contrary | The mean of the one of the model, unless it is the same everywhere |

Bumps are lit a little apart in two places. A file turns them by the tangents of the corners, as every tool
does, and Kassets turns those of a texture that is worn by the coordinates of each triangle: the two differ on
a round shape with few triangles, and where the coordinates are slanted.

### What an FBX asks

Its format is not published. It is known from [what Blender's authors
wrote](https://code.blender.org/2013/08/fbx-binary-file-format-specification/), and was compared with
`assets/demo/chair.fbx`, which is a 7400.

- **A header of 27 bytes, then records**: where it ends, how many properties, their length, a name, the
  properties, the records inside, and 13 empty bytes after those. In 7400 the numbers are of 32 bits; from
  7500 they are of 64, and the empty record is 25. We write 7400.
- **Lists are compressed or not** (zlib). Not, at first: one thing less to be wrong.
- **An end** whose meaning is not known. What other tools write is written: 16 bytes that are always the same,
  4 zeros, then as many as it takes to be at a multiple of 16 (16 when it is there already), the version, 120
  zeros, and 16 more bytes. The bytes are those of `assets/demo/chair.fbx`; the zeros were counted in sixteen
  files that Blender wrote, one for each place the end can start at. `FileId` and `CreationTime` go with it.
- **What must be there**: `FBXHeaderExtension`, `GlobalSettings`, `Definitions` with the count of each kind,
  `Objects`, `Connections`.
- **`Objects`**: a `Model` for each part, a `Geometry` for each shape (corners, polygons whose last index is
  `-i - 1`, normals, places on the picture, material of each polygon), a `Material`, and a `Texture` with its
  `Video` for each picture.
- **`Connections`** say everything else: a shape in a part, a part in another, a picture on a property of a
  material.
- **A material is a Phong.** Colour and normals have their place. The demo chair puts its roughness on
  `ShininessExponent`, as its exporter does; metal has none. Engines read it each in their own way, if at
  all.

**The tree of the parts, their shapes, their materials and their pictures are there**: `kassets_core::fbx::write` takes a whole
model. The corners at the same place are one, the normals and the places on the picture are written. The numbers of the objects are counted and the date is always the same: a model gives the same
bytes each time.

- **A place is a move, a turn and a size** (`Lcl Translation` in centimetres, `Lcl Rotation` in degrees around
  X, then Y, then Z, `Lcl Scaling`). A mirror is one negative size; half a turn is a turn, not two negative sizes, as in a GLB.
  A part that is sheared by more than a tenth of a millimetre in a metre is refused, as in a GLB: an FBX cannot say it.
- **A mesh that several parts use is written once.** Its surfaces are one after the other, in their order.
- **The colours of the corners are in sRGB**, in one layer for the mesh: a surface that has none is white there.
- **A count read in Blender may be lower.** Both FBX importers of Blender 5.3 keep one triangle of those of a mesh
  that have the same three corners, whichever way they face; its GLB importer keeps them all. Two boxes of 1 m
  in one part have 24 triangles: 22 are left when one is on the other, and 12 when they are in the same place.
  The file holds the 24, and nothing is taken out of it: `ka inspect` says
  [how many have the same corners](cli.md#the-same-corners).
- **A part without a mesh is a `Null`.** Kassets reads it again as a point from a file of its own only.
- **Two parts of the same name keep it**, and are read back in their order: `leg`, then `leg#2`. A tool that
  finds a part by its name alone finds one of the two.
- **A file of Kassets is read as it declares**: in that of another tool, the axes and the unit are guessed from
  the parts at the root.
- **Materials are linked to the parts, never to a shape**: each part that uses a mesh has all the materials of that
  mesh, in the same order, and each polygon says which of them it wears. Two surfaces of a mesh with the same
  material are one when they are read back. One that nothing uses is written too, as in a GLB.
- **A surface without a material** has none when the rest of its mesh has none either. Beside others, it would take
  the first of them: it is given a neutral one, `no material`, and the export says so.
- **The values are where Blender puts them**: the roughness in `Shininess`, as `((1 - roughness) × 10)²`, the metal in
  `ReflectionFactor`, the opacity in `TransparencyFactor` and `Opacity`, a light stronger than 1 in `EmissiveFactor`.
  Of the two importers of Blender 5.3, the older one reads them all. The newer one reads neither the metal nor the
  opacity of a file that Blender did not write.
- **What a Phong has no place for is in properties of Kassets**, as those a user adds: `KassetsTransparency` (`opaque`,
  `cutout`, `blend`), `KassetsCutoff`, `KassetsTransmission`, `KassetsDoubleSided`. Kassets reads the same material
  again. Another tool does not know them, so the export says which material is cut out, lets light through or is
  seen from both sides.
- **The pictures are in `<name>_textures/`**, and the file says where from its own folder, with `/`. It says the same
  in the fields where other tools put a whole path: that one would be of the machine it was written on.
- **What a material says over a picture is in the picture**: many tools take the picture in place of the value. A
  colour, a roughness, a metal or an opacity that multiplies one makes a new one, and the value is then 1. What
  is one number is a grey picture, whatever channel it came from. A picture that nothing changes keeps its bytes.
- **Each picture is on a property**: `DiffuseColor`, `TransparentColor` (the same one, for its alpha), `EmissiveColor`,
  `NormalMap` with its strength in `BumpFactor`, `ShininessExponent` for the roughness, `ReflectionFactor` for the
  metal. The occlusion has none: it is on `KassetsOcclusion`, which only Kassets reads, and the export says so.
- **How the pictures lie is in the coordinates of the corners**, when all those of a material that read the same
  coordinates lie the same way. Otherwise each `Texture` says its move, its turn and its size. One that is sheared is
  put straight, and one that is mirrored past its edges is repeated: both are said.
- **A material of Kassets without a picture has none**: when its file is read again, no picture is [looked for by
  name](textures.md), as is done for that of another tool.
- **1,000 parts inside each other at most**, as when it is read.

In order: one box; the tree; the materials; the pictures. Each step is read back by Kassets, then once by
hand in an engine; the pictures were by the two importers of Blender 5.3. [`fbxcel`](https://docs.rs/fbxcel) 0.9 says it writes the records; it is of 2022 and was
not tried. Writing them ourselves is a few hundred lines, and is the plan.

## Speed

**The script itself costs little.** The chair takes 2 ms a run with the interpreter of Luau 0.751 on the
machine this was written on, most of it in 284,000 points that go through `:warp`. That is without the
making of the shapes: in the tests of the CI, which are little optimised, the seat takes 25 ms (4,608
triangles, made then warped), and the star 4 ms. The whole chair takes 80 ms there: 32 in its two scripts, and
48 in the shapes, with the functions that `:warp` calls.

**Most of the time is after the shapes.** One width of the chair, in the same tests, from the second value on: 290 ms
until the model can be sent to the card, of which 31 in the scripts, 46 in the shapes, and 215 to prepare its
geometry. In `Light`: 89 ms, of which 13, 10 and 66. From the move of the hand to the picture there is 1 s, as the CI
draws with its processor. When the pictures were decoded and sent for each value, and all the light looked for, these
were 580 ms, 330 ms and 3 s. A memory of shapes would save little there.

1. **At first, everything is made again.** In the background, one run at a time. While a setting is dragged,
   the last value wins, and each model that is finished is shown: the hand sees whole models, a little late,
   never a frozen window.
2. **What did not change is not made again**: a picture whose file is the same, by its real path, its date and its
   size, is neither read, nor decoded, nor sent to the card again, as long as a model that has it is there. It
   leaves with the last of them.
3. **What is known to change is not computed during the gesture**: the small pictures, the masks of the layers,
   what is checked and measured of the model, and how far each piece is from the others wait for the hand to rest. So does the exact light: under the hand, one direction of four lights the model,
   or of eight when it is very large, and the others come over the images that follow.
4. **A shape made from the same numbers is not made again**: a wheel does not change when the back leans. The
   window keeps what `ka.box`, `ka.turned`, `ka.swept`, `ka.extruded` and `ka.skin` gave to the model that is looked at, by
   all that they were given, to the last bit, and by the detail. What it keeps [is bounded](window.md#the-memory) and
   never on the disk. A shape that is taken counts in the [limits](closed-scripts.md#what-bounds-it) of the run as if it
   was made. Only the time differs: a model that takes too long from nothing, as for an export, may be made in the
   window. Past some 380,000 triangles of shapes that are all different, fewer and fewer are kept from a run to the
   next. `:warp` is left out, as its function cannot be compared, and so is what starts from another shape, as
   `:cut`. **Each `make` still runs, each time**: it may read what is around it, as a counter or a table of a module, and
   nothing says so from outside. The command line and the exports make all from nothing.
   **A part whose shapes are all taken so is not laid again either**, when it has the same name, its shapes are at the
   same places in it, and their materials have the same patterns and the same places in the list of the model: its mesh
   is that of the run before. It may be moved, turned, or there four hundred times. A new material that comes before
   the others moves them all, and their parts are laid again once. One shape that is warped, cut, divided or signed, or
   whose pattern is laid with `:lay`, and its whole part is laid each time.
5. The camera does not move while a setting is dragged. It steps back at the end, if the model left the
   picture.
6. Small pictures of the library are made from the light one, once the project is trusted.

A script that takes too long is said after half a second, with `Stop`.

**A model that follows the hand by jerks says why** with `KASSETS_TIMES=1` in the environment: the window then
writes [one line for each pose](window.md#the-times) on its error output, step by step, to send with an issue.

## What becomes of what exists

| | |
|---|---|
| Changes | Kept as they are, on the parts and materials of a script. The tint and the texture of a part are found by hand and by eye, which a program does badly |
| Variants, trials | Kept, with `[settings]`. They gain the most: a variant can at last be another shape |
| Layers | Kept in the window. **Not exported at first**, and that is their weak point: an engine does not have them. They must be painted into pictures one day |
| Views, comparison, favourites, eye level | Kept, unchanged |
| Categories, search | Kept. A setting is not searched |
| Giving back a part that is gone | Kept, for renames. Much rarer: a script does not rename its parts by accident |
| [Correcting a size](kassets-toml.md#scale) | **Useless on a script**, which is in metres. Its line does not apply to one, even through its folder, and `Sizes` shows its numbers without a field. Kept for files |
| [Zones](zones.md) | Kept as what was done and not as weights, so another setting keeps them. The window does not offer them on a script yet. Who writes the script would rather make a part |
| [Finding textures by their name](textures.md) | Useless on a script, which writes them. Kept for files |
| `gltf` and `fbx` readers | Kept. They also read back what is exported |
| Work on files that came from elsewhere | **It stops being the centre.** What is there stays and is repaired. New work goes to scripts first |

## What the kit lacks

Read in the sources of `gpui-design-system` v0.4.0-beta.75 and `gpui-component` 1.1.0. **The kit has its
`CodeEditor` since**, with all that is asked below, and Kassets gives it the colours of Luau, which it reads
itself (`window/view/luau.rs`): no tree-sitter. This is why it was asked for.

**There already**: the slider, the number, the switch, the choice in segments, the groups, the list in a
popover, the question, the message with `Undo`, and the inks of code (`Syntax`).

**Missing then: an editor of code.** `gpui-component` has one (`input::Editor` and its state): numbers of lines,
colours by tree-sitter with a feature for Lua, search, folds, diagnostics, marks on lines, read only. The kit
does not use it and only takes that library for its charts, so it is wrapped rather than written again. In a
generic form, it must:

| | |
|---|---|
| Hold a text of 10,000 lines | Typed without waiting, scrolled both ways |
| Take the colours from `Syntax`, in both themes | The colouring is given by who uses it: the kit knows no language |
| Mark lines | A band and a sign beside the number, of a given tone: error, chosen, just changed |
| Say where the caret is, and go to a line | Without taking the focus when it is not asked |
| Take a text from outside | The caret and the view stay, `Undo` takes it back |
| Say whether it differs from a text given as the saved one | |
| Leave with `Escape` | `Tab` writes a tab, so the keyboard needs a way out |

**Not of the kit**: a panel that goes from one width to another when its content changes, which the window does
itself. Everything else is a matter of putting together.
