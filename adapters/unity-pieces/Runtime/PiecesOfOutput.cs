// SPDX-License-Identifier: MIT
using System;
using UnityEngine;

namespace Kassets
{
    // The pieces of what breaks in one output, what holds its parts, its ropes, and what its parts are made of, written by the export
    // (docs/unity.md). It is data alone, as a Mesh takes it: metres, in the space of the object of the part, turned to the axes of
    // Unity already. A game reads it and never writes it.
    //
    // A file in binary is a quarter of the same one in text, that nobody would read. The export follows this
    // attribute: without it, the file is in text, once something else has it written again.
    [PreferBinarySerialization]
    public sealed class PiecesOfOutput : ScriptableObject
    {
        // Empty when nothing of it breaks.
        public PartInPieces[] parts;
        // Empty when its script says nothing of what holds its parts, and never null: given here, a file that was written
        // before there were any has it empty too.
        public FixingOfOutput[] fixings = new FixingOfOutput[0];
        // The same: the pieces of two parts that rest on one another, as a block on the course below. Between two models, in the
        // file of what places both.
        public RestOfOutput[] rests = new RestOfOutput[0];
        // The same: the parts that only pull, and what they are tied to.
        public RopeOfOutput[] ropes = new RopeOfOutput[0];
        public TieOfOutput[] ties = new TieOfOutput[0];
        // The same: every part whose matter the build says, those that do not break too.
        public MatterOfPart[] matters = new MatterOfPart[0];
    }

    // Every number of a piece, a run, a contact or a material is its rank in the arrays of this part.
    [Serializable]
    public sealed class PartInPieces
    {
        // Its identity in the output, and the names from the root of the prefab to its object, as Transform.Find takes
        // them. Both are empty for the root itself, which is not to be looked for.
        public string id, path;
        // What the script says that it is made of, by which a game finds its own numbers.
        public string matter;
        // To be kept beside any number of a piece or of a contact that a game saves: when it is another, the numbers
        // are of other pieces.
        public string madeFrom;
        // For each material that the pieces wear, its rank in the materials of the MeshRenderer of the part while it is
        // intact, so that what a variant puts there is on the pieces too. When that is -1, the
        // intact part does not wear it, as the inside, and it is in materials, at the same place.
        public int[] ranks;
        public Material[] materials;

        // For the runs: a normal and a place on the picture for each point.
        public Vector3[] points, normals;
        public Vector2[] places;
        // Three corners for each triangle, from the first point of its run.
        public int[] triangles;
        // For the convex forms around the pieces, whose corners are from the first point of their form.
        public Vector3[] envelopePoints;
        public int[] envelopeTriangles;

        public PieceOfPart[] pieces;
        public RunOfPiece[] runs;
        public ContactOfPart[] contacts;
        // Two points for each line.
        public Vector3[] cracks;
    }

    // Some rows of an array that follow each other: triangles and cracks are counted whole.
    [Serializable]
    public struct RowsOfPart
    {
        public int first, count;
    }

    [Serializable]
    public struct PieceOfPart
    {
        // In cubic metres, in the space of the object: where that has another size than 1 in the world, by itself or by what
        // holds it, it is to be multiplied by its three sizes.
        public float volume;
        public Vector3 centre;
        public RowsOfPart runs;
        // A convex form of 255 triangles at most, as a MeshCollider takes it. In a part of several shapes, the piece may
        // stand out of it.
        public RowsOfPart envelopePoints, envelopeTriangles;
    }

    // Triangles of a piece that have one material, with points of their own.
    [Serializable]
    public struct RunOfPiece
    {
        public RowsOfPart points, triangles;
        // A rank in ranks and in materials.
        public int material;
        // The contact that it is the face of, not to be drawn while both of its pieces are in one mesh. -1 when it is on
        // the outside, -2 when it is inside and no contact, too thin or between two bits of the piece: both are always
        // drawn.
        public int contact;
    }

    // A flat face that two pieces share. Between two shapes of a part, no run is of it and it has no crack.
    [Serializable]
    public struct ContactOfPart
    {
        // The direction goes from the first piece to the second.
        public int first, second;
        // In square metres, in the space of the object: no single number corrects it where its three sizes differ.
        public float area;
        public Vector3 centre, direction;
        // Its sides that are on the outside of the part.
        public RowsOfPart cracks;
    }
}
