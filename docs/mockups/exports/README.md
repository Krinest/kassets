# Mockup of the exports of the project

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strips at the top are
not part of the window: what is asked of who reads it, then the way, the states, the theme and the size.
`index.html#state=gone&theme=light&size=small` opens a state directly, `#way=b` the other way. It can be tried by
hand: `Export the 3` runs, `Stop` and `Undo` answer. The look of the [mockup of the scripts](../scripts/README.md)
holds; the project, its models and the disk are false.

## Decisions

**A list of the library, as `Checks`**

- `Exports 3` is under `Checks`, when the project has a record. The number is how many are out of date, as `ka
  export --all --check` counts them: no script runs for it, so it is there in a project that is not trusted too.
  With none out of date it has no number; with no record there is no line.
- The list takes the place of the models, and the picture stays beside: a line shows its model at once.
- **Out of date first**, then those to look at with their reason, in the words of `--check` and its code 3: changed
  by something else, a script or a variant that is gone. They are not in the number, and the button never makes them.
  Those up to date are folded to their number.

**One button**

- `Export the 3` does what `ka export --all` does: one at a time, how far, and `Stop`. One that fails says why on its
  line, and the others go on. The message has `Undo` for all that was written, as the list of a script has.
- In a project that is not trusted, the count is there and the button is not: `Run them` is the yes, as in `Checks`.

**From a line**

- A click shows its model beside, with the `Export` of its script over it: the script's own list. Two clicks open it
  in a tab. The folder on the line shows the file in the folder of the desktop.
- A record whose script is gone shows no model: what its record says, and the record in its folder.

**Told from `For the engine`**, under the title: `Exports` keeps up to date the files that were exported one by
one, each where it was written; `For the engine` writes the one folder that an engine reads.

## Put aside

- **B, a page of its own across the list and the picture**, as `For the engine`: more columns at once, but it looks
  like the page of the engine, and the model of a line is one more click away.
- A number on `Checks`: what is late is not wrong, and a check does not write.
- Making again what something else changed: `ka export` does not either.

## Not sure

- **A record whose script is gone** is only shown. Taking it away from here, with `Undo`, would be one click less.
- **Which change made one late** is not said: the record keeps the files it read and one sum of them all, not a
  sum of each.
