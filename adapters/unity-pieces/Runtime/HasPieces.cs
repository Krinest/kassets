// SPDX-License-Identifier: MIT
using UnityEngine;

namespace Kassets
{
    // On the root of a base whose output has pieces, matters, fixings, rests or ropes, put there by the export: it is what brings them in a
    // player, and how a game finds them. It does nothing.
    [DisallowMultipleComponent]
    public sealed class HasPieces : MonoBehaviour
    {
        public PiecesOfOutput pieces;
    }
}
