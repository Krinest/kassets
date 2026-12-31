// SPDX-License-Identifier: MIT
#if KASSETS_PIECES
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using UnityEditor;

namespace Kassets
{
    // What the export makes of what holds the parts of an output, beside its pieces (docs/unity.md). The reading of the
    // build is in Description/Fixings.cs.
    sealed partial class Exporter
    {
        readonly Dictionary<string, Dictionary<string, (string MadeFrom, int Count)>> brokenInto = new Dictionary<string, Dictionary<string, (string MadeFrom, int Count)>>();

        // From its asset when that is the one of this build: the file is then not read.
        Dictionary<string, (string MadeFrom, int Count)> BrokenInto(Output output)
        {
            if (brokenInto.TryGetValue(output.Id, out var parts)) return parts;
            var path = output.Pieces == null ? null : Existing(Ids.Guid("pieces", output.Id));
            var asset = path != null && ArePieces(path, output) ? AssetDatabase.LoadAssetAtPath<PiecesOfOutput>(path) : null;
            if (asset == null) parts = build.BrokenInto(output);
            else parts = asset.parts.ToDictionary(p => p.id, p => (p.madeFrom, p.pieces.Length));
            return brokenInto[output.Id] = parts;
        }

        void CheckFixings(Export.Findings found, Output output)
        {
            foreach (var what in output.FixingsLeftOut.Values) found.Said.Add(output.File + ": " + what + ". The game does not have it");
            var before = PiecesBefore(output) is PiecesAndFixings held && held != null ? held.fixings : new FixingOfOutput[0];
            var kept = new HashSet<string>(output.Fixings.Select(f => f.Id));
            foreach (var fixing in before.Where(f => !kept.Contains(f.id)))
                found.Going.Add(Shown(output) + ": what is held by \"" + fixing.id + "\": "
                    + (build.FixingsLeftOut.Contains(output.Id) ? "the project of Kassets has destruction = false"
                        : output.FixingsLeftOut.TryGetValue(fixing.id, out var why) ? why : "its script does not say it any more"));
            try
            {
                build.CheckCarriers(output, BrokenInto);
            }
            catch (Build.Error e)
            {
                // A file of pieces that is wrong is said once, whatever is held by it.
                if (!found.Stops.Contains(e.Message)) found.Stops.Add(e.Message);
            }
        }

        // All that FixingsOf puts in the asset, empty for an output that has none: its asset is then as before there were any.
        string FixingsMadeOf(Output output)
        {
            if (output.Fixings.Count == 0) return "";
            var text = new StringBuilder();
            foreach (var fixing in output.Fixings)
            {
                var point = output.ById[fixing.Id];
                text.Append(fixing.Id).Append('\n').Append(output.PathOf(point)).Append('\n').Append(point.Role).Append('\n').Append(fixing.Anchored == null ? "between\n" : "anchored\n");
                foreach (var end in fixing.Ends)
                    text.Append(string.Join("\n", end.Path)).Append('\n').Append(build.PartOf(output, fixing, end).Names).Append('\n')
                        .Append(string.Join(" ", end.Position.Concat(end.Rotation).Append((double)end.Piece).Select(n => n.ToString("R", CultureInfo.InvariantCulture)))).Append('\n').Append(end.MadeFrom).Append('\n');
                text.Append('\n');
            }
            return "\n" + Hash(Encoding.UTF8.GetBytes(text.ToString()));
        }

        FixingOfOutput[] FixingsOf(Output output) => output.Fixings.Select(fixing => new FixingOfOutput
        {
            id = fixing.Id,
            path = output.PathOf(output.ById[fixing.Id]),
            role = output.ById[fixing.Id].Role ?? "",
            between = fixing.Between.Select(end => EndOf(output, fixing, end)).ToArray(),
            anchored = fixing.Anchored == null ? new EndOfFixing[0] : new[] { EndOf(output, fixing, fixing.Anchored) },
        }).ToArray();

        EndOfFixing EndOf(Output output, Fixing fixing, FixingEnd end) => new EndOfFixing
        {
            ids = end.Path,
            path = build.PartOf(output, fixing, end).Names,
            position = PositionOf(end.Position),
            rotation = RotationOf(end.Rotation),
            piece = end.Piece,
            madeFrom = end.MadeFrom ?? "",
        };
    }
}
#endif
