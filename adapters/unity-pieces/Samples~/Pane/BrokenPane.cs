// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using UnityEngine;

// How a game breaks a pane of glass where it is hit. Kassets cannot: it breaks before the game runs, and does not know
// where the blow falls. Copy it, and change it.
//
// Which part is the pane, the game knows by its matter, and not by a name: of `GetComponent<HasPieces>().pieces.matters`, the
// one whose `matter` is "glass", or the word of the script. Its `path` finds the object.
//
// The shards are on rays and rings around the blow, small near it and long far from it: each shard is the part of the
// pane nearer to its point than to any other point, which is the outline cut by the half plane of each other point.
// What falls, what stays in the frame, the sound and the crumbs are for the game: by `gone`, `frame` and `touches`.
//
// The pane is in the plane XY of its object, its faces at z = -thickness / 2 and +thickness / 2. A second blow cuts
// again only the shards within `size` of it, but for the crumbs: the others keep their meshes, their numbers and their
// places.
//
// It allocates as it goes: lists for the points and the pieces of each blow, and for each shard its arrays and its
// meshes. Each mesh made here is the game's to destroy with its shard.
public static class BrokenPane
{
    // What the game keeps of a pane between two blows.
    public sealed class Pane
    {
        // As it was given. A shard's `frame` names its edges: outline[i] to outline[i + 1].
        public Vector2[] outline;
        public float thickness, size;
        // shards[i].number is i: a shard keeps its place in it, even once gone.
        public List<Shard> shards = new List<Shard>();
    }

    public sealed class Shard
    {
        public int number;
        // The shard that a later blow cut into this one, which is then gone; -1 for those of the first blow.
        public int from = -1;
        // The game says when it falls. A blow that cuts it again says so too. A shard that is gone is neither cut nor
        // touched again: what touched it is left as it was.
        public bool gone;
        // The point of the rays and rings that it is the nearest to.
        public Vector2 point;
        // Counterclockwise, in the plane of the pane, in metres.
        public Vector2[] outline;
        // For each edge, outline[i] to outline[i + 1]: the edge of the pane's outline it lies on, or -1 for a cut
        // between two shards. The triangles of the mesh have other edges, which are none of these.
        public int[] frame;
        // The shards on the other side of its cuts, and how long the cut they share is, by shard number.
        public List<Touch> touches = new List<Touch>();
        // Two sub-meshes: both faces, then the sides. Flat normals; the picture of the pane laid in metres across the
        // faces, and along the outline on the sides.
        public Mesh mesh;
        // Convex meshes for MeshColliders: the mesh itself for a convex shard; for one that is not, which holds a
        // corner of the outline that goes in, the prism of each triangle of its face.
        public Mesh[] envelopes;
    }

    public struct Touch
    {
        public int shard;
        public float length;
    }

    // On a line nearer than 0.01 mm, a corner is on it: nothing thinner is cut off.
    const float Tiny = 1e-5f;
    // A bit of less than 1 mm² is left out, as dust: the pane loses it.
    const float Dust = 1e-6f;
    // A shard of less than a tenth of the size each way is a crumb: no blow cuts it again, or blows at one place would
    // make more and more of them. The game lets it fall, or leaves it.
    const float Crumb = 0.01f;
    // How far each point is off its ring and its ray, in parts of their spacing.
    const double Off = 0.15;
    // Ring k of R is at reach * (k / R) ^ Power: small shards near the blow, long ones far from it.
    const double Power = 1.5;

    // `outline` is any simple polygon, either way round, with corners that go in, and no hole. The same arguments give
    // the same shards.
    public static Pane Break(Vector2[] outline, float thickness, Vector2 blow, float size, ulong seed)
    {
        var area = SignedArea(outline);
        if (outline.Length < 3 || Mathf.Abs(area) < Dust) throw new ArgumentException("an outline that has an area", nameof(outline));
        if (thickness <= 0 || size <= 0) throw new ArgumentException("a thickness and a size above 0");
        var pane = new Pane { outline = outline, thickness = thickness, size = size };
        var n = outline.Length;
        var whole = new Piece();
        // The edges of the frame keep their numbers in the outline as it was given.
        for (var i = 0; i < n; i++)
        {
            if (area > 0) whole.Add(outline[i], Frame(i));
            else whole.Add(outline[n - 1 - i], Frame((2 * n - 2 - i) % n));
        }
        var points = Star(blow, Farthest(blow, whole.points), Wanted(Mathf.Abs(area), size), p => Inside(whole.points, p), seed);
        var made = new List<Made>();
        for (var p = 0; p < points.Count; p++)
            foreach (var piece in Cells(whole, points, p))
                made.Add(new Made { shard = Add(pane, piece, points[p], -1), piece = piece, point = p });
        Touches(pane, made, new HashSet<int>());
        foreach (var m in made) MeshOf(m.shard, thickness);
        return pane;
    }

