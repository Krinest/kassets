---
name: kassets
description: Make, look at and correct a 3D model (furniture, a prop, a building, a scene made of others) as a Luau script with Kassets, whose command is `ka`. Use it when a 3D object is asked for or has to be changed in a project where `ka` is installed, when a `.kasset` file is there, or when a GLB or an FBX has to be checked or drawn.
---

# Models with Kassets

A model is a script: a `.kasset` file, written in Luau, that says its settings and makes its parts from them. A
`.luau` file is a helper, which gives no model. A GLB or an FBX is what it exports. **To change a model is to change
its script, never its export.**

Two things you cannot guess, and that the tool tells you:

- `ka api` is the whole list of the functions, in one page. Read it before the first script of a session, as it is that
  of the version that is installed. `ka api swept` is one function, with its mistakes and an example.
- `ka <command> --help` is what a command takes. With `--json`, most of them answer for a program.

## The way

Go round these steps. Most of the quality comes from the fourth one, done several times.

### 1. Read the project

```sh
ka validate .
ka limits
ka references
```

The first one says what is wrong in what is there. It runs no script in a project that nobody trusted, and says so: it
is no fault, and each script is still checked when you name it. The second one is what a model of this project may be: so
many triangles, a size, a way to write the names. The third one is the pictures that were kept to be compared with.
`ka categories --json` lists the models. Then read one or two scripts that are near what is asked: their materials, how
their parts are named, how much detail they have. A new model should look like it was made by the same hand.

### 2. Say what will be made

In a few lines, before the script: the real size in metres, the parts, what can be set, and what you assume. When there
is a picture, say what you see in it: proportions first, then what holds what, then the edges. Ask only what changes the
model and cannot be found.

### 3. Write the script

```sh
ka new stool.kasset
```

It writes a small one that runs, to change. [Writing a script](writing.md) has a whole example, and what makes a model
look made rather than drawn. For an object made of other objects, read [assemblies](assemblies.md).
A piece goes on a point of another one, wherever that one is: `tap:make():onto("in", one:point("out"))`.

Start with the large shapes and the right size. Look. Then the details.

### 4. Check, then look

```sh
ka validate bench.kasset
ka render bench.kasset --output /tmp/bench.png --force
```

`ka validate` runs the script with each of its settings at its lowest and at its highest, and says what is wrong and
where. Read it, and correct the warnings too: they leave the code at 0. **It does not say whether it is a bench.** Open
the picture and look at it, each time: a script that is right can make a leg that floats. [Looking](looking.md) says from
where, and what to look for.

The pictures you draw are for you: they go in a temporary folder, never among the files of the project, where `--force`
would replace one of the person without a word.

### 5. Compare, and correct

With the picture that was given if there is one, side by side. Name the largest difference, correct that one, and go
back to the fourth step. Stop when what is left would not be seen from where the object will be looked at.

### 6. Show, and leave the choice

Give the person the picture, what can be set, what you assumed and what you are not sure of.

**What is kept is theirs to choose.** Do not do these without being asked:

- write an export, or write over one: `ka export bench.kasset`;
- say what a game engine gets of a model, with `ka engine`, or write what it gets. `ka export --all --plan` says what
  that would be and why, and writes nothing;
- keep, rename or delete a variant, a view, a look or a reference;
- change the limits, the categories or the sizes that are corrected;
- let the scripts of a project run from now on, with `ka trust`. To run one, name it: that is enough.

When there are several good answers, make them settings of the script, or show two pictures. Do not pick in silence.

## When something is wrong

| What is said | What to do |
|---|---|
| A line of the script and a sentence | It is that line. The sentence often holds the right name or the number that fits |
| It is right as written, and wrong at a limit of a setting | The error names the setting and its value. Narrow the limits, or make the shape follow |
| `share a plane` | Two faces are at the same place and will flicker. Put one into the other, or 1 mm apart |
| A limit of the project | Read [what costs](writing.md#what-costs) before removing a part |
| Two parts of one name | Give each its own: what is changed later is found by the name |
