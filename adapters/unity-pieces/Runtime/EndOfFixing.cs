// SPDX-License-Identifier: MIT
using System;
using UnityEngine;

namespace Kassets
{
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
