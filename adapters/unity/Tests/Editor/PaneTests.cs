// SPDX-License-Identifier: MIT
#if KASSETS_PIECES
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using NUnit.Framework;
using UnityEditor.Compilation;
using UnityEngine;
using UnityEngine.TestTools;
using Object = UnityEngine.Object;

namespace Kassets.Tests
{
    // The sample Break a pane, compiled from where the package has it, as the Package Manager gives it, and loaded beside
    // the tests. On a pane of 1 x 1.2 m, and on the window of a shed with five corners, one going in.
    public sealed class PaneTests
    {
        static readonly Vector2[] Plain = { new Vector2(0, 0), new Vector2(1, 0), new Vector2(1, 1.2f), new Vector2(0, 1.2f) };
        // Clockwise, as an outline may be given.
        static readonly Vector2[] Shed = { new Vector2(0, 0), new Vector2(0, 1.1f), new Vector2(0.55f, 0.8f), new Vector2(1, 1.2f), new Vector2(1, 0) };
        const float Thickness = 0.004f;
        const float Size = 0.2f;

        static Type sample;

        [Serializable]
        sealed class PackageOfPieces
        {
            public SampleOfPieces[] samples;
        }

        [Serializable]
        sealed class SampleOfPieces
        {
            public string displayName, path;
        }

        // Once for all the tests: no asset is added to the project, which would compile it again and reload everything.
        static IEnumerable Compiled()
        {
            if (sample != null) yield break;
            var package = UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(PiecesOfOutput).Assembly).resolvedPath;
            var entry = JsonUtility.FromJson<PackageOfPieces>(File.ReadAllText(Path.Combine(package, "package.json"))).samples.Single(s => s.displayName == "Break a pane");
            var dll = Path.Combine(Path.GetTempPath(), "sample-" + Guid.NewGuid().ToString("N") + ".dll");
            var builder = new AssemblyBuilder(dll, Directory.GetFiles(Path.Combine(package, entry.path), "*.cs", SearchOption.AllDirectories))
            {
                referencesOptions = ReferencesOptions.UseEngineModules,
            };
            var messages = new List<CompilerMessage>();
            builder.buildFinished += (_, m) => messages.AddRange(m);
            Assert.That(builder.Build(), "the compilation starts");
            while (builder.status != AssemblyBuilderStatus.Finished) yield return null;
            Assert.That(messages.Select(m => m.type + " " + m.message), Is.Empty, "it compiles, without a warning");
            sample = System.Reflection.Assembly.Load(File.ReadAllBytes(dll)).GetType("BrokenPane");
            File.Delete(dll);
        }

        // What the sample gives, read by reflection.
        sealed class Shard
        {
            public object real;
            public int number, from;
            public bool gone;
            public Vector2 point;
            public Vector2[] outline;
            public int[] frame;
            public List<(int shard, float length)> touches;
            public Mesh mesh;
            public Mesh[] envelopes;
            public double area;
        }

        static T Field<T>(object o, string name) => (T)o.GetType().GetField(name).GetValue(o);

        static Shard Read(object real) => new Shard
        {
            real = real,
            number = Field<int>(real, "number"),
            from = Field<int>(real, "from"),
            gone = Field<bool>(real, "gone"),
            point = Field<Vector2>(real, "point"),
            outline = Field<Vector2[]>(real, "outline"),
            frame = Field<int[]>(real, "frame"),
            touches = Field<IList>(real, "touches").Cast<object>().Select(t => (Field<int>(t, "shard"), Field<float>(t, "length"))).ToList(),
            mesh = Field<Mesh>(real, "mesh"),
            envelopes = Field<Mesh[]>(real, "envelopes"),
            area = Area(Field<Vector2[]>(real, "outline")),
        };

        static List<Shard> Shards(object pane) => Field<IList>(pane, "shards").Cast<object>().Select(Read).ToList();

        readonly List<object> panes = new List<object>();

        object Break(Vector2[] outline, Vector2 blow, ulong seed, float size = Size)
        {
            var pane = sample.GetMethod("Break").Invoke(null, new object[] { outline, Thickness, blow, size, seed });
            panes.Add(pane);
            return pane;
        }

        static List<Shard> BreakAgain(object pane, Vector2 blow, ulong seed) =>
            ((IList)sample.GetMethod("BreakAgain").Invoke(null, new object[] { pane, blow, seed })).Cast<object>().Select(Read).ToList();

        static void Fall(Shard shard) => shard.real.GetType().GetField("gone").SetValue(shard.real, true);

