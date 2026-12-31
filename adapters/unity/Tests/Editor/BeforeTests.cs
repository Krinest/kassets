// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using NUnit.Framework;
using UnityEditor;
using UnityEngine;

namespace Kassets.Tests
{
    // What the version of the package before the pieces wrote, kept in Data~/before: the SHA-256 of each file, a list for
    // each version of Unity and pipeline, since both write otherwise. This file needs nothing of the other tests: put
    // alone in the version before, and run with KASSETS_WRITE_BEFORE=1, it writes the list.
    public sealed class BeforeTests
    {
        const string Root = "Assets/KassetsTests";

        [Test]
        public void a_project_without_pieces_is_exported_as_before()
        {
            var data = Path.Combine(UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(Export).Assembly).resolvedPath, "Tests", "Editor", "Data~");
            var list = Path.Combine(data, "before", Application.unityVersion + (UnityEngine.Rendering.GraphicsSettings.currentRenderPipeline == null ? " built-in" : " urp") + ".txt");
            var writes = System.Environment.GetEnvironmentVariable("KASSETS_WRITE_BEFORE") == "1";
            Assume.That(writes || File.Exists(list), list + " is not there: KASSETS_WRITE_BEFORE=1, with the version before, writes it");

            var lines = new List<string>();
            // The first of them twice: a first export, then one that changes what is there.
            foreach (var builds in new[] { new[] { "build", "second" }, new[] { Path.Combine("made", "build") } })
            {
                var build = Path.Combine(Path.GetTempPath(), "kassets-build-" + System.Guid.NewGuid().ToString("N"));
                AssetDatabase.DeleteAsset(Root);
                try
                {
                    foreach (var name in builds)
                    {
                        Copy(Path.Combine(data, name), build);
                        Export.Run(new Folders { Build = build, Generated = Root + "/Kassets", Variants = Root + "/Prefabs" });
                        lines.AddRange(Directory.GetFiles(Root, "*", SearchOption.AllDirectories).Select(f => f.Replace('\\', '/')).OrderBy(f => f, System.StringComparer.Ordinal)
                            .Select(f => Hash(f) + " " + name.Replace('\\', '/') + " " + f));
                    }
                }
                finally
                {
                    AssetDatabase.DeleteAsset(Root);
                    Directory.Delete(build, true);
                }
            }

            if (writes)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(list));
                File.WriteAllText(list, string.Join("\n", lines) + "\n");
            }
            Assert.That(lines, Is.EqualTo(File.ReadAllLines(list)));
        }

        static void Copy(string from, string to)
        {
            foreach (var file in Directory.GetFiles(from, "*", SearchOption.AllDirectories))
            {
                var target = Path.Combine(to, file.Substring(from.Length + 1));
                Directory.CreateDirectory(Path.GetDirectoryName(target));
                File.Copy(file, target, true);
            }
        }

        static string Hash(string path)
        {
            using (var sha = SHA256.Create()) return string.Concat(sha.ComputeHash(File.ReadAllBytes(path)).Select(b => b.ToString("x2")));
        }
    }
}
