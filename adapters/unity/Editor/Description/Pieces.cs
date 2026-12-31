// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;

namespace Kassets
{
    // The pieces of what is broken in one output, pieces/<name>.pieces of a build, version 1 (docs/pieces.md).
    // It is a file from elsewhere: whatever is wrong in it is said in one sentence, as a Build.Error that names
    // it, and nothing of it is used.
    //
    // All that is given here is in the space of Kassets: metres, right-handed, Y up, the corners of a triangle
    // anticlockwise as seen from outside, V up from the bottom of the picture. The importer of Unity turns the
    // FBX by itself, and nothing turns this. Whoever makes a mesh of Unity of it is to do so, once:
    // - a point, a normal, a centre and a direction [x, y, z] become (-x, y, z), as the places of the nodes;
    // - the corners a, b, c of a triangle become a, c, b, that mirror having put its other side outside;
    // - the places on the picture stay.
    public sealed class PiecesFile
    {
        public const int Version = 1;
        // What the parts of one output may take together while they are broken.
        public const int MaxBytes = 1 << 30;
        public const int MaxEnvelopePoints = 255;
        // The contact of a run that is of none: on the outside, or inside and too thin, or between two bits of a piece.
        public const int Outside = -1, Thin = -2;

        // The rows of a table that belong to one row of another.
        public struct Rows
        {
            public int First, Count;

            public int End => First + Count;
        }

        public sealed class Part
        {
            // That of its node in the description, empty for the root.
            public string Id;
            public Rows Pieces, Contacts;
            // What the pieces come from, a SHA-256: while it is the same, so are the numbers of the pieces and of the contacts.
            public string MadeFrom;
        }

        public sealed class Piece
        {
            public float Volume;
            public float[] Centre;
            public Rows Runs, EnvelopePoints, EnvelopeTriangles;
        }

        public sealed class Run
        {
            public Rows Points, Triangles;
            // A row of the materials, and one of the contacts, Outside or Thin.
            public int Material, Contact;
        }

        public sealed class Contact
        {
            // Two rows of the pieces, the lower first. The direction goes from the first to the second.
            public int First, Second;
            public float Area;
            public float[] Centre, Direction;
            public Rows Cracks;
        }

        // What a refusal calls it.
        public string Name;
        public Part[] Parts;
        // The id of each material, one of those of index.json.
        public string[] Materials;
        public Piece[] Pieces;
        public Run[] Runs;
        public Contact[] Contacts;
        // Three numbers for each row, six for a crack, from a point to another, and two for a place on the picture.
        public float[] Cracks, Points, Normals, Places, EnvelopePoints;
        // Three corners for each row, from the first point of their run, or of their envelope.
        public int[] Triangles, EnvelopeTriangles;

        // Some pieces of a part as one mesh, in the space of the node of the part.
        public sealed class Drawn
        {
            public float[] Points, Normals, Places;
            // In the order of the materials of the file, those that nothing wears left out.
            public List<Group> Groups = new List<Group>();
        }

        public sealed class Group
        {
            public int Material;
            // Three corners for each triangle, from the first point of the mesh.
            public int[] Triangles;
        }

        // The number of a piece is that in its part, from 0, which is what a game notes. What is between two of
        // the pieces is left out: of all of them, what is left is the outside, and what is inside and no contact.
        public Drawn MeshOf(Part part, IEnumerable<int> pieces)
        {
            var held = new bool[part.Pieces.Count];
            foreach (var number in pieces) held[Checked(number, held.Length)] = true;
            var runs = new List<Run>();
            for (var number = 0; number < held.Length; number++)
            {
                if (!held[number]) continue;
                var piece = Pieces[part.Pieces.First + number];
                for (var r = piece.Runs.First; r < piece.Runs.End; r++)
                {
                    var contact = Runs[r].Contact < 0 ? null : Contacts[Runs[r].Contact];
                    if (contact == null || !held[contact.First - part.Pieces.First] || !held[contact.Second - part.Pieces.First]) runs.Add(Runs[r]);
                }
            }
            var count = runs.Sum(r => r.Points.Count);
            var drawn = new Drawn { Points = new float[3 * count], Normals = new float[3 * count], Places = new float[2 * count] };
            var groups = new SortedDictionary<int, List<int>>();
            var before = 0;
            foreach (var run in runs)
            {
                Array.Copy(Points, 3 * run.Points.First, drawn.Points, 3 * before, 3 * run.Points.Count);
                Array.Copy(Normals, 3 * run.Points.First, drawn.Normals, 3 * before, 3 * run.Points.Count);
                Array.Copy(Places, 2 * run.Points.First, drawn.Places, 2 * before, 2 * run.Points.Count);
                if (!groups.TryGetValue(run.Material, out var corners)) groups[run.Material] = corners = new List<int>();
                for (var i = 3 * run.Triangles.First; i < 3 * run.Triangles.End; i++) corners.Add(before + Triangles[i]);
                before += run.Points.Count;
            }
            foreach (var pair in groups) drawn.Groups.Add(new Group { Material = pair.Key, Triangles = pair.Value.ToArray() });
            return drawn;
        }

