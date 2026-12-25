# How textures are found

Many models name their pictures by a path of the machine they were made on, or do not name them at
all. Kassets looks for them by name, with nothing to set. No picture is opened to decide.

`ka inspect` says how each file was found: `path` (where the model says), `name`, or `role`.

## A picture that is named but not there

The name of the file is kept, the path is dropped. The first step that gives one file wins:

1. the same name, whatever the case, in the folder of the model, then in the folders under it, then
   in the whole opened folder;
2. the same name with the extension of another kind of picture (`png`, `jpg`, `jpeg`, `tga`, `tif`,
   `tiff`, `bmp`, `webp`, `dds`, `exr`, `hdr`), in the same order.

A name with the extension of an editor or of a format that is not read (`psd`, `psb`, `xcf`,
`kra`, `clip`, `ase`, `aseprite`, `spp`, `ai`, `svg`, `ktx`, `ktx2`, `gif`, `iff`, `pcx`, `sgi`,
`pict`), or with no extension, goes to the second step: such a file is never the one chosen. Any
other file is not searched for.

What Kassets copied in `kassets/textures/` for a [variant](variants.md#textures) is not looked at.

A step that gives several files stops the search: none is chosen, and they are reported.

## A material without any picture

Files named after the material are used, or after the model when it has a single material:
`<name>_<role>.<extension>`, where `_` may be `-`, a space or a dot. Case and separators do not
count, and the prefixes `T_` and `TX_` of a file, `M_`, `MI_` and `MAT_` of a material, `SM_` and
`SK_` of a model may be left out.

| Role | Ends of names |
|---|---|
| Colour | `basecolor`, `base_color`, `basecolour`, `albedo`, `diffuse`, `diff`, `color`, `colour`, `col`, `bc`, `albedotransparency`, `basemap` |
| Normal map (OpenGL) | `normal`, `normals`, `normal_gl`, `normal_ogl`, `normal_opengl`, `nrm`, `nrm_gl`, `nor`, `nor_gl`, `n` |
| Roughness | `roughness`, `rough`, `rgh` |
| Metal | `metallic`, `metalness` |
| Occlusion | `ao`, `occlusion`, `ambient_occlusion` |
| Light given off | `emissive`, `emission`, `emit` |
| Opacity | `opacity`, `alpha` |
| Height | `height`, `heightmap`, `displacement`, `disp` |
| Occlusion, roughness, metal in red, green, blue | `orm`, `arm`, `occlusion_roughness_metallic` |

These are reported and never used as something else: `gloss`, `glossiness`, `smoothness`, `smooth`,
`metallic_smoothness`, `normal_dx`, `normal_directx`, `nrm_dx`, `nor_dx`, `mask`, `maskmap`, `rma`,
`mra`, `specular`, `spec`, `bump`. So is a picture of height: a material of a model holds none.

- The pictures are those of the first of these places that has one to use: the folder of the model,
  the folders under it, the rest of the opened folder.
- In the rest of the opened folder, a picture kept with other models is theirs: `Material` or `Glass`
  is a name that many models share. The nearest folder above the picture that holds a model, or a
  script that gives one, says whose it is: it is only used for the models of that folder and of those
  under it. When there is no such folder, as with `models/` beside `textures/`, it is shared and any
  model may use it. Those of other models are left out before the pictures of a role are counted.
- Two pictures for a role: none is used, and they are reported.
- A material with a picture of its own, even a missing one, is left as it is.
- A picture used this way gives the whole value: colour, roughness and metal become 1.

## The textures of the opened folder

Every `png`, `jpg`, `jpeg` and `tga` of the opened folder, by folder, with the limits below. A link
that leads out of the folder is left out. Only the names are read.

## The files that go together

A texture that is chosen brings those of the same folder that have the same name before the word for
what they are for. The words are those of the table above, and the same files come whichever of them
is chosen.

| What is written | Example |
|---|---|
| Short words, the size after | `old_planks_diff_2k.jpg`, `old_planks_nor_gl_2k.png`, `old_planks_rough_2k.png`, `old_planks_arm_2k.png` |
| Long words, the size and the kind of file before | `Planks012_1K-JPG_Color.jpg`, `Planks012_1K-JPG_NormalGL.jpg` |
| Long words of an exporter | `T_Bench_Base_Color.png`, `T_Bench_OcclusionRoughnessMetallic.png` |
| Words with dashes or spaces | `red-clay-albedo.png`, `red-clay-normal-ogl.png` |
| The size, then `METALNESS` or `SPECULAR` for the whole texture | `Slate_COL_2K_METALNESS.jpg` |
| A variant after the word: a number, a letter, `var1`, `v2` | `felt_col_01_1k.png`, `rug_normal.1001.png` |
| A plain colour after the word for the colour | `felt_color_red.png` |

- **Case and the kind of separator do not count, where the separators are does**: `tile_1_1` is not
  `tile_11`.
- **A size** is written `2k`, `2048` (a power of two from 256) or `2048x2048`. The same size comes
  first, then the only one there is.
- **Several colours share the rest.** Anything else of another variant is of another texture, and a
  normal map does not choose among several colours.
- **Two files for one use**: the one of the same kind of file as the one chosen, or none.
- The three in one comes when one of the three has no file of its own.
- `rough`, `metal`, `smooth`, `arm`, `mask` and `n` name things too: `rock_rough_01`, `chair_arm`.
  They are believed only beside the colour of the same texture, and not when another file says that it
  is the name of a texture, as `chair_arm_normal` does. `metal` is not used for a material without
  any picture.
- **What is not sure brings nothing.** A name that says nothing is alone, as a colour. So is a word
  stuck to the name (`WoodNormal`), a variant before the word (`felt_red_color`), or a file of
  another folder.
- A file that is known and not read, as gloss, brings the others and is not used itself.

For a file from elsewhere on the disk, the names beside it are read, and nothing else.

In the window, those that go together are one texture, known by its colour and named as it is without
the word for it: `old_planks`. A file that is no colour and has none is not proposed there.

## Files that Git LFS did not download

A picture that is only the pointer of Git LFS is reported as missing, with the command to run
(`git lfs pull`). No other picture takes its place.

## Limits of the search

The folders past that of the model are only read when something was not beside it. A search sees at
most 100,000 files and folders, 16 folders deep, follows no link to a folder, enters no hidden
folder, and never reads outside the opened folder. Many materials of one name and many pictures of
one name are looked at ten times that many times in all. A limit that is reached is reported. An opened
folder is listed once. The window lists it again when a picture comes or goes, and not when a model
does: whose the pictures are is then seen the next time it is listed.
