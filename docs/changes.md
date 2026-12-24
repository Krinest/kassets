# The changes of a model

What is changed on a model is kept as the differences from the model as it was opened, and nothing
else. This is their form as text, which a person can read and correct. Which file holds it is said
where that file is.

```toml
version = 1

[[change]]
on = "model"
roughness = 0.35

[[change]]
on = { material = "Metal" }
tint = "#8a5a3c"

[[change]]
on = { object = "chair/frame/leg#2" }
hidden = true

[[change]]
on = { object = "chair/frame", material = "Metal" }
tint = "as opened"
metallic = 1.0
```

## `on`: the place

| `on` | What it is |
|---|---|
| `"model"` | The whole model |
| `{ material = "…" }` | A material wherever it is. An empty name is for the surfaces without a material |
| `{ object = "…" }` | An object and all it holds |
| `{ object = "…", material = "…" }` | A material on the surfaces of that object, without what the object holds |

The names are the `path` of a part and the `key` of a material, as `ka inspect --json` gives them.

**When the model is exported again**, each change finds its place by these names. One that finds
nothing is kept, and waits. A new order of the file changes nothing, except between objects of the
same name in the same parent: `leg` and `leg#2` are told apart by their order alone, so two of them
that are swapped swap their changes, and one that is taken away gives its changes to the next.
An object that is renamed or put in another one leaves its changes behind. Different names are what
saves from it.

## The settings

All can be left out: what is absent is left to a wider place, and then to the model.

| Setting | Value |
|---|---|
| `tint` | A colour as it is seen, `#rrggbb` in sRGB. It takes the place of the colour of the material, and keeps the pattern of its picture |
| `roughness`, `metallic` | From 0 to 1, to the thousandth. It takes the place of the number of the material, which multiplies its picture |
| `hidden` | `true`. `false` says nothing |

`"as opened"` in place of a tint or of a number gives what the model says, whatever a wider place
says.

## Which one wins

For each setting apart, the first of these places that says something:

1. the material of the object;
2. the object;
3. the object that holds it, and so on up to the root;
4. the material wherever it is;
5. the whole model.

An object comes before a material: it is in one place, and is changed to stand out of the rest.

`hidden` is not a value that wins. What is in something hidden is hidden, and is found again as it
was when that is shown.

**A gesture changes all it touches.** The order above is that of the data. When a material is changed
wherever it is after one object was, the hand expects to see it in that object too. So a gesture takes
away what was said of the same setting inside its place, and, for a material, says it again in the
objects that speak for themselves as a whole. The last gesture is always seen, and a file is read
without knowing in which order things were done.

What changes nothing is not kept: a setting back at what the model says leaves nothing.

## How it is written

- One table for each place, from the widest to the most precise, then by name. The same changes
  always give the same text.
- **What is not known is kept**: a setting, a table, a key beside the changes. Comments stay with what
  they are about, and go away with it.
- **A change whose `on` holds something not known is kept, and changes nothing**: put on a wider place
  than the one it was made for, it would be wrong.
- A value that is wrong is said and left out, alone. So is what a second change says again of the same
  place.
- `version` is raised when something known changes its meaning, and only then. A text of a later
  version is not read, so that it is not written over. Without a version, it is the first one.
- More than 8 MiB is refused, when it is read and when it is written.
