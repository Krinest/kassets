// SPDX-License-Identifier: MIT
#if KASSETS_PIECES
using System.Globalization;
using System.Linq;
using System.Text;
using UnityEngine;

namespace Kassets
{
    // What the export makes of the pieces of two parts that rest on one another, beside the pieces of the output (docs/unity.md).
    // The reading of the build is in Description/Rests.cs.
    sealed partial class Exporter
    {
        // All that RestsOf puts in the asset. Nothing when there is none: an asset of a build of before is not written again.
        string RestsMadeOf(Output output)
        {
            if (output.Rests.Count == 0) return "";
            var text = new StringBuilder();
            foreach (var rest in output.Rests)
            {
                for (var side = 0; side < 2; side++)
                    text.Append(string.Join("\n", rest.Between[side].Path)).Append('\n').Append(build.PartOf(output, rest, side).Names).Append('\n').Append(rest.Between[side].MadeFrom).Append('\n');
                foreach (var row in rest.Pieces) text.Append(string.Join(" ", row.Select(n => n.ToString("R", CultureInfo.InvariantCulture)))).Append('\n');
                text.Append('\n');
            }
            return "\nrests " + Hash(Encoding.UTF8.GetBytes(text.ToString()));
        }

        RestOfOutput[] RestsOf(Output output) => output.Rests.Select(rest => new RestOfOutput
        {
            between = Enumerable.Range(0, 2).Select(side => new PartOfRest
            {
                ids = rest.Between[side].Path,
                path = build.PartOf(output, rest, side).Names,
                madeFrom = rest.Between[side].MadeFrom,
            }).ToArray(),
            pieces = rest.Pieces.Select(row => new PiecesThatTouch
            {
                first = (int)row[0],
                second = (int)row[1],
                area = (float)row[2],
                // As the centres and the directions of the contacts of a part.
                centre = new Vector3(0f - (float)row[3], (float)row[4], (float)row[5]),
                direction = new Vector3(0f - (float)row[6], (float)row[7], (float)row[8]),
            }).ToArray(),
        }).ToArray();
    }
}
#endif
