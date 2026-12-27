# Unity

The package for Unity turns [an export in pieces](pieces.md) into prefabs: a prefab for each piece, and one for the
assembly, which holds instances of the others. This page says what Unity keeps when such an export changes, measured
and not guessed, and so how the package works and what it never does. It is the base of three issues: the prefabs
(#394), another export over the first (#395), and what an assembly carries beside its shapes (#396).

## Install and use

In Unity 6000.5 or later: **Window › Package Manager › + › Install package from git URL**, then
`https://github.com/Krinest/kassets.git?path=adapters/unity`. It is for the editor only, under MIT.

1. Export in pieces, as FBX, inside the project of Unity: `ka export street.luau --pieces=fbx`. The folder with
   `kassets.toml` holds the `Assets` folder, or is inside it.
2. Right-click `street.json`, then **Kassets › Make the prefabs…**. The window says what is to be done, added, moved,
   taken away, left as it is, or why nothing can be; **Make the prefabs** does it. Nothing is done when a file
   changes.
3. Without a window:

   ```text
   Unity -batchmode -nographics -projectPath . -executeMethod Kassets.KassetsPrefabs.MakeFromCommandLine \
     -kassetsDescription Assets/street.json
   ```

   `-kassetsPlan` only says what would be done; the code is 0 when all went well. From a script of the editor:
   `KassetsPrefabs.Plan(path)` and `KassetsPrefabs.Make(path)`.

It writes `street.prefab`, the assembly, and beside it `street_prefabs/`: a prefab for each piece and
`kassets.asset`. In that asset, `replacements` gives a prefab of the project to a piece, by its name, and `materials`
a material of the project to a name of the script; the next import uses them. **Edit › Project Settings › Kassets**
gives the filter of the pictures. An export over another one where a prefab was changed by hand takes nothing away
yet, and says it: [#395](#for-the-issues).

**What is decided, in short**

| Question | Answer |
|---|---|
| Where it lives | `adapters/unity`, for the editor only, under [MIT](licence.md#the-adapters-for-engines). Nothing of it goes into a game |
| Which way makes the prefab | A prefab as any other, opened with `PrefabUtility.LoadPrefabContents`, changed in place, saved. Never made again from nothing |
| What a piece is | A prefab variant of the model that the importer of Unity made of its FBX |
| What identifies an occurrence | Its `path`. In Unity, it is one object in the prefab of its holder's piece, found by the reference that the package keeps |
| Another key | Another occurrence, unless the package is told. Told, it renames the object, which keeps everything |
| What the package keeps | One asset beside the prefabs: no component, nothing in what is built |
| X | Mirrored: the package writes `(-x, y, z)` and turns `(x, -y, -z, w)`, as the importer does to the pieces |
| Metal | No property of an FBX gives it to a `Standard` or `Lit` material. The package reads `ReflectionFactor` |
| The filter of the pictures | Given by the package as they are imported. What is set by hand on a picture is lost with its next content |
| The oldest Unity | 6000.5, the oldest that was measured |

Out of it, as in [the assemblies](assemblies.md): placing the assembly in a scene, physics, shaders.

## How it was measured

In Unity 6000.5.4f1 and 6000.7.1f1, each with the built-in pipeline and with URP (17.5 and 17.7), in the linear
colour space. Each editor ran in batch mode, without a window, on a project made for it, one after the other. Editor
scripts wrote what they saw as JSON. They are not in this repository: they measure, the package will be tested by its
own scenarios.

The model is the street of [the assemblies](assemblies.md#the-key), with a kerb in each row and a marker of two
materials, exported by `ka export --pieces=fbx` and as one file. Then a second export, of the same script changed:

| In the second export | What it is |
|---|---|
| `lamp_0` | An occurrence before the others |
| `lamp_2` | Taken away |
| `lamp_4` | Moved, from 36 m to 40 m |
| `lamp_5` | Given another key, `lamp_door` |
| `lamp_6` | Put under another holder: the street, no longer the row |
| `drain` | A part of the row before `kerb`, in the same piece |

Before it, the project had changed the prefabs as a project does: a `BoxCollider` on the kerb of the row's piece, a
component on the head of the lamp's piece, a component on `south/lamp_4` and `south/lamp_6` in the street prefab; a
variant of the street with a component on `north/lamp_4` and `north/lamp_5`; a scene with the street, where four lamps
of `south` have a component, `north/lamp_4` is raised by 1 m and the head of `north/lamp_1` is twice as large; an
object of that scene and an asset that refer to `north/lamp_4`, its head, `north/lamp_5`, `north/lamp_2` and the kerb.

The four projects gave the same answers, but where a line says otherwise.

## The FBX of Kassets in Unity

As the importer makes it, with its settings left as they are.

| What | What Unity makes of it |
|---|---|
| Size | 1 m is 1 unit: the importer reads the centimetres of the file (`useFileScale`, `fileScale` 0.01), with `globalScale` 1. The head of the lamp is 0.16 × 0.08 × 0.40 |
| Axes | Y up, the front towards +Z, X mirrored: [below](#x) |
| The root | The root of a piece is the root of the model prefab, named after the file: `street-180d9010`. So is the root of the one file, whose name is lost: `street` is `street_one` |
| Names | Those of the parts. `lamp_1` is there twice in the one file, once in each row |
| Points | An empty object, with its name, its place and its turn: `light` |
| Pivots | The origin of each object: `head` is at 4 m, where the script fixed it |
| A mesh several parts use | One `Mesh`: the one file has 4 for 23 objects that show one, and its 10 lamps share two |
| A part of several materials | One object, with one submesh for each material: `marker` |
| Colour | `_Color`, or `_BaseColor` in URP, is the tint in sRGB, to the last digit: `#3a3d40` is 0.2275, 0.2392, 0.2510 |
| Roughness | The smoothness is `√(Shininess / 100)`, which is 1 − roughness as Kassets writes it: 0.5 for the iron, 0.2 for the paint |
| Metal | 0 on all of them: [below](#metal) |
| Pictures | The colour and the normal map are on the material. A roughness or a metal in a picture is not read: the smoothness is then 0 |
| The type of a picture | `Default`, in sRGB, with mipmaps, filtered `Bilinear`: a normal map too, which Unity then reads as a colour |
| A turn of 180° | A size of −1: see [the turn of half a circle](#the-turn-of-half-a-circle) |

**The pieces put together are the one file.** The street rebuilt from its pieces, as the package does, was compared with
the one file imported, object by object: 36 objects, none missing, the matrices the same to 0.000002. With rows turned
by 90° and 30° and lamps turned on three axes, the worst place was 2.7 µm away and no turn 0.01° away.

### X

Kassets is right-handed, Unity left-handed. The importer mirrors the X axis, and the package does the same to the
places of the description:

| | In Kassets | In Unity |
|---|---|---|
| The centre of the marker, a part of the street | `(5, 0.75, 0)` | `(-5, 0.75, 0)` |
| `south/lamp_2`, 12 m along its row | `position` `[12, 0, 0]` | `localPosition` `(-12, 0, 0)` |
| A row turned by 90° around Y | `rotation` `[0, 0.7071, 0, 0.7071]` | `localRotation` `(0, -0.7071, 0, 0.7071)`, which is −90° |
| A size | `scale` | `localScale`, the same |

The angle changes its sign, not what is seen: a row turned a quarter against the clock, seen from above, is so in
both. The points of the meshes and their normals are converted by the importer.

### The turn of half a circle

`south` is turned by 180° around Y. The FBX of Kassets writes it as `Lcl Rotation` 0 and `Lcl Scaling` `(-1, 1, -1)`:
the same matrix, but a size below 0. Unity keeps it so: in the one file, `south` has a `localScale` of `(-1, 1, -1)`.
A script of the game that turns it, or a collider under it, sees a mirror that is not one. The description does not
have it: its turns are quaternions, and its pieces have their roots at the origin. A part turned by half a circle
inside a piece does.

### Metal

Kassets writes the metal in `ReflectionFactor`, where Blender puts it. The importer reads it: it is in the
`MaterialDescription` of each material, at 1 for the iron. But nothing gives it to the material. Copies of the lamp's
piece, with the properties of other tools added by hand to its material:

| Properties added | Built-in | URP |
|---|---|---|
| None, as Kassets writes it | `Standard`, `_Metallic` 0 | `Lit`, `_Metallic` 0 |
| `metalness`, `Metallic`, `metallic` (double), alone | `Standard`, `_Metallic` 0 | `Lit`, `_Metallic` 0 |
| `ORIGINAL_MTL` = `PHYSICAL_MTL` (string), `metalness` 1 | `Autodesk Interactive`, `_Metallic` 0, white | `PhysicalMaterial3DsMax`, a shader graph, `_METALNESS` 1, no colour |
| `renderAPI` = `SFX_PBS_SHADER` (string), `metallic` 1 | `Autodesk Interactive`, `_Metallic` 1, black | `Autodesk Interactive`, `_Metallic` 1, white |
| `ClassIDa` −804315648, `ClassIDb` −1099438848, `useGlossiness` 2, `metalness` 1 | `Autodesk Interactive`, `_Metallic` 1, white | `Autodesk Interactive Transparent`, `_Metallic` 1, white |

The same in 6000.5 and 6000.7. In URP the code says why: `FBXMaterialDescriptionPreprocessor.cs` makes a `Lit` of
an FBX material and reads its colour, its opacity, its normal map, its light and its `Shininess`, never a metal. Only
the materials of 3ds Max and Maya are read for one (`PhysicalMaterial3DsMaxPreprocessor.cs`,
`AutodeskInteractiveMaterialImport.cs`), and they take another shader, which loses the colour that Kassets writes.
The built-in pipeline does the same in the editor itself, whose code holds the same names.

**So the FBX keeps `ReflectionFactor`, and the package reads it.** An `AssetPostprocessor` of the package sets
`_Metallic` from it, in `OnPreprocessMaterialDescription`, on a material that has `KassetsTransparency`: Kassets
writes that property on each of its materials, and no other tool does. Measured: `_Metallic` 1 on `Standard` and on
`Lit`, the colour and the smoothness as before. A metal in a picture is not read, nor a roughness in a picture: the
materials of the project take their place ([#394](#for-the-issues)).

### The filter of the pictures

The importer filters each picture `Bilinear`. A project of few texels wants `Point`. Two ways were tried, then a second
export whose roughness of the brushed metal was another picture:

| Who sets it | The picture of before | The picture of the second export |
|---|---|---|
| Nobody | `Bilinear` | `Bilinear` |
| Its settings, in its `.meta` | `Point` | `Bilinear` |
| An `AssetPostprocessor`, in `OnPreprocessTexture` | `Point` | `Point` |

**A picture that changes is another file**: Kassets names it after its content,
`brushed_metal_roughness-c03c59536498.png` then `brushed_metal_roughness-a2be63af8ed3.png`, and the one of before
stays. What was set by hand on a picture does not reach the next one. So the package sets the filter, from a setting of
the project, with a postprocessor: on the pictures of the `_textures` folders of the pieces of a description, as they
are imported. It marks a picture that a material of a piece uses as a normal map as such, when it runs.

`ka export` writes beside the `.meta` files of Unity, and says nothing of them. The description has to be in a project
of Kassets: the folder with `kassets.toml` holds the `Assets` folder, or is inside it.

## The prefab

### The two ways

1. **A prefab as any other**, opened with `PrefabUtility.LoadPrefabContents`, changed in place, then saved. Over an
   existing prefab, a tree made again from nothing [is matched by its names](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityeditor/prefabutility/saveasprefabasset),
   which cannot be predicted when two have the same one. Changed in place, each object stays the one it was.
2. **A [scripted importer](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/import-assets/scripted-importers)**
   of the description, whose objects have [the identifier that is given to
   them](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityeditor/assetimporters/assetimportcontext/addobjecttoasset),
   here the path of each object.

Both were made, small, and given the second export:

| After the second export | 1. In place | 2. Scripted importer | Made again from nothing |
|---|---|---|---|
| The asset holds instances of other prefabs | Yes, nested | Yes: the asset is a variant of the street's model, and its 13 instances stay linked to their models | Yes |
| A component added in a scene, on a lamp that moved | Kept | Kept | Lost, 7 times of 8, on lamps that did not move |
| The same, in a variant of the assembly | Kept | Kept | Not tried |
| A reference from a scene, and from another asset | Kept | Not tried | Not tried |
| A place changed in a scene | Kept | Not tried | Not tried |
| An occurrence added before the others | Changes nothing else | Changes nothing else | Not tried |
| `lamp_5` named `lamp_door`, the package told | Renamed: everything kept | A new object | Not tried |
| A component added to the prefab itself | Kept | Impossible: the asset is read-only | Not tried |
| The same export twice | Writes nothing in 6000.7. 6000.5 writes the files again, with the same bytes | Not tried | Not tried |

"Made again from nothing" is the first way done wrong: the street and the row built anew and saved over their
prefabs. With two `lamp_1` in a row and a component on the second one, that component was lost in the four projects.
So was one on `lamp_4`, alone of its name, in three projects of four: what is kept cannot be relied upon.

**The first way is chosen.** The second keeps as much, without a state, and the identifiers do the work of the
package. But its asset cannot be changed, as no imported asset can: a collider on the kerb of every row, a component on the
head of every lamp, are impossible there, when they are what a project does first. Its prefab is made again at each import, from a file
that is not in `Assets` but in the `Library`, and nothing in the documents of Unity says that its instances of other
prefabs are meant to stay linked: they do in 6000.5 and 6000.7. The first way gives files that a project reads,
changes and keeps in its history as the rest; every call it makes is in the documents.

### What is built

- **The prefab of a piece is a prefab variant of its model**, the prefab that the importer made of the FBX, in
  `<name>_prefabs/<piece>.prefab` beside the description. A part of the model is never changed in it: what a project
  adds to a part, a component, a child, stays there, and the next import of the FBX keeps it. The `BoxCollider` of the
  kerb stayed when `drain` came before it in the file: the importer finds the parts of an FBX by their names.
- **The prefab of a holder holds an instance of the prefab of each occurrence under it**, under its `parent`, named
  by its key, at its place. The row's prefab holds five lamps; the street's holds two rows. Ten lamps are ten instances
  of one prefab, and a component added to it is on the ten.
- **The prefab of the assembly** is that of the piece of the model itself, `street.prefab` beside the description.
- **Each holder's piece is built once.** `north` and `south` are of one piece, so they hold the same lamps: Kassets
  gives another piece to an occurrence that a change reaches inside it. The package takes the first occurrence of
  each piece, and refuses a description where two occurrences of one piece do not hold the same keys, the same
  pieces and the same places.
- **A prefab of the project in the place of a piece** is said once, by the name of the piece, and its instances are
  of that prefab. A piece whose name changed, a variant put on it, is no longer replaced, and it is said.

### What identifies an occurrence

The description gives five fields. The package goes by **`path`**, as a script does; the others say where it goes.

- **In Unity, an occurrence is one object of the prefab of its holder's piece.** `lamp_4` of the row is one object,
  seen under `north` and under `south`. What `street/south/lamp_4` has of its own, a component, a place, is an override
  of that object, in the prefab of the street or in a scene.
- **The package keeps a reference to that object**, for its path inside its holder: `street-180d9010/lamp_4`. A
  reference from an asset to an object inside a prefab stays when the object moves or is renamed: measured. So an
  object renamed by hand in Unity is still found, and a part of the street beside an occurrence of the same name is
  never taken for it.
- **Another key is another occurrence.** Nothing is guessed: `lamp_5` is taken away, `lamp_door` is new, and the
  changes on `lamp_5` are lost with it. The package may be told, once, that `lamp_5` is now `lamp_door`: it renames
  the object, which keeps its components, its overrides and who refers to it. Measured in the street prefab, its
  variant, the scene and another asset.
- **Another holder is another occurrence**: `lamp_6` under the street is a new object, and what `lamp_6` had in a row
  is lost. Unity cannot move an object from one prefab to another and keep it.
- **Two of one key under one part** are told by their order, as Kassets does: `lamp_1`, then `lamp_1#2`. One added
  before them gives the changes of each to the other: nothing can tell it, in Kassets either.
- **What the package keeps is one asset**, `<name>_prefabs/kassets.asset`, a `ScriptableObject` of the package: for
  each object it made, its path, its piece and the last place it gave; what it was told of a key; the prefabs of the
  project that replace pieces. It is in the project, read and kept as the rest. Nothing is put on what is built: no
  component, no label.

### What Unity keeps

Measured with the first way, in the four projects:

| What happens to the occurrence | A component on it in a scene | In a variant | In the street prefab | A reference to it, from a scene and an asset | A place changed in a scene |
|---|---|---|---|---|---|
| It is moved: `lamp_4` | Kept | Kept | Kept | Kept | Kept, axis by axis |
| One is added before it: `lamp_0` | Kept | Kept | Kept | Kept | Kept |
| It is taken away: `lamp_2` | Lost | — | — | Empty | — |
| Its key changes, the package told: `lamp_5` | Kept | Kept | — | Kept | — |
| It goes under another holder: `lamp_6` | Lost | — | Lost | — | — |

A dash is what was not put on that lamp. A key that changes without the package told is the line of `lamp_2` for
the old key, and a new occurrence for the new one.

- **A change in a scene is kept axis by axis.** `north/lamp_4` was raised by 1 m in the scene, then moved from 36 m to
  40 m by the script: it is at 40 m, 1 m up. Unity keeps the values that were changed, one by one; joining two changes
  of one value is out of #395.
- **What is lost is lost in silence.** The component on `south/lamp_2` is no longer in the scene, and the references
  to `north/lamp_2` are empty. Unity says nothing.
- **The package never opens a scene**, so it cannot see what a scene changed on an occurrence that goes. What it shows
  before it does anything says what will be taken away. It sees its own prefabs, and the variants of them that the
  project made.

## What the package never does

- It never writes a scene, nor opens one to change it.
- It never makes a prefab again from nothing: it opens it and changes it.
- It never changes a part of a model, nor what a project added to it.
- It never guesses a key: another key, another holder, is another occurrence.
- It never puts a component, a label or a name of its own on what is built.
- It never makes a shader, nor imitates one. It sets `_Metallic`, and the filter that the project asked for.
- It never starts Kassets, nor changes a file that Kassets wrote.

## The oldest Unity

**6000.5**: it is the oldest that was measured, and the package says so in `package.json`. Everything above was seen
in 6000.5.4f1 and 6000.7.1f1, which are the two that were there.

What is a guess: the calls the first way makes, `LoadPrefabContents`, nested prefabs and variants, are of 2018.3, and
`OnPreprocessMaterialDescription` is of 2019.3; the FBX importer and the postprocessors of URP may differ in an older
version. It is lowered once a version is measured, an LTS first.

## Not measured

- **Pictures.** The editors ran with `-nographics`: no picture was drawn, the materials were read as values.
- A GLB, through glTFast: FBX first.
- A scene saved, then opened in another version of Unity.
- A prefab of the project in the place of a piece; an import that fails half way; a built game.
- HDRP; a project in the gamma colour space; Windows and macOS.
- Volumes (#393), which are not exported yet.

## For the issues

- **#394**: the first way, as above. The prefab of a piece is a variant of its model, in `<name>_prefabs/`; that of the
  assembly is `<name>.prefab`. Each prefab is saved only when something in it changed: 6000.5 writes the file again
  otherwise. A description where two occurrences of one piece hold other things is refused. The metal and the filter
  are given by a postprocessor; a picture used as a normal map is marked as such.
- **#395**: the identity is `path`, kept as a reference in `kassets.asset`. What the package sees of a change is in its
  prefabs and in their variants, never in a scene: an occurrence that is gone is taken away when none of them has
  anything on it that the package did not put, and the list shown first says it, with what a scene may lose.
- **#396**: a point is an empty object, a pivot the origin of an object: both already, from the FBX. A volume is a `Null`
  of the FBX, [as decided](assemblies.md#what-the-files-hold): an object of the model, which the package gives its
  `BoxCollider` in the prefab of the piece. It stays from an import to the next, as the collider of the kerb did, and
  so do the layer and the material that the project gave it. A part that comes off is an object of the model: a project adds to it what it needs, in the prefab of the
  piece.
- **The FBX of Kassets**: a turn of 180° is written as a rotation, never as a size below 0, when the matrix is not a
  mirror. The metal stays in `ReflectionFactor`: no property of an FBX is enough.
- **The pieces**: a holder whose occurrences of one piece hold other occurrences, a row whose `make` places its lamps
  by chance and is made twice, would better get two pieces. Until then the package refuses it, and says which.
