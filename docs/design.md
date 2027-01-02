# Design

What Kassets is, and what has been decided. An issue that contradicts this file changes it in the
same pull request.

## What it is for

From one window: find all the chairs, look at one from every side, change only its seat, judge the
result at the distance it will be seen from, and find that configuration again later. The command
line gives the same results, so that a script or an agent can do it too.

**A model is made by a script**, whose settings are changed in the window and which exports a GLB or an
FBX: see [`scripts.md`](scripts.md). The window shows such a model with its text beside it, where it is written, changes
its settings and exports it, and the commands inspect, draw, check and
export it. A file that has no script is read and changed as this page says.

Kassets is generic. It knows models, parts, materials, textures and layers. It knows no game, no
engine and no naming scheme of a given project. "Wear", "rust" or "snow" are names a user gives to
a layer, never notions of the code.

## Rules

1. **Nothing to declare.** A model opens as it is, with no file beside it. Its parts and materials
   are read from it, and each of them has the same controls: texture, tint, roughness, metal,
   shown or hidden.
2. **The sources are never modified.** Models and textures are read only. Kassets writes only files
   of its own. A script is the exception: it is written in the window, and only when it is saved.
3. **Nobody writes TOML.** Kassets writes its files when something is kept. They are text, stable
   and readable, so that they can be versioned and read by a script.
4. **One picture.** The window and the command line render through the same request: the same model,
   variant, camera and light give the same image.