        // The convex form around a piece, by its number in its part, made simpler when it has more triangles than
        // the most that is taken: it says so (Envelope.cs).
        public Envelope EnvelopeOf(Part part, int number, int most = Envelope.MostOfUnity)
        {
            var piece = Pieces[part.Pieces.First + Checked(number, part.Pieces.Count)];
            var points = new float[3 * piece.EnvelopePoints.Count];
            var triangles = new int[3 * piece.EnvelopeTriangles.Count];
            Array.Copy(EnvelopePoints, 3 * piece.EnvelopePoints.First, points, 0, points.Length);
            Array.Copy(EnvelopeTriangles, 3 * piece.EnvelopeTriangles.First, triangles, 0, triangles.Length);
            try
            {
                return Envelope.Of(points, triangles, most);
            }
            catch (Build.Error e)
            {
                throw new Build.Error(Name + ": the piece " + number + " of the part \"" + part.Id + "\": " + e.Message);
            }
        }

        // The lines to draw on a part before anything comes off, six numbers for each, from a point to another.
        // Those of one contact are Contacts[part.Contacts.First + number].Cracks.
        public float[] CracksOf(Part part)
        {
            var count = 0;
            for (var c = part.Contacts.First; c < part.Contacts.End; c++) count += Contacts[c].Cracks.Count;
            var cracks = new float[6 * count];
            // The cracks are in the order of the contacts, and those of a part follow each other.
            if (count > 0) Array.Copy(Cracks, 6 * Contacts[part.Contacts.First].Cracks.First, cracks, 0, cracks.Length);
            return cracks;
        }

        static int Checked(int number, int count) =>
            number >= 0 && number < count ? number : throw new ArgumentOutOfRangeException(nameof(number), number, "the part has " + count + " pieces, from 0");

        // The head alone is read first: a file that is another thing costs nothing, whatever its size.
        public static PiecesFile Read(string path)
        {
            if (!File.Exists(path)) throw new Build.Error(path + " is not there");
            using (var stream = File.OpenRead(path))
            {
                var length = stream.Length;
                var head = new byte[(int)Math.Min(length, HeadBytes)];
                Fill(stream, head, 0, path);
                CheckHead(head, length, path);
                var bytes = new byte[(int)length];
                Array.Copy(head, bytes, head.Length);
                Fill(stream, bytes, head.Length, path);
                return Read(bytes, path);
            }
        }

        static void Fill(Stream stream, byte[] bytes, int from, string name)
        {
            while (from < bytes.Length)
            {
                var read = stream.Read(bytes, from, bytes.Length - from);
                if (read == 0) throw new Build.Error(name + ": it was cut while it was read");
                from += read;
            }
        }

        // The name is what a refusal calls the file.
        public static PiecesFile Read(byte[] bytes, string name)
        {
            CheckHead(bytes, bytes.Length, name);
            return new Reader(bytes, name).All();
        }

        const int HeadBytes = 116;

        // The tables, in the order of the file: the bytes of a row, and what a refusal calls them.
        const int OfParts = 0, OfMaterials = 1, OfPieces = 2, OfRuns = 3, OfContacts = 4, OfCracks = 5, OfPoints = 6, OfNormals = 7, OfPlaces = 8,
            OfTriangles = 9, OfEnvelopePoints = 10, OfEnvelopeTriangles = 11, OfTexts = 12;
        static readonly int[] RowBytes = { 56, 8, 40, 24, 44, 24, 12, 12, 8, 12, 12, 12, 1 };
        static readonly string[] TableNames = { "parts", "materials", "pieces", "runs", "contacts", "cracks", "points", "normals", "places on the picture",
            "triangles", "points of the envelopes", "triangles of the envelopes", "texts" };

