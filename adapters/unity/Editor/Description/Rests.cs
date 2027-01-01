// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;

namespace Kassets
{
    // Two parts that both break, and the pieces of one that touch pieces of the other (docs/pieces.md), in the space of Kassets.
    public sealed class Rest
    {
        // The first is first in the order of the nodes. Each has the ids of its path, as an end of a fixing, and a madeFrom.
        public FixingEnd[] Between;
        // For each two pieces that touch: the piece of the first part, that of the second, the area, the centre and the direction,
        // in the space of the node of the first part.
        public List<double[]> Pieces = new List<double[]>();
    }

    // All that the package reads of what rests on what in a build.
    public sealed partial class Build
    {
        static void ReadRests(Dictionary<string, object> root, Output output, string where)
        {
            if (!root.TryGetValue("rests", out var rests) || rests == null) return;
            foreach (var r in List(root, "rests", where))
            {
                var e = Object(r, where + ": a rest");
                var at = where + ": the rest " + (output.Rests.Count + 1);
                var between = List(e, "between", at);
                if (between.Count != 2) throw new Error(at + " is between " + between.Count + " parts, and not two");
                var rest = new Rest
                {
                    Between = between.Select(b =>
                    {
                        var part = Object(b, at + ", a part");
                        return new FixingEnd { Path = ReadPath(part, at + ", a part"), MadeFrom = Text(part, "made_from", at + ", a part") };
                    }).ToArray(),
                };
                foreach (var p in List(e, "pieces", at))
                {
                    var row = Numbers(new Dictionary<string, object> { ["pieces"] = p }, "pieces", 9, at + ", a row");
                    if (!IsPiece(row[0]) || !IsPiece(row[1])) throw new Error(at + ": the number of a piece is not a whole number from 0");
                    if (row[2] < 0) throw new Error(at + ": an area is below 0");
                    if (Math.Abs(Math.Sqrt(row[6] * row[6] + row[7] * row[7] + row[8] * row[8]) - 1) > 0.01) throw new Error(at + ": a direction is not of length 1");
                    rest.Pieces.Add(row);
                }
                output.Rests.Add(rest);
            }
        }

        static bool IsPiece(double number) => number >= 0 && number <= int.MaxValue && number == Math.Floor(number);

        // The part of a rest, as that of an end of a fixing.
        public (Output Output, Node Node, string Names) PartOf(Output output, Rest rest, int side) => PartAt(output, "the rest " + (output.Rests.IndexOf(rest) + 1), rest.Between[side].Path);

        // A rest names the pieces of two parts that both break, of this build: a number of another would be another piece.
        void CheckRests(Output output, Func<Output, Dictionary<string, (string MadeFrom, int Count)>> brokenInto)
        {
            foreach (var rest in output.Rests)
                for (var side = 0; side < 2; side++)
                {
                    var (of, node, _) = PartOf(output, rest, side);
                    if (!brokenInto(of).TryGetValue(node.Id, out var part) || rest.Between[side].MadeFrom != part.MadeFrom || rest.Pieces.Any(row => row[side] >= part.Count))
                        throw new Error(output.File + ": the rest " + (output.Rests.IndexOf(rest) + 1) + " is not of the pieces that this build has of the part \"" + node.Id + "\" of \"" + of.Id
                            + "\". The files are of two builds: run ka export --all --engine again");
                }
        }
    }
}
