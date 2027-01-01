// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;

namespace Kassets
{
    // A node of an output, in the space of Kassets: metres, right-handed, Y up, the front towards +Z.
    public sealed class Node
    {
        public string Id, Parent, Name, Kind, Output, Role;
        public double[] Position, Rotation, Scale;
        // The path of its node in the FBX of the output, and its materials in the order of that file.
        public string MeshNode;
        // The box around its mesh, in its own space: the least corner, then the greatest one. None when the build does not say it.
        public double[] Bounds;
        public List<string> Materials;
        // The shape of a volume: the sides of its box, around its place, or the path of its mesh in the FBX.
        public double[] Box;
        public string ShapeNode;
        // What a part is made of, by which a game finds its own numbers. None when the build does not say it.
        public string Matter;
    }

    // A movement of an output: the clip of its FBX that plays it, under its name.
    public sealed class Movement
    {
        public string Name, Clip;
    }

    public sealed class Output
    {
        public string Id, Name, File, Model;
        public List<Node> Nodes = new List<Node>();
        public List<Movement> Movements = new List<Movement>();
        // The file of its pieces, and the SHA-256 that the build gives of it. None when nothing of it is broken.
        public string Pieces, PiecesContent;
        // The id of each part that asks for pieces, and that Kassets could not break.
        public List<string> NotBroken = new List<string>();
        // What its points hold together, and what is said of each that does not hold, by its id (Fixings.cs).
        public List<Fixing> Fixings = new List<Fixing>();
        public Dictionary<string, string> FixingsLeftOut = new Dictionary<string, string>();
        // The pieces of two parts that rest on one another (Rests.cs).
        public List<Rest> Rests = new List<Rest>();
        // The parts that only pull, and what its points tie them to (Ropes.cs).
        public List<Rope> Ropes = new List<Rope>();
        public List<Tie> Ties = new List<Tie>();
        public Dictionary<string, Node> ById = new Dictionary<string, Node>();

        // The nodes that the build says the matter of, broken or not, in the order of the description.
        public IEnumerable<Node> OfMatter => Nodes.Where(n => n.Matter != null);

        // Whether something of it is for a game to read.
        public bool IsForGame => Pieces != null || Fixings.Count + Rests.Count + Ropes.Count + Ties.Count > 0 || OfMatter.Any();

        // The names from the root, which has none: those of the objects of the base.
        public string PathOf(Node node)
        {
            var steps = new List<string>();
            for (; node.Parent != null; node = ById[node.Parent]) steps.Insert(0, node.Name);
            return string.Join("/", steps);
        }

        // The nodes, each after its parent, the children in the order of the description.
        public IEnumerable<Node> Ordered()
        {
            var children = Nodes.Where(n => n.Parent != null).ToLookup(n => n.Parent);
            var stack = new Stack<Node>(new[] { Nodes.Single(n => n.Parent == null) });
            while (stack.Count > 0)
            {
                var node = stack.Pop();
                yield return node;
                foreach (var child in children[node.Id].Reverse()) stack.Push(child);
            }
        }
    }

    public sealed class MaterialEntry
    {
        public string Id, Name, Transparency;
        public double[] Color, Emissive;
        public double Metallic, Roughness;
        public double? Cutoff;
        public bool DoubleSided;
        // The occlusion in red, the roughness in green, the metal in blue.
        public string ColorMap, NormalMap, OrmMap, EmissiveMap;
    }

    public sealed class Picture
    {
        public string Id, File, Holds;
    }

    // The neutral description of a build, as `ka export` writes it: index.json, then a file for each
    // output. It is a file from elsewhere: whatever is wrong in it is said in one sentence, and nothing
    // of it is used. A field that is not known is passed over.
    public sealed partial class Build
    {
        public const int Version = 1;
        public const long MaxBytes = 64L << 20;
        public const int MaxNodes = 200000;

        public string Folder;
        public List<Output> Outputs = new List<Output>();
        public List<MaterialEntry> Materials = new List<MaterialEntry>();
        public List<Picture> Pictures = new List<Picture>();
        // The id of each output whose pieces the project of Kassets chose not to have.
        public List<string> LeftOut = new List<string>();

