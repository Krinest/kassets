// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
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
            var silent = new[] { ".json", ".asmdef", ".meta", ".png", ".fbx", ".gltf", ".pieces", ".txt" };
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

        // They are installed apart, and one may be updated without the other. The package of the pieces was 0.1.0 before it had
        // the fixings: this one would not compile beside it.
        public static void the_package_of_the_pieces_is_known_from_the_version_that_has_the_fixings()
        {
            var adapters = Adapters();
            Dictionary<string, object> Read(string file) => (Dictionary<string, object>)Json.Parse(File.ReadAllText(file));
            foreach (var package in new[] { "unity", "unity-pieces" })
                Check.Equal("0.2.0", (string)Read(Path.Combine(adapters, package, "package.json"))["version"], package);
            var ranges = Directory.GetFiles(Path.Combine(adapters, "unity"), "*.asmdef", SearchOption.AllDirectories)
                .SelectMany(file => ((List<object>)Read(file)["versionDefines"]).Cast<Dictionary<string, object>>()
                    .Where(d => (string)d["name"] == "com.kassets.unity.pieces").Select(d => Path.GetFileName(file) + " " + d["expression"] + " " + d["define"]))
                .OrderBy(line => line, StringComparer.Ordinal);
            Check.Equal(string.Join("\n", new[] { "Kassets.Editor.Tests.asmdef", "Kassets.Editor.asmdef", "Kassets.Player.Tests.asmdef" }.Select(name => name + " [0.2.0,0.3.0) KASSETS_PIECES")),
                string.Join("\n", ranges), "the versions that each assembly knows");
        }
    }
}
