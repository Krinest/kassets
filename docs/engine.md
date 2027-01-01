# What an engine reads

`ka export --engine` writes what an engine needs of a project, in a way that no engine is named in: **the build**. It
holds the models, the pictures, and a description that says what they are. An adapter, a package of the engine, reads
it and makes the files of that engine. It never runs a script nor starts Kassets.

The contract is in [#394](https://github.com/Krinest/kassets/issues/394). A GLB or an FBX of one model, which
[`ka export`](cli.md#export) writes, is another thing, and does not change.

```text
$ ka export yard.kasset --engine
kassets/build: 2 outputs, 7 files written
```

- **Each script is taken as its file writes it**, with all that it places: `--engine` goes with none of `--to`, `--set`,
  `--variant`, `--detail` and `--check`: `ka export --all --plan` says what a build would change.
- **A build is whole**: it is what this command names, and nothing of the one of before. Two scripts are given together,
  `ka export yard.kasset lamp.kasset --engine`. They are of one project.
- **`ka export --all --engine` names none**: it takes [what the project says](#what-an-engine-gets) that an engine
  always gets. `ka export --all --plan` says before what that would be, and why.

## What an engine gets

Each model, and each of its variants, says one of three things. It is said by a hand, with
[`ka engine set`](cli.md#engine), and Kassets never chooses it.

| | |
|---|---|
| `always` | Made at each `ka export --all --engine` |
| On demand, when nothing is written | Made when something that is made places it |
| `never` | Not made. What is made and places it is stopped |

- **For a model it is a line of [`kassets.toml`](kassets-toml.md#engine)**, and holds whatever its settings: with `never`,
  no slab is made, long or short. With `always`, the model is made as its script writes it. Those of other settings are
  made when something places them.
- **For a variant it is a line of [its file](variants.md)**, and says nothing of the model, nor the model of it. One that
  is always made is the output that a script gets when it places it, `parts/lamp~red`.
- **A file, a GLB or an FBX, is made with what places it**: it may be `never`, and not `always`. A model that stays in the
  script of another one, or that a helper gives, has no line: it is made with what places it.
- **A `never` that something needs stops all**, and nothing is written. The refusal says both, and the command that lets
  the model be made, one on each line. One that is placed only by what is stopped is said with it, when it is never made either: the two
  commands are there at once. What is never made, and is placed only by something that nobody asks for, stops nothing.
- **Nothing is written either when no model is asked for**, or when one that is always made is not there any more, has a
  script that fails, or when the file of a variant is not understood: the build of before stays. The plan says it too,
  and takes nothing from that build.

### The plan

```text
$ ka export --all --plan
new            parts/lamp#high=4  lamp 4.00 m  placed by depot
changed        depot              depot        always
the same       parts/lamp         lamp         placed by yard
the same       yard               yard         always
not asked for  kiosk
not made       bridge             bridge       never
not made       kiosk              kiosk        on demand, and nothing places it

parts/lamp is now parts/lamp and parts/lamp#high=4: depot gets parts/lamp#high=4, yard gets parts/lamp. What was added in the engine to one that goes does not follow
what is not asked for leaves the build: its files in the engine stay
kassets/build: 1 new, 1 changed, 2 the same, 1 not asked for any more
```

- **It writes nothing**, nowhere. The scripts of what is always made are run, as a build does: the project is to be
  [trusted](cli.md#trust). Four of them run at once, and what is said of each comes in their order.
- **It is refused where the build would be**, with the same words and the same code: when [the folder](#where) holds
  something else than a build, or has a link in it.
- **Each output has its reason**: `always`, or what places it, by its name to read.
- **New, changed or the same** is told by `content`, in the `index.json` of the last build. It is so of what the
  output holds itself: a yard is the same when the lamp that it places has changed. After a build that was stopped, what
  it names is changed, as its files may be of two builds. With no index, or one of another version, all is new.
- **A file that is missing from the build, or that has another size, is said**, and is written again: its output is
  changed then. A picture and the `.gitignore` are of no output, and are said alone. The plan reads none of them: one
  that was changed and kept its size is not known there, and the build, which compares them all, writes it again.
- **An output that changed by [what rests in it](pieces.md#what-rests-on-another-part) alone is said**: `only what rests
  in them changed: yard`. Its description is the same but for `rests`, and its FBX too, as after a version of Kassets
  that did not say them, or the other way round.
- **The materials and the pictures that changed are said apart**: an output that wears a picture is the same when
  that picture is painted again, and the build still writes it.
- **When only what the index says of the outputs changed, it is said too**: a lamp that a yard places, and that is now
  always made, is the same, and the build still writes `index.json`. So it is after another version of Kassets.
- **Two that shared an output and part, or two that become one, are said, with who goes where.** What places them is
  followed by its nodes, which keep their identities, against the descriptions of the last build. Two are of one model
  when their `id` is the same before `~` and `#`: another model in the place of the first is none of these, even when one
  script holds the two. After a build that was stopped, nothing is said of it.
- **The parts that went, that came and that have other pieces are said**, for each output that changed: `in site, wall_a is
  gone; wall_front is new`. What an engine gave a part, and what a game noted of its pieces, go by its `id`, and are lost
  with it: a part that is renamed keeps them with [`id`](assemblies.md#the-identity). One that is moved or painted again is
  the same, and is not said. The build says it too, as a warning when something is lost.
- **What was made again for each output, and what was taken, is said**: the scripts of what is made all run, in the
  plan as in the build, but the movements and the pieces that [a command before](cli.md#what-the-next-command-takes)
  made are taken. Under the table, `movements noted` and `movements kept` name the outputs whose movements were noted
  and those whose movements were taken; `pieces broken` and `pieces kept` do the same of their parts that are worth
  keeping: a part that is broken in a moment is never kept, is broken again at each build, and is not said. One output
  may be on two lines, some of its parts broken and others taken. `--json` counts them, in `ran`.
- **The files of pieces that go while their outputs stay are said**, as when the project turns `destruction` off: what an
  engine has of them is not taken away in silence. The outputs that have pieces are said too. The plan makes them, as the
  build does: only then are they known to be the same, or refused. A window keeps those of what did not change.
- **What nobody asks for any more is said**: it leaves the build. An adapter never takes its files away by itself. When
  no model at all is asked for, nothing leaves: the build is refused.
- What is not made is at the end, by the identity that its path gives: its script may write another one. Its reason is
  `never`, that nothing places it, or that only what is stopped does, with the names of that.

## Where

In `kassets/build/`, from [the root of the project](variants.md#the-root-of-the-project), or in the folder that
[`[engine]`](kassets-toml.md#engine) names.

```text
kassets/build/
  .gitignore                 all of it: Git keeps nothing of a build
  index.json                 what is there, written first and last
  outputs/yard.json          what an output is made of
  outputs/parts.lamp.json
  models/yard.fbx            what it draws itself
  models/parts.lamp.fbx
  pieces/yard.pieces         what is broken of it before the game runs, when something is
  pictures/textures.oak.png
```

- **It can be lost**: it is made again from the project. Nothing is to be put in it, and it is no model of the project:
  the lists, the searches and the checks of Kassets pass over it.
- **Nothing of others is written over or taken away.** The folder is taken when it is not there, when it is empty, or when
  it is a build: its `.gitignore` begins with the line of a build, or its `index.json` is understood. Otherwise nothing is
  written, and the command is wrong. No link is followed, neither to the folder nor in it.
- **The `.gitignore` is written when there is none, and never over one**: change it to keep the build in Git. Its first
  line is to stay. Without it, the index alone says that the folder is a build: the lists, the searches and the checks
  then show its models as others of the project, and the window sees them come. A build that is stopped keeps its index, which
  says so: the folder is still one.
- **What the build of before had and this one has not is taken away**, when its `index.json` names it: a file directly in
  `outputs/`, `models/`, `pictures/` or `pieces/`, and nothing else, whatever the index says. A file that somebody put there stays.
  The folder `pieces/` goes with its last file, when nothing else is in it.
- **What is the same already is not written.** When all is, nothing is, and `index.json` keeps its date.
- **When something is written, `index.json` is written first and last.** First it is the one of before, or an empty one,
  with `"unfinished": true`, and it names what this build writes too. Then come the files, and last the index of the
  build, without that field. A reader refuses an index that is unfinished, and the next `ka export --engine` ends it: it
  takes away what the builds before had, as that index names it all.
- Each file is written beside, then put in its place: what a write that was killed left beside is taken away by the
  next build. A build takes 2 GiB at most, and each description 64 MiB.

## The outputs

**Each [configuration](assemblies.md#the-configuration) is one output**, once for the project: those that are asked for,
and those that they place, however deep. Its `id` is the key of the configuration.

- **An assembly holds nothing of what it places.** It has a node there, of the kind `occurrence`, that names another
  output. Neither the parts, the shapes nor the materials of that one are in it.
- **The values of the settings are those that the key says**: each is put on
  [its grid](assemblies.md#the-configuration), those that a script writes too, or on the limit that is just before it.
  Two models of one key have then one shape. An export of one model has the exact values, so its corners may be elsewhere
  by less than a step.
- **An output is the same wherever it is placed.** Its root is at the origin: its place is for what places it to say.
  When the script of a model moves or turns its own root, that place is in the place of each occurrence. For one that is
  asked for by itself, nothing holds it, and it is said: hold what is moved in a part.
- **Two models of one key that are not the same are refused**, with where both are from: an engine would hold one for the
  other. They are two that stay in one script and whose parts have one name, or one that something else than its
  settings changes, as a value that a function around it holds. An `id` in one of them tells them apart. Two that are the
  same are one: by all that the description says, the faces of their shapes, and what their pieces are made from.
- **A variant is in what it was given to.** One that changes something inside of a model that is placed there is refused:
  that model would be another one there only. Place it with a variant of its own. The variant is named, with three of
  the pieces that it changes and how many more there are.

### In a mirror

No size is below 0. Kassets puts a mirror in the shapes, always across X, and the rest of it is a turn, which is in the
place of the occurrence.

- **A model that is placed in a mirror is an output of its own**: that of its shapes in the mirror, whose `id` ends with
  `~mirrored`. What it places is in a mirror too, or no more when it was already in one. A model whose script gives its
  own root in a mirror has its key as it gives it, and the end once it is placed in one more.
- **When nothing tells the two apart, there is one**, without that end: each face is its own mirror, or that of another
  one, each part in it is on the middle, and no picture is worn, as a picture has a left and a right. One that the
  engine gives to [a sign](scripts.md#a-sign-with-a-material-of-its-own) counts too. A model with movements has always
  two.

### What is broken

What [a matter](scripts.md#what-a-part-is-made-of) breaks into pieces is broken here, before the game runs, for a project
that [turns `destruction` on](kassets-toml.md#modules). It is in a file of its own, one for each output, whose form is in
[`pieces.md`](pieces.md). The model and its nodes are as they were: nothing is there for each piece.

| `destruction` | |
|---|---|
| `true` | The pieces and [the fixings](fixings.md) are there, and the matters are in the description and the index. What cannot be broken is said, and the build is made without it, but for [too many pieces in one output](pieces.md#what-is-not-broken), all its parts together, which stop it |
| `false` | The build of a project without matters, but for `left_out` in the index. What is left out is said, for each output |
| No line | A script that asks for pieces, or that says a fixing, stops the build and the plan, with the line to write. Nothing is written |

## The names of the files

By the `id` alone, whatever else is in the build, so that they stay:

- An `id` whose steps between `/` have only lowercase letters without accents, digits, `-` and `_`, of 80 letters at most,
  with a point for each `/`: `parts/lamp` is `parts.lamp`. Not one whose first step is a name that Windows keeps, as `con`.
- Any other has its letters and digits, 40 at most, and the first 10 digits of the SHA-256 of the `id`:
  `parts/slab#long=6` is `parts-slab-long-6-` and those digits.
- A picture has the extension of what it holds, once: `textures/oak.png` is `textures.oak.png`.

Two files of one name are refused. An FBX and a file of pieces have the name of their description.

## The format, version 1

Metres, Y up, right-handed, the front towards +Z. A turn is a quaternion, `[x, y, z, w]`. A size is above 0. The numbers
are those of 32 bits, with the fewest digits that give them back. A colour is linear.

A reader refuses a version that it does not know, and an index that says `"unfinished": true`: its build was stopped.
It passes over a field that it does not know: one that is added does not make another version.

### `index.json`

```json
{
  "version": 1,
  "made_by": "1.5.0",
  "outputs": [
    { "id": "parts/lamp", "file": "outputs/parts.lamp.json", "content": "…", "asked": "needed", "needed_by": ["yard"] },
    { "id": "yard", "file": "outputs/yard.json", "content": "…", "asked": "always", "needed_by": [] }
  ],
  "materials": [
    { "id": "oak", "name": "oak", "color": [1, 1, 1, 1], "metallic": 0, "roughness": 0.7, "emissive": [0, 0, 0],
      "transparency": "opaque", "cutoff": null, "double_sided": false,
      "maps": { "color": "textures/oak.png", "normal": null, "orm": null, "emissive": null } }
  ],
  "pictures": [
    { "id": "textures/oak.png", "file": "pictures/textures.oak.png", "content": "…", "holds": "color" }
  ],
  "matters": [
    { "id": "concrete", "name": "concrete" }
  ]
}
```

| Field | |
|---|---|
| `made_by` | The version of Kassets |
| `outputs` | Each after those that it places |
| `outputs[].file` | Its description, from the folder of the build |
| `outputs[].content` | What tells it from what it was: the SHA-256 of the bytes of its description, followed by those of its FBX when it has one, in 64 lowercase hexadecimal digits. Nothing is put between the two. It says nothing of the pictures nor of the outputs that it places, but for the piece of one that [carries a fixing](fixings.md#in-the-build) or [rests](pieces.md#what-rests-on-another-part) on another one, and what it was made from: it changes when that one breaks in another way |
| `outputs[].asked` | `always` for one that was asked for, by its name or by [its line](#what-an-engine-gets), `needed` for one that is there because another one places it |
| `outputs[].needed_by` | Those that place it themselves, sorted |
| `materials` | Those of the outputs, each once for the project, by `id` |
| `materials[].id` | [Its identity](assemblies.md#the-identity). That of a file that is placed is the path of the file from the root of the project, `~~`, and its key in that file: `parts/bench.glb~~wood`. One that a variant changes has the name of that variant after it, `oak~worn`; when only some parts look so, that of the first of them too. That of [a sign](scripts.md#a-sign) is what is under it, and the path of its image. `~neutral` is that of what has no material, and `~coloured` that of what has only the colours of its corners |
| `materials[].color` | Red, green, blue and opacity. Each value multiplies the picture of the same role |
| `materials[].transparency` | `opaque`, `mask` (a point is there when its opacity is at least `cutoff`) or `blend` |
| `materials[].maps` | The pictures, by `id`, or `null`. `color` has the opacity in its alpha. `orm` has the occlusion in red, the roughness in green and the metal in blue |
| `pictures` | Each once for the project, by `id` |
| `pictures[].content` | The SHA-256 of its bytes |
| `pictures[].holds` | `color`, `normal` (towards +Y, as in glTF) or `data`: only a colour is read as one |
| `matters` | [What the parts are made of](scripts.md#what-a-part-is-made-of), each once for the project, by `id`: a game finds its own numbers by it. Only there when `destruction` is on and a part has one |
| `left_out` | What the project chose not to have: `{ "destruction": ["yard"] }`, the outputs with a part that asks for pieces. Beside it, `fixings` has the outputs whose script says [a fixing](fixings.md#without-the-module) that is not on a rope, only when there is one: `destruction` is then there too, and may be empty. Only there when there is one of either. So an output that has no pieces any more, and is not there, has nothing to break any more |

- **A picture is a PNG or a JPEG**, as its extension says. Any other, as a TGA or a WebP, is made a PNG.
- **A picture keeps its name when what it holds changes.** One that a script names, and that is used as it is, goes by its
  path from the root of the project, with `~as_normal` or `~as_data` when it holds that. One that is made of others, or
  that a file holds, goes by the material that wears it and what it is there: `oak~orm`. When two of these are the same,
  there is one, by the first `id`.
- **Two materials of one identity that are not the same are refused, in the whole project**, with the two lines that say
  them. Their names do not count: the index has the first of them in the order of their letters.
- All the pictures of a material lie in one way, on the first coordinates of the FBX. One that lies in another way is
  left out, and it is said. A shape that has [a sign with a material of its
  own](scripts.md#a-sign-with-a-material-of-its-own) has a second set, in metres: no picture of the build is read on it.

### `outputs/<name>.json`

```json
{
  "version": 1,
  "id": "yard",
  "name": "yard",
  "source": { "script": "yard", "variant": null, "settings": { "long": 8 }, "detail": "fine" },
  "model": "models/yard.fbx",
  "pieces": { "file": "pieces/yard.pieces", "content": "…" },
  "nodes": [
    { "id": "", "parent": null, "name": "yard", "label": null, "kind": "part",
      "position": [0, 0, 0], "rotation": [0, 0, 0, 1], "scale": [1, 1, 1] },
    { "id": "slab", "parent": "", "name": "slab", "label": null, "kind": "part",
      "matter": "concrete", "position": [0, 0, 0], "rotation": [0, 0, 0, 1], "scale": [1, 1, 1],
      "mesh": { "node": "yard/slab", "materials": ["oak"], "bounds": [-4, 0, -2, 4, 0.2, 2] } },
    { "id": "lamp_left", "parent": "", "name": "lamp_west", "label": "By the door", "kind": "occurrence",
      "output": "parts/lamp", "position": [-4, 0.2, 0], "rotation": [0, 1, 0, 0], "scale": [1, 1, 1] }
  ],
  "movements": []
}
```

| Field | |
|---|---|
| `name` | To read, with units: it identifies nothing |
| `source` | What it was made from, to read. `script` is its path without its extension, or `null` for a file that `ka.file` places: its path is then in `file`, which only such a one has. `settings` are those that its script read |
| `model` | Its FBX, from the folder of the build. `null` when it draws nothing itself |
| `pieces` | [What is broken of it](pieces.md), only there when something is: `file`, from the folder of the build, and `content`, the SHA-256 of its bytes. So the `content` of the output changes with its pieces, and this one says that they did |
| `not_broken` | The `id` of each part whose matter asks for pieces and that [has none](pieces.md#what-is-not-broken), the empty text for the root, in the order of the nodes. One may be an `occurrence`, a file that is placed: its node has no `matter`, which is that of the node that holds it. Only there when there is one: a game then knows it, whatever the other parts have |
| `nodes` | Its root first, whose `id` is the empty text, then each one after the one that holds it |
| `nodes[].id`, `parent` | [Its identity](assemblies.md#the-identity) in this output, and that of the node that holds it |
| `nodes[].name`, `label` | The name and [the text to read](assemblies.md#the-label) that the script gives, or `null` for the second |
| `nodes[].fbx_name` | The name of its node in the FBX, only there when it is not `name`: `leaf#2` for the second of two parts `leaf` under one holder. A clip moves the nodes of the FBX, so an object that it moves is to have this name |
| `nodes[].kind` | `part`, `point`, `volume` or `occurrence`. The root is a `part` |
| `nodes[].position`, `rotation`, `scale` | Its place in the node that holds it, the same as in the FBX |
| `nodes[].mesh` | Of a part that draws, and of a volume that is not a box: `node`, the path of its node in the FBX, `materials`, in the order of that file, and `bounds`, the box around the mesh in the space of the node, `x`, `y`, `z` of its least corner then of its greatest one. A volume has no material |
| `nodes[].box` | Of a volume that is a box: its three sides, around the place of the node. It has no mesh in the FBX |
| `nodes[].role` | Of a point and of a volume: the word that its script gives with `role`, or `null`. Kassets reads no meaning in it |
| `nodes[].output` | Of an occurrence: the `id` of what is placed there |
| `nodes[].matter` | Of a part: the `id` of [what it is made of](scripts.md#what-a-part-is-made-of), whether it is broken or not. Only there when `destruction` is on and it is made of something |
| `movements` | [Those](movements.md) that the model declares: `name`, `seconds`, `clip` (the name of its animation in the FBX) and `nodes` (the `id` of those that it moves) |
| `fixings` | [What the points of its script hold together](fixings.md#in-the-build), and where, with the pieces that carry it. Only there when `destruction` is on and the script says one: an empty list when none holds |
| `fixings_left_out` | [Those that do not hold](fixings.md#what-is-left-out): `id`, `reason` (`too_far`, `hidden`, `taken_away` or `moved_by_hand`) and `what`, a sentence. Only there when there is one |
| `rests` | [The pieces of two parts that lie on each other](pieces.md#what-rests-on-another-part), each two parts that both break with the rows of their pieces: numbers, area, centre and direction. Only there when `destruction` is on and there is one |
| `ropes` | [The ropes](ropes.md#in-the-build) that its parts draw, in the order of the nodes: `id`, `width`, and `line`, its points in the space of that node, each with the metres of rope before it. Only there when there is one, whatever `destruction` says |
| `ties` | [What the ropes are tied to](ropes.md#what-a-rope-is-tied-to), by the fixings that this output says: `id` of the point, `rope` (`path`, `along`, in metres, and `position`, the point of its line there), and `other` (`path`, `position`, `rotation`) or `to`, `"outside"`. Only there when there is one, whatever `destruction` says |

- **The FBX has all the nodes of its output**, an occurrence being an empty one: [as any that Kassets
  writes](scripts.md#what-an-fbx-asks), without a picture. Its materials are there by their names, for a tool that opens
  it: what they are is in the index.
- **The movements are always there**, whether or not the script says `clips = "file"`. To note them, the script of the
  model is run alone, with its settings. What a movement does to the root is left out, as an engine places it, and so is
  what it does to another model that is placed. So are the movements of a model that stays in the script of another one,
  which cannot be run alone. Each is said.

## The same everywhere

The same project gives the same bytes, on another machine too, whatever the order of the command and whatever was built
before. No file has a date, nor a path of the machine.

## What is lost

It is said, a sentence each: the place of a root that is asked for by itself, the [layers](changes.md), the light that goes through a material, a strength of bumps or of
occlusion that is not whole, a picture that is not repeated past its edges, [the one picture](one-picture.md) of a
script and its numbers for the engine, the pieces of a part that [cannot be broken](pieces.md#what-is-not-broken), a part whose
[shapes touch nowhere](broken.md#several-shapes), or go through each other into a piece that is most of it, a
[fixing](fixings.md#what-is-left-out) that is too far from its part, in the script or by a hand, or whose part is hidden or was taken away by hand, and all the pieces and the
fixings of an output when `destruction` is `false`, but for those of its ropes. A fixing between two pieces is said too, and is there, and so is one that is
[as near to two bits of a rope](ropes.md#what-a-rope-is-tied-to).

So is what a variant changes on a part that is not in its model any more, in the words of `ka export --variant`:
`the variant old.toml of parts/lamp.kasset: gone: object …; it may be …`. It is said once for each variant, wherever it is
placed, and the build is made without that change.
