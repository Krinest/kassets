# Command line

`kassets` and `ka` are the same command. Only the help shows the name it was started by.

```
ka inspect <model> [--folder <path>] [--json]
ka --version
```

## The opened folder

Files are only read from one folder, the model included. It is the folder of the model, or
`--folder <path>` when its textures are elsewhere. A model that is not in the folder given is a
wrong command. A model reached through a link counts where it really is.

## `inspect`

Says what a model (FBX, GLB or glTF) contains: its size in metres, its triangles, its parts, its materials, its
textures found and missing, and the warnings. A texture that the model does not name rightly is
[looked for by its name](textures.md), in the opened folder only.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Done. Warnings do not change it |
| 1 | The model has errors: it cannot be shown. Damaged, of a kind that is not read, too large, or its geometry is outside the folder |
| 2 | The command is wrong |
| 3 | A file cannot be read: it is missing or cannot be opened, or Git LFS did not download it. The model or a file it is made of |

A missing texture is a warning: the model is shown without it. Every finding is a warning; an error
is what stops the model from being shown.

A broken file, or one made to do harm, ends with code 1 in a [bounded time and
memory](hostile-files.md).

## Messages

Errors go to the error output, one line: `error: file: place: message`. Under `--json`, warnings are
also written there. In a text for a terminal, the control characters of a name are escaped. A closed
pipe is not an error.

## JSON

Under `--json` the standard output holds one JSON document and nothing else, errors and wrong
commands included.

`version` is 1. **A new field may appear without a new version**: ignore what you do not know. So may
a new `kind` of a finding or of an error. Removing or renaming a field, changing its type, its unit
or its meaning, and changing the word of a `kind` make a new version. A `message` is a sentence for
a person: it may change at any time.

No field is ever left out of the object it belongs to: what has no value is `null`.

Look at `error` first. It is `null` when the command did what was asked, and then the other fields
are there. Otherwise the document only holds `version` and `error`.

### `error`

| Field | |
|---|---|
| `kind` | `usage`, `unreadable`, `damaged`, `not_read`, `outside` or `too_large` |
| `file` | The file, as it was given to the command, or `null` |
| `place` | Where in the file, such as `meshes[2].primitives[0]`, or `null` |
| `message` | A sentence |

### `inspect`

Lists are in the order of the model. Paths of files are from the opened folder, with `/`. What is
not UTF-8 in a file name is replaced by `U+FFFD`.

| Field | |
|---|---|
| `model` | The model, from the opened folder |
| `size_m` | `width`, `depth` and `height` in metres, to the micrometre; `null` when nothing is shown |
| `triangles` | Those that are shown |
| `parts` | `path` (identifies the part, after another export too), `name`, `parent` (a `path`), `triangles` (its own), `materials` (keys) |
| `materials` | `key` (identifies the material), `name`, `base_color` and `emissive` (linear RGB), `metallic`, `roughness`, `opacity`, `transparency` (`opaque`, `cutout`, `blend`), `alpha_cutoff`, `transmission`, `double_sided`, `textures` |
| `materials[].textures` | `base_color`, `metallic`, `roughness`, `normal`, `occlusion`, `opacity`, `emissive`: the `index` of a texture, or `null` |
| `textures` | `index`, `name`, `source` (`embedded`, `file`, `missing`), `path` (of a `file`), `named` (what the model writes for a `missing` one, or the file that Git LFS did not download), `found` (of a `file`: `path`, where the model says; `name`, by the name of the file it writes; `role`, by the name of a material or of the model) |
| `findings` | `kind` (`not_read`, `outside`, `not_found`, `damaged`, `no_normals`, `ambiguous`, `search_stopped`), `place` (or `null`), `message`, `count` (how many places) |
