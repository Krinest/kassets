// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;

namespace Kassets.Tests
{
    // The reading of a build, on those the tests in the editor read (Tests/Editor/Data~): build, written by
    // hand, and made/build and broken/build, that Kassets made.
    public static class BuildTests
    {
        internal static string Data(string build = "build")
        {
            for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir != null; dir = dir.Parent)
            {
                var data = Path.Combine(dir.FullName, "adapters", "unity", "Tests", "Editor", "Data~", build);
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
            Check.Equal("color", build.Pictures.Single(p => p.Id == "stone").Holds, "what a picture holds");
            Check.Equal("brass~orm", build.Materials.Single(m => m.Id == "brass").OrmMap, "the orm picture of a material");
            Check.Equal(null, build.Outputs[2].Model, "an output that draws nothing has no model");
            var gate = build.Outputs[3];
            Check.Equal("gate/sweep", gate.Nodes.Single(n => n.Id == "sweep").ShapeNode, "the mesh of a volume");
            Check.Equal("collision", gate.Nodes.Single(n => n.Id == "sweep").Role, "its role");
            Check.Equal("open", gate.Movements.Single().Clip, "the clip of a movement");
        }

        // To the thousandth, and 0 for -0.
        static string Numbers(params double[] all) =>
            all == null ? "-" : string.Join(" ", all.Select(n => (Math.Round(n, 3) + 0.0).ToString(CultureInfo.InvariantCulture)));

        // All that is read of a node, of a material and of a picture, each on a line.
        static string Line(Node n) => string.Join(" | ", n.Id, n.Parent ?? "-", n.Name, n.Kind, n.Role ?? "-", n.Output ?? "-",
            Numbers(n.Position), Numbers(n.Rotation), Numbers(n.Scale),
            n.MeshNode ?? "-", n.Materials == null ? "-" : string.Join(",", n.Materials), Numbers(n.Box), n.ShapeNode ?? "-");

        static string Line(MaterialEntry m) => string.Join(" | ", m.Id, m.Name, m.Transparency, Numbers(m.Color), Numbers(m.Emissive),
            Numbers(m.Metallic), Numbers(m.Roughness), m.Cutoff == null ? "-" : Numbers(m.Cutoff.Value), m.DoubleSided ? "two sides" : "one side",
            m.ColorMap ?? "-", m.NormalMap ?? "-", m.OrmMap ?? "-", m.EmissiveMap ?? "-");

        static string Line(Picture p) => string.Join(" | ", p.Id, p.File, p.Holds);

        static void Lines(string what, IEnumerable<string> got, params string[] expected) =>
            Check.Equal("\n" + string.Join("\n", expected) + "\n", "\n" + string.Join("\n", got) + "\n", what);