    // A second blow, or more: the shards that are not gone and come within `size` of it are cut again around it, each
    // inside its own outline, but for crumbs. Gives the shards it made; those it cut are gone.
    public static List<Shard> BreakAgain(Pane pane, Vector2 blow, ulong seed)
    {
        var hit = new List<Shard>();
        var crumb = Crumb * pane.size * pane.size;
        foreach (var shard in pane.shards)
            if (!shard.gone && SignedArea(shard.outline) >= crumb && Distance(shard.outline, blow) <= pane.size) hit.Add(shard);
        if (hit.Count == 0) return new List<Shard>();
        var area = 0f;
        var reach = 0f;
        foreach (var shard in hit)
        {
            area += SignedArea(shard.outline);
            reach = Mathf.Max(reach, Farthest(blow, shard.outline));
        }
        var points = Star(blow, reach, Wanted(area, pane.size), p => hit.Exists(s => Inside(s.outline, p)), seed);
        var made = new List<Made>();
        foreach (var shard in hit)
        {
            var old = new Piece();
            for (var i = 0; i < shard.outline.Length; i++) old.Add(shard.outline[i], shard.frame[i] >= 0 ? Frame(shard.frame[i]) : Cut);
            for (var p = 0; p < points.Count; p++)
                foreach (var piece in Cells(old, points, p))
                    made.Add(new Made { shard = Add(pane, piece, points[p], shard.number), piece = piece, point = p });
        }
        var cut = new HashSet<int>();
        foreach (var shard in hit) cut.Add(shard.number);
        Touches(pane, made, cut);
        foreach (var m in made) MeshOf(m.shard, pane.thickness);
        foreach (var shard in hit) shard.gone = true;
        return made.ConvertAll(m => m.shard);
    }

    // The label of an edge while it is made: the number of the other point for a cut made now, Cut for a cut of before,
    // and below that an edge of the frame.
    const int Cut = -1;
    static int Frame(int edge) => -2 - edge;

    sealed class Piece
    {
        public readonly List<Vector2> points = new List<Vector2>();
        // labels[i] is that of the edge from points[i] to the next.
        public readonly List<int> labels = new List<int>();

        public void Add(Vector2 point, int label)
        {
            points.Add(point);
            labels.Add(label);
        }
    }

    sealed class Made
    {
        public Shard shard;
        public Piece piece;
        public int point;
    }

    static int Wanted(float area, float size) => Mathf.Max(1, Mathf.RoundToInt(area / (size * size)));

    // The blow, then rays and rings around it, the same rays from a ring to the next, each point a little off its ring
    // and its ray. The fewest rays, by fours, that put `wanted` points inside; the chance starts again from the seed
    // for each count tried.
    static List<Vector2> Star(Vector2 blow, float reach, int wanted, Predicate<Vector2> inside, ulong seed)
    {
        for (var rays = 4; ; rays += 4)
        {
            var chance = new Chance(seed);
            var rings = (rays + 7) / 8;
            var turn = chance.Next() * 2 * Math.PI / rays;
            var points = new List<Vector2> { blow };
            for (var k = 1; k <= rings; k++)
                for (var j = 0; j < rays; j++)
                {
                    var radius = reach * Math.Pow((k + Off * chance.Between()) / rings, Power);
                    var angle = turn + (j + Off * chance.Between()) * 2 * Math.PI / rays;
                    var point = blow + new Vector2((float)(radius * Math.Cos(angle)), (float)(radius * Math.Sin(angle)));
                    if (inside(point)) points.Add(point);
                }
            if (points.Count >= wanted) return points;
        }
    }

