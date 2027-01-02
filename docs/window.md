# The window

## The models

A model is a script. The list, the grid, `All`, the categories, the counts and the favourites are about
the scripts of the folder that [give one](scripts.md#the-files), whether they may run or not. The files that
no script made are apart, in [`Files`](#the-files). In a folder without a script, the files are the models.

| | Mouse | Keys |
|---|---|---|
| Open a folder | The name of the folder | Ctrl O |
| [Start a script](#starting-a-script) | `New script`, the sheet with a plus beside the search | Ctrl N, also from the tab of a model |
| Another model | Click | ↑ ↓, Page Up, Page Down, Home, End |
| The one beside, in the grid | Click | ← → |
| Several: all those on the way | Shift and click | Shift and the same keys |
| One more, or one less | Ctrl and click | |
| All those of the list | `Choose all`, in the menu of one: the right button | Ctrl A |
| [`Sizes…`](#several-at-once) | The right button | The menu key, or Shift F10 |
| Back to one | Click | Escape |
| Open it in its own tab | Double click, or `Open in a tab` in its menu | Enter |
| From the list to the grid, and back | The button beside the search | G |
| A wider or a narrower list | Drag the line, two clicks for its usual width | On the line: ← →, Shift ← →, Home, End |

The menu of a model has, in this order and each with its key: `Open in a tab`, `Compare the two` when two are
chosen, `Favourite`, `Category…`, `Export…` for one script whose project runs its scripts, `Choose all` and `Sizes…`.
Each does what its key does.

The list has the keyboard when a folder opens, and Tab goes from it to the picture, its bar, then the
line. Shift Tab goes to `New script`, the search, then to the column of the categories.

The one before stays, and can be turned, until the next one is ready. It is dimmed, and the name of
the next one is said, only when that takes more than 120 ms. The line over the picture keeps the name of the one
before until then, as the panel keeps what it holds. With a key held down, the models that are
ready in time are seen on the way, and the others are given up. With none before, the name is in the
middle, until the first picture. A script is said as a file is.

With several chosen, the picture is the one of the model the keys are on, and that one is opened by
Enter. The others stay chosen meanwhile.

When a folder opens, the model that was looked at last is shown again, or that file.

A file that a script exported is not in the list, nor in `Files`, nor in a category, nor found by a search: it is
[under its script](#exporting-a-script).

### Without a folder

Started from the menu of the desktop, or by `ka` alone, the window lists the folders that were opened, and reads
nothing until one is chosen. The last one is the first of the list, with the keyboard on it.

| | Mouse | Keys |
|---|---|---|
| Open one | Click | Enter |
| Another one | | ↑ ↓, Page Up, Page Down, Home, End |
| Any other folder | `Open folder` | Ctrl O |

Each has its name and its whole path. One that is not there any more is not in the list: what was kept of it stays,
and it is back with it. There are 20 at most. Without any, the window says that no folder is opened.

## The files

`Files` is under the categories, with how many there are, when a folder has scripts and files that none of them
made. They are looked at, changed and kept as [variants](#keeping-it-as-a-variant) there as models are, and
their format is said in the list. They are by name, not by category, and a category that holds nothing else is not in the
column.

The first script of a folder puts them there at once, and the last one that goes brings them back in the list. What is
looked at stays so: the list goes where it is. The rules of `kassets.toml` do not change by it.

## The categories

They are a column at the left of the list, each with how many models it has, but for the pieces that are
[under one of its objects](#the-objects-and-their-pieces). [`Objects`](#the-objects-and-their-pieces) is over them
when a model places another one, then `All`, then
the [favourites](#the-favourites) when there are some, and the lists of these two are cut by category, then
[`Corrected`](#those-that-are-corrected) when the project corrects a size. What
is chosen in the column is what the list is about. [`Checks`](#checking-the-project) is just over them: its list
is of what is wrong. [`Exports`](#the-exports-of-the-project) is under it when the project has a record: its list
is of the files that were exported. [`For the engine`](#for-the-engine) is under them all: it is a page about the
whole project.

| | Mouse | Keys |
|---|---|---|
| A category alone, or `All` | Click | In the column: ↑ ↓, Home, End |
| Back to `All`, then to the list | | Escape; Enter goes to the list at once |
| Put models in a category | Drag them on it, or `Category…` in their menu | C, then its name |
| Put models in a new category | Drag them on `New category`, then type its name | C, then its name |
| Rename a category | Two clicks | F2 |
| Merge a category into another | Drag it on the other, or give it the name of the other | F2, then that name |
| `Rename`, `As the folders`, [`Limits…`](#the-limits-of-the-project), [`Sizes…`](#several-at-once) | The right button, on `All` too | The menu key, or Shift F10 |
| Undo | `Undo`, for four seconds | Ctrl Z, as long as the folder is open |

The models that are chosen are carried together, with how many they are. Another one is carried
alone, and the others stay chosen. `New category` is there while a model is carried. Escape gives up
what is carried, and the name that is typed: nothing is made then.

Each of these is one step to undo, whatever the number of models. It is shown at once and written
behind, as said [below](#the-line-over-the-picture). `As the folders` is there when a rule says
something of the category: its models go back to the category their folder gives.

The counts follow the search, and a category where nothing is found is not in the column meanwhile,
unless it is the chosen one. When the words are only found elsewhere, `Everywhere` goes to `All`. The
models found there say their category. `Files` says how many are found there, and goes there.

A file that holds only an animation, or no shape, is no model: it is in `Animations`, under the
categories, and is not counted elsewhere. It goes there once it is looked at, which the small
pictures do in the background; from then on it is known at once. Nothing is put there.

The categories are there once the whole folder is read. The column is 168 px wide, 200 in a window
of 1400 or more.

## The favourites

| | Mouse | Keys |
|---|---|---|
| A favourite, or no longer one | The star of the line over the picture, or `Favourite` in the menu of the model | F |
| Add models to the favourites | Drag them on `Favourites` | F |
| The favourites alone | `Favourites`, over the categories | In the column: ↑ ↓ |

With several chosen, all become favourites, unless they all are: then none is any more. The star is
filled when they all are. The same gesture takes it back, also for those that have just left the list
of the favourites by it: they stay chosen. A favourite has a star in the list and in the grid.
`Favourites` is only there when there is one.

They are personal: nothing is written in the opened folder. Each change is written at once, alone, in
the [state of the folder](design.md#where-things-are-kept). So two windows on one folder do not undo
what the other did, but each only sees it once it opens the folder again. A favourite whose model is
not in the folder, or is now the export of a script, is neither shown nor counted, and is one again when
the model is back. So is a file that is in [`Files`](#the-files), which keeps its star.

## The variants in the library

| | Mouse | Keys |
|---|---|---|
| All the variants | `Variants`, over the categories | In the column: ↑ ↓ |
| Wear one | Click on it | ↑ ↓ |
| Open its model in a tab, with it | Two clicks | Enter |
| Those of a model | The count on it, which opens the list over the picture | |
| Rename, duplicate or delete one | Right click | F2, Ctrl D, Delete; the Menu key |

`Variants` is only there when there is one. They are together by model, in a list or in a grid, each
with its picture: the one of its model with what the variant keeps, and with its own settings when a
script makes it. What is tried on it is not in that picture, and gives it the dot. The one that is
chosen is worn by its model, in the picture beside; when another one is worn from the list over the
picture, that one is chosen.

Among the models they are not unfolded. A model that has some says how many. The star and the category
of a variant are those of its model.

What is done to them is told in [Renaming, duplicating and deleting](#renaming-duplicating-and-deleting).

## The objects and their pieces

| | Mouse | Keys |
|---|---|---|
| The objects | `Objects`, first in the column | In the column: ↑ ↓ |
| Unfold one | Its chevron; in the grid, the count on its tile | →; Space, the only one in the grid |
| Go in, and back to the object | Click | →, ← |
| Fold it | Its chevron, or the count | ←; Space, also from a piece |
| Open an object or a piece in its tab | Two clicks | Enter |

In a project of scripts, most are pieces of others: the hub of a wheel, the wheel of a trolley. **`Objects`** lists
the others, by name: the models that no other one places. What an object is made of is folded under it.

- **A piece** is a row under its object, in the order of its parts, with how many times it is placed, `×4`. It is one
  level: what a piece is made of is in its own panel. A model that stays in the script of the object has no row, nor
  has the export of a script.
- **A piece that several objects place** is under each of them, `also in cart`, or `also in 15 others` over two. It is
  one model: chosen in all its rows, counted once, and opened in one tab.
- **A script may say that it is an object** though others place it, `standalone = true` in its `ka.model`: it is in the
  list and under those that place it.
- **A category reads the same way**: what is whole in it, folded, with all that each one is made of. A trolley that is
  placed in a yard has its row among the carts, and its wheels, carts too, have none. A model that only other categories
  place says where it is, `in yard`.
- **The search is flat** and looks in everything. A piece that is found is a row of its own, `in cart · trolley`, or
  `in 5 models` over two.
- **Nothing is out of reach.** `All` has every model, flat. A piece that nobody places any more is an object again. A
  model that is not read yet may be one: it is in the list until it is, and a line at the foot says how many are,
  `6 models not read yet: in the list until they are`. One whose script cannot be read stays there. `Objects` has
  no number as long as one is not read: it would fall as they are.
- **What is chosen stays in view**: its object unfolds when the search is emptied, or when it is chosen from elsewhere.
  An object that is folded over the piece that is chosen is chosen in its place.
- **In the grid**, the tile of an object has the count of its pieces. Once it is unfolded they are in a band under its
  line, as smaller tiles, under `trolley · made of`. The arrows go from tile to tile as they are seen, into the band
  and out of it.

`Objects` is what the list is about the first time a folder is opened, with all of them folded. What is unfolded is
[there again the next time](#what-comes-back). When no model places another one, `Objects` is not there: it would be
`All`. While the list has objects, ← and → are for it, and turn the camera only from the picture.

## The models that place others

| | Mouse | Keys |
|---|---|---|
| How many of each | Point at the sign of one, or at the count of its tile | |
| What uses the model that is shown | `Used by`, in the panel, under `Made of` | Tab goes from one to the next |
| Open one of them | Click on it | Enter |

A script that places [other models](assemblies.md) says which ones in grey under its name, `wheel · handle · +2`: the
first two, in the order of its parts, then how many others. The names are cut from their end, and the count stays. The
line takes the place of the folder, which its sign's tooltip says, unless another model has the same name: the folder
then stays, before the line, and keeps half of the room when both have none. A tile says the same under its name, which
then has one line. Its sign is beside the count of the variants, with no number: its tooltip says how many times each
one is placed, `wheel ×4, handle`. Among the [objects](#the-objects-and-their-pieces), the chevron is there instead, and
a tile has the count of the pieces and no line.

- **It is what the script places itself**: a wheel that places its hub says it, and the trolley that places the wheel
  does not say the hub. The same model placed with other settings or another variant is said once, with all its times.
  One that stays in the script is said by the name of the script and its line, `trolley:3`: it opens nothing.
- **It is the model with its own settings**: a source that is placed only when a setting is on is not said while it is
  off. A [file that is placed](assemblies.md#with-settings-a-variant-or-a-file) is a source too.
- **It comes from the thumbnail.** It is read when the picture of the script is made, and kept with it: no script runs
  for it, a model whose picture is kept has its line at once at the next start, and one that is not read yet has none.
  A picture kept before has its script read again in the background, as for [its size](thumbnails.md#the-size-of-the-model).
  The line follows the script that is saved, once its picture is made again, and goes when it places nothing any more.

**`Used by`**, in the panel of a whole model, under [`Made of`](#the-occurrences-of-an-assembly), names the models that
place it, `trolley`, each a line that opens it in its tab. Under them, `2 models are not read yet` says that others may
too: their pictures are not made, or could not be. Nothing is said of a model that nobody uses.

## Checking the project

`Checks`, over the categories, lists what is wrong with every model of the folder, as [`ka
validate`](cli.md#validate) finds it: the scripts as they are written, with their variants and with each setting at
its limits, the files, and the [limits of the project](kassets-toml.md#limits). The picture and the panel stay
beside it.

| | Mouse | Keys |
|---|---|---|
| Check the project, stop, go on, check again | The button | Tab to it, then Enter |
| Go to what is said | Click on it | ↑ ↓, Page Up, Page Down, Home, End in the list |
| Open its model in a tab | Two clicks | Enter |
| Look for a model, or for a word of what is said | The field over the list | / or Ctrl F |
| Let the scripts of the project run | `Run them` | Tab to it, then Enter |
| Say what its models may be | `Limits…` opens [the page of the limits](#the-limits-of-the-project) | Tab to it, then Enter |
| Copy all of it | `Copy as JSON` | Tab to it, then Enter |

- **Nothing is checked before it is asked**, and the window goes on meanwhile. One model is read at a time, and only
  what was found is kept. A script that is looked at goes before those of the check.
- **`Stop` is at once**, in the middle of a script too. What was found by then stays, and `Go on` starts from there.
  Another folder, or the end of the window, stops it as well.
- **By model, the worst first**: what cannot be read or whose script fails, the scripts that fail with some settings,
  what goes over a limit, then what is to look at. In each, those with the most come first. What is about the
  project itself, as limits that are not understood, is over them all.
- **A click opens the model there**: on its part, with the camera near it, or on the line of the script that is
  wrong. A text that has no room beside the list is in the tab of its model. What is only true with other settings,
  and what is not there any more, shows the model and nothing else.
- **`Check again` reads only what changed**: the model, a file or a script it uses, its variants, its size, its
  limits or the [materials that are left out](kassets-toml.md#checks). How many did is said before, while the list is
  looked at. All is kept in memory, as long as the folder is open.
- **The scripts of a project that nobody allowed are not run**: one line says how many, and `Run them` is the yes
  for the [whole project](scripts.md#when-it-runs), after which they are checked.
- A file that only holds an animation is not listed. It is in `Animations`. Neither is a helper, a `.luau` file: only
  the copy has it.
- **Over the list, the notes of the project** say once what is not a model: the `.luau` files that end with
  `return ka.model(…)`, by their names, three of them and how many more, with `rename them to .kasset`, and what
  names a model that is not there, a variant, a reference, the record of an export or a line of `[categories]`,
  with the `.kasset` of the same name when there is one.

`Copy as JSON` gives the [document](cli.md#validate-1) of `ka validate --json`, with the paths from the opened folder.
`complete` is `false` as long as the check is not over. It holds no path that says where the folder is: the `project`
of the scripts that are not run is `.`, or the way up to it.

## The exports of the project

`Exports`, under `Checks`, lists every export of the project, as [`ka export --all
--check`](cli.md#export) finds them, in the place of the models: the picture and the panel stay beside. It is there
when the project has a record. Its number is how many are out of date, as the command counts them: no script runs for
it, so it is there in a project that is not trusted too. With none out of date it has no number. It is read again, away
from the window, when a file of the folder changes, as the number of [a script's `Export`](#exporting-a-script) is.

| | Mouse | Keys |
|---|---|---|
| Make again those that are out of date, or stop | `Export the 3`, `Stop` | Tab to it, then Enter |
| Show the model of an export beside | Click on it | ↑ ↓, Page Up, Page Down, Home, End in the list |
| Open it in a tab | Two clicks | Enter |
| Take away the record of one whose script or file is gone | `Take it away` | Tab to it, then Enter |
| List those that are up to date | `Show` | Tab to it, then Enter |
| Let the scripts of the project run | `Run them` | Tab to it, then Enter |

- **Out of date first**, in the order `ka export --all` makes them, then those to look at, with their reason in the
  words of its code 3: changed by something else, gone, or made by a script or a variant that is gone. They are not
  in the number, and the button never makes them. Those up to date are folded to their number. Each export is where
  the command puts it, and the numbers over the list are its own, those that nobody can tell being to look at.
- **Each line says its folder, its detail and its date**, whatever its state, and its reason under it, whole, on as
  many lines as it takes.
- **`Export the 3` writes what `ka export --all` writes**, file for file and record for record, but for those to look
  at and the record of one that was moved and is up to date: one at a time, how far, and `Stop` after the one on its
  way. One that fails says why on its line, and the others go on. The message has `Undo` (also Ctrl Z) for all that
  was written, as the list of a script has. The record of one that was moved and is up to date is not followed:
  `ka export --all` does it.
- In a project that is not trusted, what is out of date is counted and the button is not there: `Run them` is the yes,
  as in `Checks`.
- **A record whose script is gone** has no model to show. `Take it away` takes its record away, never its file, and the
  message has `Undo`, which puts the record back as it was. One whose file is gone has `Take it away` too, which its
  reason offers.
- Under the numbers: `Exports` keeps up to date the files that were exported one by one, each where it was written;
  `For the engine` writes the one folder that an engine reads.

## For the engine

What the project gives an engine, and why: the plan of [`ka export --all`](engine.md), in the place of the list
and of the picture. The window shows it and adds nothing to it.

| | Mouse | Keys |
|---|---|---|
| Go to a line | Click on it | ↑ ↓, Page Up, Page Down, Home, End in the list |
| Say `Always`, `On demand` or `Never` of it | The three words of the panel | Tab to them, then ← → |
| Go to what places it, or to what it places | Click on its name in the panel | Tab to them, ↑ ↓, then Enter |
| See those that are the same | `Show` | Tab to it, then Enter |
| See all that became of the parts of an output | `Show 3 more` | Tab to it, then Enter |
| Write the build | `Export 3` | Tab to it, then Enter |

- **Nothing is written by itself.** One of the three words writes its line, in `kassets.toml` for a model and in its
  file for a variant. The build is written by the button alone.
- **What is to write comes first**, the new ones then those that changed. Those that nobody asks for any more come next:
  they leave the build, and their files in the engine stay. Those that are the same are only counted, unless there is
  nothing else to see. What is not made is last, with its reason: one that only what is stopped places says so, and
  leads to it.
- **Each line says why it is there**: `Always`, or what places it by its name to read. Its identity is under its name.
- **The word is of a model, whatever its settings**, and the panel says so for one that is made with some. A variant
  has its own.
- **The number in the column is how many outputs wait to be written**, or `!` when something stops them. It is there
  once the plan was made, and goes away when a file changes, until the page is seen again.
- **A model that is never made and that something needs stops everything.** The message names both and has the two ways
  out, and `Export` is off. A model with several configurations has one message and one `Make … on demand`: the word
  is for the whole model. Outputs that part, or that become one, are said the same way, with who goes where; they stop
  nothing.
- **The first time, nobody asks for a model**: the page offers those that place others and that nothing places, two at
  most, once the small pictures have told what each one places. `Choose among all the models` lists them all. None is
  chosen by itself.
- **A word that cannot be said stays there, faded, and the line under it says why**: `Always` of a file, which an engine
  gets with what places it, and any word of a model that stays in the script of another one.
- **What became of the parts of an output is under its line**, in the words of [the command](engine.md#the-plan): those
  that went, that came, and that have other pieces or none any more. What was noted of them that is lost has the mark of
  a warning and comes first; a part that only came has none. More than two lines are folded under the first one. They
  stay once the build is written, until the next plan.
- What the build does not say as the models do is said over the lines, as the command says it. A material or a picture
  that changed is in the first line of the page: the outputs that wear it may be the same, and there is something to
  export. So it is when only what is said of the outputs changed, as why one is there, and when a file of the build is
  missing or has another size.
- With no model asked for, the first line says that nothing will be written, and `Export` is off even when there was a
  build: it stays as it was, and nothing is said to leave it.

**Making the plan runs the scripts**, away from the window, and the page says that it goes on. It is made when the page
is seen, and again when a file of the project changes while it is; otherwise it waits for the page. The one that is there
stays meanwhile, and nothing is exported from it. One plan is made at a time: what changes while it is made is taken by
the next one. Leaving the page, or going to another folder, waits for nothing; a build that is being written goes on to
its end.

**What did not change is not made again.** The page keeps what each model that is asked for gave the plan, and takes it
back while each file that its script read holds the same, and `kassets.toml` says the same but for what an engine gets:
a word that is said runs the script of what it adds alone, and `Export` writes what was planned. A word said while a plan
is made stops that plan, and the next one begins. What is kept goes with the page, with the folder, and past 1 GiB. What
is not right in a model is not looked for there: [`ka export --all --plan`](engine.md#the-plan) says it.

A project whose scripts nobody allowed has no plan: `Run them` is the yes for the
[whole project](scripts.md#when-it-runs), as anywhere else. When the plan cannot be made, the page says why, with the
script and its line, and `Try again`. So it is when the folder of the build holds something else, or has a link in it.

The keys of the models and of the picture do nothing there. Ctrl F, a new script, and what the menu of a category opens
bring the models back.

## The list and the grid

Each model has a small picture, in a row while the list is narrow, in a tile once it is 400 px wide.
The line between the list and the picture goes from the one to the other, and so does G; each keeps
the width it was given. The chosen model stays in sight. The picture keeps
at least 330 px: when it has no room for them its views fold into a menu, and the numbers of the eye
level go to the next line. Before that, the button of the eye level shows an eye
instead of the name of a view, `Sizes` a ruler and `Inside` a lamp. `Smooth` or `Sharp` is the last word
that becomes an icon; `Points` and `Pieces`, just before it, go into the menu at the end of the bar, the
three dots. When it is narrower, `Place`, the sizes, `Inside`, the light and the middle go there too, and at last what
keeps how the textures look for the project.
The menu has them in the order of the bar, each with its key and a mark when it is on, and does what
their buttons do. With a model it is always there, for its last line, [`Copy the command`](#the-command-of-the-picture);
without one, only when something is in it. Tab reaches it. `Pieces` is in its
[section of the panel](#what-a-model-breaks-into) too, and `Put down` in the panel with nothing chosen.

The pictures are made in the background, those in sight first, and none while the model that is looked
at is read: see [`thumbnails.md`](thumbnails.md). A faint box holds the place of one that is not made
yet, with a ring while it is being made. A file that holds only an animation, or no shape, says it.
When no picture can be made at all, the list is there without them and has no grid.

With several chosen, the frame of the one the keys are on stands out in the grid.

A name without room is cut in its middle in a row. In a tile it goes to a second line after a `_`, a
`-`, a `.` or a space. It is whole in its tooltip. So is the folder under a name in a row: cut in its
middle, for two folders that differ at their end to be told apart.

In the grid, models of the same name, whatever the case, say under it what tells them apart: the
folder, or the format for those of one folder, or both when neither is enough. The folder is said by
as much of its end as it takes, as in [the tabs](#the-tabs), and the name then has one line. It is
about the whole opened folder: it stays the same while something is looked for, and follows the
models that come and go.

Only what is in sight is built, and 64 pictures more at most stay on the card.

## Search

| | Mouse | Keys |
|---|---|---|
| Search | The field over the list | / or Ctrl F, also from the tab of a model |
| Move in the list from the field | | ↑ ↓, Page Up, Page Down |
| Open the chosen one in its tab, or else the first | | Enter |
| Empty the field | The cross in it | Escape, also from the list |
| Back to the list | | Escape once more |

The list follows what is typed, as `ka search` does and in the same order: the best first, and the
letters found stand out in the names. The search goes on while the folder is read, and only another
folder empties it.

A model that places others is found by them too, after the models found by their names and before the variants:
`wheel` finds the wheel, then the trolley that places it. What it places is [what its thumbnail read](#the-models-that-place-others).

A variant is found by its name, after the models: one word at least is in its own, the others may be in
the one of its model, which is then said under it.

What is typed chooses nothing: the picture stays, even of a model that is no longer in the list. When
nothing is found, each word is offered alone, with how many models it finds. The models are looked at
first: what is only found among the files is said by [`Files`](#the-files), in the column and under the words.

With several chosen, those that are not found are not chosen any more, even once they are in the list
again. When the one that was shown is among them, the first of the others is shown. It is the same
when another category is looked at, and when one of them goes to another category.

## The line over the picture

It says the name of the model that is chosen, its folder, the variant it wears and its category, or how
many are chosen. It
is there in the library and in the tab of a model.

| | Mouse | Keys |
|---|---|---|
| Copy the path of the folder | Click on it | |
| Look at [a variant](#keeping-it-as-a-variant), or wear it | The list at the left of the category | |
| Change the category | The list at the right: one that is there, or a new name | C opens it, then ↑ ↓, Enter, Escape |
| Favourite | The star | F |
| [Export](#exporting-a-script) a script | `Export`, after the star, or `Export…` in the menu of the model | Tab, then Enter |
| Open [the panel](#the-panel), or close it | The button at the end | P |
| Undo a change of category | `Undo`, for four seconds | Ctrl Z, as long as the folder is open |
| What has no room in the line | `More`, before the button of the panel | Tab, then Enter, ↑ ↓, Enter |

When the line is narrow, what it has no room for goes into `More`, at its end: the category first, then
the size that is corrected, then the variant, by the room that is left once all that the model has is
counted. The name, the star, `Export` and the button of the panel stay, the name cut in its middle. What
goes slides away and leaves its room to the name; a model with less to say keeps all of it. In the menu
each has its line, with what it is now under its word: `Variants…`, `Size corrected ×0.5`,
`Category…`. A line closes the menu and opens its list under `More`, where C opens the categories too;
Escape gives the keyboard back to `More`. Tab goes through what is seen, then `More`.

What is chosen changes together, in one step to undo. Models of several categories say how many
there are. A model that is not in the list, because of the search or of the category that is looked at,
is not changed: its category is there, and cannot be opened.

The change is that of `ka categories move`: no file is moved, and it is kept in
[`kassets.toml`](kassets-toml.md), read again first so that what was changed in it meanwhile stays.
When it cannot be written, the category goes back and why is said. When it is not understood, no
category is shown, and why is said under the list: correct it, then open the folder again. What was
changed again elsewhere is not undone.

When something else writes it, the categories follow, also when it is above the opened folder. One
that is then not understood changes nothing here: the next change says why.

The categories are not said before the whole folder is read.

## What cannot be read

A model that cannot be read has a page in place of its picture: which file, where in it, why, and what
to do about it. Its mark in the list stays while the folder is open, until it is read.

A model without some of its textures is shown with a grey checker in their place, and marked in the
list too. Which ones is in the panel, with [what else there is to know](#what-there-is-to-know) of the
model.

## A model made by a script

A `.kasset` file, [a model](scripts.md#the-files), is a model as any other: in the list, in its tab, with its
parts, its variants and the eye level. A `.luau` file is a helper, which another script uses, and is not listed.
The extension alone says it: nothing is read or run for it. When a `.kasset` comes or goes away, the list follows.

**No script runs before one says so.** The first that is chosen asks it in the place of its picture, for the
whole project: see [when it runs](scripts.md#when-it-runs). Until then a sign holds the place of the small
pictures.

- One script runs at a time, in the background. After half a second it is said at the foot of the picture, with
  its time and `Stop`: over a picture, in place of the name of what comes. Another model that is chosen stops it
  too, and so does a script that is saved.
- It runs again when its file, another script it uses or a texture is saved, by any editor. The camera, the
  chosen part, what is compared and what is tried stay.
- **An error takes nothing away.** The last model it gave stays, under the line of the script that is wrong and
  why. With none to show, they are in the place of the picture. These words can be selected and copied, and a
  click on the place, `chair.kasset:12`, opens the script there. With the text beside, the picture only says
  `This is the last model it gave`: [the rest is under the text](#where-it-is-wrong).
- An error of a script is said at once, without the five seconds a file is given.
- When Kassets was [updated under the window](#updated-under-the-window), the error says it under its
  sentence: what the script asks may be newer than the window.
- A `.kasset` that gives no model is an error, on the line where it ends: it stays in the list.

### Starting a script

A model starts as a script. `New script` asks for its name under the button, and writes the file that [`ka
new`](cli.md) writes: a stool, with three settings. A folder without a model offers it first, in the middle of the
window.

- **What is under the name is where the file goes.** A name goes in the folder of the category that is looked at,
  when all its models are in the same one, else at the root of the opened folder. A path, `furniture/chair`, is from
  that root: its folder has to be there. `.kasset` is added.
- What cannot be is said as it is typed: a file that is there already, a name that is hidden, a folder that is not
  there. Nothing is ever written over, and a link leads nowhere out of the opened folder.
- `Create`, or Enter, writes it. The script is chosen in the list, and its text is beside it with the keyboard. The
  words of the search go, and so does the category when the script is not in it. Where a project is not trusted, the
  text can be read, and it does not run before a yes.
- **`Undo`, in the message, takes the file away as long as it is as it was written**, and Ctrl Z does the same out of
  the text. Once something else is in it, it stays. What is typed in it and not saved comes first.

### Its settings

They are the first section of `Whole model`, under the list of the parts, in [the panel](#the-panel), each with the
control that its limits allow. Nothing chosen is the whole model: they are in sight as the model opens.

| In the script | In the panel |
|---|---|
| `ka.length`, `ka.angle`, `ka.number` | A slider with a mark at the value of the script, and the number, which can be typed. A field, when the limits are so far apart that the slider would jump over what is wanted |
| `ka.whole` | A field with `−` and `+` |
| `ka.switch` | A switch |
| `ka.choice` | The words side by side when there are few, they are short and none has a colour, else a menu, where each colour is before its word; from nine words on, it is searched |

- **The model follows the hand.** The script runs away from the window, once at a time: while a slider moves,
  each model that is finished is shown, then the one of the last value. The eyes stay where they are as long as
  the hand is on the control. They step back at the end, only if the model left the picture. The exact light and
  the layers on the edges and in the hollows come once the hand rests; nothing else moves then. So does what is
  checked and measured of the model, and how far each piece is from the others, when [the project asks
  it](kassets-toml.md#pieces-that-touch-nothing), as for a model that is opened and for each text that is typed:
  its picture comes first, and it is judged once nothing moves. Until then, the line of what there is to know
  stays in its place and says `Things to know once the hand rests`, the limits say `once the hand rests`, and no
  number nor part is marked by what was judged of the model before. For any other model of the same parts, when no
  hand is on a setting, nothing blinks: what was said stays until the new judgement. So it is for a text that is
  typed, a file that is written again, a value typed in its field, a variant, `As written` or a piece put down by
  hand. The size of a model, its parts and its numbers are counted at once, and the limits judge them: a
  strange size is said, or not any more, with its card. A texture that is there now, or that is another one, is not
  said to be missing. The rest is of the model before, and says so: `being checked` is after a number on [the page of
  the limits](#the-limits-of-the-project), and after the line of what there is to know once that has lasted a second.
- **A hand on the setting of a [movement](#the-movements) runs no script** while its value is between the two ends
  of that movement and the movement is noted: the model takes the moment of that value, from the places that were
  noted, at each image. Of several movements along one setting, the first whose ends hold the value is taken. The
  same goes for the keys or the wheel held on its slider, and for the setting played over its range. Once the hand
  is off, the value is tried as above and the script runs once: its model takes the place of the moment, without
  a jump, nor another place between, and the eyes stay. A value that the script refuses then leaves the last good
  model, at rest, as for any setting. Past an end, or as long as the movement is not noted, the script follows the
  hand as above, and one turns into the other in the middle of a drag.
- **It is a trial, as a change of a part is**: the tab has its dot, the foot of the panel counts it under
  `Not kept`, one gesture is one step of the history, and only `Keep` writes it in a file, a variant. A variant
  is seen with its own settings, also when it is only pointed at, in the small pictures of the list, and in the
  question of a tab that is closed.
- The arrow at the end of a line gives the setting back as written, and so does Delete on that line. `As
  written`, in the menu of the title, does it for all of them in one step. The title says how many are changed.
- **`Write them in the script`**, in the same menu, makes them the values of the script, [in its
  text](#writing-it), which is shown where it changed, in the middle, and is still to be saved. They are tried no
  more, and the model is the same: the settings that leave keep the values they had. A value that is [not written as such](scripts.md#settings-written-in-the-text) stays tried, and is said
  by its name. One undo of the text takes all of them back; `Undo`, in the message, also tries them again. The
  settings of a variant stay in it.
- **A setting that did nothing is grey**, and still works: the height of armrests that are not there. Pointing
  at a name reads all of it, and the note of the script.
- **They are those of the whole model, and of nothing else**: a part that is chosen has its look alone. Escape,
  or U up to the first row, brings them back. A setting that a hand moves, plays or types keeps its place while
  the model follows: what is chosen meanwhile is said once the hand is off. Only the lines in sight are drawn.
- **Folded or unfolded by hand, they stay so** until another model is shown.
- **`Detail` is not one of them**: it is under the triangles, with the numbers of the whole model. `Light` makes round
  shapes coarser, with fewer triangles. It is of no trial, has no dot, and is `Fine` again with the next model. As
  long as it is `Light`, the line over the picture says `Light detail`.
- What is chosen and what is tried on the parts stay from one shape to the next, by their names. A part that a
  setting takes away keeps its changes in silence. It is only said to be gone when
  [the script does not give it any more](scripts.md#a-part-that-sleeps).
- **At a value that the script refuses**, the last good model stays, with what is wrong over it, and the control
  keeps the value, to go back from. A model that is opened with such a value is shown as written.
- What a variant says of a setting and that the script does not take is said over the picture, and stays in its
  file: neither `Keep` nor `As written` takes away a setting that the script does not have any more. `Forget it`, on
  its line, does: that one alone, as a step that `Undo` gives back. `Keep` then takes it out of the file.
- **`Keep` writes only what differs from the script.** A setting that was given back has no line in the variant
  any more, and the rest of the file is the same to the byte.
- **The model without a variant is `As written`**, everywhere a file says `As opened`: in the list of the
  variants, on the round arrow, on `Before` and among the textures.

### Playing a setting

**A setting that is a number with both its limits can be played**: it goes from its `min` to its `max` and back,
and again, until it is stopped. It is how a movement is judged: by looking at the model, not at the slider. The
script says nothing more than its limits. Nothing on the line offers it at rest: it is in the menu of the line,
for any number that has both limits, whatever it is for.

| | Mouse | Keys |
|---|---|---|
| Play one, or stop it | `Play over its range` (`Stop` while it plays), in the menu of its line: the right button on the line | Space, on its line; the menu key or Shift F10, with the keyboard in the line |
| Stop it | The square at the end of its line, its slider, `Stop` under the picture | |

- **2 seconds each way, slow at both ends.** How long a movement takes in a game is said by the game.
- **It is looked at, and never kept.** The trial, the dot of the tab, the history, what is written for the next
  opening, an export, a picture and a variant are as if it did not move. The slider shows the value that is
  played. **Once it is stopped, the setting is where it was**, and so is the model.
- **The model follows as it follows a hand**: the script runs once at a time, each model that is finished is
  shown, and one that takes long gives fewer steps, not a longer movement. The camera and what is chosen stay;
  the exact light, the zones, the small pictures and how far each piece is from the others wait for the end. Nothing runs while the window is not
  drawn.
- **One setting at a time.** Taking its slider, choosing another model, saving the script, `Stop`, or the same
  button or key stops it. So does a value that the script refuses: the model goes back where it was, with what
  is wrong over it, as when a hand goes there.
- **The square that stops it** is at the end of its line, and comes and goes as the arrow beside it does. Its place
  is always kept, so no line moves.
- A setting without both limits has no such menu, and Space does nothing on its line.
- Where the desktop asks for less movement, it plays all the same: somebody asked for it.
- [`ka render`](cli.md#render) makes a picture at a value with `--set`: the command line has nothing more.

### The movements

**The [movements](movements.md) that a script declares are under `Animations`**, in the panel of the whole model,
after its settings: a line for each, with the button that plays it or stops it, its name, and how long it lasts.
The one that was played last, or whose line was chosen, has the slider of its time under its line, and beside it
the button that plays it again and again. The section is there only for a script that declares some.
A movement that is played from its line has its slider and its button brought into sight, once, as a section that a
hand unfolds comes into sight; a hand that scrolls meanwhile is not opposed.

| | Mouse | Keys |
|---|---|---|
| Play one, or stop it | Its button | Space, on its line |
| Play it again and again, or stop it | The button beside the slider of its time | |
| Stop it | | Escape |
| Go along it | The slider of its time | ← →, by a small step, with the keyboard in the slider |

- **Played, it goes from its start to its end in the time it says, evenly**, as it will be in an export, and stays
  on its last moment. Again and again, it starts from its start after each end.
- **Gone along by hand, it stays on the moment where it is let go**: nothing moves then, and the light is the exact
  one of that moment.
- **Nothing of it runs the script**: what is shown are the places that were noted. The points and the pivot over
  the picture follow what moves, and so do the outline and the zones. A click, a zone under the pointer, `Alone`,
  `Centre` and the views find a part where the picture shows it. The distances and the numbers of the panel
  stay those of the model at rest.
- **Stopped, the model is at rest again, as it is made**: by its button, Escape, another model, a change of any
  setting, or a script that is saved.
- **It is looked at, and never kept**, as a setting that is played: no trial, no dot on the tab, no history, and
  neither an export nor a picture that is kept has it: the small ones of the list and of the variants, and those
  of the question of a tab, are drawn from the model as it is made. The slider of its setting shows the value it
  goes by, written to its step as a hand writes it; the model is not rounded.
- **They are noted once the model rests**: at once in a tab, after a second for a model chosen in the list, never
  for one that is only gone through, nor for a model beside it. That of a setting under a hand is noted while the
  hand holds it, and [the one that is waited for](movements.md#a-moment-without-the-script) goes before the others.
  One that is asked to be played is noted at once; until then its button waits, with the sign of what is on its way,
  and it is played as soon as it is noted. What [a command noted](movements.md#what-the-next-command-takes), as
  `ka validate`, is taken after one run of the model at rest, for the model as its script says it, and what is noted
  here is taken by the next command.
- **One that is refused says why**: its line is in the colour of what is wrong, with the whole sentence under it,
  and it has no button.
- **Once it is noted, what `ka validate` says of it is under its line**, in its words and in the colour of a warning: a
  part whose pivot makes it long, `far_pivot`, that it moves nothing, `moves_nothing`, and in a project that asks for [a
  build](#for-the-engine), what that build leaves out of it, `motion_left_out`. [What there is to
  know](#what-there-is-to-know) counts them. It is judged with what was noted: nothing runs again.

### What a model breaks into

**The [pieces](broken.md) that the parts of a script break into are under `Pieces`**, in the panel, for a script that
[asks for some](scripts.md#what-a-part-is-made-of) in a project that [turns `destruction` on](kassets-toml.md#modules).
They are drawn in place of the model: with its cracks, then away from each other, as far as the hand says.

| | Mouse | Keys |
|---|---|---|
| See them, or the model again | `Show the pieces`, or `Show the model`, first in the section; `Pieces`, in the bar or its menu | Shift B |
| Draw them apart, and back together: it moves the pieces that are there away from each other, and makes none | `Apart` | ← →, with the keyboard in the slider |
| See what is inside, or tell each from its neighbours | `Show`: `Materials` or `Colours` | |
| Choose a part of the list | Its line | |
| Choose a piece, with its part | Click on it in the picture | ↑ ↓, with the keyboard in the line of the piece |
| Let go of the piece | The cross of its line | Escape |

- **`Apart` and `Show` are there while the pieces are.** How far apart they were is kept for when they come back. The
  section comes into sight with them, as one that a hand unfolds, when its title was held at the foot of the panel.
- **Each step of `Apart` is lit from a few directions**, by the hand or by a key: the exact light comes over the images
  after, and a step that comes meanwhile does not wait for it. Keys that come while a slow picture is drawn, as with a
  software driver, are taken together: the next picture is at the last of them.
- **`Numbers` says what is drawn while the pieces are in the picture**: their triangles, and how many pieces there are,
  as `ka render --broken` draws them.
- **The first button of the section is there for the whole model and for a part**, whatever the width of the picture:
  it does what Shift B does. When no part that is seen can be broken, it waits, and its tip says why.
- **Everything goes away from the foot of the model**, what is not broken too: nothing goes through anything. When the
  hand is off, the camera steps back if they left the picture. It goes back to where it was once they are together or
  let go of, out of [what is seen alone](#seen-alone) and in a tab that was left too, unless it was moved since. The
  points and the pivot, which are those of the model, are not over pieces that are apart.
- **In colours, two pieces that touch are not alike**, and what is not broken is grey.
- **For the whole model, the section says how many pieces there are**, then each thing that is broken once, with how
  many times it is there, its pieces and their mean size. A part that is hidden is not counted, nor broken. After them
  comes what cannot be broken, with why, then, folded, what nothing asks to break. For a part it says its own, its
  matter and what it has inside, or why it is not broken.
- **The parts of each model that is placed have [the limit of a build](pieces.md#what-is-not-broken)**, as `ka render
  --broken` has it. What is drawn has that of the command too: the part whose pieces go past it, and those after it,
  are whole, and said as what cannot be broken, `refused`, with how many pieces are drawn.
- **A part whose pieces are in several groups that touch nowhere is said**, with what to do, once they are there: on its
  line, and for the part, in the words of [`ka inspect --pieces`](broken.md#several-shapes). So is one whose shapes go
  through each other into a piece that is most of it.
- **The shapes that a part cannot be broken by are links**, where what is said names them by their places in the
  script, `in its shape 125` or `in its shapes 2 and 3`, under `Cannot be broken`. A click on one, or Enter once Tab is
  on it, goes near that shape and outlines it as a piece that is chosen is, those whose boxes meet it thinly, through
  what covers it; `and 3 more` does so with all of them. `<>` at the end goes to the line of the script that made the
  first one: a part of a file has none. The outline goes with the part, with the model it was said of and with Escape,
  and is not drawn while the parts are apart. The words are those of the command line.
- **[What the pieces of two parts rest on](pieces.md#what-rests-on-another-part) is said once all the pieces are made**,
  in the words of [`ka inspect --pieces`](cli.md#inspect): for the whole model, how many two pieces rest, of how many two
  parts, then how many two parts go too deep into each other to rest, with the deepest two, and how many nearly touch, with the nearest two. When it takes too long, the
  sentence of the command says so. For a part, each part that its pieces rest on, `under it`, that rests on them, `on it`,
  or that they touch level, `beside it`, with how many of its own pieces do, in the order of the parts: a click chooses
  it. 12 are listed at most, then how many more. On means that the way from a piece to the other goes up in the model as
  it stands, Y as in the picture, by more than a thousandth; the build and `ka inspect` give the way, and judge none. It
  is found away from the window, of the parts that are seen, and given up with the pieces: nothing is said of it until it
  is known. A part in several groups that touch nowhere is said of itself alone: what rests is between two parts.
- **A click on a piece chooses its part, and the piece in it.** The piece has a thick line around it, and those that
  touch it a thin one, over the picture and seen through the model; no colour changes. The section of the part says its
  number, [as a build has it](pieces.md), from 0, its size along the axes of the part, its volume and how many pieces it
  touches. Its weight and its strength are not said: Kassets knows none. With [`Points`](#points-and-pivots) its
  envelope is drawn too, the form that a game collides with. Neighbours that are finely round, more than 50,000
  triangles together, are counted and not outlined. A click on the same piece again goes to what holds the part, as it
  does on a whole model.
- **A piece is a place, and no identity**: it is let go of with the look, with its part, and once the pieces are made
  again. Escape first gives up [what waits for a click](#a-part-that-is-gone) and stops a movement, then lets go of the
  piece, then of [a fixing](#what-holds-two-parts-together), then does what it does without them.
- **Nothing is broken before somebody asks to see it.** Which parts there are to break, and why some cannot be, is known
  without it. The script then runs once more, away from the window, and the section says how far the breaking is. It
  stops once nobody waits for it, inside a shape too: when they are let go of, a hand takes a setting, or another model
  or tab is shown.
- **A hand on a setting, a movement, a zone that is chosen and [`Place`](#placing-the-pieces-by-hand) are seen on the
  whole model.** The pieces come back once the hand rests, or out of that mode, as far as they were, and only the shapes
  that changed are broken again. They are where a hand put what they are of, saved or not: the script runs once for it. A movement that is played, or
  gone along by hand, puts the model together first, and lets go of the pieces.
- **A script that is saved with its pieces apart keeps them in the picture until the new ones are there**, where they
  are, dimmed once that lasts, and the camera does not move: the building of a placed model that is saved is not seen
  whole while it breaks again. The new pieces then take their place, as far apart. When the new model cannot be
  broken, or has other settings, the model is seen whole.
- **A model that is left for another goes as it is seen**: in its pieces, those of before a change too, until the other
  one is there.
- **The layers and the zones of a part are not drawn on its pieces**, and the section says of which parts: the first ones,
  or how many when it is all of them.
- **It is looked at, and never kept**: no trial, no dot on the tab, no history, nothing written. Nothing falls: what
  a wall resists is known by the game alone. Another model, or another tab, lets go of it.
- **Without a line for `destruction`** in `kassets.toml`, the section only has the lines to write, and a button that copies
  them. With `false`, there is nothing at all.
- [`ka render --broken`](cli.md#a-model-in-its-pieces) makes the same picture, and `ka inspect --pieces` counts the same.

### What holds two parts together

**[What the points of a script hold together](fixings.md) is under `Fixings`**, in the panel: a line for each, with its
name, its `role` and its two ends, `outside` for that of an anchor. An end that is half a millimetre or more from its
part says how far, `post, 0.3 cm away`, as [`ka inspect`](cli.md#inspect) does, once that is known of this very model. For the whole model they are all there; for a part,
an occurrence or a group, those that it or anything that it holds is in, those that hold it to something else first and
those whose two ends are inside it after them; for a point its own. The title counts what is listed.

| | Mouse | Keys |
|---|---|---|
| See what it holds | Point at its line | |
| Choose it, and go near it | Click on its line | Tab, then Enter |
| Choose it in the picture | Click on its mark | |
| Go to its line in the script | `<>`, at the end of its line | Tab, then Enter |
| Let go of it | Choose something else | Escape |

- **One that holds nothing comes first, with why**, in the words of [`ka validate`](fixings.md#what-is-checked): it is too
  far from a part. So does one that is left out as its part is hidden, by hand or by a variant, or as a hand took it away: the title counts it apart. So
  does one that [a hair ties to a piece](fixings.md#which-piece-carries-it) and not to its neighbour, once the pieces are
  seen.
- **The line under the pointer lights both its parts**, with the outline of what is pointed at. The one that is chosen
  stays lit, and no part is chosen by it.
- **As long as the section is open, each of them has a mark at its point**: a square frame, with its name. It needs no
  [`Points`](#points-and-pivots); with them, the dot of the point is in its frame, or beside it on [a
  rope](#what-only-pulls), where it takes a click as the frame does. That of the line that is lit has the colour of what is
  chosen, and is over the others. Their names are read as [those of the points](#points-and-pivots) are, by the same rule,
  the one that is lit first. A mark goes as that of a point does: with a part that is hidden, and while the pieces are
  apart.
- **Once [the parts are broken](#what-a-model-breaks-into), the piece that carries each end is lit** in the place of its
  part, and the line has its number, as `ka inspect --pieces` says it. Until the pieces are made, it has the parts alone.
- **What a hand moves or takes away is said there before the script runs again**, as soon as it is over the picture, in the
  words of the run to come: a part is now too far, or is not there any more. One that was too far and is not says nothing
  more, and one whose point went, or all that it held, is not listed. It goes with the gesture that is taken back. The
  pieces that carry the ends, and what is tied to a rope, are those of the last run.
- **With `destruction = false`, they are listed all the same**, with those that hold nothing, of which `ka validate` then
  says nothing, and one line says that a build leaves them out. Where `kassets.toml` says nothing of it, the lines to
  write are there, as for the pieces. Those that hold [a rope](#what-only-pulls) do not wait for it: they are listed, and
  what is said is of the others alone.
- **With more than 12, the section comes folded.** It is decided once for a model: nothing folds under a hand that gives
  it more of them. A model without any has no section.
- **Their names and their ends are there at once.** How far each is from its parts, and the pieces, are looked for away
  from the window, only while the section is open and once a hand rests: a ring in the title says it. When they take [too
  long to look at](hostile-files.md#what-bounds-a-reading), a sentence over the lines says so, as `ka validate` does. When
  it is those of some models that are placed, their lines say `not looked at`, three of the models are named, and the others
  are counted.
- It is looked at: nothing here writes. The script says what holds.

### What only pulls

**A part that is [a rope](ropes.md) has a section `Rope`**, under its `Fixings`, and so has a part that holds one or that
one is tied to, or what it holds: each rope is then under its name, in the order of the parts, twenty at the most, then
`and 12 more ropes`. Each says how long it is, how wide, and how far it hangs from the straight line between its two
ends, across that line, or under its lower end where it goes deeper: a stay with 1 cm of slack, 10 m up and 1 m across,
hangs 18 cm. That is not there for one that is taut from one end to the other. Lengths are written as [`ka
inspect`](cli.md#inspect) writes them: in centimetres under a metre, in metres from there, to the millimetre.
It says nothing of what is between two points of the script: a rope over a post hangs from the line between its two ends,
and not from each of its halves, and one that is taut over a post 1 m lower than its ends hangs 1 m. Then what it is tied
to, from its start to its end: how far along it, and the part at the other end, or `outside`. Forty ties are listed at
the most, for all the ropes together, then `and 3 more, under Fixings` under each rope that has more.

| | Mouse | Keys |
|---|---|---|
| See what is tied there | Point at its line | |
| Go near what it is tied to | Click on its line | Tab, then Enter |
| Let go of it | Choose something else | Escape |

- **A tie that a hand undid says `was tied to`**, as soon as `Fixings` says that it is left out, whether that list is
  folded or not, and the title over the ties counts it, `Tied to, 1 left out`, as that of `Fixings` does.
- **A line does what that of `Fixings` does**, whether that list is folded or not: it lights the rope and what is tied to
  it, and the one that is pressed has the background of what is chosen, until Escape. A click goes near what is at the
  other end alone, as a rope may be as long as the model, and the rope stays chosen.
- **An end that nothing holds is said**, `Free at its start` or `Free at its end`, as what is only known: it is right for a
  rope that hangs, and for one that is tied by what places its model. It is not said when the fixings [take too long to look
  at](hostile-files.md#what-bounds-a-reading): nobody knows then. Nor of a rope that no build has, as each of its materials
  is hidden. While they are looked for again in a model that changed, the ties of the one before stay, and no end is said to
  be free.
- **The mark of a fixing on a rope is on its line**, where [the build](ropes.md#what-a-rope-is-tied-to) says its `position`:
  the point may be beside it, on the skin of a thick one. Between two ropes, it is on the one that is chosen, or on the
  first in the order of the parts.
- **A place that is as near to two bits of the rope** is said on its line under `Fixings`, in the words of `ka inspect`, and
  comes first there. Under `Rope`, it has both numbers: `2 m or 6.03 m`.
- The length, the width and how it hangs are there at once. What holds it comes with what is found for `Fixings`, by the same
  look at the model. With more than 40 ties, the others are counted: `Fixings` has them all.

### The script beside its model

[The panel](#the-panel) has two sides: `Parts | Script`. Only a model that comes from a script has the switch.

| | Mouse | Keys |
|---|---|---|
| From the parts to the script, and back | `Parts \| Script`, at the top of the panel | Ctrl E, from the text too |
| Read a script that may not run | `Read it`, beside the question | Ctrl E |
| Another script | Its tab | |
| Go to the lines of a part | Click on it in the picture; `<>`, beside its name among the parts | |
| See the parts of a line | Click on the line | The caret, on the line |
| Leave the text | Click beside | Escape, which closes nothing |
| Undo and redo in the text | The two arrows at its foot | Ctrl Z; Ctrl Shift Z |
| Back to the text of the file | `As saved`, the round arrow | |
| Save it | `Save` | Ctrl S |
| Go to the line that is wrong | The message at the foot of the text, or the line over the picture | Tab, then Enter |
| Read the whole message | The arrow at its end | Tab, then Enter |
| Open it elsewhere | `Open in your editor` | |

- **It is the same model, looked at in the same way.** The camera, the part that is chosen and what is tried do
  not change, and each side is found as it was left: what is folded, the tab, the line, the scroll.
- **The script takes 42 % of the window**, from 400 to 600 px, and a model that this would cut [glides beside
  it](#beside-the-list). Beside the list there may be less than 400 px left for the model: it is then opened in
  its tab, and back in the library the panel shows the parts, where there is room for them.
- **One tab for each script it uses**: itself first, then those its last good run read. When it does not run,
  those that it names by `require("./…")` too, which is known from the text. Those of the same name have the
  shortest folder that tells them apart.
- **The text follows the disk** as long as nothing is typed in it: the lines that another tool changed are lit a
  moment, and the scroll stays. The line that stops the script is red, and is gone to when it is in the script
  that is shown, but not under the hand of who types.
- **It is only read when the scripts of the project may not run**: a key that would change it says so over it.
- A script that is not shown says why in the place of its text: it is not a text, it has more than 1 MiB. One
  that is outside of the project is never read.
- `Open in your editor` asks the desktop (`xdg-open`). What goes wrong is said in a message.
- While the keyboard is in the text, no key is for the view. `Tab` writes a tab there.

#### From a part to its lines, and back

**A part marks its lines**: the one where it is made, those that called it, and those of its shapes. The
text goes to the first one, and the others are marked too. A part that was made in a loop has the line of the
loop, as all those beside it.

- When the script that is shown has no line of the part, the tab of the one that made it opens. It stays when it
  has one.
- **Only a hand moves the text**: a click on a part, in the picture or in the list, or on `<>`. From one side of the
  panel to the other the lines are marked, and the text is found where it was left.
- The whole model marks nothing: all the script makes it.

**The line of the caret outlines the parts it makes**, thinner than what is chosen, as long as the keyboard is in the
text. It chooses nothing. A line that calls a function makes all that the function makes. For a call written over
several lines, it is the one where it starts.

**The lines are those of the text that ran.** From a key to the next model, or as long as the text is wrong, nothing
is marked nor outlined: a line may be another one by then.

#### Writing it

**What is typed is seen, and is not written.** A quarter of a second after the last key, or twice a second for a
hand that does not rest, the script runs with the text of the window, and so does every script that uses it.
The camera, the settings and what is tried do not change. A text that is wrong leaves the last good model, and one that never ends is stopped by the next. Only the
model that is looked at, its parts and the pictures of its variants are of that text: exports, the list and the
command line read the disk.

**What is not saved has a dot**: on the tab of the script, on `Script`, on the tab of the model, in the list and
in the grid. A text that is typed back as it was has none.

**Only `Save` writes**, and only the script that is shown. `Ctrl S` does what the foot of the panel says: `Save`
beside the script, `Keep` beside the parts. The file holds the text and nothing else changes in it: the ends of
the lines that were not touched stay, and so do its rights. It is written whole or not at all, and `Undo`, in the
message, puts back the bytes of before, with the text still there to be saved. It does nothing when something else
wrote the file since. A file that cannot be written is said, and the text stays. Several that are saved together are all
written, or none: so are they taken back, and what stops them is said by its name.

**When another tool wrote the file meanwhile**, nothing is chosen for you: `chair.kasset changed on the disk`, with
`Take it`, which one undo of the text takes back, and `Keep mine`, which is then still to be saved. The file is
read again just before each save, so this is asked too when nobody told the window.

**Closing the tab of the model asks**, with the lines that would be lost: `Save`, `Leave it`, `Do not save` or
`Cancel`. When something is tried on the model too, it is [one question for both](#closing-a-tab): `Save and keep`,
`Leave it` or `Throw away`. A script that cannot be saved keeps the tab open. A text belongs to the model it was
typed beside.

**Closing the window asks nothing.** A text is written [in the state folder of the
user](scripts.md#a-text-that-is-not-saved) a moment after the last key, and is there again at the next start, after
a crash too.

#### A text without its script

A script that was taken away, or renamed by another tool, may leave a text that is not saved. When a folder is opened,
one message says how many scripts are not there any more, and `See it` shows their texts over the window, whole and
only to be read. Several are a list at the left. The message stays until it is answered, and comes again the next time
the folder is opened.

| | What it does |
|---|---|
| `Save` | The file is made again at its place, with the folders that are missing |
| `Do not save` | The text is given up |
| Escape, or a click beside | Nothing: the texts go on waiting |

**Both have their `Undo`**, in the message: the file goes away again as long as it is as it was written, and the text
waits. **Nothing is ever written over**, nor through a link, nor out of the project. When the script came back
meanwhile it is left as it is, and its text waits in the tab of the model, where [it is asked](#writing-it) which one
stays. `Save` beside a model whose script has just gone makes it again too.

[The places that a hand gave](#placing-the-pieces-by-hand) wait there too once their model is gone. `Save` makes their
file at its place, over nothing. When the model came back meanwhile, they wait in its tab.

#### Where it is wrong

**The line is red, and why is at the foot of the text**, on one line, always at the same place: under the line it
would push the text while one types. It says the number of the line, with the name of the script when it is another
one that is wrong. A click goes there, in the tab of that script, with the keyboard. The arrow shows it whole, to
be read and copied.

**While one types, a wrong text is normal.** The message comes once the hand rests, stays from a key to the next
as long as the text is wrong, and goes as soon as it is right. Nothing takes the caret away.

**`Stop`, after half a second**, is at the foot of the picture, for what is typed too. The text and the caret stay
where they are, and the message says the line where it was stopped.

## Exporting a script

`Export` is at the end of the line over the picture, for a script of a project whose scripts run. A file has no
such button: it is what an export gives. The number beside it is how many of [the exports of this
script](scripts.md#an-export-and-what-it-was-made-from) are out of date. While that is looked for there is no
number. It is looked for again when a script, a texture, a variant or a record changes.

The button opens a list, which is all used by the keyboard: Tab goes from one to the next, Enter exports, Escape
closes.

- **Each export that is there**, with its variant, its detail and when it was made. One that is out of date has its
  own `Export`; from two on, `Export the 5` makes all of them again, each as it was made. They are made one at a
  time, with how far it is and `Stop`. One that fails says why on its line, and the others go on.
- One that nobody can tell is there with its reason and has no button: its file was changed by something else,
  is gone, or what it was made from is gone. It is not in the number.
- **What the next one is made of**: the variant that is worn, `Fine` or `Light`, the name of the file and
  its folder, beside the script, or in [the folder of the models](kassets-toml.md#export) that the project names, until
  another one is chosen. A name without an end is given `.glb`; one that ends with `.fbx` makes an FBX, its pictures
  beside it. The folder is one of the project, or that of its models: `ka export --to` writes out of them. Without a window of the desktop to choose a folder, a line says so and the
  name may be a path from there.
- **`Fine` or `Light` starts as that of the exports of this variant that are there**, when they are all of one, or else as the
  model is looked at. A name that is typed takes that of the export it would replace. One that a hand has chosen stays, and
  `chair.glb is Light today` says that the file it replaces is of the other.
- **What the file will not hold** of what is seen is said beside the button, before, and in the message, after. So are [the
  labels](assemblies.md#the-label), in the sentence of `ka export`, when a part that is written has one. What several files
  lose alike is said once. The [movements](movements.md#the-clips-of-an-export) that a file does not hold are said in the
  message: a script that asks for clips has them in its GLB or its FBX, as with `ka export`.

The button says what it does: `Export`, `Replace` when it takes the place of an export, `Keep and export`
when something tried is not kept, `Save and export` when a [text of the script](#writing-it), or of one it uses, is
not saved, or when the [places](#placing-the-pieces-by-hand) of the pieces that are seen are not, also those of a
model that it places. A text is then written as `Save` does, and nothing is exported when it cannot be. When both wait
the word is `Save and export`, and a line over it says that what is tried is kept too.
What is tried is then kept as `Keep` does, with its name asked when it has none, and exported after. Escape in place
of the name keeps nothing and exports nothing; the text is saved by then.

What is tried on [single pieces](#trying-other-settings-on-one) of an assembly is never exported, and there is nothing to
keep for it: `lamp_2 is exported as yard.kasset makes it, without what is tried.` is said before.

The file of an export is not in the list of the models: its script is, and leads to it. It comes in the list as
soon as [its record does not say so any more](scripts.md#an-export-and-what-it-was-made-from), and leaves it
when it does again. The tab it was opened in stays, without its star and its category. So does the picture when
it was the only one chosen, until another model is; among several, it is not chosen any more.

Nothing moves in the picture meanwhile: the script is run apart, and gives way to a model that is looked at.

A message says where the file is, with `Undo` (also Ctrl Z, as for what is [kept](#keeping-it-as-a-variant)). It puts the disk
back as it was, to the byte, with the file that was replaced, and takes away the folders that were made. Those
exported together are taken back together. When something else wrote one of them since, nothing is taken back
and it is said. What can be taken back is held in memory, up to 256 MiB, the last one whatever it takes, and until another folder is opened.

## What another tool saves

The model that is looked at is read again when its file, a file beside it that it needs, or a texture
it uses is saved by another tool. The camera, the light and the sizes stay, and nothing is said: the
picture before is there until the new one takes its place. A view that is chosen is framed again for
the new shape, as when the window changes size. A texture that was missing is worn as soon as it is
put where it is looked for. A texture of the folder that was [put on a part](#choosing-a-texture) is
read again too, and the list of the textures follows those that come and go. So is a text of [places given by
hand](assemblies.md#places-given-by-hand). One from elsewhere is not
watched.

- A file is read once nothing was written in the folder for half a second. If it cannot be read then,
  the picture stays for five seconds more, as the rest may be coming; then the page says why.
- A file that disappears is told over its picture, which stays, after the same five seconds. It is
  shown again when it comes back.
- The model of another tab is not read in the background: its tab shows the new one when it is seen.
- A folder that cannot be watched, as one on the network, is looked at each time the window gets the
  focus back. So is a texture in a hidden folder, which is never watched.

Nothing is asked of the disk while nothing changes.

## The list follows the folder

A model that is put in the opened folder comes in the list, in its place, and in its category. One
that is taken away leaves it after five seconds, as a tool may save by deleting then writing. A model,
or a texture it uses, that is saved again has a new small picture; the one before stays until then.

- What is looked at does not move: the chosen model, or else the first in sight, stays where it is
  when others come or go above it.
- The chosen model that is taken away stays in the list, struck out, until another one is chosen. The
  line over the picture says that it is not in the folder any more, in its tab too. It is as it was
  if it comes back.
  Its category is not changed meanwhile.
- With several chosen, those that are taken away are not chosen any more.
- The first script of a folder puts its files [apart](#the-files), and the last one that goes brings them back.
- A category comes with its first model and goes with its last one. The one that is looked at stays so
  as long as it has a model.
- A file that is renamed is one that leaves and another that comes: a category given to the model by
  hand stays with the old name.
- Many at once, as when a folder is copied or a branch changed, come and go in groups, once nothing
  was written for half a second, and are not animated.
- A folder that is not watched whole, for it has too many folders or is on the network, is said so
  under the list. It is compared with the disk when the window gets the focus back, every five
  seconds at most.
- When the opened folder itself goes away, as with a disk that is unplugged, it is said once, under the
  list. Nothing of it is taken for deleted: the list, the favourites, the tabs, what is tried and the
  picture stay. It is looked for every two seconds, and read again once it is back: only what changed
  meanwhile comes, leaves or has a new picture. A place that is there and holds nothing is one whose
  disk is away.

## The tabs

The library is the first tab and is always there, alone too: the picture does not move down when a
model is opened. The list slides away, and the model stays as it was, seen from the same place.

| | Mouse | Keys |
|---|---|---|
| Another tab | Click | Ctrl Tab, Ctrl Shift Tab, Ctrl Page Down, Ctrl Page Up |
| The same, once the row of the tabs has the keyboard | | ← → ↑ ↓, Home, End |
| Close a tab | The cross, the middle button | Ctrl W, or Delete on the row of the tabs |
| Close a tab, the others, or all of them | Right click on it | Menu or Shift F10 on the row of the tabs, for the one that is shown |
| Close all of them | | Ctrl Shift W, wherever the keyboard is |

A model has one tab: opened again, that one is shown. Closing the tab that is shown goes back to the
one shown before it. The keyboard goes with it, to the list or to the picture, and stays on the row
of the tabs when it is there.

A model gets a tab by its first change too, and its tab then has a dot: see
[what is tried is not lost](#what-is-tried-is-not-lost). Closing such a tab [asks](#closing-a-tab), once for
[several of them](#closing-several-tabs), and `Undo` brings it back at its place.

Each tab keeps its camera, its light, its sizes and its eye level. The three numbers of the eyes are
of the tab too: they are where its camera is, which nothing done in another tab moves. A new tab
starts with those of the library.

Two models of the same name are followed by their folder, as long as both have a tab.

Opening another folder closes the tabs, once a folder is chosen. They are there again when that folder
is opened again.

A tab that is not shown holds no model. Those seen last are kept ready, within one limit for all the
tabs together, and come back at once; another is read again, and the picture before stays meanwhile,
as in the library.

### A new version

**The version of Kassets is at the end of the row of the tabs**, small and faint, in every tab: `1.7.2`. A newer one
of [its channel](releases.md) makes it `1.8.0 is out`, with a dot, until it is installed. An older one, that a
channel chosen on a beta gives, is not announced: the card alone offers it. A click opens its card, which Escape
closes; each of its buttons is a stop of the Tab key.

- **What changed**, as [`ka update`](cli.md#update) says it: six lines at most, the newest first, then how many more
  and all the notes of the version. A channel that gives an older version does not say it is out: its title says
  that it is the last one of the channel, `1.2.0 is the last stable version`, and the card asks.
- **`Install 1.8.0` does what `ka update` does**, with the same code: the sum is checked, the new program started,
  and only then is the file replaced. How far it is, in the card and in the row, and `Stop fetching`, which leaves
  everything as it was. A failure says why in the plain sentence of the command, `GitHub cannot be reached, there
  is no network`, then smaller what `curl` said, that the version before is as it was, and `Try again`.
- **Once it is there, `Open again for 1.8.0`**, as when it is [updated under the window](#updated-under-the-window):
  where it opens again, and what is not kept and comes back with it, as `1 setting tried`.
- **It is looked for as the window starts, once a day at most**, in the background: GitHub is asked which versions
  exist, as `ka update --check` asks it, and nothing of the person or of the project is sent. The time is kept
  as it asks, so a window that is closed meanwhile does not make the next one ask again that day; what was found
  is kept beside it: a window that opens later that day says it without asking, and one that opens while another
  asks waits for its answer. A computer without a network sees nothing of it; `Look now` says why, and keeps
  what it finds of the channel in use the same way, or takes away what was found before when it finds nothing.
- **What was found for a channel stays said for it** until an answer of that channel replaces it, also when another
  channel is looked at meanwhile and the network is away: back on `Stable`, the card still offers the version it
  found, and says under its title that the last look could not be made. Never what was found for one channel is
  said for another. An answer that says there is nothing newer takes it away.
- **At the foot of the card, folded: the channel and the switch.** A chevron at the end of the line turns as they
  unfold. Stable, beta or next, each with its sentence,
  looked at at once, and kept in `settings.toml` only once a version of it is installed, as `ka update --channel`
  keeps it: the card says so meanwhile, and a card closed without an install leaves `ka update` as it was. `Look
  for a new version at start` turns the look at start off.
- **In a low window the card never reaches past it.** Its head, its buttons and the line of the channels stay in
  sight; what is between them, and the channels once unfolded, scroll inside it, and the Tab key brings what it goes
  to into sight.
- A Kassets that a package of the system put there, out of the home folder, says its version, and no other is looked
  for: it is updated with the other packages. One that was not published says its version too.

## What comes back

A folder that is opened again is as it was left, at the next start of the window or in the same one:

- its tabs in their order, the one that was shown, and the camera, the light, the sizes and the eye
  level of each;
- the [variant](#keeping-it-as-a-variant) that each model wore, for the models that wore one: one that is gone
  meanwhile leaves the model as it is written, and nothing is said;
- the model that was chosen, the category or the other entry of the column, the
  [objects](#the-objects-and-their-pieces) that were unfolded, the words that were looked for, the place in the list,
  and the widths of the list and of the grid.

A category that is not there any more is `All`. [`Checks`](#checking-the-project) is not kept: the list starts on the
objects. An object that is gone is unfolded again if it comes back.

It is written less than a second after the last gesture, for a window that is killed to come back as it
was too.

The window has the size it had, and [its panel](#the-panel) is closed if it was closed by hand. Its place on
the screen is for the desktop to say.

What was tried on its models comes back too: see
[what is tried is not lost](#what-is-tried-is-not-lost). So does [what is typed in its
scripts](#writing-it).

Nothing moves at the start, and nothing is asked. The list is there first, and of the models only the
one that is shown is read. A tab whose file is gone stays, and says it. The list goes back to its
place once the whole folder is read, by the model that was at its top, for others may have come before
it; what is typed, chosen or scrolled meanwhile wins.

It is written one second after things settle, and when the window closes, never in the folder itself:
see [where things are kept](design.md#where-things-are-kept). A hundred folders are kept, the one left
the longest ago goes first, but none that has favourites. A value that means nothing is as the first
time. A file that cannot be read is renamed beside, with `.damaged` after its name, and the folder
opens as the first time. A path that is not UTF-8 is not kept.

### Updated under the window

A window that is open while `ka update`, or a package, puts another Kassets in the place of the file it
was started from goes on with the one before. It says it, `Kassets was updated to 1.2.0. Open it again to
use it.`, with `Open again`: the window closes once all that closing writes is written, and the new
program opens on the same folder, with the same tabs and what is not saved. When something cannot be
written, nothing is closed, and it is said.

The file is looked at when the window comes back to the front and when a script fails, with no network. The
same version put again, a rebuild or a reinstallation, says nothing; a file that is gone, without another in
its place, neither.

## The picture

What is done on the picture of a model. The keys work from the picture, its bar, the list and the row
of the tabs, which both keep those above for themselves: Shift ↑ ↓ in the list too.

| | Mouse | Keys |
|---|---|---|
| Turn | Drag | ← → ↑ ↓: the camera goes where the arrow points |
| Move | Drag with the right or the middle button, or with Shift | Shift ← → ↑ ↓ |
| Closer, further | Wheel, toward the pointer | + − |
| Turn the light | Its button in the bar, with Shift the other way; drag with Ctrl | L, Shift L |
| [`Inside`](#the-light-of-the-inside): light what is under a roof, or no longer | The bar | Shift I |
| Centre: the whole model, from the same side | Double click beside the model, or the bar | 0 |
| Three quarters, front, right, back, left, top | The bar | 1 to 6 |
| Eye level, or back to where the camera was | The bar | E |
| The [views](#a-view-under-a-name) that are kept | The arrow beside the eye level | Shift E |
| Sizes, with something of a known size beside the model | The bar | S |
| [Points and pivots](#points-and-pivots), or no longer | The bar | Shift P |
| [What is chosen alone](#seen-alone), or the whole model again | The eye in a frame beside its name, or `Alone` under that of an occurrence | O |
| [Smooth or sharp textures](#smooth-or-sharp) | The bar | I |
| [`Place`](#placing-the-pieces-by-hand): move the pieces of an assembly, or no longer. In its tab | The bar | G |
| [Compare](#comparing-two-models) with another model, or stop | The bar | X |
| [A picture of reference](#a-picture-of-reference) beside the model, or over it | Drop it on the view, or `Reference` in the bar | Ctrl V, Shift R |
| [The command that draws the picture](#the-command-of-the-picture), for an agent | `Copy the command`, in the menu at the end of the bar | |

A named view is the one of `ka render --view`, for the shape the picture has: it is framed again when
the window changes size. Once the model is turned, moved or brought closer by hand, no view is chosen
and the camera keeps its distance.

The camera never goes under the ground, which is at the lowest point of the model.

**While a model is looked at, its ground never goes up.** It starts at the lowest point of the first image,
goes down when a setting takes the model lower, by a hand or [played](#playing-a-setting), and stays there:
from the second time a setting is played, nothing moves but the model. The shadow, what is beside, the model
that is compared and the eyes at a height stand on that ground; the camera does not move for it. It starts
again from the model when another one is opened, another variant is worn, or the text of the script changes
or is saved. One picture of `ka render`, a small picture, a view and an export have their lowest point.

### The light of the inside

The usual light comes from outside of the model: a closed room is nearly black. `Inside`, in the bar beside the
light, or Shift I, lights it from every side, as [`ka render --light inside`](cli.md#the-light-of-the-inside) does,
and leaves its roof where it is. It has no direction: the light does not turn meanwhile, and is found again as it was.

It is kept with the camera of each tab, and with [a view](#a-view-under-a-name). The small pictures of the list
are always in the usual light.

### Going near a part

A click on a line of `Fixings` or of what is to know goes near what it is about, and glides there: from a little
above, on its side of the model, near enough for it and for what is around it to tell which one it is. For a fixing,
what is gone near is its point, with what is around it of the smaller part it holds: a bolt or a lamp whole, and of the
foot of a long wall or of a beam, what is near the point, by the size of the model and of the part. Both parts are lit,
as ever. The line under a roof names what is over the eye: the lid of a crate the camera is in, the roof of a room.
While the pieces are drawn apart, the point is not where they are: the camera goes near the smaller part, or
near both when they are about as large.

- **The point is in the picture, and nothing is before it**, beside the panel that covers a part of the picture. What
  the fixing holds, and the larger part where it touches the point, are not in the way. A part that is not of a fixing
  has the same for its middle, and what is against it is not in the way either.
- **What is before it is gone around.** When something of the model is between the camera and the point, the other
  sides are tried at the same height, the nearest first.
- **Under a roof, the camera comes in.** When no side is free and something covers the part, the camera is under it,
  at the height of the part, looking across: as far as it takes to see the part whole, or as the room behind lets it.
  The eye is never in the part, nor under the ground; in a crate it is as close as the wall behind. When no place shows
  the point, it goes where it goes from outside, and the mark of the point is seen through the model.
- **The light of the inside is on while something of the model is over the eye**, and a short line at the top of the
  picture says it, `Under roof  Inside until the camera leaves`. A support on the ground seen from outside is not under
  anything: nothing is said. `Centre`, a view or another line leave, and the light is given back as it was. A hand on
  the camera leaves too, but the light stays while something is still over the eye: in a closed room, the light of
  outside would give a black picture. It is not what is kept: the next start has the light of before. A hand on
  `Inside` meanwhile wins, and nothing is given back then.
- Another model is framed as if the camera had not come near: from where it was before.
- The first time, the model may not yet be known well enough for it: the camera goes as from outside, then on once it
  is.

### Points and pivots

`Points`, in the bar, or Shift P, shows over the picture where the [points](assemblies.md#points-pivots-what-comes-off-volumes)
of the model are: a mark, its name, and its three axes, X in red, Y in green and Z in blue. The part that is chosen
last has a ring at its pivot, with the same axes; a material and a zone have the one of their part.

A point faces +Z, [as the front of a model does](scripts.md#the-functions), and a short arrow goes from it that way, in the
colour that the theme has for what is chosen, with the line of the theme around it. It is as long on the screen
whatever the size of the model or the matrix of the point is: the turn and the mirror of the point are in it, and the
size is not. It is longer than the axes, which it goes beyond, and has a head: it is told from the blue axis that it is
along. A volume has none. When the way comes straight at the eye, or goes straight away from it, an arrow would be a
stain: a ring takes its place, with a dot in it for the first and a cross for the second, and the two fade into each
other as the camera turns.

A point that carries a [volume](assemblies.md#points-pivots-what-comes-off-volumes) has the thin outline of its box too,
in a quiet colour of the theme: it is only there to be found again, and a click on it chooses nothing. What of it
crosses the picture is drawn even when its point is out of it. Of another shape, the outline is its edges that are not
smooth, and those that are open; all of them for a shape of 64 triangles at most. They are found once, when the shape
is made, and 2,000 at most are drawn, those that bend most. A picture draws 20,000 edges of volumes at most: past them,
and past a million triangles of shapes in one model, a shape has the box around it. Hundreds of dense volumes do not make
the window slow.

They are seen through the model. A click on a mark, or on its name, chooses the point, as its row in the panel does;
with Ctrl it is one more. A part that is hidden takes its points with it. One that [holds two
parts](#what-holds-two-parts-together) has its line chosen in place of its row, while that is listed.

**No name is over another, nor over another mark.** The names are laid out one after the other: that of the one that
is chosen, or lit, then that of the one under the pointer, then the nearest. Each goes under its point, or where that is
taken over it, then at its right, then at its left. A name that has no room is not read: its mark stays, and its name
comes under the pointer, over the others. All of them together cover a twentieth of the picture at most, so that the
model stays seen in a small window: it is the room that decides, and not the number of points. A name that several
points have says whose each is, by the occurrence it is in or the part that holds it: `latch · shed_2`.

While a hand or a glide moves the camera, each name keeps its side of its point, and one whose point leaves the picture
goes. Once the camera rests, they are laid out again for what is seen. A name that was read keeps its place unless one
clearly nearer needs it, by a fifth of the depth that the marks span, and keeps its side while that is free: a small
turn changes few names, a large one gives them to what is in front. What changes fades, and a name that goes to another
side leaves the first before it comes on the second.

It holds from a model to the next, and is gone with the window. The marks are over the picture and never in it: not
in one that is written, nor in the small ones, nor beside [a model that is compared](#comparing-two-models).

### Smooth or sharp

How the pixels of a texture look from close. The bar says which way is seen, `Smooth` or `Sharp`, and a
click on it, or I, tries the other one: at once, on every model that is looked at, the two of a comparison
too. **It is only tried**: nothing is written, no model is changed by it, and it is gone with the window.

`Keep for the project` is beside it as long as what is seen is not what the project says. It writes
[the line of `kassets.toml`](kassets-toml.md#render) that `ka render` and the small pictures follow, and these
are made again. `Undo`, in the message, or Ctrl Z, gives the project its line back: what is seen stays, and is
only tried again.

A line that something else writes is followed, over what was tried. One that is not understood is said, and
changes nothing in what is seen.

### The command of the picture

`Copy the command`, the last line of the menu at the end of the bar, copies the [`ka render`](cli.md#render) line
that draws what is seen. It is for an agent, who is shown that way where the person looks:

```text
ka render props/crate.glb --folder . --size 1840x1106 --output /tmp/crate.png --force --camera '{"target":[0.0,0.42,0.1],"yaw":28.5,"pitch":12.25,"distance":2.1,"field_of_view":40.0}' --light 3,50 --trial
```

- **It is run in the opened folder**, which the model is given from. `--folder .` comes when the model is in a
  folder under it: its textures, its project and its trial are found there, as in the window. A name is quoted for a
  shell, whatever it holds.
- **The picture goes in the folder of the system for what is temporary**, over the one before: nothing is left in the
  project, and the line may be run again.
- **Beside that, it says only what differs from what the command does by itself.** A model as it opens is
  `ka render crate.glb --size 1840x1106 --output /tmp/crate.png --force`: the size is always that of the picture, in
  pixels of the screen.
- **The camera is the one of the user.** A view of the bar is said by its name, and any other camera as `--camera`, each
  number with as many digits as it needs for the same pixels, and no more. A model that [glides](#beside-the-list)
  beside what covers the picture is drawn in the middle of it.
- `--light` is the light that was turned, or `inside`. `--textures` is how textures look when it is only tried,
  `--variant` the file of the variant that is worn, `--trial` what is tried and not kept, `--detail light` the
  detail, and `--motion` with `--at` the moment that a movement stays on.
- **The picture is the same**, on the same adapter. What the command cannot draw is said by the message that says it
  is copied: places given by hand or a text of a script that are not saved, the piece that follows the pointer, a
  setting or a movement that plays, the pieces, what is seen alone, the sizes, the model it is compared with and the
  picture of reference.
- The ground is that of the model at rest: not one that a setting that was played took lower.

## The panel

At the right of the picture is what can be done of the model: the list of its parts, under it all of what is
chosen of them, and [the script itself](#the-script-beside-its-model). It is there from the start for every
model that is shown, from a file or from a script, in the library and in a tab.

| | Mouse | Keys |
|---|---|---|
| Open it, or close it | The button at the end of the line over the picture, pressed while the panel is there | P |
| Open it on the script | `Read it`, beside a script that may not run | Ctrl E |

- **Closing it is a choice, and is kept**: for the next model, in every tab, and at the next start, until it is
  opened again. It lets go of the part that is chosen.
- **A part that is chosen brings a closed panel**, and it goes away once none is. So does a name that is asked for
  [a variant](#keeping-it-as-a-variant). Neither changes what is kept.
- **Escape never closes it.** It goes, one press at a time: out of a field, a layer or a control that has the keys,
  then out of [what is seen alone](#seen-alone), then it lets go of the part, then gives the keyboard back to the
  picture. Without a model behind, it leaves the script.
- **Beside the list it leaves at least 400 px to the model**, and does not come by itself where there is less, as in
  a window of 1100 px. The button opens it all the same.
- **What is chosen is in sections, one under the other**: for the whole model `Settings`,
  [`Animations`](#the-movements) when its script declares movements, [`Placed by hand`](#placing-the-pieces-by-hand)
  when a hand placed some of its pieces or in that mode, [`Pieces`](#what-a-model-breaks-into) when it breaks,
  [`Fixings`](#what-holds-two-parts-together) when it says some, `Look`, `Numbers` and `Made of`, the look folded at
  first; for a part, its `Look`, after its `Pieces`, its `Fixings`, [`Rope`](#what-only-pulls) when it is one, and the
  [`Settings`](#the-occurrences-of-an-assembly) it was made with when it is an occurrence, and
  [`Place`](#placing-the-pieces-by-hand) before them when it is placed by hand or in that mode.
  They scroll together under the name of what is
  chosen. The title of each stays in sight: at the foot of the panel while what it holds is further down, at
  its top while that is scrolled through. Those at the foot leave 120 px under the one at the top, for what has the
  keyboard: in a panel too low for all of them, the last ones go out of sight until it is scrolled to. A click on a title goes there, or folds it once it is there. One that
  a hand unfolds, by its title or by the keyboard, comes into sight: the panel glides until its title is at its place and
  as many of its first lines as fit are seen. One that unfolds by itself moves nothing. Each
  stays folded or unfolded as the hand left it, until another model is shown. The list keeps about a third of
  the panel for the whole model, and gives way to the look of a part, down to three rows, with the row of the part in
  sight: the look scrolls under it. A search that is typed gives the list back its share, with what it finds, and
  Escape in the search gives the look its room again. The list grows and shrinks over the panel's time.
- There is nothing at its place while no model is shown: before the first one, in an empty folder, for a model
  that cannot be read or a script that may not run. It stays, with what it holds, while the next model is read.
- The first model is beside it from its first picture. Then the panel moves only [what it would
  cut](#beside-the-list), and never the camera.

### What there is to know

`3 things to know`, under the top of the panel, is what `ka validate` finds in the model that is shown, in the same
words. There is no line when there is nothing to know. While the panel is away, its button has the number.

| | Mouse | Keys |
|---|---|---|
| Open the list, or fold it | Click on the line | Tab goes to it, then Enter |
| Go to a part | Click on what is said | ↑ ↓, Home, End in the list |
| Open what is said of several parts, or fold it | Its arrow | ← → |
| Let go of it, then of the list | | Escape |

- **A click chooses the part and [goes near it](#going-near-a-part)**, on its side of the model. `Centre` shows the whole model again. What
  is about no part, as a unit that may be wrong, moves nothing.
- **For a script it also goes to the line that made the part**, as [`<>`](#from-a-part-to-its-lines-and-back) does:
  the list is over both sides of the panel, and stays there. Where there is no room for the text, the model goes to
  its tab.
- **The same thing on several parts is one line.** It chooses them all and opens on each. The number counts each of
  them.
- What is said is on one line, cut when it is long. All of it is under the list for the one that is chosen, with
  `Choose a texture` when one is missing and `Its limit` for what is over [a limit](#the-limits-of-the-project).
- **A limit that the model goes over is red, and first**: what it has, then what it may have. All the rest is amber.
- A part that is hidden stays hidden. It is chosen, and its outline is drawn where it was until the pointer is in the
  picture.
- **A part has the sign in the list of the parts.** A folded object has it fainter for a part that it holds.
- The list stays open or closed from a model to the next.

**It follows what changes.** A script or a file that is saved is looked at again, and what was said stays until its new
model is there. A texture that is missing is not said any more once each part that needs it was given another one,
by a trial or by a variant: with the trial taken back, it is said again. An opacity, or what emits light, is never
replaced, and is still said. All of this is found away from the window.

What `ka validate` says of [the movements](#the-movements) is there once each is noted, as it is noted for the model that
is shown. Three things of `ka validate` are not there. The settings of a script are not tried at their limits, nor is a
movement that it would take too long to note. The parts of a variant that are gone, and the settings that the script does
not take, are said over the picture once it is worn. [`Checks`](#checking-the-project) has all of them.

**The numbers of the model** are under its controls when it is chosen whole, and scroll with them: its triangles, its
parts, its materials, its textures, and what it takes in the memory of a graphics card, as `ka inspect` counts it. One
that is over a limit is red, with the limit beside it. Under them is [what it is made
of](#the-occurrences-of-an-assembly).

**The triangles are two numbers when parts share a mesh**: `2,140 drawn`, each mesh as many times as it is shown, and
under it `214 unique`, each mesh once, as the file holds it. Each is red over its own limit, `triangles` or
`unique_triangles`. When nothing is shared one number is both, and is red over either limit. A part that is hidden counts
in the two.

### The limits of the project

What the project says its models [may be](kassets-toml.md#limits), in a page over the panel, beside a model that says
what it has. The file and the rules are those of [`ka limits`](cli.md#limits).

| | Mouse | Keys |
|---|---|---|
| Open the page | `Limits of the project…` in the menu of `All`, `Limits…` in that of a category, or `Its limit` on [what is said](#what-there-is-to-know) of a model | The menu key |
| Those of the project, or of a category | The list at the top of the page | |
| Set one | Type in its field; `names` is a list | |
| No limit there | The cross in the field, or empty it | |
| Save what is typed | `Save` | Ctrl S |
| Give it up | `Leave` | |
| Back | The arrow | Escape |

- **What is typed is a trial.** Its line has a dot, the foot of the page says `Not saved` and how many, and nothing
  else judges with it. It is kept from a page to another, and one `Save` writes all of it. A line that is given back
  what is saved is no trial any more.
- **What the model has is on the same line**, red when it is too much for what is typed. On the page of a category, it is
  there for a model of that category.
- **How many models would go over** is said under the lines, before anything is saved, of the models known so far: those
  that were read since the folder was opened, as they were last read. No other is read to answer it. It opens on their
  names, which come into sight, and a click shows one.
- **In a category, the limit of the project is in grey** where it has none of its own.
- Going back with something typed gives it up, and the message has `Undo`. What was saved has it too, as Ctrl Z does as
  long as the folder is open: nothing is taken back once something else has changed those limits.
- **What another tool writes is taken at once**, and the lines that changed are lit a moment. What is typed stays.
- **When `kassets.toml` is not understood**, the page says why, with the line. The fields are closed and no limit counts
  until it is put right; what was typed waits.

With no limit nothing is judged, and nothing is said. The limits, and the category of the model, are followed without
reading the model again, but for [`apart`](kassets-toml.md#pieces-that-touch-nothing): how far its pieces are is
measured only once a line of the project says it, so a model is read again then. Until that line is saved, a model
has no number for it and a trial of it judges nothing: its line says `once saved` where the number would be, then
`once the hand rests` from the save to the measure. A script
is judged as it is seen, with the settings that are tried: what goes over only with other settings is for
`ka validate`.

## The parts

A part is an object of the model, or one of the materials of an object. An object that holds nothing
and has one material is one part with it.

The first row is the whole model: `Whole model`, with its name beside, in the list and under it. When
the model has a single object at its root, that object has no row, for it is the whole model under
another name: what it holds, its materials too, comes right under the first row. What a trial or a
variant says of that object is still drawn, the whole model shows it and gives it back, and the
command line names the object as before.

| | Mouse | Keys |
|---|---|---|
| Choose a part | Click on it, or on its row | In the list: ↑ ↓, Home, End. P gives it the keyboard when it opens the panel, Tab goes to it |
| Choose what contains it, up to the whole model | Click again at the same place | U |
| One more, or one less | Ctrl and click | |
| All those on the way, in the list | Shift and click | Shift and the same keys |
| Fold or unfold an object | The arrow of its row | ← → |
| All those that are [the same](same.md) | `×5`, beside its name | A |
| [Seen alone](#seen-alone) | The eye in a frame, beside its name | O |
| Nothing chosen | Click beside the model | Escape, once what is alone is not |

What is chosen has an outline, fainter where something hides it, and its row is in sight in the list.
A part is seen through the holes of a texture, and so is a click. A mouse that moves by less than 4 px
while it is held is a click: past that it turns the model, or its light with Ctrl.

The list is in [the panel](#the-panel), over the picture. When it comes with a part, the model does not move:
the second click lands where the first one did. Only a model that the list would cut
[glides beside it](#beside-the-list). Under the list is what is chosen: its name, the objects
it is in and [the occurrence](#the-occurrences-of-an-assembly) around it, its material and on how many objects of the model that one is, then [what changes
it](#changing-a-part). Nothing chosen is the whole model, whose row is then neither marked nor outlined.

When the list has more than 24 lines to choose, the objects come folded, but for those that hold [an
occurrence](#the-occurrences-of-an-assembly), and it has a search, which looks in
the names of the objects and of the materials, and in [the labels](#the-label-of-a-part). Escape goes from it
to the list. When nothing is found, it says `“velvet” is not in chair`.

An object that is there several times says so beside its name: `×5`. The five are then chosen
as if each was by hand: what is done is done to all in one step, and each keeps its own changes. The
words over the button say how many of them are mirrored. A material of such an object goes to the same
material of the others. The objects are compared the first time that a part of a model is chosen, away
from the window: the count comes once that is done, and moves nothing. A long name is cut for it. What
is the same, and what is missed: [`same.md`](same.md).

Two parts of the same name are told apart as in [`changes.md`](changes.md): `leg` and `leg#2`. One
without a name is `#1`.

**A part is an object**, here as in `ka inspect` and in [the limits](kassets-toml.md#limits): a chair of 12 objects has
`12 parts`, though the list has a line for each material of those that wear several. Those lines are chosen as the
others, and are said by their name: `2 parts, 1 material`.

What is chosen is of the model that is shown. It holds when that one is saved by another tool, for the
parts that keep their names, and goes away with another model.

The chosen row that is in sight stays so when the list gets lower, for the window does or the colour
unfolds.

### The label of a part

[A label](assemblies.md#the-label) that a script gives is read in place of the key, with the key after it:
`Lamp by the door · lamp_1`. A part without one is said by its name alone.

- **In the list**, the label is cut in its middle when there is no room for both, and the key stays at the end. The name of
  the source of an occurrence is left out first: the sign before the row says it, and so does the part once it is chosen.
- **Of a part that is chosen**, the label is in place of the name, and the key is on the line under it, after the objects it
  is in: `row / lamp_1`. The key is the last thing that is cut there, whatever the label.
- **The search** finds it by its label, by its key, or by words of both. What it holds is found by the names alone.
- A finding, the list of what is not kept, the message of a look that is copied and the button that chooses what contains
  a part say both too, with 40 letters of the label at most.
- The objects a part is in, one that is gone and one that takes what it had are said by their names, which are the path that
  is written.
- The label of the single object at the root is not shown, as that object has no row.
- When the script gives another label, what is chosen, folded and changed stays.

### The occurrences of an assembly

A script that makes its model of [others](assemblies.md) has their occurrences in the list: a sign, the key of each,
and the name of its source in grey, `chair.kasset`, or `street.kasset:5` for a model that stays in its script. One that has [a
label](#the-label-of-a-part) leaves that name out. Pointing at the sign reads the source with its folder.
A file, and a script that is made of itself alone, have nothing of what follows.

| | Mouse | Keys |
|---|---|---|
| See it [alone](#seen-alone), as it is there | `Alone`, under its name | O |
| Open the source of an occurrence | `Open`, beside it, or in the menu of its row | Tab goes to it, then Enter |
| Open it with the values of the occurrence | `Open as placed`, beside `Open`, or in the menu of its row | The same |
| All those of the same source | `All 10 of them`, beside it | The same |
| Choose the occurrence that a part is in | The line under its name | The same |
| Read what the whole model is made of | `Made of`, under its numbers | Tab goes from a source to the next |

- **An occurrence comes folded**, however few parts there are, and so does all that holds none. What holds some is
  unfolded. What a hand unfolds stays so from a shape to the next, and an occurrence that comes meanwhile is folded.
- **One that is chosen says its source, and all the settings of its script in `Settings`**, a section of its own before
  its look: each has the control that it has [in its own tab](#its-settings), in the order and the groups of the script,
  and [is tried there](#trying-other-settings-on-one). What the script did not read is grey, as in its own tab.
- **Where a value comes from is said when it is known**: `<>` at the end of its line for one it was given, which goes to
  the line as [the one of a part](#from-a-part-to-its-lines-and-back) does; a sign that has the name of the
  [variant](assemblies.md#with-settings-a-variant-or-a-file) it was given; nothing for one as the script writes it, which
  is fainter. That a value is computed from a setting of the assembly is not known: its line says it. A line over them
  sums it up: `1 given by room.kasset, 1 from narrow, the others as written.`
- **Several occurrences of one script** have the section too, which says `read only`: a number that is not alike has both its ends, `1.20–1.50 m`,
  a word `Mixed`, and what does not come from the same place says `not all alike`. Of several scripts, there is none.
- **`Open` opens the model of that script in its own tab**, as from the list, or shows the tab it has: its settings are
  then its own, not those of the occurrence. A source that stays in a script has no tab: its line is gone to, in the text.
  When the script is gone, or is not in the list of the opened folder, a message says so and nothing else happens.
  A [file that is placed](assemblies.md#with-settings-a-variant-or-a-file) is opened so too, in its tab: it is the source,
  and not the line that asks for it.
- **`Open as placed` opens it with the values of the occurrence**, tried and not written, as if a hand had put them, in one
  step of [the history](#taking-it-back): it is the place to try others on the piece alone. It wears the variant that the
  occurrence was given, as the list does. What was tried in its tab is not lost: one step back gives it again, and so
  does `Undo` in the message that says it. A source that stays in a script, and a file, have only `Open`.
- **A part inside an occurrence says it**, on a line under its name, as the row of that occurrence does: the sign, its
  label or its key, and its source, `lamp_2 · lamp.kasset`. The source is the last thing that is cut. That line chooses the
  occurrence, which then has `Open` and `All 10 of them`. The nearest one around is said; the one around that one is said
  once it is chosen. Several parts, or a material, say one only when all of them are in it. A part that the script itself
  makes says none.
- **`All 10 of them` are those of one line of `Made of`**: the same source, in one
  [configuration](assemblies.md#the-configuration). One that was given what its script says is with those that were given
  nothing; the same script with other values is another one. They are chosen as if each was by hand: nothing is changed by
  it, and what is done then is done to each, in one step. There is no button when there is only one.

**`Made of`** has a line for each source, in the order of the parts, the script itself first: how many times
it is there, the triangles of one and those of all, then its variant and its settings that are not as its script says.
However it was asked for, one [configuration](assemblies.md#the-configuration) is one line.
**A triangle is counted once, for the nearest source around it**: a shelf is without its books, which have their own line,
and what is in all of each line makes the triangles that are drawn. No line says what is unique: parts of one source may share a mesh, and so may two sources.
The triangles of one are those of the first: where a script draws by chance, the others may have more or less. One whose part
another model gave back as it is has no occurrence of its own, and says which one. A part that is hidden is counted, as in the
numbers over it. After twelve lines, the others are counted together with their triangles; `ka inspect --json` has them all.

#### Trying other settings on one

The settings of one occurrence that is chosen are changed as those of the model are: the piece is [made again in its
place](assemblies.md#other-settings-tried-on-one), under the hand, and all the rest stays as it is.

- **Another variant of its model is tried in the same way**, in the first line of the section: `As placed`, then those of
  that model by their names, and `No variant` when the assembly gave one. Its settings, its colours and what it hides are
  seen on the piece alone. What the assembly gave goes over what the variant says, and what is tried on a setting over both:
  each line says where its value comes from, and the arrow of a setting gives back that of the variant. A piece of a file
  has that line alone, when the file has variants, under the title `Variant`.
- **It is a look at one piece, and not a change of the assembly**: `Only here: yard.kasset does not follow.` takes the
  place of the line that sums the values up. What the assembly computed from what it gave stays.
- **It is a trial as another**: a dot on the line, on the row of the piece, on the tab and on the model; one step of [the
  history](#taking-it-back) for a gesture, that of the whole model; and it waits with the model from one start to the next.
  The arrow at the end of a line, or Delete, gives one value back, `As placed` in the menu of the title all those of the
  piece. The mark of a slider is at the value that it gives back.
- **`Keep beside its place` writes it in [the text of the places](assemblies.md#its-settings-and-its-variant)**, for a piece
  that a hand can move: what is tried goes over what was kept there, one setting at a time, and is not tried any more. The
  piece stays where it is seen. It is one step of the history, for both. As a move, it is not on the disk before `Save`, and the script is not touched, but for
  the line that asks for that text, the first time. A value that is kept says `kept in yard.placed.toml` in the place of the
  script that gave it, the value of the script too, and `As the script says`, beside `Place`, takes the whole table back.
  The arrow of its line, `As the script says (Delete)`, takes that setting alone out of the text, as `ka place --setting
  high=` does: one step, not saved before `Save`. Over a value that is tried, it gives back what is kept first. A setting that
  its model does not have any more has a line of its own, after the others, with its value as the text writes it and `not in
  lamp.kasset any more`, and is counted with the others: its arrow takes it out.
- **The line for the script is under it**, for who wants it there,
  `lamp:make({ high = 4 }, { variant = "worn-2k4p" })`, with a button that copies it and the place where it goes. The
  model has the name that the script gives it on that line, the word before its one `:make`: where there is none, the line
  starts at `:make`, and says to put the name before it. The message of the copy says when that line of the script places
  others too: the piece then needs a line of its own. The value is the one that is seen: `s.high` is to be put back by hand.
- **`Keep` keeps the rest**, and what is tried on a piece is still tried, on the variant that is then worn. The message
  says it. With nothing else that is tried, there is no `Keep`. Kept over a variant that has pieces tried, both go on
  there, that of what is kept where a piece is in both, and `Undo` gives each back to where it was.
- **A variant that something else writes** is seen as it is now, with its pieces: nothing is asked when only pieces are
  tried on it, and the steps before that are not undone any more.
- A piece whose script draws from `math.random` may be another one once its line is written in the assembly.
- **A thousand pieces at most** are tried at once: on one more, nothing is, and a message says it.
- **A variant that is not there any more**, or that cannot be read, leaves the piece with that of the assembly. It is said
  over the picture with the settings that a script does not take, and stays tried until `Forget it`: it is worn again when
  it comes back. One that is changed on the disk is seen as it is now.
- **What its script refuses** leaves the last model that was made, with why over it, and `As placed`.
- **A piece that is not there any more**, as its script was changed, is said [with the parts that are
  gone](changes.md#a-part-that-is-gone), and nothing takes it away: `Let go` does. So is one that `:make` does not give any
  more. One that a setting of the assembly takes away waits in silence, as any part.
- The small pictures of the library, of a model or of a variant, are of what is kept: they never have it. Those of the
  list over the picture do, as they are of what is seen now, and so does another model that it is compared with.

### Placing the pieces by hand

`Place`, in the bar of an assembly that is in its tab, is a mode: a hand then moves, turns and takes away its pieces,
and puts others down.
Without it, a drag that starts on a crate would move it when one wanted to turn around it. What the hand does is written
in [the text of the places](assemblies.md#places-given-by-hand), `yard.placed.toml`, as [`ka place`](cli.md#place) writes
it. The script is not touched, but for the line that asks for that text, the first time.

| | Mouse | Keys |
|---|---|---|
| The mode, or no longer | `Place`, in the bar | G; Escape leaves it, from the picture |
| Choose a piece | Click on it | P, or Tab when the panel is there, then ↑ ↓ in [the list](#the-parts); Escape goes back to the picture |
| Move a piece, with what stands on it | Drag it | ← → ↑ ↓, by 10 cm; with Alt, by 1 cm |
| Move it alone, from under a pile too | Drag it, with Ctrl | Ctrl and the arrows; with Alt too, by 1 cm |
| Move several together | Choose them, with Ctrl and a click, then drag one of them | Shift and ↑ ↓ in the list choose those that follow each other, then the same keys as for one |
| Line it up with nothing | Alt, while it is dragged | The keys line up nothing |
| Raise it, lower it | `Y`, in the panel | Page Up, Page Down, by the same |
| Turn it, or several around the mean of their pivots | The handle of the ring at the foot, by 5° | R, by 15°; Alt R, the other way |
| Take away what is chosen | `Take away`, in the panel | Delete |
| Put one more model down | `Put down`, in the bar, or in the panel with nothing chosen; then a click | Tab to `Put down`, then Enter, and the same in its list. ← → ↑ ↓ move it, by 10 cm, or by 1 cm with Alt; Enter puts it down |
| Repeat what is chosen | `Repeat`, in the panel: how many, how far apart, and which way | Ctrl D: one more, against it, along X; again, one more after that, once the one before is made. Tab to the fields, and to `Along X` or `Along Z`, then Enter |
| Give up what is held, or what is not put down yet | | Escape: it is where it was, or is not there |
| Where its script puts it | The arrow beside `Place`, in the panel | Tab to it, then Enter |
| Put back one that was taken away | `Put it back`, in the panel | Tab to it, then Enter |
| Type where it is | `X`, `Y`, `Z` and `Turn`, in the panel | Tab to them |
| Save the places | `Save`, at the foot of the panel | Ctrl S |
| Give them up | `Give up`, beside it | Tab to it, then Enter |
| The places that another tool wrote, or those of the hand | `Take it`, `Keep mine`, over the picture | Tab to it, then Enter |
| Turn the camera, move it | As always, beside the pieces | Shift and the arrows |

- **A piece that has [settings of its own](#trying-other-settings-on-one) in the text keeps them** wherever it is moved, back
  where its script puts it too. One that is taken away loses them.
- **What is dragged follows the pointer, and rests on what is under its middle and looks up**: the ground, a slab, the lid
  of another crate. Nobody has to think of a height. [The ground](assemblies.md#what-a-piece-put-by-hand-meets) is as low as
  the model, which no hand lowers, but for its ropes. Seen from under 10° over the ground, a piece moves across only.
- **A piece that is sunk in something as it is taken goes as deep in what it is dragged on**: a post 40 cm in the ground, a
  plant in its pot.
- **Escape goes back one step at a time**: from what is on the panel to its list, from the list to the picture with what is
  chosen, then out of the mode.
- **R and the arrows pressed while the pieces are made ready wait**, said by `The pieces are being made ready.`, and are
  done once they are, in their order, for the pieces that were chosen at the press. One whose pieces are not there any
  more is dropped. G is `Place` wherever the keyboard is in the tab, but in a field.
- **Brought to the side of something, a wall or a crate that hides the place, a piece stands against it**, and none of
  it goes in: turned, by its corner. It stands against the shape of what is under the pointer, a post, a barrel, the
  corner of a wall, coming along the way out of the face that is there; from the side of the eye, when that face looks
  away, seen over what it is of, along that way mirrored in the view, so that it does not jump where the face turns. A
  shape with too many triangles near it for one move stands it against the face until it is let go. It slides along
  that side, and does not jump as the pointer goes from the floor up to it. Only its own shape is looked at, not what
  goes with it. Where another side is behind it, nearer than it is wide, it is where the pointer is. In a corner, a
  piece that would go into the other side by less than half of its width is moved out of it along the first one, and
  stands against both, unless something is where it would go. What it is lined up with does not pull it into that
  side. What it is seen over as it is taken is no floor for it while the pointer is over that, but it does not go
  into it: it comes on its way until it is against it, even a row of drums that are one part, which the pointer
  never leaves. Where that takes too many triangles for one move, it stays where it was until it is let go.
- **A piece that is held stays under the pointer when the camera moves**: by the wheel, by a view, or as the panel comes or
  goes. One that follows the pointer without a button waits while a button moves the camera, and comes once it is
  released.
- **What stands on a piece goes with it**, two crates on a third, when it is dragged, turned, pushed by a key or by a
  number: all of it is one step. It is found by contact as the gesture starts, and each piece gets its own place in the
  text. `Take away`, `As the script says` and `Repeat` are for what is chosen alone, and the picture says what is left
  over nothing.
- **Several pieces that are chosen move as one**, with what stands on any of them, once. The one that is dragged leads:
  it rests on what is under it, and the others keep their place beside it, in height too: over nothing, or under the
  ground, if need be. For the keys, the ring and the panel, the last one that was chosen leads: the numbers are its own,
  `crate_7 and 3 others.`, and one that is written moves them all by as much. With Ctrl, what stands on them stays.
- They turn around the mean of their pivots, the same way whoever leads, so that a turn back brings them back. They line up
  by the sides and the middle of the box that is around them all. When the one that leads is in a group that leans, they turn
  around the axis of that group, and one that is upright may not keep its place beside the others.
- **Turns that follow each other count from the first**: turned, then turned back, all is where it was. Each is a step.
- `Take away`, `As the script says` and `Repeat` are for them all, in one step. `Repeat` puts down whole groups, and the
  last one is then chosen. When one of them cannot be repeated, none is, and it says why.
- One that was taken away, and is chosen with others, is neither moved nor counted. `As the script says` brings it back.
- A press on one of them that moves nothing chooses that one alone, and a drag of any other piece takes that one alone.
- What cannot be moved is left where it is and said, with how many others are, and the rest moves.
- **A piece that is dragged lines up** with the sides and the middle of what is less than 3 m away, when they are within 8
  pixels, however far the camera is. A line goes to the other piece, with how far it is.
- With Ctrl, a click on a piece chooses it with the others, or no longer: by any of its parts, once the pieces are made
  ready. Beside the pieces, a drag with Ctrl turns the light, as out of the mode.
- **`Put down` lists the models of the folder**, those that were looked at last first: 60 at most. While it is open,
  a letter that is typed is for it, and not for the picture: R turns nothing. In a short list it goes to the next
  name that begins with what was typed in the last second, and a long one has a field for it. The one that is chosen
  is made away from the window, then follows the pointer as a piece that is dragged, until a click. Escape gives it up.
  What is asked of it while it is made is done once it is there, in its order: a click puts it down where the pointer
  was, and the keys that come after it are for the piece that it put down.
  Without a pointer, it comes in the middle of the picture. It then stays there, or where an arrow moves it, when the
  camera moves, until the pointer does. Enter puts it down where it is seen.
  The model is put down as it is written. Each has its small picture, asked for as the list asks for its own: those at
  the top first, and none of a script that the project does not trust.
  A model whose file is gone is not in it, from the moment that the window sees it go. One that goes as it is chosen
  is said by the name that the list had, and never by the path of a file: `yard_crate is not put down: it is not there
  any more`.
- Up to 15 of the 60 are files, and an export is none of them. A model that is not in the list is there, first, once it
  was looked at in the library.
- While one is waited for, or follows the pointer, a press of the left button is for it and does not turn the camera. The
  wheel, the other buttons, and the left one with Shift or Ctrl act as always.
- **`Repeat` puts as many more of a piece in a line**, from 1 to 50. How far apart is what is left between two of them,
  and not from pivot to pivot as the `--by` of [`ka place`](cli.md#place).
  Each has its own key, and nothing ties them afterwards. They are seen once the script has run, and the last one is then
  chosen: the next `Repeat` goes on from it.
- **No script runs while a piece moves, nor when it lets go**: only places change, and they are those that the script will
  give, to the last bit. What the script computed from the piece does not follow, and the panel says it: `Only the piece
  moved: yard.kasset does not follow.` Only a piece that the model does not have asks for a run: one that is put down, as
  soon as it is chosen in the list, those of `Repeat`, and one that the last run took away and that comes back. So does
  one that was put down and is not there any more: given up, taken back or taken away, the script runs again without it.
  One that a hand put down, and that the places do not give any more, is not chosen from then on, though the model has
  it until that run is over.
- **A piece of a loop is moved alone**: `One of 12 that yard.kasset:26 places. The others stay.`
- **An arrow goes along the axis of the model that is the nearest to its way in the picture.** With nothing chosen, the
  arrows turn the camera.
- **The places are a text that is not saved**, [as what is typed in a script](#writing-it): a dot on the tab, `Save` and
  `Give up` at the foot of the panel, the question when the tab is closed, and the text there again after a crash. As
  long as they are not saved, Ctrl S is for them, and what can be [kept](#keeping-it-as-a-variant) comes after. `Script`
  has the text in a tab of its own, where it is only read.
- **`Save` writes both files or none**, and so does its `Undo`: when one of them was changed since, both stay as they are.
  When it is not sure where the script is to ask for its places, it says the line to write. A script that has a text not
  saved, and needs that line, is to be saved first, or with them, as the question of the tab does.
- **A script may stop asking for a file**: what is not saved of that one stays in its tab, beside the script, where it can
  only be given up. It is saved once the script asks for it again.
- A file that is not a text any more is neither written over nor taken: `Save` and `Give up` say why, and what was placed
  stays.
- **When another tool wrote the places meanwhile, both are kept**: each piece is taken from the side that changed it, and
  nothing is asked. `yard.placed.toml changed on the disk: crate_9 is as on the disk, yours are kept` is said over the
  picture. That is no step of the history: Ctrl Z takes back the last gesture of the hand, and what the other tool wrote
  stays. While a piece is held, all of it waits for the release.
- **Only a piece that both changed is asked about**: `yard.placed.toml changed on the disk: crate_3 was changed here and
  there`, with `Take it`, which Ctrl Z takes back, and `Keep mine`. Whatever the answer, the rest of both stays. It is
  asked over the text too, when that is what is beside the model, and again after a Ctrl Z that leads to such a piece. A
  file that is not there any more, or that cannot be read as places, is asked about as a whole.
- **A piece that a gesture brings back where its script puts it, and as turned, is not in the text any more**, unless its table
  says [something else](assemblies.md#places-given-by-hand), which stays. A gesture that would leave a table that is not taken
  is not written, and the picture says why.
- **One gesture is one step of [the history](#taking-it-back)**, beside a tint or a setting: a drag, a key however long it
  is held, a number that is stepped through, `Give up`. One that ends where it began is no step. When another tool
  writes the places while all of them are saved, the steps of before are forgotten.
- A piece that is held as the tab or the window closes is let go where it is.
- **The mode is of its tab**: shown again, a tab that was left in it has it again once its model is there, unless that
  model places nothing any more. A page in its place, or another model beside it, only makes it wait.
- A piece that was taken away is grey in the list until the script runs again. `Placed by hand`, in the panel of the whole
  model, then has it, with `Put it back`.
- A [movement](#the-movements) was noted with the pieces where the last run had them: they go back there while it is played.

What does not move says why, where the hand is:

| Said | When |
|---|---|
| `slab is drawn by yard.kasset, not placed: its lines say where` | `ka.part` made it. The camera turns all the same. With several chosen, `2 others stay too` comes after |
| `door is in shed.kasset: open it to move it there` | A part inside a piece, for a key. A drag on it takes the whole piece |
| `yard.kasset does not run: its pieces can be moved once it does` | The last model is shown, over an error |
| `middle and high stood on it, and now hang over nothing` | A piece is taken away, given back to its script, or moved alone, and nothing holds up any more what stood on it |
| `there is too much to look at to know what stands on it: nothing else is moved` | A model of very many triangles. Of several: `what stands on them: only what is chosen is moved` |
| `crate_2 is not placed by yard.kasset any more: none of the 3 was moved` | The script ran while they were dragged, and the one that leads is gone. When it is another one, the rest moves |
| `crate.kasset places nothing yet: what is put down makes it an assembly` | The first piece that is put down in it |
| `crate is being made. Escape gives it up.` | A model was chosen, and is not under the pointer yet |
| `yard.kasset has a text that is not saved, and needs one line more: save it first` | The first piece that is put down or repeated, while something is typed in the script |
| `it is not sure where yard.kasset is to ask for its places: write placed = "./yard.placed.toml" in its ka.model first` | A piece is put down, or was and the script is typed in since: only a script with that line has it |
| `crate.kasset says it is an asset, which places nothing` | Its script says `kind = "asset"`: nothing is put down |
| `yard.kasset is in town.kasset already: it would hold itself` | A model that places the one that is shown is chosen |

#### What a placed piece meets

Once the hand lets go, the window says [what `ka validate` would](assemblies.md#what-a-piece-put-by-hand-meets), in the same
words: that a piece goes through another one, touches nothing, is in the way of a door, or is too far from [what holds
it](fixings.md#how-far-a-part-may-be), and that one that was taken away has left a fixing without a part. **Nothing is refused**: the piece
stays where it was put.

| | Mouse | Keys |
|---|---|---|
| Play the movement up to the moment that is said | `See it` | Tab to it, Enter |
| Back at rest | `Back at rest`, in its place | Escape, before it leaves the mode |
| It is right, and is not said again | `It is right so`, or `crate_4 is right so` when several pieces are chosen | Tab to it, Enter |

- **One line over the picture, the worst first**: what goes through, what is in the way, what touches nothing, what
  its fixing does not hold any more, what a piece that was taken away was held to, what does
  not go along a movement any more, then what could not be looked at. When something is said of the pieces that are chosen, the line is about the worst of theirs,
  whatever the others have. `2 more to know.` says that there are others.
- **Of several that are chosen, those that hang over nothing are counted**: `2 of the 4 that are chosen hang over nothing.`
  `It is right so` is for the one piece that the line names.
- **It is said of the model that is seen**, with its settings, its variant and what is tried on it. `ka validate` looks at the
  script as it is written, and may say something else: a gate that is tried open has another way to go.
- **The piece has a colour**: red when it goes through another one, amber for the rest, and none for a fixing. It is a way of looking, and not a
  change: nothing is to be kept, and the model as it was opened is seen without it.
- **It is said soon after a gesture**, a drag, a key, a number or a step of the history, and never while a piece is held: a
  hand that takes one again stops what was looked at. What was said of a piece goes as soon as it moves, and all of it once
  another model is read, until that one is looked at. The script does not run for it. When the mode is entered, what is
  there already is looked at.
- **A hand on a setting is waited for**: the pieces are looked at once it lets go. Nothing is said, and nothing has a colour,
  while a movement is played: the pieces are then where the last run had them.
- When a gesture needs a run, as one more piece does, what was found before stays until the script has run, or if it fails.
- **The movements are those that the last run noted, and those of the models that are placed**, whose scripts run alone, once
  for each run of the assembly. Until they are known, the line says what it knows. When that is nothing for a second, it is
  `The movements around it are still being looked at.`, until they are.
- A movement of the assembly that is refused is said too, with why: `the movement open is not looked at: …`.
- **The way of a door is drawn in amber** while the line speaks of it: the ground that the box around the part that moves
  covers from its start to its end, with one outline.
- **`See it` stays on the moment**, with the pieces where the hand has them, also while a run is awaited or once it failed.
  A gesture gives the gate back its place, and so does a line that is about something else.
- **`It is right so` writes it in [`meant`](assemblies.md#what-a-piece-put-by-hand-meets)**, in the table of the piece, for that
  thing and not for the others. It is one step of the history. A word that changes nothing any more, as the piece is
  elsewhere, is said by `ka validate`, and not here.

### Beside the list

A model that is whole in the picture and that the list would cut glides to the left, no more than it
has to. It is seen from the same side and at the same distance, or from a little further when it is
wider than what is left. The camera does not move: the picture slides, and the model is still what it
turns around.

- It is about the box of the model, and of what is beside it with its sizes. Once it has to move, it
  is beside the list until that one goes away: nothing shakes at the limit.
- A model that the picture cuts already is looked at from close, and stays. So does any model when
  nearly nothing is left of the picture.
- `Centre` and the views put it in the middle of what is left, as in a picture of that size. So does a view that
  comes back with its tab or its folder, once the list is there, but for the `3/4` that a model opens with by itself,
  which nothing kept tells from the same view asked for: that one is as it was first seen.
- A setting that makes it narrower, as a door that is open, leaves it where it is: nothing jumps when the hand lets
  go. One that makes it wider moves it further only if the list would cut it.
- When the list goes away, the model comes back to where it was. Once it is turned, moved or brought
  closer by hand, it stays where it is instead, and `Centre` puts it back in the middle. At eye level
  it always comes back, and its distance is never changed.
- Another part that is chosen brings out a model that was moved under the list.
- The second of two fast clicks is for what was under the first one, even when the model leaves.
- What is kept until the next start is the camera without the slide.

### Seen alone

`Alone`, or O, shows what is chosen with all it holds, and nothing else of the model: an occurrence as the assembly
made it, with the settings it was given there, which [`Open`](#the-occurrences-of-an-assembly) does not. `lamp_2` placed
with `height = 0.6` is seen with it, and the tab of `lamp.kasset` with the 0.4 of its script. An occurrence has the button
beside `Open`; any other part an eye in a frame beside its name, and several that are chosen are all shown.

| | Mouse | Keys |
|---|---|---|
| See what is chosen alone | `Alone`, or the eye in a frame | O |
| The whole model again | `Whole model`, at the top of the picture | Escape, or O |

- **The camera comes near enough for it, from the same side**, and glides there. `Centre` and the views frame what is
  alone, not the whole model.
- **It is the same model**: its settings, its variant and what was changed on it stay, and it can be changed as before.
  Another part can be chosen meanwhile, and `Alone` again shows that one instead.
- **It is a way of looking, not a change.** Nothing is hidden in the trial, nothing is to be kept or undone, and an
  export and the small pictures have the whole model. What a change hides stays hidden.
- **What is not shown is not there**: it is not clicked, casts no shadow, and its points are not marked.
- **A short line at the top of the picture says it**, `lamp_2 alone`, with `Whole model` to go back. Escape goes back too, before it
  lets go of what is chosen. The camera and what was chosen are then those of before.
- **A script that runs again keeps it alone** as long as it still gives that part, by its key. When it does not any
  more, the whole model comes back, and it is said.
- Another model, or another tab, is seen whole. What is kept until the next start is the camera of before.

## Changing a part

Every part of any model, and the whole model, has the same controls, in its `Look`. All that paints is there:
layers, texture, pattern, tint, roughness and metal. The look says first what it changes: `All 4 materials`,
and under it `What is changed here goes to all 4 materials, on 12 parts.` One of them, chosen there by its colour
and its name, narrows the look and nothing else: what is chosen in the list and in the picture stays, and so does
the camera. It then says `Only gravel is changed, on 3 parts.`, and `All 6 that have it` chooses them, as M does.
On the whole model, what it changes is then that material, as with `×14`. T, N, Ctrl V, Delete and the controls
follow the look; H, A, O, Z and Ctrl C stay with what is chosen.
A part of one material says that one, by its colour and its name.

| | Mouse | Keys |
|---|---|---|
| What the look changes: all of its materials, or one | The menu over its controls | |
| Texture | Click on its line, which shows [those of the folder](#choosing-a-texture) | T |
| Pattern: how long a texture that was put there is, from 0.01 to 10 m | Drag, or click on the number and type it | As for the roughness: an arrow makes it 6 % longer |
| Tint | Click on its line, which unfolds a square, a line of hues and a field for `#rrggbb` | Enter on its line, then the arrows; Escape folds it |
| Roughness, metal, from 0 to 100 % | Drag, or click on the number and type it | ← →, ten times as far with Shift; Home, End; Enter to type it |
| Hide, or show again | The eye beside its name, or the one of its row | H |
| Show all that is hidden | The count of what is hidden, over the picture | Shift H |
| All the objects that have its material | `×14`, beside the material | M |
| Copy [its look](#using-the-look-of-a-part-again), put the one that was copied | Right click on its row | Ctrl C, Ctrl V |

Tab goes from the list to the controls and from one to the next, and Escape back to the list. The
keys of the picture still work there, but those that a control has a use for, and but in a field:
what is typed is for the field alone.

What is changed is what is chosen in [the stack](#putting-layers-over-a-part), over these lines: the
material of the part, as long as no layer is.

The change is in the picture during the gesture, and nothing else is touched. It is a trial: the
file is never written, and `ka inspect` says of it what it said. The words are those of
[`changes.md`](changes.md): a tint takes the place of the colour and keeps the pattern of its
picture, and the colour that is picked is the one that is seen on a plain material, but for the
light.

**Where the model was** is a notch on the line, on which a drag stops, and the name of a number that
is not as it was stands out. `texture` in place of a value says that a picture gives it, which no
single value is the same as: the first one that is chosen takes its place.

**Several parts** have the same controls. When they are not alike, a number says both its ends,
`35–95`, in no more room than a value takes, else `mixed`; the tint how many colours it stands for, the texture
how many there are and whether some places have none. A line under the controls says the ends whole, `35–100 %`
or `0.30–1.00 m`, and what they stand for. What is then done gives one
value to all. With `×14`, what is changed is the material and not each part: a part
that said otherwise follows too, and so does one that has this material when the model is saved
again. What is chosen in the list or in the view after that is parts again.

**A hidden part** stays in the list, fainter, with its eye struck. It has no outline and a click
goes through it, but the pointer on its row, or the keys of the list, draw an outline where it was.
To show one part of an object that is hidden shows that part alone. The whole model cannot be
hidden.

**The outline goes away while the pointer is on a control**, or once one was used: a colour is not
judged with a white line around it. It comes back with the pointer in the picture, or with another
choice.

## Choosing a zone

A model is often one mesh with one material: its seat is neither an object nor a material. A
[zone](zones.md) is chosen on the shape, and is then a part like the others.

| | Mouse | Keys |
|---|---|---|
| Open the page | The lasso beside the name of the part, or `A zone of it` in the menu of its row | Z |
| By a region, or with a brush | `Region`, `Brush` | R, B |
| Take a region | Click on it | Space, on what is in the middle of the picture: a cross shows it |
| How far it goes | `Reach` | [ and ] |
| Paint | Drag | Space, for one touch of the brush in the middle |
| Add, or take away | `Add`, `Take away`; Alt held is the other one | + and −; Alt held is the other one |
| How large the brush is | `Size` | [ and ] |
| Take back what was done last, do it again | The two arrows at the bottom of the panel | Ctrl Z; Ctrl Shift Z |
| Done | `Done` | Enter |
| Leave, and keep nothing | `Cancel`, or the arrow at the top | Escape |
| Correct a zone | The lasso, once it is chosen; `Correct the zone` in its menu | Z |
| Name it | Click twice on its row; `Rename` in its menu | F2 |
| Remove it, with what is set on it | `Remove` in its menu | Delete, in the list |

**Stripes over the picture say what is taken**, and the model is as it was under them. They are where the zone
is, with its soft edge. Turning the model goes on: with the brush, by a drag that starts beside the object.

**The region stops at the hollows.** `Reach` goes from nothing to the whole loose piece, and its first value is
where going further takes the least more. It is the one of the last region, and a region is only added: the
brush takes away.

**Nothing is changed until it is `Done`**, and then all of it is one step to undo: the regions, the strokes and
the reach. The zone is called `Zone 1`, or the next number, and is chosen in the list under what it is on.
Corrected, it keeps its name, its place and all that is set on it.

**It is drawn once the model has it.** That is found away from the window, and until then the stripes stay. A model
whose changes have zones is shown with them from its first picture; a variant that is chosen, or only
pointed at, is seen with its own as soon as they are found. While a hand changes the setting of a script, the
model comes without its zones, and has them again once the hand rests.

A zone that finds nothing any more, or one of whose steps does not, is said in the corner of the picture where
[the parts that are gone](#a-part-that-is-gone) are, in the words of `ka render`. It is kept.

A model has 64 zones at most, and a zone 1,000 steps and 20,000 places: past that, the page says so and takes no
more. What makes a zone is about the model as it is, so the page closes, and keeps nothing, when the model is
saved by another tool, when another variant or another model is chosen, and when a comparison begins. The
model of a script has no such page: who writes it makes a part instead. The zones that it has are drawn.

## Putting layers over a part

A layer is a texture, a colour or both over the material of a part. The stack is under the name of the
part: the layers from the highest to the lowest, and the material under them. What is chosen in it is
what the controls change. A layer has those of a material, with its strength and its mask before them.

| | Mouse | Keys |
|---|---|---|
| Add one | `+ Layer` | N |
| Choose one, or the material | Click on its row | ↑ ↓ in the stack; Escape goes back to the material |
| Name it | Two clicks on its row | F2; Enter keeps the name, Escape gives it up |
| Move it | Drag its row | Alt ↑, Alt ↓ in the stack |
| Hide it, or show it again | The eye of its row | H in the stack |
| Remove it | The cross of its row, once it is chosen or under the pointer | Delete in the stack |
| Strength, from 0 to 100 % | As for the roughness | As for the roughness |
| Mask | The menu | Enter on it, then ↑ ↓ |

The masks are where the layer is on the shape: `Everywhere`, `Edges`, `Hollows`, `From above` and
`Patches`. See [`masks.md`](masks.md).

A new layer is over the others, at half its strength, and changes nothing until it is given a texture
or a colour. Its name is asked for as it comes. Without one it is called `Layer 1`, or the first number
that is free. A name that is emptied stays what it was.

**What a layer does not say is what is under it**: `below` stands in place of the value, and the
arrow at the end of a line leaves the setting to what is under it again. The first texture of the
page, `No texture`, does the same.

**Each of these gestures is one step to undo**, and removing asks nothing. `Before` shows the model
without its layers.

**The edges and the hollows** are computed from the shape in the background, once for a model. Until
they are there the model is drawn without the layers that need them, and a small ring turns on their
rows once it lasts. What keeps a layer from being drawn is said once.

**Five layers at most** can be put on a part, hidden ones included. When a file or a wider place gives
it more, only the highest are drawn, which is said beside `+ Layer`.

**Several parts** show the layers that all of them have, and a change goes to all of them. The number
of those that only some of the parts have is said beside `+ Layer`: they stay where they are, and are
found by choosing their part alone.

## Choosing a texture

The textures of the opened folder take the place of the list of the parts, by folder, each with its
picture. `As opened`, over them, gives back what the model has. The first ones are
[the looks that are kept](#using-the-look-of-a-part-again), when there are some, but for a layer.

| | Mouse | Keys |
|---|---|---|
| See one on the model | Point at it | ↑ ↓, and ← → while nothing is typed |
| Put it there | Click | Enter, which goes back too |
| Look for one | The field | Type |
| One from elsewhere on the disk | The folder beside the field | Tab goes to it |
| Back to the list and the controls | The arrow | Escape |

**What is pointed at is worn at once and leaves nothing**: it goes away with the pointer, with Escape
and with what is typed, and is no step to undo. What is chosen is one step. A texture is read once it
is pointed at for 70 ms: those that are gone over cost nothing, and the picture stays as it was until
the last one is there.

The files that go together, as said in [`textures.md`](textures.md#the-files-that-go-together), are
one texture and are put in place together. The line of the texture says which: `colour, normal,
roughness`. A normal map or a roughness without a colour is not proposed.

One from elsewhere comes with the files that go with it beside it. It is over those of the folder
until another folder is opened, and is a path of this machine: see
[`changes.md`](changes.md).

The pattern is said to be `as opened` until it is given a length: a model says where its picture goes,
not how long it is. See [the length of a pattern](changes.md#the-length-of-a-pattern).

The textures are listed in the background, and only the pictures of those in sight are made: see
[`thumbnails.md`](thumbnails.md#the-pictures-of-the-textures). One that cannot be read has a sign, with
why in its tooltip. One that is put on the model and cannot be read is said once.

## Using the look of a part again

What a part looks like, its texture, its settings and its layers, goes on another part, of the same model or
not. [`looks.md`](looks.md) says what a look holds, and what of it stays with its model.

| | Mouse | Keys |
|---|---|---|
| Copy the look of a part | Right click on its row, `Copy the look` | Ctrl C |
| Put it on what is chosen | Right click, `Put the look` | Ctrl V |
| Keep the look of what is chosen under a name | `Keep this one`, at the top of [the textures](#choosing-a-texture) | Enter on it |
| Put one that is kept | Click on it, there | Enter |
| Rename it | Right click, `Rename` | F2 |
| Delete it | Right click, `Delete` | Tab to the tiles, then Delete |

**It is put like any change**: tried, in one step that Ctrl Z takes back, and [kept](#keeping-it-as-a-variant) when
that is asked. A kept look is worn while it is pointed at, as a texture is. It takes the place of all that was
changed on the part, and what is hidden stays so.

**It is a copy.** A look that is changed, renamed or deleted later changes no part that took it.

- The look that is copied is that of the row that was clicked, or of the last one that was chosen; of a group whose
  pieces differ, that of the first one.
- It goes through the clipboard of the desktop, so to another window too. Anything else that is there does
  nothing, and the two keys stay those of the text in a field and in the script.
- To copy writes nothing in the project. The pictures that are inside a model are
  [beside the trials](looks.md#the-pictures-that-are-inside-a-model) until the look, or a variant that wears it, is
  kept. The message says what the look does not hold.
- The name is asked at the top of the page. That of another look takes its place, which the button says: `Replace`.
- What is kept, renamed or deleted has its `Undo` in the message, and Ctrl Z as long as nothing was tried since.
- The looks that something else writes are on the page at once.

## Taking it back

| | Mouse | Keys |
|---|---|---|
| Undo, redo | The two arrows at the bottom of the panel | Ctrl Z; Ctrl Shift Z or Ctrl Y |
| One setting as the model says, or as its script does | The arrow at the end of its line | Delete, on its line |
| All as opened, or as [the variant](#keeping-it-as-a-variant) was kept | The third button at the bottom of the panel | |
| See the model as it was opened | `Before`, in the bar, held | B, held; Space or Enter held on `Before` |

**One gesture is one step**, from the press to the release, whatever it says on the way. Each model has
its history, which stays as long as the folder is open. A step that is taken back while the hand is
still on a control ends the gesture first. What is done again stays so until something else is
changed. All as opened is one step like another, and asks nothing.

The keys are for the history while the panel is there, or in the tab of a model, once something was
tried on it; else they are for what was [kept](#keeping-it-as-a-variant) and for
[the categories](#the-categories). A category changed, a script exported, started or given up after the
last step of the history is taken back first. A save is no step between two gestures: the keys go on with the
history, and stay with it once it is all taken back. In a field they are for its text.
What a step changes is chosen, when the panel is there and the choice does not show all of it.

**The arrow of a setting** is there once it is not as the model says, for what is chosen: with several
parts, or a material everywhere, it puts all of them back. One part of a material that was changed
everywhere goes back alone. Its place is kept without it, so nothing moves when it comes.

**`Before`** is there once the model is not as it was opened. Nothing is changed by it: what is hidden
is seen again as long as it is held, without the outline, and with no fade between the two. It lets go
when the window loses the focus or another model is shown.

## Keeping it, as a variant

What is tried is in the project once it is asked for, and not before. It is then a
[variant](variants.md): the changes under a name, in a file of the project. The model is never
touched.

| | Mouse | Keys |
|---|---|---|
| Keep it | `Keep`, at the bottom of the panel | Ctrl S |
| Keep a changed variant under another name | `As new`, beside it | Ctrl Shift S |
| Go back to what is kept | The third button at the bottom of the panel | |
| Look at a variant | Its line, in the list over the picture | ↑ ↓ |
| Wear it | Click on its line | Enter |
| Undo what was kept | `Undo`, in the message; the first arrow of the panel | Ctrl Z, as long as the folder is open |

`ka variants keep` does the same [from the command line](cli.md#what-is-tried), and `ka variants reset` what All
as opened and All as kept do.

`Keep` is there as soon as something is not kept. **The first time, it asks for a name**, in the place
of the buttons: Enter keeps, Escape gives up. The model is then as it was opened again, and it wears
the variant. On a variant that was changed, `Keep` writes over it and asks nothing; `As new` leaves
it as it was kept and asks for the name of another one. A name that is there already, whatever its
case and its accents, makes the button say `Replace`: it writes over that one.

**What is not kept has a dot**: on the tab, on the model in the list and in the grid, on the name over
the picture and in the list of the variants. The model on which something is tried is called `Not
kept` there, and `As opened` otherwise, or `As written` when a script makes it.

**In the list of the parts**, a part that is not as the model was opened, or as its variant was
kept, has the same dot: by what is seen, so one that the variant changes and that nobody touched since
has none, and one that was given back by hand loses it. An object has it when all it holds is changed,
or when something was said of the object itself. An object that holds a changed part and is folded has
it fainter, as in what a search finds. A material that is changed everywhere marks each of its parts.
All that `Keep` writes counts, so a part that was hidden and a layer do.

**At the foot of the panel**, `Not kept` says it, with how many parts are changed and how many settings
of the script; pointing at it lists them, and the round arrow beside gives all back. What waits for a part that is not in the file
is not kept either, and is counted on none. What is only pointed at, a texture or a variant, is not
said.

**The name over the picture**, at the left of the category, is there once the model has a variant. It
opens the list of the others, with their pictures as they are seen now. The one that is pointed at is
worn, and leaves nothing behind: another one, Escape or a click elsewhere gives back what was there.
The model and each of its variants have their own trial: going from one to another loses nothing.

**A texture from elsewhere** is copied in the project when it is kept, and the message says where. When
its file is not there any more, nothing is kept and it is said. A variant that somebody else wrote
with a texture from elsewhere wears it where it is; the next `Keep` over it copies it, and says it.

**Undoing** puts the file of the variant back to the byte, or removes it when it was a new one, with
the textures that only it had brought. What was tried is there again, not kept, with its history. When
something else wrote the file since, nothing is done and it is said. What was kept and the changes of
the categories are undone in the order they were done, once nothing of the trial is left to undo.

**When it cannot be written**, because the disk is read-only, full or gone, what is tried stays as it
is, it is said, and the name is not to be typed again.

### What another writes

By Git or by the command line, it is in the list at once. The variant that is worn is seen as they wrote it,
when nothing is tried on it.

**When something is tried on it**, a line over the picture says `Blue seat changed on the disk`, and waits. The
trial goes on meanwhile, and it can be answered later: it is asked again when the variant is worn, and at the next
start.

| | What it does |
|---|---|
| `Take it` | The variant is worn as they wrote it. Ctrl Z gives back what was tried, which `Keep` can then write over theirs |
| `Keep mine as new`, `As new`, or Ctrl S | Asks for the name of another variant. Theirs stays as it is, and cannot be the name |

- There is no `Keep` until then: nothing is kept over what was not seen. The file is read again just before each
  `Keep`, so this is asked too when nobody told the window.
- The dots, and what is `Not kept`, are said from what they wrote.
- The settings of a script count as the rest.
- What is tried on [single pieces](#trying-other-settings-on-one) is of no variant: alone, it asks nothing, and `Take it`
  leaves it tried.
- The same change on both sides asks nothing, nor does another name or a comment, nor a variant that says again
  what it did, as when a branch is left then taken again.
- Only the variant that is looked at asks. A branch that changes fifty of them says nothing more.

**One that is removed** leaves the list, and what was tried on it is tried on the model, with its steps: what is
seen does not change. When something else is tried on the model already, it waits in its own file, and takes its
place the next time the model is looked at with nothing tried on it. One message says it, however many went. A
variant that cannot be read, as Git leaves one that two people changed, is not removed: what is tried on it stays.

## Renaming, duplicating and deleting

| | Mouse | Keys |
|---|---|---|
| Rename | Right click, `Rename` | F2 |
| Duplicate | Right click, `Duplicate` | Ctrl D |
| Delete | Right click, `Delete` | Delete |
| Undo any of them | `Undo`, in the message | Ctrl Z, as long as the folder is open |

They are for a variant [of the library](#the-variants-in-the-library), and for a line of the list over the
picture: the one that is pointed at, or else the one that is worn. Nothing is asked: all can be undone.

**Its name is typed in its place**, in the row of the library or over the picture. Enter and a click
elsewhere keep it, Escape gives up. A name that another variant of the model has is refused under the field,
whatever its case and its accents. The file keeps its own name.

**A copy** is of what is kept, under the next name that is free: `Blue 2` for `Blue`. It is worn, and what was
tried stays on the first one. Once something is tried on the copy, taking the copy back is refused.

**A variant that is deleted** leaves its model as it was opened, and what was tried on it goes with it. Undone, its
file is there again to the byte, and it is worn with what was tried on it. The pictures that were copied for it stay in the project.

What something else has changed since is neither renamed nor deleted, and it is said. So it is with undoing,
and a deletion can then be undone later. The last thing that was done is undone first: a step of a trial made
since comes before.

## A part that is gone

A script that does not make a part any more, or a file that was exported again without it, leaves what was set on
that part without a place. A line over the picture says how many there are, for what is worn, and unfolds on each:
its name, struck, what was set on it, and the part that [may be it](changes.md#a-part-that-is-gone).

| | What it does |
|---|---|
| `Give to seat_01` | That part takes it. It has its outline in the picture while the button is pointed at |
| The target, then a click on a part, in the picture or in the list | The one that is clicked takes it. Escape gives up |
| `Undo`, in the message, or Ctrl Z | All the files are as they were, to the byte |

- **It is given in every variant of the model that lost the same part, and in what is tried on them**, in one step.
  The message says in how many. When one of their files cannot be written, none is.
- **Nothing is given before a click.** When several parts are as likely, or when two that are gone may be the same
  one, they are only named, and the target chooses.
- What the new part has of its own stays, and what both say otherwise still waits on the one that is gone.
- With the keys: the target, then the arrows in the list of the parts, then Enter.
- A part that another setting of the script [brings back](scripts.md#a-part-that-sleeps) is not said.
- What was tried comes back without its steps: Ctrl Z goes over what was given as a whole.

## A model that is gone

**Its variants stay**, at the end of those of the [library](#the-variants-in-the-library), under its name, struck. They
keep the picture they had as long as the window is open. The one that is chosen says what became of its model, over
its last picture or in its place:

- **It is looked for in the project by its [content](variants.md#content-the-number-of-the-model)**, away from the
  window, again each time a model comes or goes. When one model is the same, `Give to` proposes it. When several are,
  they are named, and none is proposed. The pictures of its variants are then those of the model that was found.
- **`Another model`** lists others: those that are the same, those that the search of the library finds, then
  those whose name is the most like it. There are 60 at most: any other one is reached by typing its name in the
  search first.

All its variants go to that model together, with what is tried on them, in one step that `Undo` and Ctrl Z take back.
Nothing goes anywhere before a click. What was tried on the model itself goes with them, unless something else is
tried on the other one: it then waits, and it is said.

A script whose text was edited is still at its path: it is no other model. `ka variants give` does
[the same](cli.md#variants).

## What is tried is not lost

A trial belongs to its model, or to one of its variants, not to a tab nor to the window. It is written
on the disk a moment after each gesture, [in a file of its own](changes.md#where-a-trial-is-kept) out
of the project, and it is there again with its model: in another tab, after another folder, at the
next start, and after a crash. Quitting asks nothing. A model waits two seconds at most for its trial,
which is put on it later if it comes later. Its history is not written: at the next start, or once
another folder was opened, there is nothing to undo, and `All as opened`, or `All as kept` on a
variant, takes everything back.

**The first change gives the model a tab**, behind what is looked at. A dot in the place of its cross
says that something is not kept, and the cross is there again under the pointer or the keyboard. The
same dot is on the model in the list and in the grid.

**A file saved by another tool** takes its trial back: each change finds its part by its names. Those
of a part that is not in the file any more are not lost. They are said over the picture, where they
can be [given to another part](#a-part-that-is-gone), and they come back with the part. A model
that is renamed or moved does not find its trial again; the file of the trial stays, and goes with its
[variants](#a-model-that-is-gone) when they are given. Without any, [a command](cli.md#a-model-with-another-name)
gives it.

**What cannot be written is said once**, with why: the disk is full, or it is not allowed there. The
file that was there is whole, and the trial goes on in the window. It is tried again by itself after two
seconds, then after twice as long each time, a minute at most, and at each change. The end of the window
tries too, and waits two seconds for the disk at most. So it is with [a text](scripts.md#a-text-that-is-not-saved),
the tabs and the favourites. What a button writes, a variant or a view, is not tried again by itself: it
says why it is not kept, and what is tried stays. What is not understood in the file of a trial is said too.

**Two windows on one folder** do not cover each other. When the other one has changed the trial of the
same model, this one says that something else has, and writes nothing of it until one of the two is chosen:
`Keep this one` or `Take the other`. Without an answer, the one on the disk stays. So it is when [a
command](cli.md#what-is-tried) has kept the trial or given it up: which of the two it was is not known.

### Closing a tab

**It asks once for all that is not kept**, whichever way the tab is closed: what is tried on the model and on each
of its variants, worn or not, each with its picture, in the shape that its settings give, and its name. The lines of
[the scripts that are not saved](#writing-it) are there too, and so is the
[picture of reference](#a-picture-of-reference) that is not kept. One trial is counted as the foot of the panel does:
`1 part, 2 settings`. The parts of a model that is not the one shown are not counted: it is then `some parts`.

| | What it does |
|---|---|
| `Keep`, or Enter | Each trial is written in its variant, and the scripts are saved |
| `Leave it` | Nothing is written: all of it stays with the model, with its dot |
| `Throw away` | The model and its variants are as they were kept, the scripts as they were saved |
| `Cancel`, or Escape | The tab stays |

- **What is tried on the model has no name yet**: it is typed under its picture. The name of a variant that is
  there takes its place, and the button says `Replace`.
- **A variant that something else wrote meanwhile is not written over.** What is tried on it is kept beside it,
  under the name that is said: `Blue 2`. What waits for a variant that is gone makes it again.
- **A picture is kept as a reference named after its file**, seen from where its model is now, and one that was
  changed is saved. Left, it waits on its model until the window is closed.
- **What is tried on [single pieces](#trying-other-settings-on-one) of an assembly is kept by no variant.** The question
  gives the line to write for each piece of the model that is shown, to copy, up to five, and names the script that they go
  in. `Keep` keeps the rest, and leaves them tried on the variant. The name of a variant that has pieces tried cannot be
  given to what is tried on the model. With nothing else, there is no `Keep` and no name:
  `Leave it` is the main button. `Throw away` gives them up with the rest.
- When something cannot be written, the tab stays, with what is not kept.

**`Undo` brings the tab back**, in the message or by `Ctrl Z` as long as nothing else is tried: at its place, seen
from where it was, with all that was not kept, whatever was answered. It does nothing once something else is tried on
the model.

Closing the window asks nothing.

### Closing several tabs

`Close the others` and `Close all` close at once when nothing waits on the models. Else **one question is for all of
them**: how many tabs, how many with something tried, and on which models. No tab goes before the answer.

| | What it does |
|---|---|
| `Keep the trials`, or Enter | The tabs go, and what is tried stays with its models, as `Leave it` does |
| `Throw the trials away` | The tabs go, and the models and their variants are as they were kept |
| `Cancel`, or Escape | All the tabs stay |

**What is not a trial stays as it is**, whatever is answered: a script that is not saved, [what a hand
placed](#placing-the-pieces-by-hand) and is not saved, and a picture of reference have lines of their own, and go only when these are ticked. Nothing is written in the project from there: a tab
closed alone asks for the names.

**`Throw away all that is tried`** closes no tab. It is offered by a click on `Not kept`, at the foot of the panel, and
asks first: it says on how many models, those without a tab included.

**One `Undo`**, in the message or by `Ctrl Z`, brings back all of it: the tabs in their order, the one that was in
front, each seen from where it was, and what was thrown away. It does nothing once something else is tried on one of
these models.

## Eye level

The model as someone sees it: from 1.6 m above its ground and 3 m away, with a field of view of 60°.
The bar unfolds these three numbers. The mouse and the keys hold them too, around the model, whose
middle is always looked at:

| | Mouse | Keys |
|---|---|---|
| Around the model | Drag to the side | ← → |
| Height of the eyes | Drag up and down | ↑ ↓ |
| Distance on the ground | Wheel | + − |

The numbers stay when the model changes: a small object looks small. Move, Centre and the view from
the top have no meaning there and do nothing. Leaving comes back to where the camera was.

`ka render --view eye-level`, given the three numbers of the bar as `--eye-height`, `--distance` and
`--fov`, makes the same picture, from three quarters.

What is typed in a field is for that field: the keys of the picture come back once the picture is
clicked. A number out of its limits is brought back to them: 0.1 to 10 m, 0.3 to 100 m, 10 to 120°.

### A view under a name

The three numbers and the side they are seen from, kept in the project as a [view](views.md). It is of no
model: it serves them all, a comparison, and `ka render --view`.

| | Mouse | Keys |
|---|---|---|
| Keep the eye level | `Keep`, at the end of its numbers, then a name | Enter keeps it, Escape leaves it |
| Look from a view | The arrow beside the eye level, then its line | Shift E, then ↑ ↓ and Enter |
| Rename it | Double click on its line, or its menu | F2 in the list |
| Delete it | Its menu | Delete in the list |
| Undo any of them | `Undo`, in the message | Ctrl Z, as long as the folder is open |

**The button takes the name of the view that is worn**, as long as its numbers, its side and its light, [the one
of the inside](#the-light-of-the-inside) or not, are those of the view. Turned around, or with another number,
it is the eye level again, and `Keep` is back: nothing is written before it is asked for. The first line of the
list is the usual eye level, from the side that is seen.
The line of a view says its side after its numbers: the name of the nearest one, up to 5° away, or the degrees.

**The name of the view it comes from is proposed**, and `Replace` says that its numbers are the ones that
change. There are never two views of one name: another one that has it, even written meanwhile by something
else, refuses it.

**The files are followed.** A view that is changed or removed outside the window leaves the camera where it
is: its numbers stay, without a name. A turn around a model that is framed, such as `3/4`, is not kept.

## Sizes

The width, the depth and the height of the model, those of `ka inspect`, on the sides that face the
camera. A line too short to be read, or a side that is seen from its end, has none.

Someone of 1.75 m stands beside the model, or a drink can of 11.5 cm when the model is under 50 cm.
It is not a part of the model: it is not in its sizes nor in its triangles. The camera steps back
for both to be seen, but not at eye level, where the numbers hold it.

The figure is made in the background like the model, and comes with it when another one is chosen.

The lines and the figure are of the window: `ka render` makes the picture of the model alone.

### Correcting the size

A number of the picture is a field: the real length of that side is typed where it is read, and the
[project corrects](kassets-toml.md#scale) the size of this model, as [`ka size`](cli.md#size) does.

| | Mouse | Keys |
|---|---|---|
| Type a length | Click on the number | Tab to it, then Enter |
| Keep it | | Enter |
| Give up | Click elsewhere | Escape |
| The next side, the one before | | Tab, Shift Tab |
| Take back what this model has of its own | The round arrow, at the end of the field | |
| Give the model back as its file | `×0.89`, over the picture, then `As its file` | |
| Undo | `Undo` of the message | Ctrl Z |

- Without a unit, a length is in the one that was read. `77 cm`, `0.8 m` and `770 mm` are understood.
- The two other numbers follow what is typed. **Only Enter writes**: a field that is left, or another one
  that is opened, changes nothing.
- The factor is from what the file says, never from the size already corrected. It has no more digits than
  it takes for the three sides to read as they were asked, to the millimetre: `0.885`.
- A length that is not above 0, or out of what `ka size` takes, is refused in the field, which says why.
- `×0.89` says that the project corrects the model, by its own line or by the one of a folder. When it is a
  folder, only this model is given back: it has the line `1`, and the others stay as they are.
- The line is of the project: the variants and what is tried do not change. It is taken back as long as
  nothing else has changed it since.
- The numbers of a [script](scripts.md) are only read: it says its size in metres.

**The model takes its size at once**, before its file is read again. When `kassets.toml` is not understood or
cannot be written, it goes back to the size it had, and it is said why.

**The model changes, then the view.** The camera waits while the model grows or shrinks beside what does not.
It only goes with a model that would leave the picture, or be lost in it. Then a view that is chosen frames
the model again, and a camera held by the hand stays, unless it had to move. At eye level, the eyes keep
their height and their distance, and look at the new middle. A line that something else writes is followed
in the same way, and a tab that was not shown comes back as it was left.

### Several at once

A folder, or several models, have their size corrected in a row of the bar. It opens from:

- `Correct…`, over the picture of a model that is under a centimetre or over a kilometre;
- `Sizes…`, in the menu of a model of the list, of those that are chosen together, or of a category, and in the one
  of `×100` over the picture, or under `More`: each with its key, Shift S.

| | Mouse | Keys |
|---|---|---|
| Open the row for what is chosen, or for the category in the column | `Sizes…` | Shift S |
| For whom | The list at the start of the row | In the field: ↑ ↓ |
| How many times, or a length | `×0.01` to `×100`; `Width`, `Depth`, `Height` for a length | `100`, `77 cm` |
| See the others | Click on them in the list | In the list: ↑ ↓ |
| Correct | `Correct 271` | Enter, from the field, the list or the picture |
| Give up | The cross | Escape |
| Undo | `Undo` of the message | Ctrl Z |

- The row says for whom, what the files say, how many times that, what it gives, and how many models change. For
  several, the lengths are those of the longest sides, from the least to the most.
- **What is tried is seen, and not written.** The model takes its size at once, beside something of a known size, and so
  does each one that is looked at next. Escape gives all back: the size, the view and what was chosen.
- **For whom** is what is chosen, then each folder that it is in, up to the opened one. Folders that hold the same models
  are one line, the highest. The row opens on what corrects the model already.
- **A folder has one line in `kassets.toml`**, for those that are added later too, and **models have a line each**: the
  row says which of the two it is. A category is a folder when one holds all its models and no other.
- **A folder takes a factor, never a length**: its models would all have the same one. Several models take a length, and
  each has its own factor.
- A model that has its own line keeps it, as those of a folder inside that has one. They are not counted, and the row
  says how many they are. Models that are chosen themselves are all corrected.
- A [script](scripts.md) says its own size: it is not counted, and it is said when some are among them.
- The sizes are those of the small pictures, which are made in the background. The row says how many are not known yet:
  such a model takes a factor, and no length.
- For one model whose size is strange, the row proposes a factor, and the highest folder where a quarter of the models
  are as strange and none has an ordinary size. Not a folder where a size is not known yet. Nothing is written for it.
- All of it is written at once, and is one step to undo. A line that something else has changed since stays.
- When `kassets.toml` is not understood, the row does not open, and it is said why. When it cannot be written, the model
  goes back to the size it had.
- Another tab, or another change of a size, closes the row and keeps nothing. The model it is
  [compared](#comparing-two-models) with only changes once it is written.

### Those that are corrected

`Corrected`, under `Favourites`, has the models whose size the project corrects, together by what corrects them: each
folder with its factor, then those that have a line of their own. It is not there when there is none. A model that a
line says to be as its file is not in it.

## Comparing two models

Another model beside the one that is worked on, in real sizes: a variant of it, the model as its script
is written, the model as it is now, or any other of the folder.

| | Mouse | Keys |
|---|---|---|
| Choose what to compare with | `Compare` in the bar, then a line of its list | X, then type or ↑ ↓, and Enter |
| Compare two models of the library | `Compare the two`, in the menu of one of them | X, once both are [chosen](#the-models) |
| Compare with another one | The name in the line over the bar | |
| One beside the other, or one over the other | `Beside`, `Curtain` | |
| Move the line of the curtain | Drag it, two clicks for the middle | On the line: ← →, Shift ← →, Home, End |
| Stop | The cross at the end of the line, or `Compare` again | X or Escape |

The other one is a guest. It is looked at, and nothing here changes it: the panel, the keys, the clicks
and what is undone are those of the first one, and only the view moves both. It stays while the list is
walked and from a tab to another, until it is sent away or another folder is opened.

One camera sees both, in one light and on one ground, and each has its real size, with the
[scale](kassets-toml.md) that the project gives it. A named view is framed for the two of them. `Sizes`
measures both when they are beside each other, the first one alone under the curtain, and shows nobody
beside them. The curtain cuts the picture and moves nothing. [`ka render`](cli.md#two-models) draws the same
pictures, with `--beside` and `--curtain`.

The list has the model as it is now first, then its variants, then the last models that were looked at, then those of
the list, sixty lines in all: two models, or two variants, chosen in the library reach the others. The files that
are [apart](#the-files) come after all the models, and each says that it is one. A model that is not as it was kept can be compared with itself as it is kept.

**`As it is now`**, the first line of the list, is the model as it is seen, with its settings, its variant and
what is tried on it, while another tool writes its script or its textures again. It is not read again, nor
made: the window holds what it showed, and sends it to the card once more. Nothing it wears follows the
disk, a variant that is kept or what is tried since; the line says how long ago it was, `As it was 5 min
ago`. The model that is worked on follows its files as before, and keeps its camera, its settings and what is
tried on it. Nothing of it is written: it goes when the comparison ends, another folder is opened or the tab
it was taken in is closed.

A script gives the guest a model of its own, with the settings of its variant, made in the background
after what is looked at. It wears what it wore when it was chosen: what is tried since is seen on the
first one only. Saved again, by this window or by another tool, it is read again; when it cannot be, it
stays as it was and the line says why. One that takes more than 120 ms to come has a wheel beside its
name.

## A picture of reference

A photograph, or a capture from another tool, beside the model or over it.

| | Mouse | Keys |
|---|---|---|
| Put one on the model | Drop its file on the view, or `Choose a picture…` in the list of `Reference` | Ctrl V, once it is copied |
| One that is kept | `Reference` in the bar, or the name in the line over the bar | Shift R, then ↑ ↓ and Enter |
| Beside the model, or over it | `Beside`, `Over` | |
| Over it: how much is seen through it | The line of `Opacity`, or its number | On it: ← →, Shift ← →, Home, End |
| Over it: move the picture, make it larger | Hold R, or press the button with the arrows: drag, wheel | Hold R: ← → ↑ ↓, Shift for more, + − |
| As it was kept, or as it came; from where it was kept | The round arrow; `Its camera` | |
| Keep it under a name or save it; give it up or put it away | `Keep`, `Save`; `Leave`, the cross | |
| Rename or delete one, or give it the camera of now | The menu of its line in the list | F2, Delete |

**It is a trial until it is kept.** Nothing of it is in the project. Its model has a tab with a dot, and
[closing that tab](#closing-a-tab) asks. It waits on its model while others are looked at, but no longer than the
window: it is not among what [is not lost](#what-is-tried-is-not-lost).

**Kept, it has the camera with it.** Chosen again, the view goes back there. Turning the model is no change of the
reference: `Its camera` comes in the line, and goes back. What is changed since, its place, its opacity or its camera
by `Take this camera`, is `Not saved` until `Save`. The view goes with a model
[whose size is corrected](references.md#on-a-model-whose-size-is-corrected), and that is no change of the reference.
All of it is [two files of the project](references.md).

Beside, the model and the picture have half of the view each, as two models that are
[compared](#comparing-two-models), and a named view is framed for its half. Over, the model is in the middle of the
whole view, also under the panel. The two are then where [`ka render --with-reference`](cli.md#a-reference-of-the-model)
puts them, and the picture has the same pixels.

A comparison takes the place of a picture, which comes back once it ends. A picture that is put on the model ends the
comparison.

## When the graphics card is lost

After a sleep, or when its driver starts again, the picture comes back by itself: the model, its variant,
what is tried on it, where it is looked at from and what it is compared with.

When the card is lost three times within a minute, without ten seconds of pictures between two losses,
the model may be what stops it. A page says so in the place of the picture, and nothing more is drawn there
before `Try again`, or the next sleep. The list, the panel, the texts and the keys go on, and what is tried
is kept.

### Without Vulkan

Where a window is refused Vulkan, it is drawn with OpenGL, which lacks what the light of a model needs: the driver
of the card is not there, or the desktop itself draws without the card. A page says it once in the place of the
picture, with the name of what draws. No small picture is made, and none says why. The list, the panel, the
checks and the exports go on.

## Keyboards

The digits of a French keyboard work without Shift, but for 6, whose key is the minus.

The keys of the view work from its panel too, but in a field. When the line or the button that has the keyboard goes, the
picture takes it.

Tab goes to each button that opens a list or a popover. Enter or Space opens it, the arrows go in it, and Escape closes
it and gives the keyboard back to the button.

In the panel, Tab goes to each title before what it holds, and to all that the mouse changes: a switch, a number, the
button that goes to a line of the script, the buttons of its foot. What has the keyboard has the ring that the kit
draws around its own, and the panel glides to it, under the title held at its top and over those held at its foot. It
does not move for the pointer.

## The times

With `KASSETS_TIMES=1` in the environment, the window writes on the error output:

- `picture: 1960 x 1508 in 4.10 ms, 0.60 of them in the interface: light 0.05, commands 0.40, sent 0.15, for
  52 draws of 20,784 pieces`: a picture of the model, once the card has drawn it, and the part of that time that
  the thread of the window gave to it, step by step: its light, what is in sight chosen and the commands of its draws
  written, then these commands checked and given to the card; and how many draws it asked, of how many pieces for a
  model [in its pieces](#what-a-model-breaks-into). Of a picture with a model beside it, the steps are those of the
  one on the right. The pieces of the parts that are placed with one mesh are drawn together, as the parts are: only
  the camera moving works out nothing again, and the draws are those of the meshes, not of the pieces. The meshes
  of a model share the memory of the card, and those of one material are drawn one after the other: nothing is
  given to the card again between their draws, within a room of its memory, 16 MiB of corners at most. A card that can
  be asked for several draws at once is asked for those in one for each room, as pictures without a window are; the
  device of the window does not ask for it. There, the meshes that are each shown once, as the pieces of parts that
  each break their own way, are drawn in one draw for each room and material, as long as nothing of them is hidden
  between: what is out of sight is looked for by groups of 32 pieces, each piece of a group that is partly in sight,
  and 64 triangles at most out of sight between two in sight are drawn with them. What is in sight is chosen and put in order again only when something else
  than the camera changes. What is seen through is drawn a piece after the other, the farthest first;
- `interface: stopped for 6.3 ms at most while chair came, in 840 ms`: from the choice of a model to its
  first picture, the longest time during which the window could not have answered. What is only spent
  to measure is left out.
- `pose: door.kasset: script 1.9, shapes 0.6, meshes 0.8, pictures 0.0, facts 0.3, measures 0.1, gaps 0.4,
  sent 1.2, in all 14.0 ms`: each model of a setting that is shown, by a hand or played, from the value to its
  first picture, and where that time went: the script and its shapes, what is prepared for the card, what is
  judged of the model, and the sending. One that was made before says 0 for what it did not make again. Only
  the name of the script is said, never its folder: the line can be sent as it is with an issue. What is
  checked of a model, its measures and its gaps are not on the way to its picture and come once nothing
  moves: they are not in the line. `facts` is only what is counted of it for the panel, and `measures` and
  `gaps` say 0.
- `moment: door.kasset: places 0.01, light 1.20, picture 0.40, in all 1.61 ms`: each image of a
  [movement](movements.md#a-moment-without-the-script) that is played without its script, on the processor: the
  places of what moves written for the card, its light, and the rest of the picture: one for each image of a
  movement that is played or gone along, and of a hand on its setting.

### Large models

The tests make them, so none is a file of the repository: five million triangles in one surface, ten
thousand parts, a folder of five thousand models, and a script that shows two million triangles.

What does not depend on the machine is held to the byte, or to the unit:

- five million triangles ask for 200,112,032 bytes while they are read, and are refused with one less.
  Their shapes take 200,196,056 on the card, and with the light all of it stays under the 512 MB that the
  models seen may take. They go there in steps of 8 MB at most;
- beyond the limit in memory the models seen the longest ago are given back, and only they are read again;
- of five thousand models, only the rows in sight are built. A file is read once for the picture of the
  window, and its small picture is made once, whatever goes by.

A time is held loosely, five times what CI is expected to take: to list the five thousand models, to read the five
million triangles, and between two images of the window while each of the large models is read. The
bounds are together in `crates/kassets-core/tests/large/mod.rs`, and the tests write in the log what they
found.

The times of a real card are for `tools/measure.sh`, with the same models. It opens four windows on the
screen, after it asked, and writes a table to put beside the last one. Both programs it takes are built by
CI, in one archive:

```
gh workflow run try --ref <branch> -f action=build -f package=kassets
tools/measure.sh ./kassets ./large-models
```

**An assembly while the camera turns around it**: a few pieces placed ten, a hundred, a thousand and ten
thousand times, then as many that are all different, made by a script. For each, the time of its first
picture, then of those while the camera moves and while the light moves: on the processor step by step,
until the card is done, and of its commands on the card by its own clock; the draws and the triangles of a
picture, from where all of it is seen and from close by, with what choosing its pieces takes, and their boxes
against the view alone; and a click; then two of its pieces that turn along
a movement, held as the window plays it, without the script, with the same line as `moment` above. No time
makes the test fail. CI times up to a thousand pieces with its software driver
(`the_pictures_of_a_large_assembly_are_timed`), and ten thousand when
`the_pictures_of_the_largest_assembly_are_timed` is asked for by its name. A card is timed by
the third program of the same archive, without a window. The light of ten thousand pieces is drawn again
several times: it lasts some seconds on a card, minutes without one.

```
./camera-times
```

## The memory

What the window holds in the memory of the machine, beside what is on the card:

| What | Until when |
|---|---|
| The decoded pixels of a model: four bytes each, and a third more for the smaller levels | The card has them, or another model is given before they were sent |
| The files of its textures as they were read, its shapes, once to be drawn and once to be given [zones](#choosing-a-zone), and what the panel says of its parts | The model leaves the last ones seen: 1 GiB for all of them, and any one that is shown, compared or in a question |
| The pixels of a texture that is tried, or of the layers | They are sent. Two are read at once at most |
| The [shapes that a script made](scripts.md#speed), for its next run | The window is closed: 256 MiB at most, counted by what a run may take to make them, which is over what they hold. Those that no run asked for since the longest leave first |
| The meshes of the parts that were laid from these shapes, for its next run too | The same, beside them: 64 MiB at most, counted by what they hold |
| What was checked of these meshes, for the next model to be judged sooner | The same, 40,000 of them at most: past that, all are forgotten |
| What was found of the parts where they stand, and of those that are near each other: how their pictures lie, the planes they share, the boxes around them and the gaps between them | Another model is judged, which leaves what its parts have not, or no model of a script is among the last ones seen. It counts once in their 1 GiB. 64 MiB at most, by estimate, a quarter for each of the four: past that, one is looked at each time. A model that is judged while another one still is leaves nothing there |
| The [pictures of the list](thumbnails.md#where-they-are-kept) and of the textures | 96 MiB of each, those in sight and those seen last |
| The [pieces](#what-a-model-breaks-into) of the model that is shown, and that model read once more for them | They are let go of: another model or another tab is shown, or the tab is closed. Nothing of them is kept for the next time |

**Two poses of a script share what did not change.** A shape whose mesh is the same to the last bit, as
its number says (a SHA-256 of all of it), is neither laid out nor sent again: the poses that have it hold
one copy of it, in memory and on the card, which the bounds above count once. It leaves with the last pose
that has it.

**A model is sent again** to a new device when the one before is lost, and when it had left the card for
others. Its textures are then decoded again, eight at once at most, from what is held of their files and
not from the disk: they are the ones that were seen, whatever became of the files. So are they for the
small picture of a model with its changes, in a list or in a question. Going back to one of the models
that the card still has decodes nothing, and neither does a trial, a tint, the filter of the pixels or
a comparison: the card alone reads the textures of the model. An export reads the files.

**What is freed goes back to the system**, which glibc does not do by itself: a block of 128 KB or more
at once, and what is left between the others two seconds after the last model that was freed, as soon as
the pieces of a model are, and ten seconds after the last picture of a list was made.
