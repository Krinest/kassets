// SPDX-License-Identifier: MIT
using System;

namespace Kassets
{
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
}