    // The part of `region` nearer to points[p] than to the others, in one piece or several when the region has a corner
    // that goes in. The points are taken from the nearest: one more than twice as far as the farthest corner left
    // cuts nothing, nor do those after it.
    static List<Piece> Cells(Piece region, List<Vector2> points, int p)
    {
        var order = new List<int>();
        for (var q = 0; q < points.Count; q++)
            if (q != p) order.Add(q);
        var here = points[p];
        order.Sort((a, b) =>
        {
            var by = (points[a] - here).sqrMagnitude.CompareTo((points[b] - here).sqrMagnitude);
            return by != 0 ? by : a.CompareTo(b);
        });
        var pieces = new List<Piece> { region };
        foreach (var q in order)
        {
            var far = 0f;
            foreach (var piece in pieces) far = Mathf.Max(far, Farthest(here, piece.points));
            if ((points[q] - here).magnitude / 2 > far + Tiny) break;
            var next = new List<Piece>();
            foreach (var piece in pieces) next.AddRange(Split(piece, here, points[q], q));
            pieces = next;
            if (pieces.Count == 0) break;
        }
        return pieces;
    }

    // What of `piece` is on the side of p of the line half way between p and q, in as many pieces as it falls in. The
    // edges keep their labels; those along the line take `label`.
    static List<Piece> Split(Piece piece, Vector2 p, Vector2 q, int label)
    {
        var normal = (q - p).normalized;
        var middle = (p + q) / 2;
        var n = piece.points.Count;
        var side = new float[n];
        var outside = new bool[n];
        var any = false;
        var all = true;
        for (var i = 0; i < n; i++)
        {
            side[i] = Vector2.Dot(piece.points[i] - middle, normal);
            outside[i] = side[i] > Tiny;
            any |= outside[i];
            all &= outside[i];
        }
        if (!any) return new List<Piece> { piece };
        if (all) return new List<Piece>();

        // Where the outline crosses the line, and how far along it: going that way, what is kept is on the left.
        var along = new Vector2(-normal.y, normal.x);
        var crossing = new Vector2[n];
        var leaves = new List<int>();
        var comes = new List<int>();
        for (var i = 0; i < n; i++)
        {
            var j = (i + 1) % n;
            if (outside[i] == outside[j]) continue;
            var t = Mathf.Clamp01(side[i] / (side[i] - side[j]));
            crossing[i] = Vector2.Lerp(piece.points[i], piece.points[j], t);
            (outside[j] ? leaves : comes).Add(i);
        }
        // Along the line, inside the piece, each stretch goes from where the outline leaves to where it comes back.
        leaves.Sort((a, b) => Vector2.Dot(crossing[a], along).CompareTo(Vector2.Dot(crossing[b], along)));
        comes.Sort((a, b) => Vector2.Dot(crossing[a], along).CompareTo(Vector2.Dot(crossing[b], along)));
        var back = new Dictionary<int, int>();
        for (var k = 0; k < leaves.Count; k++) back[leaves[k]] = comes[k];

        var rings = new List<Piece>();
        var done = new HashSet<int>();
        foreach (var start in comes)
        {
            if (done.Contains(start)) continue;
            var ring = new Piece();
            var edge = start;
            do
            {
                done.Add(edge);
                ring.Add(crossing[edge], piece.labels[edge]);
                var i = (edge + 1) % n;
                while (!outside[(i + 1) % n])
                {
                    ring.Add(piece.points[i], piece.labels[i]);
                    i = (i + 1) % n;
                }
                ring.Add(piece.points[i], piece.labels[i]);
                ring.Add(crossing[i], label);
                edge = back[i];
            } while (edge != start);
            Keep(ring, rings);
        }
        return rings;
    }

    // A ring without the corners that are not: two closer than Tiny are one, a spike goes, and a corner on a straight
    // edge goes when both sides are the same edge. Where it touches itself it is two shards. Dust is left out.
    static void Keep(Piece ring, List<Piece> into)
    {
        for (var changed = true; changed && ring.points.Count >= 3;)
        {
            changed = false;
            for (var i = 0; i < ring.points.Count && ring.points.Count >= 3; i++)
            {
                var n = ring.points.Count;
                var h = (i + n - 1) % n;
                var a = ring.points[h];
                var b = ring.points[i];
                var c = ring.points[(i + 1) % n];
                var ac = c - a;
                var straight = ac.magnitude < Tiny || Mathf.Abs(Cross(ac, b - a)) < Tiny * ac.magnitude;
                // The edge that ends at the corner that goes takes the place of both.
                if ((b - a).magnitude < Tiny) h = i;
                else if (!straight || Vector2.Dot(b - a, c - b) >= 0 && ring.labels[h] != ring.labels[i]) continue;
                ring.points.RemoveAt(i);
                ring.labels[(i + n - 1) % n] = ring.labels[h];
                ring.labels.RemoveAt(i);
                changed = true;
            }
        }
        var count = ring.points.Count;
        for (var i = 0; i < count; i++)
            for (var j = i + 2; j < count; j++)
            {
                if (i == 0 && j == count - 1) continue;
                if ((ring.points[i] - ring.points[j]).magnitude >= Tiny) continue;
                var first = new Piece();
                var second = new Piece();
                for (var k = 0; k < count; k++) (k >= i && k < j ? first : second).Add(ring.points[k], ring.labels[k]);
                Keep(first, into);
                Keep(second, into);
                return;
            }
        if (count >= 3 && SignedArea(ring.points) >= Dust) into.Add(ring);
    }

