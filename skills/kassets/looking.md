# Looking at a model

`ka render` draws one picture and opens no window. Open the picture with whatever shows you images. If nothing does, say
that you did not see the model, and do not say what it looks like. These pictures are yours: write them in a temporary
folder, not among the files of the project.

## From where

```sh
ka render bench.luau --output bench.png --force
ka render bench.luau --view front --output bench-front.png --force
ka render bench.luau --view left --output bench-left.png --force
ka render bench.luau --view eye-level --distance 2.5 --output bench-eye.png --force
```

- **Three quarters** first: the whole of it. **Front and side** for the proportions. **Eye level** to know what a person
  would see, for what is as large as a room.
- `--grid` draws the ground every 10 cm. `--size 1600x1200` when a detail matters.
- A setting has to be looked at too: at both of its ends when it changes the shape.

```sh
ka render bench.luau --set width=0.6 --set back=false --output bench-small.png --force
```

- For a detail, the camera that `--json` gives is written back with less `distance` and another `target`.

## What to look for

In this order, and in words, as "the back is too thin for its height":

1. **The size and the proportions.** Would a person sit on it? Is one part too large for the others?
2. **What floats, what goes through**, what ends in the air, what is upside down.
3. **What is missing** that anyone would expect: feet, handles, a back to a cupboard.
4. **The edges and the thicknesses**: does it look cut out of paper?
5. **The materials**: too shiny, a picture that is too large or runs the wrong way.

Correct one or two things, draw the same picture again, and compare the two. When you no longer know whether it is
better, put both side by side:

```sh
ka render bench.luau --beside bench.luau --other-set lean=20 --output bench-two.png --force
```

## With a picture to follow

A picture that the person gave can be kept beside the model, with where it was taken from. It is written in the project,
so ask first, or when they gave it for that:

```sh
ka references add bench.luau photo.png --name photo --view three-quarters
ka render bench.luau --reference photo --with-reference --output bench-photo.png --force
```

The two are then in one picture. Compare from the outside in: the outline, then where the parts meet, then the
thicknesses, then the materials. **What the picture does not show is a guess**: the back, the inside, the exact size. Say
which ones you made.
