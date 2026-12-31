// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using Kassets;
using UnityEngine;

// The tube that HangingRope draws along its points, with the picture where the mesh at rest has it. It knows nothing of what moves
// the rope: to draw it in another way, change this file.
sealed class RopeTube
{
    public readonly Mesh mesh;

    readonly float width;
    readonly int sides;
    RopePicture picture;
    // For each point, the way from it to the first corner of its ring.
    readonly Vector3[] across;
    readonly Vector3[] corners, normals;
    readonly Vector4[] tangents;
    // The ring, for a rope that is 2 wide.
    readonly Vector2[] circle;

    // Nothing is made at an image after this: the numbers are changed in place.
    public RopeTube(string name, float width, float[] metres, int sides, RopePicture picture)
    {
        (this.width, this.sides, this.picture) = (width, sides, picture);
        var count = metres.Length;
        // The last corner of a ring is at the place of the first one, for the picture to end there. Then the discs of the two ends.
        var all = count * (sides + 1) + 2 * sides;
        across = new Vector3[count];
        (corners, normals, tangents) = (new Vector3[all], new Vector3[all], new Vector4[all]);
        circle = new Vector2[sides + 1];
        for (var s = 0; s <= sides; s++) circle[s] = new Vector2(Mathf.Cos(2 * Mathf.PI * (s % sides) / sides), Mathf.Sin(2 * Mathf.PI * (s % sides) / sides));

        var places = new Vector2[all];
        for (var i = 0; i < count; i++)
            for (var s = 0; s <= sides; s++) places[i * (sides + 1) + s] = picture.start + picture.aTurn * ((float)s / sides) + picture.aMetre * metres[i];
        for (var s = 0; s < 2 * sides; s++) places[count * (sides + 1) + s] = picture.start + circle[s % sides] * (width / 2 * picture.aMetre.magnitude);
        var triangles = new List<int>();
        for (var i = 0; i < count - 1; i++)
            for (var s = 0; s < sides; s++)
            {
                var corner = i * (sides + 1) + s;
                triangles.AddRange(new[] { corner, corner + 1, corner + sides + 1, corner + 1, corner + sides + 2, corner + sides + 1 });
            }
        for (var s = 1; s < sides - 1; s++)
        {
            var disc = count * (sides + 1);
            triangles.AddRange(new[] { disc, disc + s + 1, disc + s, disc + sides, disc + sides + s, disc + sides + s + 1 });
        }
        mesh = new Mesh { name = name };
        mesh.MarkDynamic();
        mesh.SetVertices(corners);
        mesh.SetUVs(0, places);
        mesh.SetTriangles(triangles, 0);
    }

    // The picture of a tube that starts at that point of this one.
    public RopePicture PictureFrom(int point)
    {
        var from = picture;
        from.side = across[point];
        return from;
    }

    // The points are in the space of the object, as many as there were metres.
    public void Draw(Vector3[] points)
    {
        var way = Vector3.zero;
        for (var i = 0; i < points.Length; i++)
        {
            // The mean way of the two bits around the point. A rope that is folded flat has none: that of the one before.
            var into = i == 0 ? Vector3.zero : (points[i] - points[i - 1]).normalized;
            var mean = (into + (i == points.Length - 1 ? Vector3.zero : (points[i + 1] - points[i]).normalized)).normalized;
            if (mean != Vector3.zero) way = mean;
            // Each ring is turned as little as can be from the one before, and the first one from what it was.
            var turned = i == 0 ? picture.side : across[i - 1];
            turned -= way * Vector3.Dot(turned, way);
            across[i] = turned.sqrMagnitude > 1e-10f ? turned.normalized : RopePicture.Across(way);
            var other = Vector3.Cross(way, across[i]);
            var ring = i * (sides + 1);
            for (var s = 0; s <= sides; s++)
            {
                var outward = across[i] * circle[s].x + other * circle[s].y;
                corners[ring + s] = points[i] + outward * (width / 2);
                normals[ring + s] = outward;
                Vector4 along = Vector3.Cross(way, outward) * (picture.aTurn.x < 0 ? -1 : 1);
                along.w = picture.aTurn.x < 0 == picture.aMetre.y < 0 ? 1 : -1;
                tangents[ring + s] = along;
            }
            if (i > 0 && i < points.Length - 1) continue;
            // The disc of an end.
            var disc = points.Length * (sides + 1) + (i == 0 ? 0 : sides);
            for (var s = 0; s < sides; s++)
            {
                corners[disc + s] = corners[ring + s];
                normals[disc + s] = i == 0 ? -way : way;
                Vector4 along = across[i];
                along.w = 1;
                tangents[disc + s] = along;
            }
        }
        picture.side = across[0];
        mesh.SetVertices(corners);
        mesh.SetNormals(normals);
        mesh.SetTangents(tangents);
        mesh.RecalculateBounds();
    }
}

