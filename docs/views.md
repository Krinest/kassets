# The views of a project

A view is where someone looks at an object from, kept under a name: how high their eyes are, how far they
stand, what they see at once and which side they are on. It is how a project says where its objects are
seen from. It is of no model: it serves them all, and stays the same from one to the next.

Each one is a file of the project, which is yours, by the same rules as [the variants](variants.md): put it
in Git, read it, correct it by hand.

```text
kassets/views/across-the-table-nhkd.toml
```

```toml
version = 1
name = "Across the table"
height = 1.2
distance = 1.4
fov = 50
direction = 35
```

| Key | Value |
|---|---|
| `version` | `1`. Without it, the first one. It is raised when one of the values below changes its meaning, and only then. A view of a later version is said, and never written over |
| `name` | Any text of 1 to 120 characters on one line, as for a variant |
| `height` | The eyes above the ground, in metres |
| `distance` | From the eyes to the middle of the model, measured on the ground, in metres. Above 0 |
| `fov` | The field of view from the bottom of the picture to its top, in degrees, from 1 to 179 |
| `direction` | Where the eyes are around the model, in degrees: `0` in front of it, `90` on the side of its +X (`right`), `180` behind it, `-90` on the other side (`left`). `35` is `three-quarters`. More than a turn is a number like another |
| `light` | `"inside"`: it is drawn in [the light of the inside](cli.md#the-light-of-the-inside). Without it, or with a word that is not known, the usual light |

[The window](window.md#a-view-under-a-name) keeps them, lists them and looks from them, and so do `ka views`
and `ka render --view`.

The eyes look at the middle of the model. These are the numbers of [`--view eye-level`](cli.md#render), with
the same limits. **All of them are written, and all of them have to be there**: a view does not change with
what Kassets takes when nothing is said. Only `light` may be left out, and is written once it is not the usual
one. A Kassets that does not know it draws the view in the usual light, and leaves the line where it is.

A turn around a model that is framed, such as `3/4`, is not a view: its distance follows the size of the
model.

## Its name

`three-quarters`, `front`, `back`, `left`, `right`, `top` and `eye-level` are there without any view, and
always mean the same thing. **A view cannot be given one of them**, whatever the case, the accents and what
separates the words: `Front` and `Eye level` are refused. In a file written by hand such a name is read, but
only its file gives that view on the command line.

Two views may have the same name, kept on two branches. Both are there, and their files tell them apart.

## What is as for a variant

- [The root of the project](variants.md#the-root-of-the-project): a view kept from a folder of the project
  is the one of all its folders. `kassets/views/` is enough to say where the root is.
- [The name of the file](variants.md#the-name-of-the-file) is made once. A rename changes the line `name`.
- [How it is written](variants.md#how-it-is-written): beside then renamed, compared first to the byte with
  what was read, never through a link, and put back as it was once it was deleted. What is not known, the
  comments and the ends of lines stay: a change writes the values that change, and no other byte.
- One that is not understood is said, with its line, and left where it is. The others are read.

A file of 64 KiB or more is not read as a view.
