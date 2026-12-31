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
  `--at` puts it there and the others keep their distances, `--turn` is its own turn and they all go around their middle.
  One that cannot be moved stops them all, and each is said. A plank on two crates goes only when both go.
- `--by 1.5,0,0 --repeat 3` puts down three more, each 1.5 m farther, from pivot to pivot.
- `ka place --help` has the rest: take one away, put one more down on another, give one back to its script.
- One more that has settings says them in its table: `settings = { width = 0.90 }`.

**Moved in the window, and not in the text? It is not saved.** Ask for `Save` before you write. **The script asks for a text
that is not there**: Git may have it. Without it, take the line `placed` out of the script, and each piece is where the
script puts it.

## What `ka validate` says of it

It judges only the pieces that a hand put: what the script itself puts in front of a door is for you to see.

| What is said | What to do |
|---|---|
| It goes through a thing, or is in the way of it | Move it. When it is right, run the command that ends the warning: `ka place` on the piece with `--meant` and the path that is said. `--not-meant` takes it back |
| It touches nothing | `over` something or the ground: lower it by that much. `beside` something: move it by the lengths that are said. Or `--meant air` |
| It does not go along a movement any more | `--as-script` gives it back to the script, or `--meant` and the name of the movement |
| The script moved it since | Look. `--as-script` follows the script, `--at` puts it again |
| It is not there: this place waits | The script has no piece of that name any more: correct `key`, or take the table away |

## Another setting, or a variant, of one

`ka render meeting_place.kasset --set meeting_place/bench_3:width=0.9` tries it, and `ka inspect` with the same `--set` says
the line to write in the script. In a loop, make that one beside the others: `(if i == 3 then wide else one)`.
`--set-variant meeting_place/bench_3=worn` tries another variant. What the assembly computed from the width it gave stays.

A variant is kept with `Keep` in the window. When you are asked for one, it is a file, `kassets/variants/bench-no-back.toml`
at the root of the project:

```toml
version = 1
name = "No back"
model = "bench.kasset"

[[change]]
on = { object = "bench/back" }
hidden = true
```
