# Unity

**A trial.** The package for Unity reads a build of Kassets and makes native files of it. What makes it safe to use
on a project is not there yet: the check before anything is written, and the protection of the generated folder
(#582). Until they are, export on a project that Git holds, and look at the diff. An export that is stopped
[is put back](#an-export-that-is-stopped), which was not run in Unity yet.

It follows [the contract of #394](https://github.com/Krinest/kassets/issues/394): **Kassets computes the shapes and
the places, the package makes the files of the engine, and what is built holds nothing of Kassets.**

## Install and use

In Unity 6000.7 or later: **Window › Package Manager › + › Install package from git URL**, then
`https://github.com/Krinest/kassets.git?path=adapters/unity`. It is for the editor only, under
[MIT](licence.md#the-adapters-for-engines), and never starts Kassets.

1. A build is what [#579](https://github.com/Krinest/kassets/issues/579) describes, by default in `kassets/build` in
   the project of Kassets. **`ka export` does not write it yet**: until it does, the only one is that of the tests.
2. **Edit › Project Settings › Kassets** says where it is, from the root of the project of Unity (`kassets/build` by
   default, when both projects are one folder), where the generated files go (`Assets/Kassets`) and where new variants
   go (`Assets/Prefabs`). The settings are in `ProjectSettings/KassetsSettings.asset`, in Git with the project.
3. **Tools › Kassets › Export the build**. The Console says what was written, or why nothing was exported.
4. Without a window, the same code:

   ```text
   Unity -batchmode -nographics -projectPath . -executeMethod Kassets.Export.FromCommandLine
   ```

   The code is 0 when all went well, 1 when the build, the project or an earlier export that is not
   put back stops it, 2 for anything else. From a
   script of the editor: `Kassets.Export.Run(Kassets.Settings.instance.Folders)`.

**One build for each project of Unity.** The ids say nothing of the project of Kassets they come from: two builds that
both have a `lamp` or a `steel` would change each other's files, even with two generated folders.

The project keeps its assets as text (**Edit › Project Settings › Editor › Asset Serialization: Force Text**, the
default): the package writes the ids of its objects in the text of its files, and stops otherwise.

## The two files

For each output of the build, one model, one base and one variant:

| File | Whose | At each export |
|---|---|---|
| `<generated>/Models/<name>.fbx` | Kassets | Copied when its bytes change. The importer makes no material of it |
| `<generated>/Pictures/<id>.png` | Kassets | Copied when its bytes change: the same file, the same `guid`. Only those that a material reads as its colour, normal or emission |
| `<generated>/Pictures/<material> metal.png` | Kassets | [Made by Unity](#the-metal-the-roughness-and-the-occlusion) for a material that has an `orm` picture, again only when what it is made from changes |
| `<generated>/Materials/<name>.mat` | Kassets | Made from the description, changed only where it changed |
| `<generated>/Bases/<name>.base.prefab`, **the base** | Kassets | Opened with `PrefabUtility.LoadPrefabContents`, changed in place, saved only when something changed |
| `<variants>/<name>.prefab`, **the variant** | The project | **Made once, right after the first base, empty. Never written again** |

- **The base is a native prefab**, not a variant of the model: its objects refer to the meshes of the FBX and to the
  materials of the package. A part is an object with its mesh, a point or a volume an empty object, each with its name
  and its place. No component of the package is on any object.
- **An assembly places variants.** The base of a yard holds an instance of the variant of the lamp for each lamp, at
  its place, in the order of the build; a place holds the variants of its yards, which hold their lamps. What the
  project puts on the variant of the lamp is on every lamp, in every yard.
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

A `.meta` of a base in conflict has two records: keep one whole. What it misses is found by its derived id, when the build
still has it. **An object that one branch took away, and that the merge of the prefab kept, is not seen**: without a record
nor a node of the build, it is taken for one that the project added. Look for it in the base, and take it away by hand.

A variant that was made and is not there any more stops the export too: it is never made a second time. Put it back
from Git, or take its base away with it to start that output again.

## An export that is stopped

An export that is stopped, by an error, by a disk that is full or with the editor, leaves the project as it was: at
once after an error, which is then said, or when the editor starts again. It puts the files back, then Unity reads
them again. When `Library` was taken away, or when scripts are to be compiled, Unity first imports the files as the
export left them: the package is not there before.

**Before each file is touched**, `Kassets/Recovery`, at the root of the project of Unity, has a copy of it and a line in
its journal: its path, the SHA-256 of its bytes or that it was not there, and the time. After, another line says what
the export left. The last line says that the export went to its end: from there on, nothing is put back, even when
another program holds the journal, which the next export then takes away. The folder is beside `Assets` and not in `Library`, which may be taken away. It holds a `.gitignore`,
so Git keeps nothing of it, and it is taken away when the export ends well. Only what the package made in it is ever
taken away: `journal`, the copies, `1.before` and those that follow, and that `.gitignore`. What somebody put there
stays, and the folder with it.

| The file is | The recovery |
|---|---|
| As it was before | Leaves it |
| As the export left it | Puts it back, or takes it away when it was not there. **A file that Git put there since with the very bytes of the export is the same**: take `Kassets/Recovery` away before such a checkout |
| Another, and the export was stopped in the middle of it | Puts it back **when it was written between its line of the journal and a minute after the last one**. At another time, somebody may have written it: as below. A new `.meta` goes with its new file, whatever its time: Unity makes it when it starts |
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
copy, each line and each file that is written is flushed to the disk, and each file that is written is read again. An
export that changes nothing makes no journal.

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
is not known is passed over, and a build without its `index.json`, or whose index says `"unfinished": true`, is
said to have been stopped: export it again from Kassets.

What is wrong in it is told before anything is written, but for a mesh that is not in its model or that has other parts:
only the import tells that, and an `orm` picture that Unity cannot read, which stops the export, names the picture and its
material, and is put back. A file of the build is inside its folder, without a link on its way, and of the kind that is
expected: `.json`, `.fbx`, and `.png`, `.jpg` or `.jpeg` for a picture. A WebP is refused, Unity does not import it. The
`content` of a file is not compared with it.

| In the build | In Unity |
|---|---|
| A place `[x, y, z]`, right-handed | `localPosition (-x, y, z)`: X is mirrored, as the importer does to the meshes |
| A turn `[x, y, z, w]` | `localRotation (x, -y, -z, w)`. A half turn stays a turn, never a size below 0 |
| A size | `localScale`, the same |
| `mesh.node`, `lamp/post` | The mesh of that node in the model that Unity makes of the FBX, whose root is the file: `lamp` alone is that root |
| `mesh.materials` | The materials of the object, in the order of the FBX, one for each part of the mesh |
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

## Not there yet

- The check before writing, the protection of the generated folder, and the fingerprint of each file (#582). An object
  that the build takes away is destroyed, with what the project had on it.
- Movements, the role of a point, the collider of a volume (#584). A volume that has a shape, its `box` or its `mesh`,
  is an empty object, as a point: each export says in the Console how many there are.
- Two sides in `Standard`, which draws one only.
- A material that has no `orm` picture any more leaves the one that was made for it in the generated folder.
- An object that changes its output, or goes from a part to an occurrence, is made again: what refers to it is lost.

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
  empty. The check of #582 is there for that.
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

- **In CI, without Unity**: `tools/adapters.sh` reads the builds, derives the ids, rewrites a prefab, and stops an
  export made for the tests after each write to put it back, with the dotnet of the runner (`adapters/unity/Tests~`).
- **In Unity, by hand**: the EditMode tests of the package (`adapters/unity/Tests/Editor`), one for each scenario of
  #581, and those of #583 that need the editor, on builds written by hand in `Tests/Editor/Data~` from a lamp, a yard,
  a place and a gate. Their models are made by `Data~/make.sh`. They ran in 6000.7.1f1, with the built-in pipeline and
  with URP 17.7. The start of an editor that
  was killed during an export was not run, nor anything on Windows or macOS. No test covers a root that draws, but for the choice of its path: the
  models of `Data~` have none yet.
