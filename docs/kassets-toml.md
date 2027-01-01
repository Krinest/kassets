# `kassets.toml`

The categories of a project, the sizes it corrects, what its models may be, what is left out of their checks,
how its textures look from close, where its models are exported and built for an engine, which ones that engine gets,
and the modules it uses are in one file at its root. It appears with the first change and
goes away when the last one is taken back. It is yours: put it in Git with the models. Kassets
writes it, but it can be read and corrected by hand.

```toml
[categories]
"./" = "Loose pieces"
"garden/chairs/" = "Seats"
"office/chairs/" = "Seats"
"office/chairs/chair_03.glb" = "To mend"

[scale]
"garden/" = 100
"garden/chairs/stool.fbx" = 2.54

[limits]
names = "snake_case"
triangles = 20000

[limits.categories."Seats"]
height = [0.4, 1.4]

[checks]
leave_out = ["Decals", "Labels"]

[render]
textures = "sharp"

[export]
models = "../Assets/Models"
format = "fbx"
```

## From any folder of the project

The root is [the one of the variants](variants.md#the-root-of-the-project): the nearest folder, from
the opened one up, that has something of Kassets, or else the root of the repository, or else the opened folder. The file is read and
written there whatever folder is opened, and the category of a model is the same from all of them. So are
its size, its limits and the materials that are left out.

- **What the opened folder does not hold** is not shown, and its lines keep their bytes. To take back
  every change takes back those of the opened folder only.
- **A rule for a folder above** may name the opened one, when the name of that one says nothing:
  `chairs/fbx/`, opened alone, is still `Seats`. A change made from there is written for
  `chairs/fbx/`, and the rule of `chairs/` stays.
- **The way a name is written** may differ: of `Béton_brut` and `beton-brut`, the one shown is chosen
  among what the opened folder holds. It is the same category.
- **A `kassets.toml` in a folder inside** makes that folder a project of its own: it is not joined to
  the one above, and does not see it. From above, what it says is not read.
- When the last rule is taken back from below, the file stays, empty, if nothing else says
  where the project is. An empty one can be removed.

[Variants](variants.md), [views](views.md), [looks](looks.md) and [references](references.md) are not here: each has
its own file, so that two people who keep one have nothing to join.

## `[categories]`

Without a rule, a category is named after the folder that holds the model. A rule says otherwise for
one place, from the root of the project, with `/` on every system:

- **A folder**, with `/` at its end, is called by that name instead of its own. What is added to it
  later follows. A folder inside that has a name of its own keeps it. `"./"` is the root.
- **A model**, without `/` at its end: that one alone.

The nearest rule wins: the model, then its folder.

### The name of a folder

- `office_chairs` is shown as `Office chairs`: `_` and `-` are spaces, and the first letter is a
  capital.
- These names say nothing of what a folder holds, and the folder above is taken: `fbx`, `glb`,
  `gltf`, `mesh`, `meshes`, `model`, `models`, `source`. A rule gives a name to such a folder too.
- A model at the root, or under folders that all say nothing, is in a category named after the
  root of the project.

### When two names are the same category

When they differ only by the case, the accents, or by `_`, `-` and spaces: `Béton_brut`,
`beton-brut` and `BETON BRUT`. Nothing else is guessed: `Chair` and `Chairs` are two. The name shown
is the one of a rule, or else of the first folder by path.

## `[scale]`

Many models say a wrong unit: a table of one metre that measures one centimetre. The file is read
rightly, and it is the file that is wrong. A number says how many times larger the model really is.
The model is never written, and nothing is guessed: without a line, a model has the size its file says.

- **A folder**, with `/` at its end: all the models under it, those that are added later too. `"./"` is
  the root.
- **A model**, without `/` at its end: that one alone.

The nearest one wins, and they are not multiplied: the model, then its folder, then each folder above up
to the root of the project. `1` says that the file is right, for a model of a folder that is corrected.

- The number goes from 0.000001 to 1000000. `100`, `0.01` and `2.54` are written so.
- The whole model is that many times larger, around its origin. All that is in metres is in the corrected
  ones: its size, the eye level, the length of a [pattern](changes.md#the-length-of-a-pattern).
- The variants and the trials do not change: the lengths they say stay, on a model of another size.
- The camera of a [reference](references.md#on-a-model-whose-size-is-corrected) follows the model.
- A [script](scripts.md) is written in metres: no line applies to it, even through its folder.
- A model reached through a link follows the place where it really is.
- When the number would put a part farther than any file may, the model has the size its file says, and
  it is said.
- When the table is not understood, every model has the size its file says, and it is said.

`ka size` [writes it](cli.md#size), and so does a number that is
[typed over the picture](window.md#correcting-the-size) of a model, or in the row of the window for
[a folder or several models](window.md#several-at-once).

## `[limits]`

What the models of the project may be. `ka validate` [judges by it](cli.md#a-limit-of-the-project): a model that
goes over a limit has an error. **Without a line, nothing is judged.**

| Line | |
|---|---|
| `triangles`, `parts`, `materials`, `textures` | A whole number: so many at most, counted as `ka inspect` does. A texture that is missing counts |
| `unique_triangles` | A whole number: so many at most, each mesh once, however many parts show it. `triangles` counts it each time |
| `texture_size` | A whole number: the longest side of each picture, in pixels, at most |
| `density` | Two numbers, from and to, the two included: `[400, 1200]`. How many pixels of its picture a metre of the surface has, [measured](cli.md#how-a-picture-lies-on-a-surface) by part and material: it is out of the limit when more than a quarter of that surface is |
| `sign_texels` | A whole number: the texels of the smaller side of each [sign](scripts.md#a-sign), at least. In [one picture](one-picture.md), those it is painted with; without one, the pixels of its image. `density` does not judge a sign |
| `stretch` | A number from 1 up: how many times longer one way than the other a picture may be on the surface, [measured](cli.md#how-a-picture-lies-on-a-surface) by part and material. 4 without the line, when `stretch_share` is there |
| `stretch_share` | A number from 0 to 100: the percent of that surface that may be stretched more. 25 without the line, when `stretch` is there |
| `memory_mb` | A number: what `ka inspect` says that the model takes on a graphics card, in millions of bytes, at most. Of a script that asks for [one picture](one-picture.md#the-memory-it-takes), what its export takes |
| `width`, `depth`, `height` | Two lengths in metres, from and to, the two included: `[0.4, 1.4]`. It is the [corrected](#scale) size that is judged, to the micrometre |
| `apart` | A length in metres, from 0: `0.002`. How far each [piece](#pieces-that-touch-nothing) of a model may be from all the others. A part of a script may [say its own](#pieces-that-touch-nothing) |
| `names` | How the file of the model, without its extension, and its parts are written: `snake_case`, `kebab-case`, `PascalCase` or `camelCase`. Not its materials |

- **A category** has a table of its own, `[limits.categories."Seats"]`, with the same lines. For each limit, its
  line wins over the one of the project. Its name is compared [as everywhere else](#when-two-names-are-the-same-category).
- A digit is a letter, neither small nor a capital. A name with a space or a point is in none of the styles. A
  part without a name is not judged.
- The pictures and the memory are those of the files as they are read. A picture that cannot be read, and a model
  that shows nothing, have their own warning.
- **When a line is not understood, no limit is judged**, and it is said with its number: a name that is not one of
  these, a number below 0, a stretch below 1, a share above 100, a length or a density from above to, a style that does not exist, or two tables for the same
  category. So it is when `[categories]` is not understood and a category has limits. The models are then neither
  right nor wrong for it.

`ka limits` [writes it](cli.md#limits).

### How far a picture may be stretched

Without `stretch` nor `stretch_share`, the checks give a warning from 4 times on more than a quarter of a surface.
With one of them, the project judges: what goes over is an error, and the warning goes away, also where the
project allows more than 4 times. `ka inspect` knows no limit, and says what the checks say.

```toml
[limits]
stretch = 2
stretch_share = 25

[limits.categories."Pipes"]
stretch = 3
```

**Start from 2 times on 25%, by category.** Right shapes stretch their picture too. What geometry alone gives:

- a sphere whose picture is right in its middle is stretched more than 1.5 times on 25% of its surface, and more
  than 2 times on 13%;
- a thin cylinder whose picture has to go round a whole number of times is stretched more than 1.5 times over all its
  side, once its turn is shorter than two thirds of the pattern;
- a flat chamfer at 45 degrees, laid from one side, is stretched 1.41 times. A quarter round is stretched more than
  1.5 times on 46% of its bevel.

`assets/demo/chair.glb` is laid with care. How many of its 23 pictures, by part and material, go over each limit:

| `stretch` | `stretch_share` of 5 | 10 | 25 |
|---|---|---|---|
| 1.5 times | 17 | 15 | 6 |
| 2 times | 13 | 6 | 6 |
| 3 times | 1 | 1 | 1 |
| 4 times | 0 | 0 | 0 |

On a palette of large cells, each face is put on one colour and how far it is stretched means nothing: put its
material in [`leave_out`](#checks).

### Pieces that touch nothing

`apart` says each piece of a model that is farther than that from all the others: a handle that does not reach its
drawer, the ring of a key beside its shank. Books on a shelf, a door with its play or the links of a chain are apart,
and right: it is a line for the categories where it makes sense.

```toml
[limits]
apart = 0.002

[limits.categories."Chains"]
apart = 0.02
```

- **What is looked at is the shape, not the part.** What is joined by its points is one piece, whatever its parts
  and its materials: two shapes of one part may be two pieces, and two parts that share their points one.
- **Two pieces nearer than the limit hold together**, and so on from one to the next. So do two pieces whose surfaces
  cross, and a piece inside a closed one whose surfaces do not cross it: the head of a screw sunk in a wall. It is
  inside when three rays from one of its corners each go through the other piece an odd number of times. An open
  shape, a plate or a bowl, holds nothing inside.
- How far two pieces are is measured between their triangles, not their points: a rod over the middle of a wide plate
  is as far from the plate as from its face.
- **What holds together with the most surface of an object is the object**: the model, when it places nothing. The
  first one when two have as much. Each other group of its pieces is an error, named by the part of its largest
  piece, with how far it is from the nearest piece of the object and the part of that one. A thousand are said at
  most. When two of them would have the same words, as two pieces of one part may, each says where the middle of its
  largest piece is, in metres from the origin of the model: `around (0.215, 0.06, 0)`.
- **A part of a script may say how far its pieces may be**, where the gap is made: `ka.part("wheel", { … }, { apart = 0.03 })`,
  in metres. It follows the part when it is renamed, and may follow a setting. A list of parts in `kassets.toml` would
  break at the first name that changes.
  - It is a length, not a switch: a wheel that drifts by 10 cm is still said, with the length it is judged by,
    `more than the 30 mm that its part allows`. The rest of the model keeps the limit of the project.
  - It bears on the gap between a piece and the nearest one, when the part draws that piece, or a part it holds
    does. The nearest part around that says a length wins; a part that says none follows what holds it; at the top,
    the limit of the project. A length smaller than that of the project is allowed too, and is then the one that
    judges. A piece that several parts draw, as two of them may share their points, is allowed what the longest of them
    says.
  - **A gap is allowed when either of its pieces allows it**: the wheel says it, not the car. When both say, the longer
    holds, whichever part comes first. The one that says it is named when it is not the part that is said.
  - Only the nearest pieces are looked at, as above: what a part allows holds a piece to the ones that are nearest
    to it, not to every piece within that length.
  - A part that is placed several times, or by another script, brings its length with it, and a gap is still said once
    for each source, with how many places it is in.
  - No file says it: it changes nothing in an export. It says nothing without a line `apart` in the project, and
    a file without a script has no part to say it: its category has a limit of its own.
- It is the [corrected](#scale) size that is judged, and what is seen: what the file hides is not a part, and a point
  has no shape.
- **In a model that [places others](assemblies.md), each object is looked at in itself.** An object is what one
  occurrence draws itself, without what it places; what the script draws itself is one too. A model that places
  nothing, and a file, is one object.
  - What holds together is found over the whole model, in its own space: a beam that another object holds is right.
  - An object that is then in one piece says nothing, even far from all the others: that is a place that somebody
    chose. The two leaves of a gate have their play.
  - The nearest piece that is said is one of the same object, never the shelf beside it.
  - The same gap of a source, a model with its settings, is said once, by its first occurrence, with how many times
    it is there: `(in 8 places)`. One that another object holds there is not counted.
  - An object placed too far from what should hold it is not said.
- A model of more than 4 million triangles or 50,000 pieces, or one that takes too long, is not looked at: it is said,
  and it is neither right nor wrong. See [hostile files](hostile-files.md).
- It costs nothing to a project that does not ask: a model is measured only when a line of the project, or of one of
  its categories, is `apart`. In the window, a model is read again once such a line is added.

## `[checks]`

What is left out of the checks of the models. It is written by hand: no command writes it.

| Line | |
|---|---|
| `leave_out` | A list of names of materials, `["Decals", "Labels"]`. Nothing is said of how their pictures lie on a surface: neither [stretched, nor without a surface](cli.md#how-a-picture-lies-on-a-surface), nor out of the limits `density` and `stretch` |

- A name is compared exactly, to the letter and to the case, with the one that the model gives. All the
  materials of that name are left out, in every model of the project. One that no model has says nothing.
- The rest is still said of them: a texture that is missing, for one.
- There is no exception for a part, nor for a triangle.
- **When a line is not understood, no material is left out**, and it is said with its number: a line that is not
  this one, or what is not a list of names. `ka validate` says it once, and the window and the other commands with
  what they say of the pictures of a model.

## `[render]`

`textures` says how the pixels of a texture look from close, once for the whole project: `"smooth"`,
where they melt into each other, or `"sharp"`, where each one is a square, for pixel art. Without it,
they are smooth.

- The window, `ka render` and the small pictures of the library follow it. In the window, [a button
  tries the other one](window.md#smooth-or-sharp) and another one writes this line; for one picture,
  [`--textures`](cli.md#render) goes over it.
- When it is not understood, textures are smooth, and it is said.
- Another line in this table is kept, and says nothing.

A Kassets older than this table does not read it: it draws smooth textures, and leaves the table as it
is when it writes the others.

## `[export]`

Where [`ka export`](cli.md#export), `--all` and the window write the model of a script when nobody names the file,
and in which format. It is written by hand: no command writes it.

| Line | |
|---|---|
| `models` | The folder of the models, from the root of the project: `"../Assets/Models"`. Without it, a model is beside its script |
| `format` | `"glb"` or `"fbx"`. Without it, a GLB. It counts without `models` too |
| `volumes` | `"meshes"`: each [volume](assemblies.md#points-pivots-what-comes-off-volumes) is written as a plain mesh, under the part that holds it, with the name that the script gave it. Without it, as before: a box is a point with its sides, another shape a point with its name |

- **Each script has a folder of its own** there, after the folders of the scripts: `parts/tyre/Tyre.kasset` goes to
  `<models>/parts/Tyre/Tyre.fbx`. A last folder that has the name of the script, letter case aside, is not repeated.
  A folder that has a script of its name takes the spelling of that script for all that is in it:
  `parts/tyre/Rim.kasset` goes to `<models>/parts/Tyre/Rim/Rim.fbx`, as two spellings would be two folders on one disk
  and one on another. A variant is in the folder of its model, `Tyre-worn.fbx`, and so is the light detail,
  `Tyre-light.fbx`.
- The pictures of an FBX are in `textures/`, beside it, and the models of one folder share it: the name of each holds
  a number of its content, and none takes the place of another.
- **The folder is in the Git repository of the project**, out of the project or not, and nowhere else: not a whole
  path, not above the repository, not through a link on the way or at its end. Nor in a `.git`, letter case aside,
  nor in another repository (a folder on the way or at its end that has a `.git`, a submodule too), nor in the
  `kassets/` of a project, this one or another. Without a repository, it is in the project, and a repository of the
  home folder, or of a folder where every user writes, is none, as for [the root](#from-any-folder-of-the-project).
  The project itself, or a folder that holds it (`.`, `..`), is refused too: the models need a folder of their own.
  It is judged again just before each file is written. When
  it is not there, it is made, with the folders of the model; when the export is given up, those that were made for
  it go, if nothing else came in them.
- **Kassets writes only its own files there**: the model and its pictures. What an engine puts beside them, a
  `.meta` or a material, is left. A model that somebody changed is left and said, and `--all` writes the others. A
  file that is no export of the project is left too.
- **A part that goes is said**: the record keeps the names of the parts that were written, and the next export says
  those that are no longer in the file, as what an engine gave them by their names is lost. A model that has no named
  part any more leaves an empty list. Names that would make the record too large to be read (1 MiB) are left out of
  it, and nothing is said of the parts then.
- Two scripts whose models would be in one folder, letter case and the way an accent is stored aside, are refused,
  and both are named: one of them is to be renamed.
- A script that is moved or renamed gives a model of its new name. The one of before stays: `ka export --all` says
  that its script is not there any more. A model that somebody moved is looked for in the project, and in the folder
  of the models when it is out of it, with the same bounds, and through no link.
- The Undo of the window takes back what an export wrote, but for a picture that the record of another export lists:
  it stays.
- `--to` still names any file. Out of the project and of the folder of the models, it has no record.
- **The volumes are written as the line says** in every file of the project, `--to` included. The rule of names of an
  engine is the one the script writes, `col_body_1`: Kassets adds nothing to a name, whatever the part above is called,
  and has no pattern of its own. Two volumes of one name under one part are then refused, on the line of the script
  when it is known, and nothing is written: the name is what tells them apart. Without the line, a name is a name, as
  for the parts.
- **The line is in the number of an export**: one that comes or goes makes the models out of date, and `--all` writes
  them again. Without it, an export keeps its number and its bytes.
- **When the line comes in a project that already exports beside its scripts**, the next `ka export` of a script
  writes in the folder of the models. The file of before stays where it is, and it is said once, when it is there:
  nothing is moved, and nothing is taken away. Both have a record, and `--all` keeps both up to date: the file of before goes with its
  record once it is no longer used.
- **When the table is not understood**, a model that nobody names is not written, and it is said with the line: a
  line that is not one of these, a folder that is not a text, a format that is neither, or `volumes` that is not
  `"meshes"`. `--to` still writes a model without volumes; one that has some is refused, as they would be written as
  points without a word. `--all` says of no export that it is out of date, and writes none again: whether it is,
  nobody can tell. The records of a folder of the models out of the project are not understood meanwhile.
- A record says a file of the folder of the models from the root of the project, `../Assets/Models/parts/Tyre/Tyre.fbx`
  when it is out of it. It is understood only under the folder that the table names now: a record that says any
  other place out of the project leads to nothing, and is not understood.

A Kassets older than this table does not read it: it exports beside the script, in GLB. It does not understand the
record of a model out of the project, and leaves it and its file; the one of a model in the project is read as any.

## `[engine]`

```toml
[engine]
to = "../Engine/kassets"

[engine.models]
"trials/bridge.kasset" = "never"
"yard.kasset" = "always"
```

`to` is the folder of [the build for an engine](engine.md), from the root of the project. Without it, `kassets/build`.
It is written by hand: no command writes it.

- **It is refused where [the folder of the models](#export) is**: a whole path, a folder out of the Git repository of the
  project, or out of the project without a repository, one of Git, of another repository or of Kassets, one that a link
  leads to, the project itself or a folder that holds it. It is a folder of its own: one that holds something else than
  a build is left.
- When the table is not understood, `ka export --engine` writes nothing, and says the line.
- When the line changes, the build of before stays where it was.

`[engine.models]` says [what an engine gets](engine.md#what-an-engine-gets) of each model, by its path from the root of the
project: `"always"` or `"never"`. One without a line is made on demand, when something that is made places it.
[`ka engine set`](cli.md#engine) writes it. A variant says it in [its own file](variants.md).

- Any other word makes the table not understood: `ka export --all` with `--plan` or `--engine` then writes nothing, and
  says the line.
- **So does a path that is written in another form**, as `"./yard.kasset"` or `"../yard.kasset"`: it would name no model,
  and the line would do nothing. The error says the right one when there is one.
- **A model that is always made and that is not there is an error**, unlike a line of the other tables: the engine would
  lose it without a word. One that is moved or renamed leaves its line behind: the error says the command that takes
  it away. A line `"never"` of a model that is not there says nothing.

## `[modules]`

```toml
[modules]
destruction = true
```

A module is a part of Kassets that a project uses, or does not: nothing to install, and no code of others. There is one,
`destruction`, which breaks the parts of a script into the pieces that [their matters](scripts.md#what-a-part-is-made-of)
ask for, and gives a game [what holds them together](fixings.md). The table is written by hand: no command writes it.

| `destruction` | |
|---|---|
| `true` | On. [The build for an engine](engine.md#what-is-broken) has the pieces, the window [shows them](window.md#what-a-model-breaks-into), and `ka validate` says [which parts cannot be broken](cli.md#validate), but for too many pieces: `ka inspect --pieces` says that. It says too which [fixings](fixings.md#what-is-checked) hold nothing |
| `false` | Off: the matters and the fixings are read, and nothing is made of them. `ka inspect` says that it is off, and `ka validate` says nothing, but for what holds [a rope](ropes.md#what-is-checked): it was chosen. A build is made, and says what it leaves out |
| No line | The same as off, and `ka inspect` and `ka validate` say once, for a model that asks for pieces or that says a fixing, but for one that holds [a rope](ropes.md#who-does-not-know-of-it), the line to write. A build stops there: nobody chose |

- **A script is understood either way**: no line of the project breaks one. Only a build for an engine asks for the line.
- A matter without `pieces` asks for nothing.
- **Another name is an error**, and so is a value that is neither `true` nor `false`: `ka validate` says it once, with its
  line, and its code is 3. No module is on then, and no build is made.

## How it is written

- **It has no version.** What a later Kassets adds is a table of its own, or a line of `[limits]`, and nothing that
  is known changes its meaning. A table that is not known is kept to the byte, and an older Kassets does nothing of
  it: one from before 0.6 judges by no limit. A line that is not known in a table that is known, such as a new
  limit, makes that table not understood: it is said, and left as it is.
- One line for each change, always in the same form, sorted by place, or by name for the limits. A rule that says the same as
  the folders is not written.
- The rest of the file keeps its bytes: other tables, comments, order and ends of lines. A comment
  at the end of the line of a rule goes away with that rule. An empty line comes and goes with the
  table.
- The file is read again just before it is written, so that a change made elsewhere is kept, then
  replaced in one step, with the same rights. A read-only file is not replaced.
- A link is followed only to a file of the project. One that leads to nothing is said.
- A file of more than 8 MiB is not read, nor written over.
- A file that is not understood is said, with the line, and never written over: it is not TOML, or more
  than 200 values are inside each other.
- Each table is read without the others: one is not understood when it is not under its header, when a
  category is not a name, when a number of `[scale]` is out of its limits, when a line of `[limits]` makes no
  sense, when `textures` is neither `"smooth"` nor `"sharp"`, or when a line of `[modules]` is no
  module. Nothing is then written in that table, and the others still count.
- A line for a folder or a model that is not there is kept and says nothing: it may be on another
  branch, or on a disk that is not plugged in. A model renamed or moved on the disk leaves its rule
  behind.
- A place is compared as it is written on the disk, to the letter. A name that is not UTF-8 cannot
  have a rule.
