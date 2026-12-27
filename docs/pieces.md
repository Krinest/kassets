# An assembly in pieces

`ka export --pieces` writes [an assembly](assemblies.md) in pieces: a file for each source, and one that says where
each occurrence goes. A tool can then put its own object in each place, where the whole model in one file only gives
meshes. It is for any engine or tool, and says nothing of one. The one file of [`ka export`](cli.md#export) stays
what is written without the option.

```text
$ ka export street.luau --pieces
street.json: written, kassets/exports/street-9d1c.toml says it
```

```text
street.luau
street.json                        the description
street_pieces/street-0b7e51c2.glb  a piece for each source
street_pieces/street-5d02a9f4.glb
street_pieces/street-c3a1e980.glb
```

`--pieces=fbx` writes the pieces as FBX, each with its pictures beside it in `<name>_textures/`, as an FBX export
has them. `--to` names the description, which then ends with `.json`: the pieces go beside it, in a folder of its
name and `_pieces`. Out of the project, nothing is written: only a record can say which pieces are those of Kassets.

## A piece

**A piece is a source with its settings**, as [the list `sources`](assemblies.md#what-it-is-made-of) of `ka inspect`
has them, in a file of its own that holds its own shapes only. Its root is the part that `:make` gave, at the origin
of the file, under the name of the piece. Under it are the parts that the source made, with their names, their places,
their meshes and their materials, as in [the one file](scripts.md#a-model-with-its-changes): what is hidden is not
there, a zone is an object of its own, the pictures are those that are seen.

- **An occurrence inside it is not in it.** The parts that hold it are, and it is in the description, with its own
  piece. Nothing is flattened: the row of the street is a piece of its own, which holds no lamp.
- **The points are there**: a part that shows nothing and holds nothing, as in the one file, with its place, its turn
  and its size. So is the pivot of each part, which is its origin.
- **Without a change, ten lamps are one file.** What is changed on one occurrence, a tint, a hidden part, a zone,
  makes another piece. So does a variant, other settings, and a mirror, which is in the shapes.
- **When everything is hidden**, there is no piece: nothing is written, and it is said.

### Its name

**The name of a piece lasts**: another key, another place or one more occurrence renames no file. It is
`<source>-<eight digits>`.

- `<source>` is the name of the script without `.luau`, or that of the file that [`ka.file`](assemblies.md#with-settings-a-variant-or-a-file)
  places, in small letters and digits, the others between words as `-`. Neither a key nor a label goes in a name, and
  nothing that a script says is a name without being made one so.
- The digits are the first eight of a SHA-256 of what makes the piece: the path of its script from the root of the
  project and the line of its model there, the file it is, its variant, the settings it was given, whether it is
  mirrored, and the changes that reach it, whether on the occurrence, on what it holds or on what holds it. A change
  of the model is said by the path of its part. One of a variant placed on an occurrence is said by its path from
  that occurrence and by what makes that occurrence: the same variant on the row `north` and on the row `south`
  reaches the same lamps of both.
- **Two sources whose names are the same**, `chair.luau` in two folders, have other digits: their paths are not the
  same.
- **A source that does not always give the same piece**, a `make` that draws numbers or a texture laid along the
  axes of an occurrence that is turned, gives each of its pieces digits that also hold what it is: the names, the
  places, the shapes, the volumes, the materials and the pictures of its parts. The first one has them too. Neither the order of
  the occurrences nor their paths are in a name: a name never says another object.
- **A piece is renamed** when what makes it changes: its script moves, the line of a model that stays in its script
  moves, its settings, its variant, a mirror, or the changes that reach it. Its shapes and its materials change no
  name, but for a source that does not always give the same piece.

## The description

```json
{
  "version": 1,
  "occurrences": [
    {
      "path": "street",
      "key": "street",
      "label": null,
      "piece": "street_pieces/street-0b7e51c2.glb",
      "holder": null,
      "parent": null,
      "position": [0.0, 0.0, 0.0],
      "rotation": [0.0, 0.0, 0.0, 1.0],
      "scale": [1.0, 1.0, 1.0]
    },
    {
      "path": "street/north",
      "key": "north",
      "label": null,
      "piece": "street_pieces/street-5d02a9f4.glb",
      "holder": "street",
      "parent": "street-0b7e51c2",
      "position": [0.0, 0.0, -5.0],
      "rotation": [0.0, 0.0, 0.0, 1.0],
      "scale": [1.0, 1.0, 1.0]
    },
    {
      "path": "street/north/lamp_1",
      "key": "lamp_1",
      "label": "Lamp by the door",
      "piece": "street_pieces/street-c3a1e980.glb",
      "holder": "street/north",
      "parent": "street-5d02a9f4",
      "position": [0.0, 0.0, 0.0],
      "rotation": [0.0, 0.0, 0.0, 1.0],
      "scale": [1.0, 1.0, 1.0]
    }
  ],
  "volumes": [
    {
      "piece": "street_pieces/street-c3a1e980.glb",
      "path": "street-c3a1e980/post",
      "box": [0.3, 4.0, 0.3]
    }
  ]
}
```

| Field | Value |
|---|---|
| `version` | `1`. It is raised when a field below changes its meaning, and only then |
| `occurrences` | Each occurrence of the model, the model itself first, in the order of the parts: each one after its holder |
| `path` | What identifies it: [the path of its part](changes.md#on-the-place), from the root, as the one file names it |
| `key` | The name of its part, as it is written. The ranks and the `~` of the path are not in it |
| `label` | [Its label](assemblies.md#the-label), or `null` |
| `piece` | Its file, from the folder of the description, with `/` |
| `holder` | The `path` of the occurrence whose piece holds it, or `null` for the model itself |
| `parent` | The part that holds it, in the piece of its holder: its path in that file, from the root, or `null` for the model itself |
| `position` | Where its origin is, in metres, from the part that holds it |
| `rotation` | How it is turned from that part, as a quaternion `[x, y, z, w]` whose `w` is not below 0 |
| `scale` | Its size along each of its three axes, above 0. A mirror is in the shapes of its piece |
| `volumes` | Each [volume](assemblies.md#points-pivots-what-comes-off-volumes) of each piece, once however many times the piece is placed. Empty without one |
| `volumes[].piece` | The file of the piece that has it, as in `piece` |
| `volumes[].path` | The part that carries it, in that piece: its path in the file, as in `parent` |
| `volumes[].box` | Its width, height and depth in metres, around the origin of that part and along its axes, in its own space: what sizes the part sizes it too |

- **The part that holds an occurrence** is named by `parent` as a reader of the file of the piece of its holder finds
  it: the names from the root, which is the name of the piece, then those of the parts under it, joined by `/`.
  Among the parts of one name under the same part, the second one is `name#2`, in the order of the file; in a name,
  `~`, `/` and `#` are written `~0`, `~1` and `~2`. It is not always the `path` of the occurrence without its last
  step: a part of the street and an occurrence beside it may have the same name, and only the part is in the piece.
- **The place is from that part**: the size is put on first, then the turn, then the position, as glTF does. A place
  that is sheared, mirrored or not a number is refused, as in [the one file](scripts.md#what-an-fbx-asks).
- **The space is that of Kassets**, whatever the format of the pieces: metres, right-handed, Y up, the front towards
  +Z. An FBX piece says its own centimetres, which its reader converts.
- **The same model gives the same bytes**, on every machine: no date, no path of the machine nor of the project, no
  order of a folder. The numbers are those of the model, written in the fewest digits that read them again.
- **A reader passes over a field that it does not know**, wherever it is: a later Kassets may add some, and then means
  nothing else by the others. A description of a later `version` is not read: what it says may mean something else.

**Put together, the pieces are the model**: each occurrence is its piece, put under its `parent` in the piece of its
holder, at its place, with its key as the name of the root. `the_pieces_put_together_are_the_model` builds the whole again so, and
compares it with the one file.

## On the disk

An export in pieces has [a record](scripts.md#an-export-and-what-it-was-made-from), as the one file has. Its `file`
is the description, and `pieces` says the file and the content of each piece, from the folder of the description:

```toml
pieces = [
  { file = "street_pieces/street-0b7e51c2.glb", content = "5e2b…" },
]
```

- **The description, the pieces, their pictures and the record are written all, or none.** It is out of date as [any
  export](scripts.md#an-export-and-what-it-was-made-from), and when one of its pieces is not there.
- **A piece is only written over while it holds what the record says.** One that somebody changed is left, nothing
  is written, and it is said, by `ka export --all`, `--check` and the window as by `ka export`. So is a file there
  that no record says.
- **A piece of before that is no longer used is said**, by `ka export` and `--all`, in text and in JSON (`removed`).
  It is taken away when the record says it is of Kassets and it is as it was written. Otherwise it is left. The
  pictures of before stay, as for an FBX.
- **A record says only its own pieces**: each directly in the folder `<name>_pieces` beside the description, with
  the extension of a piece, and their pictures each in the `_textures` folder of its piece. One that says another
  file, `notes.txt`, is not understood: nothing is written nor taken away on its word.
- **What is written at once is held until all of it is**: the pieces, their pictures, and what they take the place
  of. Beyond 2 GiB, nothing is written and it is said: two hundred sources that each wear a picture of 30 MB ask for
  6 GB. A record holds some 7,000 pieces at most: beyond, nothing is written, and it is said.
- **A piece is an export**, as the file of one is: the library shows it as one, and [`ka.file`](assemblies.md#with-settings-a-variant-or-a-file)
  refuses it.
- A description that was moved is not followed: it is said to be nowhere, and the next export writes it again.
