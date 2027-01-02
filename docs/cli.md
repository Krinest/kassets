# Command line

`kassets` and `ka` are the same command. Only the help shows the name it was started by.

```
ka [<folder>]
ka api [<name>] [--json | --luau]
ka new <file.kasset> [--json]
ka inspect <model or script> [--set <name>=<value>]... [--set-variant <part>=<name or file>]... [--detail fine|light] [--variant <name or file>] [--trial] [--motions] [--pieces] [--folder <path>] [--json]
ka validate <model, script or folder> [--folder <path>] [--trust] [--json]
ka search <words>... [--folder <path>] [--json]
ka categories [--folder <path>] [--json]
ka categories move <model>... --to <category>
ka categories rename <category> <new name>
ka categories reset <category> | --all
ka size [--folder <path>] [--json]
ka size set <model or folder>... --factor <n> | --width | --depth | --height <length>
ka size reset <model or folder>...
ka limits [--folder <path>] [--json]
ka limits set <limit> <value> [--category <category>]
ka limits unset <limit>... [--category <category>]
ka views [--folder <path>] [--json]
ka views keep <name> [--eye-height <m>] [--distance <m>] [--fov <degrees>] [--direction <side or degrees>] [--light inside] [--replace]
ka views rename <name or file> <new name>
ka views delete <name or file>
ka looks [--folder <path>] [--json]
ka looks rename <name or file> <new name>
ka looks delete <name or file>
ka variants [--folder <path>] [--json]
ka variants rename <name or file> <new name>
ka variants duplicate <name or file> [<new name>]
ka variants delete <name or file>
ka variants give <model> [<other model>]
ka variants give <model> [--object <gone> <new>] [--material <gone> <new>]
ka variants keep <model> [<name>] [--variant <name or file>] [--replace] [--set <name>=<value>]…
ka variants reset <model> [--variant <name or file>] [--check]
ka references [<model>] [--folder <path>] [--json]
ka references add <model> <picture> [--name <name>] [--view <name> | --camera <json or file>] [--over [--opacity <0 to 1>] [--move <right>,<down>] [--scale <n>]]
ka references rename <name or file> <new name>
ka references delete <name or file>
ka place <script> <piece>… [--at <x,y,z> | --by <x,y,z>] [--turn <degrees>] [--alone] [--try] [--folder <path>] [--json]
ka place <script> <piece> [--at <x,y,z> | --by <x,y,z>] [--turn <degrees>] [--alone] [--setting <name>=<value>]… [--variant <name, file or none>] [--meant <path>]… [--not-meant <path>]… [--try] [--folder <path>] [--json]
ka place <script> <piece> --by <x,y,z> --repeat <how many> [--try] [--folder <path>] [--json]
ka place <script> <piece>… --away | --as-script [--try] [--folder <path>] [--json]
ka place <script> --model <model> --at <x,y,z> | --on <piece> [--turn <degrees>] [--try] [--folder <path>] [--json]
ka render <model or script> [--set <name>=<value>]... [--set-variant <part>=<name or file>]... [--detail fine|light] [--output <file.png>] [--size WxH] [--view <name> | --camera <json or file> | --reference <name or file> [--with-reference]] [--variant <name or file>] [--trial] [--motion <name> [--at <seconds>] | --broken <0 to 1> [--piece-colours]] [--beside <other> | --curtain <other> [--at <0 to 1>]] [--other-variant <name or file>] [--other-set <name>=<value>]... [--other-set-variant <part>=<name or file>]...
ka export <script> [--to <file.glb|file.fbx>] [--set <name>=<value>]... [--detail fine|light] [--variant <name or file>] [--folder <path>] [--json]
ka export --all [--check | --trust] [--folder <path>] [--json]
ka export <script>... --engine [--folder <path>] [--json]
ka export --all --plan | --engine [--trust] [--folder <path>] [--json]
ka engine set <model> always | on-demand | never [--variant <name or file>] [--folder <path>] [--json]
ka trust [<folder>] [--remove] [--json]
ka update [--channel stable|beta|next | --version <X>] [--check] [--yes] [--json]
ka remove [--all] [--yes] [--json]
ka --version
```

## Without a command

