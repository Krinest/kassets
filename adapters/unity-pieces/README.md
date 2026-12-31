<!-- SPDX-License-Identifier: MIT -->
# Kassets, the pieces

A trial. What a script of Kassets breaks into pieces, as data that a game reads. **It breaks nothing by itself**: when a
part gives way, and what falls, is for the game to say.

1. Install it beside `com.kassets.unity`, which makes the files: in the Package Manager, **Install package from git URL**,
   `https://github.com/Krinest/kassets.git?path=adapters/unity-pieces`. Then **Tools › Kassets › Export the build**.
2. On a prefab that has pieces, `GetComponent<HasPieces>().pieces.parts` has one entry for each part that breaks: `path` finds
   its object, `matter` says what it is made of.
3. What it holds is said in `Runtime/PiecesOfOutput.cs`. The sample **Break a part**, in the Package Manager, draws it.
