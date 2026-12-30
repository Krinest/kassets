// SPDX-License-Identifier: MIT
using System;
using System.Linq;

namespace Kassets
{
    public static class Names
    {
        // A name that every system takes as a file name.
        public static string File(string name)
        {
            var clean = new string(name.Select(c => c < 0x20 || "/\\:*?\"<>|".IndexOf(c) >= 0 ? '_' : c).ToArray()).Trim().TrimEnd('.');
            return clean.Length == 0 ? "_" : clean;
        }

        // The name, or the first of "name 2", "name 3"... that is not taken. Once given, it stays: the
        // files are found again by their guid, never by this name.
        public static string Free(string name, Func<string, bool> taken)
        {
            var clean = File(name);
            if (!taken(clean)) return clean;
            for (var i = 2; ; i++)
                if (!taken(clean + " " + i)) return clean + " " + i;
        }
    }
}