        [TearDown]
        public void Clean()
        {
            foreach (var pane in panes) Forget(pane);
            panes.Clear();
        }

        static void Forget(object pane)
        {
            foreach (var shard in Shards(pane))
                foreach (var mesh in shard.envelopes.Append(shard.mesh).Distinct())
                    Object.DestroyImmediate(mesh);
        }

        // Above 0 when counterclockwise.
        static double Area(Vector2[] ring)
        {
            var twice = 0.0;
            for (var i = 0; i < ring.Length; i++) twice += (double)ring[i].x * ring[(i + 1) % ring.Length].y - (double)ring[(i + 1) % ring.Length].x * ring[i].y;
            return twice / 2;
        }

        static double Volume(Mesh mesh)
        {
            var (points, triangles) = (mesh.vertices, mesh.triangles);
            var volume = 0.0;
            for (var t = 0; t < triangles.Length; t += 3) volume += Vector3.Dot(points[triangles[t]], Vector3.Cross(points[triangles[t + 1]], points[triangles[t + 2]])) / 6.0;
            return volume;
        }

        static IEnumerable<(Vector2 A, Vector2 B)> Edges(Vector2[] ring) => ring.Select((p, i) => (p, ring[(i + 1) % ring.Length]));

        static float DistanceToSegment(Vector2 p, Vector2 a, Vector2 b)
        {
            var t = Mathf.Clamp01(Vector2.Dot(p - a, b - a) / (b - a).sqrMagnitude);
            return (a + t * (b - a) - p).magnitude;
        }

        // How long two outlines lie on one another, measured here apart from the sample: by the parts of each edge of
        // one that are on an edge of the other, at a point every millimetre: right to 2 mm.
        static double Common(Vector2[] a, Vector2[] b)
        {
            var length = 0.0;
            foreach (var (p, q) in Edges(a))
            {
                var count = Mathf.CeilToInt((q - p).magnitude / 0.001f);
                var on = Enumerable.Range(0, count).Count(k => Edges(b).Any(e => DistanceToSegment(Vector2.Lerp(p, q, (k + 0.5f) / count), e.A, e.B) < 1e-4f));
                length += (q - p).magnitude * on / count;
            }
            return length;
        }

        // The shards that are not gone are the pane: their areas and volumes, each cut seen from both sides with the
        // same length, each edge of the frame on the outline. `first` for a pane that a blow broke once, whose shards
        // all go round with their frame and their cuts.
        static void Whole(object pane, Vector2[] outline, bool first, double fallen = 0)
        {
            var shards = Shards(pane);
            var live = shards.Where(s => !s.gone).ToList();
            var area = Math.Abs(Area(outline));
            Assert.That(live.All(s => s.area > 0), "counterclockwise, each with an area");
            Assert.That(live.Sum(s => s.area) + fallen, Is.EqualTo(area).Within(1e-5), "the areas");
            Assert.That(live.Sum(s => Volume(s.mesh)), Is.EqualTo((area - fallen) * Thickness).Within(1e-3).Percent, "the volumes");
            foreach (var s in live)
            {
                Assert.That(s.frame, Has.Length.EqualTo(s.outline.Length));
                Assert.That(s.touches.Select(t => t.shard), Is.Unique.And.Ordered, "one length for each other shard");
                var perimeter = 0.0;
                var framed = 0.0;
                foreach (var ((a, b), edge) in Edges(s.outline).Zip(s.frame, (e, f) => (e, f)))
                {
                    perimeter += (b - a).magnitude;
                    if (edge < 0)
                    {
                        Assert.That(Edges(outline).Min(e => DistanceToSegment((a + b) / 2, e.A, e.B)), Is.GreaterThan(1e-5f), "a cut is inside the pane");
                        continue;
                    }
                    framed += (b - a).magnitude;
                    var (p, q) = (outline[edge], outline[(edge + 1) % outline.Length]);
                    Assert.That(DistanceToSegment(a, p, q) + DistanceToSegment(b, p, q), Is.LessThan(1e-4f), "an edge of the frame is on the edge of the outline it names");
                }
                foreach (var (other, length) in s.touches)
                {
                    var them = shards[other];
                    if (them.gone) continue;
                    Assert.That(them.touches, Has.Member((s.number, length)), "seen from both sides, with the same length");
                    Assert.That(length, Is.EqualTo(Common(s.outline, them.outline)).Within(2e-3), $"the length of the cut that {s.number} (from {s.from}) and {other} (from {them.from}) share\n{string.Join(" ", s.outline.Zip(s.frame, (p, f) => $"({p.x:R}, {p.y:R}) {f}"))}\n{string.Join(" ", them.outline.Zip(them.frame, (p, f) => $"({p.x:R}, {p.y:R}) {f}"))}\n{string.Join(" ", s.touches)}");
                }
                if (first) Assert.That(framed + s.touches.Sum(t => t.length), Is.EqualTo(perimeter).Within(1e-4), $"shard {s.number} goes round with its frame and its cuts");
            }
            if (!first) return;
            for (var e = 0; e < outline.Length; e++)
            {
                var edge = e;
                var on = live.Sum(s => Edges(s.outline).Where((_, i) => s.frame[i] == edge).Sum(x => (x.B - x.A).magnitude));
                Assert.That(on, Is.EqualTo((outline[(e + 1) % outline.Length] - outline[e]).magnitude).Within(1e-4), "the frame, edge " + e);
            }
        }

