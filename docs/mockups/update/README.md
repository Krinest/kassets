# Mockup of a new version

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strips are not part of the
window: ways, states, theme. `index.html#state=kept&theme=light` opens a state directly, `#way=column` or
`#way=message` another way, `#in=tab` the tab of a model. It can be tried by hand. The look of the
[mockup of the scripts](../scripts/README.md) holds; the models, the versions and their notes are false.

## Decisions

**Where it is: at the end of the row of the tabs**

- The version is always there, small and faint: `1.7.2`. A newer one of the channel makes it `1.8.0 is out`, with a
  dot. It stays until it is answered, in every tab, and covers nothing.
- A click opens its card under it: what changed, as `ka update` says it, six lines at most, then `and 9 more` and all
  the notes of the version. Escape and a click outside close it.
- It is looked for at start, once a day at most, in the background. Without a network nothing is said.

**What the card says**

- `Install 1.8.0` does what `ka update` does, with the same code; the command is written beside it.
- While it is fetched, how far, in the card and in the row. `Stop fetching` leaves everything as it was.
- Once it is there, `Open again for 1.8.0`, the words of
  [updated under the window](../../window.md#updated-under-the-window). The card lists what is not kept and comes back
  with the window, the trials and the texts that are not saved, so that nobody waits to open it again.
- A failure says why, that the version before is as it was, and `Try again`.
- A Kassets from a package of the system says the version and what changed, and no button: it is updated there.

**The channel and the switch are at the foot of the same card**, folded: `Stable channel · looks once a day`. Each
channel has its sentence. A channel that is chosen is kept in `settings.toml`, as `ka update --channel` keeps it, and
looked at once.

## Put aside

- At the foot of the column of the categories: the column is away in the tab of a model, where a day is spent.
- A message that goes: it comes over the picture in the middle of a gesture, and is missed by whoever looked away.
- A page of settings: there are two of them.

## Beside, waiting for a yes

- **Undo in the library**: an arrow at the end of the line over the picture, in a place kept for it, while something
  can be undone. Its tip says what, and `Ctrl Z`. The message still goes after four seconds.
- **The light, the other way**: the button of the light has a small arrow, with `The other way` (`Shift L`) and
  `Back as it was`.
