// SPDX-License-Identifier: MIT
using System;
using UnityEngine;

namespace Kassets
{
    // A part that only pulls: a cable, a stay, a cord. Its object draws it at rest. How it swings, what it bears and when it gives
    // way are for the game to say.
    [Serializable]
    public sealed class RopeOfOutput
    {
        // Its identity in the output, and the names from the root of the prefab to its object, as Transform.Find takes them.
        // Both are empty for the root itself, which is not to be looked for.
        public string id, path;
        // Across it, in metres.
        public float width;
        // Its points at rest, from its start to its end, in the space of its object, as those of its mesh.
        public Vector3[] line;
        // For each point, how many metres of rope there are before it: 0 for the first, and the length of the rope for the last,
        // which is a little more than the way from point to point. A game notes a place on a rope by its metres, never by the
        // rank of a point.
        public float[] metres;
    }
}
