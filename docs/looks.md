# The looks of a project

A look is what a part looks like, without the part: it can be put on any other one, of the same model or
not. Kept under a name, it is a file of the project, which is yours, by the same rules as
[the variants](variants.md): put it in Git, read it, correct it by hand.

```text
kassets/looks/dark-silk-23ab.toml
```

```toml
version = 1
name = "Dark silk"
texture = { color = "textures/silk_color.png" }
tint = "#0a141e"
roughness = 0.25

[[layer]]
id = 1
name = "Dust"
strength = 0.4
mask = "everywhere"
tint = "#c8c8c8"
```

| Key | Value |
|---|---|
| `version` | The one of [the changes](changes.md#how-it-is-written), by the same rules. Without it, the first one |
| `name` | Any text of 1 to 120 characters on one line, as for a variant |
| `texture`, `pattern`, `tint`, `roughness`, `metallic` | As in [a change](changes.md#the-settings). None of them has to be there |
| `[[layer]]` | [The layers](changes.md#the-layers), from the lowest to the highest, as in a change |

There is neither a place nor `hidden`: a look does not say where it was, nor whether the part was hidden. It says
nothing of the settings of a script.

## What is taken of a part

All that is seen on it: what was changed, and for the rest what its model says. A part that nobody touched has a
look too.

- **A picture that is a file stays where it is**, and the look gives its path.
- **A picture inside a model is written as a file of its own**, out of the project: see
  [below](#the-pictures-that-are-inside-a-model). It is written as [an export](scripts.md#a-model-with-its-changes)
  writes it: with its value in it, and grey for what is one number.
- A colour, a roughness or a metal without a picture is a number.

These stay with the model, and what is lost is said: how a picture is laid on the surface and how strong its
bumps are, a WebP inside a model, which is not worn. So do the holes, the glass and the light a part gives off:
they are of the part, and the one that takes the look keeps its own.

## The pictures that are inside a model

**To copy a look writes nothing in the project.** The pictures go in the state folder of the user (XDG), beside
[the trials](changes.md#where-a-trial-is-kept): `kassets/pictures/<name>-<number>/`, named and written as
[the textures of a project](variants.md#textures) are.

- They are then textures from elsewhere: they come in the project, in `kassets/textures/`, once the look is kept, or a
  variant that wears it. A `Keep` that is undone takes them away again.
- The same pictures are written once.
- **Nothing removes them**: a trial of any model may wear them. A folder that is removed by hand is written again the
  next time the look is copied; what is only tried does not find its picture meanwhile, and what is kept has its own.
- Without a home there is no such folder: a look that needs it is not taken, and it is said.

## What a look does to a part

It takes the place of all that was changed on the part, layers included. What the look does not say is as the model
of that part says: a look without a picture is a tint on a part that has one, and keeps its pattern, as any
tint does. A part that is hidden stays hidden.

**It is a copy.** A look that is changed, renamed or deleted later changes no part that took it.

## From one window to another

A look that is copied is a text in the clipboard of the desktop: a first line that says what it is, then the text
above, with a `folder` in place of the name, from which the paths of the pictures go. Another window of Kassets reads
it, on another project too: the pictures are then from elsewhere, and are copied once something is kept. Any other
text does nothing.

## What is as for a variant

- [The root of the project](variants.md#the-root-of-the-project): `kassets/looks/` is enough to say where
  it is.
- [The name of the file](variants.md#the-name-of-the-file) is made once. A rename changes the line `name`.
- [How it is written](variants.md#how-it-is-written): beside then renamed, compared first to the byte with
  what was read, never through a link, and put back as it was once it was deleted. What is not known and the
  comments stay.
- A texture from elsewhere is copied in the project when the look is kept.
- One that is not understood is said, with its line, and left where it is. The others are read. A value that is
  wrong is left out, and the rest of the look is there.

[`ka looks`](cli.md#looks) lists them, and renames or deletes one. A file of 64 KiB or more is not read as a look.
