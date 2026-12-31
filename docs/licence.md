# Licences

## Kassets

**AGPL-3.0-only**, whose text is in [`LICENSE`](../LICENSE): the window, the command line, the renderer, what reads
and writes files, what runs the scripts, and the generators inside it.

## What you make with it

**Kassets claims no right on what its users make**: models, textures, scripts and other recipes, variants, assemblies,
maps, pictures and exports. You choose their conditions: sold, given, or kept secret. The licence of Kassets does not
reach them because Kassets made, read or wrote them.

- **What you put in them keeps its own licence**: a texture, a model or a script that somebody else made. Kassets does
  not know it, and does not say it.
- **Code of Kassets that you copy** into your work stays under its licence.
- **What Kassets writes for you to start from is given with no condition**, under
  [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/): the script of `ka new`, the types of
  `ka api --luau`, and [the skill](../skills/kassets/SKILL.md) for the agents that write models, with its scripts.

## The adapters for engines

Each is **MIT**, so that a studio may use it and change it in a project that is closed. The first is the one for
Unity, a trial, in `adapters/unity` ([how to use it](unity.md#install-and-use)).

- It is in a folder of its own, `adapters/<engine>`, with its `LICENSE`. That for Unity has a second one,
  `adapters/unity-pieces`, for [what a game holds](unity.md#the-pieces-of-what-is-broken). Each of its files whose format has comments
  says `SPDX-License-Identifier: MIT`; the `LICENSE` says it for the others. What is outside of that folder is not concerned.
- It is code of its own, that reads the files Kassets exports. It holds no code copied from the crates, does not link
  to them, and does not start Kassets.

## What comes from others

- The models, textures and pictures of this repository are listed one by one in [`PROVENANCE.md`](../PROVENANCE.md).
  The demo is under [CC0 1.0](../assets/demo/LICENSE).
- The libraries that Kassets is built with keep their own licences: `Cargo.lock` names them.