The window opens, and the command ends with it: code 0 when it is closed. `ka <folder>` opens that
folder and lists its models; `ka` alone, as the menu of the desktop, lists [the folders that were
opened](window.md#without-a-folder) and reads nothing until one is chosen. A path that does not exist is an
error, before any window: the code is 3. A file given in place of a folder is said in the window, which offers to
choose another.

A command named like a folder wins: `ka render` is the command, `ka ./render` opens the folder.

Nothing is written in the folder. The last one is kept in `$XDG_STATE_HOME/kassets/state.toml`
(`~/.local/state` without the variable). A file that cannot be read or written there is said on the
error output, and prevents nothing.

There is no option; `--json` alone is a wrong command. Without a screen (neither Wayland nor X11),
or when no window can open, it says so and the code is 4.

With `KASSETS_TIMES` set, each picture of the model writes the time it took on the error output, the
work of the card included, and each model of a setting [where its time went](window.md#the-times).

The commands below open no window and need no screen.

## The opened folder

Files are only read from one folder, the model included. It is the folder of the model, or
`--folder <path>` when its textures are elsewhere. A model that is not in the folder given is a
wrong command. A model reached through a link counts where it really is. A script that asks for a file above that folder,
as `require("../mats")`, is told to give one that holds both with `--folder`.

## A script

`inspect`, `render` and `validate` also take a `.kasset` file, [a script that makes a model](scripts.md), and
`export` takes nothing else.

- **A `.luau` file is a helper**, which gives no model: given to a command, it is a wrong command, and it is said.
  One that ends with `return ka.model(…)` has its own words:
  `error: chair.luau: a model is a .kasset file: rename it to chair.kasset`.
  Kassets renames nothing: [moving a project of before](moving-to-kasset.md). So is a file named `.kassets`.

- **A script that is named is run**: naming it is asking, for it and for those it requires. Nothing is
  remembered. A script that was only found in a folder is run when [its project is trusted](#trust).
- It reads files from the root of [its project](variants.md#the-root-of-the-project), found from its folder
  up, or from `--folder`. The paths that a command says go from there. When Kassets keeps nothing around it, that is
  the root of its Git repository, or its folder without one. `--folder` says another one, and the repository is then
  not looked for.
- It is in metres: a size [corrected](kassets-toml.md#scale) by the project does not apply to one.
- An error says the script that is wrong, which may be one it requires, as it is found from the current
  folder, and its line:

```text
error: chair.kasset:78: there is no setting "widht": "width"?
```

## `api`

Says the functions that a [script](scripts.md) makes a model with. No project is needed, and nothing is run.

- `ka api` is one page, and enough to write a script from nothing: one that is whole, the units and the axes,
  every function with what it takes, what a script cannot do, and the next commands.
- `ka api <name>` is one function: what it takes with the units, the limits and what is used without it, the
  mistakes that are easily made and what is said of them, and a script that uses it. **From its first line,
  `--!strict`, to the end, that script is a file as it is.** The name is `box`, `ka.box` or `:move`. That of an
  option finds its function when only one has it. Another name is a wrong command, which proposes the right one.
- `--json` is for a program: [see below](#api-1). With a name, that function only.
- `--luau` is a file of types for the tools that check Luau: [how to use it](scripts.md#in-an-editor).

A limit so far that it only stops a mistake, such as 1,000 km, is in the JSON and not in the text.

## `new`

Writes a [script](scripts.md) to start from: the one that is whole on the page of [`ka api`](#api), a stool, to
the byte. One line says what was written and how to see it:

```text
chair.kasset: written. See it: ka render chair.kasset
```

- `.kasset` is added to a name without an ending. Another ending is a wrong command, which says the right name.
- **Nothing is written over**: neither a file, also one that appears meanwhile, nor a link, wherever it leads.
  That is a wrong command. The file is written whole or not at all.
- A folder that does not exist is not made: the code is 3, as when the file cannot be written.
- A name that Kassets would not follow is a wrong command: one that begins with a dot, that is not UTF-8, or
  that holds a control character or a `\`.
- Writing a script [trusts](#trust) nothing. When its project is not trusted, a second line says it, with the
  command.

## `inspect`

Says what a model (FBX, GLB or glTF) contains: its size, its triangles, its parts, its materials, its
textures found and missing, and the warnings. A texture that the model does not name rightly is
[looked for by its name](textures.md), in the opened folder only.

In text, a length is in centimetres under one metre. The warnings come before the lists. A missing
texture is marked with `!` and listed first; one found is shown by its path, and only by another way
than where the model says is it said; one held by the model goes by its name. `double sided` is said
when the materials of the model differ.
A list stops after 40 rows and says how many more there are.

The lights of a glTF are left out, even when it says it needs them: Kassets has its own. So is a node that it hides
(`KHR_node_visibility`), with all that is under it: none of them is a part, and a warning says how many they
are. The paths of the other parts are those they have when it is shown. Compressed shapes and
pictures are left out and said too. A glTF that needs another extension that is not read is an error, unless it only
changes the look of a material.

`triangles` are those that are drawn: a mesh counts each time a part shows it. When some meshes are shared, those that
are `unique` come after them, each mesh once, as the file holds it. The meshes are those that have a triangle and
that a part shows. When nothing is shared, one number says both.

```text
triangles  29,096 drawn, 22,376 unique, in 7 meshes
```

`memory` is what the model takes on a graphics card: its shapes, and its textures with their smaller copies.
It is counted as the renderer lays them out, without a card and without decoding a picture. It is a fact,
never a warning.

```text
memory     8.4 MB on the card: shapes 1.0 MB, textures 7.3 MB
```

Of a script that asks for [one picture](one-picture.md#the-memory-it-takes), it is what its export takes, in
the picture: `memory     134.2 MB on the card in one picture: shapes 0.0 MB, textures 134.2 MB`.

When the project [corrects the size](kassets-toml.md#scale) of the model, the size is the corrected one,
and the factor is said with the line of `kassets.toml` it comes from. The project is found from the opened
folder up. So do `validate` and `render`.

The [variants](variants.md) of the model are listed last, by name: the file of each, how many places it
changes, how many parts it says that the model does not have any more, and whether a trial is
[kept](changes.md#where-a-trial-is-kept) on it. Each of those parts is under it, with the part that may
be it when one is likely. A model without a variant has no line. The project is found from the opened
folder up. A file of variant that is not understood is a warning, whatever model it is for, and does not
stop the rest.

**A script** is run as it is written, or with the options below. Its settings come before the parts, under the
titles of their groups: the value it was run with, what each takes, and its note. One that the script did not ask
for is `not read`: without armrests, their height changes nothing. A variant also says how many settings it gives. A part that
[the settings take away](scripts.md#a-part-that-sleeps) is not one that is gone.

```text
settings (10)
  Seat
    width        0.5 m    0.42 to 0.7 m
    depth        0.476 m  0.4 to 0.56 m
```

A script that uses others, or models of its own, says what it is [made of](assemblies.md#what-it-is-made-of): each with
the variant and the settings it was given, how many times it is there, and which one asked for it. A number after the script is the
line of a model that stays in it. One that is there 0 times gave its part to the one that asked, which gave it back as
it is. `not given` are the other settings of its script, with the values it was made with: `(variant)` after one that
its variant gives, the first eight only.

```text
made of (3)
  source            times  asked by          settings   not given
  street.kasset     1
  street.kasset:16  2      street.kasset     lamps = 6
  street.kasset:5   10     street.kasset:16
```

The [label](assemblies.md#the-label) of a part comes after its name, between quotes: `lamp_1 "Lamp by the door"`.

`position` is where a [point](scripts.md#a-piece-on-a-point) is in the model, in metres, to the millimetre. That of the
other parts is in the [JSON](#inspect-1), with their turns.

With [a setting of one occurrence](#a-setting-of-one-occurrence), it says what to write in the script for it to stay,
where, and what the assembly gave in its place:

```text
tried (1)
  part         to write                 in             in place of
  yard/lamp_2  lamp:make({ high = 4 })  yard.kasset:7  high = 3
  only there: yard.kasset does not follow
```

The pieces that [a hand placed](assemblies.md#places-given-by-hand) come after what is tried: where each is in what holds it,
how much it is turned over what the script gave, and where the script puts it.

```text
placed by hand (3)
  part             at             turn  in place of
  yard/crate_7     1, 0.05, 0.3   15    0.6, 0.05, 0
  yard/crate_9     taken away           3, 0.05, 0
  yard/crate_k7m2  -5.4, 0.85, 0        nothing: it is ./crate.kasset
```

When [its settings or its variant](assemblies.md#its-settings-and-its-variant) come from that text, and not from the script,
one column more says them, `made with`: `high = 4, variant worn-2k4p`, or `no variant`. They are those that its model takes:
what it does not is a warning.

The [movements](movements.md) that a script declares come after its settings: the setting of each, both ends and how
long it takes. With `--motions` they are noted, which runs the script again along each: the parts that each moves and
in how many moments, or why it is refused. One that is long because a part turns around an axis
[far from its own origin](movements.md#how-the-places-are-noted) is a warning, `far_pivot`, that says what mends it. One
that a build for an engine leaves out, in whole or in part, is another, `motion_left_out`, in a project that
[asks for a build](engine.md#what-an-engine-gets). So is a piece placed by hand that [does not follow
it](movements.md#on-the-command-line) any more, `out_of_motion`.

```text
movements (2)
  open   open from 0 to 110  1.5 s  1 part in 5 moments
  close  open from 110 to 0  1 s    1 part in 5 moments
```

When a part says [what it is made of](scripts.md#what-a-part-is-made-of), the list of the parts has a column more,
`matter`. When one is to be broken into pieces, and the project does not turn [`destruction`](kassets-toml.md#modules) on,
it is said once: with a line that says `false`, under `modules`, and without a line, as a warning, `module_not_said`.

```text
modules    destruction is off in kassets.toml: no part is broken into pieces
```

When a point of a script [holds something](fixings.md), a list says it after that of the parts: its path, its `role`, and
its parts, each with how far it is when the point is not in it. `outside` is what an anchor holds to, and `holds nothing`
is said of one that is too far, or whose part is hidden. One that a hand took away is named, `yard/crate_7, taken away`. It asks for `destruction` as the pieces do, but for one that holds
[a rope](ropes.md). When those of a model take [too long to look at](hostile-files.md#what-bounds-a-reading), `not looked at`
is said of each, and a warning, `not_read` at `fixings`, says it: a build that has them is refused. When it is all the models
together that take too long, there is no list, and a build may be refused.

```text
fixings (3)
  gate/hinge_top  hinge    gate/post, 0.3 cm away  gate/leaf, 0.3 cm away
  gate/hinge_low  hinge    gate/post, 0.3 cm away  gate/leaf, 0.3 cm away
  gate/foot       footing  gate/post               outside
```

When the script has [a rope](ropes.md), a list says it after the fixings: its path, its width, its length, how far it hangs
from the straight line between its ends when it does, as [the window](window.md#what-only-pulls) says it, and each fixing
that holds it at so many metres of its line. An end that nothing holds is said `free`, and is no warning. A fixing that is
as near to two bits of the line has both, and a warning, `two_places`. One that is left out is said without `--pieces` too:
an error, `holds_nothing`, when it is too far, or a warning, `fixing_left_out`, when a variant hides what it holds or a hand moved it too far or took it away.

```text
ropes (1)
  mast/stay  1.2 cm wide  6.503 m long  mast/stay_top at 0 cm  mast/stay_foot at 6.503 m
```

With `--pieces`, in a project that turns it on, the parts are [broken](broken.md), which may take seconds: how many pieces
each one gives and their mean size, or why it is not broken. They are those of [the build](pieces.md): the same count, of the
same pieces. The script is run once more for it. Without the line in `kassets.toml`, it is refused as a build is, with the
line to write. With `false`, nothing is broken nor said.

```text
pieces     112, each part once
...
parts (7)
  part        triangles  materials  matter    pieces
  yard        0
    ground    12         slate
    lamp      12         iron       steel
    corner    0                     concrete
      wall    32         paint      concrete  78, 0.22 m
      coping  12         slate      stone     10, 0.23 m
      steps   24         paint      concrete  24, 0.23 m
```

Parts that have the same pieces, as those of a wall that is placed ten times, are broken once: the count is on the
first, with `×10`, and the others say `the same`. The mean size is the side of a cube of the mean volume: a wall that is
thinner than its pieces has a smaller one than its script asks for, and splinters a larger one, as they are long. A part
that cannot be broken is no error of the command. Another one with the same reason says `not broken, as` and the path of
the first. One whose [shapes touch nowhere](broken.md#several-shapes) has a warning, and so has one whose shapes
[go through each other](broken.md#several-shapes) into a piece that is most of it.

Then [what the pieces of two parts rest on](pieces.md#what-rests-on-another-part), once all the parts are counted: how
many two pieces do, of how many two parts, `rests      40, between the pieces of 3 two parts`. They are those of the
whole model, as it is placed: each occurrence of a model has its own, where a build says them once, in that model. When they
take too long, it is a warning, `not_read`, with the sentence that stops a build. Two parts whose pieces [go too deep into
each other](pieces.md#what-rests-on-another-part) to rest, which a build does not say, have a line, with the two that go the
deepest: `sunk       2 two parts go too deep into each other to rest, the deepest house/wall and house/beam, 100 mm in`.
Two parts whose pieces [nearly touch](pieces.md#what-rests-on-another-part), from 1 to 5 mm apart across a face, and that
rest on each other nowhere, are held by no fixing and are not sunk, have a line too, with the two that are the nearest:
`near       1 two parts nearly touch and rest on nothing, the nearest wall/course_0 and wall/course_1, 2 mm apart`.

The parts of each model have [one limit](pieces.md#what-is-not-broken) together, as in a build: those of a model that it
places are of that model, whose output has a limit of its own. Past it, the line of the pieces says how many of the parts
of that model were counted, how many fit, and from which part on they are not. Those that were not say `not counted`. The
code is 0 all the same.
[`ka export --all --plan`](engine.md#the-plan) breaks what an engine gets, output by output, and its code is 1 when one
is refused.

Two parts of one name in one place are [a warning](#validate), as for `validate`.

| Option | |
|---|---|
| `--folder <path>` | [The folder](#the-opened-folder) that files may be read from |
| `--set`, `--detail` | With a script, as for [`render`](#the-settings-of-a-script). `--set` also takes [a zone](#a-zone), of any model |
| `--variant <name or file>` | With a [variant](variants.md) of the model, named as for [`render`](#a-variant) |
| `--trial` | With what is tried on the model in the window, or on the variant with `--variant`, as for [`render`](#render). It is not kept: nothing is written |
| `--motions` | With the [movements](movements.md) of a script noted |
| `--pieces` | With the parts of a script [broken into pieces](broken.md), and counted |

All that is said is then of the model so made: `ka inspect chair.kasset --set width=0.62 --detail light` says its size
and its triangles without an export. The variant and the light detail are said under the name of the model, and so is
`standalone` when its script [says it](assemblies.md#what-a-script-says-it-is).

With `--variant`, the model is the one that [`export`](#export) writes: with the settings of the variant and its
changes, without what is hidden nor the materials that nothing wears any more. Its [zones](zones.md) are parts like the
others, inside their object. What a file does not hold, as the layers or the labels, is a warning, and so is a part
that the variant says and that the model does not have any more. A model that is a file is said with its variant in
the same way.

With `--trial`, it is the same with what is tried, and the settings have the values that are being tried: what was chosen
in the window is read there, before anybody keeps it. A model without a trial is said as it is, with a warning.

### The same corners

Two boxes that touch have triangles with the same three corners, that face opposite ways. Nobody sees them, and it
is no fault: `inspect` counts them, gives no warning, and `validate` says nothing of them. The count matters to
who compares it with that of another tool: [some keep one triangle for three corners](scripts.md#what-an-fbx-asks).

```text
parts (1)
  part   triangles  same corners  materials
  boxes  24         2             wood
```

`same corners` is how many triangles of the part such a tool leaves out: where three have the same corners, it is
two. The column is there only when a part has some.

- Corners are the same when they are exactly at one place, whatever their numbers in the file, their order and
  the way the triangle turns. A cube has 24 points in a file, and 8 places.
- The whole mesh of the part is looked at, whatever its materials, and never two parts together. A mesh that
  several parts show is said for each.
- A triangle that has two corners at one place has no surface, and is not counted here.
- Nothing is counted in a mesh of more than 4 million triangles, and it is said.

### The objects that are the same

Five casters are one piece, there five times. `inspect` says it, wherever they are and however they are turned:
[`same.md`](same.md) says what counts.

```text
parts (12)
  part              triangles  materials                              the same
  chair             0
    frame           7016       plastic, painted_metal, brushed_metal
      armrest_left  1620       plastic, painted_metal, rubber         ×2: armrest_right (mirrored)
      back          4608       fabric, plastic
      caster_1      1680       plastic, brushed_metal, rubber         ×5: caster_2, caster_3, caster_4, caster_5
```

The first of them says how many they are, itself included, and names the others: by their path when they are under
another part. One that is as in a mirror from the first is `(mirrored)`.

- One that is beside the first has no row of its own when it would only say the same: as many triangles, the same
  materials, the same label or none, and the same names in what it holds. What it holds is counted with it, and not
  named again. The number of `parts` is still the one of the model.
- More than 40 names are cut, as a list is.
- The column is there only when some are the same.
- With `--variant`, they are those of the model without its changes, less what is hidden: one that is painted
  otherwise is still the same piece, and has its row.
- The work is bounded. When the bound left something out, `not all of them were compared` is under the list, and
  `complete` is `false` in the JSON. It is no warning.

### What is inside out

`inspect` and `validate` say, as the warning `inside_out`, the part that shows the back of its triangles where
their front should be: an engine that draws one side only shows holes there. A part is judged as it is drawn: one
that is mirrored, its scale below zero, has its triangles turned over with it, and is right when its mesh is.

A part is cut in pieces: the triangles that go on from one to the next, once the corners that are at one place
are joined, whatever their materials.

- **A closed piece**, whose every edge is between exactly two triangles, has an inside. Its triangles that look
  inward are said. When its material is drawn on both sides, they are said only if they also look against the
  normals of the file.
- **The other pieces** have no inside. They are said when their triangles, nine tenths of their area at least, look
  against the normals the file gives.

A false alarm is worse than nothing said. So this is not judged:

- an open piece whose normals follow its triangles, a plane or a curtain: nothing tells which side was meant;
- a closed piece drawn on both sides, when its normals follow its triangles;
- a closed piece with next to no volume, under a thousandth of the box around it: a sheet and its back;
- a piece wholly inside another one of the same part: it may be the wall of a hollow;
- a few panels turned over among others that are open and right;
- corners that are not exactly at one place: the piece counts as open;
- a mesh of more than 4 million triangles;
- the last pieces of a model with so many wrong ones that telling which are inside others would take
  seconds: they are left out of the count.

A shell that is made to be seen from the inside, such as a room or a sky, is said: it does look inward.

### What shares a plane

`inspect` and `validate` say, as the warning `faces_in_conflict`, the faces that are in one plane, turned the same
way, one over a part of the other. Both are as near to the eye, so the one that is seen changes from a pixel to the
next and when the view moves. There is one warning for each two materials, in one part or in two, with the area that
both cover, counted once, and a place in it:

```text
warning: post.kasset
  faces of the part "post" (material "red") and of the same part (material "blue") share a plane on 2.34 m², around (-0.188, -0.508, 0.047): they flicker
```

Shapes that go into each other are no fault, whatever they share: most models are made so. Parts are compared where
they are in the model, turned and scaled.

- **Two planes are one** when they are less than 0.05 mm apart over all that both cover. A depth of 24 bits tells
  0.06 mm at 10 m, with a near plane at 0.1 m. A picture laid 0.1 mm over a wall is left alone. Past 105 m from the
  origin, the distance grows as the numbers of a file get less exact: 0.5 mm at 1 km.
- **What is too small is not said**: under 1 cm², or under a thousandth of the smaller of the two, all the faces of
  its material in its part together.
- **A material over itself** is said only when it has a picture: without one, nothing shows.
- **A material that is cut out** counts whole: its holes are in its picture, which is not read here. **One that lets
  light through** is said over one that does not, and not over another one: neither hides the other.

This is not judged:

- faces that look at opposite ways, also when their material is drawn on both sides;
- whether a third shape hides the place;
- a part that is made flat;
- a model that shows more than 4 million triangles: it is said, as `not_read`.

The work is bounded, by the triangles of the model. Past it, a conflict may be missed, and the area that is said is
`at least` what there is.

### How a picture lies on a surface

`inspect` and `validate` measure, for each triangle, the way from the surface to the pixels of its picture: the
coordinates, the repeat of the material and the size of the picture, on the part as it stands in the model. So a
picture that is not square is judged right, and a part that is made longer stretches its picture. What is said is
by part and material, by the share of that surface, in square metres: tiny faces do not count.

- **`stretched`**: the picture is at least 4 times longer one way than the other, on more than a quarter of the
  surface. The sentence says how many times, the mean there, and the share.
- **`flat_uvs`**: the coordinates hold no surface on more than a quarter of it. Each triangle there is a line of
  the picture, drawn as stripes: the sides of a box whose picture is laid from its top.
- **`over_limit`**: the pixels by metre are not those of the limit [`density`](kassets-toml.md#limits), on more than
  a quarter of the surface. Without that line, no density is judged. So it is for a picture that is stretched more
  than [the project allows](kassets-toml.md#how-far-a-picture-may-be-stretched): it then takes the place of `stretched`.

The two first are warnings. Common shapes are under the four times: the sphere of most tools stretches its
picture twice around its middle, and a thin bar of the demo chair 3.2 times. The poles of a sphere, the bevels and
the rims are under the quarter.

Of the 462 files of three public collections (the samples of Khronos, three.js and Assimp), 24 have one of the two:
bars whose picture is 8.7 times longer one way, the handle of a door and the arrows of three axes whose sides are lines
of their picture, the eyes of a character.

The picture is the one of the colour, or else the first of opacity, metallic, roughness, normal, occlusion and
emissive. The others may be laid otherwise: they are not measured.

A false alarm is worse than nothing said, and small models are often painted with a palette. So this is not
judged:

- a triangle whose corners are all at one point of the picture: one colour was wanted. It is neither stretched, nor
  without a surface, nor of any density;
- triangles on lines of the picture, when the same picture is not seen as densely on a tenth of the surface of the
  part: they are a gradient. A part laid wholly from its side looks the same, and is not said;
- a picture of 8 pixels or less on a side: it holds colours or a gradient;
- for the stretch, a part from side to side of which there are fewer than 16 pixels: its faces were made small on
  a palette;
- a picture that is missing or cannot be read, which has a warning of its own: without its size, nothing tells
  whether the coordinates are right for it, and in units of the coordinates a right picture twice as wide as
  high would look stretched;
- coordinates that are not numbers, or farther than 10,000 repeats: a file does not tell their pixels apart;
- the materials that the project [leaves out](kassets-toml.md#checks): decals, labels, or a gradient whose
  strips have a width.

## `validate`

Says whether a model, or every model of a folder, can be used: the errors (it cannot be shown, or it goes over
[a limit of the project](#a-limit-of-the-project)) and the warnings of each.

A folder given is the opened folder, and `--folder` goes with a model only. Its models are those
found under it, sorted by path, and [the scripts that give one](scripts.md#the-files). A linked folder is not followed, a hidden
one is not entered, and a link that leads out of the folder is left out.

A model that fails never stops the others. In a folder, one that cannot be opened is an error of
that model: the code is 1. The code is 3 when the path given cannot be read, a model given alone
included, with the same error as `inspect`. A folder without a model is not an error: it is said,
and the code is 0. The size that is judged is the
[corrected](kassets-toml.md#scale) one. When `kassets.toml` is not understood, it is said once on the error
output, and each model is judged in the size its file says. A folder under the one given that cannot be read, or a folder too large or too
deep, is said too, without changing the code.

The [variants](variants.md) of the models that are checked are read too, and listed once for the whole
folder. A part that a variant says and that the model does not have any more is a warning of the model,
`part_gone`, with the name of the variant and, when one is likely, the part that may be it. It is what to
run after a model was exported again. A `pattern` where no texture of a change is worn changes nothing, and is a
warning too, `pattern_alone`, with the name of the variant and what to write. A variant whose model should be among
those checked and is not there is said, and so is a file of variant that is not understood, whatever model it may be for: once
each, and neither changes the code nor counts as a model. A model checked alone has its variants only.
A key that is not known in a change, as one typed wrong, is a warning too, `unknown_key`, with its line: it is
[kept, and changes nothing](changes.md#how-it-is-written).
Trials are not looked at. In text, and on the error output, the files of variants stop after 40, with how many
more there are.

**A script** is run as it is written, then with the settings of each of its variants, then with each setting
at its lowest and at its highest, each other choice and the other side of each switch, one at a time. What
gives no model then is an error of the script, with the setting that breaks it:

```text
error: chair.kasset
  chair.kasset:14: with width = 0.7: too wide
```

- A warning that only comes with one of them is said once, with the first that brings it.
- Two parts of one name in one place are a warning, `same_name`: only their order tells them apart. When `:make` gave
  them all, it says [what to do](assemblies.md#the-key).
- What a variant says of the settings and that the script does not take is one too, `setting_unmet`.
- An open skin that goes through the flat piece that closes it is one, `side_not_sure`, on the line of
  `ka.skin`: [its outside](scripts.md#the-outside-of-an-open-skin) may be its inside, and `flip` says it.
- A [place given by hand](assemblies.md#places-given-by-hand) that is not put on is one, `not_placed`, on its line, and so
  is one whose piece the script moved since, `moved_since`. Both are said of the script as it is written, but for a piece
  put down by hand whose key a setting gives to a part of the script: it is said with that setting. A file of such places
  that is beside the script and that no script asks for is `not_placed` too, once.
- A piece put by hand that goes through something is one, `goes_through`, with how deep, and so is one that is near
  nothing, `touches_nothing`, with how far the nearest is, and one that stands where a movement moves a part, `in_the_way`,
  with the moment: [what a piece meets](assemblies.md#what-a-piece-put-by-hand-meets). One that the script moves along a
  movement, and that stays where the hand put it, is one too, `out_of_motion`, with the movement, and so is one that stands on
  a part that a movement takes away from under it, or moves under it, with the moment. A piece is only told of what
  its new place adds to what its script does. They are said of the script as it is written, on the line of the piece, unless
  its table says that it is `meant`. Each ends with the command that says it is right so:
  `. If it is right so: ka place yard.kasset yard/crate_7 --meant yard/shed`, with `--folder` when it was given, or when
  the folder that is checked is not found from the script alone. The models that are placed are run alone for their
  movements, and one whose movements cannot be noted so is said, `not_tried`.
- A script that [says what it is](assemblies.md#what-a-script-says-it-is) and is not has an error, `wrong_kind`,
  on the line of its `ka.model`: an assembly that draws, an asset that places another model. It names the first
  part that is drawn, or the first model that is placed, and how many they are. The code is 1.
- A part that [its matter](scripts.md#what-a-part-is-made-of) breaks into pieces, and that cannot be, is a warning,
  `cannot_break`, in a project that turns [`destruction`](kassets-toml.md#modules) on. It says why and what to do: the
  part has an open shape, a file gives it, it holds only models that are placed, which keep their own matter, it is
  of one shape, and its pieces, or its splinters, are too large for it, or it is a plate with bolts that are too small
  to come off alone. Those that one size leaves so have one line, with how
  many they are. **Nothing is broken for it**, so a script that is right here may be refused by a build, when all its parts
  together have [too many pieces](pieces.md#what-is-not-broken): `ka export --all --plan` tells. A size that gives too many
  pieces, shapes that stay in one piece for another reason, as they go far into each other, or shapes that touch nowhere, are said by
  [`inspect --pieces`](#inspect). In a project that has no line for
  it, a script that asks for pieces has one warning, `module_not_said`, with the line to write. With `false`, nothing is
  said.
- A [fixing](fixings.md#how-far-a-part-may-be) whose point is more than 0.01 m from one of its parts has an error,
  `holds_nothing`, in a project that turns `destruction` on: how far it is, and from which. The code is 1, and a build
  is made all the same, without it. A script that says a fixing asks for the module as one that asks for pieces does.
  What holds [a rope](ropes.md#what-is-checked) asks for nothing, and is said whatever the module says.
  One whose part [a hand moved too far or took away](fixings.md#the-place-from-each-side) is a warning in its place,
  `fixing_left_out`: moved, it ends with the command that puts the piece back.
  Fixings that take [too long to look at](hostile-files.md#what-bounds-a-reading) have one warning for each model that says
  them, `not_read` at `fixings`, whose `object` is that model when it is placed. By itself it leaves the code at 0, and **a
  build that has them is refused**, or may be when it is all the models together that take too long. What is known of the
  other models is still said. The pieces that carry them are not looked for here: a build may be refused for the time that
  they take, and `ka export --all --plan` tells.
- Each [movement](movements.md) of the script as written is noted. One that cannot be, as one that changes the
  shape of a part on its way, is an error, `motion_refused`, that says the first part and the value. The code is 1.
  One that moves no part is a warning, `moves_nothing`, and so is one that takes many moments because a part turns
  around an axis [far from its own origin](movements.md#how-the-places-are-noted), `far_pivot`, with what mends it. In a
  project that [asks for a build](engine.md#what-an-engine-gets), one that moves something in a model that is placed is
  a warning too, `motion_left_out`: a build leaves that out.
- The runs with other settings take a minute at most for each script, and are 10,000 at most; those of a movement
  take a minute at most for each. What was left out is a warning, `not_tried`.
- Only the fine detail is made.

### A limit of the project

What the project says its models [may be](kassets-toml.md#limits) is judged for each of them. What goes over is an
error, `over_limit`, with the line that says the limit, what the model has and what it may have. The code is 1.

```text
error: stool.kasset
  kassets.toml:9: with feet = 6, 24,310 triangles, 8,000 at most for Seats
```

- For a script, each run above is judged too: a limit is said once, with the first setting that goes over it. Each
  piece [apart](kassets-toml.md#pieces-that-touch-nothing) is said, by its part and the part it is the nearest to, with
  the first setting where it is so. The length it is judged by is that of its part, when the script says one.
- One line says a limit that several pictures, or the names of several parts, go over: it names the largest
  picture, or the first part, and says how many they are.
- The density has a line for each part and material.
- Each group of pieces that [touches nothing](kassets-toml.md#pieces-that-touch-nothing) has a line, with the part of
  its largest piece, and where it is when another line would be the same. A model too large to be looked at for it has
  a warning, `not_read`, and no error.
- An export is a file like another: it is judged as well as its script.
- When the limits are not understood, it is said once on the error output and in `not_judged`, and no limit is
  judged. The code is then 3, unless a model has errors.

### The scripts of a folder

**The scripts of a folder are run when its project is [trusted](#trust)**, or with `--trust`, for that time and
whatever the project is. Otherwise none is run: they are listed under `not run`, with the command that trusts
the project, or why it cannot be, and the rest of the folder is judged as usual. They do not count as models and
do not change the code.

**The `.luau` files of a folder are its helpers.** They are not checked, and are named, on one line: the first five in
text, all of them with `--json`. They do not count as models and do not change the code.

```text
helpers: 2 are not checked, as a helper gives no model: common.luau, made.luau
```

**A helper that makes a model is said**, as a warning before them, and is not one of them: one whose text ends with
`return ka.model(…)`. Three are named, and how many more:

```text
warning: 4 files make a model, and a model is a .kasset file: rename them to .kasset: chair.luau, lamp.luau, shelf.luau and 1 more
```

**What names a model that is not there is said** as a warning, by the file that names it: a variant, a reference,
the record of an export, a line of [`[categories]`](kassets-toml.md#categories). When a `.kasset` of the same name is
there, it is said too: it was a model of before, which became a `.kasset`, and that file is to be written again.

```text
warning: kassets/variants/blue-1a2b.toml: the variant `Blue` names a model that is not there: stool.luau, and stool.kasset is: a model is a .kasset file
```

In text, a model that is right has no line. Those with errors come first, as they are found, then
those with warnings, then the count of the three. A folder of game assets holds many files that are
an animation without a mesh: they have one line together, with their number. They count as warnings,
and `--json` lists each.

What is said of a model goes kind by kind, the errors first. Each kind has five lines at the most, then how many more
there are, and a model 40 lines: with many kinds, each has fewer. `--json` has all of them, and cuts the error output in
the same way. When a model has errors and warnings, each line says which it is:

```text
error: yard.kasset
  error: kassets.toml:3: 47 parts, 40 at most
  warning: faces of the part "yard/crate_1" (material "red") and of the same part (material "blue") share a plane on 6.00 m², around (2, 0, 0): they flicker
  warning: faces of the part "yard/crate_2" (material "red") and of the same part (material "blue") share a plane on 6.00 m², around (4, 0, 0): they flicker
  warning: faces of the part "yard/crate_3" (material "red") and of the same part (material "blue") share a plane on 6.00 m², around (6, 0, 0): they flicker
  warning: faces of the part "yard/crate_4" (material "red") and of the same part (material "blue") share a plane on 6.00 m², around (8, 0, 0): they flicker
  warning: faces of the part "yard/crate_5" (material "red") and of the same part (material "blue") share a plane on 6.00 m², around (10, 0, 0): they flicker
  warning: … 40 more places have two faces in one plane: they flicker (all listed with --json)
  warning: yard/steps: it cannot be broken into pieces: one of its 2 shapes is open, and has no inside. Close it, as ka.skin does without "open", or give it its own part
```

The triangles of a model given alone are said before the count, as [`inspect`](#inspect) says them, right or not. In a
folder, `--json` has them for each. Those of a script are of the script as it is written.

## `search`

Lists the models of a folder, the current one or `--folder <path>`, that have every word, in any
order, in their name or in the folders they are in. No model is opened and nothing is written. The
folder is listed as `validate` lists it.

The models are the `.kasset` files, [the scripts](scripts.md#the-files). The files come after them, and `--json` gives
them apart. In a folder without a script, the files are the models. A `.luau` file that makes a model is not one: the
error output says it, as [`validate`](#the-scripts-of-a-folder) does.

Accents and case do not matter. `ß`, `œ`, `ø` and the other Latin letters that hold no accent are
typed as `ss`, `oe`, `o`, or as they are. What separates words in a name (a space, `_`, `-`, `.` and
the other ASCII punctuation) does not have to be typed. A word of the command is split at spaces and
`/`. Words mistyped are not found.

The best come first, among the models then among the files: the whole name (with its extension or without), then its start, then the start
of a word in it (after a separator, a capital or between letters and digits), then inside it, then
the folders. With several words, the worst found counts first. Ties go by path.

In text, the standard output holds one path a line, from the folder searched, and nothing else:
`ka inspect "$(ka search chair | head -1)"` works in the current folder. A name is written as it is
on disk; in a terminal its control characters are escaped. A name with a line break is left out of
the text, with a warning.

Finding nothing is not an error: it is said on the error output, and the code is 0. A search without
a letter or a digit is a wrong command.

A file that a script exported, and that is as it was written, is neither: its path is not on the standard output.
It is said on the error output with its script, and `--json` gives it apart. No script is run to know any of it.

A model that places others is found by them too, after the models found by their names, as the
window finds it: `ka search wheel` gives the scripts named after a wheel, then those that place one.
What a script places is not read again: it is what the window kept with the thumbnail of the script,
while that is still right. A script the window has not shown, or that changed since, is only found by
its name. What a model found places is said on the error output, `places wheel ×4, handle`, and
`--json` gives it in `places`, by model: the path of each from the folder (none for a model that
stays in its script), its name, and how many times it is placed. What a script [says it
is](assemblies.md#what-a-script-says-it-is) is kept in the same way, and is in `kinds`. So is `standalone`, the
models found that are of use alone though others place them: the error output says `of use alone` of each.

## `categories`

Lists the categories of the models of a folder, the current one or `--folder <path>`, with the number
of models in each, which are those of [`search`](#search): the scripts, or the files in a folder without a script.
How many files and exports lie beside the scripts is said under them, and `--json` gives which. The folder is listed as
`validate` lists it, and no model is opened nor run: an animation without a mesh counts too. How a category is named, and when two names are the same one, is in
[`kassets-toml.md`](kassets-toml.md).

The changes move no file. They are kept in `kassets.toml`, at the root of
[the project](kassets-toml.md#from-any-folder-of-the-project): the folder, or one above it.

| Command | |
|---|---|
| `move <model>... --to <category>` | Puts models in a category, a new one if there is none of that name. The models are given as files, as for `inspect`. One put back in the category of its folder follows it again |
| `rename <category> <new name>` | Renames a category: its folders are called so, and what is added to them follows. A name already taken merges the two, under the name of the one that was there |
| `reset <category>` | Takes back what was changed about it: what was put in it leaves, and the folders of that name have it again |
| `reset --all` | Takes back every change made to what the folder holds |

The files and the exports have a category all the same, which the changes give them as they do to models.

A change says how many models, files and exports it concerns, and the file written. Nothing is asked: all of it can be
taken back. When nothing had to change, it says so and the code is 0. A category that does not
exist, or a model that is not in the folder, is a wrong command.

## `size`

Corrects the size of the models whose files say a wrong unit: a table of one metre that measures one
centimetre. No model is written. What is kept, in `kassets.toml`, and which line wins, is in
[`kassets-toml.md`](kassets-toml.md#scale). Alone, it lists the corrections of the project.

| Command | |
|---|---|
| `set <model or folder>... --factor <n>` | They are so many times larger than their files say: `100`, `0.01`. For a folder, all that it holds |
| `set <model>... --height <length>` | The real length of a side gives the factor. `--width` and `--depth` too, one of the three. With several models, each has that length, and its own factor. A folder has none |
| `reset <model or folder>...` | Takes back their own correction. The one of a folder above then counts, and is said. What is not there any more can be given too |

A factor is always from what the file says, never from the size already corrected: the same command twice
changes nothing. A length has its unit: `77cm`, `1.2m` or `770mm`. The factor it gives has only the digits
it needs to be right to a hundred thousandth.

The project is the one that the models are in, [from their folder up](kassets-toml.md#from-any-folder-of-the-project),
or else the current folder. `--folder` says another one. Those of two projects are not changed in one
command.

A [script](scripts.md) says its own size, in metres, and no factor applies to it, even through its folder.
`set` on one is refused, with the kind `a_script` and code 2, and nothing is written. `set` on a folder
corrects its files and says which scripts are left. A line that names a script, written by an earlier
version or by hand, is kept until `reset` takes it back.

A model is read before it is written about, and its new size is said. A factor that makes no sense is a
wrong command: 0 or below, not a number, out of the limits, or one that leaves the model without a size. If
one of those given is wrong, nothing is written.

## `limits`

Lists what the models of the project [may be](kassets-toml.md#limits), or changes it. `ka validate`
[judges by it](#a-limit-of-the-project). The project is the one of the current folder, or of `--folder`,
[from it up](kassets-toml.md#from-any-folder-of-the-project).

| Command | |
|---|---|
| `set <limit> <value>` | `triangles 20000`, `unique_triangles 2000`, `parts`, `materials`, `textures`, `texture_size 2048`, `stretch 2` (times), `stretch_share 25` (percent), `memory_mb 64`: at most. `sign_texels 32`: at least. `density 400 1200`: from and to, in pixels by metre. `width`, `depth`, `height 40cm 1.4m`: from and to, each with its unit, `0m` too. `apart 2mm`: at most, with its unit. `names snake_case` |
| `unset <limit>...` | Takes them back. For a category, the limit of the project then counts, and is said |

With `--category <category>`, it is for the models of that category only. No model has to be in it, and none is
opened. When nothing had to change, it says so and the code is 0. A limit that does not exist, or a value that makes
no sense, is a wrong command, and nothing is written.

## `views`

Lists the [views](views.md) of the project, by name: the file of each, and its numbers. A view is where
someone looks at any model from, and `ka render --view` takes it.

Its direction is said by the name of the nearest side, up to 5° away, or in degrees. `--json` gives the number.

| Command | |
|---|---|
| `keep <name>` | Keeps one, with `--eye-height`, `--distance`, `--fov` and `--direction` as [`render`](#render) takes them. Those that are not given are the ones of `eye-level`. With `--light inside`, it is drawn in [that light](#the-light-of-the-inside). A name that is there already is refused: `--replace` gives that view these numbers, and its file stays |
| `rename <name or file> <new name>` | The file keeps its own name. A name that is there already is refused |
| `delete <name or file>` | Removes the file. What it said is told, so that it can be kept again |

A view is given [as to `render`](#a-view-of-the-project). The project is the one of the current folder, or of
`--folder`, [from it up](variants.md#the-root-of-the-project).

A name that `--view` always has, such as `front`, is a wrong command, and so is a number out of the limits.
A file that is not understood is a warning, with its line, and does not stop the rest. It is never written
over.

## `looks`

Lists the [looks](looks.md) of the project, by name: the file of each, and what it holds. A look is what a part
looks like, to be put on others.

| Command | |
|---|---|
| `rename <name or file> <new name>` | The file keeps its own name. A name that is there already, whatever the case and the accents, is refused |
| `delete <name or file>` | Removes the file. The parts that took the look keep what they have, and so do the textures |

A look is given by its name, or by its file, with or without `.toml`. When several have the name, the command is
wrong, and the message gives their files. The project is the one of the current folder, or of `--folder`,
[from it up](variants.md#the-root-of-the-project).

A file that is not understood is a warning, with its line, and does not stop the rest. It is never written
over.

## `variants`

Lists the [variants](variants.md) of the project, by model and then by name: the model, the name and the file
of each. `ka variant` is the same command.

| Command | |
|---|---|
| `rename <name or file> <new name>` | The file keeps its own name |
| `duplicate <name or file> [<new name>]` | Another file with the same changes. Without a name, it is the one of the variant with the next number that is free: `Blue 2` |
| `delete <name or file>` | Removes the file. The command line does not bring it back, Git may. When something was [tried](changes.md#where-a-trial-is-kept) on it and not kept, it is said, and stays for the day the file is back |
| `give <model> [<other model>]` | The variants of a model that is [not there any more](variants.md#a-model-that-is-not-there-any-more) go to another one, all together. Without the other one, they go to the model of the project that has the same content, when there is only one: several are named, and nothing is given. [What is tried](#a-model-with-another-name) goes too, without a variant as well |
| `give <model> --object <gone> <new>` | What was set on an object that the model [does not have any more](changes.md#a-part-that-is-gone) goes to one that it has, in every variant. `--material` does so for a material, and with both, for the material of that object alone |
| `keep <model> <name>` | What is [tried](#what-is-tried) on the model and not kept goes in a new variant of that name, as `Keep` does in the window |
| `keep <model> --variant <name or file>` | What is tried on that variant is written over it. With a name, it goes in a new variant, and the one it was tried on stays as it is, as `As new` does |
| `keep <model> <name> --set <name>=<value>…` | The settings that are given, and [zones](#a-zone), go in the variant over what is tried, as `render --set` comes over `--trial`: see [what is tried](#what-is-tried) |
| `reset <model>` | What is tried on the model is given up, and each thing is said, as `All as opened` does. With `--variant`, what is tried on that variant, as `All as kept` does |

`give` writes the trials of the model too, and all the files or none. The parts are named as
[`inspect`](#inspect) gives them, which also says those that are gone and what may be them. A script is run as it is
written: the new part is one that it then has, and one that other settings bring back is not gone. The command line
does not take it back, Git may.

A variant is given by its name, or by its file, with or without `.toml`. A name that no variant has is the one that is
the same without its case and accents: of one model, when only one is, and for `rename`, `duplicate` and `delete`, of
the whole project. When several have the name, of one model or not, the command is wrong, and the message gives their
files with their models. The project is the one of the
current folder, or of `--folder`, [from it up](variants.md#the-root-of-the-project). No model is read
but by `give`, and by `keep`, which runs a script to know its settings; a variant whose model is gone can be changed too.

A name that another variant of the same model has, whatever the case and the accents, is a wrong command. A file
that is not understood is a warning, and does not stop the rest. It is never written over.

### A model with another name

What is [tried](changes.md#where-a-trial-is-kept) on a model is kept by its path. Once the file is renamed or moved,
`give` takes the path that it had, where nothing is any more, and the one that it has:

```text
$ ka variants give seats/lamp.luau seats/lamp.kasset
seats/lamp.kasset: 1 trial
given: high = 4
waits: arm = 1: the setting "arm" is 1: true or false is asked for
given: material `red`: tint #8a5a3c
waits: object `lamp/shade`: tint #d8d2c4: it is not there with these settings
```

- **All of the trial goes, as it was**: the settings, what is set on the parts and the materials, and what is tried on
  [single pieces](assemblies.md#other-settings-tried-on-one). So do the trials of its variants, each line with the file
  of the variant first. Each thing is said as [`reset`](#what-is-tried) says it: a layer by its name, with all it has.
- **What the model does not take as it is now waits** in the trial, and is said with why: a setting that is gone, of
  another kind or out of its limits, a part that is not there, a piece that is not made by `:make` any more. It comes back
  with what it is for. A part that is not there with these settings may be there with others.
- **A trial that the new path has already is never written over**: the command is wrong, and nothing is written. End
  that one, in the window or with [`keep` or `reset`](#what-is-tried), then ask again: the message gives both commands,
  a line each, as they are typed from the current folder. For the trial of a variant that the new path does not have,
  which `--variant` would not find, it says to end it in the window instead. With variants to give, they go, and a
  warning says which trial stays, with the same commands.
- The new file is written before the old one goes. A machine that stops in between leaves both, and the same command,
  with the two paths, ends it.
- **What waits is told once all is given**: the model is read, or its script is run once for each trial, 20 at most. A
  warning says what could not be told, and nothing stays for it: a script that fails with a trial, the trials after the
  first 20, or a script that is not named, as only one that is named runs. [`inspect --trial`](#inspect) tells it then.
- A picture that is not found from the new place is a warning, with its path: a trial has the paths of
  [the folder that was opened](changes.md#where-a-trial-is-kept), which may have another name too.
- One model is given at a time. A window that has the new one open says that its trial was changed.
- **The new path alone, of a model that nothing is kept for, is a wrong command** that says, a line each, the variants
  and the trials of the models that are not there any more, five at most, then how many more. The one whose name is near
  the new one comes first, with the command that gives them:
  `worn-2k4p is for lamp.kasset, which is not there: ka variants give lamp.kasset lamps.kasset`. One line says how to
  give those of another one: `ka variants give <the old name> lamps.kasset`. Nothing is written.

### What is tried

What is tried on a model in the window, or by an agent that writes it, waits in [its trial](changes.md#where-a-trial-is-kept)
until it is kept or given up. These two commands end it without a window:

```text
$ ka variants reset seats/lamp.kasset --check
to give up: high = 5
to give up: material `red`: tint #8a5a3c
$ ka variants keep seats/lamp.kasset Tall
seats/lamp.kasset  Tall  tall-3k8d.toml
written: kassets/variants/tall-3k8d.toml
$ ka variants reset yard.kasset --json | jq -c '{error, action, variant, tried}'
{"error":null,"action":"given_up","variant":null,"tried":["yard/lamp_2: high = 4"]}
```

- **`--set` gives settings without a trial**, as [`render`](#render) takes them: `ka variants keep bench.kasset Narrow
  --set width=0.62 --set back=false`, and `--set zone.Seat='{ … }'` for [a zone](#a-zone), on any model. They come over
  what is tried, on the model or on the variant of `--variant`, and all of it is kept; without a trial, over the model
  as opened or over that variant. The variant is what `Keep` writes for the same settings in the window, to the byte:
  only what differs from the script, and the script's own value takes back the one that is tried. A setting that the script
  does not take, or a value out of its limits, is a wrong command in the words of `render`, and so is a setting of one
  piece, `--set yard/lamp_2:high=4`, which [`ka place --setting`](#place) keeps. What is given that changes nothing is a
  wrong command too. Refused, it writes nothing: neither the variant nor the trial.
- **The model is as it was opened again** once what is tried on it is kept, and the variant is as it was kept once
  what is tried on it is kept over it. A model made by a script and a file are the same here. A texture from outside the
  project is copied in it, as the window copies it, and its folder is said: `copied: kassets/textures/wood/`.
- **A name that another variant of the model has**, whatever the case and the accents, is a wrong command, as the
  window asks before it writes over it: `--replace` writes over that one, as `Replace` does, and says what it said, a
  line `it said: high = 1.8` for each thing. When something is tried on
  that one too, and not kept, `--replace` is a wrong command that gives the two commands that end it first, a line each:
  what is tried on it would stay, on what it said before.
- **What is tried on [single pieces](assemblies.md#other-settings-tried-on-one) is of no variant**: `keep` leaves it
  tried where it was, and says it, a line `still tried: yard/lamp_2: high = 4` for each thing. With nothing else that
  is tried, `keep` is a wrong command, and [`ka place --setting`](#place) keeps it beside its place.
  [Places given by hand](assemblies.md#places-given-by-hand) are in the text of the places and in no trial: neither
  command touches them. `reset` gives up the pieces too.
- **A variant that was changed by something else** since what is tried on it began is not written over, as in the
  window: `keep` with a name keeps it in a new one.
- **A setting that the script does not have any more** is kept all the same, and said: `not a setting of the script:
  arm = true`. The script is run once for it. A disk that refuses the variant is said with its folder.
- **`reset` says each thing it gives up**, as `give` says it, before it is gone, in words that let it be done again:
  place by place and setting by setting, and each layer by its name, with what was changed of it, as
  `material `red`: layer `dirt`: strength 0.5, mask edges, tint #8a5a3c`. On a variant, what the variant says too is
  not said, and only what it says and the trial took away is said `without …`. What words do not tell, as the order of
  zones, is said in a line of its own: something given up is never said as nothing. `--check` says it, and gives up
  nothing. Nothing tried is no error: it is said, and nothing is written.
- **A trial that is not understood is set aside** as soon as a command opens it, `--check` too, as the window does:
  the file is renamed beside the others, never removed. `--check` then says so as an error, code 3, rather than
  nothing tried; `keep`, and `reset` without it, say it in a warning.
- **The trial of a variant that is not there any more**, once Git took its file away for instance, is the one of the
  model when the model has none, [as it is kept](changes.md#where-a-trial-is-kept): a warning says it, with the two
  commands that end it, `keep` and `reset` of the model. When the model has its own, it waits, and a warning says what
  it holds. [`inspect --trial`](#inspect) says it in the same way.
- `keep` with nothing tried is a wrong command, code 2. So is a model that is not there any more: `give` gives what
  is tried on it to another one.
- **A window that holds the trial of the same model** is told at its next write that another one changed it, as
  [with two windows](window.md#what-is-tried-is-not-lost): it writes nothing of it until `Keep this one` or `Take the
  other` is chosen. What a window wrote before the command is what the command ends.

## `references`

Lists the [references](references.md) of a model, or of the project without one, by model and then by name: the
model, the name and the file of each, and how its picture is placed. A reference is a picture kept with where the
model was looked at from, and [`ka render --reference`](#a-reference-of-the-model) takes it.

| Command | |
|---|---|
| `add <model> <picture>` | Copies the picture, a PNG, a JPEG or a WebP, in the project, and keeps it with a camera. The original is never written |
| `rename <name or file> <new name>` | The two files keep their own names |
| `delete <name or file>` | Removes the file and the copy of its picture. The command line does not bring them back, Git may |

| Option of `add` | |
|---|---|
| `--name <name>` | Without it, the name of the picture. One that another reference of the model has, whatever the case and the accents, is a wrong command |
| `--view`, `--camera`, `--eye-height`, `--distance`, `--fov`, `--direction` | Where the model is looked at from, as [`render`](#render) takes them, three quarters without any. A view is kept as the exact camera it is for that model, in a square picture. With `--camera`, the model is not read, and a script is not run |
| `--over` | The picture goes over the view, and not beside it |
| `--opacity <0 to 1>` | With `--over`. 0.5 without it |
| `--move <right>,<down>` | With `--over`: how far its middle is from the one of the view, in shares of the height of the view. `0,0` without it |
| `--scale <n>` | With `--over`: 1, as high as the view, without it |

A reference is given by its name, or by its file, with or without `.toml`. When several have the name, of one
model or not, the command is wrong, and the message gives their files. The project is the one of the model, or
else of the current folder, or of `--folder`, [from it up](variants.md#the-root-of-the-project).

One whose model or picture is not there is said, and kept. A file that is not understood is a warning, with its
line, and does not stop the rest. It is never written over.

## `place`

Moves, turns, adds, repeats or takes away one piece of an assembly, or several together, by their paths, or keeps other
settings of one, and writes it in the text of its [places given by hand](assemblies.md#places-given-by-hand). What stands on
a piece goes with it. One command is one gesture, written at once.

```text
$ ka place yard.kasset yard/crate_7 --at -1.9,0,1.2 --turn 15
yard.placed.toml: yard/crate_7 moved 400 mm, turned 15 degrees
$ ka place yard.kasset --model crate.kasset --on yard/crate_2
yard.placed.toml: yard/crate_k7m2 put down at -0.3, 0.8, 0, on yard/crate_2, at a height of 0.8 m
$ ka place yard.kasset yard/crate_9 --away
yard.placed.toml: yard/crate_9 taken away
$ ka place yard.kasset yard/crate_7 --as-script
yard.placed.toml: yard/crate_7 is where yard.kasset puts it
$ ka place yard.kasset yard/crate_2 --by 0,0,1
yard.placed.toml: yard/crate_2 moved 1000 mm
yard.placed.toml: yard/crate_k7m2 goes with it, to -0.3, 0.8, 1
$ ka place yard.kasset yard/crate_2 --by 0,0,-1 --alone
yard.placed.toml: yard/crate_2 moved 1000 mm
$ ka place yard.kasset yard/lamp_1 --by 2.5,0,0 --repeat 2
yard.placed.toml: yard/lamp_1 repeated 2 times
yard.placed.toml: yard/lamp_p4x9 put down at 2.5, 0, 3
yard.placed.toml: yard/lamp_c2w6 put down at 5, 0, 3
$ ka place yard.kasset yard/crate_7 --meant yard/shed
yard.placed.toml: yard/crate_7 may meet "yard/shed"
$ ka place yard.kasset yard/crate_3 yard/crate_2 --by 0,0,1
yard.placed.toml: yard/crate_3 moved 1000 mm
yard.placed.toml: yard/crate_2 moved 1000 mm
yard.placed.toml: yard/crate_k7m2 goes with them, to -0.3, 0.8, 1
$ ka place yard.kasset yard/lamp_2 --setting high=4 --variant worn-2k4p
yard.placed.toml: yard/lamp_2 made with high = 4, variant worn-2k4p
```

| Option | |
|---|---|
| `--at <x,y,z>` | Where its pivot goes, in metres, in what holds it, as `ka inspect` says it. Written to the millimetre |
| `--by <x,y,z>` | How far it goes from where it is now, in the same way |
| `--turn <degrees>` | Around the vertical, over the turn that the script gives it, and not over the last one: the same command twice changes nothing. Written to a tenth, the shorter way around: 400 is 40 |
| `--alone` | With `--at`, `--by` or `--turn`: what stands on it stays where it is, and is named when nothing holds it up any more |
| `--repeat <how many>` | With `--by`: the piece stays, and as many more are put down, each farther than the one before by that way, from pivot to pivot, where `Repeat` of [the window](window.md#placing-the-pieces-by-hand) asks for the gap that is left between them. When two that follow each other overlap, by the boxes around them, it is said. Each has the model, the settings, the variant and the turn of the piece, to a tenth of a degree, and [a key that nothing had](assemblies.md#places-given-by-hand), which is said. It has neither its label nor its identity. Nothing ties them afterwards. What stands on the piece is not repeated |
| `--away` | It is not there any more, alone: what stood on it stays, and is named when nothing holds it up any more. What was kept of its settings goes, and it is said. One that a hand put down leaves the text |
| `--as-script` | Its table leaves the text, and it is where the script puts it, with the settings and the variant of the script, alone: `made as the script says` when some were kept. What stood on it stays, and is named as with `--away`. Once no piece is left, the text and the line of the script stay, and it is said |
| `--model <model>` | One more piece: a script or a file of the project, from the current folder. It gets [a key that nothing had](assemblies.md#places-given-by-hand), which is said |
| `--on <piece>` | With `--model`: it lies on that piece, the middle of one over the middle of the other. What is first under a line that falls there holds it up: a lid, or the seat of a chair. It may be a part that the script draws. What lies there already is not looked at. How high in the model it lies is said: that may be a shelf, or the top of what is over it |
| `--setting <name>=<value>` | A setting of its model, [kept beside its place](assemblies.md#its-settings-and-its-variant), over what the script gives it. The value is read as `--set` reads it. Again for more: those that were kept stay. Alone, it is no move: the piece stays where it is, its `at` written again when the setting moves its root, and so does what stands on it. Without a value, `--setting high=`, the table does not keep that setting any more, whether its model has it or not, and the script gives it again: `high is as the script says`. A table that has nothing left goes, as with `--as-script`. No word of a choice is empty, so this is no value of one. Neither with `--away`, `--as-script`, `--model` nor `--repeat` |
| `--variant <name, file or none>` | The variant of its model, by its name or by its file, as `--set-variant` finds it, in place of the one that the script gives it. `none` is without any. The same way |
| `--meant <path>` | It is right that the piece meets this, and `ka validate` does not say it again: [what a piece meets](assemblies.md#what-a-piece-put-by-hand-meets), by the path that the warning says, `yard/shed`, or `air` for one that touches nothing, or the name of a movement that it does not follow any more. Again for more. With `--at`, `--by` or `--turn` too, where it goes. Neither with `--away`, `--as-script`, `--model` nor `--repeat` |
| `--not-meant <path>` | Takes it back: it is warned again. A path that is not there is said, and nothing is taken back. Alone, it never writes in the script. The same way |
| `--try` | Writes nothing, and says what would be done, or why it would be refused: the assembly is run in the same way. The name of a new piece is drawn each time: it has another one when it is written |

**Several pieces go together**, as [under a hand](window.md#placing-the-pieces-by-hand), with what stands on any of them,
once: a plank on two crates goes when both go. A piece that is named twice, or that stands on another one that is named,
moves once, and a part of one that is named goes with it.

- **The last one named leads.** `--at` puts it there, and the others keep their distances to it. `--by` moves each one as
  far.
- **`--turn` is the turn of the one that leads, as for one piece**: over the turn that its script gives it, so the same
  command twice changes nothing. The others turn by as much as it does, and all of them go around the mean of their
  pivots, whatever stands on them: turned back, they are where they were, to the millimetre. With `--at` or `--by` too, they
  are turned first.
- `--alone`, `--away` and `--as-script` are for all of them. What stood on any of them stays, and is named when
  nothing holds it up any more.
- **One that cannot be moved stops them all**: each one is said, on a line of its own, and nothing is written. So is one
  that was taken away, for `--at`, `--by` and `--turn`: alone, a gesture brings it back, or `--as-script`.
- `--setting`, `--variant`, `--meant`, `--not-meant` and `--repeat` are for one piece: with several, they are refused, code 2.
- **A part of a piece that is named counts as that piece**, which leads when it is named last. One that is not there is refused
  with the others.
- With `--json`, the document has `parts` in place of `part`, `at`, `turn`, `given`, `model`, `carried`, `repeated`, `meant`,
  `not_known` and `not_paths`: a line for each piece that the gesture places, those that are named in their order, then what stands on
  them. Each has `part`, `at`, `turn`, `given` and `model` as above, and `carried_by`: the paths of what holds it up and went
  too, empty for one that is named. `action`, `gesture`, `file`, `script_line`, `pieces`, `others`, `over_nothing`,
  `is_load_unknown`, `undone` and `fixings_not_read` are as for one. When only one piece is left,
  once its parts and what is named twice count as one, it is the document of one piece.

- **What stands on a piece goes with it**: two crates on a third. It is what touches it from above, within 5 mm, then
  what stands on that, and each gets its own table. What is sunk stands too, a plant in its pot or a post in its deck:
  the point under its middle, at the height of its foot, is inside the piece. Nothing is inside a shape that is open.
  What also stands on something else stays, as a plank on two crates. What is under a tile or a mat of 5 mm at the most
  is no such thing: what lies on a mat goes with the mat. No link is written: it is looked for at each command. When
  there is too much to look at, nothing goes with the piece, and it is said.
- **A piece that goes back where its script puts it, and as turned, has no table any more**, as under a hand, unless [it says
  something else](assemblies.md#places-given-by-hand). The movements that it was right not to go along go too: it goes along them again.
- **Only the tables of the pieces that the gesture places change.** The comments, the order and the way the other numbers
  are written stay. A new table goes before the first one whose key comes after its own.
- **A script that asks for no places gets the line**, `placed = "./yard.placed.toml"`, after its `version`, when it writes
  one table in one `ka.model({ … })`. Otherwise nothing is written, and what to write is said: `not_asked`, code 1. A file
  of that name that is there already keeps what it says: how many other places are put on with it is said. When it is a
  link, what it leads to is written.
- **The script is run before anything is written**, with the new texts in memory, once for all the pieces of the gesture.
  When it does not run with them, or one of the pieces is not where it was asked, nothing is written: `not_placed`,
  code 1. So is nothing written over a file that changed since the script read it: `unwritable`, code 3. When the second of
  two files cannot be written and the first cannot be put back, it is named.
- **What it does not know, it refuses**, code 2: a path that no piece has, with the one that is near, a part that the script
  draws and a piece that is in another model, in [the words of `ka inspect`](assemblies.md#places-given-by-hand). So it
  does for a repeat of what a text cannot say: a piece that its script lays down, mirrors or makes of another size, and one
  whose model stays in the script. So it does for a setting that its model does not have, a value that it does not take, a
  variant that is not there, and the settings of a piece that is taken away. A text that would be over 1 MiB is refused too, with its size.
- **A piece that gets a place does not follow [a movement](movements.md) that moved it**: `ka validate` says it, as it
  runs the script at each moment to know which pieces a movement moves. The gesture does not, nor of its copies: the
  setting that a movement names does not tell, and a run of the script at each moment is what the gesture does not
  wait for.
- **What is meant is what the piece meets**, where it is once the gesture is done, as `ka validate` looks for it: at
  rest and on the way of each movement, with what its script does already, which `ka validate` does not say. A path that it
  does not meet is refused, code 2, with what it does meet, or that it meets nothing: `crate_7 neither goes through nor is in the way of "yard/fence": --meant takes "yard/shed" for it`.
  So is a movement that it goes along: `rider goes along the movement "roll": --meant takes nothing for it`.
  Nothing of the gesture is written then. When some of what moves could not be looked at, a path of it that is not known
  to be met is written all the same, and it is said. A piece of the script that has no table gets one that moves nothing,
  `turn = 0`, beside its `meant`. From then on `ka validate` judges that piece, also once the word is taken back:
  `--as-script` takes its table away. What `meant` had that is no path is taken out of it, and is said.
- **A [fixing](fixings.md) that held, and that the gesture undoes, is said**, in the words of `ka validate`, and nothing is
  refused. What moves is now too far: `the fixing "strap" is left out, as a hand moved "crate_7": it is 1 m from the part "crate_7", 0.01 m at most. Move it in the script, or put it back: ka place yard.kasset yard/crate_7 --as-script`. So may be what another setting makes smaller, as an error of the script: `the fixing "strap" is 0.2 m from the part "crate_7": 0.01 m at most`. With `--away`, it
  has lost a part: `the fixing "strap" is left out: a hand took "crate_7" away`. An anchor whose part went holds nothing
  any more, and is not said. It goes by the module, as there: without `destruction`, only what holds a rope is said. When they [take too long to look
  at](hostile-files.md#what-bounds-a-reading), that is said in their place: nobody knows then what is undone.
- The model is run with its settings as written. A piece that only another setting brings cannot be moved from here.

## `render`

Makes a PNG of a model, without a window. `ka render chair.fbx` alone writes `chair.png` in the
current folder: the whole model at three quarters, 1024 x 1024, on the grey of the studio.

| Option | |
|---|---|
| `--output <file>` | Where to write. The name ends with `.png`: only PNG is written. `-` is the standard output, not with `--json`. Without it, the name of the model with `.png`, in the current folder |
| `--force` | Replace a file that exists. Without it, it is refused |
| `--folder <path>` | As for `inspect` |
| `--size WxH` | In pixels, such as `1920x1080`. Each side from 1 to 8192 |
| `--view <name or file>` | `three-quarters` (default), `front`, `back`, `left`, `right`, `top`: the whole model from that side. `eye-level`: from the eyes of someone. Or [a view of the project](#a-view-of-the-project) |
| `--eye-height <m>`, `--distance <m>`, `--fov <degrees>` | With `--view eye-level`: the eyes above the ground (1.6), the model that far on the ground (3), the field of view from bottom to top (60) |
| `--direction <side or degrees>` | With `--view eye-level`: the side the eyes are on, `three-quarters` (default), `front`, `right`, `back`, `left`, or degrees around the model: 0 in front, 90 on the side of its +X |
| `--camera <json or file>` | The exact camera, instead of `--view`: the `camera` object that `--json` gives, or a file that holds it |
| `--reference <name or file>` | From the camera of [a reference of the model](#a-reference-of-the-model), instead of `--view` |
| `--with-reference` | With its picture, beside the model or over it |
| `--set <name>=<value>` | With a script, the value of a setting: [see below](#the-settings-of-a-script). With any model, [a zone](#a-zone) |
| `--set-variant <part>=<name or file>` | With a script that places others, another variant of one of them: [see below](#a-setting-of-one-occurrence) |
| `--detail fine\|light` | With a script, how round is what is round. `fine` without it |
| `--variant <name or file>` | With a [variant](variants.md) of the model: [see below](#a-variant) |
| `--trial` | With the changes tried on the model in the window, or on the variant with `--variant`, as they are [kept](changes.md#where-a-trial-is-kept). The textures, the tint, the roughness, the metal, the layers and what is hidden are drawn. A texture that cannot be read is a finding: what it is put on is drawn as the model says, and a layer that has it is not drawn. None of them is ever written over. The camera does not move for what is hidden. What is not understood in them is a warning, and so is a model without any |
| `--motion <name>` | With a script, the model at a moment of one of its movements: [see below](#a-moment-of-a-movement) |
| `--broken <0 to 1>` | With a script, its parts in the pieces that they break into, so far from each other: [see below](#a-model-in-its-pieces) |
| `--piece-colours` | With `--broken`: a colour for each piece, and grey for what is not broken |
| `--beside <model or script>` | With another model at its right: [see below](#two-models) |
| `--curtain <model or script>` | With another model at the same place, cut by a line |
| `--at <0 to 1>` | With `--curtain`: where the line is, from the left. `0.5` without it. With `--motion`, the time in seconds |
| `--other-variant <name or file>`, `--other-set <name>=<value>`, `--other-set-variant <part>=<name or file>` | The variant and the settings of the other model, and the variant of one that it places |
| `--background studio\|transparent` | `transparent` keeps only the model and its shadow |
| `--textures smooth\|sharp` | `sharp` keeps the pixels of a texture seen from close. Without it, what [the project says](kassets-toml.md#render), or else `smooth` |
| `--grid` | Lines on the ground every 10 cm |
| `--light <yaw>,<pitch>\|inside` | Where the main light comes from, in degrees (`-42,50`). `inside`: from every side, for what is under a roof: [see below](#the-light-of-the-inside). Without it, what [the view of the project](#a-view-of-the-project) says |
| `--driver card\|software` | What draws. Without it, a graphics card, or else the processor (Mesa's lavapipe): it is slow, and a warning says it |

The file is written beside, then renamed: it is whole or not there. A file the model is made of is
never written over, even with `--force`.

The largest picture is 8192 x 8192. A graphics device may refuse less, or have no memory left for
it: both are said.

The `camera` of `--json`, given back to `--camera` with
the same other options, gives the same bytes on the same adapter.

### The same picture as the window

For what a picture shows to be what is seen in the window, three things have to be the same:

- **The project**: the model is given with `--folder`, the folder that the window has opened. The size
  that is corrected and the way textures look come from there.
- **The camera**: the same named view, or the numbers of the eye level, and a picture of the same shape.
- **The filter**: `textures` in `--json` says which one was used and where it comes from. The window says
  its own in its bar, `Smooth` or `Sharp`. When it is only tried there, `--textures` gives it.

What is tried on the model is only there with `--trial`, what is tried on [one of its
pieces](assemblies.md#other-settings-tried-on-one) too. A piece that is not there any more is a warning.

The window writes the line itself: [`Copy the command`](window.md#the-command-of-the-picture), in the menu at the end
of its bar, gives the one that draws what it shows, with its camera, its light and the size of its picture, to be run
in the folder it has opened.

### The light of the inside

The light of the studio comes from outside of the model, and a roof stops it: a closed room is nearly black.
`--light inside` lights it without taking anything away:

```text
ka render room.glb --view eye-level --light inside
```

It comes from every side and nothing stops it: there is no shadow, neither in the room nor on the ground, not even
where things touch. It is stronger from above, not the same on two walls that meet, and a little weaker low down,
which tells the walls, the floor and what is on it apart. It has no direction and no number to set. It is only a
way to look: nothing of it is exported.

In the window, it is [`Inside`](window.md#the-light-of-the-inside), and gives the same picture.

### A view of the project

`--view` also takes a [view](views.md) that the project keeps. The project is found from the opened folder up,
and the picture is the one that `--view eye-level` gives with its numbers. In this order:

- **The names of the table above always win**, whatever their case, their accents and what separates their
  words.
- **What ends with `.toml` and is a file of one** is that file.
- Otherwise it is compared with the names, as they are written, and with the files without their `.toml`.

When it is two views, the command is wrong, and the message gives their files. When it is none, the message
says the names that are always there and some of those of the project.

`--eye-height`, `--distance`, `--fov` and `--direction` do not go with a view of the project: a picture that
says it is from a view is from that view. It has the light of that view too, unless `--light` says another.

### A reference of the model

`--reference` takes the camera of a [reference](references.md) of this model, by its name or by its file, with or
without `.toml`. The picture is the one that `--camera` gives with its numbers, for the
size that the model [has now](references.md#on-a-model-whose-size-is-corrected).

`--with-reference` puts the picture that is kept with the render, as the window does:

- **beside** it, at its right and as high. The render has the size of `--size`, and the PNG is wider;
- **over** it, at the opacity, the place and the scale of the reference. The PNG has the size of `--size`.

A picture that is damaged, or not there, is an error that names it, before anything is drawn: the code is 3. It is
never written over, even with `--force`.

`--view`, `--camera` and the numbers of the eye level do not go with a reference.

### The settings of a script

`--set` gives one of the settings that `ka inspect` lists, and is given once for each:

```text
ka render chair.kasset --set base=legs --set width=0.62
```

- A number is written with a point, in metres or in degrees: `0.62`. A switch is `true` or `false`, and
  a choice is its word, also one that looks like a number.
- A name or a value that the script does not take is a wrong command, and so is a setting that is given twice.
  The message says the limits.
- It comes over what `--variant` or `--trial` says of the same setting. What these say and that the script does not
  take is a warning: [the nearest it takes](scripts.md#the-settings-in-a-file) is drawn.

The textures of the materials of a script are never written over, whether a shape wears them or not.

### A setting of one occurrence

`--set <part>:<name>=<value>` gives a setting to one model that a script places, and to no other: [what it is, and what
does not follow](assemblies.md#other-settings-tried-on-one). `<part>` is the `path` that `ka inspect` says:

```text
ka render yard.kasset --set yard/lamp_2:high=4
ka inspect yard.kasset --set yard/lamp_2:high=4 --set yard/lamp_2:arm=false
```

- The value is read as that of any setting, by the script of that model. A name that it does not have is a wrong command,
  which says those that it has.
- A part that is not there is a wrong command, which proposes the nearest. So is one that `:make` did not give, and the
  model itself, whose settings are given without a part.
- A part whose path has a `=` cannot be named so: what is given is cut at its first `=`.
- `--set-variant <part>=<name or file>` sees the same model with another of its variants, by [its name or its
  file](#a-variant): `ka render yard.kasset --set-variant yard/lamp_2=worn-2k4p`. With nothing after the `=`, it has none,
  whatever the script gave it. A setting that is given with `--set` goes over what the variant says. One that the model
  does not have is a wrong command, which proposes the nearest.
- `--other-set` and `--other-set-variant` take them for the other model of a picture.
- An error of the script of that model says its line, after the part.
- `ka export` takes neither, and says the line to write in the script. Nor do `ka export --engine` and `ka validate`,
  which take no setting.

### A zone

`--set zone.<name>='{ … }'` puts a [zone](zones.md#a-zone-that-is-kept) on the model, to see it without a window nor a file. The
value is what [a change](changes.md#a-zone) says of a zone, on one line, with `object` in place of `on`:

```text
ka inspect chair.glb --json
ka render chair.glb --set zone.Seat='{ object = "chair", steps = [{ region = [0, 0.45, 0.1] }], tint = "#3f6a8c" }'
```

- `ka inspect --json` gives the `box` of each part, in the coordinates that the places are in.
- Once it is right, [`ka variants keep <model> <name> --set zone.Seat='{ … }'`](#what-is-tried) keeps it in a
  [variant](variants.md), under `on = { object = "chair", zone = "Seat" }`.
- It comes over those of `--variant` or `--trial`, in place of one of the same name.
- A key that is not known, or a value that is wrong, is a wrong command.
- `ka export` does not take it: a zone is exported with the variant that holds it.
- A step that finds nothing is a finding, and a zone too, as a part that is gone.

### A moment of a movement

`--motion` draws the model of a script at a moment of one of [its movements](movements.md), and `--at` says the time, in
seconds from its start, `0` without it:

```text
ka render door.kasset --motion open --at 0.7
```

- The movement is noted from the model as it is asked, with `--set`, `--variant` and `--detail`, and the parts are put
  where the noted places say: the picture is that of the script run at that value, within what the noting allows, with
  the same light and the same camera.
- A name that the script does not declare is a wrong command, which proposes the nearest. So is a time out of the
  movement, which says how long it is, and a file or a script without movement. A movement that is refused is an
  error, `motion_refused`, with its sentence, and the code is 1.
- `--json` says it: `motion` has its `name`, the time `at` and how long it is, `seconds`. It is null at rest.
- Not with `--curtain`, whose `--at` is the line.

### A model in its pieces

`--broken` draws what [the matters](scripts.md#what-a-part-is-made-of) of a script [break](broken.md), in a project that
turns [`destruction`](kassets-toml.md#modules) on:

```text
ka render yard.kasset --broken 0.3
ka render yard.kasset --broken 0 --piece-colours
```

- **`0` is the whole model, with its cracks.** At `1`, the middle of each piece is twice as far from the middle of the
  ground under the model. What is not broken goes away too, and stays whole. It is no blow and no fall: what a wall
  resists is known by the game alone.
- The pieces are those of [the build](pieces.md), with the same material inside, and `ka inspect --pieces` counts them. To
  break them may take seconds. Without `--broken`, nothing is broken.
- **The camera** of a side frames the pieces where they are drawn: at `0`, as the whole model, and wider the further they
  are. For several pictures to be laid over one another, give each the same `--camera`, as for any other: the `camera` that
  `--json` gives at the largest value holds the others. `--view eye-level`, a view of the project, `--camera` and
  `--reference` stay where they are without it.
- `--piece-colours` gives a colour to each piece, another one than those it touches as far as eight colours allow. What is
  whole is grey, without its layers nor its zones: a warning says of which parts.
- `--set`, `--variant` and `--trial` are as without it. What they hide is not there, and a part of which they hide some faces,
  or that they put a texture on, is not broken. They change nothing of the faces inside when the matter says their material.
- The parts of each model have [one limit](pieces.md#what-is-not-broken) together, as in a build: those of a model that it
  places are of that model. Past it, it is the error `too_large`, with the part, and nothing is drawn.
- **What is shown has another limit, 10,000,000 triangles**, that of what a script may show. The part whose pieces go
  past it is drawn whole, and so are those after it, and nothing more is broken: each has the warning `cannot_break`,
  which says how many pieces are drawn.
- **Pieces that are seen through are drawn the farthest first**, from where they went, with their faces inside: of two pieces
  of glass one behind the other, the near one dims the light of the far one, as another part would. It costs a few draws for
  each piece of glass shown, whatever the size of the model.
- A part that cannot be broken is drawn whole, and a warning says why, `cannot_break`. When none can be, it is an error of
  that name, and the code is 1. The error output has one line for each reason, with how many parts have it, the first
  three, and how far their numbers go. `--json` has each part:

  ```text
  warning: yard.kasset: 5 parts cannot be broken into pieces, and are drawn as they are: "yard/steps_1", "yard/steps_2", "yard/steps_3" and 2 more. For each: one of its 2 to 3 shapes is open, and has no inside. Close it, as ka.skin does without "open", or give it its own part
  ```

- **The layers and the zones of a part are not drawn on its pieces.** One warning says of which parts: `all 12 parts`, or
  the first three and how many more.
- A file, a script that asks for no piece and a project that says `destruction = false` are a wrong command. Without a line for
  it, it is the error `module_not_said`, with the line to write, and the code is 1.
- Not with `--motion`. With `--beside` or `--curtain`, the first model alone is in its pieces: the same one may be whole
  beside it.
- `--json` says it: `broken` has `apart`, the number of `pieces` and whether they have `colours`. It is null without it.

### A variant

`--variant` draws the model as the window shows the variant: the same textures, tints and layers. It takes
a name or a file, and only a variant of this model:

- **What ends with `.toml` and is a file of one** is that file, and nothing else.
- Otherwise it is compared with the names, and with the files without their `.toml`. A name is taken as
  it is written: spaces around it do not count, and `é` is the same however it is stored.

When it is two variants, two of one name or a name that is the file of another, the command is wrong:
the message gives `--variant <file>.toml` for each, to be copied. When it is none, the message says some
of those that the model has.

A part that a variant says and that the model does not have any more is a finding of the drawing,
`part_gone`, with the part that may be it when one is likely. The picture is made all the same.

With `--trial`, what is drawn is the trial of this variant, and never the one of the model. Without one,
the variant is drawn and a warning says it. So does one when the variant was changed by something else
since the trial began.

### Two models

`--beside` and `--curtain` draw two models in one picture, as [the window compares
them](window.md#comparing-two-models). To see what a change of a setting does, a script is drawn beside itself:

```text
ka render chair.kasset --set width=0.62 --beside chair.kasset
ka render chair.kasset --set width=0.62 --beside chair.kasset --other-set width=0.45
```

The first one is at the left, with `width` at 0.62. At the right is the chair as its script is written, then with
`width` at 0.45.

- **One camera, one light, real sizes.** The two have their middle at the same place of one ground. A side is framed
  for both, so that the larger one is whole. `--view eye-level` and a view of the project look at the first one.
  `--camera` and `--reference` stay where they are.
- **`--beside`** gives half of the picture to each. The PNG has the size of `--size`.
- **`--curtain`** gives all of it to both, one over the other: the first one is seen at the left of the line, the
  other at its right. `--at 0` shows only the other, and `--at 1` only the first.
- **The other model has nothing of the first one**: neither `--set`, nor `--variant`, nor `--trial`. `--other-set`,
  `--other-set-variant` and `--other-variant` take what [`--set`](#the-settings-of-a-script),
  [`--set-variant`](#a-setting-of-one-occurrence) and [`--variant`](#a-variant) take. Only
  `--detail` is for both, when both are scripts, and so is `--folder`.
- Its files are never written over either.

`--with-reference` does not go with another model.

## `export`

Runs a script and writes its model in a GLB, the pictures inside, or in an FBX, the pictures beside, with [a record of what it was made
from](scripts.md#an-export-and-what-it-was-made-from) in `kassets/exports/`.

```text
$ ka export furniture/chair.kasset --variant "Meeting room"
furniture/chair-meeting-room.glb: written, kassets/exports/chair-meeting-room-9d1c.toml says it
```

| Option | |
|---|---|
| `--to <file.glb\|file.fbx>` | The file to write, in a folder that is there. Its end says the format. Without it, [in the folder of the models](kassets-toml.md#export) when `kassets.toml` names one, or else beside the script: its name, the one of the variant, and `light` |
| `--set`, `--detail`, `--variant` | As for [`render`](#the-settings-of-a-script), but for a zone, which goes in a variant, and for [a setting of one occurrence](#a-setting-of-one-occurrence), which goes in the script |

- A file is replaced only when it is the export of the same script and of the same variant, as it was written.
  Any other is left, and the command is wrong: there is no option to force it. With other settings than the
  export that is there, the file is to be named with `--to`.
- An export whose file was moved in the project is written where it is now, unless `--to` says another place.
- When [`kassets.toml` names a folder for the models](kassets-toml.md#export), each script has its own there:
  `parts/tyre/Tyre.kasset` goes to `<models>/parts/Tyre/Tyre.fbx`. An export of before, beside the script, stays where
  it is, and a warning says it once: when the model goes in the folder of the models the first time, and when the
  file of before is there.
- A script that was moved or renamed gives a new model, and the one of before stays: `--all` says that its script is
  not there any more. One moved so that its model would be the same file, as `parts/tyre/Tyre.kasset` to
  `parts/Tyre/Tyre.kasset`, is refused: the file is the export of the script of before, as its record says. To export
  it there, take that record and the file away first.
- A part that the file of before had, and that this one has not, is a warning: what an engine gave it by its name
  has nothing left to hold to.
- Out of the project, there is no record, and a warning says it. A file that Kassets did not write is left there too.
- The first export of a repository makes `kassets/exports/` at its root, wherever the script is. `--folder` puts it
  in another folder, which is then a project of its own.
- `--to chair.fbx` writes the pictures too, in `chair_textures/` beside it: the two go together. In the folder of the
  models, they are in `textures/`, beside the file, and the models there share it. A picture there that somebody
  changed is left, and nothing is written. Those of an export of before stay.
- A script that asks for [one picture](one-picture.md) is written in it, in a GLB or an FBX: the script as written and
  each of `picture.settings` are run first, laid and painted together, and the model of the settings asked for has one
  material and three sets of coordinates. The picture of its distances is a plain PNG beside it, where the pictures
  of an FBX go, named by its content and ending in `_distances`: every setting of the picture writes the same one. The
  files that any of those runs read are in the record: a picture that only another setting wears makes it out of
  date. A material seen through or cut out keeps a material of its own, `chair - seen through` or `chair - cut out
  0.5`, which reads the same pictures. An FBX has the same pictures beside it: that of the occlusion, roughness and
  metal is put whole on the three, which it cannot say, and it is said.
- Another end than `.glb` or `.fbx` is a wrong command. So is a model that is already a file.
- What the model holds and the file does not, as the layers or the [labels](assemblies.md#the-label), is a warning. A
  part that the variant says and that the model does not have any more is one too.
- A [zone](zones.md#how-it-is-written-in-a-file) is an object of its name inside the one it is on, with its own material. Its soft edge
  is lost, and it is said.
- [The movements](movements.md#the-clips-of-an-export) of a script that says `clips = "file"` are the animations of a GLB
  or of an FBX, each under its name: they are noted first, and one that is refused writes nothing. Without the word, the
  file is the same as without movements, and a line of the text says it.

**`--all` writes again the exports of the project that are out of date**, each with its variant, its settings and
its detail. The project is the one that `--folder`, or the current folder, is in.

- The scripts are run when the project is [trusted](#trust), or with `--trust` for that time. Otherwise nothing is
  run and nothing is written: it is said, and the code is 1.
- One that cannot be made does not stop the others, and keeps its file.
- The record of one that was moved follows it. One that is nowhere is said, and not made again: `ka export` on its
  script does it, or its record is to be removed.
- The window lists them, and makes them again, in [`Exports`](window.md#the-exports-of-the-project): what it counts is
  what `--check` counts, and what it writes is what `--all` writes, but for those to look at and the record of a moved
  one that is up to date.

**`--check` only says them**: no script is run, trusted or not, and nothing is written.

```text
$ ka export --all --check
out of date: furniture/chair.glb

3 exports: 2 up to date, 1 out of date
```

The code is 1 when one is out of date, for a CI to use it. It is 3, whatever the others are, when one is to be looked
at by somebody: its script or its variant is not there any more, its script is [a model of before
1.4](moving-to-kasset.md), which is said with its new name, its file is not there or was changed by something
else, or a record is not understood. One that was only moved is right, and an FBX that lacks one of its pictures is
out of date.

Each export is one of four, and the window counts the same: **out of date**, **to look at** (its file is gone, was
changed by something else, is there twice, or its record names a script of before 1.4), **up to date**, and those that
**nobody can tell**, whose script or variant is gone. A file that is gone or changed is to look at whatever its
script: it is never up to date, nor made again. The text counts those that nobody can tell among those to look at, as
the window lists them, and says how many they are:

```text
$ ka export --all --check
warning: furniture/stool.glb: it is nowhere in the project. Export it again, or take its record away
warning: furniture/bench.glb: nobody can tell whether it is up to date: …

4 exports: 2 up to date, 0 out of date, 2 to look at (1 that nobody can tell)
```

**`--engine` writes what an engine needs of the scripts that are named**, and of all that they place, in one folder:
[the build](engine.md), in `kassets/build/` or where [`kassets.toml`](kassets-toml.md#engine) says. It takes several
scripts, as their files write them, `--folder`, and none of the other options. With `--all` in the place of the scripts,
it is of all that [the project says](engine.md#what-an-engine-gets) that an engine always gets, with
`--trust` too. `--all` without it is about the exports above, and writes no build.

```text
$ ka export yard.kasset --engine
kassets/build: 2 outputs, 7 files written
```

The code is 1 when a model cannot be described, or two of them together, or when a script asks for
[a module](kassets-toml.md#modules) that the project has no line for, 2 when the folder holds something else than a
build, and 3 when it cannot be the one that `kassets.toml` names, or cannot be written. With `--all`, it is 1 too when
the project is not trusted, or when a model that is never made is needed, each on its line, and 2 when no model is
asked for, or when one that is always made is not there. A folder that the build cannot take is refused before a script
runs.

**`--all --plan` says what `--all --engine` would write**, and writes nothing: each output, why it is there, whether it
is new, changed or the same, and what nobody asks for any more. See [the plan](engine.md#the-plan). The code is 1 when a
model that is never made stops it, and 0 otherwise, whatever there is to write. What refuses the build without being in
the plan refuses the plan with the same code: a script that fails, or a folder that holds something else than a build.

```text
$ ka export --all --plan
changed   parts/lamp    lamp   placed by yard
the same  yard          yard   always
not made  parts/crate   crate  never

kassets/build: 1 changed, 1 the same
```

## `engine`

Says [what an engine gets](engine.md#what-an-engine-gets) of a model, whatever its settings, or of one of its variants.
Nothing is made nor run: `ka export --all --plan` says what follows from it.

```text
$ ka engine set yard.kasset always
yard.kasset: always
written: kassets.toml
```

| Command | |
|---|---|
| `set <model> always` | It is made at each `ka export --all --engine`. Only the model of a script is |
| `set <model> on-demand` | It is made when something that is made places it, as when nothing is said: the line goes away. The model may be gone, or be a script whose name is not the one of a model |
| `set <model> never` | It is not made, and what is made and places it is stopped |

With `--variant <name or file>`, it is for that variant alone, and is written in its file. The project is the one that
the model is in, [from its folder up](kassets-toml.md#from-any-folder-of-the-project), or else the current folder.
`--folder` says another one. When nothing had to change, it says so and the code is 0. The rest of the file stays as it is.
A `kassets.toml` that has nothing left to say is removed, and that is said, unless it alone says that the current folder
is in a project: it then stays, empty.

## `trust`

Lets the scripts of a project run from now on, in the commands on a folder and in the window. The project is
the one that `<folder>`, or the current one, is in: [its root](variants.md#the-root-of-the-project), which is said.
In a repository, it is the whole repository, unless a folder of it keeps something of Kassets.
What comes later in it runs too, by `git pull` for instance: see [when a script runs](scripts.md#when-it-runs).

`--remove` takes it back. The folder may be gone from the disk.

Only the state folder of the user is written, never the project. What is already so is said, with the code 0.
[Some projects are never remembered](scripts.md#the-list-of-the-trusted-projects), as the home folder: the message says
why, and the code is 2. When the list itself cannot be used, it is 3.

## `update`

Installs the latest version of the channel in use, and says the version before, the version after
and what changed, a dozen lines at most. The [channel](releases.md) is the one chosen last with
`--channel`, kept in `$XDG_CONFIG_HOME/kassets/settings.toml`, or else the one of the installed
version. It is kept once the command did what was asked: not by `--check`, not when nothing could
be installed.

`--check` only says what would be installed. `--version <X>` goes to that version. Going to a lower
version is asked for in a terminal; elsewhere, and under `--json`, it needs `--yes`.

It is the only command that uses the network, with [the window](window.md#a-new-version), which asks the same by
the same code. It asks GitHub through `curl`, without an account and
over https only; it sends no token, even when there is one. The proxy and the other settings of
`curl` (`~/.curlrc`, `https_proxy`) hold. GitHub answers 60 questions an hour to one address: an
update takes one, two past a hundred releases, and when they are used up it says how long to wait. Without a
network, when the secure connection cannot be made, or when GitHub answers an error or something else than the list
of the versions, it says so in plain words, and what `curl` or the reading of the list said on the line under it.

The file that runs is replaced, by one rename, once the sum of the archive is right and the new
binary started and said its version. `ka` stays a link to it. A build that was not published, or one
in a folder that cannot be written, is not replaced.
A window that is open goes on with the version before, and [says it](window.md#updated-under-the-window).

The version that is there then writes [its entry in the menu](#the-entry-in-the-menu), also when there was
nothing to install. `tools/install.sh` asks it the same. When it cannot, it is said and stops nothing.

### The entry in the menu

For the user alone, in `$XDG_DATA_HOME` (`~/.local/share` without the variable):

- `applications/kassets.desktop`. It opens the window on the folders that were opened, or on the one that is dropped on it or given by
  `Open with`. It follows the program when that moves.
- `icons/hicolor/scalable/apps/kassets.svg`.

The last line of each is the sum of what is before it. A file that was changed has not its sum any more, and
is never written again: to hide the entry, add `NoDisplay=true` to it. One that was removed comes back with the next update.

Kassets writes no list of default programs, so what opens folders stays the same when it is chosen
there. Nor does it write the index of the types of files, which some desktops need for `Open with`:
`update-desktop-database ~/.local/share/applications` does. Where no program is chosen for folders, choose one first.

## `remove`

Takes Kassets away from this machine. It lists what it takes and what stays, then asks. `--yes` does not ask;
elsewhere than in a terminal, and under `--json`, nothing is removed without it, and the code is 2.

| | |
|---|---|
| Always | The entry in the menu and its icon, the cache of the thumbnails, of the movements and of the pieces, `ka`, and the program |
| With `--all` | The settings and the state too, with the trials and the texts of scripts that are not saved, and an entry or an icon that was changed |
| Never | What is kept in the projects |

What stays is said: the last projects that were opened, the trials and the texts by name.

- **The program is only removed when it is a published build in the home folder**, where `tools/install.sh` and
  `ka update` put it. A local build, or one from a package, goes as it came.
- **Only files with a name that Kassets gives are removed**, then the folders that are empty, those above them
  in the home folder too. What else is there is left and said.
- **A link is removed, never what it leads to.**
- **A window that is open has to be closed first**: it writes its state again as it closes. As long as
  the program runs elsewhere, nothing is removed, and the code is 1.
- What cannot be removed is said and stops nothing; the code is then 3.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Done. Warnings do not change it. For `update`, also a channel without a version, and an answer of no |
| 1 | The model has errors, or one of the models of a folder: it cannot be shown. Damaged, of a kind that is not read, too large, or its geometry is outside the folder. For a script: it is not Luau, it fails, it names a file that is not there, or it takes more time or memory than [allowed](closed-scripts.md#what-bounds-it). For `validate`, also when one of its settings breaks it, or when a model goes over a [limit of the project](#a-limit-of-the-project) or is not what its script [says it is](assemblies.md#what-a-script-says-it-is). For `export --all`, an export is out of date once the command ends, or, with `--plan` or `--engine`, a model that is never made is needed |
| 2 | The command is wrong |
| 3 | A file cannot be read: it is missing or cannot be opened, or Git LFS did not download it. The model or a file it is made of. Or a file cannot be written. For `validate`, also when the [limits of the project](#a-limit-of-the-project) or its [modules](kassets-toml.md#modules) are not understood |
| 4 | `render`: no picture can be drawn. Vulkan finds no driver, not the one asked for, or the device fails. Without a command: no window can open |

For `update`, 1 means that it could not update (nothing is changed), 2 that the command is wrong,
a lower version without `--yes` included, and 3 that the settings cannot be read or written.

For `remove`, 1 means that Kassets is running (nothing is removed), 2 that nobody can be asked, and 3
that something cannot be read or removed. An answer of no is 0.

A missing texture is a warning: the model is shown without it. Every finding is a warning, but `over_limit`,
`wrong_kind`, `holds_nothing` and `motion_refused`; any other error is what stops the model from being shown.

A broken file, or one made to do harm, ends with code 1 in a [bounded time and
memory](hostile-files.md).

## Messages

Errors go to the error output, one line: `error: file: place: message`. Several refusals of Kassets, as those of a
build, are a line each; under `--json` they are one `message`, a line each. When a tool said something of it, as `curl`
does, a line follows, indented, with its words; `--json` has them as `detail`. Under `--json`, warnings are
also written there. In a text for a terminal, the control characters of a name are escaped. A closed
pipe is not an error.

An error of a script has its line after the file, as editors take it: `error: chair.kasset:78: message`.

With `KASSETS_TIMES` set, `inspect`, `validate`, `render` and `export` end by saying where their time went, on the
error output only. A line for each piece of work, in its order, as `412.3 ms script     lamp.kasset with high = 4`:

- its kind is `read`, `script`, `motion`, `meets`, `distances`, `planes`, `checks`, `pieces`, `prepared`, `picture` or
  `written`. A model made twice has two lines;
- `motion` adds its runs and their time added up, `open, 24 runs, 430 ms of work`. The runs go on several cores at once,
  and those that were thrown away are counted, so the count is not the same on every machine. A movement whose values
  another one ran says `0 runs`, and one that was [taken from a command before](#what-the-next-command-takes) says
  `kept`;
- `pieces` adds `11 of 12 kept` when so many of its parts had their pieces taken from a command before, of those
  that are worth keeping: as in [the plan](engine.md#the-plan), a part broken in a moment is not counted.

Then `the rest`, which no kind took, and the whole with the five largest kinds. Work on several threads at once may
add up to more than the whole, and the last line says so.

## What the next command takes

**A command keeps what was long to make** in the cache folder of the user, `~/.cache/kassets/`, or `kassets/` in
`XDG_CACHE_HOME`, and the next one takes it instead of making it again:

| Folder | What is kept | Size |
|---|---|---|
| `motions/` | The places of [a movement](movements.md#what-the-next-command-takes), with what it was made from | 64 MiB at most |
| `pieces/` | What [a part](broken.md#what-the-next-command-takes) is broken into | 2 GiB at most |

- **What is taken is what would be made**, to the byte: an entry is taken only when all it was made from is as it was,
  with the same version of Kassets. What is made in a moment is not kept.
- **It may be deleted at any time.** Past its size, a command never takes away what it found or kept itself; room is
  made first with the entries that a younger one of the same thing stands for, however recent, as the pieces of a part
  before its shape changed or a movement before its script did, then with what was used the longest ago, but never
  with what was used in the last five minutes. So a project whose parts change keeps the work of now, and one larger
  than the cache keeps what it made first, asked in the same order, and makes the rest each time; two settings of one
  model are of the same thing, and in a cache that is full the command after may make one of them again. An entry that is
  damaged is as if it was not there, two commands at once keep one entry or the other whole, and a disk that is full
  keeps nothing. `ka remove` takes it away.
- **A project that is not trusted keeps no movement.** Its pieces are kept, as nothing of the project is read to find
  them: only the shapes of the part.
- **The window takes and keeps the movements of what it shows**, as a command, and the pieces only in a build that it
  makes: the pieces of what it shows are made again.
- **What was taken is said**: [the plan](engine.md#the-plan) names the outputs under `movements kept` and
  `pieces kept`, and `KASSETS_TIMES` says `kept` on its lines. The plan counts the parts that gave pieces; the times
  count those that gave none too, as their refusal was kept.

## The cores

The parts that are broken and the runs of a movement go on the cores that are spare, and the models of a build four
at once, never more threads than cores. `KASSETS_THREADS` says how many cores there are in place of the machine: what
is written and said is the same, to the byte, with one as with sixteen.

## JSON

Under `--json` the standard output holds one JSON document and nothing else, errors and wrong
commands included.

`version` is 1. **A new field may appear without a new version**: ignore what you do not know. So may
a new `kind` of a finding or of an error. Removing or renaming a field, changing its type, its unit
or its meaning, and changing the word of a `kind` make a new version. A `message` is a sentence for
a person: it may change at any time.

What has no value is `null`, unless its line says that it is not there.

Look at `error` first. It is `null` when the command did what was asked, and then the other fields
are there. Otherwise the document only holds `version` and `error`.

### `error`

| Field | |
|---|---|
| `kind` | `usage`, `unreadable`, `damaged`, `not_read`, `outside` or `too_large`; of a script: `not_luau`, `script_failed`, `too_large` (memory or triangles), `too_long`, `not_run` (it could not be started), and `unreadable` with a `line` for a file it names (code 1); of `trust`: `not_trusted`; of `export --all` with `--plan` or `--engine`: `not_trusted` and `never_made` (code 1), and of a build or its plan: `module_not_said`, when a script asks for a module that [`kassets.toml`](kassets-toml.md#modules) has no line for (code 1); of `engine`: `not_understood` or `unwritable`, about `kassets.toml` or the file of a variant (code 3); of `place`: `not_asked` and `not_placed` (code 1), `not_understood` and `unwritable`, about the script or the text of its places (code 3); of `new`: `unwritable` (code 3); of `export`: `not_written` (the model cannot be a GLB or an FBX, or be in a build, code 1; of `inspect` and `--variant` too, when the changes need too much memory), `not_understood` (a record, or the file of a variant, code 3) and `unwritable` (code 3); of `update`: `local_build`, `gh`, `no_release`, `older`, `not_writable`, `damaged`, `tool` or `settings` (`gh`: GitHub cannot be asked, or refuses, or `curl` is missing); of `remove`: `running` (code 1); of `categories`, `size` and `limits`: `not_understood` or `unwritable`, about `kassets.toml` (code 3); of `size`: `a_script`, which has no factor (code 2); of `views` and `variants`: the same two, about the file of a view or of a variant (code 3); of `looks`: the same two, about the file of a look (code 3); of `references`: the same two, about the file of a reference, and `damaged`, about a picture (code 3); of `render`: `not_understood`, about the file of a view, of a reference or of a variant (code 3), `damaged` too, about the picture of a reference (code 3), `nothing_shown` (code 1), with `--broken` `cannot_break`, `module_not_said` and `too_large` (code 1), `unwritable` (code 3), `no_graphics` or `graphics` (code 4) |
| `file` | The file, as it was given to the command, or `null` |
| `place` | Where in the file, such as `meshes[2].primitives[0]`, or `null` |
| `line` | The line of the script `file`, from 1. `null` for anything else, and when it is not known |
| `message` | A sentence |
| `detail` | What a tool said of it, word for word, under the sentence (`curl`, the reading of a list), or `null` |

### `new`

```json
{ "version": 1, "error": null, "file": "chair.kasset", "project": "/projects/furniture", "trusted": false }
```

`file` is the name as given, with its ending. `project` is the [root](variants.md#the-root-of-the-project) of its
project, `trusted` whether the commands on a folder run its scripts.

### `api`

| Field | |
|---|---|
| `functions_version` | What a script writes as `version` |
| `functions` | One for each, or the one that was named |
| `functions[].name`, `called`, `written` | `box`, `ka.box` and `ka.box(width, height, depth, { round? })`, where `?` marks what may be left out |
| `functions[].on` | What it is called on: `shape`, `part`, `model`. Empty for those of `ka` |
| `functions[].group` | `model`, `settings`, `parts`, `materials`, `shapes`, `numbers` or `things` (what is done with a shape or a part) |
| `functions[].says` | A sentence |
| `functions[].takes` | What it takes, in this order |
| `functions[].options` | What it takes after that by name, in a table between `{ }` |
| `functions[].gives` | `model`, `setting`, `motion` (a movement), `part`, `material`, `shape`, `points` (a list of `{ x, y, z }`), `number` or `same` (a shape for a shape, a part for a part) |
| `functions[].errors` | Mistakes that are easily made: `writes`, and the `message` that is said of it. Not all of them |
| `functions[].example` | The text of a whole script that uses it |

Each of `takes` and of `options` has:

| Field | |
|---|---|
| `name`, `says` | Its name, and a sentence |
| `kind` | `number`, `numbers` (one, or a list of them), `whole`, `switch` (`true` or `false`), `word` (one of `words`), `name` (of a part or of a material), `key` (of a setting), `text`, `colour` (`"#8a5a3c"`), `way` (`{ x, y, z }`), `points`, `rings` (a list of lists of points), `things` (a list of shapes and of parts), `settings`, `motions` (a list of movements), `words` (a list of them), `textures` (paths, by the names in `words`), `material`, `function`, `values` (those of settings, by their names), or `picture` (`{ density = 512, settings = { { lid = true } }, distances = 128 }`) |
| `needed` | `false` when it may be left out |
| `unit` | `m`, `degrees` or `null` |
| `min`, `max` | The limits of a `number`, of each of the `numbers`, or of a `whole`. `null` for the others |
| `words` | Those of a `word`, or the names in `textures`. `null` for the others |
| `point` | How each point of `points` and of `rings` is written, or `null` |
| `default` | The number that is used when it is left out, or `null` |
| `without` | What is used when it is left out and is not one number, in a few words, or `null` |

### `inspect`

Lists are in the order of the model. Paths of files are from the opened folder, with `/`. What is
not UTF-8 in a file name is replaced by `U+FFFD`.

| Field | |
|---|---|
| `model` | The model, from the opened folder |
| `correction` | What corrected the size: `factor`, and `place`, the line of `kassets.toml` it comes from. `null` when nothing did |
| `settings` | Those of a script, in its order: see below. `null` for a file |
| `detail` | The one the script was run in: `fine` or `light`. `null` for a file |
| `id` | What an engine holds the model by, [its identity](assemblies.md#the-identity): the path that its script says, or else its own from the root of the project, without its extension |
| `kind` | What the script [says it is](assemblies.md#what-a-script-says-it-is): `asset` or `assembly`. `null` for a file, and for a script that says nothing |
| `standalone` | `true` when the script says that the model is [of use alone](assemblies.md#what-a-script-says-it-is), though others place it. `false` for a file, and for a script that says nothing |
| `picture` | [The one picture](one-picture.md) that the script asks for, as it is laid: `density`, `width`, `height`, `on_triangles` (of the settings shown), `not_laid`, `shared` (`false` when the settings shown are not among those that share it, and the picture is their own), `islands`, and `distances`: their `texels_by_metre`, `reach` in metres, `width` and `height`, or why they are `not_painted`. The distances are those of all the settings that share the picture, so that the reach and the size are those of the shared picture; the picture of its own has those of its model alone. `halved`: that its texels by metre were halved to fit, in the sentence that the export says, or `null`. `null` for a file, and for a script that asks none |
| `picture.width`, `height` | In texels, powers of two. `null` when the islands are not laid |
| `picture.on_triangles` | The percent of its texels whose middle is on a triangle, to a tenth. `null` when they are not counted: past 400 million looks, or when the islands are not laid |
| `picture.not_laid` | Why its islands are not laid, or `null` |
| `picture.islands` | Each rectangle that has texels of its own, the highest first: `material` (its key), `texels_by_metre` (`null` for a material without a picture, whose islands share one block), `at` and `size` (in texels, its margin included) and `islands` (how many lie there) |
| `picture.apart` | The keys of the materials that are [kept beside the one of the picture](one-picture.md#materials-apart): those seen through or cut out, and those that a sign lays in place of an image |
| `motions` | The [movements](movements.md) of a script, in its order: `name`, `setting`, `from`, `to`, `seconds`, and `noted`: with `--motions`, `parts` (the paths of those that move), `moments` (how many are noted) and `error` (why it is refused, or `null`); `null` without it. `null` for a file |
| `signs` | Each [sign](scripts.md#a-sign) of an image once on each part that shows it: `part`, `image` (from the opened folder), `size` (across and down, in metres, as it lies on its largest triangle) and `texels` (across and down: the pixels of its image, or fewer in [one picture](one-picture.md) that was halved). `null` for a file |
| `variant` | The one that the model is said with: `name` and `file`. `null` without `--variant` |
| `trial` | `true` with `--trial` |
| `destruction` | Whether the project turns on [the module](kassets-toml.md#modules) that breaks its parts into pieces: `false` with a line that says so, and without one. `null` when no part asks for pieces and no point holds anything but a rope |
| `fixings` | What [the points of a script hold](fixings.md), in their order, whether the module is on or not: `path` and `id` of the point, `role`, `ends`, `outside` (`true` for an anchor, which has one end) and `left_out` (`too_far`, `hidden`, `taken_away`, `moved_by_hand`, `not_looked_at` when those of its model take too long, or `null` for one that holds). Empty for a file, and when `not_read` says that none is looked at |
| `ropes` | [Its ropes](ropes.md), in the order of their parts, whether the module is on or not: `path`, `width`, `length` and `line`, as in [the build](ropes.md#in-the-build), `hangs`, in metres, 0 for one that is taut, and `ties`, the fixings that hold it: `fixing`, the path of the point, `along`, in metres, `also`, another place as near or `null`, and `other`, the part at the other end or `null` for an anchor. Only there when there is one |
| `fixings[].taken_away` | The path of the piece that a hand took away, as the text of its places has it: the part that is not among `ends`, or what held it. Only there with that `left_out` |
| `fixings[].ends` | Its parts, in the order of the script: `path`, `distance` (in metres, to the micrometre, 0 when the point is in it, `null` for a part that is hidden, that has no triangle, or that is not looked at, as when the other one was taken away), and with `--pieces`, `piece` (the number, in its part, of the piece that carries it) and `beside` (another piece less than 1 mm farther), or `null` |
| `pieces_stopped` | With `--pieces`, when the parts of one model together are more than [the limit](pieces.md#what-is-not-broken), as in a build: `at` (the `path` of the part where it stopped) and `why`. The counts are then not all there. `null` otherwise |
| `rests` | With `--pieces`, [what the pieces of two parts rest on](pieces.md#what-rests-on-another-part), once all the parts are counted: `between` (the `path` of the two parts, the first one first) and `pieces`, the rows of a build. Each occurrence of a model has its own. Not there when there is none |
| `sunk` | With `--pieces`, the two parts whose pieces [go too deep into each other](pieces.md#what-rests-on-another-part) to rest: `count`, how many two parts, `deepest`, the `path` of the two that go the deepest, the first one first, and `depth`, how deep, in metres, to the micrometre. Not there when there is none |
| `near` | With `--pieces`, the two parts whose pieces [nearly touch](pieces.md#what-rests-on-another-part) and rest on nothing: `count`, how many two parts, `nearest`, the `path` of the two that are the nearest, the first one first, and `gap`, how far apart, in metres, to the micrometre. Not there when there is none |
| `size_m` | The corrected one: `width`, `depth` and `height` in metres, to the micrometre; `null` when nothing is shown |
| `triangles` | Those that are shown: a mesh counts for each part that shows it |
| `unique_triangles` | The same with each mesh once, as the file holds it. With `--variant`, the file that would be written |
| `meshes` | How many meshes these are in. One without a triangle, or that no part shows, does not count |
| `memory_bytes` | What the model takes on a graphics card, in bytes: `shapes`, and `textures` with their smaller copies |
| `same` | [The parts that are the same](#the-objects-that-are-the-same): `groups`, each a list of two parts or more, with their `path` and `mirrored` (from the first of the group, which never is), and `complete` (`false` when a limit was reached: others may be the same). A part that is alone is in no group |
| `parts` | `path` (identifies the part, after another export too), `id` ([what an engine holds it by](assemblies.md#the-identity), the empty text for the root), `kind` (`part`, `point`, `volume`, or `occurrence` for one that `:make` gave; a part of a file is a `part` or a `volume`), `role` (the word that a script gives a [point or a volume](assemblies.md#points-pivots-what-comes-off-volumes) with `role`, or `null`), `matter` (the `name` of [what it is made of](scripts.md#what-a-part-is-made-of), its own or that of what holds it, or `null`), `name`, `label` (the text that a script gives [to read beside the name](assemblies.md#the-label), or `null`), `parent` (a `path`), `triangles` (its own), `same_corners` (how many of those have [the same corners](#the-same-corners) as one before them, 0 when none has, `null` for a mesh of more than 4 million triangles), `materials` (keys), `source` (the place in `sources` of the model that gave it, or `null` for a part that `:make` did not give) |
| `parts[].pieces` | With `--pieces`, for a part that is to be broken: `count`, `mean` (the side of a cube of the mean volume of its pieces, in metres, to the micrometre), `same_as` (the `path` of the first part that has the same pieces, or `null`) and `why` (why it is not broken, or `null`: `count` and `mean` are `null` with it). All four are `null` for a part that was not counted: see `pieces_stopped`. `null` without `--pieces`, for any other part, and where `destruction` is off |
| `parts[].box` | The box around its own triangles, in its own coordinates and unit: `min` and `max`, each `[x, y, z]`. `null` without any |
| `parts[].position` | Where its pivot is **in the model**, `[x, y, z]` in metres, to the micrometre, once the size of the model is corrected |
| `parts[].rotation`, `scale` | How it is turned there, a quaternion `[x, y, z, w]`, and its size along each of its axes, `[1, 1, 1]` when nothing sizes it, both to the millionth. They are written as [the build for an engine](engine.md#outputsnamejson) writes those of its nodes, which are in the node that holds them. A part of a file that is as in a mirror has a size under 0. That of a script has none: the mirror is in its shapes. `null` for a part that is sheared or flat |
| `parts[].volume` | The [volume](assemblies.md#points-pivots-what-comes-off-volumes) that it carries: `[width, height, depth]` in metres, to the micrometre, once its size is corrected and with that of what holds it, those of the box around another shape. `null` without one |
| `parts[].volume_triangles` | Those of a volume that is not a box, which no other count holds. `null` for a box, and without a volume |
| `parts[].volume_corners` | The places where the triangles of such a volume meet, each once, as an engine counts the corners of [a convex form](assemblies.md#the-convex-form). `null` for a box, and without a volume |
| `sources` | What a script is made of, itself first: see below. `null` for a file |
| `matters` | [What its parts are made of](scripts.md#what-a-part-is-made-of), each once: `name`, `id` (the one that its script says, or else its name) and `breaks`, each way that the model breaks it once, empty for a name only: `pieces` (their size in metres), `into` (`splinters`, or `null` for lumps), `inside` (the material of the faces inside, by its `id` or else its name, or `null` for that of the shape) and `seed`. Empty for a file, and when no part has one |
| `materials` | `key` (identifies the material), `id` ([what an engine holds it by](assemblies.md#the-identity): the one that its script says, or else its `key`; for one of a file that is placed, the path of that file and its key there), `name`, `base_color` and `emissive` (linear RGB), `metallic`, `roughness`, `opacity`, `transparency` (`opaque`, `cutout`, `blend`), `alpha_cutoff`, `transmission`, `double_sided`, `textures` |
| `materials[].textures` | `base_color`, `metallic`, `roughness`, `normal`, `occlusion`, `opacity`, `emissive`: the `index` of a texture, or `null` |
| `textures` | `index`, `name`, `source` (`embedded`, `file`, `missing`), `path` (of a `file`), `named` (what the model writes for a `missing` one, or the file that Git LFS did not download), `found` (of a `file`: `path`, where the model says; `name`, by the name of the file it writes; `role`, by the name of a material or of the model) |
| `findings` | `kind` (`not_read`, `outside`, `not_found`, `damaged`, `no_normals`, `ambiguous`, `search_stopped`), `place` (in the words of the file, or `null`), `message`, `count` (how many places), `object` (the `path` of the part it is about, or `null`), `material` (the `key` of the material it is about, or `null`), `limit` (of `validate`: see below. `null` for any other finding), `conflict` (of `faces_in_conflict`, or `null`) |
| `findings[].conflict` | The other faces and what both cover: `object` (the `path` of their part, which may be the same one), `material` (its `key`, or `null` without any), `area_m2`, `at_m` (a place that both cover, `[x, y, z]` in the model) and `lines` |
| `findings[].conflict.lines` | Of a script, two lists, for the finding and for the other faces: the lines that led to the shapes of that material in that part, the innermost first, each with its `file` and its `line`. `null` for a file, with `--variant`, and from `render` and `export` |

A finding in several places names the first. `object` and `material` are both `null` when it is about something
else, such as a picture, or when two things of the file have the name that is in `place`.

`inspect` and `validate` also say, as findings: `inside_out` (triangles of a part show their back:
[see above](#what-is-inside-out)), `faces_in_conflict` (two faces share a plane:
[see above](#what-shares-a-plane)), `stretched` and `flat_uvs` (the picture of a material is stretched
on a part, or its coordinates hold no surface: [see above](#how-a-picture-lies-on-a-surface)), `no_uvs` (a material has a picture, and a surface no
texture coordinates to put it with), `cuts_nothing` (a material is cut out by the alpha of a picture that has
none, as a JPEG: only the beginning of the picture is read), `too_small` (the longest side is under 1 cm), `too_big` (over
1 km), `not_corrected` (the size is the one the file says: `kassets.toml` is not understood, or its factor
is too large for the model), `not_left_out` (the table `[checks]` of `kassets.toml` is not understood, and
something is said of the pictures of the model), `animation_only` (the file holds an animation and no mesh) and
`nothing_shown` (no triangle, for another reason). Of a script, also `far_pivot` (a movement is long for the pivot of
the part that is its `object`) and `motion_left_out` (a movement moves something in a model that is placed, whose first
part is its `object`, and a build for an engine leaves that out), which `inspect` says with `--motions` only,
as `out_of_motion` (a piece placed by hand does not go along a movement any more: it is its `object`, and its `place` is
the line of the text),
`module_not_said` (a part asks for pieces, or a point holds something, and `kassets.toml` has no line for `destruction`, or for `inspect` its modules
are not understood), and, of the [places given by hand](assemblies.md#places-given-by-hand), `not_placed` (one is not put
on), `moved_since` (the script moved the piece since), `goes_through`, `touches_nothing` and `in_the_way` (what the piece
meets, at rest and on the way of a movement, which `validate` alone says: its `object` is the piece),
`setting_unmet` and `not_read` (something of the text is not taken), whose `place` is the line of the text,
`yard.placed.toml:3`. Past 100 for a text, one more `not_placed` says how many are left, and its `place` is the text alone.
The `place` of a file of places that no script asks for is empty.

With `--pieces`, `inspect` says of [the fixings](fixings.md#what-is-checked) `holds_nothing`, which is an error there too,
`between_pieces` (a hair decides which piece carries one) and
`fixing_left_out` (what it holds is hidden, or its point, or a hand moved a part too far or took it away): the `object` is the point. Without it, the first and the last of these for what holds a rope, and `two_places`: a fixing is as near
to two bits of [a rope](ropes.md#what-a-rope-is-tied-to) that comes back on itself, and takes the first.
It also says `in_several`, a warning whose `object` is a part: its pieces are in groups that touch nowhere, and a game has nothing
that holds them together. It is said once for all that are in as many groups: `count` is how many parts, and the `object` is the
first. `hardly_breaks` is a warning of the same kind: one piece holds bits of several shapes that go through each other,
and more than half of the part. It is said once for all that it is said of in the same words.

`inspect` also has:

| Field | |
|---|---|
| `settings[].name` | As `--set` takes it |
| `settings[].kind` | `length`, `angle`, `number`, `whole`, `switch` or `choice` |
| `settings[].value` | The one the script was run with, which is as it is written without `--set`, `--variant` nor `--trial`: a number, `true` or `false`, or a word |
| `settings[].min`, `max` | The limits, or `null`: a `whole` may have none, a `switch` and a `choice` never do |
| `settings[].unit` | `m`, `degrees` or `null` |
| `settings[].choices` | The words of a `choice`, or `null` |
| `settings[].colours` | The `#rrggbb` of each word of a `choice` that has a colour, by the word, or `null` when none has |
| `settings[].group`, `note` | The title it is under and its sentence, or `null` |
| `settings[].is_read` | `false` when the script did not ask for it: it changes nothing for now |
| `sources[].key` | What tells the model with its settings from any other, [its configuration](assemblies.md#the-configuration): `parts/slab#long=6,wide=4`. Several entries may have the same: they are then one, asked for in several ways |
| `sources[].label` | The same to read, with units: `slab 6.00 x 4.00 m`. It identifies nothing |
| `sources[].script` | The script of the model, from the opened folder |
| `sources[].line` | Where the model is made in it, or `null` for the one that the script gives back |
| `sources[].settings` | Those it was given, by their names, also when the script says the same: numbers, `true` or `false`, or words. `detail` is there when it was given to `:make`. For the script itself, those of `--set` and of `--variant` |
| `sources[].variant` | The [variant](assemblies.md#with-settings-a-variant-or-a-file) that `:make` was given, by its file as `--variant` takes it, or `null`. Its settings are not among those above. `null` for the script itself |
| `sources[].file` | The [file](assemblies.md#with-settings-a-variant-or-a-file) that the source is, from the opened folder, for one that `ka.file` gives: its `script` and its `line` are then where it is asked for. `null` for the others |
| `sources[].by` | The place in `sources` of the one that asked for it, which comes before it. `null` for the script itself |
| `sources[].occurrences` | How many parts have it as their `source`. 0 for one whose part was given back as it is by the one that asked |
| `sources[].other_settings` | Each other setting of its script, in its order, with the value the model was made with: `name`, `value`, `is_read` (`false` when the script did not ask for it) and `from`: `variant` (the one it was given) or `script` (as it writes it). What a script says of a setting, its kind and its limits, is in `settings` of that script. Empty for a file |
| `tried` | [What is tried on some occurrences](#a-setting-of-one-occurrence), by their paths. Empty without any, `null` for a file |
| `tried[].part` | The `path` of the part |
| `tried[].write` | The call that makes it so, `lamp:make({ high = 4 })`, with all that the occurrence is given. The name before `:make` is that of the file, or of the part for a model that stays in its script: the script may call it otherwise |
| `tried[].script`, `line` | Where that call is, from the opened folder, or `null` when it is not known |
| `tried[].variant` | The variant, when it is not the one that the assembly gave: `value`, the name of its file, and `given`, that of the assembly, each `null` without any. Else `null` |
| `tried[].settings` | Those that have not the value that the assembly made it with: `name`, `value`, and `given`, the one of the assembly |
| `placed` | The pieces that [a hand placed](assemblies.md#places-given-by-hand), in the order of their text. Those that are in a model that is placed are of that model, and one that a setting takes away is not there. Empty without any, `null` for a file |
| `placed[].part` | The `path` of the part, also of one that was taken away |
| `placed[].line` | The line of its table in the text |
| `placed[].at` | Where its pivot is, `[x, y, z]` in metres, in what holds it. `null` for one that was taken away |
| `placed[].turn` | In degrees, over the turn that the script gave it. 0 without any |
| `placed[].given` | Where the script puts its pivot, in the same way. `null` for one that the script does not place |
| `placed[].model` | The model of one that the script does not place, by its path as it is written in the text. `null` for the others |
| `placed[].settings` | The [settings that the text makes it with](assemblies.md#its-settings-and-its-variant), by name, and not the script: those that its model takes. Not there without any |
| `placed[].variant` | The file of the variant that the text gives it, without `.toml`, or `false` for none. Not there when the text says nothing of it |
| `variants` | By name: `name`, `file` (as `--variant` takes it), `settings` (how many settings of a script), `changes` (how many places), `lost`, `patterns_alone` and `has_trial`. Empty without any |
| `variants[].lost` | The parts it says and that the model does not have: `object` (a `path`, or `null`), `material` (a key, or `null`), and `likely`, the part that may be it in the same two fields, or `null` |
| `variants[].lost[].zone` | The name of a [zone](zones.md) of that object. Only there for one |
| `variants[].patterns_alone` | The places that it gives a [`pattern`](changes.md#the-length-of-a-pattern) and where no texture of a change is worn, which changes nothing: `object`, `material` and `zone`, as in `lost` |
| `unread_variants` | The files of variants that are not understood, for any model: `file` (from the root of the project) and `message` |

### `validate`

| Field | |
|---|---|
| `models` | By path: `model` (from the opened folder), `error` (as the `error` above, or `null`), `findings` (as for `inspect`, empty with an error), `triangles`, `unique_triangles`, `meshes` and `memory_bytes` (as for `inspect`, `null` with an error), `tried` and `broken` |
| `models[].tried` | How many times a script was run beside the first. `null` for a file, and with an error |
| `models[].broken` | What gives no model: `setting` and `value`, or `variant` (its name) for all the settings of one, the others being `null`, and `error` (as the `error` above). Empty for a file |
| `counts` | `models`, then `errors`, `warnings` and `right`: each model counts once, under the worst it has |
| `complete` | `false` when a folder could not be looked into: the error output says which |
| `not_corrected` | Why the sizes corrected by the project are not known, or `null`: every model is then judged as its file says. No model has a finding for it |
| `not_judged` | Why the limits of the project are not known, or `null`: no model is then judged by them |
| `not_left_out` | Why the materials that the project leaves out are not known, or `null`: none is then left out. No model has a finding for it |
| `modules_not_known` | Why the modules of the project are not known, or `null`: none is then on. No model has a finding for it |
| `unread_variants` | As for `inspect`: `file` (from the root of the project) and `message` |
| `without_model` | What names a model that is missing from what was checked: `of` (`variant`, `reference`, `export` or `category`), `name` (of the variant, the reference, the record or the category), `file` (that names it, from the root of the project), `model` (from the opened folder) and `beside` (the `.kasset` of the same name, from the opened folder, or `null`) |
| `misnamed` | The `.luau` files that end with `return ka.model(…)`, and the `.kassets` files: `file` and `name`, the name to give it, from the opened folder |
| `scripts_not_run` | `null`, or the scripts of a project that is not trusted: `scripts` (from the opened folder), `project` (its root, a whole path) and `why` (it cannot be, or `null` when nobody said that it is) |
| `helpers` | The `.luau` files of the folder, which were not checked, as a helper gives no model, but for those of `misnamed`: by path, from the opened folder. Empty for a model alone. `complete` does not count them |

The `findings` of a model include `part_gone`: a variant says a part that the model does not have. The
message names the variant, and `place` is the part, also in `object` and `material`. `pattern_alone` has the same
fields: a variant gives a pattern to a place where no texture of a change is worn. They also include `unknown_key`, whose
`place` is the line of the variant, `kassets/variants/blue.toml:7`. Those of a script also include `same_name`,
which `inspect` says too, `cannot_break`, whose `object` is the part that cannot be broken, `setting_unmet`, `not_tried`,
`side_not_sure` and `wrong_kind`, whose `place` is the line
of the script, `chair.kasset:14`: [see above](#validate), `holds_nothing`, whose `object` is the point of the fixing, and
`motion_refused` and `moves_nothing`, without a place. `wrong_kind`, `holds_nothing` and `motion_refused` are errors. The `object` of `wrong_kind` is the
first part that is drawn, or the first occurrence of a model that is placed.

`over_limit` is the other finding that is an error. Its `place` is the line of the limit, `kassets.toml:9`, its
`object` the first part whose name is wrong, or the part whose density is, with its `material`, and its `limit` holds:

| Field | |
|---|---|
| `name` | The name of the line, such as `triangles`. Others may come |
| `category` | The category that the line is for, as it is written, or `null` for the whole project |
| `line` | Its number in `kassets.toml`, from 1 |
| `value` | What it says: a number, two for a side or for the density, or a word |
| `has` | What the model has, in the same unit: a number, or the name that is wrong |

With a model that has errors, the `error` of the document is still `null`: the command did what was
asked.

### `search`

| Field | |
|---|---|
| `models` | The paths of the models found, from the folder searched, the best first. They are scripts, or files in a folder that has no script |
| `files` | The same for the files that no script made, in a folder that has scripts |
| `exports` | The same for those that a script made, each with `file` and `script` |
| `complete` | `false` when a folder could not be looked into: the error output says which |
| `places` | What the models found place, by model path, when the window kept it: a list of `path` (from the folder, `null` for a model that stays in its script), `name` and `times`. A model that places nothing, or whose sources are not known, is not in it |
| `kinds` | What the scripts found say they are, by model path, when the window kept it: `asset` or `assembly`. A script that says nothing, or that was not read, is not in it |
| `standalone` | The paths of the models found whose scripts say that they are [of use alone](assemblies.md#what-a-script-says-it-is), the best first, when the window kept it |

### `categories`

| Field | |
|---|---|
| `categories` | By name: `name`, `models` (paths from the folder, sorted). One that has no model is not there |
| `files`, `exports` | What lies beside the scripts, as for [`search`](#search-1), sorted |
| `complete` | `false` when a folder could not be looked into: the error output says which |

After a change, they are what they became, with:

| Field | |
|---|---|
| `action` | `written`, `removed` (the file had nothing left to keep) or `unchanged` |
| `file` | `kassets.toml`, by the folder given, or its whole path when it is above that folder |
| `changed` | The models whose category is another, or has another name |

### `size`

| Field | |
|---|---|
| `corrections` | As they are written, by place: `factor`, `place` (from the root of the project, with `/` at the end of a folder) |
| `file` | `kassets.toml`, by the folder given, or its whole path when it is not in that folder. It may not be there |

After a change, they are what they became, with:

| Field | |
|---|---|
| `action` | `written`, `removed` (the file had nothing left to keep) or `unchanged` |
| `changed` | The places whose own factor is another one, or is gone |
| `left` | The scripts of the folders given to `set`, by place: no factor applies to them. Empty after `reset` |

### `limits`

| Field | |
|---|---|
| `limits` | Those of the project, then those of each category: `name`, `category`, `value` and `line`, as [above](#validate-1) |
| `file` | `kassets.toml`, by the folder given, or its whole path when it is not in that folder. It may not be there |

After a change, they are what they became, with:

| Field | |
|---|---|
| `action` | `written`, `removed` (the file had nothing left to keep) or `unchanged` |
| `changed` | The names of the limits given that are other ones, or are gone |

### `views`

| Field | |
|---|---|
| `folder` | `kassets/views`, by the folder given, or its whole path when it is not in that folder. It may not be there |
| `views` | By name: `name`, `file` (as `--view` takes it), `height` and `distance` (metres), `fov` and `direction` (degrees), as they are [in the file](views.md), and `light` (`inside`, or `null` for the usual one) |
| `unread` | The files that are not understood: `file` (said as `folder` is) and `message` |
| `complete` | `false` when there are too many files: some were not looked at |

After a change, they are what they became, with:

| Field | |
|---|---|
| `action` | `written`, `removed` or `unchanged` |
| `file` | The file of the view, said as `folder` is |
| `view` | The view, as in `views`. After `delete`, what it was |

### `looks`

| Field | |
|---|---|
| `folder` | `kassets/looks`, by the folder given, or its whole path when it is not in that folder. It may not be there |
| `looks` | By name: `name`, `file`, `texture` (the path of each picture from the root of the project, by what it is for), `pattern` (metres), `tint`, `roughness` and `metallic`, as they are [in the file](looks.md) and `null` for what it does not say, and `layers` (how many) |
| `unread` | The files that are not understood: `file` (said as `folder` is) and `message` |
| `complete` | `false` when there are too many files: some were not looked at |

After a change, they are what they became, with:

| Field | |
|---|---|
| `action` | `written`, `removed` or `unchanged` |
| `file` | The file of the look, said as `folder` is |
| `look` | The look, as in `looks`. After `delete`, what it was |

### `references`

| Field | |
|---|---|
| `folder` | `kassets/references`, by the folder given, or its whole path when it is not in that folder. It may not be there |
| `references` | By model, then by name: `name`, `file` (as `--reference` takes it), `model` (said as `folder` is), `picture` (its name in `folder`), `camera` (as `--camera` takes it, for the size that the project gives to the model [now](references.md#on-a-model-whose-size-is-corrected)), `place` (`beside` or `over`), `opacity`, `move` and `scale`, as they are [in the file](references.md), `is_there` (whether the model is) and `has_picture` |
| `unread` | The files that are not understood, of any model: `file` (said as `folder` is) and `message` |
| `complete` | `false` when there are too many files: some were not looked at |

After a change, they are what they became, for the whole project, with:

| Field | |
|---|---|
| `action` | `written`, `removed` or `unchanged` |
| `file` | The file of the reference, said as `folder` is |
| `reference` | The reference, as in `references`. After `delete`, what it was |

### `variants`

| Field | |
|---|---|
| `folder` | `kassets/variants`, by the folder given, or its whole path when it is not in that folder. It may not be there |
| `variants` | By model, then by name: `model` (said as `folder` is), `name`, `file` (as `--variant` takes it) and `is_there` (whether the model is) |
| `unread` | The files that are not understood: `file` (said as `folder` is) and `message` |
| `complete` | `false` when there are too many files: some were not looked at |

After a change, they are what they became, with:

| Field | |
|---|---|
| `action` | `written`, `removed` or `unchanged` |
| `file` | The file of the variant, said as `folder` is |
| `variant` | The variant, as in `variants`: the copy after `duplicate`. After `delete`, what it was |

After `keep`, they are as after `rename`: `file` and `variant` are the variant that was written. And these are:

| Field | |
|---|---|
| `copied` | The folders of the textures from outside the project that were copied in it for the variant, said as `folder` is |
| `still_tried` | What stays tried on [single pieces](#what-is-tried), each thing in words as `reset` says it. Empty when nothing does |
| `left_out` | What the trial held and was not understood, each as its warning says it: the variant does not keep it |
| `replaced` | What the variant that `--replace` wrote over said before, each thing in words as `reset` says it. Empty without it |
| `not_in_script` | The settings that the variant keeps and its script does not have any more, in words: they change nothing |

After `reset`, `variant` and `file` are not there, and these are:

| Field | |
|---|---|
| `action` | `given_up`, `unchanged` when nothing is tried, or `checked` with `--check` |
| `model` | The model, said as `folder` is |
| `variant` | The file of the variant that it was tried on, as `--variant` takes it, or `null` for the model as opened |
| `tried` | Each thing that was tried, and is not any more, as [`reset`](#what-is-tried) says it. Empty when nothing is |

After `give`, `variant` and `file` are not there, and these are:

| Field | |
|---|---|
| `model` | The model whose variants say it now, said as `folder` is |
| `files` | The files of the variants that were written, said as `folder` is |
| `trials` | How many trials were written |
| `has_stayed` | Whether a trial, of the model as opened or of a variant, stays with the model that is gone, as the other has its own |
| `tried` | [Each thing that was tried](#a-model-with-another-name) and that went: the file of its `variant` without `.toml`, or `null`, `what` it is, and why it `waits`, `null` when the model takes it, or when a warning says that it could not be told. Empty for a part |
| `left` | The files that are not understood, and were left: `file` and `message` |

### `place`

| Field | |
|---|---|
| `action` | `written`, `unchanged` (it is so already) or `tried` |
| `gesture` | `moved`, `put_down`, `taken_away`, `as_script`, `repeated`, or, when the piece does not move, `kept` with `--setting` or `--variant`, `given_back` with `--setting` and no value alone, and `meant` |
| `file` | The text of the places |
| `part` | The `path` of the piece, that of a new one too. With `--try`, a new one gets another when it is written |
| `at`, `turn`, `given` | Where it is then, as `placed[]` of [`inspect`](#inspect-1) says it. `null` for what has none |
| `model` | Of one more piece, the path of its model as it is written. `null` for the others |
| `script_line` | What was added to the script, or `null` |
| `pieces` | How many pieces the text has then |
| `others` | With `script_line`, how many places the text had already and that are put on with it. 0 otherwise |
| `carried` | What stood on the piece and goes with it: `part`, `at`, `turn`, `given` and `model`, as above. Not there when nothing does |
| `repeated` | With `--repeat`, each one more, in the same way: `part`, `at`, `turn`, `given` and `model`. Not there otherwise |
| `over_nothing` | With `--away`, `--as-script` and `--alone`, the `path` of each piece that stood on it and that nothing holds up any more. Not there when there is none |
| `is_load_unknown` | `true` when there was too much to look at to know what stands on the piece: nothing went with it, and with `--away`, `--as-script` or `--alone` nothing is named. Not there otherwise |
| `settings`, `variant` | What the text makes the piece with then, as `placed[]` of [`inspect`](#inspect-1) says it. Not there otherwise |
| `meant` | What it is right that the piece meets then, as its table says it. `[]` when it says nothing |
| `not_known` | The paths of `--meant` that are written though the piece is not known to meet them: some of what moves was not looked at. Not there otherwise |
| `undone` | The fixings that held, and are now too far from a part that moved, or have lost the one that was taken away: `fixing`, the path of the point, and `what`, the sentence. Not there when there is none |
| `fixings_not_read` | The sentences that say that fixings of what moves were not looked at, as that takes too long: they may be undone. Not there otherwise |
| `not_paths` | With `--meant`, what `meant` had that is no path, as it was written, and that is taken out. Not there otherwise |

### `render`

| Field | |
|---|---|
| `file` | The file written, as it was given, or the name chosen |
| `width`, `height` | In pixels |
| `camera` | The camera used: `target` (x, y and z in metres), `yaw` and `pitch` (degrees; yaw 0 is in front, 90 on the side of +X), `distance` (metres), `field_of_view` (degrees, from bottom to top) |
| `light` | `inside` for [the light of the inside](#the-light-of-the-inside), whoever asked for it. `null` for the one that has a direction |
| `view` | The view of the project that was asked for: `name` and `file`. `null` for the names that are always there |
| `reference` | The reference whose camera was asked for: `name` and `file`, or `null` |
| `model` | The model, as it was given |
| `variant` | The one that was drawn: `name` and `file`. `null` without `--variant` |
| `settings` | Those of a script, in the form of [`inspect`](#inspect-1), `value` being the one that was drawn. `null` for a file |
| `broken` | [The pieces](#a-model-in-its-pieces) that were drawn: `apart`, from 0 to 1, `pieces`, how many there are in the picture, and `colours`, whether each had its own. `null` without `--broken` |
| `other` | [The other model](#two-models), or `null`: `way` (`beside` or `curtain`), `at` (where the line of the curtain is, or `null`), and its own `model`, `variant`, `settings`, `findings` and `drawing_findings` |
| `textures` | How the pixels of a texture look from close: `filter` (`smooth` or `sharp`), and `from`, what said it: `option` (`--textures`), `project` ([`kassets.toml`](kassets-toml.md#render)) or `default` |
| `adapter` | What drew: `name`, `driver` (`card` or `software`), `version` (of the driver, as it says) |
| `findings` | Those of the model, as for `inspect` |
| `drawing_findings` | What could not be drawn as the model says, in the same form. `part_gone`: the variant says a part that the model does not have. `cannot_break`: with `--broken`, a part that is drawn whole, its `object`. `not_read`, at `pieces`: the parts whose layers and zones are not drawn, those that are broken, and with `--piece-colours` those that are whole |

### `export`

| Field | |
|---|---|
| `file` | The file, from the root of the project, with `..` in [a folder of the models](kassets-toml.md#export) out of it. A whole path when it is out of both |
| `record` | Its record, from the root of the project. `null` when the file is out of it |
| `project` | The root of the project, a whole path |
| `variant` | The one that was put on: `name` and `file`. `null` without `--variant` |
| `parts_gone` | The paths of the parts that the file of before had, and this one has not. Against the record of a Kassets before 1.5, which holds names, their names |
| `written` | `false` when the file and its record were the same already |
| `findings` | Those of the model, as for `inspect` |
| `lost` | What the file does not hold as the model does: sentences |

With `--all`:

| Field | |
|---|---|
| `project` | The same |
| `exports` | By file, as they are once the command ends: see below |
| `counts` | `exports`, then `up_to_date`, `out_of_date`, `to_look_at` and `unknown`, as the states below, and `written`: those written now. Before 1.12, a file that is gone or changed was in `up_to_date` or `out_of_date` |
| `unread_records` | The records that are not understood: `file` (from the root of the project) and `message` |
| `complete` | `false` when a record was not read |
| `scripts_not_run` | `null`, or the scripts of a project that is not trusted: `scripts` (from its root) and `why` (it cannot be, or `null` when nobody said that it is) |
| `exports[].file`, `record`, `script` | From the root of the project. `file` is where it is now |
| `exports[].variant` | The file of its variant, or `null` |
| `exports[].state` | `up_to_date`, `out_of_date`, `to_look_at` when its file is gone, was changed by something else, is there twice or its record names a script of before 1.4, whatever its script, or `unknown` when what it was made from is not there. Before 1.12, such a file was `up_to_date` or `out_of_date` by its script |
| `exports[].written` | Whether it was written now |
| `exports[].moved_from` | Where it was before somebody moved it, or `null` |
| `exports[].problem` | What is to be looked at, a sentence, or `null` |
| `exports[].parts_gone` | As above, for a file that was written now |
| `exports[].error` | Why it could not be written again, as the `error` above, or `null` |

With `--engine`:

| Field | |
|---|---|
| `folder` | That of [the build](engine.md), from the root of the project |
| `project` | The same |
| `outputs` | All that the build has, each after those it places: `id`, `name`, `file`, `model` and `pieces` (from `folder`; `model` is `null` for one that draws nothing itself, and `pieces` for one that has [nothing broken](pieces.md)), `asked` (`always` or `needed`) and `needed_by` |
| `written`, `removed` | The files that were written now, in that order, and those of the build of before that were taken away, from `folder`. Both are empty when all was the same already |
| `parts` | What became of the parts of each output since the last build, for those where something did: `output`, its identity, then `gone`, `came`, `other_pieces` (those that are there still, and whose [pieces](pieces.md) are others) and `no_pieces` (those that have none any more), each a list of the `id` of parts in it, the empty text for its root. A model that is placed is one part: that it is another output now is not said here |
| `lost` | What the build does not say as the models do, and what [a variant](variants.md) changes on a part that its model does not have: sentences |

With `--all --plan`, what the text says, and more. Nothing in it is cut:

| Field | |
|---|---|
| `folder`, `project`, `parts`, `lost` | The same |
| `is_same` | Whether the last build is already what is asked for, its index included. `false` when something stops the build, and when no model is asked for |
| `is_to_write` | Whether `--engine` would write something: `false` too when something stops it, and when no model is asked for |
| `counts` | How many outputs are `new`, `changed`, `same` and `gone` |
| `outputs` | All that the build would have, each after those it places. Without what is stopped |
| `outputs[].id`, `name` | Its identity, and its name to read |
| `outputs[].source`, `variant` | The model it is made from, from the root of the project, and the file of its variant, or `null` |
| `outputs[].wanted` | What is said of its model, or of its variant: `always`, `on_demand` or `never` |
| `outputs[].has_choice` | `false` for a model that stays in the script of another one, or that a helper gives: nothing can be said of it |
| `outputs[].asked` | Why it is there: `always`, or `needed` when it is because others place it |
| `outputs[].placed_by` | The names of these, when it is `needed` |
| `outputs[].needed_by` | The identities of all that places it, sorted |
| `outputs[].state` | `new`, `changed` or `same`. One whose file is in `damaged` is `changed` |
| `outputs[].pieces` | The file of [its pieces](pieces.md), from `folder`, or `null` |
| `outputs[].ran` | What was done for it, as counts: `noted`, its movements that were noted, and `movements_kept`, those [taken from a command before](#what-the-next-command-takes); `broken`, its parts that were broken and are worth keeping, not those broken in a moment, and `pieces_kept`, those whose pieces were taken |
| `stopped` | Those that are never made and are needed, by what is made or by another one that is stopped: when there is one, nothing would be written. `id`, `name`, `source`, `variant`, `needed_by` (`id`, `name` and `source` of each) and `settle`, the command that lets it be made, as it is typed in a shell from the current folder |
| `shared` | Outputs that part, or that become one: `before` and `now`, their identities, and `who`, pairs of what places one and of the output that it now gets |
| `gone` | The identities of the outputs of the last build that nobody asks for any more. Empty when no model is asked for: that build stays |
| `worn` | The identities of its materials and of its pictures that are not the same any more |
| `damaged` | Its files that would be the same, and that are missing or have another size, from `folder` |
| `pieces_gone` | Its files of [pieces](pieces.md) that go, though their outputs stay, from `folder` |
| `rests_alone` | The identities of the outputs that are `changed` by [what rests in them](pieces.md#what-rests-on-another-part) alone |
| `left` | The models and the variants that are not made: `id`, `name`, `source`, `variant`, `wanted` and `needed_by` (`id`, `name` and `source` of what places it and is not made because of what is stopped; empty when nothing does) |
| `settle` | When no model is asked for, a command that asks for one: of a model that places others, by the `require` of its script, and that none places, or else of the first. `null` otherwise, and when no script may be |

### `engine`

| Field | |
|---|---|
| `action` | `written`, `removed` or `unchanged`. `removed` is of a `kassets.toml` that has nothing left to say |
| `model`, `variant` | The model, from the root of the project, and the file of its variant, or `null` |
| `wanted` | What is now said: `always`, `on_demand` or `never` |
| `file` | The file that says it, by the folder given, or its whole path when it is not in that folder |

### `trust`

| Field | |
|---|---|
| `action` | `trusted`, `removed` or `unchanged` |
| `projects` | The roots of the projects it is about, whole paths. Empty when there was nothing to take back |
| `file` | The list of the user |

### `update`

| Field | |
|---|---|
| `from` | The version that was running |
| `to` | The version installed or that would be, the same as `from` when there is nothing to do, or `null` for a channel without a version |
| `channel` | `stable`, `beta` or `next` |
| `action` | `installed`, `available` (`--check`), `current`, `no_version` or `declined` |
| `older` | `to` is lower than `from` |
| `changes` | The subjects of what changed between the two, the newest first, a dozen at most; empty for a lower version |
| `more` | How many are not listed |

### `remove`

| Field | |
|---|---|
| `action` | `removed`, `declined`, or `nothing` when there is nothing to remove |
| `takes` | What is removed: its `path`, and `what` it is, a sentence |
| `stays` | What is there and stays: `path`, `what`, and `why`, two sentences |
| `projects` | The last folders that were opened and are still there, the last one first |
| `trials` | The trials that are not kept: their `model`, a whole path, and the file of their `variant` without `.toml`, or `null`. They stay without `--all` |
| `texts` | The scripts whose text is not saved, whole paths. The same |
| `failed` | What cannot be read or removed: `path` and `message`. The code is then 3 |
