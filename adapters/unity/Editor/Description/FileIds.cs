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

        public static string Rewrite(string text, IReadOnlyDictionary<long, long> map) =>
            Ids.Replace(text, m => map.TryGetValue(long.Parse(m.Value, CultureInfo.InvariantCulture), out var id) ? id.ToString(CultureInfo.InvariantCulture) : m.Value);
    }
}
