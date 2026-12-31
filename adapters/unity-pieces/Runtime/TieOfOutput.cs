// SPDX-License-Identifier: MIT
using System;

namespace Kassets
{
    // One place where a rope is held: to a part, to another rope, which then has a tie of its own with the same id, or to what is
    // outside of the model, as the ground. It is there whether something breaks or not. When the fixing of that id is there too, both
    // say one thing: a game makes one constraint of it.
    [Serializable]
    public sealed class TieOfOutput
    {
        // Its identity in the output, by which a game notes that it gave way. Then the names from the root of the prefab to the object
        // of its point, as Transform.Find takes them.
        public string id, path;
        // The word of the script, as "shackle", by which a game finds its own numbers. Empty when it says none.
        public string role;
        // The rope, as an EndOfTie says a part: it may be in what is placed.
        public string[] ids;
        public string rope;
        // At how many metres of the rope at rest.
        public float along;
        // What is at the other end. Empty when that is outside of the model, so other[0] is then an error: the place is that of the
        // point.
        public EndOfTie[] other;
    }
}
