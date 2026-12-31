// SPDX-License-Identifier: MIT
using System;

namespace Kassets
{
    // What a part is made of, whether it breaks or not: the glass of a pane, the timber of its frame. How heavy it is and what it
    // resists are for the game to say.
    [Serializable]
    public sealed class MatterOfPart
    {
        // Its identity in the output, and the names from the root of the prefab to its object, as Transform.Find takes them.
        // Both are empty for the root itself, which is not to be looked for.
        public string id, path;
        // The id of its matter, by which a game finds its own numbers.
        public string matter;
    }
}