        // What is expected is what the scripts of made/project say.
        public static void a_build_that_kassets_made_is_read()
        {
            var build = Build.Read(Data(Path.Combine("made", "build")));
            Lines("the outputs", build.Outputs.Select(o => string.Join(" | ", o.Id, o.Name, o.File, o.Model ?? "-")),
                "parts/lamp | lamp | outputs/parts.lamp.json | models/parts.lamp.fbx",
                "parts/lamp~mirrored | lamp, mirrored | outputs/parts-lamp-mirrored-184910b1b7.json | models/parts-lamp-mirrored-184910b1b7.fbx",
                "gate | gate | outputs/gate.json | models/gate.fbx",
                "parts/crate~red | crate, red | outputs/parts-crate-red-d42e34cf91.json | models/parts-crate-red-d42e34cf91.fbx",
                "yard | yard | outputs/yard.json | models/yard.fbx");
            const string still = "0 0 0 1 | 1 1 1";
            Lines("the lamp", build.Outputs[0].Nodes.Select(it => Line(it)),
                " | - | lamp | part | - | - | 0 0 0 | " + still + " | - | - | - | -",
                "post |  | post | part | - | - | 0 0 0 | " + still + " | lamp/post | brass | - | -",
                "head |  | head | part | - | - | 0.3 3.1 0 | " + still + " | lamp/head | glass | - | -",
                "light |  | light | point | socket | - | 0.3 3 0 | " + still + " | - | - | - | -");
            Lines("the lamp in a mirror", build.Outputs[1].Nodes.Select(it => Line(it)),
                " | - | lamp | part | - | - | 0 0 0 | " + still + " | - | - | - | -",
                "post |  | post | part | - | - | 0 0 0 | " + still + " | lamp/post | brass | - | -",
                "head |  | head | part | - | - | -0.3 3.1 0 | " + still + " | lamp/head | glass | - | -",
                "light |  | light | point | socket | - | -0.3 3 0 | " + still + " | - | - | - | -");
            // The second leaf has the name that it has in the FBX, where a clip finds it.
            Lines("the gate", build.Outputs[2].Nodes.Select(it => Line(it)),
                " | - | gate | part | - | - | 0 0 0 | " + still + " | - | - | - | -",
                "leaf |  | leaf | part | - | - | -1 0 0 | " + still + " | gate/leaf | wire | - | -",
                "leaf#2 |  | leaf#2 | part | - | - | 1 0 0 | " + still + " | gate/leaf#2 | wire | - | -",
                "stop |  | stop | volume | collision | - | 0 0.2 0 | " + still + " | - | - | 0.2 0.4 0.6 | -",
                "sweep |  | sweep | volume | collision | - | 0 0 0 | " + still + " | - | - | - | gate/sweep");
            Lines("the crate", build.Outputs[3].Nodes.Select(it => Line(it)),
                " | - | crate | part | - | - | 0 0 0 | " + still + " | crate | oak~red | - | -");
            Lines("the yard", build.Outputs[4].Nodes.Select(it => Line(it)),
                " | - | yard | part | - | - | 0 0 0 | " + still + " | - | - | - | -",
                "café floor |  | café floor | part | - | - | 0 0 0 | " + still + " | yard/café floor | stone | - | -",
                "lamp_left |  | lamp_west | occurrence | - | parts/lamp | -3 0.2 1 | 0 0.707 0 0.707 | 1 1 1 | - | - | - | -",
                "lamp_east |  | lamp_east | occurrence | - | parts/lamp~mirrored | 3 0.2 1 | " + still + " | - | - | - | -",
                "gate |  | gate | occurrence | - | gate | 0 0.2 -1 | " + still + " | - | - | - | -",
                "crate_red |  | crate_red | occurrence | - | parts/crate~red | 2 0.2 0 | " + still + " | - | - | - | -");
            Lines("the movements", build.Outputs.SelectMany(o => o.Movements.Select(m => o.Id + " | " + m.Name + " | " + m.Clip)), "gate | open | open");
            Lines("the materials", build.Materials.Select(it => Line(it)),
                "brass | brass | opaque | 1 0.216 0 1 | 0 0 0 | 1 | 1 | - | one side | - | - | textures/brass_orm.png~as_data | -",
                "glass | glass | blend | 1 1 1 0.5 | 2 2 2 | 0 | 0.1 | - | one side | - | - | - | -",
                "oak~red | oak, red | opaque | 1 0 0 1 | 0 0 0 | 0 | 0.8 | - | one side | - | - | - | -",
                "stone | stone | opaque | 1 1 1 1 | 0 0 0 | 0 | 0.9 | - | one side | textures/stone_color.png | - | - | -",
                "wire | wire | mask | 1 1 1 1 | 0 0 0 | 1 | 0.4 | 0.5 | one side | textures/stone_color.png | - | - | -");
            Lines("the pictures", build.Pictures.Select(it => Line(it)),
                "textures/brass_orm.png~as_data | pictures/textures-brass-orm-png-as-data-a912ea4de6.png | data",
                "textures/stone_color.png | pictures/textures.stone_color.png | color");
        }