        public sealed class Error : Exception
        {
            public Error(string message) : base(message) { }
        }

        public static Build Read(string folder)
        {
            var index = Path.Combine(folder, "index.json");
            if (!System.IO.File.Exists(index))
                throw new Error(index + " is not there: no build was made there, or not on this computer, since Git does not keep it. Run ka export --all --engine in the project of Kassets");
            var build = new Build { Folder = folder };
            var root = Object(Parse(index), "index.json");
            CheckVersion(root, "index.json");
            if (root.TryGetValue("unfinished", out var unfinished) && unfinished is bool u && u)
                throw new Error(index + " says that the build is not finished: Kassets was stopped while it wrote it. Export again from Kassets");
            var outputs = new HashSet<string>();
            var materials = new HashSet<string>();
            var pictures = new HashSet<string>();
            foreach (var o in List(root, "outputs", "index.json"))
            {
                var entry = Object(o, "index.json: an output");
                var output = new Output { Id = Text(entry, "id", "index.json: an output"), File = Text(entry, "file", "index.json: an output") };
                if (!outputs.Add(output.Id)) throw new Error("index.json: the output \"" + output.Id + "\" is given twice");
                CheckFile(folder, output.File, "index.json: the output \"" + output.Id + "\"", ".json");
                build.Outputs.Add(output);
            }
            foreach (var m in List(root, "materials", "index.json"))
            {
                var e = Object(m, "index.json: a material");
                var where = "index.json: the material \"" + Text(e, "id", "index.json: a material") + "\"";
                if (!materials.Add(Text(e, "id", where))) throw new Error(where + " is given twice");
                var maps = e.TryGetValue("maps", out var mapsValue) && mapsValue != null ? Object(mapsValue, where + ", its maps") : new Dictionary<string, object>();
                build.Materials.Add(new MaterialEntry
                {
                    Id = Text(e, "id", where),
                    Name = Text(e, "name", where),
                    Color = Numbers(e, "color", 4, where),
                    Metallic = Share(e, "metallic", where),
                    Roughness = Share(e, "roughness", where),
                    Emissive = Numbers(e, "emissive", 3, where),
                    Transparency = Text(e, "transparency", where),
                    Cutoff = e.TryGetValue("cutoff", out var cutoff) && cutoff != null ? Number(e, "cutoff", where) : (double?)null,
                    DoubleSided = e.TryGetValue("double_sided", out var sided) && sided is bool b && b,
                    ColorMap = OptionalText(maps, "color", where),
                    NormalMap = OptionalText(maps, "normal", where),
                    OrmMap = OptionalText(maps, "orm", where),
                    EmissiveMap = OptionalText(maps, "emissive", where),
                });
            }
            foreach (var p in List(root, "pictures", "index.json"))
            {
                var e = Object(p, "index.json: a picture");
                var where = "index.json: the picture \"" + Text(e, "id", "index.json: a picture") + "\"";
                var picture = new Picture { Id = Text(e, "id", where), File = Text(e, "file", where), Holds = Text(e, "holds", where) };
                if (picture.Holds != "color" && picture.Holds != "normal" && picture.Holds != "data")
                    throw new Error(where + ": it holds \"" + picture.Holds + "\", which is none of color, normal and data");
                if (!pictures.Add(picture.Id)) throw new Error(where + " is given twice");
                CheckFile(folder, picture.File, where, ".png", ".jpg", ".jpeg");
                build.Pictures.Add(picture);
            }
            foreach (var m in build.Materials)
                foreach (var map in new[] { m.ColorMap, m.NormalMap, m.OrmMap, m.EmissiveMap })
                    if (map != null && !pictures.Contains(map))
                        throw new Error("index.json: the material \"" + m.Id + "\" uses the picture \"" + map + "\", which is not in the build");
            if (root.TryGetValue("left_out", out var leftOut) && leftOut != null)
            {
                build.LeftOut = OptionalTexts(Object(leftOut, "index.json: \"left_out\""), "destruction", "index.json: \"left_out\"");
                build.FixingsLeftOut = OptionalTexts(Object(leftOut, "index.json: \"left_out\""), "fixings", "index.json: \"left_out\"");
            }
            var seen = new HashSet<string>();
            foreach (var output in build.Outputs)
            {
                ReadOutput(build, output, materials);
                foreach (var node in output.Nodes.Where(n => n.Output != null))
                    if (!seen.Contains(node.Output))
                        throw new Error(output.File + ": \"" + node.Id + "\" places \"" + node.Output + "\", which "
                            + (node.Output == output.Id ? "is its own output"
                                : outputs.Contains(node.Output) ? "comes after it in index.json" : "is not in the build"));
                foreach (var fixing in output.Fixings)
                    foreach (var end in fixing.Ends) build.PartOf(output, fixing, end);
                foreach (var rest in output.Rests)
                    for (var side = 0; side < 2; side++) build.PartOf(output, rest, side);
                build.CheckTies(output);
                seen.Add(output.Id);
            }
            return build;
        }

