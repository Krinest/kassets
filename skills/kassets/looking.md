# Looking at a model

`ka render` draws one picture and opens no window. Open it with whatever shows you images. If nothing does, say that you
did not see the model, and do not say what it looks like.

## From where

```sh
ka render bench.kasset --output /tmp/bench.png --force
ka render bench.kasset --view front --output /tmp/bench-front.png --force
ka render bench.kasset --view left --output /tmp/bench-left.png --force
ka render bench.kasset --view eye-level --distance 2.5 --output /tmp/bench-eye.png --force
```

- **Three quarters** first: the whole of it. **Front and side** for the proportions. **Eye level** to know what a person
  would see, for what is as large as a room.
- `--grid` draws the ground every 10 cm. `--size 1600x1200` when a detail matters.
- A setting has to be looked at too: at both of its ends when it changes the shape.

```sh
ka render bench.kasset --set width=0.6 --set back=false --output /tmp/bench-small.png --force
```

- For a detail, `--json` gives the `camera` of the picture. Give it back with less `distance` and another `target`:

```sh
ka render bench.kasset --camera '{"target":[0.5,0.45,0],"yaw":30,"pitch":15,"distance":1.2,"field_of_view":30}' --output /tmp/bench-end.png --force
```

## Where the person looks

When the person says "look, there", ask them for the line of the window: `Copy the command`, in the menu at the end of
the bar under the picture. It is the `ka render` line that draws what they see, with their camera, their light and what
they try. Run it in the folder that the window has opened, and look at the picture that its `--output` names. The window
says, as it copies it, what the line does not draw: ask for that too.

## What to look for

In this order, and in words:

1. **The size and the proportions.** Would a person sit on it? Is one part too large for the others?
2. **What floats, what goes through**, what ends in the air, what is upside down.
3. **What is missing** that anyone would expect: feet, handles, a back to a cupboard.
4. **The edges and the thicknesses**: does it look cut out of paper?
5. **The materials**: too shiny, a picture that is too large or runs the wrong way.

Correct one or two things, and draw the same picture again. When you no longer know whether it is better, put both side by
side:

```sh
ka render bench.kasset --beside bench.kasset --other-set lean=20 --output /tmp/bench-two.png --force
```

## With a picture to follow

A picture that the person gave can be kept beside the model, with where it was taken from. It is written in the project,
so ask first, or when they gave it for that:

```sh
ka references add bench.kasset photo.png --name photo --view three-quarters
ka render bench.kasset --reference photo --with-reference --output /tmp/bench-photo.png --force
```

The two are then in one picture. Compare from the outside in: the outline, then where the parts meet, then the
thicknesses, then the materials. **What the picture does not show is a guess**: the back, the inside, the exact size. Say
which ones you made.
