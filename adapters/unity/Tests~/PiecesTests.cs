// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;

namespace Kassets.Tests
{
    // The reading of the pieces of an output, on files that a small writer makes here from docs/pieces.md.
    public static class PiecesTests
    {
        // The tables, in the order of the file, and the bytes of a row of each.
        const int Parts = 0, Materials = 1, Pieces = 2, Runs = 3, Contacts = 4, Cracks = 5, Points = 6, Normals = 7, Places = 8, Triangles = 9,
            EnvelopePoints = 10, EnvelopeTriangles = 11, Texts = 12;
        static readonly int[] RowBytes = { 56, 8, 40, 24, 44, 24, 12, 12, 8, 12, 12, 12, 1 };
        const uint Outside = 0xFFFFFFFF, Thin = 0xFFFFFFFE, NotANumber = 0x7FC00000, Infinite = 0x7F800000;

        sealed class Writer
        {
            readonly List<byte>[] tables = RowBytes.Select(_ => new List<byte>()).ToArray();
            // Where what was not yet given to a piece, or to a part, begins.
            int runs, pieces, contacts;

            int Rows(int table) => tables[table].Count / RowBytes[table];

            // A double is a float of 32 bits in the file, anything else a whole number.
            void Add(int table, params object[] row)
            {
                foreach (var cell in row) tables[table].AddRange(BitConverter.GetBytes(cell is double d ? BitConverter.SingleToUInt32Bits((float)d) : Convert.ToUInt32(cell)));
                Check.Equal(0, tables[table].Count % RowBytes[table], "what is left of a row of the table " + table);
            }

            void Add(int table, double[] row) => Add(table, row.Cast<object>().ToArray());

            void Add(int table, int[] row) => Add(table, row.Cast<object>().ToArray());

            int[] Text(string text)
            {
                var bytes = System.Text.Encoding.UTF8.GetBytes(text);
                var range = new[] { tables[Texts].Count, bytes.Length };
                tables[Texts].AddRange(bytes);
                return range;
            }

            public void Material(string id) => Add(Materials, Text(id));

            // The place on the picture of a point is X and Z together, and Y.
            public void Run(IList<double[]> points, IList<double[]> normals, IList<int[]> triangles, int material, uint contact)
            {
                Add(Runs, Rows(Points), points.Count, Rows(Triangles), triangles.Count, material, contact);
                foreach (var p in points)
                {
                    Add(Points, p);
                    Add(Places, p[0] + p[2], p[1]);
                }
                foreach (var n in normals) Add(Normals, n);
                foreach (var t in triangles) Add(Triangles, t);
            }

            // Of the runs since the last one.
            public void Piece(double volume, double[] centre, IList<double[]> points, IList<int[]> triangles)
            {
                Add(Pieces, volume, centre[0], centre[1], centre[2], runs, Rows(Runs) - runs, Rows(EnvelopePoints), points.Count, Rows(EnvelopeTriangles), triangles.Count);
                foreach (var p in points) Add(EnvelopePoints, p);
                foreach (var t in triangles) Add(EnvelopeTriangles, t);
                runs = Rows(Runs);
            }

            public void Contact(int one, int other, double area, double[] centre, double[] way, params double[][] cracks)
            {
                Add(Contacts, one, other, area, centre[0], centre[1], centre[2], way[0], way[1], way[2], Rows(Cracks), cracks.Length);
                foreach (var crack in cracks) Add(Cracks, crack);
            }

            // Of the pieces and the contacts since the last one, made from one byte 32 times.
            public void Part(string id, uint from)
            {
                var text = Text(id);
                from *= 0x01010101;
                Add(Parts, text[0], text[1], pieces, Rows(Pieces) - pieces, contacts, Rows(Contacts) - contacts, from, from, from, from, from, from, from, from);
                (pieces, contacts) = (Rows(Pieces), Rows(Contacts));
            }

            public byte[] Bytes()
            {
                var file = new List<byte>(System.Text.Encoding.ASCII.GetBytes("KAPC"));
                void Whole(int number) => file.AddRange(BitConverter.GetBytes(number));
                var texts = tables[Texts].Count;
                while (tables[Texts].Count % 4 != 0) tables[Texts].Add(0);
                Whole(1);
                Whole(116 + tables.Sum(t => t.Count));
                var begin = 116;
                for (var table = 0; table < tables.Length; table++)
                {
                    Whole(begin);
                    Whole(table == Texts ? texts : Rows(table));
                    begin += tables[table].Count;
                }
                foreach (var table in tables) file.AddRange(table);
                return file.ToArray();
            }
        }