    static Shard Add(Pane pane, Piece piece, Vector2 point, int from)
    {
        var shard = new Shard { number = pane.shards.Count, from = from, point = point, outline = piece.points.ToArray(), frame = new int[piece.points.Count] };
        for (var i = 0; i < shard.frame.Length; i++) shard.frame[i] = piece.labels[i] <= -2 ? -2 - piece.labels[i] : -1;
        pane.shards.Add(shard);
        return shard;
    }

    // What touches what, by the cuts they share. Between two shards of one old one, or of the pane, it is the line
    // between their two points; between two old ones, or a new one and an old neighbour, the cut that was there. The
    // neighbours that are not cut lose those that are, and touch their pieces.
    static void Touches(Pane pane, List<Made> made, HashSet<int> cut)
    {
        var byPoint = new Dictionary<(int, int), List<Made>>();
        var byFrom = new Dictionary<int, List<Made>>();
        foreach (var m in made)
        {
            var key = (m.shard.from, m.point);
            if (!byPoint.TryGetValue(key, out var list)) byPoint[key] = list = new List<Made>();
            list.Add(m);
            if (!byFrom.TryGetValue(m.shard.from, out list)) byFrom[m.shard.from] = list = new List<Made>();
            list.Add(m);
        }
        // Each pair is measured once, from the side of the new shard of the lower number, and given to both.
        var lengths = new Dictionary<(int, int), float>();
        void Count(Made a, int wanted, Shard b, List<int> theirs, int other)
        {
            var length = Shared(a.shard.outline, a.piece.labels, wanted, b.outline, theirs, other);
            if (length > 0) lengths[(a.shard.number, b.number)] = length;
        }
        foreach (var a in made)
        {
            var labels = new HashSet<int>(a.piece.labels);
            foreach (var q in labels)
                if (q >= 0 && byPoint.TryGetValue((a.shard.from, q), out var others))
                    foreach (var b in others)
                        if (a.shard.number < b.shard.number) Count(a, q, b.shard, b.piece.labels, a.point);
            if (!labels.Contains(Cut)) continue;
            foreach (var touch in pane.shards[a.shard.from].touches)
            {
                var old = pane.shards[touch.shard];
                if (cut.Contains(old.number))
                {
                    // One that was cut into dust alone has made nothing.
                    if (!byFrom.TryGetValue(old.number, out var pieces)) continue;
                    foreach (var b in pieces)
                        if (a.shard.number < b.shard.number) Count(a, Cut, b.shard, b.piece.labels, Cut);
                }
                else if (!old.gone) Count(a, Cut, old, Labels(old), Cut);
            }
        }
        foreach (var shard in pane.shards)
            if (!shard.gone && !cut.Contains(shard.number)) shard.touches.RemoveAll(t => cut.Contains(t.shard));
        foreach (var pair in lengths)
        {
            pane.shards[pair.Key.Item1].touches.Add(new Touch { shard = pair.Key.Item2, length = pair.Value });
            pane.shards[pair.Key.Item2].touches.Add(new Touch { shard = pair.Key.Item1, length = pair.Value });
        }
        foreach (var shard in pane.shards)
            if (!shard.gone && !cut.Contains(shard.number)) shard.touches.Sort((x, y) => x.shard.CompareTo(y.shard));
    }

    static List<int> Labels(Shard shard)
    {
        var labels = new List<int>();
        foreach (var edge in shard.frame) labels.Add(edge >= 0 ? Frame(edge) : Cut);
        return labels;
    }

