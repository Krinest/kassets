// SPDX-License-Identifier: MIT
using System;
using UnityEngine;

namespace Kassets
{
    // What HasPieces names when the script of the output says what holds its parts: the pieces, and the fixings. parts is
    // empty when nothing of it breaks. It is a type of its own, so that the file of an output without a fixing is what it
    // was before there were any.
    [PreferBinarySerialization]
    public sealed class PiecesAndFixings : PiecesOfOutput
    {
        public FixingOfOutput[] fixings;
    }

    // One place where two parts hold each other, or where one is held by what is outside of the model, as the ground: an
    // anchor. What it bears, when it gives way and what falls then is for the game to say.
    [Serializable]
    public sealed class FixingOfOutput
    {
        // Its identity in the output, by which a game notes that it gave way, and never by its rank. Then the names from the
        // root of the prefab to the object of its point, as Transform.Find takes them.
        public string id, path;
        // The word of the script, as "hinge", by which a game finds its own numbers. Empty when it says none.
        public string role;
        // The two ends of a fixing, in the order of the script. An anchor has none here, so between[0] of one is an error.
        public EndOfFixing[] between;
        // The one end of an anchor. A fixing has none here.
        public EndOfFixing[] anchored;
    }

    // A part, and the place on it. The place is in the space of the object of the part, as the points of its pieces:
    // it is still right once the other part has moved, or is gone.
    [Serializable]
    public sealed class EndOfFixing
    {
        // The identity of the part in the output, or, when what draws it is placed there, that of the place, then that of the
        // part in what is placed, as deep as it goes. A game saves what it knows of an end by it, never by a rank in between.
        public string[] ids;
        // The names from the root of the prefab to the object of the part, through what is placed too, as Transform.Find
        // takes them. Empty for the root itself, which is not to be looked for.
        public string path;
        public Vector3 position;
        public Quaternion rotation;
        // The piece that carries it, a rank in the pieces of that part, whose id is the last one of ids in what the closest
        // HasPieces names, from its object up. -1 when the part does not break.
        public int piece;
        // The madeFrom of that part, to be saved beside the number of the piece. Empty when the part does not break.
        public string madeFrom;
    }
}
