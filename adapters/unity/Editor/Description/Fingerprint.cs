// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Security.Cryptography;
using System.Text;

namespace Kassets
{
    // What a generated file was when the package wrote it, kept in the userData of its .meta: the SHA-256 of
    // the file, and that of the .meta without its userData, which cannot hold its own. The ends of the lines
    // are taken as Git may give them on another system, \r\n as \n, but in an asset in binary. The userData is one
    // object of JSON, the same text for the same values: "kassets" first, the other keys in order.
    public static class Fingerprint
    {
        public const string File = "file", Meta = "meta";

        public static string Of(byte[] bytes)
        {
            var unix = new byte[bytes.Length];
            var count = 0;
            for (var i = 0; i < bytes.Length; i++)
                if (bytes[i] != '\r' || i + 1 >= bytes.Length || bytes[i + 1] != '\n') unix[count++] = bytes[i];
            return Sha(unix, count);
        }

        // That of a file of the project. The \r\n of an asset in binary are inside its numbers: Git takes the \r away where
        // each .asset is said to be text, and that is to be seen. The pictures and the models are taken as they always
        // were, by the fingerprints that projects have.
        public static string Of(string path, byte[] bytes) => InBinary(path, bytes) ? Sha(bytes, bytes.Length) : Of(bytes);

        // An asset that Unity does not keep as text, as the pieces of what breaks.
        public static bool InBinary(string path, byte[] bytes) =>
            path.EndsWith(".asset", StringComparison.OrdinalIgnoreCase) && (bytes.Length < 5 || Encoding.ASCII.GetString(bytes, 0, 5) != "%YAML");

        static string Sha(byte[] bytes, int count)
        {
            using (var sha = SHA256.Create())
                return string.Concat(sha.ComputeHash(bytes, 0, count).Select(b => b.ToString("x2")));
        }

        // The userData of an importer is a key of it, at the first level; a long one may go on below it, deeper.
        public static string OfMeta(string meta)
        {
            var kept = new List<string>();
            var skipping = false;
            foreach (var line in meta.Replace("\r\n", "\n").Split('\n'))
            {
                if (skipping && line.StartsWith("   ", StringComparison.Ordinal)) continue;
                skipping = line.StartsWith("  userData:", StringComparison.Ordinal);
                if (!skipping) kept.Add(line);
            }
            return Of(Encoding.UTF8.GetBytes(string.Join("\n", kept)));
        }

        // The userData is one that the package writes.
        public static bool IsOfPackage(string userData) => Read(userData) != null;

        // A value of the userData, or null when it is not there or the userData is not one of the package.
        public static string Get(string userData, string key) =>
            Read(userData) is Dictionary<string, object> root && root.TryGetValue(key, out var value) ? value as string : null;

        // The userData with this value given, or taken away when it is null, what else it holds kept.
        public static string With(string userData, string key, string value)
        {
            var root = Read(userData) ?? new Dictionary<string, object>();
            root[Record.Mark] = 1.0;
            if (value == null) root.Remove(key);
            else root[key] = value;
            return Write(root);
        }

        // The fingerprints of one userData put in another, such as a new record of a base.
        public static string Keep(string from, string to) =>
            With(With(to, File, Get(from, File)), Meta, Get(from, Meta));

        // Both fingerprints, in what the userData holds.
        public static string Mark(string userData, string path, byte[] file, string meta) =>
            With(With(userData, File, Of(path, file)), Meta, OfMeta(meta));

        static Dictionary<string, object> Read(string userData)
        {
            if (string.IsNullOrEmpty(userData)) return null;
            try
            {
                return Json.Parse(userData) is Dictionary<string, object> root && root.TryGetValue(Record.Mark, out var v) && v is double version && version == 1 ? root : null;
            }
            catch (Json.Error)
            {
                return null;
            }
        }

        static string Write(Dictionary<string, object> root)
        {
            var sb = new StringBuilder();
            Value(sb, root);
            return sb.ToString();
        }

        static void Value(StringBuilder sb, object value)
        {
            switch (value)
            {
                case null: sb.Append("null"); break;
                case string s: Record.Quote(sb, s); break;
                case bool b: sb.Append(b ? "true" : "false"); break;
                case double d: sb.Append(d.ToString("R", CultureInfo.InvariantCulture)); break;
                case List<object> list:
                    sb.Append('[');
                    for (var i = 0; i < list.Count; i++)
                    {
                        if (i > 0) sb.Append(',');
                        Value(sb, list[i]);
                    }
                    sb.Append(']');
                    break;
                case Dictionary<string, object> map:
                    sb.Append('{');
                    var first = true;
                    foreach (var key in map.Keys.OrderBy(k => k == Record.Mark ? 0 : 1).ThenBy(k => k, StringComparer.Ordinal))
                    {
                        if (!first) sb.Append(',');
                        first = false;
                        Record.Quote(sb, key);
                        sb.Append(':');
                        Value(sb, map[key]);
                    }
                    sb.Append('}');
                    break;
                default: throw new ArgumentException("no value of JSON: " + value);
            }
        }
    }
}
