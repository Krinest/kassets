// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using Kassets;
using UnityEngine;
using UnityEngine.Rendering;

// How a game draws the pieces of a part. It is given the pieces, and decides nothing of what gives way, nor when:
// that is for the game, by the areas of the contacts and the volumes of the pieces. Copy it, and change it.
//
// "materials" are the sharedMaterials of the part while it is intact, kept before its first change: the ranks of the
// pieces are in them, so they are as many as the script gives. A HashSet is the fastest for "pieces".
//
// The collider that the game put on the part is the game's to replace at each change: it still fills the hole, and what
// comes off would start inside it. Each mesh made here, those of the MeshCollider too, is the game's to destroy with its
// object, or once another takes its place, but never the first one of the part, which is that of the model.
public static class BrokenPart
{
    // The pieces that still hold together, in the place of the part: its object is given their mesh.
    public static void Hold(PartInPieces part, ICollection<int> pieces, GameObject wall, Material[] materials)
    {
        wall.GetComponent<MeshFilter>().sharedMesh = MeshOf(part, pieces, materials, out var worn);
        wall.GetComponent<MeshRenderer>().sharedMaterials = worn;
    }

    // What comes off, one piece or several: an object where they were, with a collider for each. A Rigidbody, its mass
    // and its speed are for the game to give.
    public static GameObject TakeOff(PartInPieces part, ICollection<int> pieces, GameObject wall, Material[] materials)
    {
        var piece = new GameObject(wall.name + " piece");
        piece.transform.SetParent(wall.transform.parent, false);
        piece.transform.SetLocalPositionAndRotation(wall.transform.localPosition, wall.transform.localRotation);
        piece.transform.localScale = wall.transform.localScale;
        // Before the mesh that is drawn: a MeshCollider takes the one that it finds beside it, and Unity would cook that one.
        foreach (var number in pieces)
        {
            var collider = piece.AddComponent<MeshCollider>();
            collider.convex = true;
            collider.sharedMesh = EnvelopeOf(part, number);
        }
        piece.AddComponent<MeshFilter>().sharedMesh = MeshOf(part, pieces, materials, out var worn);
        piece.AddComponent<MeshRenderer>().sharedMaterials = worn;
        return piece;
    }

    // Some pieces as one mesh, without what is between two of them, and what each part of that mesh wears.
    public static Mesh MeshOf(PartInPieces part, ICollection<int> pieces, Material[] materials, out Material[] worn)
    {
        var points = new List<Vector3>();
        var normals = new List<Vector3>();
        var places = new List<Vector2>();
        var triangles = new List<int>[part.ranks.Length];
        foreach (var number in pieces)
        {
            var runs = part.pieces[number].runs;
            for (var r = runs.first; r < runs.first + runs.count; r++)
            {
                var run = part.runs[r];
                if (run.contact >= 0 && pieces.Contains(part.contacts[run.contact].first) && pieces.Contains(part.contacts[run.contact].second)) continue;
                var corners = triangles[run.material] ??= new List<int>();
                for (var i = 3 * run.triangles.first; i < 3 * (run.triangles.first + run.triangles.count); i++) corners.Add(points.Count + part.triangles[i]);
                for (var i = run.points.first; i < run.points.first + run.points.count; i++)
                {
                    points.Add(part.points[i]);
                    normals.Add(part.normals[i]);
                    places.Add(part.places[i]);
                }
            }
        }
        var mesh = new Mesh { indexFormat = points.Count > 65535 ? IndexFormat.UInt32 : IndexFormat.UInt16 };
        mesh.SetVertices(points);
        mesh.SetNormals(normals);
        mesh.SetUVs(0, places);
        var wears = new List<Material>();
        for (var m = 0; m < triangles.Length; m++)
        {
            if (triangles[m] == null) continue;
            mesh.subMeshCount = wears.Count + 1;
            mesh.SetTriangles(triangles[m], wears.Count);
            // The outside wears what the object of the part does, the inside what the pieces say.
            wears.Add(part.ranks[m] < 0 ? part.materials[m] : materials[part.ranks[m]]);
        }
        // For a normal map.
        mesh.RecalculateTangents();
        worn = wears.ToArray();
        return mesh;
    }

    static Mesh EnvelopeOf(PartInPieces part, int number)
    {
        var piece = part.pieces[number];
        var mesh = new Mesh();
        mesh.SetVertices(part.envelopePoints, piece.envelopePoints.first, piece.envelopePoints.count);
        mesh.SetTriangles(part.envelopeTriangles, 3 * piece.envelopeTriangles.first, 3 * piece.envelopeTriangles.count, 0);
        return mesh;
    }

    // The lines of all the cracks, to draw on the part before anything comes off, with a material of the game. Those
    // of one contact are contacts[…].cracks.
    public static Mesh CracksOf(PartInPieces part)
    {
        var corners = new int[part.cracks.Length];
        for (var i = 0; i < corners.Length; i++) corners[i] = i;
        var mesh = new Mesh { indexFormat = IndexFormat.UInt32 };
        mesh.SetVertices(part.cracks);
        mesh.SetIndices(corners, MeshTopology.Lines, 0);
        return mesh;
    }
}
