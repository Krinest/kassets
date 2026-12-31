// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;

namespace Kassets
{
    // The convex form around a piece, for a collider. Unity takes 255 triangles at most, and one of 255 points,
    // which a build may hold, has 506: such a form is made simpler, and says so.
    //
    // Its points are some of those that it had: the four of a large tetrahedron, then the farthest one that is still
    // out of the form, again and again, as many as the triangles allow. So it is inside the one of before: a piece
    // that comes off is not pushed away by a neighbour that it would go into. Planes around it would hold every
    // point, but would go into the neighbours, and far out where two of them meet at a narrow angle.
    public sealed class Envelope
    {
        public const int MostOfUnity = 255;

        // Three numbers for each point, three corners for each triangle, in the space of Kassets, as those of PiecesFile.
        public float[] Points;
        public int[] Triangles;
        // How many triangles it had before it was made simpler, 0 when it is as it was.
        public int Before;
        // In metres, when it was made simpler: once each face is moved out by this much, it holds every point again.
        public double Beyond;

        // Whole numbers of 20 bits: the side that a point is on is then exact in 64 bits, so that the form is always
        // closed, whatever the points. A step is 2 millionths of its box at most: 2 thousandths of a mm on a metre.
        const int Steps = 1 << 20;

        struct Face
        {
            public int A, B, C;
        }

        // The form of these points and triangles, or a simpler one of as many triangles as is said at most, 4 at least.
        public static Envelope Of(float[] points, int[] triangles, int most = MostOfUnity) =>
            triangles.Length / 3 <= most ? new Envelope { Points = points, Triangles = triangles } : Simpler(points, triangles.Length / 3, most);

        static Envelope Simpler(float[] points, int before, int most)
        {
            if (most < 4) throw new ArgumentOutOfRangeException(nameof(most), most, "a closed form has 4 triangles at least");
            var count = points.Length / 3;
            var grid = new long[3 * count];
            var step = new double[3];
            for (var axis = 0; axis < 3; axis++)
            {
                double low = double.PositiveInfinity, high = double.NegativeInfinity;
                for (var i = axis; i < points.Length; i += 3)
                {
                    low = Math.Min(low, points[i]);
                    high = Math.Max(high, points[i]);
                }
                if (!(high > low)) throw Flat();
                // A power of two: the numbers of 32 bits that are coarser than it, far from the origin, are not rounded.
                step[axis] = 1;
                while (step[axis] * Steps < high - low) step[axis] *= 2;
                while (step[axis] / 2 * Steps >= high - low) step[axis] /= 2;
                for (var i = axis; i < points.Length; i += 3) grid[i] = (long)Math.Round((points[i] - low) / step[axis]);
            }
            var faces = First(grid, count);
            // A point more is two triangles more, or fewer.
            while (faces.Count + 2 <= most)
            {
                var farthest = Farthest(grid, step, count, faces, out _);
                if (farthest < 0) break;
                Add(grid, faces, farthest);
            }
            Farthest(grid, step, count, faces, out var beyond);

            var form = new Envelope { Before = before, Beyond = beyond, Triangles = new int[3 * faces.Count] };
            var kept = faces.SelectMany(f => new[] { f.A, f.B, f.C }).Distinct().OrderBy(p => p).ToList();
            var place = new Dictionary<int, int>();
            form.Points = new float[3 * kept.Count];
            for (var i = 0; i < kept.Count; i++)
            {
                place[kept[i]] = i;
                Array.Copy(points, 3 * kept[i], form.Points, 3 * i, 3);
            }
            for (var i = 0; i < faces.Count; i++)
            {
                form.Triangles[3 * i] = place[faces[i].A];
                form.Triangles[3 * i + 1] = place[faces[i].B];
                form.Triangles[3 * i + 2] = place[faces[i].C];
            }
            return form;
        }

        static Build.Error Flat() => new Build.Error("its envelope is flat, and cannot be made simpler");