        static bool Inside(Vector2[] ring, Vector2 p)
        {
            var inside = false;
            for (int i = 0, j = ring.Length - 1; i < ring.Length; j = i++)
                if ((ring[i].y > p.y) != (ring[j].y > p.y) && p.x < (ring[j].x - ring[i].x) * (p.y - ring[i].y) / (ring[j].y - ring[i].y) + ring[i].x) inside = !inside;
            return inside;
        }

        [UnityTest]
        public IEnumerator a_pane_breaks_around_the_blow()
        {
            foreach (var step in Compiled()) yield return step;
            var blow = new Vector2(0.5f, 0.6f);
            var pane = Break(Plain, blow, 1);
            var shards = Shards(pane);
            Assert.That(shards.Count, Is.InRange(30, 50), "about as many as squares of `size`");
            Assert.That(shards[0].point, Is.EqualTo(blow), "the blow is the first point");
            Assert.That(Inside(shards[0].outline, blow), "the first shard holds it");
            var near = shards.Where(s => (s.point - blow).magnitude < 0.2f).Average(s => s.area);
            var far = shards.Where(s => (s.point - blow).magnitude > 0.35f).Average(s => s.area);
            Assert.That(far, Is.GreaterThan(3 * near), "small near it, long far from it");
            Assert.That(shards[0].area, Is.LessThan(far / 2), "smaller where it is hit than far from it");
            Whole(pane, Plain, true);
        }

        [UnityTest]
        public IEnumerator the_shards_are_the_pane_side_by_side()
        {
            foreach (var step in Compiled()) yield return step;
            foreach (var (blow, seed) in new[] { (new Vector2(0.5f, 0.6f), 1UL), (new Vector2(0.3f, 0.9f), 2UL), (new Vector2(0.81f, 0.17f), 3UL) })
            {
                var pane = Break(Plain, blow, seed);
                Whole(pane, Plain, true);
                foreach (var s in Shards(pane))
                {
                    Assert.That(s.mesh.subMeshCount, Is.EqualTo(2), "the faces, then the sides");
                    Assert.That(s.mesh.normals.Zip(s.mesh.tangents, (n, t) => Mathf.Abs(Vector3.Dot(n, t))).Max(), Is.LessThan(1e-5f), "tangents along the faces");
                    var uv = s.mesh.uv;
                    var points = s.mesh.vertices;
                    Assert.That(Enumerable.Range(0, 2 * s.outline.Length).All(i => uv[i] == (Vector2)points[i]), "the picture of the pane, in metres, on both faces");
                }
            }
            var finer = Break(Plain, new Vector2(0.5f, 0.6f), 4, 0.1f);
            Assert.That(Shards(finer).Count, Is.InRange(120, 180));
            Whole(finer, Plain, true);
        }

        // 1,000 blows by chance: a cell is in two parts somewhere, and some shard holds the corner that goes in.
        [UnityTest]
        public IEnumerator a_pane_with_a_corner_that_goes_in_breaks()
        {
            foreach (var step in Compiled()) yield return step;
            var chance = new System.Random(653);
            var (twice, bent) = (0, 0);
            for (var i = 0; i < 1000; i++)
            {
                Vector2 blow;
                do blow = new Vector2((float)chance.NextDouble(), (float)chance.NextDouble() * 1.2f);
                while (!Inside(Shed, blow));
                var pane = Break(Shed, blow, (ulong)i);
                var shards = Shards(pane);
                var area = shards.Sum(s => s.area);
                Assert.That(area, Is.EqualTo(Math.Abs(Area(Shed))).Within(1e-5), $"blow {i} at {blow.x:R}, {blow.y:R}");
                Assert.That(shards.Sum(s => Volume(s.mesh)), Is.EqualTo(area * Thickness).Within(1e-3).Percent, $"blow {i}");
                if (shards.GroupBy(s => s.point).Any(g => g.Count() > 1)) twice++;
                foreach (var s in shards.Where(s => s.envelopes.Length > 1))
                {
                    bent++;
                    Assert.That(s.envelopes.Sum(Volume), Is.EqualTo(s.area * Thickness).Within(1e-3).Percent, "the envelopes of one that is not convex");
                }
                if (i % 50 == 0) Whole(pane, Shed, true);
                Forget(pane);
                panes.Clear();
            }
            Debug.Log($"of 1000 blows on the shed, {twice} have a cell in two parts, and {bent} shards are not convex");
            Assert.That(twice, Is.GreaterThan(0), "a cell in two parts, each a shard");
            Assert.That(bent, Is.GreaterThan(0), "a shard that holds the corner that goes in");
        }

