# Mockup of the panel where a part is changed (0.3)

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strip at the
top is not part of the window: states, theme, size, and the keys.
`index.html#state=zone&theme=light&size=small` opens a state directly. It starts from the
[mockup of 0.2](../0.2/README.md), whose choices hold; its states are under `From 0.2`.

Everything can be tried by hand, on any model of the made-up folder. The textures are made by the
file. `Dust` and `Worn edges` are names somebody gave to two layers: the window has no such notion.

## Decisions

**The view first**

- **One panel, 300 px, at the right of the view, closed until a part is clicked.** Nothing opens over
  the view: the textures, the colour and the zone are inside the panel.
- **The model does not move when the panel comes.** The picture gets narrower, the model keeps its
  place, so the second click lands where the first did. It glides only if it would be cut.
- **The outline goes when the hand is on a control**: a colour is not judged with a white line around
  it. It comes back with the pointer in the view.
- Every change is seen during the gesture, and a texture is worn as soon as it is pointed at.
- `Before`, or `B`, held: the model as it was opened.

**Choosing**

- A click takes the most precise, the material of one object. The next one at the same place takes
  what contains it, up to the whole model. `Ctrl` click takes several. **This changes 0.1**: two
  clicks centre the view on the background only.
- What is chosen is outlined in white and dark, fainter where something hides it: it reads on any
  material. A model of two hundred parts folds its list and gets a search.
- `×14` on a material takes every part that has it.
- **A hidden part** stays in the list, its eye struck; pointing at its row draws its outline where it
  was. `2 hidden` over the view shows all.

**Changing**

- **One stack, one set of controls.** The layers from top to bottom, the material under them. What is
  chosen in the stack has the same controls: texture, pattern, tint, roughness, metal. A layer adds
  its strength and its mask.
- **A tint replaces the colour and keeps the pattern.** Multiplied, a blue over brown leather is mud.
- A texture comes with its sisters, and the row says which: `colour, normal, roughness`.
- Five masks, all from the shape: `Everywhere`, `Edges`, `Hollows`, `From above`, `Patches`.
- **What differs is said by what puts it back**: the arrow at the end of the row is the mark and the
  way back. A slider also keeps a notch where the model was, and stops on it.
- One gesture is one step of undo.

**A trial**

- It belongs to the model, not to a tab. Its first change gives the model a tab, marked by a dot in
  place of the cross.
- Closing the tab asks, with the picture of what would be lost. Quitting does not ask: it comes back
  at the next start, like after a crash.
- **Saved again**: the trial is put back by the path of the parts. The changes of a part that is not
  there any more are said and wait, they are not thrown away.
- **Keeping it under a name is 0.4.** Its place is the empty right half of the foot of the panel.

**Beside the library**

- The panel opens beside the narrow list when 400 px are left for the view; a grid becomes a list.
  At 1100 px, the click opens the model in its tab with the part chosen.

## A zone: what convinces, what does not

Try `Zone: region`: an armchair that is one closed mesh with one material, whose seat melts into the
arms and the back.

- **Pieces that touch**: right when a model has loose pieces, useless here, where all is one piece.
- **Faces turned the same way**: does not convince. On a round edge it stops too soon or never.
- **What convinces: a region that grows from the click and pays to cross a hollow.** Along the
  surface it costs little, over a round edge a little more, into a crease a lot. `Reach` says how far
  it goes, and the first value is where going further takes the least more. At its end it takes the
  whole loose piece, so that pieces need no mode of their own.
- **A brush finishes**, to add or to take away, with a soft edge.

Measured here against the seat as it was modelled, by the area both share over the area of either:
of eight clicks on the seat, the first value gives 0.93 to 0.98 for six. The two on its front face
take the wrong region, and `Reach` brings them to 0.71 and 0.77 only: another click or the brush does
the rest. It is one smooth and even mesh. **A coarse mesh is not tried**: its faces are too large for
a border to pass where it should.

A mask picked as a picture is not drawn: choosing a zone by hand is what the issue is about, and a
file made elsewhere is the rarest way.

## What the kit lacks

| Missing | For |
| --- | --- |
| Slider, with a notch at a given value, a mixed state and a typed value | #36 |
| Tree with virtual rows and several chosen | #29 |
| Text cut in its middle | #29 |
| Tab with a dot in place of its cross | #35 |
| Question with a picture | #35 |
| Button that acts while it is held | #34 |
| Colour picker that unfolds in place, not in a popover | #30 |

## What each issue builds

| Issue | From this mockup |
| --- | --- |
| #29 | The panel, its list and search, the click and the second click, the outline, several, the fixed place of the model |
| #30 | The controls of a material, `×n`, hidden parts, the same controls for several with `mixed` |
| #31 | The page of textures, worn when pointed at, the sisters, from elsewhere, the pattern in metres |
| #32 | The stack: add, name, carry, hide, remove; strength and the five masks |
| #33 | The page of a zone, region and brush; the zone in the list, with a name |
| #34 | One gesture one step, the arrow and the notch, `Before`, all as opened |
| #35 | The dot, the question, the next start, a file saved again |
| #36 | The slider, before #30 |
| #37 | The right half of the foot |
| #70 | Nothing here: it belongs to `Sizes`, over the view |

## What I would change in the issues

- **#36 comes first**: #30 needs it.
- **#29**: say that two clicks no longer centre the view on a part.
- **#31**: a pattern in metres needs to know how large the model lays its texture. Either it is
  measured from its coordinates, or the texture is projected. This mockup projects. It also depends
  on #70: a model with a wrong unit gives a wrong pattern.
- **#32**: name the five masks. The edges and the hollows are computed from the shape, once per model.
- **#33**: drop `faces of the same region` as faces turned the same way, and drop the mask image.
  Keep the zone as a mask in the coordinates of the model, so that region, brush and soft edge are
  one thing to store. To check first: a coarse mesh, and a model whose two sides share the same
  coordinates, where a zone on one side would show on the other.
- **#35**: add the file saved again during a trial. It is in no issue.
- **#37**: a texture taken from elsewhere has a path that means nothing to others. Keeping the variant
  should copy it into the project.
