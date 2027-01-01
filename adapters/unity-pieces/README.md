<!-- SPDX-License-Identifier: MIT -->
# Kassets, the pieces

A trial. What a script of Kassets breaks into pieces, what its parts are made of, what holds them, and its ropes, as data that a game reads. **It breaks nothing by itself**: when a
part gives way, and what falls, is for the game to say.

1. Install it beside `com.kassets.unity`, which makes the files: in the Package Manager, **Install package from git URL**,
   `https://github.com/Krinest/kassets.git?path=adapters/unity-pieces`. Then **Tools › Kassets › Export the build**.
2. On a prefab that has pieces, `GetComponent<HasPieces>().pieces.parts` has one entry for each part that breaks: `path` finds
   its object, and is empty for the root itself, `matter` says what it is made of. `pieces.matters` says it of every part that
   has a matter, whether it breaks or not.
3. When a script says what holds its parts together, `pieces.fixings` says which parts, where, and which
   piece carries each end. `pieces.rests` says which pieces of two parts that both break lie on one another. The sample
   **Free a part** tells when nothing holds a part any more, and which parts still stand, on what holds them or what they rest on.
4. When a script makes a rope, `pieces.ropes` has its line, and `pieces.ties` what it is tied to, whether something breaks or
   not. The sample **Hang a rope** has it hang, sway, fall from what lets go of it, and be cut.
5. What it holds is said in `Runtime/PiecesOfOutput.cs`, and in the file of each type beside it. The sample **Break a part**, in the Package Manager, draws it. The sample **Break a pane** breaks a pane of glass where the game hits it, which Kassets cannot know.
6. The files are in binary. When a `.gitattributes` says that `*.asset` is text, as a common one for Unity does, Git takes
   bytes out of them. Write this line after that one, with the path of the generated folder from that file:

   ```
   Assets/Kassets/Pieces/*.asset -text -merge
   ```
