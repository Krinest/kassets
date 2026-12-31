// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Diagnostics;
using UnityEngine;
using UnityEngine.Profiling;
using UnityEngine.Rendering;
using Debug = UnityEngine.Debug;

namespace Kassets.Tests
{
    // In the player that a_player_reads_the_pieces builds: what it reads of the pieces of its scene, the mesh of a piece,
    // and what the pieces in Resources cost, said in its log. Then it quits.
    public sealed class ReadsThePieces : MonoBehaviour
    {
        // Their names in Resources: those are read here, not with the scene.
        public string[] measured;

        void Start()
        {
            foreach (var has in FindObjectsByType<HasPieces>(FindObjectsSortMode.None))
            {
                if (has.pieces is PiecesAndFixings held) Debug.Log(FixingsLine(has.name, held));
                foreach (var part in has.pieces.parts)
                {
                    Debug.Log(Line(has.name, part));
                    var mesh = Piece(part, 0);
                    var triangles = 0L;
                    for (var s = 0; s < mesh.subMeshCount; s++) triangles += mesh.GetIndexCount(s) / 3;
                    Debug.Log(MeshLine(has.name, part, mesh.vertexCount, triangles));
                }
            }
            foreach (var name in measured) Measure(name);
            Application.Quit();
        }

        // What the pieces take is managed memory, that of the whole player: a figure is only as near as what else it did
        // meanwhile, which is nothing.
        static void Measure(string name)
        {
            GC.Collect();
            var memory = Profiler.GetMonoUsedSizeLong();
            var clock = Stopwatch.StartNew();
            var pieces = Resources.Load<PiecesOfOutput>(name);
            var read = clock.Elapsed.TotalMilliseconds;
            memory = Profiler.GetMonoUsedSizeLong() - memory;
            var meshes = new List<Mesh>();
            clock.Restart();
            foreach (var part in pieces.parts)
                for (var p = 0; p < part.pieces.Length; p++) meshes.Add(Piece(part, p));
            var made = clock.Elapsed.TotalMilliseconds;
            Debug.Log($"measured {name}: {meshes.Count} pieces, read in {read:F2} ms, {memory} bytes of memory, their meshes in {made:F2} ms");
            meshes.ForEach(Destroy);
        }

        public static string MeshLine(string name, PartInPieces part, long points, long triangles) => $"mesh of the first piece of {name}/{part.path}: {points} points, {triangles} triangles";

        // A piece alone, as BrokenPart.MeshOf makes it: one sub-mesh for each material.
        static Mesh Piece(PartInPieces part, int number)
        {
            var (points, normals, places) = (new List<Vector3>(), new List<Vector3>(), new List<Vector2>());
            var triangles = new List<int>[part.ranks.Length];
            var runs = part.pieces[number].runs;
            for (var r = runs.first; r < runs.first + runs.count; r++)
            {
                var run = part.runs[r];
                var corners = triangles[run.material] ??= new List<int>();
                for (var i = 3 * run.triangles.first; i < 3 * (run.triangles.first + run.triangles.count); i++) corners.Add(points.Count + part.triangles[i]);
                for (var i = run.points.first; i < run.points.first + run.points.count; i++)
                {
                    points.Add(part.points[i]);
                    normals.Add(part.normals[i]);
                    places.Add(part.places[i]);
                }
            }
            var mesh = new Mesh { indexFormat = points.Count > 65535 ? IndexFormat.UInt32 : IndexFormat.UInt16 };
            mesh.SetVertices(points);
            mesh.SetNormals(normals);
            mesh.SetUVs(0, places);
            var sub = 0;
            foreach (var corners in triangles)
            {
                if (corners == null) continue;
                mesh.subMeshCount = sub + 1;
                mesh.SetTriangles(corners, sub++);
            }
            mesh.RecalculateTangents();
            return mesh;
        }

        // Each fixing, whole: the editor makes the same line from its own asset.
        public static string FixingsLine(string name, PiecesAndFixings held)
        {
            string Bits(params float[] all) => string.Join(" ", Array.ConvertAll(all, n => BitConverter.SingleToInt32Bits(n).ToString("x8")));
            string End(EndOfFixing e) => $"{string.Join(",", e.ids)} at {e.path}, {Bits(e.position.x, e.position.y, e.position.z, e.rotation.x, e.rotation.y, e.rotation.z, e.rotation.w)}, {e.piece} of {e.madeFrom}";
            string Ends(EndOfFixing[] ends) => string.Join(" and ", Array.ConvertAll(ends, End));
            return $"fixings of {name}: " + string.Join("; ", Array.ConvertAll(held.fixings, f => $"{f.id} at {f.path}, {f.role}, between [{Ends(f.between)}], anchored [{Ends(f.anchored)}]"));
        }

        // Every number of the part, to the bit, as one: the editor makes the same line from its own asset.
        public static string Line(string name, PartInPieces part)
        {
            var hash = 2166136261u;
            void Mix(int value) => hash = (hash ^ (uint)value) * 16777619u;
            void Real(float value) => Mix(BitConverter.SingleToInt32Bits(value));
            void Point(Vector3 v) { Real(v.x); Real(v.y); Real(v.z); }
            void Rows(RowsOfPart rows) { Mix(rows.first); Mix(rows.count); }
            foreach (var p in part.pieces) { Real(p.volume); Point(p.centre); Rows(p.runs); Rows(p.envelopePoints); Rows(p.envelopeTriangles); }
            foreach (var r in part.runs) { Rows(r.points); Rows(r.triangles); Mix(r.material); Mix(r.contact); }
            foreach (var c in part.contacts) { Mix(c.first); Mix(c.second); Real(c.area); Point(c.centre); Point(c.direction); Rows(c.cracks); }
            foreach (var v in part.points) Point(v);
            foreach (var v in part.normals) Point(v);
            foreach (var v in part.places) { Real(v.x); Real(v.y); }
            foreach (var v in part.envelopePoints) Point(v);
            foreach (var v in part.cracks) Point(v);
            foreach (var i in part.triangles) Mix(i);
            foreach (var i in part.envelopeTriangles) Mix(i);
            foreach (var i in part.ranks) Mix(i);
            var materials = string.Join(", ", Array.ConvertAll(part.materials, m => m == null ? "none" : m.name));
            return $"pieces of {name}/{part.path}: {part.id}, {part.matter}, {part.madeFrom}, {part.pieces.Length} pieces, {part.contacts.Length} contacts, [{materials}], {hash:x8}";
        }
    }
}