    // How long the edges of a labelled `wanted` and those of b labelled `other` lie on one another. Two shards go round
    // the cut they share in opposite ways.
    static float Shared(Vector2[] a, List<int> ours, int wanted, Vector2[] b, List<int> theirs, int other)
    {
        var length = 0f;
        for (var i = 0; i < a.Length; i++)
        {
            if (ours[i] != wanted) continue;
            var a0 = a[i];
            var way = a[(i + 1) % a.Length] - a0;
            var size = way.magnitude;
            if (size < Tiny) continue;
            way /= size;
            for (var j = 0; j < b.Length; j++)
            {
                if (theirs[j] != other) continue;
                var b0 = b[j] - a0;
                var b1 = b[(j + 1) % b.Length] - a0;
                if (Mathf.Abs(Cross(way, b0)) > Tiny || Mathf.Abs(Cross(way, b1)) > Tiny) continue;
                var from = Vector2.Dot(b1, way);
                var to = Vector2.Dot(b0, way);
                if (to <= from) continue;
                length += Mathf.Max(0, Mathf.Min(size, to) - Mathf.Max(0, from));
            }
        }
        return length;
    }

    // Made at the end, for the mesh alone: the triangles of the face, both faces, then a quad for each edge.
    static void MeshOf(Shard shard, float thickness)
    {
        var corners = shard.outline;
        var n = corners.Length;
        var h = thickness / 2;
        var points = new Vector3[6 * n];
        var normals = new Vector3[6 * n];
        var tangents = new Vector4[6 * n];
        var places = new Vector2[6 * n];
        for (var i = 0; i < n; i++)
        {
            var c = corners[i];
            // The face at -h looks to -z; for the picture to go the same way on both, its tangent is turned over.
            (points[i], normals[i], tangents[i], places[i]) = (new Vector3(c.x, c.y, -h), Vector3.back, new Vector4(1, 0, 0, -1), c);
            (points[n + i], normals[n + i], tangents[n + i], places[n + i]) = (new Vector3(c.x, c.y, h), Vector3.forward, new Vector4(1, 0, 0, 1), c);
        }
        var face = Triangles(corners);
        var faces = new List<int>(2 * face.Count);
        for (var t = 0; t < face.Count; t += 3)
        {
            // Unity draws the side where the corners go clockwise.
            faces.Add(face[t]);
            faces.Add(face[t + 2]);
            faces.Add(face[t + 1]);
            faces.Add(n + face[t]);
            faces.Add(n + face[t + 1]);
            faces.Add(n + face[t + 2]);
        }
        var sides = new int[6 * n];
        var run = 0f;
        for (var i = 0; i < n; i++)
        {
            var a = corners[i];
            var b = corners[(i + 1) % n];
            var length = (b - a).magnitude;
            var way = (b - a) / length;
            var outward = new Vector3(way.y, -way.x, 0);
            var k = 2 * n + 4 * i;
            points[k] = new Vector3(a.x, a.y, -h);
            points[k + 1] = new Vector3(b.x, b.y, -h);
            points[k + 2] = new Vector3(b.x, b.y, h);
            points[k + 3] = new Vector3(a.x, a.y, h);
            places[k] = new Vector2(run, 0);
            places[k + 1] = new Vector2(run + length, 0);
            places[k + 2] = new Vector2(run + length, thickness);
            places[k + 3] = new Vector2(run, thickness);
            for (var c = k; c < k + 4; c++) (normals[c], tangents[c]) = (outward, new Vector4(way.x, way.y, 0, 1));
            run += length;
            Array.Copy(new[] { k, k + 2, k + 3, k, k + 1, k + 2 }, 0, sides, 6 * i, 6);
        }
        var mesh = new Mesh { name = "shard " + shard.number, vertices = points, normals = normals, tangents = tangents, uv = places, subMeshCount = 2 };
        mesh.SetTriangles(faces, 0);
        mesh.SetTriangles(sides, 1);
        shard.mesh = mesh;

        if (Convex(corners))
        {
            shard.envelopes = new[] { mesh };
            return;
        }
        shard.envelopes = new Mesh[face.Count / 3];
        for (var t = 0; t < face.Count; t += 3) shard.envelopes[t / 3] = Prism(corners[face[t]], corners[face[t + 1]], corners[face[t + 2]], h);
    }

