// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Kassets
{
    // A part of an output that only pulls (docs/ropes.md), in the space of Kassets.
    public sealed class Rope
    {
        // That of the node of its part.
        public string Id;
        public double Width;
        // The points of its line, in the space of that node, and how many metres of rope there are before each.
        public List<double[]> Line = new List<double[]>();
        public List<double> Metres = new List<double>();
    }

    // What a rope is tied to by a point of an output.
    public sealed class Tie
    {
        // That of the node of its point.
        public string Id;
        // The rope, by the ids of a path, as that of the end of a fixing, and how many metres along it. A Kassets of now also gives
        // the "position" there, which is not read: the line has it.
        public string[] Rope;
        public double Along;
        // The place on the part at the other end, null for what is outside.
        public FixingEnd Other;
    }

    // All that the package reads of the ropes of a build.
    public sealed partial class Build
    {
        static void ReadRopes(Dictionary<string, object> root, Output output, string where)
        {
            if (root.TryGetValue("ropes", out var ropes) && ropes != null)
                foreach (var r in List(root, "ropes", where))
                {
                    var e = Object(r, where + ": a rope");
                    var rope = new Rope { Id = Text(e, "id", where + ": a rope") };
                    var at = where + ": the rope \"" + rope.Id + "\"";
                    if (output.Ropes.Any(other => other.Id == rope.Id)) throw new Error(at + " is given twice");
                    if (!output.ById.TryGetValue(rope.Id, out var node) || node.MeshNode == null) throw new Error(at + ": no part that is drawn has its id");
                    rope.Width = Number(e, "width", at);
                    if (rope.Width <= 0) throw new Error(at + ": its width is not above 0");
                    foreach (var p in List(e, "line", at))
                    {
                        var point = Numbers(new Dictionary<string, object> { ["line"] = p }, "line", 4, at + ", a point");
                        if (rope.Metres.Count == 0 ? point[3] != 0 : point[3] <= rope.Metres[rope.Metres.Count - 1])
                            throw new Error(at + ": the metres of its line do not go up from 0");
                        rope.Line.Add(point.Take(3).ToArray());
                        rope.Metres.Add(point[3]);
                    }
                    if (rope.Line.Count < 2) throw new Error(at + ": its line has less than two points");
                    output.Ropes.Add(rope);
                }
            if (root.TryGetValue("ties", out var ties) && ties != null)
                foreach (var t in List(root, "ties", where))
                {
                    var e = Object(t, where + ": a tie");
                    var tie = new Tie { Id = Text(e, "id", where + ": a tie") };
                    var at = where + ": the tie \"" + tie.Id + "\"";
                    if (!output.ById.TryGetValue(tie.Id, out var point) || point.Kind != "point") throw new Error(at + ": no point has its id");
                    var rope = Object(e.TryGetValue("rope", out var on) ? on : null, at + ": \"rope\"");
                    tie.Rope = ReadPath(rope, at + ", its rope");
                    tie.Along = Number(rope, "along", at + ", its rope");
                    if (e.TryGetValue("other", out var other) && other != null) tie.Other = ReadEnd(other, at);
                    else if (OptionalText(e, "to", at) != "outside") throw new Error(at + ": it is tied to nothing, neither to a part nor outside");
                    output.Ties.Add(tie);
                }
        }

        // The object of what a tie names, and that it names a rope, and a place on it.
        void CheckTies(Output output)
        {
            foreach (var tie in output.Ties)
            {
                var (of, node, _) = RopeOf(output, tie);
                var rope = of.Ropes.Find(r => r.Id == node.Id);
                var at = output.File + ": the tie \"" + tie.Id + "\"";
                if (rope == null) throw new Error(at + ": \"" + node.Id + "\" is no rope of \"" + of.Id + "\"");
                // What is written has the fewest digits of a number of 32 bits.
                if (tie.Along < 0 || (float)tie.Along > (float)rope.Metres[rope.Metres.Count - 1]) throw new Error(at + ": the rope \"" + node.Id + "\" has no place at " + tie.Along.ToString(CultureInfo.InvariantCulture) + " m");
                if (tie.Other != null) OtherOf(output, tie);
            }
        }

        public (Output Output, Node Node, string Names) RopeOf(Output output, Tie tie) => PartAt(output, "the tie \"" + tie.Id + "\"", tie.Rope);

        public (Output Output, Node Node, string Names) OtherOf(Output output, Tie tie) => PartAt(output, "the tie \"" + tie.Id + "\"", tie.Other.Path);
    }
}
