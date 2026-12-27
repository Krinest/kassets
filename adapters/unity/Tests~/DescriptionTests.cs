// SPDX-License-Identifier: MIT
using System.IO;
using System.Linq;

namespace Kassets.Tests
{
    public static class DescriptionTests
    {
        public static void a_description_is_read()
        {
            var street = Street.Make();
            // What a later Kassets may add is passed over, wherever it is.
            street.Top = "\n  \"volumes\": [{\"box\": [1, 2, 3]}],";
            street.Entries[1].Extra = ", \"kassets_volume\": {\"size\": [1, 1, 1]}";
            var d = street.Read();
            Check.Equal(9, d.Occurrences.Count, "occurrences");
            Check.Equal("street", d.Root.Path, "the root");
            var south = d.Occurrences.Single(o => o.Path == "street/south");
            Check.Equal("south", south.Key, "key");
            Check.Equal(Street.RowPiece, south.Piece, "piece");
            Check.Equal("street", south.Holder, "holder");
            Check.Equal("street-0b7e51c2", south.Parent, "parent");
            Check.Equal(60.0, south.Place.Position[0], "x");
            Check.Equal(5.0, south.Place.Position[2], "z");
            Check.Equal(1.0, south.Place.Rotation[1], "rotation y");
            Check.Equal(null, south.Label, "label");
            var lamp = d.Occurrences.Single(o => o.Path == "street/north/lamp_4");
            Check.Equal("street-5d02a9f4/lamp_4", lamp.Slot, "slot");
            Check.Equal(36.0, lamp.Place.Position[0], "lamp x");
        }

        public static void a_later_version_is_refused_and_said()
        {
            var street = Street.Make();
            street.Version = 2;
            var d = Description.Read(street.Json(), out var error);
            Check.That(d == null, "a description of version 2 is read");
            Check.That(error.Contains("version 2") && error.Contains("version 1"), "it is not said: " + error);
        }

        static void Refused(string json, string said)
        {
            var d = Description.Read(json, out var error);
            Check.That(d == null, "read: " + json);
            Check.That(error != null && error.Contains(said), "expected \"" + said + "\", got: " + error);
        }

        static void Refused(System.Action<Street> change, string said)
        {
            var street = Street.Make();
            change(street);
            Refused(street.Json(), said);
        }

        public static void a_piece_out_of_the_folder_is_refused()
        {
            Refused(s => s.Entries[3].Piece = "../elsewhere/lamp.fbx", "not in the folder");
            Refused(s => s.Entries[3].Piece = "/etc/lamp.fbx", "not in the folder");
            Refused(s => s.Entries[3].Piece = "C:/lamp.fbx", "not in the folder");
            Refused(s => s.Entries[3].Piece = "street_pieces\\\\lamp.fbx", "not in the folder");
            Refused(s => s.Entries[3].Piece = "street_pieces//lamp.fbx", "not in the folder");
        }

        public static void what_is_not_a_description_is_said_in_a_sentence()
        {
            Refused("", "a value was expected");
            Refused("{\"version\": 1, \"occurrences\": [", "the file ends");
            Refused("{\"version\": 1, \"version\": 1}", "given twice");
            Refused("[1, 2]", "not an object");
            Refused("{\"version\": 1e999}", "too large");
            Refused(new string('[', 100) + new string(']', 100), "nested");
            Refused("{\"occurrences\": []}", "no version");
            Refused("{\"version\": 1, \"occurrences\": []}", "no occurrence");
            Refused("{\"version\": 1} x", "nothing was expected");
            Refused("\"\\x\"", "means nothing");
            Refused(s => s.Entries[2].Position = new double[] { 1, 2 }, "is not 3 numbers");
            Refused(s => s.Entries[2].Scale = new double[] { 1, -1, 1 }, "not above 0");
            Refused(s => s.Entries[2].Rotation = new double[] { 0, 0, 0, 2 }, "not a turn");
            Refused(s => s.Entries[2].Holder = "street/east", "not in the description");
            Refused(s => s.Entries[2].Parent = "street-0b7e51c2", "not in the piece of its holder");
            Refused(s => s.Entries.Add(s.Entries[2]), "there twice");
            Refused(s => { s.Entries.Add(s.Entries[0]); s.Entries.RemoveAt(0); }, "first occurrence");
            Refused(s => s.Entries[2].Piece = Street.StreetPiece, "hold other things");
        }

        public static void two_occurrences_of_one_piece_that_hold_other_things_are_refused()
        {
            Refused(s => s.Entries.RemoveAt(s.Entries.FindIndex(e => e.Path == "street/south/lamp_2")),
                "street/north and street/south are of one piece");
            Refused(s => s.Entries.Single(e => e.Path == "street/south/lamp_4").Position[0] = 40, "hold other things");
        }

        public static void an_occurrence_inside_a_part_is_read()
        {
            var d = Street.Make().WithBench().Read();
            var bench = d.Occurrences.Single(o => o.Key == "bench");
            Check.Equal("benches/bench", bench.Tail, "its path from its holder");
            Check.Equal("street-0b7e51c2/benches/bench", bench.Slot, "its slot");
            Refused(s => s.WithBench().Entries.Last().Path = "street/benches/seats/bench", "is not under its parent");
            Refused(s => s.WithBench().Entries.Last().Parent = "street-0b7e51c2", "is not under its parent");
        }

        public static void two_pieces_whose_prefabs_would_have_one_name_are_refused()
        {
            Refused(s => s.Entries.Last().Piece = "street_pieces/Street-C3A1E980.fbx", "would have one prefab");
            Refused(s => s.Entries.Last().Piece = "elsewhere/street-c3a1e980.fbx", "would have one prefab");
        }

        public static void a_number_too_large_for_unity_is_refused()
        {
            Refused(s => s.Entries[2].Position = new double[] { 1e300, 0, 0 }, "too large for Unity");
            Refused(s => s.Entries[2].Scale = new double[] { 1, 1e39, 1 }, "too large for Unity");
        }

        // A chain of occurrences, each of a piece of its own, each inside the one before.
        static Street Chain(int depth)
        {
            var s = new Street();
            s.Entries.Add(new Street.Entry { Path = "o", Key = "o", Piece = "pieces/p-0.fbx" });
            for (var i = 1; i <= depth; i++)
                s.Entries.Add(new Street.Entry
                {
                    Path = s.Entries[i - 1].Path + "/o", Key = "o", Piece = "pieces/p-" + i + ".fbx",
                    Holder = s.Entries[i - 1].Path, Parent = "p-" + (i - 1),
                });
            return s;
        }

        public static void more_than_64_occurrences_one_in_another_are_refused()
        {
            Check.That(Description.Read(Chain(64).Json(), out var error) != null, "64 are refused: " + error);
            Refused(Chain(65).Json(), "inside more than 64 occurrences");
        }

        public static void a_file_too_large_is_not_read()
        {
            var file = Path.Combine(Path.GetTempPath(), "kassets-" + System.Guid.NewGuid() + ".json");
            try
            {
                using (var f = File.Create(file)) f.SetLength(Description.MaxBytes + 1);
                Check.That(Description.ReadFile(file, out var error) == null && error.Contains("larger"), "read: " + error);
                Check.That(Description.ReadFile(file + ".not", out error) == null && error.Contains("not there"), "read: " + error);
            }
            finally { File.Delete(file); }
        }
    }
}
