# Broken and hostile files

Whatever its bytes, a model is read or refused in a bounded time and memory. An error names the file
and, when it is known, the place in it. The limits are far above any real model: one that is reached
means a file that is broken, or made to do harm.

## What bounds a reading

| What | Limit | How it was chosen |
|---|---|---|
| A file, the model or one it is made of | 1 GiB | The reader holds it in memory |
| Memory for what the model holds | 2 GiB, counted before it is asked for | 50 million triangles of a usual model |
| Memory of the FBX library, while it reads | The same again, and 1,000,000 allocations | It takes large pieces: a real file needs a few hundred |
| Values in the JSON of a glTF | 2,000,000 | A list of 100,000 objects needs about ten each. At worst 1.6 GiB once parsed, by estimate |
| Lists inside each other in that JSON | 128 | The one of the JSON library |
| `kassets.toml` | 8 MiB | Some hundred thousand rules. Parsed, it takes many times its size |
| A factor of [`[scale]`](kassets-toml.md#scale) | From 0.000001 to 1000000, and no part farther than a file may put it | A micrometre taken for a metre, or the contrary |
| Values inside each other in that file, and in those Kassets keeps for itself | 200 | Far more than any file has. The TOML library lets through some 6,000, under 80 names each: each is read with a stack of 64 MiB, of its own, so that a refused one ends nothing |
| Triangles shown | 50 million | A mesh counts each time it is used. A script [has less](closed-scripts.md#what-bounds-it) |
| The outlines of the [volumes](assemblies.md#points-pivots-what-comes-off-volumes) that are meshes | 1,000,000 triangles of shapes for a model, read or made by a script, and 2,000 edges for a shape | Their edges are sought in some 300 bytes a triangle for a moment, by estimate. Past them, a shape is outlined by the box around it. The copy of a mesh that a part draws and a volume is too is counted in the memory of the model |
| Objects inside each other | 1,000 | A skeleton goes to some tens |
| Time, for an FBX | 60 seconds | See below |
| Different findings | 100,000 | The rest is counted, not listed |
| Search for textures | 100,000 files, 16 folders deep, a million looks | See [textures](textures.md) |
| Textures of the opened folder | Those of the search | See [textures](textures.md). Only names are read |
| Names beside a texture from elsewhere | 100,000 | With more, it comes alone |
| Pixels of the pictures | The memory of a model again, for all of them, and 65,536 on a side | Known before one is decoded. A decoder may hold about three times that for a moment, by estimate. One larger than the graphics card takes is shown smaller |
| A texture put on a part | 1 GiB for each of its files, and the memory of a model for all those on one model together. 65,536 on a side | Known before one is decoded, and the smaller pictures of a layer count as the largest of its texture, whose size they are given. Two are read at once at most. One from elsewhere is read there, by its real path: whether it may be is asked before |
| A picture kept in the cache | 4 MiB for its file, and the one size that is written, known before it is decoded | See [thumbnails](thumbnails.md) |
| A [movement kept in the cache](movements.md#what-the-next-command-takes) | 16 MiB for its file, known from what was opened, without following a link nor waiting for a pipe, of the user, and a SHA-256 of all of it. Each path is in the project, or the entry is read no further, and what is not a plain file is never opened. Each count is read as long as there are bytes, nothing is asked for before. Each part is one of the model at rest, under the same path, in the order of the parts; as many moments as a noting makes at most, in their order, and 4 Mi places; each number is read by its bits and is finite | What a noting may make. A file of a path that is not whole, or of anything left at its end, is not there. All the entries together: 64 MiB and 20,000 files, of which a hinge takes about a kilobyte and a crank of 200 moments some tens; a movement that moves more than some four hundred thousand places is noted each time. Each file that the runs read is known by its place on the disk, its size and the dates of its content and of its last change, to the nanosecond, before and after it is read, and that last change comes before the script first ran: one that differs keeps nothing |
| [Pieces kept in the cache](broken.md#what-the-next-command-takes) | 256 MiB for its file, known from what was opened, and a SHA-256 of all of it. Each count is read as long as there are bytes, nothing is asked for before. Each number is read by its bits and is finite, the volume and the centre of a piece within what an f32 holds; an envelope has 255 corners at most; each corner of a face is one of its points and of its vertices, each contact one of the part, each mark one of the faces of its shape or that of the faces inside, with what each triangle inside is; no piece is without a bit, a bit without a face nor an envelope without a triangle, and a volume is more than 0. Why a part gives none is text of 4,096 bytes at most, not empty. What breaking it took is taken again from the limit of the parts that are broken together. Reading one takes some four times its file for a moment, by estimate, which that limit does not count: files of 256 MiB together at most are read at once, on all the threads, and a part that finds no room is broken | What a part may be broken into, some 100 MB by estimate. A file that is not whole, or of anything left at its end, is not there |
| Paths of the parts, in what `inspect` gives, with their [labels](assemblies.md#the-label) and the texts of [what a script is made of](assemblies.md#what-it-is-made-of) | 16 MiB | A name counts for each part under it |
| The text of the [changes](changes.md) of a model | 8 MiB, and 200 values inside each other | Some forty thousand changes. It may take a hundred times more once parsed, by estimate |
| The [settings of a script](scripts.md#settings-changes-and-variants) in that text | 1,000, and 100 letters for a name or a word | A script has no more. The others are said once, and stay in the file |
| Runs of a script to [try its settings](cli.md#validate) | 60 seconds and 10,000 for each script, after which the one that runs ends in its own time | The demo chair takes some seconds for its twenty |
| Runs of a script for the settings that share [its picture](one-picture.md#what-several-settings-share) | 16 settings and the script as written, each in the time of a run, 60 seconds together | Past them, nothing is laid, and it is said |
| The models of those runs, kept for [the distances and the pictures](one-picture.md#how-far-from-an-edge-and-a-hollow) of an export | 2 GiB, counted before each one is kept, with the pictures in the same 2 GiB | 17 runs of the demo chair hold some 23 MB. Past them, nothing is laid, and it is said |
| Runs of a script to note [a movement](movements.md#how-the-places-are-noted) | 1,000 moments, 60 seconds of runs added up and 4 Mi places of parts that are not at rest, 256 MiB, for each movement, each run in its own time. As many runs at once as there are cores to spare, 16 at most, and no more than 4 GiB over the heaviest run so far, as what it may hold says: the meshes of its model, what its shapes took of their budget, and the 256 MiB of its values, so fifteen light runs at once; four at first; the models that a build makes at once share the 4 GiB. Each run has the limits of a run. What the runs of the movements of a model keep for the others is let go past 4 Mi places, so some 600 MB while a movement is noted | A hinge takes 17 runs. Past them, the movement is refused, and it is said. The worst is a script that is light everywhere but in one wave, where each run takes all its limits: 256 MiB of values and 1 GiB of shapes, with their meshes again, for each of 16 runs at once, some 36 GiB. A machine with more threads may refuse a movement near its 60 seconds that another notes |
| Runs of the models that a script places, to note [their movements](assemblies.md#what-a-piece-put-by-hand-meets), when a hand put some pieces | 60 seconds for all of them, looked at before each movement: the one that is noted then has its own minute. What the scripts of a window make them wait is not counted | Past them, no other one is noted, and how many models are left is said. A build has no such end, as it writes all of them |
| What a script has [broken into pieces](broken.md#what-is-refused) | 2,000 cells for a part, all its shapes together, known before anything is made, 10,000 points for the outlines of a face, and the triangles and the memory of a run, 2,000,000 and 1 GiB, for all the parts of [an output](pieces.md#what-is-not-broken) together in a build, and for all those of the model in `inspect --pieces`, `render --broken` and the window, where what is kept from one asking to the next counts as if it was broken again. For a moment as much again: a part that goes past it is tried alone, and eight at most are found too heavy so; what was broken ahead for the parts after one that is broken again where it is counted is let go past what is left. A picture shows 10,000,000 triangles of pieces, those of a part each time it is there, counted after each part. Whoever asks for it can stop it within a second, inside a part too | 300 cells are usual. A loop can place thousands of parts that cost twelve triangles each, and far more once broken |
| Looks at the pieces of the parts of [several shapes](broken.md#several-shapes), to part those that go into each other, then to [count once](broken.md#several-shapes) what their bits share | 2,000 million, for all the parts of an output together in a build, and for all those of the model in `inspect --pieces`, `render --broken` and the window, as for the triangles above. A part that goes past them alone is said as one that cannot be broken, and the others are broken. What their bits share takes what is left, and about a million for one slab of columns, whose crossings are held together: some tens of megabytes. A piece past either is not refused: its volume is kept between the largest of its shapes and its envelope. A stop is heard at each bit and each slab | A look is a corner of an envelope against a plane, or two boxes, and an envelope that is made again takes 50 for each two of its corners, by estimate: a count, the same on any machine. Each two pieces whose boxes meet are clipped by each other, so shapes at one place take the square of their number: 2,000 rods of 70 sides there would take some 200,000 million. By a count made by hand, a wall of 2,000 bricks takes 3 to 9 million, or 21 when they are sunk in each other, and 300 crates of 19 boards in 340 pieces each, some 400 million, twice or three times when pieces are joined. A triangle over a column is a look of what is shared: 300 parts of 20 boxes through each other take some 50 to 500 million of them, by estimate |
| Runs of a script to look for [a part that sleeps](scripts.md#a-part-that-sleeps) | 20 for one text of the script, each in the time of a run | A few variants need one or two. Past them, nothing is said of the part |
| The [zones](zones.md) of a model | 64 of them, 1,000 steps and 20,000 places for each, 400 million looks, 16 million faces of the objects they are on, each time counted, and 4 million triangles of their own | A look takes some nanoseconds, by estimate, and a face some twelve bytes twice. One past them is left out and said. Nothing of it is dropped from the file |
| The [masks](masks.md) of a model | 4 million triangles, and a number of looks and of lines that follows them | Some hundreds of bytes for each while they are made, by estimate. Past the first, the model has none |
| Looks at the faces of a model to find [those that share a plane](cli.md#what-shares-a-plane) | 4 million triangles, 50 million looks with 400 more for each triangle, twice, and a million places | Some 250 looks for each triangle of two flat grounds cut finely, by a count on smaller ones. Past the first it is said that they are not looked for, past the others a conflict may be missed. In the window, what is [known of two parts](design.md) counts as if they were compared. Two parts whose boxes meet are compared, so a heap takes the square of its parts: a conflict may be missed past about a thousand crates that are all in the box of each other, by estimate |
| Looks at the faces of a model to find [the pieces that touch nothing](kassets-toml.md#pieces-that-touch-nothing), when the project asks, then at those of each object of an assembly among them | 4 million triangles, 50,000 pieces, 2 million pairs of parts whose boxes meet, as many pairs of bits that wait to be measured for two pieces, and 20 million looks with 400 more for each triangle, for both | A look is a box, or two triangles. The pairs of parts take some 170 MB at the most, by estimate: a heap of two thousand parts that are all in the box of each other has as many. Two pieces side by side need few: what is not nearer than the nearest found is not opened. On CI, without optimisation, a hundred thousand pieces are refused in 1.1 s and two pieces of 80,000 triangles side by side are looked at in 0.8 s. Past them it is said that it is not looked at |
| Looks at the triangles that [the fixings](fixings.md#how-far-a-part-may-be) hold, to find how far each is, then at the pieces that carry them | 20 million looks with 400 more for each triangle of what they hold, where a mesh that is there several times counts once: for all those that one model says, each model that is placed having its own, as an output in a build. As many again for the pieces, for an output in a build and for the whole model in `inspect --pieces` | A look is a box or a triangle, and is counted: the answer goes neither by the order of the fixings nor by the machine. A tree of boxes spares most of them, but not in a thousand shapes at one place. Past them a build is refused, with how many fixings there are; `ka validate` and `ka inspect` say that they are not looked at, and go on with those of the other models. Occurrences of one model are measured once. All that is really measured, for a model that is refused too, has 2,000 million looks together, which only `ka validate` and `ka inspect` of many models can reach: a build has them one by one |
| The trees of boxes for those looks | None of their own: one for each mesh in each size, and for what a variant leaves of it, each asked for by a part. So 10,000,000 triangles at most, those that a script may show | They are not among the looks above, nor are those of the pieces: copies of one stone, each with its size and its turn, would take them all. Some 22 looks and 100 bytes a triangle, by estimate: 1 GB at worst, which the memory of the model does not count. For a moment, some 60 bytes more a triangle of one mesh, to know what is closed |
| The names of what the fixings hold | 64 MiB in the description of an output, 16 MiB in what `inspect` and `validate` say of a model, counted before they are kept. A sentence has 200 letters of a name, and no more of it is copied | Many fixings may name a part under a long name of a file. Past them a build is refused, and the commands say that the fixings are not looked at |
| Looks at the pieces of the parts that break, to find [what rests](pieces.md#what-rests-on-another-part) on what | 50 million, and 1,000 more for each triangle of the envelopes of those of an output, what it places included, 2,000 million at most. Past them the build stops, with the two parts whose pieces are the most often near each other. A stop is heard at each piece | A look is two boxes, or a corner of an envelope against a plane, as for [several shapes](broken.md#several-shapes). The boxes are sorted along X, only two pieces of two parts within 1 mm are clipped, and an envelope is made once, when it is near another one: a wall of courses takes some millions, by estimate, and a thousand parts at one place go past it. A row is kept for each two pieces that touch, far fewer than the looks |
| Looks at the faces of a model to find [what a piece put by hand meets](assemblies.md#what-a-piece-put-by-hand-meets), when there are some | 4 million triangles of what is near them, 50 million looks with 400 more for each of those triangles, and 100 names that are `meant` for nothing | How many of the pieces were looked at is said, at rest and on the way of what moves, and nothing of the others |
| Looks at the objects of a model to find [those that are the same](same.md) | So many for the model, with some more for each triangle, and 1.5 million triangles for an object | What was not compared is not said to be the same |
| Files of the [variants](variants.md) that are listed | 100,000 entries of their folder, 64 KiB of each | The search for textures sees as many. The name and the model are in the first lines |
| The [records of the exports](scripts.md#an-export-and-what-it-was-made-from) | 1 MiB each, 64 MiB in all, 100,000 entries of their folder | Some ten thousand sources in one. Past the others, nothing is exported in the project: which file is whose would not be known. No path of a record leads out of the project, but into [the folder of the models](kassets-toml.md#export) that it names |
| Files of the [views](views.md) | 100,000 entries of their folder, and less than 64 KiB for each | A view takes some hundred bytes |
| Files of the [looks](looks.md), and one that is pasted | 100,000 entries of their folder, and less than 64 KiB for each | A look of many layers takes some thousand bytes. A text of the clipboard that is not one is not said. The pictures of a look that is copied are written in the state folder of the user, never in the project |
| Files of the [references](references.md) | 100,000 entries of their folder, and less than 64 KiB for each | A reference takes some hundred bytes |
| The picture of a reference | 1 GiB for its file, the memory of a model for its pixels, 65,536 on a side | Those of a texture, known before it is decoded. A WebP that says a piece is larger than its file is refused before that memory is asked for |
| A [variant](variants.md) that is opened | 8 MiB | The one of the changes |
| The [variants that a script places](assemblies.md#what-it-is-made-of) | 100, those that are [tried](assemblies.md#other-settings-tried-on-one) with them, with 1,000 pictures, and 2,000,000 changes, and parts with their layers, in all | A run opens each once, and every look at the model goes through what they change |
| The [files that a script places](assemblies.md#with-settings-a-variant-or-a-file) | 100 in a run. Each is read once, by the readers above, with the memory and the triangles that are left to the run, and counted there; an FBX with the time that is left too, in a thread that is left to itself past it and counted with the scripts that are. Their parts, their names and their pictures count as those of the script | A script chooses them: several files, or one placed many times, do not go round the limits of one run |
| The [places that a hand gave](assemblies.md#places-given-by-hand) to the pieces of a model | 1 MiB and 10,000 pieces for a text, with the 200 values inside each other and the thread of its own of the changes, and 1,000 settings for a piece. What does not go is said 100 times for a text, then counted. The memory of the run counts what is kept of it, and not the reading: it may take a hundred times its size for a moment, by estimate, which is given back before the next text is read. The models that it puts down are among the 100 scripts and the 100 files of the run | A yard has some hundreds. A number that is not one, or that is farther than 1,000 km, leaves its table out |
| Models read to find [one that moved](variants.md#a-model-that-is-not-there-any-more) | Those of the same size. 1 GiB in all for a variant that does not say it | A large project is not read whole for one model |
| The names of [a part that is gone](changes.md#a-part-that-is-gone) | 1,000 steps of a path, 16 words of a name, 4 likely parts | They are found in sorted names, never by comparing each with each |
| What an [export](scripts.md#a-model-with-its-changes) makes: the pictures, and the shapes written twice | 2 GiB, counted before it is asked for | The one of a reading. A picture that needs more is said and left out. 16k by 16k passes without transparency |
| The [signs](scripts.md#a-sign) of a script | 1,000 in a run, an image of 8,192 pixels on a side, of which only the start is read, and 18 triangles for each face that an outline crosses, counted before | A crate has a few. Each is a material of its own |
| The [one picture](one-picture.md) that a script asks for | 65,536 rectangles with texels of their own, 8,192 texels on a side, and 400 million looks to count those on a triangle. Its islands come from the triangles of a run | Laying one looks at some 4,096 columns of 4 texels: so many make some 270 million looks. Past the first two, the picture is not laid, and it is said. Past the last, its share is not said |
| Its [distances](one-picture.md#how-far-from-an-edge-and-a-hollow) | Those of the masks of each setting, 67 million texels painted for all their parts, counted before, and 400 million looks to find the triangle of each texel. To cut an island that goes over itself, a byte for each of its texels in its four last pieces | A part whose distances are those of another one is painted all the same, to be compared. Past them the picture is not painted, and it is said |
| What [one picture](one-picture.md#what-is-painted) paints | The memory of an export, counted before: 16 bytes a texel for its pictures, which are let go one by one as their files are made; each picture of a material, 4 bytes a pixel, its file and what its decoder gives as it is read; and the levels above its first, a third of its pixels in 16 bytes each, once for a colour and once for the rest | 8192 x 8192 texels take 1 GiB, and a picture of a material of 8192 x 8192 some 600 MB. Past them the export is refused, with the name of the picture. One that is missing or cannot be read is said, and its material is painted without it. So is the image of a sign, read as they are |
| The parts that are changed, in an export | 2,000,000 triangles written again, counted before they are copied | What a script may make. A few numbers can ask for as many meshes as there are parts, and an FBX takes some four hundred bytes for a triangle while it is written, by estimate |
| A model that is numbered, a texture that is copied | None: they are read 64 KiB at a time | They are the user's own files, chosen by them |
| The list of the [trusted projects](scripts.md#the-list-of-the-trusted-projects) | 1 MiB | Some ten thousand projects. Past it, nobody is trusted |
| What is read of a file of a [trial](changes.md#where-a-trial-is-kept) to list its model and its variant | 64 KiB | Far more than the longest path. A kibibyte is enough for most |

`Limits` holds those that a caller can change.

A script has its own limits, and its own doors: see [how it is closed in](closed-scripts.md).

## FBX

The library that reads FBX is written in C. It checks the bounds of what it reads and takes its
memory through a counter. What it gives is checked again before it is used. Its version is exact:
read the options of `fbx/mod.rs` again before changing it.

It is built with `UFBX_ENABLE_ERROR_STACK` (`.cargo/config.toml`), to say which check failed and where.
It does not see that a text file ends inside a block: Kassets checks it.

What a mesh gives to its corners is mended or refused:

| What | In a glTF | In an FBX |
|---|---|---|
| Fewer values than the corners ask for | An error | The normals are turned up, the coordinates are 0, the colours are white. It is said |
| More | An error | The others are left |
| A value that is not a number | The same as those that are missing in an FBX, and said | The same |
| A colour under 0 or above 1 | Brought back to 0 or 1, and said | The same |

A few of its loops grow with the square of a list, so a file of a megabyte could keep it for hours,
and it cannot be stopped from outside. It works in a thread of its own. After 60 seconds the file is
refused and the thread is left to itself: the command ends, and the thread with it; the window keeps
a busy thread until that work ends or the window closes.

## Panics

A panic is a bug, and no file should cause one. The published binary unwinds, as a build of
development does: a panic in a thread ends that thread, and `join` gives an error. The window reads
in another thread and has to turn that into an error on the screen. A fault in the C library would
stop the program: that is what the fuzzing looks for.

## Fuzzing

Started by hand, on CI. It starts from the small files of the tests and from the demo chair:

```
gh workflow run try --ref <branch> -f action=fuzz -f format=all -f minutes=5
```

`-f format=script` runs made-up scripts, from those of the tests of `kassets-script`, and breaks the parts that their
matters break. `-f format=changes` reads made-up [changes](changes.md), writes them, and reads them back, and reads the
same texts as [places given by hand](assemblies.md#places-given-by-hand). `-f format=references` reads made-up PNG, JPEG
and WebP, and the files of the
[references](references.md). `-f format=kept` reads what a [movement kept](movements.md#what-the-next-command-takes)
in the cache of the user holds past the sum of its entry, from nothing: what is read is written back to the byte, and
plays. `-f format=pieces` takes made-up
[pieces kept in the cache](broken.md#what-the-next-command-takes) for a wall, made up whole, cut, or as changes to an
entry that a real break kept, then draws them and looks at them as a command does.

A change to a reader is fuzzed in its formats: `fbx`, `glb` and `gltf`. `read.rs` then checks what the window
relies on, such as a list that has a value for each vertex, or a colour from 0 to 1.

The Rust code, the C library and Luau are watched by AddressSanitizer. A file that fails is printed in
the log in base64, when it is small. It becomes a test, under a name that says what is wrong, before
the fix.
