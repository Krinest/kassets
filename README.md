# Kassets

A desktop application to make, find, look at and vary 3D assets, and a command line that does the
same.

A model is a [script](docs/scripts.md) in Luau, a `.kasset` file: it gives the parts, and the settings the window
shows. Change one and the model follows, write the script beside it, keep what is tried under a name,
and export a GLB that says when it is out of date.

An object is made of [others](docs/assemblies.md): a script places the model of another, one of its variants, or a file
of the project. Ten lamps are one lamp in the file, and what an object is made of is said and seen. A piece says
where it is held, and is placed there on another one: neither is measured by hand.

A model can go out with [one picture](docs/one-picture.md) and one
material, that all its settings share, and a sign or a number is laid on it pixel for pixel. A script says
[what moves](docs/movements.md), and a door that opens is a clip of the file.

A script says what a part is made of, and [how it breaks](docs/broken.md): the pieces that a game needs for it fit
together, and are seen before it has them.

[A game engine](docs/engine.md) reads a whole project at once, and nothing that is made there is lost when a model
changes. The package for [Unity](docs/unity.md) is a trial.

A folder of models that are already files opens as it is too. Turn around one, change the texture or
the tint of one of its parts, keep the result as a variant. No engine, no network but to update,
nothing is saved unless you say so, and the files are never modified.

Two models, two variants, or one before and after a change, are compared under the same light at their
real sizes. The look of a part is kept, and given to another. Where a model is looked at from is kept too.

A model is checked: what is wrong with it is said on it, a project has its own limits, and all of its
models are gone through at once, in the window or by `ka validate`. A reference picture is put beside the
view, or over it. A size that is wrong is corrected for one model or a whole folder, and its inside is seen.

What was tried is there again after a crash or a graphics card that is lost, and a full disk breaks no file.
Large models hold the [limits](docs/hostile-files.md) that are written down. The files that an older version
wrote are still read.

`kassets` and `ka` are the same command.

**State:** in use, for Linux. What comes next is in the
[milestones](https://github.com/Krinest/kassets/milestones).

## Install or update

For Linux x86_64. This installs the latest stable version in `~/.local/bin`, and updates what is there
already. It needs `curl`, and no account.

```sh
curl -fsSL https://raw.githubusercontent.com/Krinest/kassets/main/tools/install.sh | sh
```

`… | sh -s -- 0.5.0` installs that version, and `… | sh -s -- --channel beta` what was merged last into
`main`, then follows it. `ka --version` says which one is there.

Once installed, `ka update` does the same: see [the command line](docs/cli.md#update). Kassets is then in the
menu of the desktop, and a folder can be dropped on it.

`ka remove` takes it away, once it has said what goes and what stays: your projects are never touched, and
`--all` takes the settings and what was not kept too. See [the command line](docs/cli.md#remove).

## What it needs

`ka <folder>` opens the window on a folder of models, `ka` alone on the list of the last ones: it needs Wayland or
X11, and a graphics card with a Vulkan driver. The command line needs no screen, and only
`ka render` uses the card. Both are one file, which starts only where these libraries are, as on any
desktop: xkbcommon and its X11 part, xcb, fontconfig, freetype, and the C++ library of GCC 11 or later.

| | |
|---|---|
| Arch | `libxkbcommon-x11 fontconfig freetype2 vulkan-icd-loader gcc-libs`, and the Vulkan driver of the card |
| Ubuntu, from 22.04 | `tools/packages.sh run` (`libstdc++6` is one of them), and `mesa-vulkan-drivers` or the driver of the card |

`tools/packages.sh build` installs what it takes to compile on Ubuntu.

- [What Kassets is and the decisions behind it](docs/design.md)
- [The window: the mouse and the keys](docs/window.md)
- [The command line: commands, exit codes, JSON](docs/cli.md)
- [The models made by a script](docs/scripts.md), and [moving a project of before to `.kasset`](docs/moving-to-kasset.md)
- [Assemblies: an object made of others](docs/assemblies.md)
- [One picture: a model and its settings in one picture and one material](docs/one-picture.md)
- [What an engine reads: the build of a project, and its format](docs/engine.md)
- [A shape broken into pieces](docs/broken.md), and [the file that an engine reads them from](docs/pieces.md)
- [Movements: what a script declares moves, and the places noted along it](docs/movements.md)
- [Unity: a base that follows and a variant that is the project's, a trial](docs/unity.md)
- [How textures are found](docs/textures.md)
- [Zones: choosing a piece the file does not tell apart, and where it fails](docs/zones.md)
- [Broken and hostile files: the limits, the fuzzing](docs/hostile-files.md)
- [Scripts: how one is closed in, and what is not bounded](docs/closed-scripts.md)
- [The skill for the agents that write models](skills/kassets/SKILL.md): a folder to copy where your agent looks for its skills
- [How to work in this repository](AGENTS.md)
- [Versions and betas](docs/releases.md)
- [Licences: Kassets, what you make with it, the adapters](docs/licence.md)

## Licence

- **Kassets is [AGPL-3.0-only](LICENSE)**: the window, the command line, the renderer, and the generators inside it.
- **What you make with it is yours.** Kassets claims no right on your models, textures, scripts, assemblies, maps
  and exports: you choose their conditions, within those of what you put in them and that others made.
- **The adapters for engines are MIT**, to be used and changed in any project.

[What this covers](docs/licence.md), and what comes from others.