        // Kassets writes the index first with that mark, and again without it at the end.
        public static void a_build_that_is_not_finished_is_refused()
        {
            var message = Refused(With("index.json", "\"version\": 1,", "\"version\": 1, \"unfinished\": true,"));
            Check.That(message.Contains("not finished") && message.Contains("Export again from Kassets"), message);
        }

        public static void a_metal_or_a_roughness_out_of_its_range_is_refused()
        {
            var above = Refused(With("index.json", "\"roughness\": 0.9", "\"roughness\": 1.5"));
            Check.That(above.Contains("the material \"stone\"") && above.Contains("\"roughness\" is not from 0 to 1"), above);
            var below = Refused(With("index.json", "\"metallic\": 0, \"roughness\": 0.9", "\"metallic\": -1, \"roughness\": 0.9"));
            Check.That(below.Contains("\"metallic\" is not from 0 to 1"), below);
        }

        public static void a_volume_that_has_a_shape_is_known()
        {
            var folder = With("outputs/lamp.json", "\n  ],\n  \"movements\"",
                ",\n    { \"id\": \"reach\", \"parent\": \"\", \"name\": \"reach\", \"label\": null, \"kind\": \"volume\", \"role\": null,"
                + " \"position\": [0, 1, 0], \"rotation\": [0, 0, 0, 1], \"scale\": [1, 1, 1], \"box\": [1, 2, 1] }\n  ],\n  \"movements\"");
            try
            {
                var lamp = Build.Read(folder).Outputs[0];
                Check.Equal("reach", string.Join(",", lamp.Nodes.Where(n => n.Box != null).Select(n => n.Id)), "the volumes that are a box");
                Check.Equal(2.0, lamp.Nodes.Single(n => n.Id == "reach").Box[1], "its height");
            }
            finally
            {
                Directory.Delete(folder, true);
            }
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

        public static void a_build_that_was_never_made_says_the_command()
        {
            var folder = Copy();
            File.Delete(Path.Combine(folder, "index.json"));
            var message = Refused(folder);
            Check.That(message.Contains("index.json") && message.Contains("ka export --all --engine") && !message.Contains("stopped"), message);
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

        // A copy of the build where one text of one file is another.
        static string With(string file, string from, string to) => Copy((name, text) =>
        {
            if (name != file) return text;
            if (!text.Contains(from)) throw new Exception(file + " does not hold " + from);
            return text.Replace(from, to);
        });

        public static void a_path_that_leaves_the_build_is_refused()
        {
            foreach (var path in new[] { "", "/stone.png", "../stone.png", "pictures/../../stone.png", "pictures/./stone.png", "pictures//stone.png", "C:/stone.png", "pictures\\\\stone.png", "pictures/\\u0001.png" })
            {
                var message = Refused(With("index.json", "\"pictures/stone.png\"", "\"" + path + "\""));
                Check.That(message.Contains("the picture \"stone\"") && message.Contains("no path inside the build"), message);
            }
            var model = Refused(With("outputs/lamp.json", "\"models/lamp.fbx\"", "\"../lamp.fbx\""));
            Check.That(model.Contains("outputs/lamp.json") && model.Contains("no path inside the build"), model);
            var output = Refused(With("index.json", "\"outputs/gate.json\"", "\"../gate.json\""));
            Check.That(output.Contains("the output \"gate\"") && output.Contains("no path inside the build"), output);
        }

        public static void a_kind_of_file_that_is_not_expected_is_refused()
        {
            // Unity would compile it.
            var picture = Refused(With("index.json", "\"pictures/stone.png\"", "\"pictures/stone.cs\""));
            Check.That(picture.Contains("pictures/stone.cs") && picture.Contains(".png, .jpg or .jpeg"), picture);
            var model = Refused(With("outputs/lamp.json", "\"models/lamp.fbx\"", "\"models/lamp.dll\""));
            Check.That(model.Contains("models/lamp.dll") && model.Contains(".fbx"), model);
            var output = Refused(With("index.json", "\"outputs/gate.json\"", "\"outputs/gate.txt\""));
            Check.That(output.Contains("outputs/gate.txt") && output.Contains(".json"), output);
        }

        public static void a_file_that_is_not_in_the_build_is_told()
        {
            foreach (var file in new[] { "pictures/stone.png", "models/gate.fbx", "outputs/gate.json" })
            {
                var folder = Copy();
                File.Delete(Path.Combine(folder, file));
                var message = Refused(folder);
                Check.That(message.Contains(file) && message.Contains("is not there"), message);
            }
        }

        public static void a_link_in_a_build_is_refused()
        {
            var folder = Copy();
            var picture = Path.Combine(folder, "pictures", "stone.png");
            File.Delete(picture);
            File.CreateSymbolicLink(picture, Path.Combine(Data(), "pictures", "stone.png"));
            var message = Refused(folder);
            Check.That(message.Contains("pictures/stone.png") && message.Contains("link"), message);

            folder = Copy();
            var models = Path.Combine(folder, "models");
            Directory.Delete(models, true);
            Directory.CreateSymbolicLink(models, Path.Combine(Data(), "models"));
            message = Refused(folder);
            Check.That(message.Contains("models/lamp.fbx") && message.Contains("link"), message);
        }

        public static void half_a_letter_is_refused()
        {
            // Two of them are two texts, and one id once written in bytes.
            foreach (var half in new[] { "\\ud800", "\\udc00", "\\ud800a", "\\udc00\\ud800" })
            {
                var message = Refused(With("index.json", "\"name\": \"stone\"", "\"name\": \"" + half + "\""));
                Check.That(message.Contains("half a letter"), message);
            }
            Check.Equal("\ud83d\ude00", (string)Json.Parse("\"\\ud83d\\ude00\""), "a letter in two halves");
        }

        public static void an_output_that_places_itself_is_refused()
        {
            var message = Refused(With("outputs/place.json", "\"output\": \"yard\"", "\"output\": \"place\""));
            Check.That(message.Contains("outputs/place.json") && message.Contains("yard_south") && message.Contains("which is its own output"), message);
        }

        public static void a_root_that_has_an_id_is_refused()
        {
            var message = Refused(With("outputs/gate.json", "\"id\": \"\", \"parent\": null", "\"id\": \"gate\", \"parent\": null"));
            Check.That(message.Contains("outputs/gate.json") && message.Contains("the id of the root is \"gate\""), message);
        }

        public static void a_number_too_large_for_unity_is_refused()
        {
            var material = Refused(With("index.json", "\"roughness\": 0.9", "\"roughness\": 1e39"));
            Check.That(material.Contains("stone") && material.Contains("\"roughness\" is too large"), material);
            var place = Refused(With("outputs/lamp.json", "[0, 3.1, 0]", "[0, -1e300, 0]"));
            Check.That(place.Contains("head") && place.Contains("\"position\" is too large"), place);
        }

        public static void a_turn_whose_length_is_not_one_is_refused()
        {
            foreach (var turn in new[] { "[0, 1, 0, 1]", "[0, 0, 0, 0]" })
            {
                var message = Refused(With("outputs/place.json", "[0, 0.7071068, 0, 0.7071068]", turn));
                Check.That(message.Contains("yard_north") && message.Contains("turn"), message);
            }
        }

        // The build, whose lamp has the pieces of its post in a file, with what else its description says.
        static string Broken(byte[] pieces, string more = "")
        {
            var folder = With("outputs/lamp.json", "\"nodes\": [", "\"pieces\": { \"file\": \"pieces/lamp.pieces\", \"content\": \"c0\" },\n  " + more + "\"nodes\": [");
            if (pieces == null) return folder;
            Directory.CreateDirectory(Path.Combine(folder, "pieces"));
            File.WriteAllBytes(Path.Combine(folder, "pieces", "lamp.pieces"), pieces);
            return folder;
        }

        public static void the_pieces_of_an_output_are_read_with_the_build()
        {
            var folder = Broken(PiecesTests.Crate("post", "steel"), "\"not_broken\": [\"\", \"head\"],\n  ");
            try
            {
                foreach (var (file, from, to) in new[]
                {
                    ("outputs/lamp.json", "{ \"id\": \"post\",", "{ \"id\": \"post\", \"matter\": \"concrete\","),
                    ("index.json", "\"outputs\": [", "\"left_out\": { \"destruction\": [\"yard\"] }, \"outputs\": ["),
                })
                {
                    var path = Path.Combine(folder, file);
                    var text = File.ReadAllText(path);
                    Check.That(text.Contains(from), file + " does not hold " + from);
                    File.WriteAllText(path, text.Replace(from, to));
                }

                var build = Build.Read(folder);

                var lamp = build.Outputs[0];
                Check.Equal("pieces/lamp.pieces", lamp.Pieces, "the file");
                Check.Equal("c0", lamp.PiecesContent, "what tells it from another");
                Check.Equal(",head", string.Join(",", lamp.NotBroken), "what could not be broken, the root too");
                Check.Equal("concrete", lamp.Nodes.Single(n => n.Id == "post").Matter, "what a part is made of");
                Check.Equal(null, lamp.Nodes.Single(n => n.Id == "head").Matter, "a part whose matter is not said");
                Check.Equal("yard", string.Join(",", build.LeftOut), "what was left out by choice");
                Check.Equal("post", build.PiecesOf(lamp).Parts.Single().Id, "the part of the file");
            }
            finally
            {
                Directory.Delete(folder, true);
            }
        }

        // On a build that nothing breaks, whose lamp has no fixing and no rope either.
        public static void a_matter_alone_is_for_a_game()
        {
            Check.That(Build.Read(Data("build")).Outputs.All(o => !o.IsForGame && !o.OfMatter.Any()), "nothing is, without a matter");
            var folder = With("outputs/lamp.json", "{ \"id\": \"post\",", "{ \"id\": \"post\", \"matter\": \"timber\",");
            try
            {
                var build = Build.Read(folder);
                Check.Equal("parts/lamp", string.Join(",", build.Outputs.Where(o => o.IsForGame).Select(o => o.Id)), "what a game reads");
                Check.Equal("post timber", string.Join(",", build.Outputs[0].OfMatter.Select(n => build.Outputs[0].PathOf(n) + " " + n.Matter)), "the parts whose matter is said");
            }
            finally
            {
                Directory.Delete(folder, true);
            }
        }

        // Its steps are of a matter, and Kassets could not break them. Its floor is of none.
        public static void the_matter_of_a_part_that_is_not_broken_is_read()
        {
            var yard = Build.Read(Data(Path.Combine("broken", "build"))).Outputs.Single(o => o.Id == "yard");
            Check.Equal("steps", string.Join(",", yard.NotBroken), "what could not be broken");
            Check.Equal("post/column,bench,steps", string.Join(",", yard.OfMatter.Select(n => n.Id)), "in the order of the description");
        }

        public static void a_build_without_pieces_is_read_as_before()
        {
            foreach (var name in new[] { "build", Path.Combine("made", "build") })
            {
                var build = Build.Read(Data(name));
                Check.That(build.Outputs.All(o => o.Pieces == null && o.PiecesContent == null && o.NotBroken.Count == 0), name + ": no output has pieces");
                Check.That(build.Outputs.SelectMany(o => o.Nodes).All(n => n.Matter == null), name + ": no part has a matter");
                Check.Equal(0, build.LeftOut.Count, name + ": what was left out");
            }
        }

        public static void a_file_of_pieces_that_is_not_there_is_refused()
        {
            var gone = Refused(Broken(null));
            Check.That(gone.Contains("outputs/lamp.json: the pieces") && gone.Contains("pieces/lamp.pieces") && gone.Contains("is not there"), gone);
            // Unity would compile it.
            var script = Refused(With("outputs/lamp.json", "\"nodes\": [", "\"pieces\": { \"file\": \"pieces/lamp.cs\", \"content\": \"c0\" }, \"nodes\": ["));
            Check.That(script.Contains("pieces/lamp.cs") && script.Contains(".pieces"), script);
        }

        // The build is read, and its pieces are refused.
        static void PiecesRefused(byte[] pieces, params string[] said)
        {
            var folder = Broken(pieces);
            try
            {
                var build = Build.Read(folder);
                string message = null;
                try
                {
                    build.PiecesOf(build.Outputs[0]);
                }
                catch (Build.Error e)
                {
                    message = e.Message;
                }
                Check.That(message != null && message.Contains("pieces/lamp.pieces") && said.All(s => message.Contains(s)), "expected " + string.Join(", ", said) + ", got " + (message ?? "no refusal"));
            }
            finally
            {
                Directory.Delete(folder, true);
            }
        }

        public static void a_part_of_the_pieces_that_is_no_node_is_refused()
        {
            PiecesRefused(PiecesTests.Crate("beam", "steel"), "the part \"beam\"", "outputs/lamp.json");
            // A point is a node, and has nothing to break.
            PiecesRefused(PiecesTests.Crate("light", "steel"), "the part \"light\"");
        }

        public static void a_material_of_the_pieces_that_the_index_has_not_is_refused()
        {
            PiecesRefused(PiecesTests.Crate("post", "marble"), "the material \"marble\"", "index.json");
        }

        public static void the_material_of_the_inside_is_only_made_for_the_pieces()
        {
            string Ids(Build of) => string.Join(",", of.Materials.Select(m => m.Id)) + " " + string.Join(",", of.Pictures.Select(p => p.Id));
            const string Bump = "textures/bump_normal.png~as_normal";
            Build With(Action<Build> change)
            {
                var build = Build.Read(Data("broken/build"));
                change(build);
                build.LeaveOutInside();
                return build;
            }
            Check.Equal("plaster,stone " + Bump, Ids(With(b => { })), "nothing but the pieces wears the inside");
            Check.Equal("plaster,raw,stone " + Bump, Ids(With(b => b.Outputs[0].Nodes.First(n => n.Materials != null).Materials.Add("raw"))), "a part wears it by itself");
            // Its picture goes with it, and one that another material reads too stays.
            Check.Equal("plaster,stone " + Bump, Ids(With(b =>
            {
                b.Pictures.Add(new Picture { Id = "gravel", File = "pictures/gravel.png", Holds = "color" });
                var raw = b.Materials.Single(m => m.Id == "raw");
                (raw.ColorMap, raw.NormalMap) = ("gravel", Bump);
            })), "the pictures of the inside");
            // Without pieces, there is no inside: what no part wears is as it was.
            var whole = Build.Read(Data());
            var before = Ids(whole);
            whole.LeaveOutInside();
            Check.Equal(before, Ids(whole), "a build without pieces");
        }

        public static void two_materials_or_two_pictures_of_one_id_are_refused()
        {
            var material = Refused(With("index.json", "\"id\": \"glass\"", "\"id\": \"steel\""));
            Check.That(material.Contains("the material \"steel\"") && material.Contains("given twice"), material);
            var picture = Refused(With("index.json", "\"pictures\": [", "\"pictures\": [ { \"id\": \"stone\", \"file\": \"pictures/stone.png\", \"content\": \"p0\", \"holds\": \"data\" }, "));
            Check.That(picture.Contains("the picture \"stone\"") && picture.Contains("given twice"), picture);
        }
    }
}
