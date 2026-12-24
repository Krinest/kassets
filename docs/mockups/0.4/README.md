# Mockup of what is kept, and compared (0.4)

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strip at the
top is not part of the window: states, theme, size, and the keys.
`index.html#state=beside&theme=light&size=small` opens a state directly. It starts from the
[mockup of 0.3](../0.3/README.md), whose choices hold; its states are under `From 0.3`.

Everything can be tried by hand. The names of variants, views and looks are names somebody gave: the
window has none of its own.

## Decisions

**Tried, or kept**

- **A dot is what is not kept**, everywhere: on the tab, on the name over the view, in the lists.
- **The model as opened and each variant have a trial of their own.** Going to another variant takes
  nothing away: the trial waits where it was made, with its dot. The model that is tried is called
  `Not kept` in place of `As opened`.

| From | Gesture | What happens |
| --- | --- | --- |
| The model, tried | `Keep` | Its name is asked at the foot of the panel. The trial becomes the variant, the model is as opened again |
| A variant, changed | `Keep` | Over it |
| | `As new` | Under another name. The first is again as it was kept |
| | The round arrow | As it was kept |
| A name already there | | The button says `Replace` |
| Another variant, or another model | | The trial waits |
| A tab closed | | Asks once, with a picture of each trial. One that has no name gets it there |
| The window closed | | Nothing is asked, all is there at the next start |
| Changed on the disk by somebody else | | Worn at once. With a trial on it: `Take it`, or `Keep mine as new` |

- **Every one of these has its `Undo`**, by the message or `Ctrl Z`, even the tab closed without
  keeping: it opens again with its trials.
- `Before` is always the model as opened.

**Where variants are seen**

- **Over the view**, beside the category: a list with pictures. Pointing at one wears it, `Escape`
  gives back. A search comes past nine. This is where one works.
- **In the library**, a filter `Variants` under `Favourites`, where they are together by model, in the
  list and in the grid. In `All`, a model only has a small count that opens the same list: twelve
  variants unfolded would push the other models away.
- **In the search**, by their name.
- **Without a variant, none of this is there**: 0.4 then adds `Compare` to the bar, and `Keep`.

**Comparing**

- `X`, or the button in the bar. The list proposes the other variants of the model, then what was
  looked at last, and searches everything. Two models chosen in the library and `X` do the same.
- **The other one is a guest**: it is looked at, never changed. The panel, the undo and the keys stay
  with the first. Walking the list keeps the guest: each model is seen beside it.
- One camera, one light, one ground, real sizes. `Sizes` measures both.
- **Two ways: `Beside` and `Curtain`.** `Beside` for two shapes, `Curtain` for two sets of colours on
  one.
- **The fade is dropped.** Tried on both cases: halfway between blue and tan the seat is a grey that
  neither has, and a chair over a bench is two ghosts.

**A view under a name**

- It is the numbers of the eye level and the side, kept with a name: `Keep` is in the row where they
  are set. The button `Eye level` then takes the name of the view, and an arrow lists the others: nine
  or thirty take the same room.
- It is of the project: it stays from one model to the next, and serves a comparison too.

**A look**

- `Ctrl C` and `Ctrl V` on a part, or its menu. Under a name, looks are the first group of the page of
  textures, worn when pointed at like them.
- It holds the texture, the settings and the layers. Not the zone, nor whether the part is hidden.
- **It is a copy.** Changing a look does not change the parts that took it.

**A model that changed**

- What does not fit is said over the view: the part, what was set on it, and the likely new part.
  One click gives it, or the target and a click on any part. It is given in all the variants of the
  model that lost the same part.
- A model that is not there keeps its variants, its name struck, with their pictures. They are given
  to another one together.

## The files: a proposal for #37

```text
kassets.toml                            as today
kassets/variants/blue-seat-8s6p.toml
kassets/views/across-the-table-nhkd.toml
kassets/looks/shop-blue-qe9r.toml
kassets/textures/wool-4e1b/color.png    only what was taken from elsewhere
```

```toml
version = 1
name = "Blue seat"
model = "seats/chair_02.glb"
content = "9f2c…"

[[change]]
on = { object = "chair/seat", material = "Fabric" }
texture = { color = "kassets/textures/wool-4e1b/color.png" }
tint = "#3f6a8c"
```