5. **Real sizes.** The camera works in metres. Two objects shown at the same scale keep their real
   ratio. A file that says a wrong unit is [corrected](kassets-toml.md#scale) by the project, once, where
   the model is read.
6. **The window never waits.** Reading, decoding and indexing happen away from the interface. When
   several models are asked for, the last one wins.
7. **A file is not trusted.** A broken or hostile model gives an error that says where, never a
   crash, a hang or an unbounded use of memory. Nothing outside the opened folder is read through a
   model, and the network is never used, with one exception: `ka update`, when it is typed, and the window, which
   asks the same as it starts, once a day at most, unless [it is turned off](window.md#a-new-version). A script is
   [run only when it is asked](scripts.md#closed-in), and reaches nothing.
8. **The same things in the window and on the command line**, except what only makes sense for a
   script.

How rule 6 is kept: the `Loader` of `kassets-render` reads and prepares with a fixed number of
threads. What is no longer wanted is given up as soon as it can be, and when all the threads are
held only the last model asked for waits. The last models seen are kept within a limit in bytes, by
their real path, date and size, by those of the files they use, by what the project says of their
size, and by the opened folder. Whoever draws never frees a model: that takes time too. The pixels of
their textures are let go once the card has them: see [`window.md`](window.md#the-memory).

The card is shared with the window, which waits behind whatever is asked of it. So an `Uploader` of
`kassets-render` sends a model from another thread, 8 MB at a time, waits for the card between two
steps without holding what the window needs, and gives up there once the model is no longer wanted.
The light of a model is found there too, a few directions at a time: its first picture costs no more
than the next ones. Each direction draws the pieces of one mesh together, in one draw. While the
light of a very large model moves, an image asks the card for 8 million triangles and 8,000 draws at
most to light it: the main light then has 8 to 16 directions instead of 64, and
the exact ones are drawn over the images that follow the end of the move. Such a model is also seen before
its light is exact: it comes with one direction of four, 48 maps and not 192, and the others follow the same way.
Only the window does so.
A model whose settings are under a hand is lit from one direction of four, or of eight when it is very large,
the exact ones among them, until the hand rests, and until the model of the last value is there. While the others are
drawn, the picture is not: the light that is seen is the same until they are all there. Its textures are those of the model before, on the card too, when their files
did not change, or the files that hold them. What is checked and measured of the model that is looked at never
stands before its picture: it is judged once nothing moves, and given up when another one is shown. What is found of
a mesh goes by the mesh, what is found of a part by the part and where it stands, and what is found of two parts by the
two: a crate that a hand moved is compared with what is near it, and nothing else is looked at again. What is said is
what is said from nothing, to the last digit, and a bound of the work counts what is known as if it was looked at.
A picture draws the pieces of one mesh and one material together too, and leaves out those that the camera
does not see: it asks no more of the card for what is beside it or behind it. The meshes share the memory of the
card, in rooms of 16 MiB of corners at most, so that a small mesh that stays keeps little of a model that is gone: one
that is larger has a room of its own, and a room that is mostly free takes no new mesh while another has room. Those
of one material follow each other: nothing is given to the card again between their draws within a room, and a card
that can be asked for several draws at once is asked for them in one for each room. Meshes that are each shown once
follow each other in their room, in the order of the picture, and are drawn in one draw without it: each corner says
its piece. Of two faces on one plane, the
model alone decides which is seen, as before, but by the first place of each material in it, no longer by that of
each piece. A piece with a texture or
layers of its own is drawn alone, and so is what is seen through, the farthest first.
The card keeps the model that is shown and, within 512 MB, the last ones before it, whatever tabs
they are in: there is one view for all the tabs, and one that is not shown holds neither a model nor
anything of the card. The model it is compared with is kept beside them as long as it is, and counts in
the 512 MB. When the card has no memory left, the last ones leave first, then the one that is compared,
then the one that is shown; a model that does not fit alone is said not to.

What is under the pointer is asked of the card too, which draws that one pixel, with the same faces
and the same holes as the picture, and answers some images later: nothing more is kept for a model.
The outline of what is chosen is given beside the request of a picture, never in it: only the window
has one.

Another model may take a side of a picture. It is drawn after the first one, by the same camera and in
the same light, and each only fills its columns: a line that moves costs no more than the picture. The
two have their middle at the same place of one ground, in their real sizes, whatever each file says of
where its model is.

The changes of a model are 32 bytes on the card for each of its pieces, read by all that draws them.
One change is one write, from the first piece it touches to the last: a slider on a whole model of
5,000 pieces writes 160 KB an image, and on one of them 32 bytes. Nothing else is sent, and the light
is not looked for again. What is hidden is not drawn, by the light either, which then has to be drawn
again: at once for a model of a usual size; over the next images for a very large one, its main shadow
first. Neither the camera nor the ground moves for it.

A moment of a movement that was noted is played the same way, without its script: the places of the pieces
that move, and of what they hold, are written over those of the model, 96 bytes each, and the light is drawn
again, coarsely while it moves. Of a model whose few directions are too much for one image, what does not move
is kept apart for that, in 8 more maps, 4 MB: an image only draws the shadow of what moves. The ball and the
ground of the model are those of the whole movement, so they do not move with each image. The loader notes the movements of the model that is shown, on a thread of its own,
and leaves as soon as something else is asked: see [`movements.md`](movements.md#a-moment-without-the-script).

The textures of the changes are files, so a `Wardrobe` of `kassets-render` reads them, with two threads of its
own that decode them and send them as a model is sent. A part is drawn as it was until its texture is
there. Only what was asked for last is read: a pointer that goes over twenty textures reads the last one,
and at most two that it left, which are given up on the way (a JPEG only once it is decoded). A file
is on the card once, whoever wears it. Those that nobody wears any more are kept within a number of
bytes given by the caller, the last ones worn first. They take the places of the pictures of the
material in the shader, so a part that wears one uses no more pictures than another.

What a model was read from is kept with it: its file, those it uses, and what was looked for and not
found. After any change in the opened folder, or when a tab is shown, a thread asks the disk whether
all of it is as it was, and only then is a model given again without being read. So no change is
matched with a model by its path, and one that nobody told of is seen the next time too.

Which objects of a model are the same piece: see [`same.md`](same.md).

How a closed shape is broken into pieces that fit: see [`broken.md`](broken.md), and [`pieces.md`](pieces.md) for the file
that an engine reads them from.

How the models of a folder get a picture each: see [`thumbnails.md`](thumbnails.md).

## Words

| Word | Meaning |
|---|---|
| Model | What a script makes. Without a script in the folder, a file that holds geometry |
| File | An FBX, a GLB or a glTF. Beside scripts it is no model of the project: it is an export of one, or something that [lies there](window.md#the-files) |
| Script | A `.kasset` file, which [makes a model](scripts.md). A `.luau` file is a helper of scripts |
| Setting | What a script lets one choose: a width, with or without armrests |
| Export | A GLB or an FBX written from a script |
| Part | A piece of the model that can be chosen: an object, a material, or a zone drawn by the user |
| Layer | A texture or a colour put over a material, with its strength and its mask |
| Variant | The differences from the model as it was opened, kept under a name |
| Look | What a part looks like, without the part, to be put on others |
| View | Where someone looks at any model from, kept under a name |
| Reference | A picture that a model is compared with, kept with where the model was looked at from |
| Project | The folder around the opened one that [holds what is kept](variants.md#the-root-of-the-project), or else its repository, or else the opened folder |
| Category | What a model is filed under: the name of its folder, unless it was changed |
| Limit | What the project says a model may be at most, or how its names are written |

## Where things are kept

| What | Where |
|---|---|
| Categories, sizes that are corrected, limits, materials left out of the checks, how textures look from close, modules | In the project: [`kassets.toml`](kassets-toml.md) |
| Variants, and the textures from elsewhere they wear | In the project, a file or a folder for each: [`kassets/variants/`, `kassets/textures/`](variants.md) |
| The places given by hand to the pieces of an assembly | In the project, beside its script: [`yard.placed.toml`](assemblies.md#places-given-by-hand) |
| Scripts, and what they export | In the project, where one puts them. A file for each export says [what it was made from](scripts.md#an-export-and-what-it-was-made-from): `kassets/exports/` |
| [What an engine reads](engine.md) of a project | In the project, `kassets/build/` or where `kassets.toml` says: it is made again, and Git keeps nothing of it |
| Views | In the project, a file for each: [`kassets/views/`](views.md) |
| Looks | In the project, a file for each: [`kassets/looks/`](looks.md) |
| References | In the project, a file and its picture for each: [`kassets/references/`](references.md) |
| The projects whose scripts may run | The user's state folder (XDG), never the project: [`kassets/trusted.toml`](scripts.md#the-list-of-the-trusted-projects) |
| Settings: the channel of updates, and whether the window looks for a new version as it starts (`look_at_start`) | The user's configuration folder (XDG): `kassets/settings.toml` |
| The last folder, the size of the window, whether its panel is closed, when a new version was last looked for, at start or by a hand, and what was found then (`version_looked_at`, `[version_found]`) | The user's state folder (XDG): `kassets/state.toml` |
| How each folder was left: its tabs, their cameras, the variant each model wore, its search, its list and what is unfolded in it | A file each beside it, in `kassets/folders/`, named by a hash of the path of the folder, which is written in it |
| The favourites of a folder | In the same file: they are personal |
| The trials that are not finished | A file for each model, and for each variant, in the user's state folder (XDG): [`kassets/trials/`](changes.md#where-a-trial-is-kept) |
| The texts of the scripts that are not saved | A file for each script, in the user's state folder (XDG): [`kassets/texts/`](scripts.md#a-text-that-is-not-saved) |
| The pictures of a look that was copied from inside a model | A folder for each texture, in the user's state folder (XDG): [`kassets/pictures/`](looks.md#the-pictures-that-are-inside-a-model) |
| Index and thumbnails, [the movements that were noted](movements.md#what-the-next-command-takes) and [the pieces that were made](broken.md#what-the-next-command-takes) | The user's cache folder (XDG): can be deleted at any time. See [what the next command takes](cli.md#what-the-next-command-takes) |
| The [entry in the menu](cli.md#the-entry-in-the-menu), and its icon | The user's data folder (XDG): `applications/kassets.desktop`, `icons/hicolor/scalable/apps/kassets.svg` |

[`ka remove`](cli.md#remove) takes away what is out of the projects, by the names that Kassets gives: a new
kind of file there is told to it too (`crates/kassets/src/remove.rs`).

Opening a folder writes nothing in it. The first file appears when something is kept.

A file is written beside, then put in its place: when the disk is full, or the program is killed, the one
that was there is whole. What the window keeps by itself is on the disk less than a second after the last
gesture. What the disk refuses of it waits in the memory, and is [tried again](window.md#what-is-tried-is-not-lost).
Nothing is ever made in the place of a project that is away.

### Older and later versions

**What a version wrote is read by all that follow.** `crates/kassets-core/tests/projects/` holds a small project
and the state of a user for each version that was published and counts, made by `tools/old-project.sh <version>`.
The tests read them all.

A variant, a look, a view, a reference, the record of an export, a trial, the places given by hand, a text that
is not saved and the list of the trusted projects have a `version`: `1` until now, but for [the text of places that are not
saved](scripts.md#a-text-that-is-not-saved).

- **It is raised when something known changes its meaning, and only then.** What is added has a name of its own: a
  Kassets that does not know it keeps it, so that going back a version loses nothing.
- **A file of a later version is said, with its name and `ka update`, and is left**: nothing of it is used, as what
  it says may mean something else, and neither a command nor the window writes over it, moves it or removes it. The
  other files are read.

`kassets.toml`, `settings.toml`, `state.toml` and the files of `folders/` have no version: what comes there is always
a new name. In these three last ones, a value that is not understood is as if it was not there.

## The description of a model

Every reader fills the same one, in `kassets-core`; the renderer, the command line and the window
know nothing else of a file.

- Metres, right-handed, Y up, the front towards +Z. The reader converts.
- A part is identified by the names from the root, with a rank among the same ones:
  `chair/frame/leg#2`. Names are neither unique nor always there.
- What cannot be read but leaves the rest right is a finding, shown with the model. What contradicts
  itself is an error that names the file and the place in it.
- What goes over a [limit of the project](kassets-toml.md#limits) is a finding too, and the only one that is
  an error: the model is shown all the same.
- A finding about a part or a material also names it as the model does, whatever the words of the file.
- The colours written on the corners of a mesh multiply the colour of the material, and their last number its
  opacity, where the material looks at it. Between two corners they are mixed. They are linear. A surface that
  has some and no material is under a white one, as glTF says. A mesh has one set of them: the others are said.
  In an FBX they are taken as sRGB, and written so: it does not say what they are, and Blender writes and reads
  them so unless it is told otherwise.
- A picture that a model does not name rightly is looked for by its name, never guessed:
  [`textures.md`](textures.md).

## The changes of a model

What is changed is data of its own, in `kassets-core`: the differences only, by the names of the
parts. The model is never copied nor modified. The renderer, the window and the command line read the
same one: see [`changes.md`](changes.md).

A zone is chosen on the shape of a mesh, by a click or a brush, and is a weight for each corner of its
triangles. It is kept with the changes as what was done, and found again on the model: see
[`zones.md`](zones.md). In the window, the model with its zones is another one for the card, made away from the
window from the one that was read.

Where a layer goes is told from the shape too: the distance of each place to the edges and to the
hollows, computed once for a model, and two formulas. See [`masks.md`](masks.md).

## Stack

- Rust 2024. Four crates: `kassets-core` (reading, model, variants, checks: no GPU, no window),
  `kassets-script` (runs a script in Luau, [closed in](closed-scripts.md)), `kassets-render` (wgpu)
  and `kassets` (command line and window). The core is tested without building the interface, nor
  Luau, which is C++.
- Window: GPUI, through [`gpui-design-system`](https://github.com/KristenJestin/gpui-design-system).
  That kit serves several applications: what goes into it is generic, and the 3D view and all that
  concerns assets stay here.
- Rendering: a neutral physically based one, written for Kassets. It does not imitate the shader of
  an engine.
- A colour is seen as it is in the material: in full light, a mid grey stays a mid grey. The light,
  the background and the tone curve are set together for that, and never change with the theme.
- Pictures are tested on CI with a driver that runs on the processor: see
  [`image-tests.md`](image-tests.md).
- FBX, GLB and glTF from the first version. `.blend` later, through an optional converter.
- Linux first.

## Not now

Scenes on a plan: the pieces of an assembly are placed by hand, and there is no plan of a level. The first engine adapter, for Unity, is a trial:
[`unity.md`](unity.md). What is decided for the engine adapters:

- **They are optional, and apart.** An adapter reads the files that Kassets exports, and holds no code of the crates.
  Nothing in Kassets needs one, nor knows an engine.
- **They are MIT**, when the rest is AGPL-3.0-only: see [`licence.md`](licence.md).
- **What does not need the engine is tested by CI.** Importing, importing again and pictures are tried by hand, when
  it is needed, in an editor without a window, on a small project made for it, with models of this repository only.
  No machine is linked to this public repository as a runner, and no licence of an engine is in the CI.
