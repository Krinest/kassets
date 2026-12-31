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
            var asset = PiecesBefore(output);
            var kept = new HashSet<string>(output.Fixings.Select(f => f.Id));
            var going = (asset == null ? new FixingOfOutput[0] : asset.fixings).Select(f => f.id).Where(id => !kept.Contains(id)).ToList();
            // They are asked in a dialog, which has no room for a line each.
            var leftOut = going.Where(output.FixingsLeftOut.ContainsKey).ToList();
            var gone = going.Where(id => !output.FixingsLeftOut.ContainsKey(id)).ToList();
            // What holds a rope stays in the ties when the project leaves its fixing out, and the index does not name an output whose
            // fixings are all on ropes.
            foreach (var ids in gone.ToLookup(id => build.FixingsLeftOut.Contains(output.Id) || output.Ties.Any(t => t.Id == id)))
                found.Going.Add(Shown(output) + ": what is held by " + Counted(ids.Count(), "fixing") + ", " + FewOf(ids.Select(id => "\"" + id + "\"").ToList()) + ": "
                    + (ids.Key ? "the project of Kassets has destruction = false" : "its script does not say it any more"));
            // Each of these has a reason of its own, which is told once: there, or with what is said.
            var asked = leftOut.Take(3).ToList();
            foreach (var id in asked) found.Going.Add(Shown(output) + ": what is held by \"" + id + "\": " + output.FixingsLeftOut[id]);
            if (leftOut.Count > asked.Count)
                found.Going.Add(Shown(output) + ": what is held by " + Counted(leftOut.Count - asked.Count, "other fixing") + " that the build leaves out: the Console says why, for each");
            foreach (var pair in output.FixingsLeftOut.Where(p => !asked.Contains(p.Key))) found.Said.Add(output.File + ": " + pair.Value + ". The game does not have it");
            CheckRopes(found, output, asset, going);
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

        // All that FixingsOf puts in the asset.
        string FixingsMadeOf(Output output)
        {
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
