// SPDX-License-Identifier: MIT
using System;
using System.IO;
using System.Linq;

namespace Kassets.Tests
{
    // The reading of a build, on the one the tests in the editor read (Tests/Editor/Data~/build).
    public static class BuildTests
    {
        static string Data()
        {
            for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir != null; dir = dir.Parent)
            {
                var data = Path.Combine(dir.FullName, "adapters", "unity", "Tests", "Editor", "Data~", "build");
                if (Directory.Exists(data)) return data;
            }
            throw new Exception("the build of the tests is not found above " + AppContext.BaseDirectory);
        }

        // A copy of the build, changed by the test.
        static string Copy(Func<string, string, string> change = null)
        {
            var from = Data();
            var to = Path.Combine(Path.GetTempPath(), "kassets-build-" + Guid.NewGuid().ToString("N"));
            foreach (var file in Directory.GetFiles(from, "*", SearchOption.AllDirectories))
            {
                var name = file.Substring(from.Length + 1).Replace('\\', '/');
                var target = Path.Combine(to, name);
                Directory.CreateDirectory(Path.GetDirectoryName(target));
                if (change != null && name.EndsWith(".json")) File.WriteAllText(target, change(name, File.ReadAllText(file)));
                else File.Copy(file, target);
            }
            return to;
        }

        static string Refused(string folder)
        {
            try
            {
                Build.Read(folder);
            }
            catch (Build.Error e)
            {
                return e.Message;
            }
            finally
            {
                Directory.Delete(folder, true);
            }
            throw new Exception("the build was read");
        }

        public static void the_build_of_the_tests_is_read()
        {
            var build = Build.Read(Data());
            Check.Equal("parts/lamp,yard,place,gate", string.Join(",", build.Outputs.Select(o => o.Id)), "the outputs, in the order of the build");
            var yard = build.Outputs[1];
            Check.Equal("yard", yard.Name, "the name");
            Check.Equal("models/yard.fbx", yard.Model, "the model");
            var left = yard.Nodes.Single(n => n.Id == "lamp_left");
            Check.Equal("lamp_west", left.Name, "the name of an occurrence");
            Check.Equal("parts/lamp", left.Output, "what it places");
            Check.Equal(-3.0, left.Position[0], "its place");
            Check.Equal("yard/slab", yard.Nodes.Single(n => n.Id == "slab").MeshNode, "the node of a mesh");
            Check.Equal(",slab,lamp_left,lamp_right", string.Join(",", yard.Ordered().Select(n => n.Id)), "each node after its parent");
            Check.Equal("stone", build.Materials.Single(m => m.Id == "stone").ColorMap, "a picture of a material");
            Check.Equal("color", build.Pictures.Single().Holds, "what a picture holds");
            Check.Equal(null, build.Outputs[2].Model, "an output that draws nothing has no model");
        }

        public static void a_version_that_is_not_known_is_refused()
        {
            var message = Refused(Copy((name, text) => name == "outputs/lamp.json" ? text.Replace("\"version\": 1", "\"version\": 2") : text));
            Check.That(message.Contains("outputs/lamp.json") && message.Contains("version 2"), message);
        }

        public static void a_field_that_is_not_known_is_passed_over()
        {
            var folder = Copy((name, text) => text.Replace("\"version\": 1,", "\"version\": 1, \"later\": { \"a\": [1, 2] },"));
            try
            {
                Check.Equal(4, Build.Read(folder).Outputs.Count, "the outputs");
            }
            finally
            {
                Directory.Delete(folder, true);
            }
        }

        public static void a_build_that_was_stopped_is_told()
        {
            var folder = Copy();
            File.Delete(Path.Combine(folder, "index.json"));
            var message = Refused(folder);
            Check.That(message.Contains("index.json") && message.Contains("stopped"), message);
        }

        public static void an_output_after_one_that_places_it_is_refused()
        {
            var message = Refused(Copy((name, text) =>
            {
                if (name != "index.json") return text;
                // The lamp after the yard, which places it.
                var lines = text.Split('\n').ToList();
                var lamp = lines.FindIndex(l => l.Contains("\"id\": \"parts/lamp\""));
                var line = lines[lamp];
                lines.RemoveAt(lamp);
                lines.Insert(lamp + 1, line);
                return string.Join("\n", lines);
            }));
            Check.That(message.Contains("outputs/yard.json") && message.Contains("parts/lamp") && message.Contains("comes after it"), message);
        }

        public static void a_size_below_zero_is_refused()
        {
            var message = Refused(Copy((name, text) => name == "outputs/gate.json" ? text.Replace("\"position\": [1, 0, 0], \"rotation\": [0, 0, 0, 1], \"scale\": [1, 1, 1]", "\"position\": [1, 0, 0], \"rotation\": [0, 0, 0, 1], \"scale\": [-1, 1, 1]") : text));
            Check.That(message.Contains("leaf_right") && message.Contains("below 0"), message);
        }
    }
}
