# For a game engine

## One file, or a build

- **One file**: `ka export <script>` for a GLB, `ka export <script> --to <file.fbx>` for an FBX, with all that it places.
- **A build** is for a whole project: each model once, however many times it is placed, with its movements and its pieces.
  The package for Unity reads it.

```text
ka engine set chest.kasset always     an engine always gets it, with all that it places
ka export --all --plan                what would be written, and why: it writes nothing
ka export --all --engine              writes it, in kassets/build
```

The last two run the scripts of the project: the person trusts it first, with `ka trust`. `ka export <script> --engine`
needs no trust, and makes a build of that model alone: others leave it.

**A part that is renamed says the name it had**, `ka.part("cover", { ... }, { id = "lid" })`: what the game attached to it
goes by that. A volume with `{ role = "collision" }` gets a collider in Unity.

## In Unity

A trial, in Unity 6000.7 or later, for a project that Git holds. The person installs the package once, from the git URL
`https://github.com/Krinest/kassets.git?path=adapters/unity`, then takes **Tools › Kassets › Export the build** after each
build: [how](https://github.com/Krinest/kassets/blob/main/docs/unity.md#install-and-use). Each model is a prefab for them to
complete, over one that each export writes again. A movement is a clip, that an `Animator` of theirs plays.

## What breaks

`ka.matter("pine", { pieces = 0.10, inside = raw })`, given as `{ matter = pine }` to `ka.part`, breaks that part and those
it holds, but for a model that is placed, whose script says its own. `ka api matter` has a wall.

- **It breaks as concrete does, whatever its name.** There are no splinters: say so to who asks for some.
- **One closed shape in one part.** Of a crate of planks, each plank is a part. Only the game holds them together, and says
  what gives way.
- **The person turns it on**, with this in `kassets.toml`: ask before writing it. Unity needs a second package, the same
  address with `adapters/unity-pieces`.

```toml
[modules]
destruction = true
```

Then `ka inspect chest.kasset --pieces` says how many pieces each part gives, or why it is not broken, and
`ka render <script> --broken 0.3` draws them apart.