        [UnityTest]
        public IEnumerator an_edge_of_the_frame_is_told_from_a_cut()
        {
            foreach (var step in Compiled()) yield return step;
            var pane = Break(Shed, new Vector2(0.5f, 0.75f), 7);
            Whole(pane, Shed, true);
            var shards = Shards(pane);
            Assert.That(shards.SelectMany(s => s.frame).Where(f => f >= 0).Distinct().OrderBy(f => f), Is.EqualTo(Enumerable.Range(0, Shed.Length)), "each edge of the outline, by its number as it was given");
            Assert.That(shards.Where(s => s.frame.Any(f => f >= 0)).Count(), Is.LessThan(shards.Count), "some touch no frame");
            foreach (var s in shards)
            {
                Assert.That(s.mesh.GetTriangles(1).Length, Is.EqualTo(6 * s.outline.Length), "a side for each edge, frame or cut");
                Assert.That(s.mesh.GetTriangles(0).Length, Is.EqualTo(6 * (s.outline.Length - 2)), "the faces, whose triangles are not edges");
            }
        }

        [UnityTest]
        public IEnumerator a_second_blow_leaves_the_hole_and_the_other_shards()
        {
            foreach (var step in Compiled()) yield return step;
            var blow = new Vector2(0.5f, 0.6f);
            var pane = Break(Plain, blow, 1);
            var before = Shards(pane);
            // The game lets fall what is near the blow.
            var hole = before.Where(s => s.number == 0 || (s.point - blow).magnitude < 0.18f).ToList();
            hole.ForEach(Fall);
            var fallen = hole.Sum(s => s.area);

            // Beside the hole: fallen shards are within its reach.
            var second = new Vector2(0.72f, 0.6f);
            var made = BreakAgain(pane, second, 2);
            var after = Shards(pane);
            Assert.That(made, Is.Not.Empty);
            Assert.That(after.Skip(before.Count).Select(s => s.number), Is.EqualTo(made.Select(s => s.number)), "the new ones after the others");
            var cut = made.Select(s => s.from).ToHashSet();
            foreach (var old in before)
            {
                var now = after[old.number];
                Assert.That(now.real, Is.SameAs(old.real));
                Assert.That(now.outline, Is.SameAs(old.outline));
                Assert.That(now.mesh, Is.SameAs(old.mesh), "the same mesh, not made again");
                if (hole.Contains(old))
                {
                    Assert.That(cut, Has.No.Member(old.number), "what is gone is not cut");
                    Assert.That(now.touches, Is.EqualTo(old.touches), "nor touched");
                }
                else if (cut.Contains(old.number)) Assert.That(now.gone, "a shard that is cut is gone");
                else Assert.That(now.gone, Is.False);
            }
            Assert.That(made.All(s => s.touches.All(t => !hole.Any(h => h.number == t.shard))), "nothing new touches the hole");
            Whole(pane, Plain, false, fallen);
            // An old edge now touches several small ones.
            var kept = after.Take(before.Count).Where(s => !s.gone).ToList();
            Assert.That(kept.Max(s => s.touches.Count(t => t.shard >= before.Count)), Is.GreaterThanOrEqualTo(2));
            foreach (var s in kept)
            {
                var wasCut = before[s.number].touches.Where(t => cut.Contains(t.shard)).Sum(t => t.length);
                var nowNew = s.touches.Where(t => t.shard >= before.Count).Sum(t => t.length);
                Assert.That(nowNew, Is.EqualTo(wasCut).Within(1e-4), $"shard {s.number} touches the pieces where it touched what was cut");
            }
        }

