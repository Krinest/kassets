// SPDX-License-Identifier: MIT
using System;
using System.Text;

namespace Kassets.Tests
{
    public static class FingerprintTests
    {
        static byte[] Bytes(string text) => Encoding.UTF8.GetBytes(text);

        // Git may give the ends of the lines of a text file as \r\n on another system.
        public static void a_fingerprint_holds_in_two_clones()
        {
            Check.Equal(Fingerprint.Of(Bytes("a: 1\nb: 2\n")), Fingerprint.Of(Bytes("a: 1\r\nb: 2\r\n")), "the ends of the lines");
            Check.That(Fingerprint.Of(Bytes("a: 1\n")) != Fingerprint.Of(Bytes("a: 2\n")), "a change");
            Check.Equal(64, Fingerprint.Of(new byte[0]).Length, "a SHA-256");
            var meta = "fileFormatVersion: 2\nguid: 0123\nPrefabImporter:\n  externalObjects: {}\n  userData: a\n  assetBundleName: \n";
            Check.Equal(Fingerprint.OfMeta(meta), Fingerprint.OfMeta(meta.Replace("\n", "\r\n")), "the ends of the lines of a .meta");
        }

        // Where Git is told that each .asset is text, it takes the \r away of each \r\n, inside the numbers too.
        public static void a_binary_asset_that_lost_a_byte_is_another_one()
        {
            var (whole, cut) = (new byte[] { 0, 0, 1, 13, 10, 0, 7 }, new byte[] { 0, 0, 1, 10, 0, 7 });
            Check.That(Fingerprint.Of("Pieces/wall.asset", whole) != Fingerprint.Of("Pieces/wall.asset", cut), "a byte that went");
            Check.Equal(Fingerprint.Of("Pieces/wall.asset", cut), Fingerprint.Get(Fingerprint.Mark("", "Pieces/wall.asset", cut, ""), Fingerprint.File), "the one that is kept");
            Check.Equal(Fingerprint.Of("Pieces/wall.asset", Bytes("%YAML 1.1\na: 1\n")), Fingerprint.Of("Pieces/wall.asset", Bytes("%YAML 1.1\r\na: 1\r\n")), "an asset in text");
            // The projects that exist have these fingerprints.
            foreach (var path in new[] { "Models/wall.fbx", "Pictures/wall.png" }) Check.Equal(Fingerprint.Of(cut), Fingerprint.Of(path, whole), path);
        }

        // A .meta cannot hold its own fingerprint: its userData is left out, a long one that goes on below too.
        public static void a_meta_is_known_without_its_user_data()
        {
            var meta = "fileFormatVersion: 2\nguid: 0123\nPrefabImporter:\n  externalObjects: {}\n  userData: a\n  assetBundleName: \n";
            Check.Equal(Fingerprint.OfMeta(meta), Fingerprint.OfMeta(meta.Replace("userData: a", "userData: '{\"kassets\":1,\n    \"file\":\"b\"}'")), "another userData");
            Check.That(Fingerprint.OfMeta(meta) != Fingerprint.OfMeta(meta.Replace("assetBundleName: ", "assetBundleName: x")), "another value");
            Check.That(Fingerprint.OfMeta(meta) != Fingerprint.OfMeta(meta.Replace("guid: 0123", "guid: 0124")), "another guid");
        }

        public static void the_user_data_keeps_what_it_held()
        {
            var record = new Record { Output = "parts/lamp", Variant = "0123456789abcdef0123456789abcdef" };
            record.Objects["post"] = 2024016875273423188L;
            var marked = Fingerprint.Mark(record.Write(), "lamp.prefab", Bytes("x"), "fileFormatVersion: 2\n");
            Check.Equal(Fingerprint.Of(Bytes("x")), Fingerprint.Get(marked, Fingerprint.File), "the fingerprint of the file");
            Check.Equal(2024016875273423188L, Record.Read(marked).Objects["post"], "the record");
            Check.Equal(marked, Fingerprint.Keep(marked, record.Write()), "the same record, the same text");
            Check.That(marked.StartsWith("{\"kassets\":1,", StringComparison.Ordinal), "the mark first");
            Check.Equal(null, Fingerprint.Get("kassets metal 1", Fingerprint.File), "a userData of before");
            Check.Equal("{\"kassets\":1,\"made_of\":\"a\\u000ab\"}", Fingerprint.With("", "made_of", "a\nb"), "a value of its own");
            Check.Equal("{\"kassets\":1}", Fingerprint.Keep("", "{\"kassets\":1}"), "nothing to keep");
        }
    }
}