    static Mesh Prism(Vector2 a, Vector2 b, Vector2 c, float h)
    {
        var mesh = new Mesh { name = "envelope" };
        mesh.vertices = new[] { new Vector3(a.x, a.y, -h), new Vector3(b.x, b.y, -h), new Vector3(c.x, c.y, -h), new Vector3(a.x, a.y, h), new Vector3(b.x, b.y, h), new Vector3(c.x, c.y, h) };
        mesh.triangles = new[] { 0, 2, 1, 3, 4, 5, 0, 4, 3, 0, 1, 4, 1, 5, 4, 1, 2, 5, 2, 3, 5, 2, 0, 3 };
        return mesh;
    }

    // The face in triangles, by cutting off ears: corners counterclockwise.
    static List<int> Triangles(Vector2[] corners)
    {
        var left = new List<int>();
        for (var i = 0; i < corners.Length; i++) left.Add(i);
        var triangles = new List<int>(3 * (corners.Length - 2));
        while (left.Count > 3)
        {
            var ear = -1;
            // When none is an ear, as with corners on a straight edge, the one that turns most goes.
            var most = 0;
            var best = float.NegativeInfinity;
            for (var i = 0; i < left.Count && ear < 0; i++)
            {
                var (a, b, c) = (corners[left[(i + left.Count - 1) % left.Count]], corners[left[i]], corners[left[(i + 1) % left.Count]]);
                var turn = Cross(b - a, c - b);
                if (turn > best) (best, most) = (turn, i);
                if (turn <= 0) continue;
                var empty = true;
                foreach (var o in left)
                {
                    var p = corners[o];
                    if (p == a || p == b || p == c) continue;
                    if (Cross(b - a, p - a) > 0 && Cross(c - b, p - b) > 0 && Cross(a - c, p - c) > 0) empty = false;
                }
                if (empty) ear = i;
            }
            if (ear < 0) ear = most;
            triangles.Add(left[(ear + left.Count - 1) % left.Count]);
            triangles.Add(left[ear]);
            triangles.Add(left[(ear + 1) % left.Count]);
            left.RemoveAt(ear);
        }
        triangles.AddRange(left);
        return triangles;
    }

    static bool Convex(Vector2[] corners)
    {
        for (var i = 0; i < corners.Length; i++)
        {
            var (a, b, c) = (corners[(i + corners.Length - 1) % corners.Length], corners[i], corners[(i + 1) % corners.Length]);
            if (Cross(b - a, c - b) < -Tiny * Tiny) return false;
        }
        return true;
    }

    static float Cross(Vector2 a, Vector2 b) => a.x * b.y - a.y * b.x;

    // Above 0 when counterclockwise.
    static float SignedArea(IReadOnlyList<Vector2> ring)
    {
        var twice = 0.0;
        for (var i = 0; i < ring.Count; i++) twice += Cross(ring[i], ring[(i + 1) % ring.Count]);
        return (float)(twice / 2);
    }

    static float Farthest(Vector2 from, IReadOnlyList<Vector2> corners)
    {
        var far = 0f;
        foreach (var c in corners) far = Mathf.Max(far, (c - from).magnitude);
        return far;
    }

    static bool Inside(IReadOnlyList<Vector2> ring, Vector2 p)
    {
        var inside = false;
        for (int i = 0, j = ring.Count - 1; i < ring.Count; j = i++)
        {
            var (a, b) = (ring[i], ring[j]);
            if ((a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x) inside = !inside;
        }
        return inside;
    }

    static float Distance(Vector2[] ring, Vector2 p)
    {
        if (Inside(ring, p)) return 0;
        var near = float.PositiveInfinity;
        for (var i = 0; i < ring.Length; i++)
        {
            var (a, b) = (ring[i], ring[(i + 1) % ring.Length]);
            var t = Mathf.Clamp01(Vector2.Dot(p - a, b - a) / (b - a).sqrMagnitude);
            near = Mathf.Min(near, (a + t * (b - a) - p).magnitude);
        }
        return near;
    }

    // A number of chance that is the same on every machine (SplitMix64), and not that of Unity. Math.Cos and Math.Sin
    // of the system are used after it: their last bit may differ from one to another.
    struct Chance
    {
        ulong state;

        public Chance(ulong seed) => state = seed;

        // In [0, 1).
        public double Next()
        {
            state += 0x9E3779B97F4A7C15UL;
            var z = state;
            z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9UL;
            z = (z ^ (z >> 27)) * 0x94D049BB133111EBUL;
            return ((z ^ (z >> 31)) >> 11) * (1.0 / (1UL << 53));
        }

        // In [-1, 1).
        public double Between() => 2 * Next() - 1;
    }
}