        // A game that lets nothing fall: blows at one place cut into crumbs, which are not cut again.
        [UnityTest]
        public IEnumerator blows_at_one_place_end_in_crumbs()
        {
            foreach (var step in Compiled()) yield return step;
            var blow = new Vector2(0.5f, 0.6f);
            foreach (var at in new[] { blow, new Vector2(0.02f, 0.02f) })
            {
                var pane = Break(Plain, blow, 1);
                for (ulong n = 2; n < 42; n++) BreakAgain(pane, at, n);
                var standing = Shards(pane).Count(s => !s.gone);
                Assert.That(standing, Is.LessThan(5000), $"{standing} shards at {at}");
            }
        }

        [UnityTest]
        public IEnumerator the_same_blow_gives_the_same_shards()
        {
            foreach (var step in Compiled()) yield return step;
            string Said(object pane) => string.Join("\n", Shards(pane).Select(s =>
                $"{s.number} {s.from} {s.gone} " + string.Join(" ", s.outline.Select(p => BitConverter.SingleToInt32Bits(p.x) + "," + BitConverter.SingleToInt32Bits(p.y)))
                + " | " + string.Join(" ", s.frame) + " | " + string.Join(" ", s.touches.Select(t => t.shard + ":" + BitConverter.SingleToInt32Bits(t.length)))
                + " | " + string.Join(" ", s.mesh.vertices.Select(v => v.GetHashCode())) + string.Join(" ", s.mesh.triangles)));
            var blow = new Vector2(0.37f, 0.52f);
            var (one, two) = (Break(Shed, blow, 11), Break(Shed, blow, 11));
            Assert.That(Said(two), Is.EqualTo(Said(one)), "to the bit");
            BreakAgain(one, new Vector2(0.7f, 0.3f), 12);
            BreakAgain(two, new Vector2(0.7f, 0.3f), 12);
            Assert.That(Said(two), Is.EqualTo(Said(one)), "and again after a second blow");
            Assert.That(Said(Break(Shed, blow, 12)), Is.Not.EqualTo(Said(Break(Shed, blow, 11))), "another number of chance, other shards");
        }

        [UnityTest]
        public IEnumerator a_blow_in_a_corner_or_on_the_edge()
        {
            foreach (var step in Compiled()) yield return step;
            foreach (var (outline, blow) in new[]
            {
                (Plain, new Vector2(0, 0)), (Plain, new Vector2(1, 1.2f)), (Plain, new Vector2(0.5f, 0)), (Plain, new Vector2(0, 0.83f)),
                (Shed, new Vector2(0.55f, 0.8f)), (Shed, new Vector2(0.275f, 0.95f)), (Shed, new Vector2(1, 0)),
            })
            {
                var pane = Break(outline, blow, 5);
                Whole(pane, outline, true);
                var at = Shards(pane).Where(s => Edges(s.outline).Any(e => DistanceToSegment(blow, e.A, e.B) < 1e-4f) || Inside(s.outline, blow)).ToList();
                Assert.That(at, Is.Not.Empty, $"a shard where it is hit, at {blow}");
                Assert.That(at.Max(s => s.area), Is.LessThan(Math.Abs(Area(outline)) / 30), $"small, at {blow}");
            }
        }

        // As a game uses it: an object for each shard, with its colliders.
        [UnityTest]
        public IEnumerator the_sample_breaks_a_pane()
        {
            foreach (var step in Compiled()) yield return step;
            var window = new GameObject("window");
            try
            {
                var pane = Break(Shed, new Vector2(0.52f, 0.7f), 3);
                Assert.That(Shards(pane).Count, Is.GreaterThan(20), "in shards");
                foreach (var s in Shards(pane))
                {
                    var shard = new GameObject("shard " + s.number);
                    shard.transform.SetParent(window.transform, false);
                    shard.AddComponent<MeshFilter>().sharedMesh = s.mesh;
                    shard.AddComponent<MeshRenderer>().sharedMaterials = new Material[2];
                    foreach (var envelope in s.envelopes)
                    {
                        var collider = shard.AddComponent<MeshCollider>();
                        collider.convex = true;
                        collider.sharedMesh = envelope;
                        Assert.That(collider.bounds.size.z, Is.EqualTo(Thickness).Within(1e-4f), "a collider is made");
                    }
                }
                var made = BreakAgain(pane, new Vector2(0.8f, 0.2f), 4);
                Assert.That(made.Count, Is.GreaterThan(made.Select(s => s.from).Distinct().Count()), "a second blow breaks again");
                Whole(pane, Shed, false);
            }
            finally
            {
                Object.DestroyImmediate(window);
            }
        }
    }
}
#endif
