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

A step that gives several files stops the search: none is chosen, and they are reported.

## A material without any picture

Files named after the material are used, or after the model when it has a single material:
`<name>_<role>.<extension>`, where `_` may be `-`, a space or a dot. Case and separators do not
count, and the prefixes `T_` and `TX_` of a file, `M_`, `MI_` and `MAT_` of a material, `SM_` and
`SK_` of a model may be left out.

| Role | Ends of names |
|---|---|
| Colour | `basecolor`, `base_color`, `basecolour`, `albedo`, `diffuse`, `diff`, `color`, `colour`, `col`, `bc`, `albedotransparency`, `basemap` |
| Normal map (OpenGL) | `normal`, `normals`, `normal_gl`, `normal_opengl`, `nrm`, `nor`, `nor_gl`, `n` |
| Roughness | `roughness`, `rough`, `rgh` |
| Metal | `metallic`, `metalness` |
| Occlusion | `ao`, `occlusion`, `ambient_occlusion` |
| Light given off | `emissive`, `emission`, `emit` |
| Opacity | `opacity`, `alpha` |
| Occlusion, roughness, metal in red, green, blue | `orm`, `arm`, `occlusion_roughness_metallic` |

These are reported and never used as something else: `gloss`, `glossiness`, `smoothness`, `smooth`,
`metallic_smoothness`, `normal_dx`, `normal_directx`, `nor_dx`, `mask`, `maskmap`, `rma`, `mra`,
`specular`, `spec`, `height`, `displacement`, `disp`, `bump`.

- The pictures are those of the first of these places that has one to use: the folder of the model,
  the folders under it, the rest of the opened folder.
- Two pictures for a role: none is used, and they are reported.
- A material with a picture of its own, even a missing one, is left as it is.
- A picture used this way gives the whole value: colour, roughness and metal become 1.

## Files that Git LFS did not download

A picture that is only the pointer of Git LFS is reported as missing, with the command to run
(`git lfs pull`). No other picture takes its place.

## Limits of the search

The folders past that of the model are only read when something was not beside it. A search sees at
most 100,000 files and folders, 16 folders deep, follows no link to a folder, enters no hidden
folder, and never reads outside the opened folder. Many materials of one name and many pictures of
one name are looked at ten times that many times in all. A limit that is reached is reported. An opened
folder is listed once. The window lists it again when a picture comes or goes.
