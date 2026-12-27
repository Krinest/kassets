// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Kassets.Tests
{
    // A description written for the tests: a street of two rows, face to face, each of three lamps.
    public sealed class Street
    {
        public const string StreetPiece = "street_pieces/street-0b7e51c2.fbx";
        public const string RowPiece = "street_pieces/street-5d02a9f4.fbx";
        public const string LampPiece = "street_pieces/street-c3a1e980.fbx";
        public const string BenchPiece = "street_pieces/street-7e2d4b10.fbx";

        public sealed class Entry
        {
            public string Path, Key, Piece, Holder, Parent, Extra;
            public double[] Position = { 0, 0, 0 }, Rotation = { 0, 0, 0, 1 }, Scale = { 1, 1, 1 };
        }

        public int Version = 1;
        public string Top = "";
        public List<Entry> Entries = new List<Entry>();

        public static Street Make()
        {
            var s = new Street();
            s.Entries.Add(new Entry { Path = "street", Key = "street", Piece = StreetPiece });
            foreach (var row in new[] { "north", "south" })
            {
                s.Entries.Add(new Entry
                {
                    Path = "street/" + row, Key = row, Piece = RowPiece, Holder = "street", Parent = "street-0b7e51c2",
                    Position = row == "north" ? new double[] { 0, 0, -5 } : new double[] { 60, 0, 5 },
                    Rotation = row == "north" ? new double[] { 0, 0, 0, 1 } : new double[] { 0, 1, 0, 0 },
                });
                foreach (var i in new[] { 1, 2, 4 })
                    s.Entries.Add(new Entry
                    {
                        Path = "street/" + row + "/lamp_" + i, Key = "lamp_" + i, Piece = LampPiece,
                        Holder = "street/" + row, Parent = "street-5d02a9f4", Position = new double[] { 12 * (i - 1), 0, 0 },
                    });
            }
            return s;
        }

        // A bench placed inside a part of the street, `benches`, which is not an occurrence.
        public Street WithBench()
        {
            Entries.Add(new Entry
            {
                Path = "street/benches/bench", Key = "bench", Piece = BenchPiece, Holder = "street",
                Parent = "street-0b7e51c2/benches", Position = new double[] { 6, 0, 1 },
            });
            return this;
        }

        public IEnumerable<Entry> Lamps(int i) => Entries.Where(e => e.Key == "lamp_" + i);

        static string N(double v) => v.ToString("R", CultureInfo.InvariantCulture);
        static string Q(string s) => s == null ? "null" : "\"" + s + "\"";
        static string A(double[] v) => "[" + string.Join(", ", v.Select(N)) + "]";

        public string Json() =>
            "{\n  \"version\": " + Version + "," + Top + "\n  \"occurrences\": [\n" + string.Join(",\n", Entries.Select(e =>
                "    {\"path\": " + Q(e.Path) + ", \"key\": " + Q(e.Key) + ", \"label\": null, \"piece\": " + Q(e.Piece)
                + ", \"holder\": " + Q(e.Holder) + ", \"parent\": " + Q(e.Parent) + ", \"position\": " + A(e.Position)
                + ", \"rotation\": " + A(e.Rotation) + ", \"scale\": " + A(e.Scale) + (e.Extra ?? "") + "}")) + "\n  ]\n}\n";

        public Description Read()
        {
            var d = Description.Read(Json(), out var error);
            Check.That(d != null, "the street is not read: " + error);
            return d;
        }
    }
}
