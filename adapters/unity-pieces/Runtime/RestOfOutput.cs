// SPDX-License-Identifier: MIT
using System;
using UnityEngine;

namespace Kassets
{
    // Two parts that both break, and the pieces of one that touch pieces of the other: what lies on what, as a block on the course
    // below. It bears what is over it, and holds nothing aside nor up. Which way is up, and whether it bears, is for the game.
    [Serializable]
    public sealed class RestOfOutput
    {
        // The two parts, the first one first in the order of the nodes: their numbers, centres and directions are in its space.
        public PartOfRest[] between;
        public PiecesThatTouch[] pieces;
    }

    // A part of a rest, as an end of a fixing is: what a game saves of it is its ids, and what it compares is madeFrom.
    [Serializable]
    public sealed class PartOfRest
    {
        public string[] ids;
        public string path;
        public string madeFrom;
    }

    [Serializable]
    public struct PiecesThatTouch
    {
        // A rank in the pieces of the first part, then in those of the second.
        public int first, second;
        // In square metres, as placed: no size of an object is to be counted again.
        public float area;
        // In the space of the object of the first part, in the axes of Unity. The direction, of length 1 there, goes from the first
        // piece to the second: the second lies on the first when it goes up in the world.
        public Vector3 centre, direction;
    }
}
