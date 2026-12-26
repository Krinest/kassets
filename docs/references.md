# The references of a model

A reference is a picture that a model is compared with, a photograph or a capture from another tool, kept
with where the model was looked at from. The picture and the camera are found again together: once the model
is changed, it is looked at from the same place.

Each one is two files of the project, which are yours, by the same rules as [the variants](variants.md):

```text
kassets/references/photo-of-the-shop-nhkd.toml
kassets/references/photo-of-the-shop-nhkd.jpg
```

```toml
version = 1
name = "Photo of the shop"
model = "seats/chair.fbx"
picture = "photo-of-the-shop-nhkd.jpg"
camera = { target = [0.02, 0.43, 0], yaw = 32.5, pitch = 8.25, distance = 2.6, field_of_view = 40, model_scale = 1 }
place = "over"
opacity = 0.5
move = [0.04, -0.1]
scale = 1.2
```

| Key | Value |
|---|---|
| `version` | `1`. Without it, the first one. It is raised when one of the values below changes its meaning, and only then. A reference of a later version is said, and never written over |
| `name` | Any text of 1 to 120 characters on one line. Two references of a model do not have the same one, whatever the case and the accents |
| `model` | The path of the model, or of the script that makes it, from the root of the project |
| `picture` | The picture, which is beside the file and has its name but for the end: `.png`, `.jpg`, `.jpeg` or `.webp` |
| `camera` | The one of [`ka render --camera`](cli.md#render), with the same limits: the point looked at and the distance in metres, the angles in degrees. With the same size, the same pixels. `model_scale` is [below](#on-a-model-whose-size-is-corrected) |
| `place` | `beside` the view, or `over` it |
| `opacity` | Over the view, from 0 to 1 |
| `move` | Over the view: how far the middle of the picture is from the one of the view, to the right then down, in shares of the height of the view. From -100 to 100 |
| `scale` | Over the view: the height of the picture, 1 being the one of the view. From 0.01 to 100 |

**All of them are written, and all of them have to be there** but for `model_scale`, those that are for a picture over the view
too: they wait for the day it is put there.

[`ka references`](cli.md#references) lists them, adds, renames and deletes them.
[`ka render --reference`](cli.md#a-reference-of-the-model) draws the model from the camera of one. The window
[tries, keeps and changes them](window.md#a-picture-of-reference).

## On a model whose size is corrected

The lengths of a camera are in metres, and the project may [correct the size](kassets-toml.md#scale) of the
model once the reference is kept. `model_scale` says how many times the size of its file the model had: when
it has another one now, the point looked at and the distance are that many times farther, and the picture lies
on the model as it did. The file is not written again, and once the correction is taken back, the camera is the
one that it says.

- It is the only key that may not be there: Kassets writes it since 1.1. Without it, nothing says the size the
  model had, and the camera is the one that is written. `Take this camera`, in the window, writes it.
- An older Kassets does not know it: it takes the lengths as they are written, which are right for the size of
  then. When it keeps another camera, the key goes with the one of before.
- It is not written when `kassets.toml` is not understood, for the size of the model is then not known.
- When it would put the camera farther than any may be, the one that is written is taken.

Nothing is measured between the picture and the model, and the camera is not found from the photograph: it is
the one that was given.

## The picture

It is a PNG, a JPEG or a WebP that does not move, known by what it holds and not by its name. It is read whole
before anything is written: one that is damaged, cut short or too large is refused, with its name. The limits
are those of the textures: see [broken and hostile files](hostile-files.md).

**It is copied, and the original is never written.** The original may be moved or deleted then. The copy stays
out of `kassets/textures/`, and is not one of the textures that a part can take.

**The copy has the bytes of the original, to the last one.** A photograph may say where and when it was taken,
and with what: all of it is then in the project, and in its repository for whoever reads it. Remove it before
the picture is added if that is not wanted.

Of all that, Kassets reads one thing: how the camera was held (the `Orientation` of the EXIF), to show the
picture upright. The place, the date and the rest are neither read nor shown.

## Beside and over

- **Beside**, the picture is at the right of the view, whole, as high as the view and with its own proportions.
  One that would be wider than 8192 pixels is made smaller, in the middle of the height.
- **Over**, its middle is on the middle of the view, then moved. What is out of the view is cut. The colours are
  mixed as they are written in a picture: at 0.5, black and white give 128.

In the window, the picture that is beside has half of the view, and is in the middle of that half.

## One without its model, or its picture

A model may have moved, or be on another branch. Its references are kept, and `ka references` says that the
model is not there. Correct the line `model` to give one to the model that took its place.

One whose picture is not there is said too. Its camera serves all the same.

## What is as for a variant

- [The root of the project](variants.md#the-root-of-the-project): `kassets/references/` is enough to say where
  it is.
- [The name of the files](variants.md#the-name-of-the-file) is made once. A rename changes the line `name`, and
  neither file has another name.
- [How they are written](variants.md#how-it-is-written): beside then renamed, compared first to the byte with
  what was read, and never through a link. What is not known, the comments and the ends of lines stay.
- One that is not understood is said, with its line, and left where it is. The others are read.

The picture is written before the file, and leaves after it: what is listed has its picture. Deleting a
reference removes both, or none.

A file of 64 KiB or more is not read as a reference.
