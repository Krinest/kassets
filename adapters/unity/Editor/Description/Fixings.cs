// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;

namespace Kassets
{
    // What a point of an output holds (docs/fixings.md), in the space of Kassets: two parts, or one to what is outside,
    // which is an anchor.
    public sealed class Fixing
    {
        // That of the node of its point.
        public string Id;
        // The two ends of a fixing, in the order of the script. An anchor has none here.
        public List<FixingEnd> Between = new List<FixingEnd>();
        // The one end of an anchor, null for a fixing.
        public FixingEnd Anchored;

        public IEnumerable<FixingEnd> Ends => Anchored == null ? Between : Between.Append(Anchored);
    }

    public sealed class FixingEnd
    {
        // The id of a node of the output, then, when it is an occurrence, that of a node of what it places, and so on.
        public string[] Path;
        // In the space of the last node.
        public double[] Position, Rotation;
        // The number in its part of the piece that carries it, and what that part was made from. -1 and null when the part
        // is not broken.
        public int Piece = -1;
        public string MadeFrom;
    }

    // All that the package reads of the fixings of a build.
    public sealed partial class Build
    {
        // The id of each output whose fixings the project of Kassets chose not to have. One whose fixings are all on ropes is named by
        // a Kassets of before, and not by one of now: they are in its ties.
        public List<string> FixingsLeftOut = new List<string>();

        Dictionary<string, Output> byId;

        // The nodes whose role no game finds beside what their point holds, nor beside the rope that it ties.
        public IEnumerable<Node> RolesAlone => Outputs.SelectMany(output =>
        {
            var held = new HashSet<string>(output.Fixings.Select(f => f.Id).Concat(output.Ties.Select(t => t.Id)));
            return output.Nodes.Where(n => n.Role != null && !held.Contains(n.Id));
        });

        static void ReadFixings(Dictionary<string, object> root, Output output, string where)
        {
            if (root.TryGetValue("fixings", out var fixings) && fixings != null)
            {
                var ids = new HashSet<string>();
                foreach (var f in List(root, "fixings", where))
                {
                    var e = Object(f, where + ": a fixing");
                    var fixing = new Fixing { Id = Text(e, "id", where + ": a fixing") };
                    var at = where + ": the fixing \"" + fixing.Id + "\"";
                    if (!ids.Add(fixing.Id)) throw new Error(at + " is given twice");
                    if (!output.ById.TryGetValue(fixing.Id, out var point) || point.Kind != "point") throw new Error(at + ": no point has its id");
                    if (e.TryGetValue("between", out var between) && between != null) fixing.Between = List(e, "between", at).Select(end => ReadEnd(end, at)).ToList();
                    if (e.TryGetValue("anchored", out var anchored) && anchored != null) fixing.Anchored = ReadEnd(anchored, at);
                    if (fixing.Between.Count != (fixing.Anchored == null ? 2 : 0))
                        throw new Error(at + ": it is between " + fixing.Between.Count + " parts and " + (fixing.Anchored == null ? "not " : "") + "anchored. It is to be between two, or anchored by one");
                    output.Fixings.Add(fixing);
                }
            }
            if (root.TryGetValue("fixings_left_out", out var leftOut) && leftOut != null)
                foreach (var l in List(root, "fixings_left_out", where))
                {
                    var e = Object(l, where + ": a fixing that is left out");
                    output.FixingsLeftOut[Text(e, "id", where + ": a fixing that is left out")] = Text(e, "what", where + ": a fixing that is left out");
                }
        }

        static FixingEnd ReadEnd(object value, string at)
        {
            at += ", an end";
            var e = Object(value, at);
            var end = new FixingEnd
            {
                Path = ReadPath(e, at),
                Position = Numbers(e, "position", 3, at),
                Rotation = Numbers(e, "rotation", 4, at),
            };
            if (Math.Abs(Math.Sqrt(end.Rotation.Sum(r => r * r)) - 1) > 0.01) throw new Error(at + ": its rotation is no turn, its length is not 1");
            if (!e.TryGetValue("piece", out var piece) || piece == null) return end;
            var number = Number(e, "piece", at);
            if (number < 0 || number > int.MaxValue || number != Math.Floor(number)) throw new Error(at + ": \"piece\" is not a whole number from 0");
            end.Piece = (int)number;
            end.MadeFrom = Text(e, "made_from", at);
            return end;
        }

        static string[] ReadPath(Dictionary<string, object> e, string at)
        {
            var path = List(e, "path", at).Select(x => x as string ?? throw new Error(at + ": a step of its path is not a text")).ToArray();
            return path.Length > 0 ? path : throw new Error(at + ": its path is empty");
        }

        // The part that an end is on, by the ids of its path: the output that draws it, its node there, and the names of the
        // objects down to it, as Transform.Find takes them.
        public (Output Output, Node Node, string Names) PartOf(Output output, Fixing fixing, FixingEnd end) => PartAt(output, "the fixing \"" + fixing.Id + "\"", end.Path);

        (Output Output, Node Node, string Names) PartAt(Output output, string who, string[] path)
        {
            byId ??= Outputs.ToDictionary(o => o.Id);
            var at = output.File + ": " + who;
            var names = new List<string>();
            for (var step = 0; ; step++)
            {
                var isLast = step == path.Length - 1;
                if (!output.ById.TryGetValue(path[step], out var node) || (isLast ? node.MeshNode : node.Output) == null)
                    throw new Error(at + ": an end is on \"" + string.Join("\", \"", path) + "\", and \"" + path[step] + "\" is " + (isLast ? "no part that " + output.File + " draws" : "no occurrence of " + output.File));
                if (node.Parent != null) names.Add(output.PathOf(node));
                if (isLast) return (output, node, string.Join("/", names));
                output = byId[node.Output];
            }
        }

        // The id of each part of an output that is in pieces, with what it was made from and how many it has.
        public Dictionary<string, (string MadeFrom, int Count)> BrokenInto(Output output) =>
            output.Pieces == null ? new Dictionary<string, (string MadeFrom, int Count)>() : PiecesOf(output).Parts.ToDictionary(p => p.Id, p => (p.MadeFrom, p.Pieces.Count));

        // The number of a piece says nothing beside other pieces than those it was given with: one end that is of others, and none
        // of the fixings is used, nor of the rests. The parts in pieces of an output are asked for, since who asks may know them already.
        public void CheckCarriers(Output output, Func<Output, Dictionary<string, (string MadeFrom, int Count)>> brokenInto)
        {
            foreach (var fixing in output.Fixings)
                foreach (var end in fixing.Ends)
                {
                    var (of, node, _) = PartOf(output, fixing, end);
                    var isBroken = brokenInto(of).TryGetValue(node.Id, out var part);
                    if (isBroken ? end.MadeFrom != part.MadeFrom || end.Piece >= part.Count : end.MadeFrom != null)
                        throw new Error(output.File + ": the fixing \"" + fixing.Id + "\" is not of the pieces that this build has of the part \"" + node.Id + "\" of \"" + of.Id
                            + "\". The files are of two builds: run ka export --all --engine again");
                }
            CheckRests(output, brokenInto);
        }
    }
}