        // For a project that makes nothing of the pieces: what they alone wear goes, the inside, with its pictures. A part
        // that wears it by itself keeps it.
        public void LeaveOutInside()
        {
            if (Outputs.All(o => o.Pieces == null)) return;
            var worn = new HashSet<string>(Outputs.SelectMany(o => o.Nodes).Where(n => n.Materials != null).SelectMany(n => n.Materials));
            var maps = Materials.ToLookup(m => worn.Contains(m.Id), m => new[] { m.ColorMap, m.NormalMap, m.OrmMap, m.EmissiveMap });
            var read = new HashSet<string>(maps[false].SelectMany(m => m).Except(maps[true].SelectMany(m => m)));
            Materials.RemoveAll(m => !worn.Contains(m.Id));
            Pictures.RemoveAll(p => read.Contains(p.Id));
        }

        // The pieces of an output that has some, held against its nodes and the materials of the build. They are read
        // when they are asked for: they are most of a build, and are often the same as before.
        public PiecesFile PiecesOf(Output output)
        {
            var file = PiecesFile.Read(Path.Combine(Folder, output.Pieces));
            var drawn = new HashSet<string>(output.Nodes.Where(n => n.MeshNode != null).Select(n => n.Id));
            foreach (var part in file.Parts)
                if (!drawn.Contains(part.Id))
                    throw new Error(output.Pieces + ": the part \"" + part.Id + "\" is none of those that " + output.File + " draws");
            var known = new HashSet<string>(Materials.Select(m => m.Id));
            foreach (var material in file.Materials)
                if (!known.Contains(material))
                    throw new Error(output.Pieces + ": the material \"" + material + "\" is not in index.json");
            return file;
        }