        // The tables fill the file, one after the other: once this is so, no size that the file says is more than its own.
        static void CheckHead(byte[] head, long length, string name)
        {
            if (length < 4 || head[0] != 'K' || head[1] != 'A' || head[2] != 'P' || head[3] != 'C')
                throw new Build.Error(name + ": it does not begin with KAPC, so it is no file of pieces");
            if (length < HeadBytes) throw new Build.Error(name + ": it is cut: it has " + length + " bytes, and its head alone takes " + HeadBytes);
            var version = WholeAt(head, 4);
            if (version != Version)
                throw new Build.Error(name + ": version " + version + " of the pieces, this package reads version " + Version + ". Update the package, or Kassets");
            if (length > MaxBytes) throw new Build.Error(name + ": it is larger than " + (MaxBytes >> 20) + " MB, which no output of Kassets takes");
            var said = WholeAt(head, 8);
            if (said != length) throw new Build.Error(name + ": it says that it has " + said + " bytes, and it has " + length + (said > length ? ": it is cut" : ""));
            long end = HeadBytes;
            for (var table = 0; table < RowBytes.Length; table++)
            {
                long begin = WholeAt(head, 12 + 8 * table), rows = WholeAt(head, 16 + 8 * table);
                if (begin != end) throw new Build.Error(name + ": the table of the " + TableNames[table] + " begins at the byte " + begin + ", and what is before it ends at " + end);
                end = begin + rows * RowBytes[table];
                if (end > length) throw new Build.Error(name + ": the table of the " + TableNames[table] + " has " + rows + " rows, and goes past the end of the file");
            }
            if ((end + 3) / 4 * 4 != length) throw new Build.Error(name + ": its tables end at the byte " + end + ", and it has " + length);
        }

        static uint WholeAt(byte[] bytes, int at) => bytes[at] | (uint)bytes[at + 1] << 8 | (uint)bytes[at + 2] << 16 | (uint)bytes[at + 3] << 24;

        // The tables of a file whose head is right.
        sealed class Reader
        {
            readonly byte[] bytes;
            readonly string name;
            readonly int[] begins = new int[RowBytes.Length], rows = new int[RowBytes.Length];
            // For each table, the row where the next range of it is to begin.
            readonly int[] next = new int[RowBytes.Length];
            long texts;

            public Reader(byte[] bytes, string name)
            {
                this.bytes = bytes;
                this.name = name;
                for (var table = 0; table < RowBytes.Length; table++)
                {
                    begins[table] = (int)WholeAt(bytes, 12 + 8 * table);
                    rows[table] = (int)WholeAt(bytes, 16 + 8 * table);
                }
            }

            public PiecesFile All()
            {
                foreach (var table in new[] { OfNormals, OfPlaces })
                    if (rows[table] != rows[OfPoints])
                        throw Fail("it has " + rows[OfPoints] + " points and " + rows[table] + " " + TableNames[table] + ": one is needed for each point");
                var file = new PiecesFile
                {
                    Name = name,
                    Parts = new Part[rows[OfParts]],
                    Materials = new string[rows[OfMaterials]],
                    Pieces = new Piece[rows[OfPieces]],
                    Runs = new Run[rows[OfRuns]],
                    Contacts = new Contact[rows[OfContacts]],
                };
                ReadParts(file);
                CheckNoneLeft(OfPieces, OfContacts);
                ReadPieces(file);
                CheckNoneLeft(OfRuns, OfEnvelopePoints, OfEnvelopeTriangles);
                ReadContacts(file);
                CheckNoneLeft(OfCracks);
                ReadRuns(file);
                CheckNoneLeft(OfPoints, OfTriangles);
                file.Cracks = Numbers(OfCracks);
                file.Points = Numbers(OfPoints);
                file.Normals = Numbers(OfNormals);
                for (var i = 0; i < rows[OfNormals]; i++)
                    CheckLength(file.Normals[3 * i], file.Normals[3 * i + 1], file.Normals[3 * i + 2], OfNormals, i, "its length");
                file.Places = Numbers(OfPlaces);
                file.EnvelopePoints = Numbers(OfEnvelopePoints);
                file.Triangles = Corners(OfTriangles, file.Runs.Select(r => r.Triangles), file.Runs.Select(r => r.Points.Count), "run");
                file.EnvelopeTriangles = Corners(OfEnvelopeTriangles, file.Pieces.Select(p => p.EnvelopeTriangles), file.Pieces.Select(p => p.EnvelopePoints.Count), "envelope");
                return file;
            }

