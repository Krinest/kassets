# The variants of a project

A variant is what is changed on a model, kept under a name. Each one is a file of the project, which
is yours: put it in Git with the models. Kassets writes it, but it can be read and corrected by hand.
The model is never touched.

```text
kassets/variants/blue-seat-8s6p.toml
kassets/textures/wool-color-e4403beda2e6fd0b/wool_color.png    only what was taken from elsewhere
```

```toml
version = 1
name = "Blue seat"
model = "seats/chair_02.glb"
content = "ed7002b439e9ac845f22357d822bac1444730fbdb6016d3ec9432297b9ec9f73"
size = 7

[[change]]
on = { object = "chair/seat", material = "Fabric" }
texture = { color = "kassets/textures/wool-color-e4403beda2e6fd0b/wool_color.png" }
tint = "#3f6a8c"
```

| Key | Value |
|---|---|
| `version` | The one of [the changes](changes.md#how-it-is-written), by the same rules. Without it, the first one |
| `name` | Any text of 1 to 120 characters on one line. Spaces around it do not count, and `é` is the same however it is stored |
| `model` | The path of the model from the root of the project, with `/` between the folders. It does not leave the project |
| `content` | A number made from the content of the model: [see below](#content-the-number-of-the-model). It may be absent |
| `size` | The bytes of the file of the model then. It may be absent |
| `engine` | [Whether an engine gets it](engine.md#what-an-engine-gets): `"always"` or `"never"`. Without it, when something that is made places it. [`ka engine set`](cli.md#engine) writes it, and a copy of the variant has it too |
| `[settings]` | For the model of a script, [its settings](scripts.md#settings-changes-and-variants) that are not as the script says. There may be none |
| `[[change]]` | [The changes](changes.md), to the letter, [the zones](changes.md#a-zone) among them. There may be none |

[The window](window.md#keeping-it-as-a-variant) makes them with `Keep`, at the foot of the panel of the
parts, and lists those of a model over its picture. [`ka variants`](cli.md#variants) lists those of the
project, and renames, copies or deletes one.

**One file for each, and no list of them**: two people who each keep a variant write two files, and
Git has nothing to join.

## The root of the project

The paths go from the root of the project, whatever folder of it is opened. It is the nearest folder,
from the opened one up, that has a [`kassets.toml`](kassets-toml.md), a `kassets/variants/`, a
[`kassets/views/`](views.md), a [`kassets/looks/`](looks.md), a [`kassets/references/`](references.md) or a
[`kassets/exports/`](scripts.md#an-export-and-what-it-was-made-from). A folder that has a `.git` is the last one looked at: the project
does not leave its repository.

When none has, it is the root of the repository: the folder with the `.git`, which is a file in a worktree or a
submodule. It is the opened folder instead:

- when there is no repository;
- when that root is the home folder, or holds it: a home may be a repository for its settings alone;
- when that root is a folder where every user writes, as `/tmp`: any of them may have put the `.git` there;
- when there is no `HOME`: the home cannot then be told from a project;
- for a command, when the folder was given by `--folder`.

The window and the commands find it in the same way, whether it is for a script or not.

A variant kept from `seats/` is so the same as from the root, in a repository or once the project has something of
Kassets. A project inside another one has its own variants, and the one around does not see them.

## What another writes

A variant, a [view](views.md), a [look](looks.md) or a [reference](references.md) that is written, renamed or removed by somebody else, by Git or by the
command line is told to the window while the folder is open, once nothing changed for half a second.
So are the pictures of `kassets/textures/`. A switch of branch is told once.

When the root is above the opened folder, `kassets.toml`, `kassets/` and its five folders are watched
there, and nothing else. Two things are then not told:

- a picture painted again inside a folder of `kassets/textures/`: only the folders that come and go
  are;
- a folder between the root and the opened one that gets something of Kassets, and becomes the root:
  it is seen when the folder is opened again.

No link is followed. A network disk does not tell what others write, and it is said.

## The name of the file

It is made once: the letters and the digits of the first name, without accents, 40 at most, then four
characters drawn at random. **A rename changes the line `name`, not the file**, so a rename here and a
change there join by themselves in Git. The file may end up saying an old name: only `name` counts.

- A name can hold `/`, `:` or an emoji, or be `CON`. Two names that differ by the case alone are two.
- A new file is never written over one that is there.
- Any file of the folder that ends with `.toml`, and does not start with a dot, is a variant: one
  made by hand can have any name.

**Two variants of a model may have the same name**, kept on two branches. Both are there, it is said,
and one is to be renamed. A rename and a copy never make two: a name that another variant of the model has,
whatever the case and the accents, is refused. `ka render` [takes each by its file](cli.md#a-variant).

**A script may place a variant of another one**, by the name of its file: [see there](assemblies.md#with-settings-a-variant-or-a-file)
what it takes of it. A variant that is deleted, or whose file goes by another name, is then an error of that script.

## `content`: the number of the model

It serves to find the model once it was moved, and only then. It is the SHA-256 of the file, in 64
lowercase digits, as `sha256sum` gives it.

For a `.gltf`, it is the one of the file followed by those its `buffers` name, in their order and each
once: `cat chair.gltf chair.bin | sha256sum`. A file that is not found, or that is out of the project,
does not count. Pictures never do: a model whose texture was painted again is the same.

It is written when the variant is kept, or kept over, and never by itself: after an export, it is the
one of the model that was judged. A rename and a copy leave it as it is.

`size` goes with it: the bytes of the file of the model, alone for a `.gltf` too. It saves from
reading the models that cannot be the one that is looked for.

## A model that is not there any more

Its variants stay. The models of the project that have the same `content`, scripts and files, are told,
wherever they are and whatever their name:

- those of the same `size` are read, and no other;
- for a variant without `size`, those of the same name are read first, then the others from the
  smallest, 1 GiB in all. It is said when some were not read;
- while [the window](window.md#a-model-that-is-gone) is open, one whose size and date did not change is not read again.

Nothing is changed by that. **The variants of a model go to another one together**, when it is asked,
found or chosen by hand: `model`, `content` and `size` become those of that one, and no other byte
changes. Their [trials](changes.md#where-a-trial-is-kept) go with them, and so does the one of the
model as opened, unless the other model has its own: it then stays, and is said.

## Several files at once

A [part that is given](changes.md#a-part-that-is-gone) is given in all the variants and all the trials
of the model that say it, and a model in all of its own.

- **All of them, or none.** Each file is compared, to the byte, with what was read of it, and all the
  new ones are written beside. Only then do they take their places, one after the other. When one
  cannot, those before it are put back, and it is said if one of them cannot be.
- After a crash in the middle, each file is whole, the one of before or the new one. To give again
  does the rest.
- It can be taken back, to the byte, as long as none of these files was written since. Otherwise
  nothing is done and it is said.
- One that is not understood is left as it is, and said.

## Textures

The paths of the pictures go from the root of the project too. One from elsewhere on the disk is
copied in the project when the variant is kept, with all the files that are worn with it, and the
changes then say the copy.

- **The folder** is `kassets/textures/<name>-<number>/`. The name is the one of the first file, in the
  order of [the roles](changes.md#a-texture), written as for a variant. The files keep theirs; when
  two of them have the same one, the second starts with `2-`.
- **The number** is made from the names and the content of the files, so the same ones are one folder,
  whoever copies them: the 16 first digits of `LC_ALL=C sha256sum * | sha256sum` there. (`sha256sum`
  writes a name that holds a `\` in its own way: here it is as it is.)
- **What is there is never written over.** A copy that was painted again stays, and is no longer the
  same: the next one goes in `<name>-2-<number>`. Other files beside the pictures do not count.
- **All of it or nothing.** The files are copied in a hidden folder (`.copy-…`), which gets its name
  when they are all there. When one of them is missing, nothing is copied and the variant is not kept.
- They are among the textures of the project, to be chosen for another model. They are not looked at
  [for the pictures of a model](textures.md): to keep a variant changes no model.
- Nothing removes them, as another branch may use them. The one exception is a `Keep` that is undone:
  the copies it had just made go with it, when they are as they were copied and nothing else in the
  project, nor what is tried in the window, has them.

A variant written by hand may name a picture from elsewhere. It is worn where it is, and copied the
next time the variant is kept over. What is not known in a texture goes away when it is copied,
as when another one is put in its place.

## How it is written

- What is not known is kept, with the comments, as [for the changes](changes.md#how-it-is-written).
  `version`, `name`, `model`, `content` and `size` come first. The ends of lines stay `\r\n` where they are.
- A rename changes the name and no other byte.
- **The file is compared, to the byte, with what was read of it** just before it is written over,
  renamed or removed. When it is not the same, nothing is done and it is said.
- It is replaced in one step, with the same rights. A read-only file is not replaced nor removed.
- **One that is not understood is said, with its path, and left where it is**: it is not TOML, `name`
  or `model` is wrong or absent, it takes more than 8 MiB, or it is of a later version.
- Nothing is written out of `kassets/`, whose folders are made with the first thing that is kept. No
  link is followed there, neither for a folder nor for a variant.
- A variant that is deleted can be put back, to the byte, unless another file took its place or
  another variant of the model took its name.
- One that was just kept can be taken back, to the byte too, unless its file was written since: it is
  as it was before, or is not there when it was new.
- After a crash, a hidden file or folder may stay beside, `.blue-seat-8s6p.toml.…` or `.copy-…`. It
  is never read, and can be removed.

To list the variants, only the first 64 KiB of each are read, and the changes are not looked at: one
that is damaged further is found when it is opened. The first 100,000 entries of the folder are looked
at, and it is said when there are more.
