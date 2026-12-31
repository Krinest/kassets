# One picture

A model in **one picture and one material**, for an engine to draw it at once, and several settings of its script in
the same picture. This page decides how, says what [a trial](#what-was-measured) measured, and [in which
order](#in-which-order) it is built. A script lays its islands and those of its settings, which `ka inspect` says and
`ka validate` judges, and paints [its distances](#how-far-from-an-edge-and-a-hollow), those of all its settings: `ka
inspect` says their size and reach. A GLB or an FBX is written in it, with the picture of its distances beside.

What Kassets leaves in an engine is native: a mesh, PNG pictures, ordinary materials. Whoever uses the engine knows
nothing of Kassets: no file that only Kassets reads, no shader, no format of our own. The picture of the distances,
beside the file, is a plain PNG for the shader of an engine; the model looks right without it.

**What is decided, in short**

| Question | Answer |
|---|---|
| Who asks for it | [The script](#the-script-asks-for-it), with `picture` in `ka.model`: the script is the model, an export is its result |
| How a surface is unfolded | It is not: [each shape is already laid in metres](scripts.md#the-outside-of-an-open-skin) by the script. An island is what shares its corners there, moved by whole texels and never turned |
| How islands are laid | From the highest, each where it ends lowest, on blocks of 4 x 4 texels, in a picture whose sides are powers of two |
| Its own texels by metre | Each island has its number: that of the model, or that of [a sign](#a-sign). [A plain material](#a-plain-material) takes one block |
| What several settings share | [The texels of one material at the same metres](#what-several-settings-share): an island lies inside another one of its material when its texels are inside |
| The margin | 4 texels of the material at its metres, what comes next on the surface. What no island has is filled from what is nearest |
| The sets of coordinates | 0: the picture. 1: the distances, a place of its own for each face, which lightmaps take. 2: the metres |
| What is painted | Colour and opacity, normals, occlusion with roughness and metal. The layers wait |
| Edges and hollows | [A picture of their distance](#how-far-from-an-edge-and-a-hollow), at a quarter of the texels or at a number of its own, with one reach for all the settings |
| What each material is for the engine | [A number of its own](#a-number-for-the-engine), from 0 to 1, in the alpha of the occlusion, roughness and metal |
| Materials apart | One seen through and one cut out each keep a material of their own, with the same pictures, the opacity in the alpha of the colour. One that [a sign](#a-sign) lays in place of an image is left as the script says it |
| When it does not fit | 8192 texels on a side at most: the texels by metre are halved until it fits, and it is said |

Out of it: the wear itself and any shader of an engine (in Kassets it is a preview), the files that no script made.

## The script asks for it

```lua
return ka.model({
	version = 1,
	settings = { ka.choice("state", "whole", { "whole", "used", "broken" }) },
	picture = { density = 512, settings = { { state = "whole" }, { state = "used" }, { state = "broken" } } },
	make = function(s) --[[ ... ]] end,
})
```

- **`density`** is how many texels a metre of the surface has, the word of the [limit](kassets-toml.md#limits) that judges
  it. A whole number from 16 to 4096.
- **`settings`** are those that share the picture: a list of tables, each over the settings as written, 16 at most. The
  script as written is one of them, even when it is not in the list. A name that is not a setting is an error when
  the script runs, and so is `detail`: each is made at the detail of the model that is asked for.
- **`distances`**, when it is said, is how many texels a metre has in [the picture of the
  distances](#how-far-from-an-edge-and-a-hollow): `picture = { density = 32, distances = 32 }`, a whole number from 1
  to 4096. Without it, a quarter of `density`.
- **Without `picture`, an export is as today**: a material for each material, with its own pictures.
- Why in the script, and not a line of `[export]`: one script gives the same bytes in any project, and the settings
  that share a picture are of the script and of nobody else. A module gives the same density to many scripts:
  `picture = { density = house.DENSITY }`. What it costs: the number is written once for each script.

`ka inspect` gives the size of the picture, the share of it that is on a triangle of the setting that is shown, and
each rectangle that has texels of its own, with its material, its texels by metre and how many islands of all the
settings lie there. It says whether the setting shown is among those that share it.
`ka validate` judges the picture by `texture_size` and `density`, its signs by `sign_texels`, and [its
memory](#the-memory-it-takes) by `memory_mb`. The window exports the same, by the same code.

## Islands

**Nothing is unfolded again.** The script lays [the picture of each shape in metres](scripts.md#the-outside-of-an-open-skin):
round it, along it, flat on its ends and on a cut, with its seams where it starts. An island is the triangles of one
surface that share their corners there. Its place in the picture is that of its metres, moved by a whole number of
texels.

- **Never turned, never between two texels.** A texel of the picture is one of the metres: nothing is resampled, the
  normals of a picture are copied as they are, and its tangents are those of the material.
- **[`:lay`](scripts.md#where-the-pattern-starts) moves and turns the metres themselves**, before any texel: the material
  is painted from where the script starts its pattern, and an island turned there lies turned here.
- **On blocks of 4 x 4 texels**: an island starts and ends on them. A compressed picture (BC, ETC, ASTC 4x4) never
  mixes two islands in one block.
- **Laid from the highest**, then the widest, then by the name of its material and its metres; each goes where it ends
  lowest over those before, then the leftmost. Of the widths that are powers of two, the one that gives the smallest
  picture, and the narrowest of two as small. The height is a power of two too: Unity scales a picture of another size to the nearest one by default, a
  resampling ([`Non Power of 2`](https://docs.unity3d.com/Manual/texture-type-default.html), read and not tried).
- **The same script gives the same bytes**: the order says nothing of the memory, of a hash or of a thread, and the
  numbers are whole texels. A place in metres becomes a texel by one rule, in one place: the metres times the texels
  by metre, as a 64-bit number, rounded down where an island starts and up where it ends. Islands of one material
  whose texels by metre and rectangles in texels are the same lie at one place: they are the same texels, and the
  order they come in changes nothing.
- **Each island has its own texels by metre.** Most have the `density` of the model; a [sign](#a-sign) has as many as
  its image. The layout takes a number for each island from the first version, as one for all would have to be made
  again.
- What the script stretches is stretched: round a shape [the pattern is stretched by a half at most](scripts.md#the-outside-of-an-open-skin)
  to go round a whole number of times, and so are the texels. A wide cone has fewer texels by metre at its base.

## A plain material

**A material without a picture is one colour, and takes one block of 4 x 4 texels**, whatever it covers: its islands are
laid there, each at the number of texels by metre that makes it fit in the 2 x 2 in the middle. It is the number of its
own that each island has, and nothing else is new.

- The picture is for what has a grain. In the demo corner, the wood, the rug and most of the books are plain, and hold
  most of the 4096 x 1024 texels that [the trial](#what-was-measured) laid for nothing.
- **It has the margin of any island**, 4 texels of its colour around the block: a shader that moves where it reads the
  picture by a few texels, for a relief, still reads its colour.
- It does not mix with its neighbours from afar: its coordinates move so little from a pixel to the next that a card
  reads the first level of the picture.
- Its triangles keep a surface there, and are never one point: an engine finds its tangents as for any other.
- `density` does not judge it: there is nothing in it to be too coarse.

Measured on the demo as written, at 512 texels by metre, with the islands of a plain material laid as any
other, then in one block (`a_plain_material_spares_texels_in_the_demo`):

- Demo chair: 1024 x 2048 both ways, 86 rectangles then 80. Its rubber is small.
- Demo corner: 4096 x 2048, then 4096 x 1024, half the picture. 153 rectangles, then 72.

## What several settings share

**A texel is its material at its metres.** It is painted from the material and from the place in metres, never from
the shape. So the texels of an island depend on its material and its rectangle in metres, and on nothing else. Its
material is what is painted from it, and not its name: two materials of one name in two settings, whose tint, pictures,
pattern, numbers or [number for the engine](#a-number-for-the-engine) are not the same, are two, and their islands never
share texels. `ka inspect` names them by their name.

- **An island whose texels are inside those of another one of its material, at the same texels by metre, lies
  there**, at the place of its metres. Inside is of whole texels, after [the rule of rounding](#islands), and not of
  the metres: an island and the one that holds it read the same texels. Each setting, and each island of one
  setting, is looked at so, the largest first, whatever the order they come in. In the trial, most of the islands
  lay inside one before: [the figures](#what-was-measured).
- **An island that no other holds has texels of its own**: the cut faces of the broken one, a part that only one
  setting has. They are in the same picture, as any other.
- **An export of one setting alone writes the same picture**: it runs the script as written and for each of
  `settings`, one after the other, lays them all, and writes its own shape with the coordinates it has there. A
  setting that gives no model is said with its settings, and nothing is laid. Settings that give the same values
  are run once more, and laid once. Every export of the script writes the same picture, to
  the byte, and an FBX the same files beside it ([named by their content](kassets-toml.md#export)).
- **Another setting**, of a variant or of `--set`, which is not in the list, has a picture of its own, laid in the
  same way from itself, and it is said: `chair (width=0.6) is not among picture.settings: it has a picture of its own`.
  The runs of the settings that share the picture have no part in it: when one of them gives no model, the script
  as written too, it is laid all the same.
  A variant that changes a material, a zone or a layer is not in the picture: it is painted as the script made it,
  and it is said. Only what it hides is taken from it, and so of a variant that the script places.
- In an engine, the parts of each export wear materials of the same name and the same pictures. The [importer of Unity
  maps a material to one of the project by its name](https://docs.unity3d.com/Manual/FBXImporter-Materials.html) when it
  is asked (read and not tried): the settings are then one material, which [static batching](https://docs.unity3d.com/Manual/static-batching.html)
  needs.
- An island looks at 64 others at most to find one that holds it: those of its material and its texels by metre that
  have texels of their own on the square of 64 x 64 texels where it starts. Past them it has texels of its own: never
  wrong, less shared. So an island costs as much however many others there are.

## The margin

**4 texels around each island, of the material at their metres**: what comes next on the strip of the surface. Round a
shape the pattern goes a whole number of times, so the margin at its seam is what is on the other side of it. Between
two faces laid apart, as the end and the side of a box, it is the same material, of the same mean.

What no island has is filled from the nearest islands, each level half the one before: from afar, when a card reads a
level where islands mix, they mix with colours of the model and not with black. In the trial, a shelf of one colour seen
from afar went darker at its edges before it was filled.

## The sets of coordinates

| Set | What | Why there |
|---|---|---|
| 0 | The picture | Every engine and tool reads the first one |
| 1 | The distances to the edges and the hollows, a place of its own for each face of a mesh, within 0 and 1, with its margin | Engines take the second set for their lightmaps, and need just that. Unity bakes [into `Mesh.uv2`, "UV1"](https://docs.unity3d.com/Manual/LightingGiUvs-GeneratingLightmappingUVs.html); Godot calls it [UV2](https://docs.godotengine.org/en/stable/tutorials/3d/global_illumination/using_lightmap_gi.html), and asks that no two faces share a texel there. Both read and not tried |
| 2 | The metres, as the script laid them | For a detail of the engine that repeats every so many centimetres, the same on every part. glTF asks that the sets follow each other from 0, and [says a reader should take two](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#meshes): one that takes only two loses this one |

An FBX has the same three, in this order.

The picture is not the set of the lightmaps: there, two islands of one mesh may share texels, and a lightmap would mix
their light. The distances are made for it: [their places](#how-far-from-an-edge-and-a-hollow) are of each face of each mesh, and
**no two faces of a mesh share a texel there**. `no_two_faces_share_a_texel_of_the_distances` looks at each texel whose
middle is on a triangle, and leaves out only those whose middle is on a side of two that touch: the 568 texels of the
trial on the five chairs, and 231 on the corner, were those. An island that goes over itself is cut in this set alone:
each of its triangles goes in the last of its pieces where its texels are free, of the four last, or starts one. It
always ends, and looks at each texel four times at most for each triangle on it. At 512 texels by metre, nothing
was cut in the demo chair, the demo corner, a line turned that goes out and in again, a bar along a line that turns
twice round, and a ring with a hole: their metres never go over themselves. A strip made for the test, whose metres go
back over its first turn, is cut in two, and its two corners at the fold are written twice.

## What is painted

| Picture | Channels | |
|---|---|---|
| Colour | sRGB. Its alpha is the opacity, linear, when a material is [seen through or cut out](#materials-apart): without one, it has no alpha | The tint times the picture of the material, at its metres |
| Normals | As in glTF (OpenGL) | Copied, as no island is turned. Under [a sign](#a-sign), turned with its image |
| Occlusion, roughness, metal | Red, green, blue, linear | As glTF reads them, from one picture. Its alpha is [the number for the engine](#a-number-for-the-engine), when a material has one |
| Distances | Red the edge, green the hollow, linear. Beside the file, where the pictures of an FBX are | [Below](#how-far-from-an-edge-and-a-hollow) |

**The normals are those of OpenGL**, green up, as glTF has them. An FBX does not say it: an engine that reads those of
DirectX, as Unreal does, is told to flip their green.

**An FBX has the same files beside it**, to the byte, and [a copy of the colour](#materials-apart) when a
material is seen through or cut out. The one of the occlusion, roughness and metal is put whole on the
three, with its alpha: an FBX cannot say which channel is read, and it is said. Kassets reads it again as glTF does.

A picture of the material is read at the level that has about one pixel for each texel, between the two nearest, as a
card reads them: without it, a fabric of 512 pixels for 12.8 cm, painted at 512 texels by metre, became squares (the
first run of the trial). Its first level is read as it was decoded, and the levels above it are made once, whatever the
patterns it is read at. A material without a
picture is one colour, in [one block](#a-plain-material).

**The layers wait**: the distances give an engine the wear, wider or narrower as its shader says. A layer painted in
would fix it, and would make each variant a picture of its own.

### A number for the engine

In one material, a shader no longer knows which one a texel comes from: that the painted steel may rust and the tyre
may not. **`ka.material("tyre", { engine = 0 })` is a number from 0 to 1 that Kassets writes and never reads**: what it
means is of the shader. It is 1 when it is not said.

- It is in the alpha of the picture of the occlusion, roughness and metal, which glTF leaves free. When no material of
  the picture says one, the picture has no alpha.
- It is better a quantity, how much something acts, than a code: a card mixes two neighbours at their border and from
  afar, and what lies between two codes is a third one.
- An export without `picture` has the materials by their names, and no place for it: it is said as what is lost.

## How far from an edge and a hollow

**A picture of its own, of the distances [that the masks keep](masks.md#what-is-kept-a-distance-not-a-mask)**: red to
the nearest edge, green to the nearest hollow, 255 the reach, at a quarter of the texels by metre of the model, or at the
number that `distances` says: at 32 texels by metre, a quarter is a texel each 12.5 cm, and a bar of 5 cm has no middle. A shader of an engine divides by the width it wants, as `layers.wgsl` does. The colours of
the corners cannot hold it: all those of a box are on an edge.

- **Its places are of each face of each part.** The masks look at what touches a part: the same board under a book and
  under nothing has other distances. A mesh that several parts share is written once for each list of distances that
  its parts have; parts whose texels have the same bytes share it. On the demo at 512 texels by metre
  (`what_the_distances_add_to_the_demo`), the 82 meshes of the three settings of the corner are written 133 times, and
  their 57,787 points become 64,825; the 7 meshes of the chair are written 11 times, and its 17,380 points become
  23,928. A part far from the origin finds its
  distances in other bits than the same one near it: a byte that is between two may then move by one, and the mesh is
  written once more. Never wrong, less shared.
- Two places of the same distances, in two settings, are one in the picture.
- **The distances are those of all the settings that share the picture**, the script as written and each of
  `picture.settings`: the runs keep their models, in their order, only for what paints them. `ka validate` does not
  paint them, and keeps the islands only. `ka inspect` paints them with all the runs when the setting shown is among
  them; with its own model alone when it is not, as it has a picture of its own then. What it holds: 17 runs of the demo
  chair (as written and 16 widths) keep 2.9 MB of islands, and 23.2 MB with their models, some 1.2 MB each
  (`what_the_models_of_seventeen_runs_hold`). Sixteen settings at most make the 17.
- **One reach for the picture**: that of the largest of its settings, 3 % of its diagonal. The whole one and the broken
  one have two diagonals and one material: with a reach each, a wear would change its width from one to the other.
  `ka inspect` gives it in metres, for a shader to be set in metres.
- **The processor finds them, never a card**: the masks, then each texel, on one thread. The bytes are the same on
  every machine, but for one thing: the angle of a bend is read by `atan2`, `sin` and `cos` of the library of the
  system, which may differ in its last bit from one system to another. A distance exactly between two bytes would
  then move by one. Not seen, not proven.
- **Its margin** is the mean of the texels painted around, four times outwards: a distance has no material to be read
  at its metres.
- **It is a plain PNG beside the GLB or the FBX**, where the pictures of an FBX go: in `textures/` in the folder of the
  models, or in `<name>_textures` beside the file. A GLB and an FBX of the script in one folder share it. glTF has no
  place for it in a material, and a place of our own would be read by nobody. Its name holds a number of its content
  and ends in `_distances`, `chair-1a2b3c4d5e6f_distances.png`: every setting that shares the picture writes the same
  file. It is in the record of the export, and taken back with it.

## Materials apart

- **A material seen through (`opacity`) keeps its own**, `BLEND`, with the same pictures: in the one material, the whole
  model would be sorted and drawn as glass.
- **A material cut out (`cutout`) keeps its own too**, `MASK`, with the same pictures. To cut out the whole material
  instead would test the alpha of every pixel of the model, the opaque ones too. Unity says that [alpha clipping affects
  batching](https://docs.unity3d.com/Manual/urp/lit-shader.html); Godot that its [alpha scissor is faster than a blend
  but has hard edges](https://docs.godotengine.org/en/stable/tutorials/3d/standard_material_3d.html). Read and not tried.
  What it costs: a draw more for each such material.
- Two cut out by two thresholds are two materials. The name of each is that of the model, then what it is:
  `chair`, `chair - seen through`, `chair - cut out 0.5`.
- **The opacity is in the alpha of the colour**, linear, as glTF reads it: the opacity of the material, times the
  alpha of its picture for one cut out. The texels of every other material, their margin with them, have an alpha of
  1: a card that reads a texel for each four on a side reads each alone, as [a plain material](#a-plain-material) is.
  What no island has takes the alpha of the nearest texel that one has, or of one hardly farther: filled as the colour is, from cells of a
  power of two, a texel beside glass would mix it with the opaque islands of a larger cell, and glass would be made
  opaque from afar, or the reverse. A cut out is read at the level of its texels, as its colour is, and keeps its threshold
  from afar as its own picture would. Without a material seen through or cut out, the colour has no alpha, and the
  bytes are those of before.
- **Every file of the picture has the same materials**, those of all the settings that share it, in an order that
  never changes: the one material, the one seen through, then those cut out from the lowest threshold. A model that is
  only glass has that one alone, `chair - seen through`. A mesh is
  then as few primitives of a GLB, or slots of an FBX, as it has materials, in that order. A setting without glass
  has the material of the glass too, and writes the same files.
- An FBX says it as it says any material: the picture of the colour is on `TransparentColor` too, its alpha the
  opacity. That a material is cut out only Kassets reads there, and it is said, as without `picture`. The one
  material wears a copy of the colour without its alpha, as any material that nothing is seen through does in an
  FBX: one more file beside it.

- **A material that [`:sign`](scripts.md#a-sign-with-a-material-of-its-own) lays in place of an image is not in the
  picture**: an engine gives it its own. It is beside the others as the script says it, after them, by its name, with
  the pictures that it has: it takes no texel, wherever it is worn. The first set of its coordinates is the one it has
  without `picture`, from 0 to 1 on a sign, and the two others are [those of every surface](#the-sets-of-coordinates).
  Only the files of the settings that wear it have it. Its number for the engine has no place there, and what a variant
  changes in it is not in the file yet, as for the others.
- `ka inspect` lists them all, by the names they have in the script: `apart      glass, number`.

## The memory it takes

**`ka inspect` says what the export takes on a graphics card, and `memory_mb` judges it**, in `ka validate`
and in the check of a folder in the window, as `texture_size` and `density` judge the picture: `memory     134.2 MB on the card in
one picture`. It is what `ka inspect` says of the GLB that is written, by the same code, and nothing is painted
to know it: the three pictures of the size of the picture, each with its smaller copies, those of a material that a
sign lays, and the shapes of the model.

- **The GLB is the reference**, as it is for `texture_size` and `density`, which judge the picture whatever
  the file. An FBX of a material seen through has a copy of the colour more beside it.
- The corners that the export splits for [the places of the distances](#how-far-from-an-edge-and-a-hollow),
  and the meshes it writes again for them, are not counted: on the demo, [12 % and 38 % more
  points](#how-far-from-an-edge-and-a-hollow), far less than the pictures take.
- A setting that does not share the picture is judged on its own.
- The model that is looked at in the window lays no picture: `memory_mb` judges there what the script takes on
  the card, with the pictures of its materials, and the check of its folder what its export takes.

## When it does not fit

**8192 texels on a side at most.** When the islands at their density do not fit, all the texels by metre are halved,
signs too, until they do, and it is said: `chair: painted at 256 texels by metre, not 512: 8192 is the most on a side`.
A sign is then no more pixel for pixel, and `sign_texels` says it.

- **What a script asks is bounded** as [an export is](hostile-files.md): the pictures are counted in its 2 GiB before
  they are made (three of 8192 x 8192 take 805 MB), the runs of the settings in the time of a run each, 16 at most and
  60 seconds together, as [the runs that `ka validate` tries](hostile-files.md#what-bounds-a-reading). `ka validate`
  runs them once for all the settings it tries.
- Islands come from triangles, which [a run bounds](closed-scripts.md#what-bounds-it): 2,000,000. 65,536 rectangles
  with texels of their own are laid at most, and 400 million looks count the texels on a triangle: [the
  bounds](hostile-files.md#what-bounds-a-reading).
- What the export does not write is said, as today: the layers, a material that a variant changes.

## A sign

[#466](https://github.com/Krinest/kassets/issues/466) lays an image on a place of a shape. What it asked to settle here:

- **`shape:sign(image, point, way, width, { height, turn })`**: `image` is the path of a PNG or a JPEG, or a material, which
  has a `height`; `point` the place, `way` where it is seen from, `width` in metres. Its island has as many texels as the
  image, at its own number by metre.
- **How it is turned**: its top goes towards +Y, or towards -Z on a face that looks up or down, read from the front;
  around a `ka.turned`, along its axis. `turn` turns it by so many degrees, the other way to a clock as it is seen.
- **The limit is `sign_texels`**: the smaller side of each sign, in texels, at least.

In one picture:

- **Its island has the texels of its image, pixel for pixel**: an image of 24 x 12 pixels is 24 x 12 texels, however
  wide the sign is, at its own number by metre. Its faces read it in the first set of coordinates, a texel to a pixel:
  nothing is resampled, and the image reads the right way, turned, round a drum and on a mirrored part, as it does
  without one picture.
- **Its margin is the material it lies on**, 4 texels of it at its metres there, as the margin of any island.
- **Where the image is seen through, what is under it shows**: the colour of the image is mixed with that of the
  material under it by its alpha, in light. `ka render`, the window and the small pictures draw it so before the
  export, by the same code, a pixel of the image each: a sign that is halved is drawn finer than it is exported.
  Signs of one image on one material are drawn over what is under the first of them, which shows only where
  the image is seen through and what is under it is not one colour. An image without alpha costs nothing: it hides
  all. Another is painted again only when its image, what is under it, or its place on a picture under it changed:
  a setting that is dragged elsewhere reads its picture again, and nothing more. One that moves over a picture is
  painted at each run: 1.2 s for an image of 1024 x 512 seen through all over, on CI, unoptimised. Relief, roughness, metal and
  the number for the engine are those of the surface under it, all over the sign. The sign is opaque: it gives the
  colour no alpha. A pixel opaque is written as the file has it, and one not there at all is the material under it.
- **Its relief is turned with the image**: an engine reads the normals of the sign along its image, those of the
  surface along the metres. They are turned from the one to the other, in its margin too, as the sign is turned by
  `turn`, on a face that looks down, or on a part that a mirror or a turn of the shape laid otherwise.
- **What is under it is read at the metres of the surface**, as they are on its largest triangle. That is exact on a
  flat face and round a shape as wide everywhere; round one whose radius changes under the sign, a pot, it may be a
  little off, which shows only where the image is seen through.
- **The same sign is one island**: two signs whose corners are at the same places on the surface and on the image, in
  a mesh that several parts show or in two settings that share the picture, are the same texels. Another sign has
  texels of its own, of the same image too: what shows under it may not be the same. It is the simpler of the two:
  an image that is opaque could be shared, but each of its pixels would have to be looked at.
- **It is one island, however its faces are made**: around the axis of a lid, or after `:warp`, each face may have
  corners of its own at one place. Those whose places on the shape, in metres and on the image have the same bits are
  one corner. Two signs side by side are two: they are not at the same place on the image.
- **`density` does not judge it**, in `ka validate` and in the window: it has the pixels of its image. How far it
  is stretched is judged as for any picture.
- **When the picture is halved to fit, signs are halved with the rest**, and the sentence says each: `chair: painted
  at 256 texels by metre, not 512: 8192 is the most on a side; the sign number of 24 x 12 pixels has 12 x 6 texels`.
  A texel is then the mean, in light, of the pixels it holds, each over what is under it: a pixel that is not there
  gives nothing of the colour it hides, and an image taller than wide is read as finely as one wider.
- **8,184 pixels on a side at most**: with its margin of 4 texels on each side, an image fits in a picture of 8,192.
  A script that asks for one picture and lays a larger image is refused with a sentence.
- Its image is read as the pictures of the materials are, in the memory of the export, at its first level alone. One
  that is no more the size it had when the script ran is not painted, and it is said: its size is read before it is
  decoded, however large it became.

- **`sign_texels` judges it** by the texels it is painted with, halved or not, and without one picture by the pixels
  of its image. `ka inspect` says each sign: its part, its image, its size in metres and its texels.

**A material in place of the image** has none of this: it is [kept apart](#materials-apart).

## What was measured

The trial is commit `c50fb0e2` of the branch `trial/465-one-picture`, which is never merged:
`crates/kassets-render/tests/images/one_picture.rs`. It runs the scripts of the demo and of these pages, and a crate
written for it, whole and broken, lays and paints their settings in one picture, and draws each with the camera of the
image tests, as it is today and with the picture. It does not write a file: the model that is drawn has the picture as
it would be written.

**The picture of all the settings is the size of that of the largest one alone.** Settings, the triangles of all of
them, then the picture of all at 128, 256 and 512 texels by metre, with the share of it that is on a triangle, and the
largest picture of one setting alone:

| Script | Settings | Triangles | 128 | 256 | 512 | One alone, at 512 |
|---|---|---|---|---|---|---|
| Demo chair | as written, no arms, on legs, 0.6 m wide, leaning 20° | 156,748 | 512 x 512, 16 % | 1024 x 512, 37 % | 2048 x 1024, 36 % | 2048 x 1024 |
| Crate | whole, broken | 2,130 | 512 x 128, 28 % | 1024 x 128, 56 % | 2048 x 256, 38 % | 2048 x 256 |
| Shelf of [scripts.md](scripts.md) | as written, 6 boards, 1 m wide, 2 m high | 5,304 | 512 x 512, 17 % | 1024 x 1024, 17 % | 2048 x 2048, 17 % | 2048 x 2048 |
| Demo corner | as written, another seed, no lamp | 100,340 | 1024 x 512, 29 % | 2048 x 512, 57 % | 4096 x 1024, 61 % | 4096 x 1024 |

Of the 649 islands of the five chairs at 512, 97 were the same as one before, 502 inside one before, and 50 had texels of
their own. The shelf is the worst: its long boards decide the width, its sides the height.

**From the model of today**, drawn by the same camera, as [the image tests](image-tests.md) measure it: the share of the
pixels that moved by more than 2, and the most one moved, at 384 pixels and from afar, at 96.

| Script | 128 | 256 | 512 | 512, from afar |
|---|---|---|---|---|
| Demo chair | 1.35 %, 24 | 0.32 %, 36 | 0.83 %, 53 | 2.63 %, 58 |
| Demo chair on legs, from the picture of the five | 1.57 %, 26 | 0.38 %, 29 | 0.97 %, 53 | 2.97 %, 54 |
| Crate, whole | 17.3 %, 13 | 11.7 %, 13 | 5.8 %, 10 | 0.88 %, 5 |
| Crate, broken | 4.6 %, 11 | 1.3 %, 7 | 2.2 %, 8 | 0.37 %, 10 |
| Shelf | 0 %, 2 | 0 %, 2 | 0 %, 2 | 0 %, 1 |
| Demo corner | 0.13 %, 37 | 0.45 %, 51 | 1.20 %, 96 | 5.99 %, 90 |

The pictures were looked at, one by one. Nothing is seen at 384 pixels: no seam, no line along a margin, the
cut of the crate as it is. The crate is a fabric of 512 pixels for 12.8 cm, laid on 128 texels by metre: its grain is
gone, which is the most of its pixels, by a little each. What moves most is where small islands of other materials are
side by side, the books of the corner and the casters of the chair, and from afar: a card reads a level of the picture
where their 4 texels of margin are less than one, and they mix.

**The time and the memory**, on CI, optimised, on one thread:

| | Demo chair, 5 settings | Demo corner, 3 settings |
|---|---|---|
| Islands found | 5 ms | 3 ms |
| Laid, at 512 | 1 ms | 4 ms |
| Painted, at 512 | 0.85 s | 1.25 s |
| Edges and hollows of each setting | 5.2 s | 3.5 s |
| Their distances painted, at 64 | 1.2 s | 1.4 s |
| The three pictures, at 512 | 25 MB | 50 MB |
| The most the process held more | 69 MB | Not more than before it |

The edges and hollows are [those of the masks](masks.md#time-and-memory), made once for each setting: they are most of
the time. The memory is that of the pictures, and of the pictures of the materials read at each level.

## In which order

Each is one pull request. The layout takes the islands of several runs and a number of texels for each island from
the first one: the two things that could not be added later.

| | Issue | Scenarios |
|---|---|---|
| 1 | `feat(core): a script lays its surfaces in one picture`: `picture = { density }`, the islands, the layout; `ka inspect` says the size, the share on a triangle and the islands; `texture_size` and `density` judge it | `an_island_lies_on_whole_texels`, `an_island_is_never_turned`, `islands_start_and_end_on_blocks_of_four`, `the_same_script_gives_the_same_layout`, `an_island_has_its_own_texels_by_metre`, `a_plain_material_takes_one_block`, `a_plain_material_has_its_margin`, `inspect_says_the_size_of_the_picture` |
| 2 | `feat(core): the settings of a script share its picture`: `picture.settings`, an island inside another | `an_island_inside_another_of_its_material_lies_there`, `a_surface_of_one_setting_has_texels_of_its_own`, `each_setting_gives_the_same_picture`, `a_setting_out_of_the_list_has_a_picture_of_its_own` |
| 3 | `feat(core): how far each place is from an edge and a hollow, in a picture` | `a_distance_is_painted_at_a_quarter_of_the_texels`, `the_distances_have_a_number_of_their_own`, `the_settings_have_one_reach_and_inspect_says_it`, `each_face_of_a_mesh_has_its_own_place_for_its_distances`, `no_two_faces_share_a_texel_of_the_distances`, `a_mesh_shared_by_parts_of_other_distances_is_written_apart` |
| 4 | `feat(core): a glb of one picture and one material`: the three pictures, the margin, the fill, the three sets | `an_exported_model_looks_like_the_model_of_today`, `a_picture_is_read_at_the_level_of_its_texels`, `a_plain_material_stays_itself_from_afar`, `the_margin_is_the_material_at_its_metres`, `a_number_for_the_engine_is_in_the_alpha`, `without_a_number_there_is_no_alpha`, `what_no_island_has_is_filled_from_the_nearest`, `the_sets_are_the_picture_the_distances_the_metres`, `a_picture_too_large_halves_its_density` |
| 5 | `feat(core): an fbx of one picture and one material` | `an_fbx_has_the_three_sets`, `an_fbx_of_one_picture_is_read_as_its_glb` |
| 6 | `feat(core): a material seen through or cut out keeps its own` | `a_material_seen_through_keeps_its_own`, `a_material_cut_out_keeps_its_own`, `two_thresholds_are_two_materials` |

The window exports through the same code, and says what the command says: nothing of its own to build. The signs of
[#466](https://github.com/Krinest/kassets/issues/466) come after 4.

## What waits

| | Why it waits |
|---|---|
| Layers painted in the picture | The distances give the engine its wear. A layer painted in fixes it, and gives each variant a picture of its own |
| Quarter turns of the islands | Of the four scripts, only the shelf gained: 2048 x 1024 in place of 2048 x 2048 at 512, its boards lying. A turned island turns its normals, which are copied now. The layout takes it later without changing the rest |
| A file that no script made | Its coordinates are not in metres, may overlap, and would have to be unfolded: Kassets does not make that model. A script that places one with `ka.file`, in the script as written or in one of the settings that share the picture, has no picture at all, and it is said once, with the setting: `picture.settings (lid=true): chair.glb is placed with ka.file: one picture takes only what a script made, in metres` |
| Light given off, height | No material of a script has them |
| The window showing the model as it is exported | `ka inspect` says the size and the share; an export is opened to be seen. With the first who needs more |
| Compressed pictures (KTX2) | PNG is what every engine imports. The blocks of 4 are ready for it |
| Parts joined in one mesh | The parts keep their names, which the engine holds on to. Static batching joins what shares a material |