The changes are those of [`docs/changes.md`](../../changes.md), to the letter. A view holds `height`,
`distance`, `fov` and `direction`; a look holds the settings of one place, without `on`.

- **One file for each, and no list of them.** Two people who each keep a variant write two files: Git
  has nothing to join. A table in `kassets.toml`, or one file for each model, would conflict.
  `docs/kassets-toml.md` announces tables for variants and views: that line would go.
- **The name is inside, the file is named once.** The file name takes the letters and digits of the
  first name, without accents, 40 at most, then four characters drawn at random. A name can thus hold
  `/`, `:` or an emoji, or be `CON`; two names that differ by their case do not meet on a disk that
  does not tell them apart.
- **A rename changes one line**, not the file name: a rename here and a change there join by
  themselves. The file name ends up saying an old name, which is the price.
- **The same name twice** is refused in the window by `Replace`. From two branches it can come: both
  are shown, both files stay, and one is renamed by hand.
- **A texture from elsewhere is copied when the variant is kept**, not while it is tried. Its folder
  ends with a number made from its content: the same one taken twice, or by two people, is one folder.
- **`content`** is a number made from the model, to find it when it was moved. It is read only when
  `model` is not there.
- **Deleting** removes the file. `Undo` writes it again, and later it is in Git. The copied textures
  stay: another branch may use them.
- Pictures of variants are in the cache of the user, never in the project.
- **A trial** keeps its place and gets a line `variant = "blue-seat-8s6p"`: there is then a file for
  each model and variant, not for each model.

**Not sure**

- **Zones.** Three weights for each triangle are too heavy for a text one reads, and mean nothing once
  the mesh changes. They would go in a file beside, and a zone of a model exported again may only be
  said lost.
- **`content` after an export**: it is no longer the one of the model. Writing it again touches every
  variant of the model, in Git too. Left old, a model exported then moved is not found by it, and is
  given back by hand.
- **Renaming both sides of `on`**: a part given back rewrites all the variants that lost it, at once.
  Two people who do it on two branches write the same lines, but it is not tried.
- **A texture inside a GLB** has no path. A look that takes it to another model must write it as a file
  first.
- **A trial whose variant was deleted by somebody else**: I would show it as a trial of the model.
- **Textures copied and never used again**: who removes them, and when.
- Four characters make a clash rare, not impossible: the file is created only if it is not there.

## What the kit lacks

Read in its sources; the rest is there (tabs with a dot, search, rename in place, tiles, groups).

| Missing | For |
| --- | --- |
| List in a popover whose rows have a picture, and that says which row is pointed at and when it is left | #37, #41 |
| Question with a picture, a field and a third button | #37 |
| Name asked in a foot, in place of its button | #37, #42 |
| Line carried over a picture, which cuts it without resizing it | #41 |
| Button with an arrow of its own | #42 |

## What each issue builds

| Issue | From this mockup |
| --- | --- |
| #37 | `Keep`, `As new`, the name, one trial for each variant, the question of the tab, changed on the disk, the name over the view and its list, copied textures |
| #38 | Rename, duplicate, delete, in the list and in the library; the filter, the count, the search |
| #39 | The notice of the lost parts, giving back, the model that is not there |
| #40 | Nothing in the window. The command line finds a variant by its model and its name |
| #41 | The button, its list, the guest, `Beside` and `Curtain`, two chosen in the library |
| #42 | `Keep` in the row of the eye level, the button that takes the name, its list |
| #43 | Copy, put, the group `Looks`, `Keep this one` |

## What I would change in the issues

- **#37 is too large.** Three: the format and the writing in the core; keeping in the window; the trial
  of each variant, which changes the files of #35 and comes first.
- **#38**: add where variants are seen. The filter, the count and the search are in no issue.
- **#39**: say that giving back is done in all the variants of the model at once. Take the renamed part
  apart from the model not found: they share nothing.
- **#40**: two variants of the same name are possible. `--variant` then takes the name of the file too.
- **#41**: drop the fade. It needs #70 first: a model with a wrong unit gives a wrong comparison.
- **#42**: it is a kept eye level. An orbit such as `3/4` is not kept: it follows the size of the model.
- **#43**: say that a look is a copy, and that it holds neither the zone nor what is hidden.
- **An issue for the kit** before #37, for the five parts above.