        static void ReadOutput(Build build, Output output, HashSet<string> materials)
        {
            var where = output.File;
            var root = Object(Parse(Path.Combine(build.Folder, output.File)), where);
            CheckVersion(root, where);
            if (Text(root, "id", where) != output.Id)
                throw new Error(where + ": its id is \"" + Text(root, "id", where) + "\", index.json says \"" + output.Id + "\"");
            output.Name = Text(root, "name", where);
            output.Model = OptionalText(root, "model", where);
            if (output.Model != null) CheckFile(build.Folder, output.Model, where + ": the model", ".fbx");
            if (root.TryGetValue("pieces", out var pieces) && pieces != null)
            {
                var e = Object(pieces, where + ": \"pieces\"");
                output.Pieces = Text(e, "file", where + ": \"pieces\"");
                output.PiecesContent = Text(e, "content", where + ": \"pieces\"");
                CheckFile(build.Folder, output.Pieces, where + ": the pieces", ".pieces");
            }
            output.NotBroken = OptionalTexts(root, "not_broken", where);
            var nodes = List(root, "nodes", where);
            if (nodes.Count > MaxNodes) throw new Error(where + ": more than " + MaxNodes + " nodes");
            var byId = output.ById;
            foreach (var n in nodes)
            {
                var e = Object(n, where + ": a node");
                var id = Text(e, "id", where + ": a node");
                var at = where + ": the node \"" + id + "\"";
                var node = new Node
                {
                    Id = id,
                    Parent = OptionalText(e, "parent", at),
                    // A clip finds an object by the name of its node in the FBX.
                    Name = OptionalText(e, "fbx_name", at) ?? Text(e, "name", at),
                    Kind = Text(e, "kind", at),
                    Role = OptionalText(e, "role", at),
                    Matter = OptionalText(e, "matter", at),
                    Position = Numbers(e, "position", 3, at),
                    Rotation = Numbers(e, "rotation", 4, at),
                    Scale = Numbers(e, "scale", 3, at),
                };
                if (node.Scale.Any(s => s < 0)) throw new Error(at + ": a size below 0");
                if (Math.Abs(Math.Sqrt(node.Rotation.Sum(r => r * r)) - 1) > 0.01) throw new Error(at + ": its rotation is no turn, its length is not 1");
                switch (node.Kind)
                {
                    case "part":
                        if (e.TryGetValue("mesh", out var mesh) && mesh != null)
                        {
                            var m = Object(mesh, at + ", its mesh");
                            node.MeshNode = Text(m, "node", at + ", its mesh");
                            node.Materials = List(m, "materials", at + ", its mesh").Select(x => x as string ?? throw new Error(at + ": a material of its mesh is not a text")).ToList();
                            if (m.TryGetValue("bounds", out var bounds) && bounds != null) node.Bounds = Numbers(m, "bounds", 6, at + ", its mesh");
                            foreach (var material in node.Materials)
                                if (!materials.Contains(material))
                                    throw new Error(at + ": the material \"" + material + "\" is not in index.json");
                            if (output.Model == null) throw new Error(at + ": it has a mesh, and the output has no model");
                        }
                        break;
                    case "occurrence":
                        node.Output = Text(e, "output", at);
                        break;
                    case "point":
                        break;
                    case "volume":
                        if (e.TryGetValue("box", out var box) && box != null)
                        {
                            node.Box = Numbers(e, "box", 3, at);
                            if (node.Box.Any(side => side <= 0)) throw new Error(at + ": a side of its box is not above 0");
                        }
                        else if (e.TryGetValue("mesh", out var shape) && shape != null)
                        {
                            node.ShapeNode = Text(Object(shape, at + ", its mesh"), "node", at + ", its mesh");
                            if (output.Model == null) throw new Error(at + ": it has a mesh, and the output has no model");
                        }
                        else throw new Error(at + ": it is a volume, and has neither a box nor a mesh");
                        break;
                    default:
                        throw new Error(at + ": its kind \"" + node.Kind + "\" is none of part, point, volume and occurrence");
                }
                if (byId.ContainsKey(node.Id)) throw new Error(at + ": the id is given twice");
                byId[node.Id] = node;
                output.Nodes.Add(node);
            }
            var roots = output.Nodes.Where(x => x.Parent == null).ToList();
            if (roots.Count != 1) throw new Error(where + ": " + roots.Count + " nodes have no parent, one is needed");
            if (roots[0].Kind != "part") throw new Error(where + ": the root is a " + roots[0].Kind + ", not a part");
            if (roots[0].Id != "") throw new Error(where + ": the id of the root is \"" + roots[0].Id + "\", it is always empty");
            foreach (var node in output.Nodes.Where(x => x.Parent != null))
                if (!byId.ContainsKey(node.Parent))
                    throw new Error(where + ": the parent \"" + node.Parent + "\" of \"" + node.Id + "\" is not there");
            if (output.Ordered().Count() != output.Nodes.Count)
                throw new Error(where + ": some nodes are not under the root");
            foreach (var node in output.Nodes.Where(x => x.Parent != null))
                if (byId[node.Parent].Kind == "occurrence")
                    throw new Error(where + ": \"" + node.Id + "\" is under an occurrence, which holds nothing of this output");
            if (root.TryGetValue("movements", out var movements) && movements != null)
                foreach (var m in List(root, "movements", where))
                {
                    var e = Object(m, where + ": a movement");
                    var movement = new Movement { Name = Text(e, "name", where + ": a movement") };
                    var at = where + ": the movement \"" + movement.Name + "\"";
                    movement.Clip = Text(e, "clip", at);
                    if (output.Model == null) throw new Error(at + ": it has a clip, and the output has no model");
                    output.Movements.Add(movement);
                }
            ReadFixings(root, output, where);
            ReadRests(root, output, where);
            ReadRopes(root, output, where);
        }

