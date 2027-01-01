# The changes of a model

What is changed on a model is kept as the differences from the model as it was opened, and nothing
else. This is their form as text, which a person can read and correct. A trial has a
file of its own: see [below](#where-a-trial-is-kept). So has a [variant](variants.md).

```toml
version = 1

[[change]]
on = "model"
roughness = 0.35

[[change]]
on = { material = "Metal" }
tint = "#8a5a3c"

[[change]]
on = { material = "Seat" }
texture = { color = "wood/oak_color.png", normal = "wood/oak_normal.png" }
pattern = 0.5

[[change]]
on = { object = "chair/frame/leg#2" }
hidden = true

[[change]]
on = { object = "chair/frame", material = "Metal" }
tint = "as opened"
metallic = 1.0

[[change.layer]]
id = 1
name = "Dust"
strength = 0.36
mask = "from above"
tint = "#d8d2c4"
```

The model of a script has [its settings](scripts.md#settings-changes-and-variants) too, in a table
before the changes:

```toml
[settings]
width = 0.62
arms = false
```

They are changes as the others: what is seen, undone, kept and compared holds both.

**A trial alone** may also say what is [tried on single pieces](assemblies.md#other-settings-tried-on-one) of an
assembly, each by the path of its part:

```toml
[[placed]]
key = "yard/lamp_2"
variant = "worn-2k4p"
settings = { high = 4 }
```

`variant` is another variant of the model of that piece, by its file without `.toml`. `false` is none, whatever the
assembly gave: no file is taken for it, as a name is always a text. Without `variant`, the piece has the one that the
assembly gave. A name that no file can have, of more than 255 bytes or with a control character, is said, kept as it
is, and changes nothing.

It is undone with the rest, and nothing keeps it but the trial: what can say it is the text of the [places given by
hand](assemblies.md#its-settings-and-its-variant), in the same words, or the script of the assembly. A variant that has such a table was written by hand: it is kept to the letter, and changes nothing.

## `on`: the place

| `on` | What it is |
|---|---|
| `"model"` | The whole model |
| `{ material = "…" }` | A material wherever it is. An empty name is for the surfaces without a material |
| `{ object = "…" }` | An object and all it holds |
| `{ object = "…", material = "…" }` | A material on the surfaces of that object, without what the object holds |
| `{ object = "…", zone = "…" }` | [A zone](#a-zone) of that object |

The names are the `path` of a part and the `key` of a material, as `ka inspect --json` gives them.

**When the model is exported again**, each change finds its place by these names. One that finds
nothing is kept, and waits. A new order of the file changes nothing, except between objects of the
same name in the same parent: `leg` and `leg#2` are told apart by their order alone, so two of them
that are swapped swap their changes, and one that is taken away gives its changes to the next.
An object that is renamed or put in another one leaves its changes behind. Different names are what
saves from it, and the changes can be [given](#a-part-that-is-gone) to the new one.

## The settings

All can be left out: what is absent is left to a wider place, and then to the model.

| Setting | Value |
|---|---|
| `texture` | Pictures that take the place of those of the material, but for its opacity and what it emits: see [below](#a-texture) |
| `pattern` | How long the pattern of the texture is, in metres, from 0.001 to 1000, to the millimetre: see [below](#the-length-of-a-pattern). It is said apart from the texture, and stays when another one is put in its place. **Without a `texture` of a change on the part, from this place or another, it changes nothing**: the pictures of the model keep their length. `ka validate` and `ka inspect` say it |
| `tint` | A colour as it is seen, `#rrggbb` in sRGB. It takes the place of the colour of the material, and keeps the pattern of its picture: see [below](#a-tint) |
| `roughness`, `metallic` | From 0 to 1, to the thousandth. It takes the place of the number of the material and of its picture: the whole of the material has this one |
| `hidden` | `true`. `false` says nothing |

`"as opened"` in place of a texture, of a tint or of a number gives what the model says, whatever a wider place
says.

### A zone

A [zone](zones.md#a-zone-that-is-kept) is a part that the file does not have. Its change says what was done to make it,
in its order, and then the same as any other:

```toml
[[change]]
on = { object = "armchair", zone = "Seat" }
steps = [
    { region = [0.0, 0.45, 0.1], reach = 0.3 },
    { paint = [[0.2, 0.44, 0.31], [0.22, 0.44, 0.31]], radius = 0.04 },
    { erase = [[-0.27, 0.46, 0.0]], radius = 0.02 },
]
tint = "#3f6a8c"
```

| Step | |
|---|---|
| `region` | The place of a click, `[x, y, z]`. With `reach`, from 0, nothing, to 1, the whole loose piece. Without it, the first one |
| `paint`, `erase` | The places of a stroke of the brush, which adds or takes away, with its `radius` |

- The places and the radius are in the coordinates and in the unit of the object: `ka inspect --json` gives its
  [box](cli.md#inspect-1) in them.
- The name is any text of 200 bytes at most, on one line. The object has no other part of that name.
- **The zones of an object are written in their order**, after all the other changes: a later one is over those
  before it.
- **A zone with a step that is not understood is kept to the letter and changes nothing**: without that step, it
  would be another zone. So is one with a number that is not finite, without a step, with more than 1,000 steps
  or 20,000 places, with the name of a zone before it, or past the first 64.
- In the window, a zone that gets another name stays where it is among the others, with all that is set on it.
- A Kassets from before the zones does the same with all of them, and changes nothing else. So `version` is still 1.

### A tint

- On a material without a picture of its colour, **the tint is the colour**, exactly.
- On one that has a picture, each place is the tint, multiplied by how light the picture is there and
  divided by how light it is on the average. So a red tint on a green wood is a red wood, the picture
  as a whole has the lightness of the tint, and what the material multiplied its picture by is gone
  with the colour.
- Lightness is that of the light and not of the bytes: `0.2126 R + 0.7152 G + 0.0722 B` of the linear
  colour. The average is that of the whole picture, without what is transparent when the picture also
  says the opacity. It is computed once, when the picture is read.
- What would be lighter than white is cut there, channel by channel: a very light tint loses a part of
  the pattern. A picture that is all black has none, and gives the tint.
- **In a picture that holds several materials side by side**, the average is still that of the whole
  picture: a part that wears a light corner of it is lighter than the tint, and one that wears a dark
  corner is darker.
- Under a texture, the picture is the one of that texture, and so is its average.

A tint also takes the place of the [colours of the corners](design.md#the-description-of-a-model). So does the
colour of a texture. Their opacity stays, as that of the material does. A layer covers them as it covers the
rest.

Glass takes the colour of its tint, and stays glass whatever its metal is set to. The opacity, the holes
and what a material emits are not changed by these settings.

### A texture

Each picture is given for what it is for: `color`, `normal` (OpenGL), `roughness`, `metallic`,
`occlusion`, `height`, `emissive`, `opacity`, or `occlusion_roughness_metallic` for the three in the
red, the green and the blue of one picture. One of these three that also has a picture of its own is
read from that one.

- **A path is from the opened folder**, with `/` between the folders. One that leaves the folder is
  wrong.
- **A picture from elsewhere is written in full, and said to be so**:
  `color = { elsewhere = "/srv/textures/wool.png" }`. It means nothing on another machine.
- **All the files are written, and never guessed again**: one that comes beside them later does not
  change what was judged.
- A name that is not UTF-8 cannot be written: such a file is listed, and not worn.
- A picture for something not known, or whose place is given in a way not known, is kept as long as
  the texture is not changed. The others are worn.

How the files that go together are told: [`textures.md`](textures.md#the-files-that-go-together).

What is drawn of it:

- **Its colour, its normals, its roughness, its metal and its occlusion** take the place of those of the
  material, with what the material multiplied them by. A `roughness` or a `metallic` that is set still
  wins over its picture.
- **What it has no picture for stays as the model says**: the colour, the roughness, the metal, each
  with its own picture. The bumps and the occlusion of the model leave all the same: they were made
  for the pictures that are gone. Glass keeps its own metal.
- **The opacity of the model stays**, with its own coordinates: it cuts the shape, and a leaf stays a
  leaf. So does what the material emits.
- `height`, `emissive` and `opacity` are kept with the texture, and not drawn.
- **If one of the pictures that are drawn cannot be read, none is worn**: the part is as it was opened,
  and the file is said.

### The length of a pattern

It is that of the `texture` of a change. The pictures of the model itself are not laid again: to change their length,
give the same picture as a `texture` beside the `pattern`, or change the model.

**With a `pattern`, the picture is that long on the part**, whatever tool made the model:

1. **Along the texture coordinates of the model, when they are even**: a metre of the part is as much
   of them, within a quarter and in every direction, on at least half of the surface. Their length is
   measured once, when the model is read.
2. **Along the three axes of the part, otherwise**: when it has no coordinates, when they are all at one
   point, as those of a palette are, or when they are stretched. Each side gets the picture from the
   axis it faces, upright. A side that faces two of them almost as much, from 37 to 53 degrees, gets
   both, mixed.

**Without a `pattern`**, the picture is laid with the coordinates of the model as they are. On a part that
has none, it is a metre long.

Why the coordinates come first: whoever made them laid the picture along the part. On the legs of the
demo chair, which go out as a star, a wood follows each leg with its coordinates, and goes across most
of them along the axes. Why not always: a length measured on coordinates that are stretched is right
nowhere. The three axes are right on any shape, for the price of the direction of the grain and of a
soft seam where a shape turns.

What this costs: a part whose coordinates are even on a little more than half of its surface has a
wrong length on the rest of it, and two parts of one model may be laid in two ways.

## The layers

A layer is put over the material of a place, and covers all that is inside it. They are written
from the lowest to the highest, each in a `[[change.layer]]` of its place.

| Key | Value |
|---|---|
| `id` | A whole number from 1, which tells a layer from the others. Without one, it is given one |
| `name` | What the user calls it. Two layers may have the same. It says nothing to Kassets |
| `strength` | From 0 to 1, to the thousandth. 1 when it is absent |
| `mask` | Where it is on the shape: `"everywhere"`, `"edges"`, `"hollows"`, `"from above"` or `"patches"`. Everywhere when it is absent |
| `texture`, `pattern`, `tint`, `roughness`, `metallic` | As for a material. What is absent is left to what is under the layer, so there is no `"as opened"` here |
| `hidden` | `true` hides the layer, not the part |

**The layers of all the places add up.** The order is the one of the settings, the widest under: the
whole model, the material wherever it is, the objects from the root, the material of the object. One
put on a wide place does not take away those of a precise one: it goes under them.

Those of a zone go over all of these.

**The same `id` on two places is the same layer**, which the more precise place says otherwise for
what is inside it: all of it, not one setting. It stays at the rank it had, unless the order of that
place puts it over another. `without = [1]`, on a place, says which layers of wider places are not
there.

**A gesture on a layer changes it on all that it touches, and nowhere else**, as for the settings:

- A layer is put on a material wherever it is, then changed on one object that wears it: only that
  object changes. The layer is said again there. Hidden, moved or removed on that object, it stays
  as it was on the others.
- It is still one layer. Changed again wherever the material is, it changes on that object too, and
  what the object had of its own in the rest of it stays. What becomes the same again is not said
  twice.
- With several parts held, the layers that all of them have are those to change, in the order of the
  first part. One is moved just over another one of these, or under all: each part does the same with
  the layers it has.
- A name belongs to the layer: it changes wherever the layer is.
- A place whose pieces are all touched is touched too, even when it was reached another way.
- A layer that is removed from the last piece that had it leaves nothing, except on the places that
  wait.

One of no strength, hidden, or that says nothing changes nothing, and is kept: it is still in the
list of the user.

**Five layers are drawn on one piece at most**, the highest of those that change something. The
others are said, and are kept.

### How a layer is drawn

- **It takes the place of what is under it, as much as its strength multiplied by its mask**: the
  colour, the roughness, the metal, the occlusion and the bumps, each alone. What it does not say, and
  what its texture has no picture for, is left as it is under it.
- **A tint alone is that colour**, flat: it does not take the pattern of the picture under it. On the
  texture of the layer it is as [above](#a-tint).
- **Its texture is laid as the one of a part**, with the same coordinates and the same
  [length](#the-length-of-a-pattern).
- **The opacity stays**, as do the holes and what the material emits: a leaf stays a leaf. A glass stays
  one: a layer tints it, and does not close it.
- **If one of its pictures cannot be read, the layer is not drawn**, and the file is said. The others
  are.
- **The edges and the hollows are looked for once for a model, in the background**, when a layer first
  needs them. Until they are there, those layers are not drawn, and the others are. On a model that
  has too many triangles for [masks](masks.md#time-and-memory) they never are, and this is said.

The pictures of one texture take one place on the graphics card, at the size of the largest of them:
the smaller ones are made larger, which adds nothing to them. Every card has 16 places for the
pictures of a surface, the light and the material use 11, and each layer has one of the 5 that are
left.

A mask that is not known, or that is given another way, with a number for instance, is said and
kept, and its layer changes nothing until another one is chosen. What is not known in a layer is kept
as long as the layer is on that place. Where a layer is said again for a more precise place by a
gesture, only what is known goes there.

## Which one wins

For each setting apart, the first of these places that says something:

1. the zone, where there is one: the last of those that overlap;
2. the material of the object;
3. the object;
4. the object that holds it, and so on up to the root;
5. the material wherever it is;
6. the whole model.

An object comes before a material: it is in one place, and is changed to stand out of the rest.

`hidden` is not a value that wins. What is in something hidden is hidden, and is found again as it
was when that is shown.

**A gesture changes all it touches.** The order above is that of the data. When a material is changed
wherever it is after one object was, the hand expects to see it in that object too. So a gesture takes
away what was said of the same setting inside its place, and, for a material, says it again in the
objects that speak for themselves as a whole. The last gesture is always seen, and a file is read
without knowing in which order things were done.

What changes nothing is not kept: a setting back at what the model says leaves nothing.

## A part that is gone

The changes that find nothing are told together, for all the variants and all the trials of the
model: the part, what was set on it in each, and the parts that may be it. Nothing is given without
being asked.

A [zone](zones.md) whose object is there and that finds nothing of the surface is told too, without a part that may
be it. One whose object is gone goes with it, and follows it when it is given.

**The parts that may be it** are parts that nothing was changed on. The model of before is not there,
so only the names and the materials are looked at. The likeliest is first:

1. the same name elsewhere in the tree, in what held it if that is still there. Of several, those
   whose path ends with the most names alike. The case, the separators and the zeros before a number
   do not count: `Seat.001` and `seat_1` are alike;
2. in the same place, a name that starts with the whole of the other: `seat` and `seat_01`, or
   `seat_left` and `seat_right` for one that was split;
3. when no name is like it, the only one that wears the same material;
4. else, the only one of the same place.

A material is looked for in the same way, by its name, then as the only one left. More than four parts
that nothing tells from each other are none, and often nothing is like it: nothing is then said. When
two parts that are gone may be the same one, it is said too. The window [proposes
one](window.md#a-part-that-is-gone) only when no other is there for as good a reason.

**A part that is given** has another name in the changes, and nothing else is different:

- What was inside it follows, where the new one holds the same. When the two paths end with the same
  names and what held the part is gone too, it is what held it that was renamed: all that was inside
  follows. An object whose root was renamed is given back in one gesture.
- A material that is given is given on every object.
- **What the new part says already stays**, and the rest is added. Its layers stay over those that are
  given. What both say otherwise is not dropped: it stays on the part that is gone, and still waits.
- What is not known follows its part, also when it is in `on`.
- What is tried on a piece, its settings and its variant, follows it in the trials.

## How it is written

- One table for each place, from the widest to the most precise, then by name, and the zones of an object in
  their order. The same changes always give the same text.
- **What is not known is kept**: a setting, a table, a key of a layer, a key beside the changes. Comments stay with what
  they are about, and go away with it. A key that is not known in a change changes nothing: `ka validate`
  [says it](cli.md#validate), with its line.
- **A change whose `on` holds something not known is kept, and changes nothing**: put on a wider place
  than the one it was made for, it would be wrong. So is a piece of a trial without its `key`, with one that another
  piece has, or past 1,000 pieces.
- **A piece whose key another one has goes with it**: once nothing is tried on the first any more, it is not read in its
  place. Those past the 1,000 stay as they are, and one of them is tried when another one is let go of.
- **The settings of a script are not touched where they say the same**, to the byte: a value that is
  changed is one line of a Git diff. What is wrong there is said, and stays.
- A value that is wrong in a change is said and left out, alone. So is what a second change says again of the same
  place.
- `version` is raised when something known changes its meaning, [and only then](design.md#older-and-later-versions).
  A text of a later version is not read, so that it is not written over: it is said, with its file and
  `ka update`. Without a version, it is the first one.
- More than 8 MiB is refused, when it is read and when it is written.

## Where a trial is kept

A trial that is not finished is in the state folder of the user, `kassets/trials/`. The model as
opened and each of its [variants](variants.md) have their own, in a file each: going from one to
another takes nothing away. It is not in the project, and the model is not touched. The history of the
gestures is not kept. Lines are added to the form above:

```toml
version = 1
model = "/srv/furniture/seats/chair.glb"
folder = "/srv/furniture"
variant = "blue-seat-8s6p"
base = "0f3a…"
```

- **`model` is the real path of the model.** The name of the file is a number made from it (FNV-1a, 64
  bits), and from the variant when there is one. A model that is moved or renamed does not find its
  trial again, but the file stays, and [`ka variants give`](cli.md#a-model-with-another-name) gives it to the new path:
  a trial is only removed by the one who takes its changes back, or keeps them: in the window, or with
  [`ka variants keep` or `reset`](cli.md#what-is-tried).
- **`folder` is the folder the paths of the textures go from**: the one that was opened at the first
  change. It stays when the model is changed from another one, for the paths that are not known here.
  Whatever folder is opened, the picture is the same: inside when it is under that folder, from
  elsewhere when it is not.
- **`variant` is the name of the file of the variant**, without `.toml`: another name given to the
  variant changes nothing. Without this line, the trial is one of the model as opened. All those
  written before the variants are.
- **`base` is a number made from the changes of the variant when the trial began** (SHA-256 of their
  text, without what is not known, the settings of a script by their names). Without it, as an agent writes a trial, it
  is one on the variant as it is now. When the variant says something else, somebody has changed it: it
  is said, and it stays said until the trial is taken away, or the variant says the first thing again. Another name, or a comment, is no change.
  When nothing else than single pieces is tried, which the same number tells, nothing is said: the trial is what the
  variant says now, with its pieces.
- **The changes are all that is seen**, those of the variant with them, and not the difference from
  it. So the trial is still what was judged when the variant is changed by somebody else, or is not
  there any more.
- **A trial that is the same as what it was made on has no file**, unless there is something not known
  in it: a model without a change, a variant as it was kept. A variant with all put back as opened is
  a trial, and is kept without a change in it.
- **The trial of a variant that is not there any more is not lost**: it becomes the one of the model, and it is
  said. When the model has one already, it stays in its file until the model has none, and a variant that comes back
  meanwhile finds it. `Delete`, in the window, takes the trial away with the variant. A variant is there when the project of the opened folder has its file
  for this model, even one that is not understood.
- **It is written in one step**: after a crash or on a full disk, the file is the one of before or the
  new one.
- **One that is not understood is set aside**, beside, as `….toml.damaged`, and it is said once. So is
  one without `model` or `folder`, or without `variant` where it has to be. One of a later version, of
  another model or of another variant, is left as it is, and the changes made meanwhile are not kept.
- **A Kassets from before the variants** never opens the trial of one, as its file has another name. It
  counts it among the files it does not understand, and leaves it.
- **Two windows on one trial**: the second to write is told that the file is not the one it read. It
  takes the other, or writes its own over it. A command that keeps or gives up the trial is such another one.
