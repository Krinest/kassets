// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.Globalization;
using System.Text.RegularExpressions;

namespace Kassets
{
    // The fileIDs of a prefab saved as text, given others: the anchor of each object and the references
    // inside the file. A reference to another file, which has a guid, is left alone.
    public static class FileIds
    {
        static readonly Regex Ids = new Regex(@"(?<=^--- !u!\d+ &)-?\d+|(?<=\{fileID: )-?\d+(?=\})", RegexOptions.Multiline);

        static readonly Regex Anchors = new Regex(@"(?<=^--- !u!\d+ &)-?\d+", RegexOptions.Multiline);

        // A name may look like a reference, with more digits than an id: it is left alone.
        public static string Rewrite(string text, IReadOnlyDictionary<long, long> map) =>
            Ids.Replace(text, m => Id(m, out var id) && map.TryGetValue(id, out var given) ? given.ToString(CultureInfo.InvariantCulture) : m.Value);

        // The first id that two objects of the file would have once it is rewritten, or null.
        public static long? Twice(string text, IReadOnlyDictionary<long, long> map)
        {
            var seen = new HashSet<long>();
            foreach (Match m in Anchors.Matches(text))
            {
                if (!Id(m, out var id)) continue;
                if (map.TryGetValue(id, out var given)) id = given;
                if (!seen.Add(id)) return id;
            }
            return null;
        }

        static bool Id(Match m, out long id) => long.TryParse(m.Value, NumberStyles.Integer, CultureInfo.InvariantCulture, out id);
    }
}