        // The six faces of a cube of 1 m, as they are seen from outside, and where each looks.
        static readonly double[][][] Faces =
        {
            new[] { new double[] { 0, 0, 0 }, new double[] { 0, 0, 1 }, new double[] { 0, 1, 1 }, new double[] { 0, 1, 0 } },
            new[] { new double[] { 1, 0, 0 }, new double[] { 1, 1, 0 }, new double[] { 1, 1, 1 }, new double[] { 1, 0, 1 } },
            new[] { new double[] { 0, 0, 0 }, new double[] { 1, 0, 0 }, new double[] { 1, 0, 1 }, new double[] { 0, 0, 1 } },
            new[] { new double[] { 0, 1, 0 }, new double[] { 0, 1, 1 }, new double[] { 1, 1, 1 }, new double[] { 1, 1, 0 } },
            new[] { new double[] { 0, 0, 0 }, new double[] { 0, 1, 0 }, new double[] { 1, 1, 0 }, new double[] { 1, 0, 0 } },
            new[] { new double[] { 0, 0, 1 }, new double[] { 1, 0, 1 }, new double[] { 1, 1, 1 }, new double[] { 0, 1, 1 } },
        };
        static readonly double[][] Ways =
        {
            new double[] { -1, 0, 0 }, new double[] { 1, 0, 0 }, new double[] { 0, -1, 0 },
            new double[] { 0, 1, 0 }, new double[] { 0, 0, -1 }, new double[] { 0, 0, 1 },
        };

        // Some faces of the cube that begins at x, as one run.
        static void Run(Writer writer, double x, int material, uint contact, params int[] faces)
        {
            var points = faces.SelectMany(f => Faces[f]).Select(p => new[] { x + p[0], p[1], p[2] }).ToList();
            var normals = faces.SelectMany(f => Enumerable.Repeat(Ways[f], 4)).ToList();
            var triangles = faces.SelectMany((_, i) => new[] { new[] { 4 * i, 4 * i + 1, 4 * i + 2 }, new[] { 4 * i, 4 * i + 2, 4 * i + 3 } }).ToList();
            writer.Run(points, normals, triangles, material, contact);
        }

        static void Cube(Writer writer, double x)
        {
            var points = Enumerable.Range(0, 8).Select(i => new[] { x + (i & 1), i >> 1 & 1, i >> 2 }).ToList();
            int Corner(double[] p) => (int)(p[0] + 2 * p[1] + 4 * p[2]);
            var triangles = Faces.SelectMany(f => new[] { new[] { f[0], f[1], f[2] }, new[] { f[0], f[2], f[3] } }).Select(t => t.Select(Corner).ToArray()).ToList();
            writer.Piece(1, new[] { x + 0.5, 0.5, 0.5 }, points, triangles);
        }

        // A crate in one piece at the root, then a wall of 2 x 1 x 1 m in two pieces, with moss on its top.
        static byte[] Yard()
        {
            var writer = new Writer();
            foreach (var id in new[] { "wall", "moss", "raw" }) writer.Material(id);
            Run(writer, 10, 0, Outside, 0, 1, 2, 3, 4, 5);
            Cube(writer, 10);
            writer.Part("", 0xAB);
            Run(writer, 0, 0, Outside, 0, 2, 4, 5);
            Run(writer, 0, 1, Outside, 3);
            Run(writer, 0, 2, 0, 1);
            Cube(writer, 0);
            Run(writer, 1, 0, Outside, 1, 2, 4, 5);
            Run(writer, 1, 1, Outside, 3);
            Run(writer, 1, 2, 0, 0);
            Cube(writer, 1);
            writer.Contact(1, 2, 1, new[] { 1, 0.5, 0.5 }, new double[] { 1, 0, 0 },
                new double[] { 1, 0, 0, 1, 1, 0 }, new double[] { 1, 1, 0, 1, 1, 1 }, new double[] { 1, 1, 1, 1, 0, 1 }, new double[] { 1, 0, 1, 1, 0, 0 });
            writer.Part("café wall", 1);
            return writer.Bytes();
        }

