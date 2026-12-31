// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.Linq;
using Kassets;

// How a game knows that nothing holds a part any more: a leaf, once the pieces that carried its hinges came off. It
// decides nothing of what falls, and moves nothing. Copy it, and change it.
//
// "held" is what HasPieces names on the root of the prefab, when it is a PiecesAndFixings. "part" is the path of a part
// there, as that of a PartInPieces. "gone" is for the game to keep, and to save: the id of each fixing that gave way.
public static class HeldPart
{
    // To be called when pieces of a part come off: a fixing goes with the piece that carries one of its ends.
    public static void TakeOff(PiecesAndFixings held, string part, ICollection<int> pieces, ICollection<string> gone)
    {
        foreach (var fixing in held.fixings)
            foreach (var end in fixing.between.Concat(fixing.anchored))
                if (end.path == part && pieces.Contains(end.piece) && !gone.Contains(fixing.id)) gone.Add(fixing.id);
    }

    // Then asked for each other part: when it is free, the game lets it fall, or gives it a Rigidbody.
    public static bool IsFree(PiecesAndFixings held, string part, ICollection<string> gone) =>
        !held.fixings.Any(fixing => !gone.Contains(fixing.id) && fixing.between.Concat(fixing.anchored).Any(end => end.path == part));
}
