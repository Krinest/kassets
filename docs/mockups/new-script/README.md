# Mockup of a new script

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strip at the top is
not part of the window: states, theme and size. `index.html#state=taken&theme=light&size=small` opens a state
directly. It can be tried by hand. The look and the choices of the
[mockup of the scripts](../scripts/README.md) hold; the shapes and the disk are false.

## Decisions

**Where it is**

- `New script`, a glyph beside the button that turns the list into a grid, and `Ctrl N` while no field has the
  keyboard. From the tab of a model, `Ctrl N` goes back to the library first, as the search does.
- **An empty folder offers it first.** A model starts as a script: `Open another folder` comes second. It is the
  same for a folder that only has other files.

**The name**

- One field, under the button, and `Create`. No choice of a template, no page after another.
- **What is under the field is where the file goes**: the folder while nothing is typed, then the file, whole.
- A name goes in the folder of the category that is looked at, when all its models are in one folder, else at the
  root of the opened folder. A category may hold models of several folders: none of them would be the right one.
- **A path is from the root of the opened folder**, whatever the category: `tables/round`, or `./round` for the
  root itself. Below the category, the same words would lead to two places.
- What cannot be is said while it is typed, in the words of `ka new`. The beginning of `.luau` is not a fault: it is
  on its way.

**After**

- The script is chosen in the list, and open beside its model with the keyboard in the text. Where the three have no
  room beside each other, the model has its tab, as with `Ctrl E`.
- What would hide it goes: the words of the search, and the category when the script is not in it.
- **`Undo` takes the file away as long as it is as it was written.** Once something is typed in it, or something
  else wrote it, it stays, and the message says why.
- In a project that is not trusted, the text is there to be read beside the question that exists already.

## Put aside

- The name typed in the list itself, on a new row: the row would have to be in a category before the file has a
  folder.
- A folder that is made on the way: `ka new` does not, and a slip of the hand would leave one behind.
- The name asked in the middle of the window, over all the rest: it is one word.