        // A cube in one piece, for a build that has one part to break.
        internal static byte[] Crate(string part, string material)
        {
            var writer = new Writer();
            writer.Material(material);
            Run(writer, 0, 0, Outside, 0, 1, 2, 3, 4, 5);
            Cube(writer, 0);
            writer.Part(part, 1);
            return writer.Bytes();
        }

        static PiecesFile Read(byte[] file) => PiecesFile.Read(file, "yard.pieces");

        // The file with one number changed, by its table, its row and its column.
        static byte[] With(byte[] file, int table, int row, int column, uint value)
        {
            var at = BitConverter.ToInt32(file, 12 + 8 * table) + row * RowBytes[table] + 4 * column;
            return At(file, at, value);
        }

        static byte[] At(byte[] file, int at, uint value)
        {
            var changed = (byte[])file.Clone();
            BitConverter.GetBytes(value).CopyTo(changed, at);
            return changed;
        }

        static void Refused(byte[] file, params string[] said)
        {
            string message = null;
            try
            {
                Read(file);
            }
            catch (Build.Error e)
            {
                message = e.Message;
            }
            Check.That(message != null, "the file was read, and not refused with: " + string.Join(", ", said));
            Check.That(message.StartsWith("yard.pieces: ") && said.All(message.Contains), "expected " + string.Join(", ", said) + ", got " + message);
        }

        // What a mesh is, by its triangles alone.

        static double[] Corner(float[] points, int point) => new double[] { points[3 * point], points[3 * point + 1], points[3 * point + 2] };

        static double[] Less(double[] a, double[] b) => new[] { a[0] - b[0], a[1] - b[1], a[2] - b[2] };

        static double[] Cross(double[] a, double[] b) => new[] { a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0] };

