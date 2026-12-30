// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;

namespace Kassets
{
    // What the package keeps of a base, in the userData of its .meta: the output it is of, the guid of
    // its variant, and the fileID of the object of each identity. Nothing is put on the objects.
    public sealed class Record
    {
        public const string Mark = "kassets";
        public string Output, Variant;
        public SortedDictionary<string, long> Objects = new SortedDictionary<string, long>(System.StringComparer.Ordinal);

        // Null when the userData is not one of the package.
        public static Record Read(string userData)
        {
            if (string.IsNullOrEmpty(userData)) return null;
            Dictionary<string, object> root;
            try
            {
                root = Json.Parse(userData) as Dictionary<string, object>;
            }
            catch (Json.Error)
            {
                return null;
            }
            if (root == null || !(root.TryGetValue(Mark, out var v) && v is double version && version == 1)) return null;
            var record = new Record { Output = root.TryGetValue("output", out var o) ? o as string : null, Variant = root.TryGetValue("variant", out var g) ? g as string : null };
            if (record.Output == null) return null;
            if (root.TryGetValue("objects", out var objects) && objects is Dictionary<string, object> map)
                foreach (var pair in map)
                    if (pair.Value is string s && long.TryParse(s, NumberStyles.Integer, CultureInfo.InvariantCulture, out var id))
                        record.Objects[pair.Key] = id;
            return record;
        }

        // One line, the identities in order: the same record is the same text. The ids are texts, which
        // a double would round.
        public string Write()
        {
            var sb = new StringBuilder("{\"" + Mark + "\":1,\"output\":");
            Quote(sb, Output);
            sb.Append(",\"variant\":");
            Quote(sb, Variant);
            sb.Append(",\"objects\":{");
            sb.Append(string.Join(",", Objects.Select(p =>
            {
                var item = new StringBuilder();
                Quote(item, p.Key);
                item.Append(":\"").Append(p.Value.ToString(CultureInfo.InvariantCulture)).Append('"');
                return item.ToString();
            })));
            sb.Append("}}");
            return sb.ToString();
        }

        internal static void Quote(StringBuilder sb, string text)
        {
            if (text == null) { sb.Append("null"); return; }
            sb.Append('"');
            foreach (var c in text)
            {
                if (c == '"' || c == '\\') sb.Append('\\').Append(c);
                else if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4", CultureInfo.InvariantCulture));
                else sb.Append(c);
            }
            sb.Append('"');
        }
    }
}
