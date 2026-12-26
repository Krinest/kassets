# Image tests

A test draws a scene without a window and compares it with a picture kept in the repository. CI has
no graphics card: Mesa's lavapipe, a Vulkan driver that runs on the processor, draws there.

## What was measured

The scene is in `crates/kassets-render/tests/images/`: a cube with a texture and a normal map, a
sphere, a face of glass, 256 x 256 pixels, 4 samples. The difference of a pixel is that of its
channel that moved the most, out of 255.

| Compared | Largest | Pixels above 1 | 2 | 4 | 8 |
|---|---|---|---|---|---|
| Ten pictures in one process, on two devices | 0 | 0 | 0 | 0 | 0 |
| Two CI runs | 0 | 0 | 0 | 0 | 0 |
| Mesa 23.2 (Ubuntu 22.04) and Mesa 25.2 (Ubuntu 24.04) | 0 | 0 | 0 | 0 | 0 |
| Lavapipe and an NVIDIA GeForce RTX 3070 Ti | 7 | 753 | 152 | 8 | 0 |

With the card, the 152 pixels above 2 are on the texture (122) and on edges (30). Behind the glass
and on the sphere nothing goes above 2, and the flat background is the same.

A picture takes about 10 ms on CI and the first of a device about 90 ms, up to 340 ms for the first
of a machine. Installing the driver takes 15 to 30 seconds of a job.

The runs had the same processor (AMD EPYC 7763). Another model was not measured.

## The tolerance

A pixel has changed when it moved by more than **2**. A picture is refused when more than **16**
pixels have changed. Lavapipe needs none of it today: this leaves room for another version of it.
What it still refuses, on CI:

| Change | Largest | Changed pixels |
|---|---|---|
| The light turned by 2 degrees | 5 | 966 |
| The normal map inverted (its green) | 123 | 8682 |
| A side of the cube missing | 122 | 1583 |
| One triangle of the sphere missing | 75 | 78 |

What touches 16 pixels or fewer, or moves the whole picture by 2 or less, passes: a test for such a
detail comes close to it. This tolerance does not hold between lavapipe and a card, so a kept
picture is always one of lavapipe.

## The renderer

`model.rs` draws the demo chair and small models with the renderer itself. Two of its pictures are
kept: `chair.png`, 384 x 384, and `materials.png`, 384 x 256, with metal and plastic from smooth to
rough, glass, bumps and holes. `parts.rs` asks what is under a point and draws outlines, and keeps
two more of the chair, 384 x 384: `chosen.png` and `chosen-base.png`. `changes.rs` changes parts, and
keeps `changed.png`, the chair with two tints, a metal and a hidden armrest. `worn.rs` gives textures to parts, and keeps `dressed.png`, the
chair with a wood on its legs and bumps on its seat. `layers.rs` measures each mask against what the
core says of the same points, and keeps `layered.png`, the chair with dust, dirt, patches and worn
edges. `export.rs` draws a model with its changes beside the GLB it is exported to, and keeps
`exported.png`, the two chairs side by side. `specks.rs` compares a picture that repeats with a box whose tiles are true squares, each of one
colour. `solids.rs` draws the shapes of a [script](scripts.md#the-shapes), and keeps `solids.png`, `seat.png` and
`star.png`. `colours.rs` reads boards whose corners have colours, and compares them
with a material of the same colour. `scripts.rs` runs the script of the demo chair, and keeps `scripted.png` and `scripted-legs.png`, seen
as `chair.png`. `two.rs` puts two models in one picture, and compares each side with the picture of its model
alone. The other tests measure what
they are about in the picture: a height, a colour, the share of flat pixels.

A renderer takes seconds to make with lavapipe, so these tests share one, except those about devices.
`how_long_a_picture_takes` prints the times of the chair at 1280 x 800, and fails for none of them:

| Step | On CI |
|---|---|
| The renderer made, once for a device | 2.6 s |
| The chair prepared, away from the card | 0.8 s |
| The chair sent to the card | 0.9 s |
| Its first picture, with its shadows | 6.5 s |
| The next ones, with another camera | 1.4 s |

`how_long_an_image_with_layers_takes` does the same for the layers, on every part of the chair at 1280 x 800:

| Layers | An image, on CI | Until the first whole one |
|---|---|---|
| None | 0.65 s | |
| One, a colour | 0.96 s | 0.34 s |
| Five, with two pictures each and the five masks | 1.03 s | 4.1 s |

What is waited for is made in the background: the pipelines, the pictures, and the edges and hollows
of the chair, which take most of it here.

## What is drawn otherwise without a card

Textures are filtered along the side they are seen from (anisotropy, 8 times) on a card only. Lavapipe
23.2 has a defect there: where this filter mixes two levels of a texture, it reads some pixels far from
their place, and a repeated picture has specks of a wrong colour. With `anisotropy_clamp` at 1 they are
gone, and the pictures are those of lavapipe 25.2, which leaves the filter out by itself. A texture seen
from its side is thus a little softer in a picture made without a card.

## Rules

- The driver is chosen, never guessed. Without lavapipe the tests fail and say what was found; they
  are never skipped.
- `tools/packages.sh driver` sets `LP_NATIVE_VECTOR_WIDTH` to 256. With 128, Mesa 23.2 draws
  black stripes over textures.
- A kept picture is small (256 pixels, 384 for those of the renderer), in `tests/images/kept/`, and
  listed in `PROVENANCE.md`.

## When a picture is refused

The test prints the figures and writes `<name>-obtained.png` and `<name>-difference.png` (16 times
brighter) in `target/image-tests/`. CI gives them in the artifact `refused-pictures`, in a folder for
each share of the tests when several have some, or, without room for one, at the end of the job's log, as a `tar.gz` in
base64. To take them from the log:

```
gh api --allow-escape-sequences repos/{owner}/{repo}/actions/jobs/<job>/logs | cut -c30- \
  | sed -n '/^BEGIN-PICTURES/,/^END-PICTURES/p' | grep -v PICTURES | tr -d ' \r\n' \
  | base64 -d | tar -xz
```

When the change is wanted, the picture obtained replaces the kept one in the same pull request,
after a look at both. When it is `chair.png` or `materials.png`, the thumbnails that users have kept are
wrong too: `VERSION` in `thumbnails.rs` goes up, and a test fails until it does. A change that shows in
neither has nothing to remind of it: raise it then too.

## On a card

`KASSETS_TEST_DRIVER=card` draws on the graphics card. The comparison with the kept picture is then
refused, and its figures are the distance between the two.