        static double Dot(double[] a, double[] b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

        // Twice its area, towards its outside.
        static double[] Out(float[] points, int[] triangles, int t)
        {
            var a = Corner(points, triangles[t]);
            return Cross(Less(Corner(points, triangles[t + 1]), a), Less(Corner(points, triangles[t + 2]), a));
        }

        static double Area(float[] points, int[] triangles) =>
            Enumerable.Range(0, triangles.Length / 3).Sum(t => Math.Sqrt(Dot(Out(points, triangles, 3 * t), Out(points, triangles, 3 * t)))) / 2;

        static double Volume(float[] points, int[] triangles) =>
            Enumerable.Range(0, triangles.Length / 3).Sum(t => Dot(Out(points, triangles, 3 * t), Corner(points, triangles[3 * t]))) / 6;

        // Each side of a triangle is that of another one, the other way, by the places of its ends.
        static void Closed(float[] points, int[] triangles, string what)
        {
            // With 0 added, -0 is written as 0.
            string Place(int corner) => string.Join(" ", Corner(points, triangles[corner]).Select(n => n + 0.0));
            var sides = new Dictionary<string, int>();
            for (var i = 0; i < triangles.Length; i++)
            {
                string from = Place(i), to = Place(i % 3 == 2 ? i - 2 : i + 1);
                sides[from + ">" + to] = sides.GetValueOrDefault(from + ">" + to) + 1;
                sides[to + ">" + from] = sides.GetValueOrDefault(to + ">" + from) - 1;
            }
            Check.Equal(0, sides.Count(s => s.Value != 0), what + ": the sides that are open");
        }

        // How far the points go out of the planes of the triangles, at the most.
        static double Beyond(float[] points, int[] triangles, float[] others)
        {
            var most = double.NegativeInfinity;
            for (var t = 0; t < triangles.Length; t += 3)
            {
                var way = Out(points, triangles, t);
                var length = Math.Sqrt(Dot(way, way));
                for (var p = 0; p < others.Length / 3; p++)
                    most = Math.Max(most, Dot(way, Less(Corner(others, p), Corner(points, triangles[t]))) / length);
            }
            return most;
        }

        static void Near(double expected, double got, double by, string what) =>
            Check.That(Math.Abs(expected - got) <= by, what + ": expected " + expected + ", got " + got);

        static string Said(IEnumerable<float> numbers) => string.Join(" ", numbers.Select(n => n.ToString(CultureInfo.InvariantCulture)));

        static int[] All(PiecesFile.Drawn drawn) => drawn.Groups.SelectMany(g => g.Triangles).ToArray();

        public static void the_file_is_read_back_as_it_was_made()
        {
            var file = Read(Yard());
            Check.Equal(",café wall", string.Join(",", file.Parts.Select(p => p.Id)), "the parts");
            Check.Equal("wall,moss,raw", string.Join(",", file.Materials), "the materials");
            var wall = file.Parts[1];
            Check.Equal(string.Concat(Enumerable.Repeat("01", 32)), wall.MadeFrom, "what the wall was made from");
            Check.Equal("1 2 0 1", string.Join(" ", wall.Pieces.First, wall.Pieces.Count, wall.Contacts.First, wall.Contacts.Count), "what is of the wall");
            var piece = file.Pieces[2];
            Check.Equal("1 1.5 0.5 0.5", Said(new[] { piece.Volume }.Concat(piece.Centre)), "the volume and the centre of a piece");
            Check.Equal("4 3 16 8 24 12", string.Join(" ", piece.Runs.First, piece.Runs.Count, piece.EnvelopePoints.First, piece.EnvelopePoints.Count,
                piece.EnvelopeTriangles.First, piece.EnvelopeTriangles.Count), "what is of a piece");
            var contact = file.Contacts[0];
            Check.Equal("1 2 1", string.Join(" ", contact.First, contact.Second, contact.Area), "a contact");
            Check.Equal("1 0.5 0.5 1 0 0", Said(contact.Centre.Concat(contact.Direction)), "where it is, and its direction");
            var runs = file.Runs.Skip(4).ToList();
            Check.Equal("0 1 2", string.Join(" ", runs.Select(r => r.Material)), "the materials of the runs of a piece");
            Check.Equal(PiecesFile.Outside + " " + PiecesFile.Outside + " 0", string.Join(" ", runs.Select(r => r.Contact)), "their contacts");
            var top = 3 * runs[1].Points.First;
            Check.Equal("1 1 0", Said(file.Points.Skip(top).Take(3)), "a point");
            Check.Equal("0 1 0", Said(file.Normals.Skip(top).Take(3)), "its normal");
            Check.Equal("1 1", Said(file.Places.Skip(top / 3 * 2).Take(2)), "its place on the picture");
            Check.Equal("0 1 2 0 2 3", string.Join(" ", file.Triangles.Skip(3 * runs[1].Triangles.First).Take(6)), "the triangles of a run");

            // One on the disk is the same one.
            var path = Path.Combine(Path.GetTempPath(), "kassets-pieces-" + Guid.NewGuid().ToString("N"));
            try
            {
                File.WriteAllBytes(path, Yard());
                Check.That(file.Points.SequenceEqual(PiecesFile.Read(path).Points), "the points of the file on the disk are others");
            }
            finally
            {
                File.Delete(path);
            }
        }

        // What is expected is what the scripts of broken/project say. It is made by Data~/make.sh.
        public static void pieces_that_kassets_made_are_read()
        {
            var folder = Path.Combine(BuildTests.Data(""), "broken", "build");
            Check.That(Directory.Exists(folder), folder + " is not there: KA=<kassets> make.sh broken makes it");
            var build = Build.Read(folder);
            Check.Equal("parts/wall,parts/wall~mirrored,yard", string.Join(",", build.Outputs.Where(o => o.Pieces != null).Select(o => o.Id).OrderBy(id => id, StringComparer.Ordinal)), "the outputs that have pieces");
            var yard = build.Outputs.Single(o => o.Id == "yard");
            Check.Equal("steps", string.Join(",", yard.NotBroken), "what could not be broken");
            Check.Equal("bench,post/column", string.Join(",", build.PiecesOf(yard).Parts.Select(p => p.Id).OrderBy(id => id, StringComparer.Ordinal)), "the parts of the yard that break");
            foreach (var output in build.Outputs.Where(o => o.Pieces != null))
            {
                var file = build.PiecesOf(output);
                foreach (var part in file.Parts)
                {
                    var what = output.Id + ", " + part.Id;
                    Check.Equal("concrete", output.Nodes.Single(n => n.Id == part.Id).Matter, what + ": its matter");
                    var volume = 0.0;
                    for (var number = 0; number < part.Pieces.Count; number++)
                    {
                        var one = file.MeshOf(part, new[] { number });
                        Closed(one.Points, All(one), what + ", the piece " + number);
                        var said = file.Pieces[part.Pieces.First + number].Volume;
                        Near(said, Volume(one.Points, All(one)), 1e-5, what + ", the volume of the piece " + number);
                        volume += said;
                        var envelope = file.EnvelopeOf(part, number);
                        Check.That(envelope.Triangles.Length / 3 <= Envelope.MostOfUnity, what + ": the form around the piece " + number + " has too many triangles");
                    }
                    var whole = file.MeshOf(part, Enumerable.Range(0, part.Pieces.Count));
                    Near(volume, Volume(whole.Points, All(whole)), 1e-4, what + ": the volume of all the pieces together");
                    // The sides of the boxes, as the scripts write them.
                    if (part.Id == "body") Near(2 * 1.5 * 0.2, volume, 1e-4, what + ": its volume");
                    if (part.Id == "bench") Near(1.2 * 0.4 * 0.5, volume, 1e-4, what + ": its volume");
                }
            }
        }

        public static void several_pieces_are_drawn_as_one_mesh()
        {
            var file = Read(Yard());
            var wall = file.Parts[1];
            var both = file.MeshOf(wall, new[] { 1, 0 });
            Closed(both.Points, All(both), "the two pieces");
            Near(2, Volume(both.Points, All(both)), 1e-6, "the volume of the wall");
            Near(10, Area(both.Points, All(both)), 1e-6, "the area of the wall, with nothing between the two");
            Check.Equal("0 1", string.Join(" ", both.Groups.Select(g => g.Material)), "what it wears");
            Check.Equal(40, both.Points.Length / 3, "its points, with none of what is left out");

            var one = file.MeshOf(wall, new[] { 1 });
            Closed(one.Points, All(one), "one piece");
            Near(1, Volume(one.Points, All(one)), 1e-6, "its volume");
            Near(6, Area(one.Points, All(one)), 1e-6, "its area, with the face of its contact");
            Check.Equal("0 1 2", string.Join(" ", one.Groups.Select(g => g.Material)), "what it wears, the inside too");
            Check.That(Enumerable.Range(0, one.Points.Length / 3).All(p => one.Points[3 * p] >= 1), "a point is of the other piece");

            foreach (var drawn in new[] { both, one, file.MeshOf(file.Parts[0], new[] { 0 }) })
            {
                var triangles = All(drawn);
                for (var t = 0; t < triangles.Length; t += 3)
                    Check.That(Dot(Out(drawn.Points, triangles, t), Corner(drawn.Normals, triangles[t])) > 0, "a triangle and its normal have not one side");
                for (var p = 0; p < drawn.Points.Length / 3; p++)
                    Check.That(drawn.Places[2 * p] == drawn.Points[3 * p] + drawn.Points[3 * p + 2] && drawn.Places[2 * p + 1] == drawn.Points[3 * p + 1], "a point has the place of another on the picture");
            }

            // What is too thin to be a contact closes the pieces, and is there whatever holds together.
            var thin = Read(With(With(Yard(), Runs, 3, 5, Thin), Runs, 6, 5, Thin));
            Near(12, Area(thin.MeshOf(wall, new[] { 0, 1 }).Points, All(thin.MeshOf(wall, new[] { 0, 1 }))), 1e-6, "the area with two thin faces");

            try
            {
                file.MeshOf(wall, new[] { 2 });
            }
            catch (ArgumentOutOfRangeException)
            {
                return;
            }
            throw new Exception("a piece that the wall has not was drawn");
        }

        // A crate of three boards in one part: two of them are one piece, with a face between them that is no contact, and
        // what the third touches has neither cracks nor triangles. The form around the first piece is short of what is drawn.
        public static void several_shapes_are_read_by_the_reader_of_today()
        {
            var writer = new Writer();
            foreach (var id in new[] { "oak", "pine" }) writer.Material(id);
            Run(writer, 0, 0, Outside, 0, 2, 3, 4, 5);
            Run(writer, 0, 0, Thin, 1);
            Run(writer, 1, 1, Outside, 0, 1, 2, 3, 4, 5);
            Cube(writer, 0);
            Run(writer, 2, 1, Outside, 0, 1, 2, 3, 4, 5);
            Cube(writer, 2);
            writer.Contact(0, 1, 1, new[] { 2, 0.5, 0.5 }, new double[] { 1, 0, 0 });
            writer.Part("crate", 1);

            var file = Read(writer.Bytes());
            var crate = file.Parts.Single();
            Check.Equal(2, crate.Pieces.Count, "its pieces");
            Check.Equal(0, file.Contacts.Single().Cracks.Count, "the cracks of what touches");
            Check.Equal(0, file.CracksOf(crate).Length, "the cracks of the crate");
            foreach (var (pieces, cubes) in new[] { (new[] { 0 }, 2), (new[] { 1 }, 1), (new[] { 0, 1 }, 3) })
            {
                // Nothing is left out of two that hold together, as nothing is cut between them.
                var drawn = file.MeshOf(crate, pieces);
                var what = "the pieces " + string.Join(" ", pieces);
                Closed(drawn.Points, All(drawn), what);
                Near(cubes, Volume(drawn.Points, All(drawn)), 1e-6, what + ": their volume");
                Near(6 * cubes, Area(drawn.Points, All(drawn)), 1e-6, what + ": their area");
            }
            Check.Equal("0 1", string.Join(" ", file.MeshOf(crate, new[] { 0 }).Groups.Select(g => g.Material)), "what the first one wears");
            Check.That(file.EnvelopeOf(crate, 0).Triangles.Length > 0, "the first one has no form around it");
        }

        public static void a_crack_is_known_before_a_piece_comes_off()
        {
            var file = Read(Yard());
            Check.Equal(0, file.CracksOf(file.Parts[0]).Length, "the cracks of what is in one piece");
            Check.Equal("1 0 0 1 1 0 1 1 0 1 1 1 1 1 1 1 0 1 1 0 1 1 0 0", Said(file.CracksOf(file.Parts[1])), "those of the wall, around its contact");
        }

        public static void a_file_with_another_first_word_is_refused()
        {
            Refused(At(Yard(), 0, 0), "KAPC");
            Refused(new byte[0], "KAPC");
            Refused(At(Yard(), 4, 2), "version 2", "reads version 1");
        }

        public static void a_file_of_pieces_that_is_cut_is_refused()
        {
            var file = Yard();
            for (var length = 0; length < file.Length; length++) Refused(file.Take(length).ToArray(), length < 4 ? "KAPC" : "it is cut");
            Refused(file.Concat(new byte[4]).ToArray(), "it says that it has " + file.Length + " bytes");
            // One whose head was mended, and not its tables.
            Refused(At(file.Take(file.Length - 4).ToArray(), 8, (uint)file.Length - 4), "the table of the texts", "past the end");
            Refused(At(file.Concat(new byte[4]).ToArray(), 8, (uint)file.Length + 4), "its tables end");
            Refused(At(file, 12 + 8 * Runs, 0), "the table of the runs begins at the byte 0");
            foreach (var table in Enumerable.Range(0, RowBytes.Length)) Refused(At(file, 16 + 8 * table, 0xFFFFFFFF), "4294967295 rows", "past the end");
        }

        public static void a_file_of_zeros_costs_nothing()
        {
            var path = Path.Combine(Path.GetTempPath(), "kassets-pieces-" + Guid.NewGuid().ToString("N"));
            try
            {
                using (var stream = File.Create(path)) stream.SetLength(1L << 31);
                foreach (var said in new[] { "KAPC", "larger than" })
                {
                    var before = GC.GetAllocatedBytesForCurrentThread();
                    var message = "it was read";
                    try
                    {
                        PiecesFile.Read(path);
                    }
                    catch (Build.Error e)
                    {
                        message = e.Message;
                    }
                    Check.That(message.StartsWith(path) && message.Contains(said), "expected " + said + ", got " + message);
                    Check.That(GC.GetAllocatedBytesForCurrentThread() - before < 1 << 20, "the reading of a file of zeros took memory");
                    // Then the same, that says what it is and how long.
                    using (var stream = File.OpenWrite(path)) stream.Write(At(At(Yard(), 8, 1U << 31), 16, 0xFFFFFFFF), 0, 116);
                }
            }
            finally
            {
                File.Delete(path);
            }
        }

        public static void a_range_out_of_its_table_is_refused()
        {
            var file = Yard();
            foreach (var (table, column) in new[] { (Parts, 0), (Parts, 2), (Parts, 4), (Materials, 0), (Pieces, 4), (Pieces, 6), (Pieces, 8), (Runs, 0), (Runs, 2), (Contacts, 9) })
            {
                Refused(With(file, table, 0, column, 0xFFFFFFFF), "the row 0 of the table");
                Refused(With(file, table, 0, column + 1, 0xFFFFFFFF), "the row 0 of the table");
                Refused(With(file, table, 0, column + 1, 0x7FFFFFFF), "the row 0 of the table");
            }
            Refused(With(file, Runs, 0, 4, 3), "its material is 3, and there are 3");
            Refused(With(file, Runs, 3, 5, 1), "its contact is 1, and there are 1");
        }

        // So what is made of a file is never larger than it is.
        public static void a_row_that_two_have_or_none_is_refused()
        {
            var file = Yard();
            Refused(With(file, Runs, 1, 0, 0), "begin at 0, and those before end at 24");
            Refused(With(file, Parts, 1, 5, 0), "the table of the contacts has 1 rows, and those from 0 on are of nothing");
            Refused(With(With(file, Materials, 1, 0, 0), Materials, 1, 1, 14), "take more than the texts");
        }

        public static void a_number_that_is_not_finite_is_refused()
        {
            var file = Yard();
            foreach (var (table, first, count) in new[] { (Pieces, 0, 4), (Contacts, 2, 7), (Cracks, 0, 6), (Points, 0, 3), (Normals, 0, 3), (Places, 0, 2), (EnvelopePoints, 0, 3) })
                for (var column = first; column < first + count; column++)
                    foreach (var number in new[] { NotANumber, Infinite, Infinite | 1U << 31 })
                        Refused(With(file, table, 0, column, number), "the row 0 of the table", "a number is not finite");
            Refused(With(file, Normals, 0, 0, 0), "its length is not 1");
            Refused(With(file, Contacts, 0, 6, 0), "the length of its direction is not 1");
        }

        public static void an_index_past_its_run_is_refused()
        {
            var file = Yard();
            Refused(With(file, Triangles, 0, 0, 24), "a corner is the point 24 of its run, which has 24");
            Refused(With(file, Triangles, 12, 2, 0xFFFFFFFF), "the row 12", "a corner is the point 4294967295 of its run, which has 16");
            Refused(With(file, EnvelopeTriangles, 0, 1, 8), "a corner is the point 8 of its envelope, which has 8");
        }

        public static void a_contact_of_a_piece_with_itself_is_refused()
        {
            var file = Yard();
            Refused(With(file, Contacts, 0, 1, 1), "it is of the piece 1 with itself");
            Refused(With(With(file, Contacts, 0, 0, 2), Contacts, 0, 1, 1), "the lower is to be the first");
            Refused(With(file, Contacts, 0, 0, 0), "those of its part \"café wall\" are from 1 to 2");
            Refused(With(file, Runs, 0, 5, 0), "it is of the piece 0, and its contact 0 is between two others");
        }

        // Whatever number of it is changed, a file is refused in a sentence, or can be used.
        public static void a_file_that_is_changed_is_refused_or_used()
        {
            var file = Yard();
            for (var at = 0; at < file.Length; at += 4)
                foreach (var value in new uint[] { 0, 1, 2, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF })
                {
                    PiecesFile read;
                    try
                    {
                        read = Read(At(file, at, value));
                    }
                    catch (Build.Error)
                    {
                        continue;
                    }
                    foreach (var part in read.Parts)
                    {
                        var numbers = Enumerable.Range(0, part.Pieces.Count).ToList();
                        read.MeshOf(part, numbers);
                        read.CracksOf(part);
                        foreach (var number in numbers) read.EnvelopeOf(part, number);
                    }
                }
        }

        // A form of 255 points, as round as a build may hold one: two ends, and 11 rings of 23.
        static (List<double[]> Points, List<int[]> Triangles) Ball(double radius)
        {
            const int rings = 11, sides = 23;
            var points = new List<double[]> { new[] { 0, radius, 0 } };
            for (var ring = 1; ring <= rings; ring++)
                for (var side = 0; side < sides; side++)
                {
                    double down = Math.PI * ring / (rings + 1), around = 2 * Math.PI * side / sides;
                    points.Add(new[] { radius * Math.Sin(down) * Math.Cos(around), radius * Math.Cos(down), radius * Math.Sin(down) * Math.Sin(around) });
                }
            points.Add(new[] { 0, -radius, 0 });
            int On(int ring, int side) => 1 + ring * sides + side % sides;
            var triangles = new List<int[]>();
            for (var side = 0; side < sides; side++)
            {
                triangles.Add(new[] { 0, On(0, side + 1), On(0, side) });
                for (var ring = 0; ring + 1 < rings; ring++)
                {
                    triangles.Add(new[] { On(ring, side), On(ring, side + 1), On(ring + 1, side + 1) });
                    triangles.Add(new[] { On(ring, side), On(ring + 1, side + 1), On(ring + 1, side) });
                }
                triangles.Add(new[] { points.Count - 1, On(rings - 1, side), On(rings - 1, side + 1) });
            }
            return (points, triangles);
        }

        // Inside the count, closed, convex, and as far from what it was as it says.
        static void Simpler(Envelope form, int before, float[] points, double most, string what)
        {
            Check.Equal(before, form.Before, what + ": the triangles that it had");
            Check.That(form.Triangles.Length / 3 <= Envelope.MostOfUnity, what + ": it still has " + form.Triangles.Length / 3 + " triangles");
            Closed(form.Points, form.Triangles, what);
            Check.That(Beyond(form.Points, form.Triangles, form.Points) < 1e-6, what + ": it is not convex");
            Near(Beyond(form.Points, form.Triangles, points), form.Beyond, 5e-6, what + ": how far a point is out of it");
            Check.That(form.Beyond > 0 && form.Beyond < most, what + ": a point is " + form.Beyond + " m out of it, " + most + " at most was expected");
        }

        public static void an_envelope_of_a_ball_is_made_simpler()
        {
            var writer = new Writer();
            var (points, triangles) = Ball(0.5);
            writer.Material("brass");
            writer.Run(points, points.Select(p => p.Select(x => x / 0.5).ToArray()).ToList(), triangles, 0, Outside);
            writer.Piece(0.5, new double[] { 0, 0, 0 }, points, triangles);
            writer.Part("", 1);
            var file = Read(writer.Bytes());
            Closed(file.EnvelopePoints, file.EnvelopeTriangles, "the envelope of the file");
            var form = file.EnvelopeOf(file.Parts[0], 0);
            Simpler(form, 506, file.Points, 0.02, "a ball of 1 m");
            Near(Volume(file.Points, file.Triangles), Volume(form.Points, form.Triangles), 0.05, "its volume");

            // With no such limit, it is that of the file.
            var whole = file.EnvelopeOf(file.Parts[0], 0, 506);
            Check.Equal(0, whole.Before, "what it was, when it is not made simpler");
            Check.That(whole.Triangles.SequenceEqual(file.EnvelopeTriangles), "it is not that of the file");
        }

        // 256 points, one more than an envelope of a build has: given by itself.
        public static void an_envelope_of_a_thin_column_is_made_simpler()
        {
            const int sides = 128;
            var points = new List<float>();
            for (var end = 0; end < 2; end++)
                for (var side = 0; side < sides; side++)
                    points.AddRange(new[] { (float)(0.02 * Math.Cos(2 * Math.PI * side / sides)), 3f * end, (float)(0.02 * Math.Sin(2 * Math.PI * side / sides)) });
            var triangles = new List<int>();
            for (var side = 0; side < sides; side++)
            {
                var next = (side + 1) % sides;
                triangles.AddRange(new[] { side, sides + side, sides + next, side, sides + next, next });
                if (side > 0 && next > 0) triangles.AddRange(new[] { 0, side, next, sides, sides + next, sides + side });
            }
            Closed(points.ToArray(), triangles.ToArray(), "the column");
            Check.That(Volume(points.ToArray(), triangles.ToArray()) > 0, "the column of the test has its inside outside");
            Simpler(Envelope.Of(points.ToArray(), triangles.ToArray()), 508, points.ToArray(), 0.00003, "a column of 4 cm");
        }

        public static void an_envelope_that_unity_takes_is_as_it_was()
        {
            var file = Read(Yard());
            var form = file.EnvelopeOf(file.Parts[1], 1);
            Check.Equal("0 0", form.Before + " " + form.Beyond, "it is not said to be simpler");
            Check.That(form.Points.SequenceEqual(file.EnvelopePoints.Skip(48)) && form.Triangles.SequenceEqual(file.EnvelopeTriangles.Skip(72)), "it is another one");
            // Asked for fewer, it is one of 4 triangles, which says how far it is.
            var least = file.EnvelopeOf(file.Parts[1], 1, 5);
            Check.Equal("12 4", least.Before + " " + least.Triangles.Length / 3, "the triangles, before and now");
            Closed(least.Points, least.Triangles, "the least one");
            Near(Beyond(least.Points, least.Triangles, form.Points), least.Beyond, 1e-6, "how far a corner is out of it");
        }
    }
}