        // A file that the build names is copied in the project of Unity, which compiles a script it finds
        // there: only the kinds that are expected are taken, and only from the folder of the build.
        static void CheckFile(string folder, string file, string where, params string[] extensions)
        {
            var steps = file.Split('/');
            if (steps.Any(s => s.Length == 0 || s == "." || s == "..") || file.Any(c => char.IsControl(c) || c == '\\' || c == ':'))
                throw new Error(where + ": \"" + file + "\" is no path inside the build");
            if (!extensions.Any(e => file.EndsWith(e, StringComparison.OrdinalIgnoreCase)))
                throw new Error(where + ": \"" + file + "\" is no " + string.Join(", ", extensions.Take(extensions.Length - 1)) + (extensions.Length > 1 ? " or " : "") + extensions.Last());
            var path = folder;
            foreach (var step in steps)
            {
                path = Path.Combine(path, step);
                if (!System.IO.File.Exists(path) && !Directory.Exists(path)) throw new Error(where + ": \"" + file + "\" is not there");
                if ((System.IO.File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
                    throw new Error(where + ": \"" + file + "\" goes through a link, and Kassets writes none");
            }
            if (!System.IO.File.Exists(path)) throw new Error(where + ": \"" + file + "\" is not there");
        }

        static object Parse(string path)
        {
            var info = new FileInfo(path);
            if (!info.Exists) throw new Error(path + " is not there");
            if (info.Length > MaxBytes) throw new Error(path + " is larger than " + (MaxBytes >> 20) + " MB: it is no description");
            try
            {
                return Json.Parse(System.IO.File.ReadAllText(path));
            }
            catch (Json.Error e)
            {
                throw new Error(path + ", " + e.Message);
            }
        }

        static void CheckVersion(Dictionary<string, object> root, string where)
        {
            var version = Number(root, "version", where);
            if (version != Version)
                throw new Error(where + ": version " + version.ToString(CultureInfo.InvariantCulture) + ", this package reads version " + Version + ". Update the package, or Kassets");
        }

        static Dictionary<string, object> Object(object value, string where) =>
            value as Dictionary<string, object> ?? throw new Error(where + " is not an object");

        static List<object> List(Dictionary<string, object> e, string name, string where) =>
            e.TryGetValue(name, out var v) && v is List<object> l ? l : throw new Error(where + ": \"" + name + "\" is not a list");

        static string Text(Dictionary<string, object> e, string name, string where) =>
            e.TryGetValue(name, out var v) && v is string s ? s : throw new Error(where + ": \"" + name + "\" is not a text");

        static string OptionalText(Dictionary<string, object> e, string name, string where)
        {
            if (!e.TryGetValue(name, out var v) || v == null) return null;
            return v as string ?? throw new Error(where + ": \"" + name + "\" is not a text");
        }

        // None when it is not there.
        static List<string> OptionalTexts(Dictionary<string, object> e, string name, string where)
        {
            if (!e.TryGetValue(name, out var v) || v == null) return new List<string>();
            return List(e, name, where).Select(x => x as string ?? throw new Error(where + ": one of \"" + name + "\" is not a text")).ToList();
        }

        static double Number(Dictionary<string, object> e, string name, string where) =>
            e.TryGetValue(name, out var v) && v is double d ? Single(d, name, where) : throw new Error(where + ": \"" + name + "\" is not a number");

        static double Share(Dictionary<string, object> e, string name, string where)
        {
            var value = Number(e, name, where);
            return value >= 0 && value <= 1 ? value : throw new Error(where + ": \"" + name + "\" is not from 0 to 1");
        }

        // Unity keeps its numbers in single precision, where this one would be infinite.
        static double Single(double value, string name, string where) =>
            float.IsInfinity((float)value) ? throw new Error(where + ": \"" + name + "\" is too large") : value;

        static double[] Numbers(Dictionary<string, object> e, string name, int count, string where)
        {
            if (!e.TryGetValue(name, out var v) || !(v is List<object> l) || l.Count != count || !l.All(x => x is double))
                throw new Error(where + ": \"" + name + "\" is not " + count + " numbers");
            return l.Cast<double>().Select(x => Single(x, name, where)).ToArray();
        }
    }
}
