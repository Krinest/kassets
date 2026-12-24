# `kassets.toml`

The categories of a folder are in one file at its root. It appears with the first change and
goes away when the last one is taken back. It is yours: put it in Git with the models. Kassets
writes it, but it can be read and corrected by hand.

```toml
[categories]
"./" = "Loose pieces"
"garden/chairs/" = "Seats"
"office/chairs/" = "Seats"
"office/chairs/chair_03.glb" = "To mend"
```

Rules will have a table of their own. [Variants](variants.md) are not here: each has its own file, so
that two people who keep one have nothing to join.

## `[categories]`

Without a rule, a category is named after the folder that holds the model. A rule says otherwise for
one place, from the root of the opened folder, with `/` on every system:

- **A folder**, with `/` at its end, is called by that name instead of its own. What is added to it
  later follows. A folder inside that has a name of its own keeps it. `"./"` is the opened folder.
- **A model**, without `/` at its end: that one alone.

The nearest rule wins: the model, then its folder.

### The name of a folder

- `office_chairs` is shown as `Office chairs`: `_` and `-` are spaces, and the first letter is a
  capital.
- These names say nothing of what a folder holds, and the folder above is taken: `fbx`, `glb`,
  `gltf`, `mesh`, `meshes`, `model`, `models`, `source`. A rule gives a name to such a folder too.
- A model at the root, or under folders that all say nothing, is in a category named after the
  opened folder.

### When two names are the same category

When they differ only by the case, the accents, or by `_`, `-` and spaces: `Béton_brut`,
`beton-brut` and `BETON BRUT`. Nothing else is guessed: `Chair` and `Chairs` are two. The name shown
is the one of a rule, or else of the first folder by path.

## How it is written

- One line for each change, always in the same form, sorted by place. A rule that says the same as
  the folders is not written.
- The rest of the file keeps its bytes: other tables, comments, order and ends of lines. A comment
  at the end of the line of a rule goes away with that rule. An empty line comes and goes with the
  table.
- The file is read again just before it is written, so that a change made elsewhere is kept, then
  replaced in one step, with the same rights. A read-only file is not replaced.
- A link is followed only to a file of the opened folder.
- A file of more than 8 MiB is not read, nor written over.
- A file that is not understood is said, with the line, and never written over: it is not TOML,
  `categories` is not a table under its `[categories]` header, a category is not a name, or more
  than 200 values are inside each other.
- A rule for a folder or a model that is not there is kept and says nothing: it may be on another
  branch, or on a disk that is not plugged in. A model renamed or moved on the disk leaves its rule
  behind.
- A place is compared as it is written on the disk, to the letter. A name that is not UTF-8 cannot
  have a rule.