        // A tetrahedron: the two ends along X, the point the farthest from their line, then from the plane of the three.
        static List<Face> First(long[] grid, int count)
        {
            int a = 0, b = 0;
            for (var p = 1; p < count; p++)
            {
                if (grid[3 * p] < grid[3 * a]) a = p;
                if (grid[3 * p] > grid[3 * b]) b = p;
            }
            var c = Largest(count, p =>
            {
                var (x, y, z) = Normal(grid, a, b, p);
                return (double)x * x + (double)y * y + (double)z * z;
            });
            var d = Largest(count, p => Math.Abs((double)Side(grid, new Face { A = a, B = b, C = c }, p)));
            var side = Side(grid, new Face { A = a, B = b, C = c }, d);
            if (side == 0) throw Flat();
            if (side > 0) (b, c) = (c, b);
            return new List<Face>
            {
                new Face { A = a, B = b, C = c }, new Face { A = a, B = d, C = b },
                new Face { A = b, B = d, C = c }, new Face { A = c, B = d, C = a },
            };
        }

        static int Largest(int count, Func<int, double> size)
        {
            var best = 0;
            var most = size(0);
            for (var p = 1; p < count; p++)
            {
                var its = size(p);
                if (its <= most) continue;
                best = p;
                most = its;
            }
            return best;
        }

        static (long X, long Y, long Z) Normal(long[] grid, int a, int b, int c)
        {
            long ux = grid[3 * b] - grid[3 * a], uy = grid[3 * b + 1] - grid[3 * a + 1], uz = grid[3 * b + 2] - grid[3 * a + 2];
            long vx = grid[3 * c] - grid[3 * a], vy = grid[3 * c + 1] - grid[3 * a + 1], vz = grid[3 * c + 2] - grid[3 * a + 2];
            return (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        }

        // Above 0 for a point outside of a face, 0 on its plane: 6 * 2^60 at most, which 64 bits hold.
        static long Side(long[] grid, Face face, int point)
        {
            var (x, y, z) = Normal(grid, face.A, face.B, face.C);
            return x * (grid[3 * point] - grid[3 * face.A]) + y * (grid[3 * point + 1] - grid[3 * face.A + 1]) + z * (grid[3 * point + 2] - grid[3 * face.A + 2]);
        }

        // The point the farthest out of a face, and how far in metres: -1 and 0 when none is out.
        static int Farthest(long[] grid, double[] step, int count, List<Face> faces, out double beyond)
        {
            var farthest = -1;
            beyond = 0;
            foreach (var face in faces)
            {
                var (x, y, z) = Normal(grid, face.A, face.B, face.C);
                // The steps are not the same on the three axes: what turns the side into metres, for this face.
                double nx = x / step[0], ny = y / step[1], nz = z / step[2];
                var metres = 1 / Math.Sqrt(nx * nx + ny * ny + nz * nz);
                for (var p = 0; p < count; p++)
                {
                    var side = x * (grid[3 * p] - grid[3 * face.A]) + y * (grid[3 * p + 1] - grid[3 * face.A + 1]) + z * (grid[3 * p + 2] - grid[3 * face.A + 2]);
                    if (side <= 0 || side * metres <= beyond) continue;
                    beyond = side * metres;
                    farthest = p;
                }
            }
            return farthest;
        }

        // The faces that the point is outside of go, and the sides that are left open are closed with it.
        static void Add(long[] grid, List<Face> faces, int point)
        {
            var open = new HashSet<(int, int)>();
            var seen = faces.Where(f => Side(grid, f, point) > 0).ToList();
            faces.RemoveAll(f => Side(grid, f, point) > 0);
            foreach (var f in seen)
                foreach (var (from, to) in new[] { (f.A, f.B), (f.B, f.C), (f.C, f.A) })
                    if (!open.Remove((to, from))) open.Add((from, to));
            // In an order of its own: the same file gives the same form everywhere.
            foreach (var (from, to) in open.OrderBy(side => side.Item1)) faces.Add(new Face { A = from, B = to, C = point });
        }
    }
}
