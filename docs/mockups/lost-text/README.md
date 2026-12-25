# Mockup of a text without its script

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strip at the top is
not part of the window: states, theme and size. `index.html#state=many&theme=light&size=small` opens a state
directly. It can be tried by hand. The look of the [mockup of the scripts](../scripts/README.md) holds; the
models and the disk are false.

## Decisions

**It is said once, when the folder is opened**

- One message, whatever the number of the texts: a script that is not there any more, and that what was typed in it
  is kept. It stays until it is answered or closed. Closed, it comes with the next opening: nothing is lost.
- It talks of the script, which is the model, and of no file that was exported.

**It is seen in one place**

- `See it` opens the text, whole, over the window: whether to save it is judged on all of it. Several are a list at
  its left, with the folder of each. One has no list.
- The text is only read there. To go on with it, it is saved, and is then a script as any other.
- Escape, the cross and a click outside leave everything as it is.

**What becomes of it**

- `Save` makes the file again at its place, with the folders that are missing. Where something is, nothing is
  written, and the message says so.
- `Do not save` gives the text up.
- **Both have their `Undo`**, in the message that says it is done. The text then waits again.
- The next one of the list is shown after each. After the last, the window is there again.

## Put aside

- A tab for each text: twenty of them would push away the tabs of the models, and none has a model to show.
- A line at the foot of the list: a folder that lost its only script has no list.
- `Save all`: they may have been deleted on purpose, one at a time or together.
- The lines alone, as in the question of a tab that is closed: without its file, each line of the text is new.
