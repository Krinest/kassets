# Mockup of the library that finds (0.2)

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strip at the
top is not part of the window: states, theme, size, and the keys.
`index.html#state=several&theme=light&size=small` opens a state directly. It starts from the
[mockup of 0.1](../0.1/README.md), whose choices hold; its states are under `From 0.1`.

The folder is made up: 987 models in three packs that name and file things each in their own way,
and 57 files that hold only an animation. The pictures are drawn by the file itself, from some forty
neutral shapes stretched and dyed. Reading times are simulated.

## Decisions

**The library**

- **One column, whose width decides.** Narrow, a list with small pictures; from 400 px, a grid. The
  line at its right is dragged, or `G` goes from one to the other, each keeping its own width. The
  tiles move to their new place, and the model that was looked at stays in sight.
- **The view never goes.** Beside a grid it gets narrower, 330 px at least, and the arrows still show
  each model in it. Its named views then fold into a menu.
- **A line over the view says what is chosen**: name, folder, category, favourite. It is where they
  are changed, for one model or for several, in the library and in a tab. No bar comes for a
  selection.
- **Names are shown as they are.** They start alike and differ at the end: a row cuts them before the
  end, a tile breaks them at a separator.
- **Variants are not stacked.** `Chair_01` to `Chair_08` follow each other and their pictures tell
  them apart. Guessing what is a variant would be a naming scheme.

**Search**

- It is typed over the list; the arrows go on moving in it and Enter opens. The counts of the
  categories follow, and those with nothing go: they say where the results are.
- Without words, `All` is grouped by category. With words, there are no groups: the best comes first,
  the letters found are underlined, and a row says its category.
- **Nothing found** offers what does find something: each word alone with its count, or everywhere
  when a category was chosen.

**Categories**

- A category is named after the folder that holds the model. Folders of the same name are one
  category, whatever the pack. A folder named after a format, or `models` or `meshes`, says nothing:
  the one above it is taken.
- **They are changed where they are read.** A model, or several, is dropped on a category, or on
  `New category`, which appears while something is carried. A category dropped on another is merged
  into it and takes its name. Two clicks or `F2` rename; a name already taken merges.
- **Nothing says that the files stay, since it is seen**: the folder over the view does not change
  when the category beside it does, only the folder that is opened has a folder icon, and the first
  change names what was written, `kassets.toml`.
- `Undo` for four seconds, `Ctrl Z` after, and `As the folders` in the menu at any time.
- What is not in sight any more is not chosen any more: nothing is changed out of sight.

**Pictures and files**

- **A file with no shape is not a model.** It is not in `All`, in a category or in their counts. They
  are together under `Animations`, last, and the search counts them there.
- Not made yet: a faint box. Being made: a ring, on two at most. Cannot be made: the mark of 0.1.
  Those in sight are made first; a ring beside the count holds how far the rest is.
- **Saved again**: the picture is made again, and the view reads it again with the same camera.
- **Gone**: it leaves the list. The one looked at, or open in a tab, stays, faded and said, until
  another is chosen.
- **Next start**: the tabs, their cameras, the words, the category, the place in the list and both
  widths come back. The list is there before any model is read.

## Beside the panel of 0.3

The panel of a part is on the right of the view, and the grid is for finding: choosing a part beside
a grid brings the list back, which leaves the room of the panel. At 1100 px, a part is changed in a
tab.

## What the kit lacks

- A grid and a list that only draw what is in sight, with groups whose heading stays at the top,
  and whose items glide when the layout changes. It is the largest piece.
- A line that is dragged between two panes, with its keys.
- Something carried from one list to another: `Reorderable` stays inside its own.
- `Select::searchable` cannot add what is typed, nor say that the choice is mixed.
- A tree row renamed in place.
- A text cut before its end, or broken at a separator.
- `Tabs` with an icon and a close button, as in 0.1.

There already: `SearchField`, `Menu::context`, `Toast` with an action, `ProgressRing`, `Dropdown`.

## What each issue builds

| Issue | What | What I would change in it |
|---|---|---|
| #22 | The index | It also keeps whether a file has a shape, known once it has been read |
| #23 | `ka search` | The name of the category counts as the folders do. `Animations` apart |
| #24 | Categories | Say the rule of the names above. Kept by folder, so that a new file follows, and by path for a model moved by hand. Give it its command: rule 8 of `design.md`. Split it: reading and keeping them, then changing them in the window |
| #25 | Pictures | Split it: the pictures and their cache, then the grid, its width and the narrow view |
| #26 | The disk | A model gone leaves the list, except the one looked at. A file replaced by a save is not gone: wait before saying so |
| #27 | The next start | Add the two widths, the category and the place in the list. Favourites are an issue of their own |
| #84 | The field | It is over the list, no longer under the name of the folder, which is over the categories. Add the words offered when nothing is found |

New: the line over the view, with the choice of several models. #24 and the favourites wait for it.