// How a picture lies on a rope: where it starts on the first ring, and how far it goes for a whole turn and for a metre.
struct RopePicture
{
    public Vector2 start, aTurn, aMetre;
    // The side of the rope where it starts.
    public Vector3 side;

    // As on the mesh at rest, by one triangle between its first two rings. The build says nothing of it, so it is read there: when
    // Unity does not let it be read, the picture is laid in metres.
    public static RopePicture Of(RopeOfOutput rope, Mesh rest)
    {
        var picture = new RopePicture { aTurn = new Vector2(Mathf.PI * rope.width, 0), aMetre = new Vector2(0, 1) };
        if (rest == null || !rest.isReadable) return picture;
        var (places, uvs, outs, triangles) = (rest.vertices, rest.uv, rest.normals, rest.triangles);
        if (uvs.Length == 0 || outs.Length == 0) return picture;
        var way = rope.line[1] - rope.line[0];
        var step = way.magnitude;
        way /= step;
        var (right, up) = (Across(way), Vector3.Cross(way, Across(way)));

        // Which ring a corner of the side is on, 0 or 1, and -1 for one of an end or of the rest of the rope.
        int RingOf(int corner)
        {
            var place = places[corner] - rope.line[0];
            var along = Vector3.Dot(place, way);
            if (Mathf.Abs(Vector3.Dot(outs[corner], way)) > 0.7f || along < -step / 2 || along > 1.5f * step || (place - way * along).magnitude > rope.width) return -1;
            return along < step / 2 ? 0 : 1;
        }
        float AngleOf(int corner)
        {
            var place = places[corner] - rope.line[RingOf(corner)];
            return Mathf.Rad2Deg * Mathf.Atan2(Vector3.Dot(place, up), Vector3.Dot(place, right));
        }
        for (var t = 0; t < triangles.Length; t++)
        {
            // Two corners on one ring, and the third on the other.
            var (a, b, c) = (triangles[t], triangles[t - t % 3 + (t + 1) % 3], triangles[t - t % 3 + (t + 2) % 3]);
            var (one, two, three) = (RingOf(a), RingOf(b), RingOf(c));
            if (one < 0 || three < 0 || one != two || one == three) continue;
            picture.aTurn = (uvs[b] - uvs[a]) * (360 / Mathf.DeltaAngle(AngleOf(a), AngleOf(b)));
            picture.aMetre = (uvs[c] - uvs[a] - picture.aTurn * (Mathf.DeltaAngle(AngleOf(a), AngleOf(c)) / 360)) / ((three - one) * rope.metres[1]);
            // It starts where nothing of the picture is before: its seam, when it has one.
            var least = float.PositiveInfinity;
            for (var i = 0; i < places.Length; i++)
            {
                if (RingOf(i) != 0 || Vector2.Dot(uvs[i], picture.aTurn) >= least) continue;
                (least, picture.start, picture.side) = (Vector2.Dot(uvs[i], picture.aTurn), uvs[i], places[i] - rope.line[0]);
            }
            break;
        }
        return picture;
    }

    // Any way across another one.
    public static Vector3 Across(Vector3 way) => Vector3.Cross(Mathf.Abs(way.y) < 0.9f ? Vector3.up : Vector3.right, way).normalized;
}