            void ReadParts(PiecesFile file)
            {
                var ids = new HashSet<string>(StringComparer.Ordinal);
                for (var i = 0; i < file.Parts.Length; i++)
                {
                    var part = new Part { Id = Text(OfParts, i), Pieces = Range(OfParts, i, 2, OfPieces), Contacts = Range(OfParts, i, 4, OfContacts) };
                    var hash = new StringBuilder(64);
                    for (var b = 0; b < 32; b++) hash.Append(bytes[At(OfParts, i, 6) + b].ToString("x2", CultureInfo.InvariantCulture));
                    part.MadeFrom = hash.ToString();
                    if (!ids.Add(part.Id)) throw Fail("the part \"" + part.Id + "\" is given twice");
                    file.Parts[i] = part;
                }
                ids.Clear();
                for (var i = 0; i < file.Materials.Length; i++)
                    if (!ids.Add(file.Materials[i] = Text(OfMaterials, i))) throw Fail("the material \"" + file.Materials[i] + "\" is given twice");
            }

            void ReadPieces(PiecesFile file)
            {
                for (var i = 0; i < file.Pieces.Length; i++)
                {
                    var piece = file.Pieces[i] = new Piece
                    {
                        Volume = Number(OfPieces, i, 0),
                        Centre = Three(OfPieces, i, 1),
                        Runs = Range(OfPieces, i, 4, OfRuns),
                        EnvelopePoints = Range(OfPieces, i, 6, OfEnvelopePoints),
                        EnvelopeTriangles = Range(OfPieces, i, 8, OfEnvelopeTriangles),
                    };
                    if (piece.Volume < 0) throw Wrong(OfPieces, i, "its volume is below 0");
                    if (piece.EnvelopePoints.Count > MaxEnvelopePoints)
                        throw Wrong(OfPieces, i, "its envelope has " + piece.EnvelopePoints.Count + " points, " + MaxEnvelopePoints + " is the most");
                }
            }

            void ReadContacts(PiecesFile file)
            {
                foreach (var part in file.Parts)
                    for (var i = part.Contacts.First; i < part.Contacts.End; i++)
                    {
                        uint first = Whole(OfContacts, i, 0), second = Whole(OfContacts, i, 1);
                        if (first == second) throw Wrong(OfContacts, i, "it is of the piece " + first + " with itself");
                        if (first > second) throw Wrong(OfContacts, i, "its pieces are " + first + " and " + second + ", and the lower is to be the first");
                        if (first < part.Pieces.First || second >= part.Pieces.End)
                            throw Wrong(OfContacts, i, "its pieces are " + first + " and " + second + ", and those of its part \"" + part.Id + "\" are " + Said(part.Pieces));
                        var contact = file.Contacts[i] = new Contact
                        {
                            First = (int)first,
                            Second = (int)second,
                            Area = Number(OfContacts, i, 2),
                            Centre = Three(OfContacts, i, 3),
                            Direction = Three(OfContacts, i, 6),
                            Cracks = Range(OfContacts, i, 9, OfCracks),
                        };
                        if (contact.Area < 0) throw Wrong(OfContacts, i, "its area is below 0");
                        CheckLength(contact.Direction[0], contact.Direction[1], contact.Direction[2], OfContacts, i, "the length of its direction");
                    }
            }

            void ReadRuns(PiecesFile file)
            {
                for (var p = 0; p < file.Pieces.Length; p++)
                    for (var i = file.Pieces[p].Runs.First; i < file.Pieces[p].Runs.End; i++)
                    {
                        var run = file.Runs[i] = new Run { Points = Range(OfRuns, i, 0, OfPoints), Triangles = Range(OfRuns, i, 2, OfTriangles) };
                        uint material = Whole(OfRuns, i, 4), contact = Whole(OfRuns, i, 5);
                        if (material >= rows[OfMaterials]) throw Wrong(OfRuns, i, "its material is " + material + ", and there are " + rows[OfMaterials]);
                        run.Material = (int)material;
                        // The two that are of no contact are the last whole numbers, which are -1 and -2 here.
                        run.Contact = unchecked((int)contact);
                        if (run.Contact == Outside || run.Contact == Thin) continue;
                        if (contact >= rows[OfContacts]) throw Wrong(OfRuns, i, "its contact is " + contact + ", and there are " + rows[OfContacts]);
                        if (file.Contacts[run.Contact].First != p && file.Contacts[run.Contact].Second != p)
                            throw Wrong(OfRuns, i, "it is of the piece " + p + ", and its contact " + contact + " is between two others");
                    }
            }

