# Mockup of the line over the picture in a narrow window

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strips are not part of the
window: its width, the model, the library or the tab of a model, the menu, the theme. The handle at the right of the
window changes its width from 640 to 1280, by the mouse or by the arrows (Shift for 100). `index.html#w=640&menu=open`
opens a state directly, with `model=arm|chair|lamp`, `in=tab` and `theme=light`. The look of the
[mockup of a new version](../update/README.md) holds; the models are invented.

In a window 640 wide, the library leaves 232 pixels to the line over the picture (168 for the column, 240 for the
list). There, what the line has at its end is cut, and what is cut cannot be reached.

## Decisions

**What is used most stays longest**: the name, the star, the export, and the button of the panel, which stays over
the corner of the panel. The name is cut in its middle, as `CutText` cuts, and says itself whole in its tooltip.

**The rest goes into a menu at the end of the line**, before the button of the panel: `More`, the icon and the word
of the menu at the end of the bar under the picture, drawn the same way. It is there only while something is in it.

**What goes, first to last**: the category, then the size that is corrected, then the variant. Its lines are in the
order they had in the line, with the words and the keys they had:

| In the line | In the menu | What it opens, under `More` |
| --- | --- | --- |
| the variant, `Brass ⌄` | `Variants…`, with `Brass` under it | the list of the variants |
| the size, `×0.5` | `Size corrected ×0.5` | its menu: `Sizes…` `Shift S`, `As its file` |
| the category, `lights ⌄` | `Category…` `C`, with `lights` under it | the list of the categories, with `Find or add a category` |

`C` opens the list of the categories as before, under `More` when the category is in it. `F` is the star.

**When it goes**: the line adds up what it has, the name keeping 120 pixels, and folds in that order until the rest
holds. The category is always 170 wide, a pill as wide as its word; `Export` is counted with its word, so that
nothing comes back out of the menu as the line narrows. Under 510 `Export` is its icon, as today; under 300 the
buttons at the end are 2 pixels apart instead of 12. What goes slides away and leaves its room to the name.

| Width of the line | a model with a variant, a script | a size corrected | a long name, a script | all three at once |
| --- | --- | --- | --- | --- |
| the category goes under | 597 | 471 | 495 | 661 |
| the size goes under | | 329 | | 519 |
| the variant goes under | 455 | | | 455 |

In the library the line is the window less 488 from 820 on, and 232 at 640. Seen in the mockup:

| Window | Line | with a variant | a size corrected | a long name |
| --- | --- | --- | --- | --- |
| 640 | 232 | variant, category in the menu | size, category | category |
| 800 | 331 | variant, category | category | category |
| 1000 | 512 | category | nothing: no menu | nothing |
| 1280 | 792 | nothing | nothing | nothing |

In the tab of a model the line is the whole window: at 640 nothing of the three models goes.

**The keyboard**: Tab goes through what is seen, left to right, then `More` and the button of the panel; what went
into the menu is no stop of it. Enter or Space opens the menu, the arrows go from line to line, Enter opens what
the line stands for, under `More`, the keys in it. Escape closes and gives the keyboard back to `More`; Tab in an open
menu closes it and goes on.

## What the kit has, and what it lacks

- **It has** the menu of the bar: a `Popover` aligned at its end, `Button::icon` with `Icon::More`, and `MenuItem`
  with its key (`note`), its second line (`detail`), its mark for the keys (`marked`). `CutText`, which cuts the
  middle and says the whole in its tooltip. `Select`, searchable, with `on_add`, opened by a key through a
  `SelectOpener`. `presence_of` and `enter` for what comes and goes.
- **It lacks** a list that opens under another element than its own: `SelectOpener` does nothing while its select is
  not drawn, and the list of the variants and the menu of the size open under their pill. The category, the
  variants and the size need to open under `More` once they are in it: an anchor given to `Select`, `PointedList` and
  `Menu`, in a pull request of the kit first.
- **To look at**: whether a thing that goes gives its width to its neighbours over the time of the panel; `enter`
  fades it in, the room it leaves may not slide.
- **In Kassets**, not in the kit: the menu of the bar (`view/more.rs`) is made for the view and its `Offered`; the
  line would use the same, made for both.

## Put aside

- **The lines in the menu of the bar under the picture**: one menu for both, but far from where they were, at the
  other end of the picture.
- **Widths fixed as those of the bar** (`bar.rs`), counted for the line at its fullest: a chair with only a size
  corrected would have its category in the menu at 1000, with room to spare.
- **The star or the export in the menu too**: they are what is used most, and at 640 the name still has some 70
  pixels.
- **A second line under the name for what has no room**: the line is 46 high, as the bar under the picture.

## Accepted

- **Folding by what the line has** rather than by fixed widths: advised, a plain model keeps all it has.
- **A menu of the line's own** rather than lines added to that of the bar under the picture: advised.
