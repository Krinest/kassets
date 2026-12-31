// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.Linq;
using Kassets;

// How a game knows that nothing holds a part any more: a leaf, once the pieces that carried its hinges came off. It
// decides nothing of what falls, and moves nothing. Copy it, and change it.
//
// "held" is what one HasPieces names, and "part" is the path of a part from the root that has it: the wall of a yard is
// "wall/body" there, and not "body", which its own PartInPieces says. "gone" is for the game to keep, and to save: the id
// of each fixing of "held" that gave way, for one instance of it, since two yards of a scene have the same ids.
//
// A wall may be anchored by its own model, and bolted by the yard that places it. So each HasPieces is to be asked, from the
// object of the part up, each with the path from its own root and with its own "gone": the part is free when all say so.
public static class HeldPart
{
    // To be called when pieces of a part come off: a fixing goes with the piece that carries one of its ends.
    public static void TakeOff(PiecesOfOutput held, string part, ICollection<int> pieces, ICollection<string> gone)
    {
        foreach (var fixing in held.fixings)
            foreach (var end in fixing.between.Concat(fixing.anchored))
                if (end.path == part && pieces.Contains(end.piece) && !gone.Contains(fixing.id)) gone.Add(fixing.id);
    }

    // The same for a part that goes whole, as a floor that does not break: no piece carries what is fixed to it.
    public static void TakeOffWhole(PiecesOfOutput held, string part, ICollection<string> gone)
    {
        foreach (var fixing in held.fixings)
            if (!gone.Contains(fixing.id) && fixing.between.Concat(fixing.anchored).Any(end => end.path == part)) gone.Add(fixing.id);
    }

    // Then asked for each part that a fixing which just went was on, the one that lost pieces too: when it is free, the game
    // lets it fall, or gives it a Rigidbody. Not for the others: a part that no fixing names is free from the start, as a
    // bench on the floor, and to ask for all of them reads every fixing each time.
    //
    // It is not whether the part stands: a leaf is still held by the hinge of a post that is itself free.
    public static bool IsFree(PiecesOfOutput held, string part, ICollection<string> gone) =>
        !held.fixings.Any(fixing => !gone.Contains(fixing.id) && fixing.between.Concat(fixing.anchored).Any(end => end.path == part));
}
