# Thumbnails

Each model of the opened folder has a small picture, made in the background and kept. `Thumbnails`,
in `kassets-render`, makes, keeps and gives them. It opens no window and knows none.

## The picture

The one `ka render` gives without options: three quarters view, usual light and ground. One size,
384 x 288: a tile of the largest grid, 185 x 139, on a screen of scale 2. Whoever shows it smaller
reduces it. Textures are read whole, then kept up to 1024 pixels on a side, and look from close as [the
project says](kassets-toml.md#render).

The model has the size its file says, also when the project [corrects it](kassets-toml.md#scale): framed
whole and without a ruler, it gives the same picture. So a correction makes none again.

## The size of the model

A model is read to be drawn, and the size that its file says is kept with its picture:
`Thumbnails::size` gives it, for a model out of sight too, once its file of the cache was looked at. It is
the width, the depth and the height in metres, to the micrometre, and never the
[corrected](kassets-toml.md#scale) one. That of a script is of its light model. What shows nothing has none.

A picture that was kept before sizes were is shown as it is. Its model is read again in the background,
when its turn comes, only to add the size: nothing is drawn. When it cannot be read, the picture stays
without a size, and it is tried again when the folder is opened again.

From these sizes, `Sizes::proposed` of `kassets-core` says what to correct for a model that is under 1 cm
or over 1 km: the highest folder where a quarter of the models are as strange and none has an ordinary
size, or else the model, and a factor. It reads nothing. An ordinary size is over 50 cm beside what is too
small, under 5 m beside what is too large. The factor is 100, or 1000 when the middle one of the models
would still be under 1 cm; 0.01, or 0.001 when it would still be over 20 m. Scripts, which are in metres,
count in no folder, and a model that is corrected already has nothing proposed.

## What a script places

What a script places itself, the [models it is made of](assemblies.md#what-it-is-made-of) that it places directly, is
kept with its picture in the same way: `Thumbnails::placed` gives it for every model whose file of the cache was looked
at, and `Cache::placed` reads it without decoding the picture, for [`ka search`](cli.md#search). Each is a path from the
root of the opened folder, or none for a model that stays in its script, a name, and how many times it is placed. A path
out of the folder, or that is no path below it, makes the file of the cache wrong: it is made again. A file places
nothing, and so does a script that shows nothing. What the script [says it is](assemblies.md#what-a-script-says-it-is),
`asset`, `assembly` or nothing, comes after it, then whether it is of use alone, `standalone`. Both go with it
everywhere.

A picture of a script kept before that, before what it says it is or before `standalone`, is read again in the
background to add them all, as for its size. Until then, and for a script that could not be read, it is not known: the
window says nothing of it.

## In what order

1. The models in sight, the last ones asked for first. A new request takes the place of the one before.
2. The other models of the folder.

One is made at a time, and the window is told when one in sight begins and when it is there, and when
any file is seen to have no shape. None starts, and the one being made waits between two steps, while
the model that is looked at is read.
When a device is lost, what was asked for waits for the next one.

## The device

The thumbnails are drawn with the device of the window: a second one would cost its own memory for as
long as the window is open. So that no image of the interface is late:

- the card is given small pieces, as for the model that is looked at, each waited for before the next
  one;
- nothing waits inside wgpu. It holds a lock while it waits, and showing an image needs that lock. The
  device is asked every millisecond instead.

A model leaves the card with its thumbnail. What all of them need there is freed after ten seconds
without one to draw.

## Where they are kept

`kassets/thumbnails/<version>/` in the user's cache folder: `$XDG_CACHE_HOME`, or `~/.cache`. A file
for each model, named after a hash of the opened folder and of the path of the model. There is no list
beside them. The folder can be deleted at any time, also while a window is open.

- A file is written beside, then renamed: two windows may keep the same one.
- A folder that is full or cannot be written loses the cache, not the window: the models in sight still
  get their picture, and the others are not made only to be lost.
- 512 MiB at most, all versions together. Past it the ones used the longest ago go, down to nine tenths.
  The date of a file is the day it was last used.
- In memory, 96 MiB of pictures at most, unless those in sight take more: they never go. One that is
  made out of sight is not held there when the disk keeps it: it is read again once it is looked at, as
  after a new start.

## When one is made again

When any of these changed:

- the size or the date of the model, or of a file it is made of: textures, geometry;
- a file of geometry that was missing, or the pictures that the folder holds for the names the model
  looks for, without those that are
  [kept with other models](textures.md#a-material-without-any-picture);
- the version of the pictures, `VERSION`: see [`image-tests.md`](image-tests.md).

When the project has sharp textures, its pictures have files of their own: those that were smooth stay,
and are there again at once if the project goes back to them. A project that says nothing keeps the ones
it had.

A file that changed while the model was read has its model made once more.

While a folder is open, the watch says what to look at:

- a file that is saved again: only the models known to be made of it are looked at, those in sight
  first and the others in the background;
- a picture or a geometry that comes or goes: every model is looked at, as any of them may look for
  it by its name. So is it when some changes were lost, or when a folder that is not watched whole is
  compared with the disk;
- a model that is taken away is not looked at: the picture it had stays until it leaves the list.

To know it costs, for each model: a file of the cache to open and read, then one question about the
model, one more when it looks for pictures by a name, and one about each file it is made of. No model
is read. The folder is listed once, for all the models together. For ten thousand models with four
textures each, all named by their models, that is ten thousand small files read and some fifty thousand
questions, away from the interface and those in sight first.

## What was measured

On CI, in a build of development, with a driver that draws with the processor:

| What | |
|---|---|
| The thumbnail of the demo chair, against the usual picture of that size | The same, to the pixel |
| Its file | 11,586 bytes |
| What JPEG changes in it | 0.45 out of 255 for a channel, on average |
| Knowing that a kept one is still right, for a model with four textures | 0.07 ms, so 0.7 s for ten thousand |
| The same, and its picture decoded | 10 ms |
| The first one made, with the renderer | 17 s, nearly all of it drawing without a card |

The files had just been written: a disk that has to look for them takes longer. The time on a graphics
card, and that no image of the window is late, were not measured: there is no card on CI.

In a folder of five thousand models, a test holds that without a cache only those in sight are made, each of
them once: see [the large models](window.md#large-models).

## A model without a picture

One that has no shape, only an animation, or that cannot be read is kept too, with why in a sentence. It
is not tried again until it changes, or until Kassets does. A failure that is not the one of the
file is not kept: rights, a disk that is away, no memory left on the card.

## The pictures of the textures

Those that the window proposes for a part have a small picture too, made by `Thumbnails::of_textures`
and kept in the same place, under the same limits, with the same rules. What is not the same:

- it is the texture itself made smaller, 256 pixels on its longest side and never larger than it is.
  Nothing is drawn, and no card is needed. It is shown opaque;
- only those in sight are made: the rest of the folder is not read;
- the size of the picture is read first. One that would take more memory than the
  [limits](hostile-files.md) allow is not decoded, and is said not to be shown;
- one from elsewhere on the disk is read as the file that was chosen, and leads to no other.

## What is found there is not trusted

A file is refused, and its model made again, unless it is whole, about this very model, inside the
opened folder and of the one size that is written. That is known before a pixel is decoded.
A size that makes no sense, negative or without end, is none: the picture stays, and gets another one.
