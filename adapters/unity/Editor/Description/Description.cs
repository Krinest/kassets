// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace Kassets
{
    // One occurrence of the description, in the space of Kassets: metres, right-handed, Y up.
    public sealed class Occurrence
    {
        public string Path, Key, Label, Piece, Holder, Parent;
        public Place Place;

        // The last step of the path: the key, with its rank when there are two of one key.
        public string Step => Path.Substring(Path.LastIndexOf('/') + 1);

        // What identifies the occurrence inside the piece of its holder: the part that holds it,
        // then its step. North and south, two rows of one piece, share the slots of their lamps.
        public string Slot => Parent + "/" + Step;

        // Its path from its holder: its step, after the parts of the holder's piece that hold it.
        public string Tail => Path.Substring(Holder.Length + 1);
    }

    public sealed class Place
    {
        public double[] Position, Rotation, Scale;

        public Place(double[] position, double[] rotation, double[] scale)
        {
            Position = position;
            Rotation = rotation;
            Scale = scale;
        }

        // A float of Unity keeps some seven digits: 60 m are known to some 4 µm.
        public static bool Near(Place a, Place b)
        {
            if (a == null || b == null) return a == b;
            return Near(a.Position, b.Position) && Near(a.Scale, b.Scale)
                && (Near(a.Rotation, b.Rotation) || Near(a.Rotation, b.Rotation.Select(x => -x).ToArray()));
        }

        static bool Near(double[] a, double[] b)
        {
            for (var i = 0; i < a.Length; i++)
                if (Math.Abs(a[i] - b[i]) > 1e-5 * Math.Max(1, Math.Abs(a[i]))) return false;
            return true;
        }
    }

    // The description of an export in pieces (docs/pieces.md). It is a file from elsewhere: whatever
    // is wrong in it is said in one sentence, and nothing of it is used.
    public sealed class Description
    {
        public const int Version = 1;
        public const long MaxBytes = 64L << 20;
        public const int MaxOccurrences = 200000;
        public const int MaxDepth = 64;

        public List<Occurrence> Occurrences = new List<Occurrence>();
        public Occurrence Root => Occurrences[0];

        // Not Path.GetFileNameWithoutExtension, which some runtimes make throw on a character.
        public static string PieceName(string piece)
        {
            var name = piece.Substring(piece.LastIndexOf('/') + 1);
            var dot = name.LastIndexOf('.');
            return dot > 0 ? name.Substring(0, dot) : name;
        }

        public static Description ReadFile(string path, out string error)
        {
            try
            {
                var info = new FileInfo(path);
                if (!info.Exists) { error = path + " is not there"; return null; }
                if (info.Length > MaxBytes) { error = path + " is larger than " + (MaxBytes >> 20) + " MB: it is no description"; return null; }
                return Read(File.ReadAllText(path), out error);
            }
            catch (IOException e) { error = path + " cannot be read: " + e.Message; return null; }
            catch (UnauthorizedAccessException e) { error = path + " cannot be read: " + e.Message; return null; }
        }

        public static Description Read(string text, out string error)
        {
            try
            {
                var d = Parse(text);
                d.Check();
                error = null;
                return d;
            }
            catch (Json.Error e) { error = e.Message; return null; }
            catch (Exception e) { error = "the description cannot be read: " + e.Message; return null; }
        }

        static Json.Error Wrong(string what) => new Json.Error(what);

        static Description Parse(string text)
        {
            if (text != null && text.Length > MaxBytes) throw Wrong("the description is larger than " + (MaxBytes >> 20) + " MB");
            if (!(Json.Parse(text) is Dictionary<string, object> top)) throw Wrong("the description is not an object");
            if (!top.TryGetValue("version", out var v) || !(v is double version) || version != Math.Floor(version))
                throw Wrong("the description has no version");
            if (version > Version)
                throw Wrong("the description is of version " + version + ", and this package reads version " + Version
                    + " only: it may mean something else. Update the package");
            if (version < 1) throw Wrong("the description is of version " + version + ", which never was");
            if (!top.TryGetValue("occurrences", out var o) || !(o is List<object> list) || list.Count == 0)
                throw Wrong("the description has no occurrence");
            if (list.Count > MaxOccurrences) throw Wrong("the description has more than " + MaxOccurrences + " occurrences");
            var d = new Description();
            for (var i = 0; i < list.Count; i++)
            {
                if (!(list[i] is Dictionary<string, object> f)) throw Wrong("occurrence " + (i + 1) + " is not an object");
                var name = "occurrence " + (i + 1);
                var occurrence = new Occurrence { Path = Text(f, "path", name, false) };
                name = occurrence.Path;
                occurrence.Key = Text(f, "key", name, false);
                occurrence.Label = Text(f, "label", name, true);
                occurrence.Piece = Text(f, "piece", name, false);
                occurrence.Holder = Text(f, "holder", name, true);
                occurrence.Parent = Text(f, "parent", name, true);
                occurrence.Place = new Place(Numbers(f, "position", 3, name), Numbers(f, "rotation", 4, name), Numbers(f, "scale", 3, name));
                d.Occurrences.Add(occurrence);
            }
            return d;
        }

        static string Text(Dictionary<string, object> f, string field, string name, bool mayBeNull)
        {
            if (!f.TryGetValue(field, out var value) || value == null)
            {
                if (mayBeNull) return null;
                throw Wrong(name + " has no " + field);
            }
            if (!(value is string s) || s.Length == 0) throw Wrong(name + ": its " + field + " is not a text");
            return s;
        }

        static double[] Numbers(Dictionary<string, object> f, string field, int count, string name)
        {
            if (!f.TryGetValue(field, out var value) || !(value is List<object> list) || list.Count != count || !list.All(x => x is double))
                throw Wrong(name + ": its " + field + " is not " + count + " numbers");
            // Unity keeps a place in floats: a larger number would be infinite there.
            if (list.Any(x => Math.Abs((double)x) > float.MaxValue))
                throw Wrong(name + ": its " + field + " holds a number too large for Unity");
            return list.Select(x => (double)x).ToArray();
        }

        // A path from the folder of the description that stays in it.
        static bool Inside(string piece) =>
            !piece.Contains("\\") && !piece.Contains(":") && !piece.StartsWith("/")
            && piece.Split('/').All(step => step.Length > 0 && step != "." && step != "..");

        void Check()
        {
            var byPath = new Dictionary<string, Occurrence>(StringComparer.Ordinal);
            foreach (var o in Occurrences)
            {
                if (byPath.ContainsKey(o.Path)) throw Wrong(o.Path + " is there twice");
                byPath[o.Path] = o;
                if (!Inside(o.Piece)) throw Wrong(o.Path + ": its piece " + o.Piece + " is not in the folder of the description");
                if (o.Place.Scale.Any(s => s <= 0)) throw Wrong(o.Path + ": a size is not above 0");
                var q = o.Place.Rotation;
                if (Math.Abs(Math.Sqrt(q.Sum(x => x * x)) - 1) > 1e-3) throw Wrong(o.Path + ": its rotation is not a turn");
            }
            var roots = Occurrences.Where(o => o.Holder == null).ToList();
            if (roots.Count != 1 || roots[0] != Occurrences[0]) throw Wrong("the model itself is not the first occurrence, alone without a holder");
            foreach (var o in Occurrences.Skip(1))
            {
                if (!byPath.TryGetValue(o.Holder, out var holder)) throw Wrong(o.Path + ": its holder " + o.Holder + " is not in the description");
                if (o.Parent == null) throw Wrong(o.Path + " has no parent");
                var first = o.Parent.Split('/')[0];
                if (first != PieceName(holder.Piece)) throw Wrong(o.Path + ": its parent " + o.Parent + " is not in the piece of its holder, " + holder.Piece);
                if (!o.Path.StartsWith(o.Holder + "/", StringComparison.Ordinal))
                    throw Wrong(o.Path + " is not under its holder " + o.Holder);
                // The parts between the holder and the occurrence are those that hold it in the piece.
                if (o.Tail.Split('/').Length != o.Parent.Split('/').Length)
                    throw Wrong(o.Path + " is not under its parent " + o.Parent + " in its holder " + o.Holder);
            }
            // A holder's path is shorter than the paths it holds: its depth is known first.
            var depth = new Dictionary<string, int>(StringComparer.Ordinal);
            foreach (var o in Occurrences.OrderBy(o => o.Path.Length))
            {
                depth[o.Path] = o.Holder == null ? 0 : depth[o.Holder] + 1;
                if (depth[o.Path] > MaxDepth) throw Wrong(o.Path + " is inside more than " + MaxDepth + " occurrences, one in another");
            }
            // A piece is a prefab built once: what it holds is the same wherever it is.
            var children = Occurrences.Skip(1).GroupBy(o => o.Holder).ToDictionary(g => g.Key, g => g.ToList());
            List<Occurrence> Under(Occurrence o) => children.TryGetValue(o.Path, out var c) ? c : new List<Occurrence>();
            foreach (var group in Occurrences.GroupBy(o => o.Piece))
            {
                var all = group.OrderBy(o => o.Path, StringComparer.Ordinal).ToList();
                var first = Under(all[0]).ToDictionary(c => c.Slot, StringComparer.Ordinal);
                foreach (var other in all.Skip(1))
                {
                    var under = Under(other);
                    var same = under.Count == first.Count && under.All(c =>
                        first.TryGetValue(c.Slot, out var f) && f.Piece == c.Piece && Place.Near(f.Place, c.Place));
                    if (!same)
                        throw Wrong(all[0].Path + " and " + other.Path + " are of one piece, " + group.Key
                            + ", but hold other things: Kassets has to give them two pieces");
                }
            }
            // A piece that holds itself would be a prefab inside itself.
            foreach (var o in Occurrences)
                for (var h = o.Holder; h != null; h = byPath[h].Holder)
                    if (byPath[h].Piece == o.Piece) throw Wrong(o.Path + " is inside an occurrence of its own piece, " + o.Piece);
        }
    }
}
