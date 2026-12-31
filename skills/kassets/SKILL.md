---
name: kassets
description: Make, look at and correct a 3D model (furniture, a prop, a building, a scene made of others, also one that a game breaks, takes off its hinges or hangs from a rope) as a Luau script with Kassets, whose command is `ka`. Use it when a 3D object is asked for or has to be changed in a project where `ka` is installed, when a `.kasset` file is there, or when a GLB or an FBX has to be checked or drawn.
---

# Models with Kassets

A model is a script: a `.kasset` file, written in Luau, that says its settings and makes its parts from them. A
`.luau` file is a helper, which gives no model. A GLB or an FBX is what it exports. **To change a model is to change
its script, never its export.**

Two things you cannot guess, and that the tool tells you:

- `ka api` is the whole list of the functions, in one page, for the version that is installed. Read it before the first
  script of a session. `ka api swept` is one function, with its mistakes and an example.
- `ka <command> --help` is what a command takes. With `--json`, most of them answer for a program.

Another page is for when its line is yours:

| When | |
|---|---|
| You write a script | [Writing a script](writing.md) |
| You look at a picture of it | [Looking](looking.md) |
| It is made of other objects | [Assemblies](assemblies.md) |
| One piece is to be moved or changed, or a person moved some | [One piece](placing.md) |
| It breaks, has a hinge or a bolt, or hangs from a rope, in a game | [What breaks, holds and hangs](breaking.md) |
| It goes to Unity or another engine | [For a game engine](engine.md) |
| A `.luau` file is said to make a model | A project of before 1.4: [how to move it](https://github.com/Krinest/kassets/blob/main/docs/moving-to-kasset.md) |

## The way

Most of the quality comes from the fourth step, done several times.

### 1. Read the project

```sh
ka validate .
ka limits
ka references
```

The first one says what is wrong in what is there. In a project that nobody trusted it runs no script, and says so: name
a script to have it checked. The second one is what a model of this project may be: its triangles, its size, its names.
The third one is the pictures that were kept to be compared with. `ka categories --json` lists the models. Then read one
or two scripts near what is asked: a new model should look made by the same hand.

### 2. Say what will be made

In a few lines: the real size in metres, the parts, what can be set, and what you assume. When there is a picture, say
what you see in it: proportions, what holds what, then the edges. Ask only what changes the model and cannot be found.

What a game breaks, opens on a hinge or hangs has other parts: read [its page](breaking.md) before the shapes.

### 3. Write the script

```sh
ka new stool.kasset
```

It writes a small one, to change.

### 4. Check, then look

```sh
ka validate bench.kasset
ka render bench.kasset --output /tmp/bench.png --force
```

`ka validate` runs the script with each of its settings at its lowest and at its highest, and says what is wrong and
where. An error makes the code 1. A warning leaves it at 0: correct it too. **It does not say whether it is a bench.**
Open the picture and look at it, each time: a script that is right can make a leg that floats.

For what breaks, `ka inspect bench.kasset --pieces` too: `ka validate` breaks nothing.

The pictures you draw go in a temporary folder, never in the project, where `--force` would replace one of the person.

### 5. Compare, and correct

With the picture that was given, if there is one. Name the largest difference, correct that one, and go back to the
fourth step. Stop when what is left would not be seen from where the object will be looked at.

### 6. Show, and leave the choice

Give the person the picture, what can be set, what you assumed and what you are not sure of.

**What is kept is theirs to choose.** Do not do these without being asked:

- write an export, or write over one: `ka export bench.kasset`;
- say what a game engine gets, with `ka engine`, or write it;
- keep, rename or delete a variant, a view, a look or a reference;
- change `kassets.toml`: the limits, the categories, the sizes, what breaks;
- let the scripts of a project run from now on, with `ka trust`. To run one, name it: that is enough.

When there are several good answers, make them settings of the script, or show two pictures. Do not pick in silence.

## When something is wrong

| What is said | What to do |
|---|---|
| A line of the script and a sentence | It is that line. The sentence often holds the right name or the number that fits |
| It is right as written, and wrong at a limit of a setting | Narrow the limits, or make the shape follow |
| `share a plane` | Two faces are at the same place and will flicker. Put one into the other, or 1 mm apart |
| A limit of the project | Read [what costs](writing.md#what-costs) before removing a part |
| Two parts of one name | Give each its own: what is changed later is found by the name |
| `goes through`, `touches nothing`, `is in the way of` | A piece that a hand put: move it, or [say that it is right so](placing.md#what-ka-validate-says-of-it) |
