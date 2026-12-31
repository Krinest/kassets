// SPDX-License-Identifier: MIT
using System;
using UnityEngine;

namespace Kassets
{
    // What a rope is tied to, and the place on it, in the space of its object: it is still right once that part has moved.
    [Serializable]
    public sealed class EndOfTie
    {
        // The identity of the part in the output, or, when what draws it is placed there, that of the place, then that of the
        // part in what is placed, as deep as it goes. A game saves what it knows of an end by it.
        public string[] ids;
        // The names from the root of the prefab to the object of the part, through what is placed too, as Transform.Find
        // takes them. Empty for the root itself, which is not to be looked for.
        public string path;
        public Vector3 position;
        public Quaternion rotation;
    }
}
