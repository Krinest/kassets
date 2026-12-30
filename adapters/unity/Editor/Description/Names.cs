// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;

namespace Kassets
{
    public static class Names
    {
        // The disks take 255 bytes: room is left for a suffix, the extension and the .meta.
        public const int MaxBytes = 200;

        static readonly string[] Devices = { "CON", "PRN", "AUX", "NUL",
            "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
            "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9" };

        // A name that every system takes as a file name, and that Unity sees: it passes over a file
        // whose name begins with a point.
        public static string File(string name)
        {
            var clean = new string(name.Select(c => char.IsControl(c) || "/\\:*?\"<>|".IndexOf(c) >= 0 ? '_' : c).ToArray()).Trim().TrimEnd('.');
            if (clean.StartsWith(".", StringComparison.Ordinal)) clean = "_" + clean.Substring(1);
            if (Devices.Contains(clean.Split('.')[0].Trim(), StringComparer.OrdinalIgnoreCase)) clean = "_" + clean;
            if (clean.Length > MaxBytes) clean = clean.Substring(0, MaxBytes);
            while (Encoding.UTF8.GetByteCount(clean) > MaxBytes)
                clean = clean.Substring(0, clean.Length - (char.IsLowSurrogate(clean[clean.Length - 1]) ? 2 : 1));
            return clean.Length == 0 ? "_" : clean;
        }

        // The files of a folder, listed once for an export, and those that it makes there after. Many disks
        // hold only one of two files whose names differ by their case, or by how an accent is written, with
        // its letter or after it: a clone would lose the other, so such a name is taken, on every system.
        public sealed class Listed
        {
            readonly HashSet<string> files;

            public Listed(string folder)
            {
                files = new HashSet<string>(Directory.GetFiles(folder).Select(f => Same(Path.GetFileName(f))), StringComparer.OrdinalIgnoreCase);
            }

            public bool Has(string file) => files.Contains(Same(file));

            public void Add(string file) => files.Add(Same(file));

            static string Same(string file) => file.Normalize(NormalizationForm.FormC);
        }

        // A folder of the project, below Assets.
        public static bool InAssets(string folder)
        {
            var steps = folder.Split('/');
            return steps.Length > 1 && steps[0] == "Assets" && steps.All(s => s.Length > 0 && s != "." && s != "..");
        }

        // The path of a node of an FBX from the root of the model that Unity makes of it: the root of
        // the file, its first step, is that root itself, whatever its name. Empty for the root.
        public static string UnderRoot(string path)
        {
            var slash = path.IndexOf('/');
            return slash < 0 ? "" : path.Substring(slash + 1);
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
