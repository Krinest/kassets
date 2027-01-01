# One piece of an assembly, moved or changed

A place given by hand is in a text beside the script, `meeting_place.placed.toml`, a table for each piece.

## Which one

```sh
ka inspect meeting_place.kasset
ka render meeting_place.kasset --view top --output /tmp/top.png --force
```

The first one lists the paths, `meeting_place/bench_3`, and under `placed by hand` the pieces that a hand moved, with where
the script puts each. Say which one you take for "the second".

## Move it

`ka place meeting_place.kasset meeting_place/bench_3 --by 0.4,0,0` moves one, and adds to the script the line that asks for
the text. It changes the table of that piece, and leaves what a hand did to the others.

- What stands on the piece, or is sunk in it as a plant in its pot, goes with it, and is said: `--alone` leaves it, and
  says what then hangs over nothing. So of a pile, move only the lowest one.
- `--turn` counts from what the script says, not from the last turn.
- Several go as one, with what stands on any of them:
  `ka place meeting_place.kasset meeting_place/bench_2 meeting_place/bench_3 --turn 30 --try`. The last one named leads:
  `--at` puts it there and the others keep their distances, `--turn` is its own turn and they all go around the mean of their pivots.
  One that cannot be moved stops them all, and each is said. A plank on two crates goes only when both go.
- `--by 1.5,0,0 --repeat 3` puts down three more, each 1.5 m farther, from pivot to pivot.
- **A rope, and what holds, stay where the script made them**: a boat that is moved leaves its rope, and it is said. Move it
  in the script when its rope is to follow, as the rope reads its points there with `:xyz()`; `--as-script` puts it back.
  A part that the script draws, as the rope itself, is no piece: only its script moves it.
- `ka place --help` has the rest: take one away, put one more down on another, give one back to its script.

**Moved in the window, and not in the text? It is not saved.** Ask for `Save` before you write. **The script asks for a text
that is not there**: Git may have it. Without it, take the line `placed` out of the script, and each piece is where the
script puts it.

**A conflict of Git in it**: to keep both sides, take the three marks out, and give each its own line `[[placed]]`, above its
`key`. `duplicate key` says that one is missing. Of one piece moved on both sides, keep one table.

**A model was renamed**: change `model` in the table of each piece that a hand put down of it. The error says the line.

## What `ka validate` says of it

It judges only the pieces that a hand put: what the script itself puts in front of a door is for you to see.

| What is said | What to do |
|---|---|
| It goes through a thing, or is in the way of it | Move it. When it is right, run the command that ends the warning: `ka place` on the piece with `--meant` and the path that is said. `--not-meant` takes it back |
| It touches nothing | `over` something or the ground: lower it by that much. `beside` something: move it by the lengths that are said. Or `--meant air` |
| It does not go along a movement any more | `--as-script` gives it back to the script, or `--meant` and the name of the movement |
| A fixing is left out, as a hand moved a piece | Run the command that it says, or move the piece in the script. A build is made without it. That command, `--as-script`, takes the settings and the variant that were kept too: `--at` where `ka inspect` says that the script puts it, with `--turn 0`, keeps them |
| The script moved it since | Look. `--as-script` follows the script, `--at` puts it again. When it says that it may be another piece, do the same gesture again if it is right; else `--as-script`, which takes the settings that were kept too |
| It is not there: this place waits | The script has no piece of that name any more: correct `key`, or take the table away |

## Another setting, or a variant, of one

`ka render meeting_place.kasset --set meeting_place/bench_3:width=0.9` tries it, and `--set-variant meeting_place/bench_3=worn`
another variant. To keep them, `ka place meeting_place.kasset meeting_place/bench_3 --setting width=0.9`, and
`--variant worn` for the variant: the script is not touched, and what it computed from its own width stays. `--setting width=`
takes one back out of the table. What a kept setting alone brings it into, as a wall, `ka validate` does not say: look at a
picture.

A variant is kept with `Keep` in the window, or with `ka variants keep <model> <name>`, which keeps what is tried on the
model; `ka variants reset <model>` gives it up and says each thing it was. To keep settings found with `ka render --set`,
give them to it the same way: `ka variants keep bench.kasset Narrow --set width=0.62 --set back=false`, and
`--set zone.Seat='{ … }'` for a zone. It writes the file as the window does, so do not write one by hand; what `--set`
does not give, as a part that is hidden, is kept in the window.
