# Unity

**A trial.** The package for Unity reads a build of Kassets and makes native files of it. **Nothing is written when
something would be lost**: [the check](#the-check-before-anything-is-written) comes first, and the generated folder
[is closed](#the-generated-folder-is-closed) to the editor. An export that is stopped
[is put back](#an-export-that-is-stopped). Until the whole is tried on real models, export on a project that Git holds,
and look at the diff.

It follows [the contract of #394](https://github.com/Krinest/kassets/issues/394): **Kassets computes the shapes and
the places, the package makes the files of the engine, and what is built holds nothing of Kassets**, but
[the pieces of what breaks, what holds them](#the-pieces-of-what-is-broken), [the matters](#what-a-part-is-made-of) and [the ropes](#the-ropes) for a game that asks for them.

## Install and use

In Unity 6000.7 or later: **Window › Package Manager › + › Install package from git URL**, then
`https://github.com/Krinest/kassets.git?path=adapters/unity`. It is for the editor only, under
[MIT](licence.md#the-adapters-for-engines), and never starts Kassets. A game that breaks things, or
whose ropes sway, [installs a second one](#the-pieces-of-what-is-broken).

1. **`ka export --all --engine`**, in the project of Kassets, writes [the build](engine.md), by default in its
   `kassets/build`. Git does not keep it: each clone makes its own.
2. **Edit › Project Settings › Kassets** says where it is, from the root of the project of Unity (`kassets/build` by
   default, when [both projects are one folder](#the-two-projects)), where the generated files go (`Assets/Kassets`) and
   where new variants go (`Assets/Prefabs`). The settings are in `ProjectSettings/KassetsSettings.asset`, in Git with the project.
3. **Tools › Kassets › Export the build**. The Console says what was written, or why nothing was exported.
   **Tools › Kassets › Check the build** says what the export would find, and writes nothing.
4. Without a window, the same code:

   ```text
   Unity -batchmode -nographics -projectPath . -executeMethod Kassets.Export.FromCommandLine
   Unity -batchmode -nographics -projectPath . -executeMethod Kassets.Export.CheckFromCommandLine
   ```

   The code of the export is 0 when all went well, 1 when the build, the project, the check or an earlier export that
   is not put back stops it, 2 for anything else. That of the check alone:

   | Code | The check |
   |---|---|
   | 0 | Has nothing to say. Before a first export, says how many outputs, materials and pictures it would make |
   | 3 | Says something, and nothing stops the export |
   | 1 | Stops the export, or the export would ask something: without a window nobody answers, and it stops |
   | 2 | Could not run: the Console says why |

   **`-kassetsYes`**, given to Unity with either of them, says yes to [what is asked](#the-check-before-anything-is-written).
   Read what the check says first: what the project added on a variant does not follow by itself.

   From a script of the editor: `Kassets.Export.Run(Kassets.Settings.instance.Folders)`, and
   `Kassets.Export.Check(…)`, whose `Stops`, `Said`, `Asked` and `Going`, the pieces of what breaks, the fixings and the ropes that go, are the lines, and `First` what a first export would make, `null` after one. `Run` takes a second argument, which is given the question
   and gives the answer: `Run(folders, question => true)`.

### The two projects

**The project of Kassets is better in a folder of its own**, beside that of Unity or in it, outside `Assets`, with a
[`kassets.toml`](kassets-toml.md), which makes it [a root](variants.md#the-root-of-the-project): `models/` in the project of
Unity, and `models/kassets/build` in the settings. When both are one folder, Kassets lists the models that the package made
in the generated folder as others of the project: each output is there twice, its script and its FBX.

**One build for each project of Unity.** The ids say nothing of the project of Kassets they come from: two builds that
both have a `lamp` or a `steel` would change each other's files, even with two generated folders.

The project keeps its assets as text (**Edit › Project Settings › Editor › Asset Serialization: Force Text**, the
default): the package writes the ids of its objects in the text of its files, and stops otherwise.

## The two files

For each output of the build, one model, one base and one variant:

| File | Whose | At each export |
|---|---|---|
| `<generated>/Models/<name>.fbx` | Kassets | Copied when its bytes change. The importer makes no material of it, and [plays its clips as they are written](#movements-points-and-volumes) |
| `<generated>/Pictures/<name>.png` | Kassets | Copied when its bytes change: the same file, the same `guid`. Only those that a material reads as its colour, normal or emission |
| `<generated>/Pictures/<material> metal.png` | Kassets | [Made by Unity](#the-metal-the-roughness-and-the-occlusion) for a material that has an `orm` picture, again only when what it is made from changes |
| `<generated>/Materials/<name>.mat` | Kassets | Made from the description, changed only where it changed. One that nothing but [the pieces](#the-pieces-of-what-is-broken) wears, that of their inside, only with the second package |
| `<generated>/Pieces/<name>.asset` | Kassets | Only for an output that has [pieces](#the-pieces-of-what-is-broken), [matters](#what-a-part-is-made-of), [fixings](#what-holds-two-parts) or [ropes](#the-ropes), with the second package: written when they change |
| `<generated>/Bases/<name>.base.prefab`, **the base** | Kassets | Opened with `PrefabUtility.LoadPrefabContents`, changed in place, saved only when something changed |
| `<variants>/<name>.prefab`, **the variant** | The project | **Made once, right after the first base, empty. Never written again, never made a second time, never taken away** |

The base and all that is in the generated folder are Kassets's: nobody else changes them, [the editor
neither](#the-generated-folder-is-closed). Each of these files holds [its fingerprint](#the-fingerprints), and that of
its `.meta`.

- **The base is a native prefab**, not a variant of the model: its objects refer to the meshes of the FBX and to the
  materials of the package. A part is an object with its mesh, a point or a volume an empty object, each with its name
  and its place, and [a volume for collisions](#movements-points-and-volumes) has a collider. No component of the
  package is on any object, but one on the root of an output that has [pieces](#the-pieces-of-what-is-broken), [matters](#what-a-part-is-made-of), [fixings](#what-holds-two-parts) or [ropes](#the-ropes).
- **An assembly places variants.** The base of a yard holds an instance of the variant of the lamp for each lamp, at
  its place, in the order of the build; a place holds the variants of its yards, which hold their lamps. What the
  project puts on the variant of the lamp is on every lamp, in every yard, but [in a mirror](engine.md#in-a-mirror).
- **A lamp that is placed in a mirror is another output**, `parts/lamp~mirrored`, unless nothing tells the two apart. So it
  has a variant of its own: a light that the project puts on the variant of the lamp is not on it, and nothing says so.
  Put what both need in a prefab of the project, and that prefab on each of the two variants.
- **The variant is the project's.** Components, children, other values go there, or in a variant of it, or in a scene.
  It can be moved and renamed: it is found by its `guid`.
- **A name taken by another output** gives the next one a suffix, `lamp 2`, which stays: every file is found again by
  its `guid`, never by its name. A name is taken whatever its case, since many disks hold only one of `Steel` and
  `steel`. One that a system refuses, or that Unity passes over, is changed: `CON`, `.lamp`, more than 200 bytes.

## What is kept, and how

**Every `guid` and every `fileID` that the package makes is derived from an identity** (`Ids.cs`): the `guid` of a
file from the identity of its output, material or picture, the `fileID` of an object from that of its node. So:

- an object keeps its `fileID` when it is renamed, moved, or when another is put before it, since its identity stays;
- two people who each export the same new model on their branch make the same files, to the byte, and Git merges
  nothing;
- a generated file that was lost comes back with its links, the variants and the scenes find it again. **A base that was
  lost is made again for the variant that is there**, which is not written; a second one is never made.

The `.meta` of each base keeps, in its `userData`, the identity of its output, the `guid` of its variant, and the
`fileID` of the object of each identity. That is what finds an object again; the derived ids are what makes two
clones agree, and what finds an object that the record misses after a merge.

A base that has its derived `guid` and no record any more stops the export, which names it. Put its `.meta` back from
Git, or take that base away with its `.meta`: it is made again with the same ids, and its variant is kept.

**The same build again writes no file, not even a `.meta`.** Each file is compared before it is written, each value of
a material and of an object before it is set. Every write goes through one class, `Disk`, which lists them.

### After a merge

Two bases of one output can still meet: two branches each made it, under two names because one of the names was taken
on one of them. Both have the same `guid`, and so have their two variants; Unity gives another to one of the bases and
to one of the variants, not always those of one pair. The export then **stops, names both, and writes nothing**:

1. Close Unity.
2. Keep one base, and the variant that has the work of the project. Take the other base and the other variant away, with
   their `.meta`.
3. Put the `.meta` of the two that are kept back from Git, as the branches had them. Everything refers to the `guid`
   that is there, whichever files Unity gave another.
4. Open Unity, and export again. A base that is left with another `guid` than its own is named, and stops the export.

**Two variants under one base are not seen**: one branch moved the variant that both have, and the merge keeps it at its
two places. Unity gives one of them another `guid`, and it is then a prefab of the project like any other. After a
merge, look for a variant that is there twice, and settle it in the same way.

**A file of the generated folder that Git merged from two branches** is not as Kassets wrote it: the export stops, and
names it. Look at the diff, then [accept it](#the-fingerprints), or put one side back.

A `.meta` of a base in conflict has two records: keep one whole. What it misses is found by its derived id, when the build
still has it. **An object that one branch took away, and that the merge of the prefab kept, is not seen**: without a record
nor a node of the build, it is taken for one that the project added. Look for it in the base, and take it away by hand.

A variant that was made and is not there any more stops the export too: it is never made a second time. Put it back
from Git, or take its base away with it to start that output again.

## The check before anything is written

**An export first looks at all it would change, and writes nothing, in any file, when something would be lost.** It
reads the build, looks at the project, and gathers every finding before the first write: one stop does not hide another,
and the Console has them all, one line each, with the asset, the piece that it is about, and what to do, then what
would have been asked. An occurrence of an output that stops is not looked at; the other pieces of its assembly are.
Unity first reads again what changed on the disk, by Git or by another program.

| Found | The export |
|---|---|
| A variant that is not there any more, whose base is another, or that Unity cannot read | **Stops** |
| The folder of the variants in the generated folder, or the same | **Refused**: give it a folder of its own in **Project Settings › Kassets** |
| A piece that the build takes away, or makes again, and that carries something added, is changed on a variant or in a scene, or is referred to by any asset, a `ScriptableObject` too | **Stops**, and names where: in a scene, the object too, or the closest one that has a name. The scene is read, not opened. A piece that only has another name keeps all that when its script gives it [the identity it had](assemblies.md#the-identity). A piece that the project took away there as well stops nothing, nor what is left there of the changes it made to it before |
| A part that has no mesh any more | **Stops** what refers to its `MeshFilter` or its `MeshRenderer`, which go, as for a piece that goes. What refers to its object stays |
| A mesh of a model that changes, that no node of the build reaches any more: renamed, or gone | **Stops** what refers to it, a `MeshCollider` too. Unity derives the id of a mesh from its name: one that keeps its name keeps its id, whatever its shape |
| A clip of a model that changes, whose movement the build no longer has: renamed, or gone | **Stops** what refers to it, an Animator Controller too. Its id is derived from its name, as that of a mesh |
| A collider of a volume that is no longer for collisions, or whose shape is now of the other kind | **Stops** what refers to it, or changes it on a variant, as for a piece that goes. So does a variant that took it away, when the shape is of the other kind: it would have one again. What refers to its object stays |
| An output that draws nothing any more, and has no model | **Stops** what refers to a mesh or a clip of its old model, as for one that goes. That model is said to stay, until it is taken away by hand |
| A material that a variant or a scene puts on a part, when the script changes what is at its rank in the list of the materials | Said: Unity keeps it by its rank, which may be another surface now, or none. One more at the end of the list moves nothing |
| A volume for collisions whose box the script changes while a variant gives it a size or a centre of its own, or that gets its collider while the project had put one on it | Said, and the export goes on |
| A base that is not there while its variant is | **Stops** what its variant, or any file, holds of an object that the build no longer has: the base is made again without it. Such an object is told by the `guid` of the base and a `fileID` that no identity of the build gives |
| A file of the generated folder, or its `.meta`, that is [not as Kassets wrote it](#the-fingerprints) | **Stops** |
| A file of the generated folder that Kassets did not make | **Stops**: move it out of the folder, with its `.meta`. Accept leaves it as it is |
| A base without its record, with another `guid`, two bases of one output, an identity given twice in the build | **Stops**, as before |
| A scene or a prefab open in the editor, or an asset of `Assets/`, whose changes are not saved, when a piece goes | **Stops**: what is in memory is not on the disk, where the check looks. Save it, or let the changes go. A scene that has no file yet is not looked at |
| A place that a variant or a scene changes, when the script moves that piece on the same axis, or turns it too | Said: that change is not seen there. Unity keeps each axis by itself: a height that is changed there hides nothing of a move aside |
| An object that the project added under a piece, a light or a collider of its own, when the script moves the shape in that piece, or gives it another size | Said, with its name: what is added follows the place of the piece, not a shape that goes elsewhere in it. In a script, a part that is itself moved, `ka.part(…):move(…)`, takes with it what is under it |
| A collider added on the variant, on a piece whose shape the script moves or resizes | Said: it keeps its size. Only the variant is looked at. A `MeshCollider` of a mesh of the model follows it, and is not said |
| A base whose output is not in the build | Said. It stays, with its variant. The build may be of some scripts only: `ka export --all --engine` builds all |
| A material or a picture of the package that is not in the build | Said, with the files that refer to it. Its file stays, and they do not follow the script: put the new one there. When nothing refers to it, it can be taken away by hand, with its `.meta`. A material whose script gives it [the `id` it had](assemblies.md#the-identity) keeps its file when it is renamed |
| A piece that places another output now, because two configurations parted or became one | **Asked, once**: both variants are named, with what the project added on the one of before, which is not on the new one. **The variant of before stays**, and is not written |
| Pieces of a part that breaks, [a fixing](#what-holds-two-parts), or [a rope](#the-ropes) or what it is tied to, which the build has no more | **Asked, once**, [with the reason](#the-pieces-of-what-is-broken). When the output has others left, its file is written without them. Else the component that names them goes, which **stops** what refers to it, and their file stays, and is said |
| A part that breaks into other pieces than before | Said: the numbers that a game saved of its pieces are of the ones before |
| A fixing of the script that does not hold | Said at each export, with its reason: the game does not have it |
| A fixing that names a piece of another build | **Stops**, for all of them: [what was there stays](#what-holds-two-parts) |

- **A piece is known by its identity**, which is the path of its identities in the build: two pieces of one name under
  two holders are two, and a piece put under another holder is one that goes and one that comes.
- What is asked is a dialog with a window. Without one, nobody answers: the export stops, with the code 1. Export once
  from the editor, which asks; the next export has nothing to ask.
- What is only known once a model is imported, a mesh that is not in it, is said during the export, which is
  [put back](#an-export-that-is-stopped).

**What refers to a piece is looked for only when a piece goes, moves or changes, or a base is not there**, in one
reading of every file of `Assets/` that Unity keeps as text: the prefabs that hold the base, as deep as they go, then every scene, prefab
and asset that names one of them. For a base that is not there, only the files that name it are read: what holds its
variant is not seen. With a window, a bar says how far it is, and the search can be stopped: nothing is then written. It does
not see:

- an asset that Unity keeps as binary, or one outside `Assets/`, in a package;
- a reference made by a path or a name in a string, by Addressables or by code, and what a scene that was never saved
  holds.

## The fingerprints

The `userData` of the `.meta` of each file of the generated folder holds two SHA-256: that of the file, and that of its
`.meta` without its `userData`, which cannot hold its own. The `\r\n` that Git may give on another system are taken as
`\n`, but in [the pieces](#the-pieces-of-what-is-broken), which are in binary: there, a byte that Git took out is
seen. They are written once the export has written the file, and Unity its `.meta`; a file that Unity only reads, or
saves again as it was, keeps them, in two clones too. A file of the package found elsewhere by its `guid` has them too.
A folder has none.

**A file that Unity alone wrote again**, after an update of Unity, of URP or of the package, is told as changed: the
export stops, and says to put it back from Git, or to take it away with its `.meta`, so that the export makes it again
with the same `guid`. When the diff shows that only Unity changed it, **Tools › Kassets › Accept the generated files as
they are** takes each file of the package as it is now, and writes its fingerprints again
(`Kassets.Export.Accept(…)` from a script). It is the only way to take a changed file as it is. What was changed by hand
in such a file may then be written over by the next export. A file that Kassets did not make, whose `guid` is none of the
build and whose `.meta` holds nothing of the package, is left as it is: move it out of the folder.

The export, the check and Accept first have Unity read again what changed on the disk: the fingerprints are compared with
the files as they are. A file of the package that is changed in memory and not saved, by a script or by URP, is read
again from the disk before the export uses it: what somebody else put in memory is never written.

## The generated folder is closed

The generated folder of the settings is closed in the editor: nothing in it is edited, saved, moved or taken away, by
somebody or by Unity itself, such as URP that writes a material again. The Console says it, once for each file. An
export and a recovery open it while they run; an editor that is killed in the middle of an export has it closed again
as it starts. The folder may be moved or taken away whole, which is how it is moved: say its new place in
**Project Settings › Kassets**. A file of the package moved out of it is no longer closed. The variants are the
project's, and a scene that holds them is saved as any other.

## An export that is stopped

An export that is stopped, by an error, by a disk that is full or with the editor, leaves the project as it was: at
once after an error, which is then said, or when the editor starts again. It puts the files back, then Unity reads
them again. When `Library` was taken away, or when scripts are to be compiled, Unity first imports the files as the
export left them: the package is not there before.

**Before each file is touched**, `Kassets/Recovery`, at the root of the project of Unity, has a copy of it and a line in
its journal: its path, the SHA-256 of its bytes or that it was not there, and the time. After, another line says what
the export left. The files are told by steps: the pictures, the models, each output, the fingerprints. Each file is
told once in its step, the lines that are told at once go to the disk together, and the end of the step is said once
every file of it is on the disk. A write that comes more than ten seconds after the last line of its step ends that
step first, and begins another. The last line says that the export went to its end: from there on, nothing is put back, even when
another program holds the journal, which the next export then takes away. The folder is beside `Assets` and not in `Library`, which may be taken away. It holds a `.gitignore`,
so Git keeps nothing of it, and it is taken away when the export ends well. Only what the package made in it is ever
taken away: `journal`, the copies, `1.before` and those that follow, and that `.gitignore`. What somebody put there
stays, and the folder with it.

| The file is | The recovery |
|---|---|
| As it was before | Leaves it |
| As the export left it | Puts it back, or takes it away when it was not there. **A file that Git put there since with the very bytes of the export is the same**: take `Kassets/Recovery` away before such a checkout |
| Another, and the export was stopped in the middle of its step | Puts it back **when it was written between its line of the journal and a minute after the last one**. At another time, somebody may have written it: as below. A new `.meta` goes with its new file, whatever its time: Unity makes it when it starts |
| Another | **Does not touch it, names it, and stops there**: Git, or somebody, changed it since. A new folder that holds something else is the same |

When it cannot put everything back, **no export starts**: the Console names the files, and without a window the code is
1. **The copies in `Kassets/Recovery` are the only ones of what was not committed**: the Console says which one is of which
file. Look at them before you take the folder away. Two ways out:

- put the files back from Git, and take `Kassets/Recovery` away;
- take `Kassets/Recovery` away, to keep what is there.

A file that is put back by hand as it was before the export lets the recovery go on, at the next start, at the next
export, or as soon as Unity loads the scripts again, in the middle of the work too. A recovery that is stopped starts
again in the same way. A journal that a later version wrote is left as it is, and named.

**What it costs**: a copy of each file that is about to change with its `.meta`, once, never of the whole folder; each
copy and each file that is written is flushed to the disk, once in each step, the lines of one call at once, and each
file that is written is read again. An export that changes nothing makes no journal.

The models and the pictures that are copied from the build are written together, then imported together, 100 or 64 MB at
a time, so that none waits for a minute without a line in the journal: a new one
first with the `.meta` that Unity makes, then once more with its `guid` and the settings of the package in it. The
fingerprints are written in the `.meta` of every file, then imported together. The bases and the variants are saved
one after the other: each save is read by the next, Unity's ids by the text that is rewritten, a base by its variant,
a variant by what places it.

What it does not do:

- **What a script of the project writes during an import** (an `AssetPostprocessor`) is not in the journal. Neither is
  the `.meta` that Unity gives to a file of somebody that had none.
- Only what is under `Assets/` or `ProjectSettings/`, without a link on its way, is put back. The export stops before it
  writes anywhere else: a generated folder that is a link is refused, and so is a base that was moved to `Packages/`.
- **A file that is read-only stops the export**, which names it, a `.meta` that would not change too: the package does
  not take that mark away. With Perforce, check the files out first.
- `Kassets` or `Kassets/Recovery` that is a link is refused, by the recovery and by the export.
- What somebody writes in a file while the export is writing it is lost.
- **To be tried on Windows**: a project kept in OneDrive, whose files may be taken for links, and an editor that is killed
  while the recovery puts a file back, which may then have to be moved back by hand from its copy.
- When the recovery is stopped by a file, URP may write a new material again meanwhile: the recovery may then ask for it.
- When the power is cut, the file that was being written may not be whole, nor have its time: the recovery may then have
  to ask.

## What it reads

The build of [#579](https://github.com/Krinest/kassets/issues/579), version 1: `index.json`, then a file for each
output, in the order of `index.json`, each after what it places. A version that is not known is refused, a field that
is not known is passed over. A build whose index says `"unfinished": true` was stopped: export it again from Kassets.
Without an `index.json`, no build was made there, or not on this computer: run `ka export --all --engine`.

What is wrong in it is told before anything is written, but for a mesh or a clip that is not in its model, or a mesh that
has other parts: only the import tells that, and the export is then put back; an `orm` picture that Unity cannot read, which stops the export, names the picture and its
material, and is put back; and a convex form of more than 255 triangles that is flat, which Kassets does not make: it is
put back too. A file of the build is inside its folder, without a link on its way, and of the kind that is
expected: `.json`, `.fbx`, `.pieces`, and `.png`, `.jpg` or `.jpeg` for a picture. A WebP is refused, Unity does not import it. The
`content` of a file is not compared with it.

| In the build | In Unity |
|---|---|
| A place `[x, y, z]`, right-handed | `localPosition (-x, y, z)`: X is mirrored, as the importer does to the meshes |
| A turn `[x, y, z, w]` | `localRotation (x, -y, -z, w)`. A half turn stays a turn, never a size below 0 |
| A size | `localScale`, the same |
| `mesh.node`, `lamp/post` | The mesh of that node in the model that Unity makes of the FBX, whose root is the file: `lamp` alone is that root |
| `mesh.materials` | The materials of the object, in the order of the FBX, one for each part of the mesh |
| `movements[].clip` | [A clip of the model](#movements-points-and-volumes), under its name. One that is not in the model stops the export, which is put back |
| `role`, of a volume | `collision`: [a collider](#movements-points-and-volumes) of its `box` or its `mesh`. Another role, of a point or a volume, is said in the Console, and does nothing |
| A material | URP `Lit` when the project has URP, `Standard` otherwise: the colour, which is linear in the build and sRGB in Unity, `metallic`, which `Standard` takes as sRGB too in a linear project, a smoothness of `1 - roughness`, or the picture made of its `orm` one, the emission, the maps of colour, normal and emission, `mask` and `blend` |
| A picture | Its `holds`: `color` in sRGB, `normal` as a normal map, `data` in linear |

The FBX already holds the repeat of the pictures in its texture coordinates: the materials have none.

### The metal, the roughness and the occlusion

A build gives a material an `orm` picture: the occlusion in red, the roughness in green, the metal in blue, the last two
multiplied by `metallic` and `roughness`. Neither shader reads it, nor multiplies a picture of metal by a value: once
the picture is there, `_Metallic` is not read. So the package makes, for each material that has one, the picture that
both read as `_MetallicGlossMap` and `_OcclusionMap`, in linear:

| Channel | Holds |
|---|---|
| Red | The metal: blue × `metallic` |
| Green | The occlusion: red, whole. `Standard` and `Lit` read it there |
| Blue | 0 |
| Alpha | The smoothness: 1 − green × `roughness` |

`_Smoothness` of `Lit` and `_GlossMapScale` of `Standard`, which multiply that alpha, are 1, and so is
`_OcclusionStrength`. Measured on what both draw, in Unity 6000.7.1f1 and a linear project: with the picture, neither
`_Metallic` nor `_Glossiness` changes anything, the scale multiplies the alpha, and the occlusion is read in green.

It is decoded and encoded by Unity (`ImageConversion`, `EncodeToPNG`): another version of Unity may compress it
otherwise, and give other bytes for the same pixels. So it is not compared with what would be made now. The `userData`
of its importer keeps the SHA-256 of the `orm` picture and the two values that it was made from, and that of the file
that was made: it is made again when one of them is not so any more, after a change by hand, or a merge that kept the
picture of one branch and the `.meta` of the other. Two clones with the same version of Unity make the same bytes: the
values are rounded in one way on every processor. Its `guid` is derived from the identity of the material.

It has the size of the `orm` picture, which may be in 16 bits or in grey: it is made in 8 bits. `metallic` and
`roughness` are from 0 to 1: a build with others is refused.

## Movements, points and volumes

**A movement is a clip of the model**, which Unity makes of each animation of the FBX, under its name: the package
makes no file of it, and no player. An `Animator` that the project puts on the variant, with a controller of its own,
plays it on the objects of the base. Measured in 6000.7.1f1, a clip of the FBX already names them as the base does: by
the names from the root, which the model and the base share, the root being the object that plays it. So:

- **What the project refers to keeps its `guid` and its `fileID`**: the `guid` is the model's, derived from its output, and
  Unity derives the `fileID` of a clip from its name, which is the name of the movement. A part that is renamed is renamed in
  the model and in the base: the clip moves it under its new name.
- What a movement does to the root, or inside what an assembly places, is not in the build, and so not in the clip.
- **The importer plays the keys of the file**: the package sets `Generic`, no resampling, no compression, and keeps the
  curves of a size that does not change. Measured on a hinge, a quarter turn in a second, as Unity imports it by default:
  0.02° off between two keys. On a lid that turns around two axes at once, against its script: 0.12°, 2 mm at 1 m,
  by default; 0.05°, 0.8 mm at 1 m, with the keys of the file, straight lines between them as Kassets chose them, which
  is what Kassets allows its noting of a movement. Resampled at 30 images a second, without compression, it is as close,
  on 31 keys where the file has 77.

**A point is an empty object.** So is a volume, which **has a collider when its role is `collision`**:

| Its shape | Its collider |
|---|---|
| `box` | A `BoxCollider` of its sides, around the place of the volume |
| `mesh` | A `MeshCollider` of the mesh of the model, not convex: the shape as the script made it. Unity makes a convex form of 255 triangles at most around a shape, which would no longer be the one of the script. A script that wants a convex one says `convex = true`, and the project ticks **Convex** on its variant for a `Rigidbody` that is not kinematic |

- **It follows the shape at each export**, and keeps its `fileID`, derived from its identity. What the variant sets on
  it, as **Is Trigger** or a material, stays.
- A volume whose role is `collision` no more loses its collider, and the check looks first at what refers to it.
- **A role that the package does not know**, `collision` on a point, and a volume without a role do nothing: the object is
  empty. That of a point that holds a part, or a rope, is for the game, in [its fixing](#what-holds-two-parts) or its tie.
  Each export says in the Console which roles did nothing, and on how many points and volumes.

**Nothing of Kassets is in what is built**, unless [the second package](#the-pieces-of-what-is-broken) is installed: this one is
for the editor only, and puts no component of its own on any object. The script of the second one is then in every player
of the project, also in one that breaks nothing.
A player of a scene that holds the variants is built by the tests: none of its files holds the word `kassets`, nor any
script or file of the package. What Unity keeps beside it and says not to ship, `…_ButDontShipItWithYourGame`, is passed
over.

## The pieces of what is broken

What [a build holds of what breaks](pieces.md) is for a game, so it is in a player. **It asks for a second package**,
`com.kassets.unity.pieces`, installed beside the first one in the same way, with
`https://github.com/Krinest/kassets.git?path=adapters/unity-pieces`: it has the types below, four samples, and nothing for
the editor. The first package sees that it is there, and the next export makes the files. **Update both together**: a
version that the first one does not know is as if it were not there.

- **Without it, the export goes on as if nothing broke**, and says what to install, in a line for the pieces, one for the
  fixings and one for the ropes. A build that has none of them is to give the same files, to the byte, as before there were any.
  Of one that has [matters](#what-a-part-is-made-of) alone, nothing is said.
- **When it goes while a base names pieces, the export stops**: Unity would lose that name as it saves the base. Install
  it again, or take that base away with its `.meta`.

| | |
|---|---|
| `<generated>/Pieces/<name>.asset`, a `PiecesOfOutput` | The pieces of one output, whatever places it. Its `guid` is derived from its output. It is written whole when they change, or the materials, [the matter](#what-a-part-is-made-of) or the name of a part, or [what holds two](#what-holds-two-parts), or [what rests on what](#what-rests-on-another-part), and otherwise it is not written, and the file of the build is not read |
| `HasPieces`, on the root of the base | It names that file, brings it in the player, and does nothing. The variant shows it, and is not written |

**`HasPieces` is on what has such a file, and not on what only places it**: in a yard, on the root of its crate and of its wall. From what
was hit, it is `GetComponentInParent<HasPieces>()`; for all of a yard, `GetComponentsInChildren<HasPieces>()`.

A game reads `GetComponent<HasPieces>().pieces.parts`, one entry for each part that breaks: `path` finds its object with
`Transform.Find`, and is empty for the root itself, `matter` is the `id` of [what it is made of](scripts.md#what-a-part-is-made-of), `madeFrom` is to be kept
beside the numbers of pieces that a game saves. All is in plain arrays, counted from the first of the part, and said in
`Runtime/PiecesOfOutput.cs`. **A part that does not break is not in this list**: [its matter](#what-a-part-is-made-of) is in
another one.

- **It is in the axes of Unity already**, in the space of the object of the part, as its mesh: the export turns it once, as
  the importer turns the FBX. `[x, y, z]` becomes `(-x, y, z)`, and the corners `a, b, c` of a triangle `a, c, b`.
- **No collider is on a part**: put a `MeshCollider` on the variant, on each part that is to be hit.
- **The outside wears what the part does.** For each material of the pieces, `ranks` is its place among the materials of the
  `MeshRenderer` while the part is intact: one that a variant puts there is on the pieces too. It is `-1` for what the
  intact part does not wear, the inside, which is then in `materials`.
- **The meshes are made by the game**, once it knows what still holds together: a wall of 192 pieces has more groups than an
  export can make. The sample **Break a part**, in the Package Manager, has the mesh of some pieces, the object of those
  that come off with its colliders, and the lines of the cracks. It decides nothing of what gives way. A test compiles it
  from the package, as the Package Manager gives it, and breaks a wall with it.
- **A convex form has 255 triangles at most**, all that Unity takes for a collider. One that had more is made simpler, with
  some of its points, so it is inside the one of before and goes into no neighbour: the Console says how many, and how far a
  piece goes out of it at most. By a count made outside of the package, 17 mm for a ball of 1 m, 0.025 mm for a column of
  4 cm in 127 sides.
- **The file is in binary**, even in a project that keeps its assets as text: nobody would read it, and by a count it is a
  quarter of the size. So [the search for what refers to something](#the-check-before-anything-is-written) does not read it.
  When a material or a picture is not in the build any more, Unity is asked which pieces name it, and the check says so.
  The attribute of `PiecesOfOutput` decides the form, for the export too: once it is changed, a file that is there takes
  the other form when something else has it written.
- **Git must not take it as text.** A `.gitattributes` that says that `*.asset` is text, as a common one for Unity does, has
  Git take bytes out of it, in every clone but the one that made it. The export then stops, and says so. Write this line
  after that one, with the path of the generated folder from that file, then take the damaged file away with its `.meta`:

  ```
  Assets/Kassets/Pieces/*.asset -text -merge
  ```

**Pieces never go in silence.** When a base has pieces that the build has not, the export asks before it writes, with the
reason: `destruction = false`, Kassets could not break the part, or its script does not break it any more. When the base
was lost, its variant is named. Without a window it stops, unless `-kassetsYes` is given. What refers to `HasPieces`, in a scene, a variant or an asset, stops it. After a yes,
the base names them no more, and **their file stays**, said at each export until it is taken away by hand. When another part of
the output still breaks or is of a matter, or a fixing holds one, the file is written without the one that goes.

### What a part is made of

A script says [what a part is made of](scripts.md#what-a-part-is-made-of), as `ka.matter("glass")`, and a game finds its own
numbers by it. It is in the same file, in `matters` of its `PiecesOfOutput`, for **every part that has one, whether it breaks or
not**, in the order of the build. The list is **empty when there is none, and never `null`**. A model that has a matter and nothing
that breaks, as a window, has a file too, whose `parts` is empty.

```csharp
using System.Linq;
using Kassets;
using UnityEngine;

public sealed class Window : MonoBehaviour
{
    void Start()
    {
        var pane = GetComponent<HasPieces>().pieces.matters.First(part => part.matter == "glass");
        // Empty for the root itself, which is not to be looked for.
        var glass = pane.path.Length == 0 ? transform : transform.Find(pane.path);
    }
}
```

| | |
|---|---|
| `id`, `path` | What a game saves of the part, and its object, as those of a part that breaks. Both are empty for the root |
| `matter` | The `id` of its matter, the same as in `parts` for a part that breaks |

- **A part that holds others and draws nothing itself is there too**: the build says the matter of every part. What it holds has the same
  one, unless the script says another, and is there with its own.
- **An object that is not there takes the matter of the closest one above that is.** A point, a volume and a file that is placed have
  none in the build: from what was hit, go up through its parents until one is in `matters`.
- **A model that is placed says its own**, in the file that its own `HasPieces` names: what places it cannot say what it is made of.
- **Without [`destruction = true`](kassets-toml.md) there is none**, and nothing says it: the build has no matter then.
- **A matter that goes is asked for**, as [pieces that go](#the-pieces-of-what-is-broken), when its part is still in the build. One that is another now
  is written, and nothing is asked.

### What holds two parts

A script says [what holds two parts together](fixings.md), and where. It is in the same file, in `fixings` of its
`PiecesOfOutput`, which is **empty when the script says nothing of it, and never `null`**. An output that has fixings and no
piece, as a trolley with its casters, has a file too, whose `parts` is empty. The first export with the version that has
this list, [that of the ropes](#the-ropes) or [that of the matters](#what-a-part-is-made-of), writes each file of pieces once more, with the same `guid`, and never after.

```csharp
foreach (var fixing in GetComponent<HasPieces>().pieces.fixings) …
```

| | |
|---|---|
| `id`, `path`, `role` | What a game saves of it, the object of its point, and the word of the script, as `hinge` |
| `between` | The two ends of a fixing, in the order of the script. **Empty for an anchor**: to ask for the second end of one is an error, and never a wrong part |
| `anchored` | The one end of an anchor, which holds a part to what is outside, as the ground. Empty for a fixing |
| `ids`, `path` of an end | The part. `path` finds its object from the root with `Transform.Find`, in what is placed there too, and `ids` is what a game saves of that end. **Never its rank in `between`**: an author may write the two names the other way round. `path` has the names of the build: it does not find an object that the project renamed on a variant, that of the output or of what it places |
| `position`, `rotation` of an end | The place on that part, in the space of its object, in the axes of Unity: as the points of its pieces, in a mirror too. The place on the other part says the same until one of them moves |
| `piece`, `madeFrom` of an end | The piece that carries it once the part is broken, `-1` when that part does not break. For a part of what is placed, the pieces are those that the closest `HasPieces` names, from its object up. Compare `madeFrom` with that of the part there: when the project took the `HasPieces` of a wall off its variant, the closest one is that of the yard |

- **The game decides all the rest**: the package puts no joint, no body and no component for it on any object, and says
  nothing of what a fixing bears nor of what falls. The sample **Free a part** says which fixings go with the pieces that
  come off, or with a part that goes whole, and whether a fixing is still on a part, `IsFree`. **That is not whether it stands**: a
  gutter and its clamps hold each other in the air. `Standing` says what does, from the anchors, and `StandingGroups` once a
  part is in several bodies: let the rest fall.
- **A fixing on a rope holds no bar**: the part only pulls, and is in [`ropes`](#the-ropes) too. Never make a stiff body of it.
- **What names a piece of another build is refused whole**, before anything is written: the number would be that of another
  piece. It is so when the pieces of a wall are of one build, and the yard that bolts it of another.
- **A fixing that does not hold is not there**, and each export says it with [the reason that the build
  gives](fixings.md#what-is-left-out). One that a game has, and that the build has no more, is asked for as [pieces that
  go](#the-pieces-of-what-is-broken): the first three by their names, and how many more.

### What rests on another part

The build says [which pieces of two parts that both break touch](pieces.md#what-rests-on-another-part), as a block on the
course below. It is in the same file, in `rests` of its `PiecesOfOutput`, **empty when nothing rests, and never `null`**.
Between two models, as a crate on the slab of a yard, it is in the file of what places both, as a fixing is.

```csharp
var held = GetComponent<HasPieces>().pieces;
// The object of each part that a rest is in the space of, found once.
var objects = held.rests.Select(rest => rest.between[0].path).Distinct()
    .ToDictionary(path => path, path => path.Length == 0 ? transform : transform.Find(path));
// After a blow, with the groups of each part that lost pieces (HeldPart.Groups) and the fixings that went.
var stand = HeldPart.StandingGroups(held, gone, broken, null, (part, direction) => objects[part].TransformVector(direction));
```

| | |
|---|---|
| `between` | The two parts, the first one first in the order of the nodes: `ids`, `path` and `madeFrom` as those of [an end of a fixing](#what-holds-two-parts). The pieces are those of the closest `HasPieces` from the object of the part up |
| `pieces` | A row for each two pieces that touch: `first` in the first part, `second` in the second, the `area` in square metres as placed, then the `centre` and the `direction` from the first piece to the second, **both in the space of the object of the first part**, in the axes of Unity, in a mirror too |

- **Every direction is there**: the package filters nothing, since only the game knows where up is once the model is
  placed, turned or moved. Ask when it counts: `TransformVector` on the object of the first part, then `normalized`, for
  a part whose three sizes differ too.
- **A rest holds nothing aside nor up**, and is no joint: the package puts nothing on any object for it. The sample **Free a
  part** takes it in `StandingGroups`, given `inWorld`, a direction of a part in the world, as `TransformVector` gives it: a group
  that lies on a group that stands stands too, and what lies on it, and so on. **"Lies on" is
  `HeldPart.Upright`**: the direction from the lower piece to the upper one is 60 degrees from upright at most, its `y`
  above 0.5. A roof of 45 degrees lies on its walls; a block against the side of a wall does not. Change it in the copy. It
  never makes one body of two groups: a crate that is hit does not pull up the ones on it, and the one under a crate that is
  known to stand does not stand by it. What falls takes away what it bore at the next call.
- **What it costs**: `StandingGroups` goes through each fixing and each row once, asks `inWorld` once for each row, and
  makes the one table of what is beside what that it made for the fixings, larger by a row for each: a wall of 1,000
  rows is a table of 1,000 more entries at each call. No collider, no body. Ask it after a blow, not in each frame, and
  have `inWorld` find the objects once, not with `Transform.Find` at each row.
- **What names the pieces of another build is refused whole**, as a fixing is: the numbers would be those of other pieces.
- A build without `rests` gives the same file as before, and the export does not write again one that it made.

### The ropes

A script says that [a part only pulls](ropes.md): a cable, a stay, a cord. Its object has its mesh at rest, as any. The line to bend
and [what it is tied to](ropes.md#what-a-rope-is-tied-to) are in the same file, in `ropes` and `ties` of its `PiecesOfOutput`,
**empty when there is none, and never `null`**. They are there with `destruction = false` too: a cord sways in a game that
breaks nothing. An output that has a rope and neither piece nor fixing has a file, whose `parts` and `fixings` are empty.

| Of a rope | |
|---|---|
| `id`, `path` | What a game saves of it, and its object, as those of a part that breaks |
| `width` | Across it, in metres |
| `line`, `metres` | Its points at rest, in the space of its object and in the axes of Unity, as those of its mesh, and how many metres of rope there are before each: the last has the length. **A game notes a place by its metres**, never by the rank of a point |

| Of a tie | |
|---|---|
| `id`, `path`, `role` | As those of [a fixing](#what-holds-two-parts), whose `id` it has: when both are there, a game makes one constraint of the two |
| `ids`, `rope`, `along` | The rope, which may be in what is placed: what a game saves of it, the `path` of its object from this root, and at how many metres it is held |
| `other` | What is at the other end, one or none: its `ids`, its `path`, and the `position` and `rotation` there, as the end of a fixing. **Empty for what is outside**, as the ground: the place is that of the object at `path`. Two ropes that are tied to each other have a tie each, with one `id` |

- **A rope that goes, or what one is tied to, is asked for** as [a fixing that goes](#what-holds-two-parts).
- **The model of an output that has a rope is imported with Read/Write on**, all of it: how a picture lies on a rope is only
  known by its mesh at rest, which a player could not read otherwise. The meshes of that model are then in the memory of a player
  twice. No other model is changed. It stays on once the rope is gone: a clone that was made after has it off, and its `.meta` differs.
- **A build made by a Kassets of before is read as one of now.** One of now adds `position` to the rope of a tie, which is not read:
  `along` says the same place. Its index does not name any more, in `left_out`, an output whose fixings are all on ropes: a fixing
  that goes while its tie stays is said to go by `destruction = false`, in both.

#### Hang a rope

The sample **Hang a rope** is two files, `HangingRope`, and `RopeTube` that draws it. They need nothing but `UnityEngine` and the types above. All that a game writes:

```csharp
using System.Linq;
using UnityEngine;

public sealed class Mast : MonoBehaviour
{
    HangingRope stay;

    void Start()
    {
        // Every rope of the instance, and of what it places. Each moves by itself from here on.
        foreach (var rope in HangingRope.Hang(gameObject)) rope.ground = 0;
        stay = transform.Find("stay").GetComponent<HangingRope>();
    }

    // The pole breaks: it is a body now, that the stay holds back.
    public void Fall()
    {
        var pole = transform.Find("pole").gameObject;
        // Without one it falls through the ground: only a volume has a collider already.
        pole.AddComponent<BoxCollider>();
        pole.AddComponent<Rigidbody>().mass = 40;
        stay.Tighten();
    }

    // The stake is pulled out: the stay falls from that end.
    public void PullOut() => stay.LetGo(stay.ties.Single(tie => tie.id == "stay_foot"));

    // At 2.5 m of the rope as it was made. What is below is another rope, with its own ties.
    public HangingRope Cut() => stay.Cut(2.5f);
}
```

- **It is points along the line, 0.1 m apart**, moved by Verlet's steps: a point goes on as far as it just went, and down.
  Then two points that are farther apart than the rope between them are brought nearer. **Two that are nearer are left alone**, and
  that is all that makes a rope of it. Points that are 64 apart are put right as those that follow each other are, down to these: else
  a cable of 10 m stretches by some 20 cm.
- **A step is 0.02 s, whatever the images** and whatever the fixed step of the project: `Step(seconds)`, which `FixedUpdate` calls,
  takes as many as there are in that time. It is smooth up to a fixed step of 0.02 s: with a longer one, as 1/30 s, it moves in jerks.
- **It starts on the line at rest.** By the same rule run outside of Unity, with places in 32 bits, the farthest that a point is
  from the line after five seconds: 0 for the taut stay of 6.5 m of the tests, 7 mm for their mooring line of 7 m, 9 mm for a cord of 6.1 m with a lamp in
  its middle, 12 mm for a cable of 10 m whose ends are 9.8 m apart, after 18 mm at most on the way. The first image is 2 mm off.
  **A rope that is drawn through a place where nothing but another rope holds it goes farther**, 10 cm for the cord of the tests:
  Kassets [does not know what weighs there](ropes.md#its-shape-at-rest).
- **A tie holds its point where its other end is, at each step.** Two ropes that are tied to each other share that point, and
  move together, when one of them is disabled too.
- **`Hang` is called once, when the instance has its size**: a rope whose size is 0 does not hang, and one that changes later is not
  followed. What the project renamed or took away is passed over, and the others hang. One warning says all of it.
- **What is tied outside stays in the world where it was at `Hang`.** For a mast on a ship: `tie.isOutside = false; tie.to = deck;
  tie.place = deck.InverseTransformPoint(tie.place);`, then `Tighten`. For a pool, make a new instance: a rope does not go back to its rest.
- **A body that is tied is held by a joint, and not by the points**: a `ConfigurableJoint` that the sample makes, whose
  `linearLimit` is the metres of rope between two ties that follow each other. It lets the body come nearer, and stops it when the rope is
  taut. The points know neither the mass of the body nor what it lies on: put back by its place at each step, it would lose its
  speed or be thrown, and a heavy one would stretch the rope. **Call `Tighten` once something that is tied gets a `Rigidbody`, or
  loses it.** The points weigh nothing for the body. A body that hangs from a rope, itself tied to another rope and to nothing else, has no joint.
- **A piece that comes off with the end of a rope**: give `tie.to` the object of that piece, whose space is that of the part, then call
  `Tighten`. The [fixing](#what-holds-two-parts) of the same `id` says which piece carries it. What is destroyed lets go by itself. What is
  disabled does not, and a rope that is disabled still holds the bodies that are tied to it.
- **`Cut(metres)` is in the metres of the rope as it was made**, whatever was cut since. It gives the bit that goes from there to the
  end, and `null` when that bit has not this place: ask each bit, whose `From` and `To` say what it has. A tie that is right there stays on the first. The new
  ends are closed. The new bit has the materials, the shadows and the layers of the first, and not its property block.
- **Its tube takes the place of the mesh at rest once a point has moved by 1 mm**, with what the `MeshRenderer` wears and the picture
  where it was. Nothing is allocated at an image after the first one. A rope that is still for a second sleeps, until something that
  holds it moves, or `Wake`. `PlaceAt(metres)` is where it is now.
- **Left to the game**: what a rope bears and when it gives way, what it hits but for a flat ground, `ground`, which is a height and
  nothing by default, the wind, and a rope whose object has three sizes that differ. The object of a rope is not to be `Static`.

### In a player

A player reads the pieces as the editor does, to the bit, and makes their meshes: `a_player_reads_the_pieces` builds one,
runs it without a window, and reads its log. Measured there, in 6000.7.1f1 with URP, a player for Linux with Mono, on a
desktop processor of 8 cores of 2021, on the yard of the tests made again by Kassets with pieces of 10 cm:

| | The yard | The wall |
|---|---|---|
| Pieces | 560 | 600 |
| The file of the build | 2.5 MB | 2.1 MB |
| What it adds to the player | The same, to 100 bytes | The same |
| Read, `Resources.Load`, the file in the cache of the system | 2.4 ms | 1.2 ms |
| Memory, all managed | 2.6 MB | 2.1 MB |
| A mesh for each piece, as the sample makes it | 10.5 ms | 9 to 12 ms |

The assembly of the package adds 6.5 KB, once.

**IL2CPP was not run.** What it could break was looked for in what goes into a player, the types and the samples: no
reflection, no generic type made while the game runs, no `unsafe`, no `Marshal`, and no byte read by the package, since
Unity reads the asset. One case is left: a game that has the pieces in asset bundles alone, with a stripping above
`Minimal`, may have to keep `HasPieces` and `PiecesOfOutput` with a `link.xml`. That was not tried.

### Break a pane

A pane of glass breaks around the point where it is hit, which only the game knows: a star made before, with the model,
says that the blow was elsewhere. So Kassets makes no shards of glass, and the package gives a second sample to copy,
**Break a pane**: one file, `BrokenPane`, a static class that needs nothing but `UnityEngine`. Which part is the pane, a game knows by
[its matter](#what-a-part-is-made-of).

`BrokenPane.Break(outline, thickness, blow, size, seed)` takes an outline in the plane XY of the pane, either way round,
with corners that go in and no hole, and gives a `Pane`: its `shards`, each with its outline, its mesh, those it touches
and how long, and which of its edges are on the frame.

- **The shards are on rings and rays around the blow.** The blow is the first point. Around it, `N` rays and
  `ceil(N / 8)` rings, ring `k` of `R` at `reach × (k / R)^1.5`, where `reach` goes to the farthest corner: the same rays
  from a ring to the next, each point off its ring and its ray by up to 0.15 of their spacing. `N` is the fewest, by
  fours, that puts inside as many points as the pane has squares of `size`. Small shards near the blow, long ones far
  from it.
- **Each shard is the part of the pane nearer to its point than to the others**: the outline cut by the half plane of
  each other point, the nearest first, until one is more than twice as far as the farthest corner left. Measured in a
  player, cutting by all of them takes twice the time at `size` 0.1, and five times the memory. Where the outline goes
  in, the part of one point may be in two pieces: each is a shard.
- **On a line nearer than 0.01 mm, a corner is on it**, as for [a cut](scripts.md#a-cut): a line through a corner or
  along an edge leaves no sliver. Two corners nearer than that are one. A bit of less than 1 mm² is left out, as dust:
  the pane loses it.
- **What touches what is by the cut they share**, with its length, the same from both sides. `frame[i]` is the edge of
  the outline, as it was given, that the edge `i` of the shard lies on, or `-1` for a cut. The triangles are made at the
  end, for the mesh alone, and their edges are none of these.
- **The mesh**: both faces, then the sides, in two sub-meshes, with flat normals, and tangents for a normal map. The
  picture of the pane is laid in metres across the faces, as Kassets lays one, and along the outline on the sides.
  `envelopes` are for `MeshCollider`s that are convex: the mesh itself for a convex shard; for one that is not, which holds
  a corner that goes in, the prism of each triangle of its face.
- **A second blow**, `BrokenPane.BreakAgain(pane, blow, seed)`: the shards that are not `gone` and come within `size` of
  it are cut again around it, each inside its own outline, and are then `gone`. The new ones are put after the others,
  with the number of the shard they were cut from. The others keep their meshes, their numbers and their places, and touch
  the new ones where they touched the old: a long edge then touches several small ones. A shard that the game let fall is
  `gone` too, is never cut, and nothing new touches it; what touched it is left as it was. A crumb, a shard of less than
  a hundredth of `size` by `size`, is not cut again: in a game that lets nothing fall, blows at one place would make more
  and more of them.
- **The same arguments give the same shards**, to the bit, on one machine. The chance is a SplitMix64 of the sample, not
  that of Unity; `Math.Cos` and `Math.Sin` of the system come after it, and their last bit may differ from one to another.

What falls, what stays in the frame, the sound and the crumbs are for the game. Measured in the same player as above,
on a pane of 1 × 1.2 m hit in its middle, then beside the hole of what fell within 18 cm, the median of six calls after a
first one:

| `size` | First blow | Its time | Its managed memory | Second blow | Its time | Its managed memory |
|---|---|---|---|---|---|---|
| 0.2 | 41 shards | 1.7 ms | 0.34 MB | 5 cut into 16 | 0.33 ms | 0.10 MB |
| 0.1 | 136 shards | 11 ms | 1.6 MB | 11 cut into 39 | 1.3 ms | 0.30 MB |

The first call of all took 17 ms, the code being compiled then. The memory is what the managed heap grew by, the
collector held during the call: lists of points and pieces, and for each shard its arrays; the meshes are made in memory
of their own, not counted. The time is the cut and the meshes together.

## The same outline as in Kassets

To see what the way to Unity changed of a shape, a prefab is drawn from the camera of a picture that Kassets made, and
the two outlines are compared. It needs a graphics card, so not `-nographics`:

```text
ka render yard.kasset --background transparent --light inside --force --json > yard.json
Unity -batchmode -projectPath <project> -logFile - -executeMethod Kassets.Compare.FromCommandLine -kassetsRender <folder>/yard.json -kassetsPrefab Assets/Prefabs/yard.prefab
```

Any other option of [`ka render`](cli.md#render) that says where to look from, or the size, goes with the first one. The
background and the light are needed: with others, the picture has more than the model in it, and is refused. It is made
without `--grid`, `--with-reference` nor `--trial`, which the `.json` does not say: what they add or hide would be told as a
difference of Unity.
`<folder>` is the whole path of where the first one was typed: the picture is looked for beside its `.json`. In the editor,
it is **Tools › Kassets › Compare the selected prefab with a render**.

**Look from two or three sides**: a part that is in front of another, a crate on a floor seen from above, can be missing without
a change of the outline. The same two commands, from the front:

```text
ka render yard.kasset --view front --output yard_front.png --background transparent --light inside --force --json > yard_front.json
Unity -batchmode -projectPath <project> -logFile - -executeMethod Kassets.Compare.FromCommandLine -kassetsRender <folder>/yard_front.json -kassetsPrefab Assets/Prefabs/yard.prefab
```

**The Console says**, in one sentence each: the share of the outline that differs; the box of the largest place that
differs, in pixels from the top left corner, and whether Unity misses it or has it more; and, when that would explain
it, how much the whole is moved or resized: parts that are missing at the ends can look the same. One pixel on each side
of an edge is put aside: holes and wires of one or two pixels are then not told, and a larger `--size` shows them.
`yard.unity.png`, written beside the `.json` at each time, shows it: grey for what both have, red for what Unity misses,
blue for what it has more.

The code is 0 once it is compared, whatever is said, and 2 when it could not be, or when `yard.unity.png` could not be
written. With `-kassetsMost 0.5`, it is 1 when more than 0.5 % differs.

- **What an outline cannot tell**: a closed shape that is inside out, such as a box or a post, has the same outline from every
  side, and only an open one shows it. Neither is a whole that is turned or mirrored told from a side where its outline is
  symmetrical.
- **Only the shape is compared**, neither the light nor the materials: each mesh is drawn in one flat colour, the same way
  whatever the pipeline is. A material is read by the names of `Lit` and of `Standard`: one of HDRP, or of a shader of the
  project that has others, may be taken as opaque, or as one side. What the project added on the variant is in it, but a
  skin, particles or a text, whose number is said. All the levels of a `LODGroup` are drawn, one over another. A root that
  was saved elsewhere than at 0 is seen there, and told as moved.
- A material that is cut out is cut at its threshold. One that is seen through counts wherever it is not wholly clear. One
  side is drawn, or two when the material says so with `_Cull`, as `Lit` does: `Standard` always draws one.
- **Nothing is changed in the project**: the prefab is read as an asset, and no instance of it is made, which would run its
  scripts. A `.json` in `Assets/` or in `Packages/` is refused, since the picture beside it would be an asset.

## Not there yet

- What the sample **Hang a rope** costs in a player: it was not measured. Its joint was tested by its numbers, not by a body that falls.
  To try it in play: hang a lamp that has a `Rigidbody`, wait until it sleeps, then `LetGo` or `Cut`. It is to fall at once.
- The tangents of the pieces: the game has Unity compute them. A test compares them with those of the intact mesh, in a
  mirror too.
- [The pieces in a player](#in-a-player) with IL2CPP: it was not run.
- Two sides in `Standard`, which draws one only.
- A material that has no `orm` picture any more leaves the one that was made for it in the generated folder.
- An object that goes from a part to an occurrence is made again: the check stops when something refers to it.

## The measure: can the ids be derived?

In Unity 6000.7.1f1, the built-in pipeline, in two projects made for it, one after the other, without a window. The
models were exported by Kassets 1.3.0. An editor script did as the package does, and said what it saw.

| What was done | What Unity did |
|---|---|
| A `.meta` with a `guid` written before the first import of an FBX, a PNG or a prefab saved by `SaveAsPrefabAsset` | The `guid` is kept |
| The same for `AssetDatabase.CreateAsset` of a material | **Not kept**: a material is written whole, then imported |
| A `.meta` of a picture reduced to its `guid` | The settings of the import are not those of a file put there by hand: a cube. The package lets Unity write the `.meta`, then gives it its `guid` before anything refers to it |
| A prefab saved by `PrefabUtility`, each `fileID` of its text replaced by one derived from its identity, before anything refers to it | Kept |
| The nested instance of a variant in it | Its stripped objects have the `fileID` of the instance mixed with that of their source: `(instance ^ source) & 0x7FFFFFFFFFFFFFFF`, for every one of them, nested twice too |
| The base then opened with `LoadPrefabContents`, an object renamed, another added before it, saved | Every `fileID` kept; the new object is given its own as the first ones |
| A collider added on the variant, a light on a lamp in a scene, a place changed in the scene | All on the right object after that change, after the editor was started again, and after `Library` was taken away |
| The same build exported in two projects | **The same bytes**, for every generated file and every variant, once Unity saved each prefab one more time: it orders the objects of the file by their ids |
| A second build, in both | The same bytes again, and nothing written after `Library` was taken away |

**So the ids are derived.** What a later version of Unity could break: the mixing of the ids of a stripped object,
which is not in the documents of Unity, and the order of the objects in the file. Neither would lose a link: the first
would be seen by `a_first_export_makes_a_base_and_its_variant`, the second would only make two clones differ until
the next save.

## What was measured before, still true

From the trials of the first package, in Unity 6000.5 and 6000.7, with the built-in pipeline and URP:

- 1 m of Kassets is 1 unit; the importer reads the centimetres of the FBX. The points of the meshes and their normals
  are converted by the importer, X mirrored.
- A prefab changed in place keeps what a scene, a variant or another asset added or refers to; one made again from
  nothing loses it, at random.
- What a scene changes on a lamp is kept value by value: a lamp raised by 1 m in a scene, then moved by the build,
  is at its new place, 1 m up.
- What is taken away is lost in silence: Unity says nothing of a component that was on it, and a reference to it is
  empty. [The check](#the-check-before-anything-is-written) is there for that.
- URP writes a material again after it was made, on its own; a material whose emission is not a direct one loses
  `_EMISSION` there. The package gives it a direct emission.
- URP also adds the version of its shaders to a new material, an object whose id is drawn by lot, and changes some
  values when it reads the material again. The package does both before it writes: the id is derived as the others.
- A colour is taken as sRGB by both shaders, but `_EmissionColor` of URP in a linear project, which is as it is
  written: measured on what they draw, in both colour spaces.
- An import, even a forced one, leaves what was changed in memory only when the bytes did not change.
- URP also writes the blending of a transparent material again when it reads it, in another way when it preserves the
  specular light: the package turns that off. **This was read in the sources of URP, not run.**
- The importer of Unity leaves out the triangles that have no area.

## How it is tested

- **In CI, without Unity**: `tools/adapters.sh` reads the builds, and pieces that the tests write, derives the ids, rewrites a prefab, and stops an
  export made for the tests after each write to put it back, with the dotnet of the runner (`adapters/unity/Tests~`).
- **In Unity, by hand**: the EditMode tests of the package (`adapters/unity/Tests/Editor`), one for each scenario of
  #581, #582 and #584, and those of #583 and #606 that need the editor, on builds written by hand in `Tests/Editor/Data~` from a lamp, a yard,
  a place and a gate that opens, with its volumes, then the same gate with a leaf renamed. Their models are made by
  `Data~/make.sh`. Two are on `Data~/made/build`, which Kassets makes whole from `Data~/made/project`: a test of Kassets makes
  it again and compares, and `tools/adapters.sh` reads it. They ran in 6000.7.1f1, with the built-in pipeline and with URP 17.7; the player is built for the
  system of the editor, Linux with Mono there, and the test is passed over without its build support. Those of
  #624, on the pieces, are on `Data~/broken`, which Kassets makes by `Data~/make.sh broken`, and want a project that has both
  packages; `pieces_without_their_package_are_said` and `a_player_holds_nothing_of_kassets` want one that has the first
  alone. Those of #646, on what holds two parts, are on `Data~/held` and on `Data~/joined`, a street that places the yard of
  `Data~/made`, which Kassets makes by `Data~/make.sh held` and `Data~/make.sh joined`. Those of #653 compile the sample
  Break a pane from the package, as the Package Manager gives it, and break a pane of 1 × 1.2 m and the window of a shed of
  five corners, one going in, by 1,000 blows. Those of #651, on the ropes, are on `Data~/tied`, a mast, a street and a quay
  that `Data~/make.sh tied` makes: they compile the sample Hang a rope from the package, and give it its time by `Step`,
  without a game that is played. Those of #671, on the matters, are on `Data~/broken`, whose steps are of a matter and do not break. Those of #698, on what rests on another part, are on
  `Data~/held`, whose build has none: each test writes one in the description of the yard, with the numbers of a contact
  that the file of the pieces has, and `tools/adapters.sh` runs the reading and the sample **Free a part** on them.
  They ran in 6000.7.1f1, with the built-in pipeline for the project of the first package alone, and with URP 17.7
  for the one that has both. Those of #397, on the outline, want a graphics card; the one that is on two pictures of
  Kassets wants `Data~/outline`, which `Data~/make.sh outline` makes. They ran in both, on Linux with OpenGL and with Vulkan. The
  editor was killed by hand on Linux at four moments of a first export of 520 outputs, and at four of a second one: each
  time it started again, every file was as before, to the byte. Nothing was run on Windows or macOS, nor with a power cut.
