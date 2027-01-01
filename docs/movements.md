# Movements

A script **declares** the movements of its model: one setting goes from a value to another in so many seconds, and
only moves parts. Kassets never guesses one. Its places are noted once, at a few values of the setting; what plays
it then needs the script no more: a door is dragged in a large assembly, and two parts turn, where the whole script
would run again for each pose. This page says how it is written, what is refused, how the places are noted, and
what is left out.

| Question | Answer |
|---|---|
| Who says it | [The script](#how-it-is-written), in `motions` of `ka.model`. A setting that the window [plays](window.md#playing-a-setting) is no movement |
| What goes | One setting, a length, an angle or a number, evenly from one value to the other in the time said |
| What may change | [The places of the parts](#what-is-refused), and nothing else, to the last bit |
| How it is noted | [The script is run](#how-the-places-are-noted) at even values, then where a straight line between two moments leaves the way of a part by more than 1 mm |
| What is noted | The moments in seconds, and for each part that moves its place relative to what holds it: move, turn, size |
| Who reads a moment | One function, `Noted::at`, for the window, the command line and the exports |
| Where it is written | [In the GLB or the FBX](#the-clips-of-an-export), an animation under its name, when the script says `clips = "file"`, and always in [the build for an engine](engine.md#outputsnamejson) |
| What it costs | Some twenty runs of the script for a hinge, more for a crank. Only when it is asked |

## How it is written

[`ka.motion`](scripts.md#the-functions)`(name, setting, from, to, { seconds })`, in `motions` of `ka.model`:

```lua
return ka.model({
	version = 1,
	settings = { ka.angle("open", 0, { min = 0, max = 110 }) },
	motions = {
		ka.motion("open", "open", 0, 110, { seconds = 1.5 }),
		ka.motion("close", "open", 110, 0, { seconds = 1 }),
	},
	make = function(s) --[[ the door is a part, turned by s.open ]] end,
})
```

- **The setting goes evenly** from `from` to `to`. An easing, or a leaf that starts later, is written by the script
  from the value of the setting: the second leaf of a gate turns by `math.max(s.open * 2 - 1, 0) * 90`.
- The names are those of the settings in form, each once in a model. A movement may have the name of its setting.
- Their order is that of the script.
- **What the model is at rest is what its settings say**, as without movements: a movement changes nothing of it.
- **An assembly does not copy the movements of what it places.** Its own settings may move them, given to `:make`,
  and it declares its own.

## What is refused

When the script runs, each mistake is a sentence of [the table of the functions](scripts.md#the-functions), as for the
others: `seconds` from 0.001 to 3600, two ends that differ, a setting that the model has and that is a number, both ends
within its limits, a name once.

```text
the movement "open" reaches 120, and "open" goes from 0 to 90
the movement "on" goes along "lit", a switch: a movement goes along a length, an angle or a number
```

**When it is noted, only places change.** The parts, their names, their order and who holds whom, their meshes, their
materials, their matters and what they carry are the same at each value as at rest, to the last bit. The first that is
not stops it, with the value where it is seen, to three decimals, or to a thousandth of a movement shorter than 1, and an end as it
was typed:

```text
the movement open changes the shape of frame/lock at open = 22.5
the movement open makes frame/bolt come at open = 67.5
the movement open renames frame/lock as lock_open at open = 67.5
```

**A point that only holds may come and go**: a latch is there [while the door is closed](fixings.md#the-place-from-each-side),
`if s.open == 0`, and nothing is noted of it. What an engine gets are the fixings of the model at rest. One that holds
[a rope](ropes.md#what-a-rope-is-tied-to) is to be there all along, and so is a point that holds nothing. Two latches of one
part each have a name, `ka.point('latch_low')`: the parts are paired by their paths, and once one goes the other would take
its path, `makes frame/latch jump`.

[A rope](ropes.md#what-changes-it) that a movement pulls is refused in a sentence of its own, as only its line at rest is
written: `the movement open pulls the rope frame/hose at open = 22.5: a movement that changes a rope is not noted yet. Hold
the rope to parts that it does not move`. One that it moves whole, with the part that holds it, is let through.

So a door is a part that is turned, `door:turn("y", -s.open)`, and not a shape that is: the shape of a part is made
around its pivot and stays, as in [a setting that moves](scripts.md#a-setting-that-moves). A part that is placed twice,
the two leaves of a gate, moves as the others, each its own way and at its own time. A lamp that changes its material
on the way is refused too: [it is out of a movement](#what-is-left-out).

## How the places are noted

The script is run at values of the setting, the others as they are asked: with `--set` and `--variant` too.

1. **At five even moments first**, the ends among them.
2. **Between two moments, three looks**, at 1/e, a half and 1/√2 of the way. At each, the place that a straight line
   between the two moments gives, turned by the shortest way, is compared with the place that the script gives
   there. When a corner of the box of a part, or its pivot for one that shows nothing, is more than **1 mm** away, the
   three looks become moments, and each of the four ways between them is looked at the same way.
3. **A part turns by less than half a turn between two moments**: by the shortest way, it would turn the other way.

The box, and not the angle alone: what is seen to leave its way is the far end of a long leaf, and an arm two metres
long that is a hundredth of a degree off is 0.35 mm off at its end. 1 mm is as far as a round shape of the light
detail is from its true curve: a place is never further from its way than such a curve is from itself.
A part that turns around its own pivot at an even speed is exact between any two moments; a hinge needs no more than
the first five. A crank, whose pivot goes round, needs one about every 9 degrees for 30 cm.

**A wheel of three turns makes three turns.** From the place alone, 0 and 360 degrees are one: at even moments a turn
a moment, nothing would be seen. A part that makes whole turns between two moments is back where it was at both, and
seen at a look unless its turns times each of 1/e, 1/2 and 1/√2 are whole numbers too, to a hundredth of a turn: the
least number of turns that does so is 6,108, in one quarter of the movement. One that turns fast enough to hide does not
fit in 1,000 moments anyway. These numbers are not even shares of one another, which is why they were taken: 0.3, 0.5
and 0.7 are all whole for 10 turns.

**A bound**, with a sentence. 1,000 moments at most: one that turns too fast for it is refused, never noted with turns
that are lost. A part whose way jumps, as an `if` on the setting does, is said too. 60 seconds of runs at most.

```text
the movement fast moves cart/wheel too fast to be noted: more than 1,000 moments at turns = 3.9
the movement open makes frame/lid jump at open = 45
```

**A pivot far from its axis costs moments.** A part that turns around a point away from its own origin has a place that
goes along a circle, and a clip only knows straight lines: a turn at 3 m from it takes some 270 moments. What mends it
is a part around it, whose origin is on the axis, that turns in its place: 5 moments are enough.

```lua
drum:move(0, -3, 0):turn("x", s.turn):move(0, 3, 0)                         -- 270 moments
ka.part("axle", { drum:move(0, -3, 0) }):turn("x", s.turn):move(0, 3, 0)    -- 5 moments
```

It is said of a movement of 200 moments or more, a fifth of the most there may be, when four times fewer would do with
such a part. What was noted tells it, and the script is not run for it: the axis is the place of the part that stays
where it is while it turns, and the moments are counted again with that place instead of its origin. One part is
named, the one that costs the most. A wheel that takes many moments for its turns alone is right, and so is a part
that would take as many around its axis.

**What is noted**, in the form that a clip of a GLB takes: the moments in seconds, from 0 to the length of the
movement, with the value of the setting at each; and for each part that moves, its place relative to the part that
holds it: a translation, a turn as a quaternion, and a size, written once when it does not change. Each turn is on the
side of the one before, so that no reader goes the long way. `Noted::at` gives the place of each part that moves at any
time, between the two moments around it: a straight line, and a turn by the shortest way. The other parts are where
the model has them. It reads two parts out of hundreds sixty times a second without a thought.

**It costs runs of the script**: three for each way between two moments, five at first. It is never done where nobody
asks; a model that is read says only which movements it declares, checked as above. It can be stopped as any run,
its runs on the way with it, and what it gives is kept by whoever asked for it, and by the commands for [the next
one](#what-the-next-command-takes).

- **The runs go on the cores that are spare**, sixteen at most, one at a time in [the window](#a-moment-without-the-script).
  No more go at once than 4 GiB over the heaviest run so far, the model at rest included, and four before a run said
  what it holds: a run is weighed by the bytes of the meshes of its model, not by the values that Luau held for it.
  The models that a build makes at once share the 4 GiB. What a way asks for is run together, then looked at in the
  order above: what is noted, the moments, the refusal or the error and the value where it is, are the same to the
  bit on one core or many, and whatever run ends first. A run after one that gives no moment is not begun, and one
  past the one that ends the noting is thrown away unseen: a wave less one at worst. A script stuck in a line that
  Luau cannot stop ([closed-scripts.md](closed-scripts.md#a-stop-that-is-not-seen)) is not said the same on every
  number of cores: the runs of a wave that are left behind together keep the next ones from starting.
- **A value is run once for a model**, as it is asked: another movement of the same setting reads what the first
  one ran, its error too, but for a run that was not started or took too long, which is run again. The moments are
  looked for along the way up the setting, whichever way a movement goes, so `close`, from 110 to 0, usually runs
  nothing that `open` did not. A point that goes, as a latch, goes at other values the other way, and the ways may
  then be cut otherwise. What is kept of a run is what the noting reads of it,
  the places of the parts that move, and not its model.
- **The 60 seconds are those of the runs added up**, those that another movement ran included: what the movement
  costs, and not the time on the wall, so that a machine with more cores does not take what another refuses. A run
  that shares its core, or its caches, is slower, so many cores at once may add up to more than one: near the limit,
  a machine with more threads may refuse a movement that another notes.

### What the next command takes

**What a command noted whole is kept in the cache folder of the user**, `kassets/motions/` beside
[the thumbnails](thumbnails.md#where-they-are-kept), with what it was made from. `ka validate`, `ka inspect --motions`,
`ka export`, `ka render --motion` and the build then take it without running the script, once the disk says that all
of it is as it was. The model at rest is run all the same: it takes a moment.

- **It is found by what it was asked**: the script by its real path in its project, its movement as the script
  declares it, the settings as they are given, the detail, the variant, what is tried on its pieces, whether each
  value is on the grid of [a build](engine.md), and the build of Kassets, by its version and by the file of its
  program. A build runs each value on that grid, so it notes a movement once more after `ka validate`, then takes it.
- **It is taken only when it is proven, never guessed**: each file that its runs read, scripts, textures, variants
  and the texts of the places given by hand, has the content it had, by its SHA-256; each one that they looked for and
  did not find is still not there, with the same names beside it, which an error of the script says; what the
  command read so far is among what they read, so a link that leads to another file is another movement; and the
  model at rest has the parts that it moves, under the same paths. A movement is kept once for what it is asked: the
  entry of another content of its files is replaced. An entry lists what the model at rest and the runs of its movement
  read, nothing that other runs of the command did: an export that takes it records what one that notes it would.
- **Nothing that an entry says leads it out of the project**: an entry that lists a path out of it is not read further,
  and what is not a plain file, a pipe or a device, is never opened.
- **What cannot be proven is not kept**: a script that places a file with `ka.file`, whose pictures are looked for by
  their names in folders that no run lists, one that looks for a variant or a text of places that is not there, whose
  error says what the others hold, and one that looks for more than a thousand files that are not there. Nor is a
  script that looks for a file and finds a folder, or a link that leads out of the project, which may become a file
  that is read; nor one that places a variant through a link, which is refused, but would be read once a file takes its
  place. Nor is a movement that is refused, which a limit of time may say on one machine and not another, nor one of
  texts that are typed and not saved.
- **Nor is one whose files changed while it was noted.** Each file is stamped as it is read, by its place on the disk,
  its size and the dates of its content and of its last change to the nanosecond, then stamped again before and after
  its content is numbered: one stamp that differs keeps nothing, with no clock to believe. Its last change must also
  come before the script first ran. What is left: a disk whose dates are coarse, as FAT, or that another machine dates,
  as a network share, where a file written again to as many bytes within the same tick, in the same place, keeps its
  stamp.
- **Only what is worth it is kept**: nothing that is noted in less than 50 ms, nor a movement whose files would take
  longer to number, at a gigabyte a second, than to note it again.
- **A project that is not trusted gets nothing**: a script that is named runs as it would without a cache, and
  nothing is read or written for it.
- **The cache may be deleted at any time.** An entry that is cut, changed, of another version or too large is as if it
  was not there, and is written again. An entry is written beside, then put in its place, so two commands at once
  keep one or the other whole. A folder that cannot be written, or a disk that is full, keeps nothing, silently.
- **64 MiB and 20,000 entries at most**, the last used kept first, as [the thumbnails](thumbnails.md#where-they-are-kept)
  are: past either, the ones used the longest ago go, down to nine tenths. An entry is 16 MiB at most: a hinge takes about
  a kilobyte, a crank of 200 moments some tens, and one that moves more than some four hundred thousand places is noted
  each time. An entry of another user is not taken.
- **What it costs**: one file to read for each movement, the content of each file that its runs read, once in a
  command, and a list of the folder of each one that they did not find. On a network disk, a command that notes
  nothing writes almost nothing: an entry that is taken is dated once a day.
- **What is not proven**: a link in the project turned to another file, and read only by the runs of the movement,
  away from the rest, which the command that takes the entry does not run. The text of an error that a script catches
  may say what is not in its files: the variants of another model when it asks for one that is not its own, or where
  the project begins.
- [The window](#a-moment-without-the-script) notes as it did: it neither takes nor keeps.

## On the command line

[`ka inspect`](cli.md#inspect) lists the movements, with their setting, both ends and how long, in the text and in
`--json`. With `--motions`, it notes them: the parts that each moves and how many moments, or why it is refused.

```text
movements (2)
  open   open from 0 to 110  1.5 s  1 part in 5 moments
  close  open from 110 to 0  1 s    1 part in 5 moments
```

A movement that is long for [the pivot of a part](#how-the-places-are-noted) is a warning, `far_pivot`, that names the
part and what mends it.

[`ka validate`](cli.md#validate) notes each one of the script as written. One that is refused is an error of the model,
`motion_refused`. One that is long for the pivot of a part is the same warning, and one that moves no part is another,
`moves_nothing`, in the words of [the export](#the-clips-of-an-export), which writes no clip for it.

A piece that a hand put at [a place of its own](assemblies.md#places-given-by-hand) does not go along a movement that moved
it, as the hand comes over the script at each value: it may only turn there. Both say it, `out_of_motion`, and
`moves_nothing` names it when it was the only one.

In a project that [asks for a build for an engine](engine.md#what-an-engine-gets), both say with a warning,
`motion_left_out`, that a movement moves something in a model that is placed: the build leaves that out. A piece that is
moved whole, as a door on its hinge, is moved by what places it, and stays.

It also says [the piece put by hand that is in the way](assemblies.md#what-a-piece-put-by-hand-meets) of what a movement
moves, `in_the_way`, with the moment: of the movements of the script, and of those of the models that it places, each noted
alone. A script without places given by hand is not looked at for it, and what it places is not run.

[`ka render`](cli.md#a-moment-of-a-movement) draws a moment: `ka render door.kasset --motion open --at 0.7`, in seconds
from its start. The model is put at the places that are noted, by `Noted::at`, and drawn as one at rest is, with the
same light: the picture is that of the script run at that value, within what the noting allows. A name that the script
does not declare proposes the nearest, a time out of the movement says how long it is, and `--json` says the moment.

## The clips of an export

**An export writes the movements when the script asks for them**, with `clips = "file"` in `ka.model`, beside
`motions`. Many models have movements only to be followed in the window, and an engine moves them by its own code:
without the word, the file is the same, to the byte, as without movements, nothing is noted, and the text of
[`ka export`](cli.md#export) says it in one line, with the word to write. `clips` without a movement, or another word,
is a mistake of the table of the functions, as any other.

```text
$ ka export door.kasset
door.glb: written, kassets/exports/door-3f2a.toml says it
its movements are not written: clips = "file" in ka.model writes them in the file
```

- **In a GLB**: one animation for each movement, under its name, in the order of the script. The keys are the noted
  moments, `LINEAR`: a straight line between two of them, and a turn by the shortest way, as `Noted::at` reads them.
  A channel is written only for what changes, by more than a millionth, a translation, a rotation, or a scale; the
  channels of one movement share their list of times. The same script gives the same bytes.
- **In an FBX**: one animation stack for each movement, under its name, in the order of the script, with one layer.
  Its start is 0 and its end the length of the movement, exact in the ticks of an FBX, as each key is. A part has a
  curve node for its move, its turn or its size when one of them is anywhere other than where the file has it at rest,
  and three curves in it, along X, Y and Z, of straight lines between their keys. All the curves of a movement share
  their keys. The other objects of the file, and their numbers, are those of a file without clips.
  Read in Blender 5.3 and in Unity 6000.7, where each stack is a clip under its name, at 30 images a second.
  Unity keeps fewer keys of a turn on three axes by its own settings (`Anim. Compression`): up to half a degree away.
- **A turn in an FBX is three angles**, around X, then Y, then Z, in degrees, and a straight line between two keys of
  angles is not the shortest way of a turn. The keys are the noted moments, and more between two of them where a
  corner of the box of a part, or its pivot for one that shows nothing, would be more than **0.1 mm** away from where
  `Noted::at` puts it, in the space of the model, held parts too: a tenth of what the noting allows, looked at in eight
  even steps between two keys. A millionth of the distance from the origin of the model is let through beside: the
  turns are noted in 32 bits, whose last ones are a tenth of a millimetre at a kilometre. A part that turns around X, Y or Z alone, as most hinges and wheels do, needs no more
  than the moments; a turn on three axes some more. The angles of a key go on from those of the key before, by whole turns too: a wheel that turns three times goes to
  1080 degrees, and nothing flips by half a turn near a quarter turn around Y, where only the angle around Z is kept
  from the key before. More than 100,000 keys refuse the movement, with a sentence: it is never written with turns that
  are not its own.
- **Kassets does not play the clips of a file**: they are read in the script. It says that the animations of a file are
  not read, but for those that it wrote itself.
- **The model in the file is at rest**, as without clips. In a GLB, the nodes that move say their places as a move, a
  turn and a size, which glTF asks of them, and give the same model; in an FBX, nothing of the model changes, to the
  byte. A clip starts where its movement starts.
- **What is exported is what is played**: the clip of a GLB read again and `Noted::at` give the same place at any
  time, to 1e-5 in each number of its matrix, a hundredth of a millimetre for a part a few metres away: what an `f32`
  and a turn by the shortest way allow. In an FBX, to the 0.1 mm above.
- **A clip moves the node that is written**: a part that a variant hides is not there, and neither is its track; the
  meshes of [one picture](one-picture.md) and two parts of one name move as the others.
- The settings of the export count: `--set`, `--variant`, `--detail`, `--all`, and the model as it is asked is the rest
  that each clip moves from. `clips` is in the text of the script: the record of the export says it already.
- **A movement that is refused refuses the export**, with its sentence, `motion_refused`, and the code 1: nothing is
  written, and a file of before stays whole.
- **An assembly does not write the movements of what it places**, and says how many are left out, once for each
  model.

## A moment without the script

What the window plays is made of two things.

**The loader notes the movements of the model that is shown**, when it is asked to: once the model rests, at once
in a tab and after a second in the list, or when one of them is asked to be played, or its setting is held. It runs
on a thread of its own, one movement after the other, with the settings as they are, and lets the models that are
looked at run first. The model at rest is run once for all of them. It leaves at once when anything else is asked of
it: a model, a hand on another setting, a stop; the movement it was on waits to be asked again. Each movement of a
model is then **waiting**, **on its way**, **noted**, or **refused**, with its sentence, which it keeps.

- **The one that is waited for goes first**: that of the setting that a hand holds, or that is played over its range;
  then the one that is played; then those of the settings that have the keyboard and the pointer; then the others, in
  the order of the script. The one that is on its way ends before. What is noted is the same, whatever the order.
- **Under a hand, only the movement of its setting is noted**, and it goes on while the hand moves: the other values of
  that setting change nothing of it. The others wait for the hand to be off, as another value forgets them.
- **The model as it was asked is where a movement starts from.** A setting of the movement that is not at its
  default is the rest all the same: the noted places are of the parts that move, relative to what holds them, and
  the others are those of the model.
- **What was noted is kept with the model** as long as its script, what it reads and its other settings are the
  same. The value of the setting of the movement does not count while it is between the ends of the movement: a door
  left half open is not noted again. Past an end it does, for a part that moves only there would be shown where
  another value has it. Another value of another setting is another model, noted again.

**A scene takes the places of a moment** (`Scene::pose`): the parts that the movement moves, from `Noted::at`, and
all that they hold, are put where they are in the model, and only their places are written for the card, 96 bytes
for each of their pieces. Nothing is laid out, sent or freed, and nothing that an image does is in proportion to the
triangles. With them follow what reads a place: where each piece is drawn, its middle, by which glass is sorted, its
corners, by which it is picked and outlined, whether it is mirrored, the zones drawn on it, and the place of each part
for the points and the pivot over the picture (`Scene::moved`). `Scene::rest` puts back the places of the model, to
the byte.

- **The ball and the ground** of the scene are those of all that the movement reaches, from its first moment: the
  box of the model, and that of the pieces that move at each noted moment. They grow, rarely, when what is between two
  moments reaches further. So the light, its shadows on the ground and the near side of the camera do not move with
  each image; at rest they are those of the model again. The ground that the window gives goes on being its own.
- **The light** is drawn again at each moment: from one direction of four while the scene is held, as under a hand,
  from a few for a very large model; then the exact one once it is let go. When even these few are too much for one
  image, what does not move is drawn once for them, over the first images of the movement, and kept: each image then
  copies it and draws only what moves, so the main shadow is the one of the place that is seen. The softer shadow of
  what comes from around waits for the end, as before: each of its maps is read from the ball it was drawn from, so
  it stays in its place when the ball changes. What does not move is drawn again when the light turns, when a piece
  that does not move is hidden, shown or has other holes, or when other pieces move. A light that takes several images
  is drawn once more where the pieces stop.
- **What waits for the hand to rest**: the masks of the layers on the edges and in the hollows, which are looked for
  again for the moment where it stops, and are those of the model again at rest; how far the pieces are from each
  other, which the window measures on the model. The patches of a layer keep the size of the model at rest.

## What is left out

- A material that changes on the way, as a lamp that flashes while a gate opens: it is refused.
- What the parts of a script go through on the way, when no hand put them: shapes that go into each other are how most
  models are made.