            int At(int table, int row, int column) => begins[table] + row * RowBytes[table] + 4 * column;

            uint Whole(int table, int row, int column) => WholeAt(bytes, At(table, row, column));

            // Every machine that an editor of Unity runs on is little endian, as the file is.
            float Number(int table, int row, int column)
            {
                var number = BitConverter.ToSingle(bytes, At(table, row, column));
                return float.IsNaN(number) || float.IsInfinity(number) ? throw NotFinite(table, row) : number;
            }

            float[] Three(int table, int row, int column) => new[] { Number(table, row, column), Number(table, row, column + 1), Number(table, row, column + 2) };

            // Each range of a table begins where the one before ends: so no row is of two, and what is made of them
            // is never more than the file.
            Rows Range(int table, int row, int column, int of)
            {
                uint first = Whole(table, row, column), count = Whole(table, row, column + 1);
                if (first > rows[of] || count > rows[of] - first)
                    throw Wrong(table, row, "it has " + count + " rows from " + first + " of the table of the " + TableNames[of] + ", which has " + rows[of]);
                if (first != next[of])
                    throw Wrong(table, row, "its rows of the table of the " + TableNames[of] + " begin at " + first + ", and those before end at " + next[of]);
                next[of] += (int)count;
                return new Rows { First = (int)first, Count = (int)count };
            }

            // Every row of these tables is in a range by now.
            void CheckNoneLeft(params int[] tables)
            {
                foreach (var table in tables)
                    if (next[table] != rows[table])
                        throw Fail("the table of the " + TableNames[table] + " has " + rows[table] + " rows, and those from " + next[table] + " on are of nothing");
            }

            // The id at the head of a row. All together take no more than the texts, so that a few bytes named many
            // times do not fill the memory.
            string Text(int table, int row)
            {
                uint first = Whole(table, row, 0), count = Whole(table, row, 1);
                if (first > rows[OfTexts] || count > rows[OfTexts] - first)
                    throw Wrong(table, row, "its id takes " + count + " bytes from " + first + " of the texts, which have " + rows[OfTexts]);
                texts += count;
                if (texts > rows[OfTexts]) throw Wrong(table, row, "the ids up to it take more than the texts, which have " + rows[OfTexts] + " bytes");
                try
                {
                    return new UTF8Encoding(false, true).GetString(bytes, begins[OfTexts] + (int)first, (int)count);
                }
                catch (ArgumentException)
                {
                    throw Wrong(table, row, "its id is no text in UTF-8");
                }
            }

            float[] Numbers(int table)
            {
                var each = RowBytes[table] / 4;
                var numbers = new float[rows[table] * each];
                Buffer.BlockCopy(bytes, begins[table], numbers, 0, 4 * numbers.Length);
                for (var i = 0; i < numbers.Length; i++)
                    if (float.IsNaN(numbers[i]) || float.IsInfinity(numbers[i])) throw NotFinite(table, i / each);
                return numbers;
            }

            // The corners of the triangles of each owner, a run or an envelope, that has so many points.
            int[] Corners(int table, IEnumerable<Rows> triangles, IEnumerable<int> points, string owner)
            {
                var corners = new int[3 * rows[table]];
                Buffer.BlockCopy(bytes, begins[table], corners, 0, 4 * corners.Length);
                foreach (var (range, count) in triangles.Zip(points, (r, p) => (r, p)))
                    for (var i = 3 * range.First; i < 3 * range.End; i++)
                        if (corners[i] < 0 || corners[i] >= count)
                            throw Wrong(table, i / 3, "a corner is the point " + unchecked((uint)corners[i]) + " of its " + owner + ", which has " + count);
                return corners;
            }

            void CheckLength(float x, float y, float z, int table, int row, string what)
            {
                if (Math.Abs(Math.Sqrt((double)x * x + (double)y * y + (double)z * z) - 1) > 0.01) throw Wrong(table, row, what + " is not 1");
            }

            static string Said(Rows range) => range.Count == 0 ? "none" : "from " + range.First + " to " + (range.End - 1);

            Build.Error NotFinite(int table, int row) => Wrong(table, row, "a number is not finite");

            Build.Error Wrong(int table, int row, string what) => Fail("the row " + row + " of the table of the " + TableNames[table] + ": " + what);

            Build.Error Fail(string what) => new Build.Error(name + ": " + what);
        }
    }
}
