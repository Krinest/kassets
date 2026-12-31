// SPDX-License-Identifier: MIT
using System;
using System.IO;
using System.Linq;

namespace Kassets.Tests
{
    public static class LicenceTests
    {
        static string Adapters()
        {
            for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir != null; dir = dir.Parent)
                if (Directory.Exists(Path.Combine(dir.FullName, "adapters", "unity"))) return Path.Combine(dir.FullName, "adapters");
            throw new Exception("the folder adapters is not found above " + AppContext.BaseDirectory);
        }

        // A file whose format has comments says it at its head. The others (JSON, the .meta of Unity,
        // pictures, models, pieces) cannot: the LICENSE of their adapter says it, and package.json.
        public static void every_file_of_an_adapter_says_mit()
        {
            var adapters = Adapters();
            var said = new[] { ".cs", ".csproj", ".luau", ".kasset", ".toml", ".sh", ".md", ".shader" };
            var silent = new[] { ".json", ".asmdef", ".meta", ".png", ".fbx", ".pieces", ".txt" };
            var wrong = new System.Collections.Generic.List<string>();
            var files = Directory.GetFiles(adapters, "*", SearchOption.AllDirectories)
                .Where(f => !f.Split(Path.DirectorySeparatorChar).Any(p => p == "bin" || p == "obj")).ToList();
            foreach (var file in files)
            {
                var name = Path.GetFileName(file);
                var extension = Path.GetExtension(file).ToLowerInvariant();
                if (name == "LICENSE")
                {
                    if (!File.ReadAllText(file).StartsWith("MIT License")) wrong.Add(file + ": not the MIT licence");
                }
                else if (said.Contains(extension))
                {
                    var head = File.ReadLines(file).Take(3);
                    if (!head.Any(l => l.Contains("SPDX-License-Identifier: MIT"))) wrong.Add(file + ": no SPDX-License-Identifier: MIT at its head");
                }
                else if (!silent.Contains(extension)) wrong.Add(file + ": a kind of file that nobody said how it says its licence");
            }
            foreach (var adapter in Directory.GetDirectories(adapters))
            {
                if (!File.Exists(Path.Combine(adapter, "LICENSE"))) wrong.Add(adapter + ": no LICENSE");
                var package = Path.Combine(adapter, "package.json");
                if (File.Exists(package) && !(Json.Parse(File.ReadAllText(package)) is System.Collections.Generic.Dictionary<string, object> p
                    && p.TryGetValue("license", out var l) && (l as string) == "MIT"))
                    wrong.Add(package + ": its license is not MIT");
            }
            Check.That(files.Count > 10, "only " + files.Count + " files found in " + adapters);
            Check.That(wrong.Count == 0, string.Join("\n", wrong));
        }
    }
}
