// SPDX-License-Identifier: MIT
#if KASSETS_PIECES
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;

namespace Kassets
{
    // What the export makes of the ropes of an output, and of what they are tied to, beside its pieces (docs/unity.md). The
    // reading of the build is in Description/Ropes.cs.
    sealed partial class Exporter
    {
        // The ropes that a game has, and that the build has no more. "going" are the fixings that go, which are told already.
        void CheckRopes(Export.Findings found, Output output, PiecesOfOutput asset, List<string> going)
        {
            if (asset == null) return;
            var ropes = asset.ropes.Select(r => r.id).Where(id => output.Ropes.All(r => r.Id != id)).ToList();
            if (ropes.Count > 0)
                found.Going.Add(Shown(output) + ": " + Counted(ropes.Count, "rope") + ", " + FewOf(ropes.Select(id => "\"" + id + "\"").ToList()) + ": its script does not draw " + (ropes.Count == 1 ? "it" : "them") + " any more");
            // What a rope that goes was tied to goes with it. Two ropes that are tied to each other have a tie each, with one id.
            var ties = asset.ties.Where(t => !going.Contains(t.id) && !ropes.Contains(t.ids[0]) && output.Ties.All(tie => tie.Id != t.id || !tie.Rope.SequenceEqual(t.ids))).Select(t => t.id).Distinct().ToList();
            if (ties.Count > 0)
                found.Going.Add(Shown(output) + ": what holds a rope by " + FewOf(ties.Select(id => "\"" + id + "\"").ToList()) + ": its script does not say it any more, or it does not hold, and ka export says why");
        }

        // All that RopesOf and TiesOf put in the asset.
        string RopesMadeOf(Output output)
        {
            var text = new StringBuilder();
            string Written(IEnumerable<double> numbers) => string.Join(" ", numbers.Select(n => n.ToString("R", CultureInfo.InvariantCulture)));
            foreach (var rope in output.Ropes)
                text.Append("rope\n").Append(rope.Id).Append('\n').Append(output.PathOf(output.ById[rope.Id])).Append('\n')
                    .Append(Written(rope.Line.SelectMany(p => p).Concat(rope.Metres).Append(rope.Width))).Append("\n\n");
            foreach (var tie in output.Ties)
            {
                var point = output.ById[tie.Id];
                text.Append("tie\n").Append(tie.Id).Append('\n').Append(output.PathOf(point)).Append('\n').Append(point.Role).Append('\n')
                    .Append(string.Join("\n", tie.Rope)).Append('\n').Append(build.RopeOf(output, tie).Names).Append('\n').Append(Written(new[] { tie.Along })).Append('\n');
                if (tie.Other != null)
                    text.Append(string.Join("\n", tie.Other.Path)).Append('\n').Append(build.OtherOf(output, tie).Names).Append('\n').Append(Written(tie.Other.Position.Concat(tie.Other.Rotation))).Append('\n');
                text.Append('\n');
            }
            return "\n" + Hash(Encoding.UTF8.GetBytes(text.ToString()));
        }

        RopeOfOutput[] RopesOf(Output output) => output.Ropes.Select(rope => new RopeOfOutput
        {
            id = rope.Id,
            path = output.PathOf(output.ById[rope.Id]),
            width = (float)rope.Width,
            line = rope.Line.Select(p => PositionOf(p)).ToArray(),
            metres = rope.Metres.Select(m => (float)m).ToArray(),
        }).ToArray();

        TieOfOutput[] TiesOf(Output output) => output.Ties.Select(tie => new TieOfOutput
        {
            id = tie.Id,
            path = output.PathOf(output.ById[tie.Id]),
            role = output.ById[tie.Id].Role ?? "",
            ids = tie.Rope,
            rope = build.RopeOf(output, tie).Names,
            along = (float)tie.Along,
            other = tie.Other == null ? new EndOfTie[0] : new[]
            {
                new EndOfTie { ids = tie.Other.Path, path = build.OtherOf(output, tie).Names, position = PositionOf(tie.Other.Position), rotation = RotationOf(tie.Other.Rotation) },
            },
        }).ToArray();
    }
}
#endif
