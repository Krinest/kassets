// SPDX-License-Identifier: MIT
using System;
using System.IO;
using System.Linq;

namespace Kassets.Tests
{
    // The reading of what holds two parts together, on the yard of Data~/broken with the description of Data~/held, whose
    // column and two walls are bolted to the floor.
    public static class FixingsTests
    {
        const string Yard = "outputs/yard.json";
        const string WallMadeFrom = "7cbda2cd1216bf1bc63b83214bafdb1e5b9ed44cec9000453730d740b3d7dd2c";

        // What is done with a copy of that build, where one text of one file is another.
        internal static void With(string file, string from, string to, Action<string> does) => Over("broken", "held", folder =>
        {
            if (file != null)
            {
                var text = File.ReadAllText(Path.Combine(folder, file));
                Check.That(text.Contains(from), file + " does not hold " + from);
                File.WriteAllText(Path.Combine(folder, file), text.Replace(from, to));
            }
            does(folder);
        });

        // A copy of one build of Data~, with the files of another over it.
        static void Over(string build, string over, Action<string> does)
        {
            var folder = Path.Combine(Path.GetTempPath(), "kassets-build-" + Guid.NewGuid().ToString("N"));
            try
            {
                foreach (var data in new[] { BuildTests.Data(Path.Combine(build, "build")), BuildTests.Data(Path.Combine(over, "build")) })
                    foreach (var path in Directory.GetFiles(data, "*", SearchOption.AllDirectories))
                    {
                        var target = Path.Combine(folder, path.Substring(data.Length + 1));
                        Directory.CreateDirectory(Path.GetDirectoryName(target));
                        File.Copy(path, target, true);
                    }
                does(folder);
            }
            finally
            {
                if (Directory.Exists(folder)) Directory.Delete(folder, true);
            }
        }

        internal static void Refused(Action does, params string[] said)
        {
            string message = null;
            try
            {
                does();
            }
            catch (Build.Error e)
            {
                message = e.Message;
            }
            Check.That(message != null && said.All(s => message.Contains(s)), "expected " + string.Join(", ", said) + ", got " + (message ?? "no refusal"));
        }

        static void YardRefused(string from, string to, params string[] said) =>
            With(Yard, from, to, folder => Refused(() => Build.Read(folder), said.Prepend(Yard).ToArray()));

        static string Line(Build build, Output output, Fixing fixing, FixingEnd end)
        {
            var (of, node, names) = build.PartOf(output, fixing, end);
            return string.Join(" | ", string.Join(",", end.Path), of.Id, node.Id, names, string.Join(" ", end.Position.Concat(end.Rotation).Select(n => Math.Round(n, 3).ToString(System.Globalization.CultureInfo.InvariantCulture))),
                end.Piece.ToString(), end.MadeFrom == null ? "-" : end.MadeFrom.Substring(0, 4));
        }

        // What is expected is what the script of held/project says.
        public static void the_fixings_of_a_build_are_read() => With(null, null, null, folder =>
        {
            var build = Build.Read(folder);
            var yard = build.Outputs.Single(o => o.Id == "yard");
            Check.Equal("post/foot,bolt_column,bolt_wall,bolt_mirrored", string.Join(",", yard.Fixings.Select(f => f.Id)), "in the order of the build");
            Check.Equal(string.Join("\n",
                "post/column | yard | post/column | post/column | 0.1 0 0 0 0 0 1 | 0 | bc87",
                "floor | yard | floor | floor | -3.1 0 1.05 0 0 0 1 | -1 | -",
                "post/column | yard | post/column | post/column | -0.1 0 0.05 0 0 0 1 | 0 | bc87",
                "floor | yard | floor | floor | -1 0 -0.95 0 0 0.707 0.707 | -1 | -",
                "wall,body | parts/wall | body | wall/body | 0.5 0 0.05 0 0 0.707 0.707 | 2 | 7cbd",
                "floor | yard | floor | floor | 1 0 -0.95 0 0.707 0 0.707 | -1 | -",
                "wall_mirrored,body | parts/wall~mirrored | body | wall_mirrored/body | -0.5 0 0.05 0 0.707 0 0.707 | 2 | 198a"),
                string.Join("\n", yard.Fixings.SelectMany(f => f.Ends.Select(e => Line(build, yard, f, e)))), "the ends");
            Check.Equal("hook", string.Join(",", yard.FixingsLeftOut.Keys), "what does not hold");
            Check.That(yard.FixingsLeftOut["hook"].Contains("0.4 m from the part \"floor\""), yard.FixingsLeftOut["hook"]);
            // The numbers of the pieces are held against the files that Kassets made.
            build.CheckCarriers(yard, build.BrokenInto);
        });

        public static void the_role_of_a_fixing_is_not_said_to_do_nothing() => With(null, null, null, folder =>
        {
            var build = Build.Read(folder);
            Check.Equal(3, build.Outputs.Single(o => o.Id == "yard").Nodes.Count(n => n.Role == "bolt"), "the script says them");
            // The hook is too far from the floor to hold: its role is nowhere for a game.
            Check.Equal("hook", string.Join(",", build.RolesAlone.Select(n => n.Role)), "the roles that do nothing");
        });

        // The street of Data~/joined, over the build that Kassets makes of Data~/made. A root has an empty id and no name, and the
        // second leaf the name of its node in the FBX.
        public static void a_path_goes_through_two_occurrences_to_a_root_and_to_a_second_name() => Over("made", "joined", folder =>
        {
            var build = Build.Read(folder);
            string Lines(string id)
            {
                var output = build.Outputs.Single(o => o.Id == id);
                return string.Join("\n", output.Fixings.SelectMany(f => f.Ends.Select(e => Line(build, output, f, e))));
            }
            Check.Equal("yard,crate_red, | parts/crate~red |  | yard/crate_red | 0.3 0.3 0.1 0 0 0 1 | -1 | -\n"
                + "crate_wide, | parts/crate_wide.gltf |  | crate_wide | -0.3 0.3 0.1 0 0 0 1 | -1 | -", Lines("street"), "the tie");
            Check.Equal("leaf#2 | gate | leaf#2 | leaf#2 | 0 1 0 0 0 0 1 | -1 | -", Lines("gate"), "the hinge");
        });

        public static void an_anchor_is_no_fixing_that_lost_an_end()
        {
            With(null, null, null, folder =>
            {
                var foot = Build.Read(folder).Outputs.Single(o => o.Id == "yard").Fixings[0];
                Check.Equal(0, foot.Between.Count, "an anchor is between nothing");
                Check.That(foot.Anchored != null, "and has one end");
            });
            const string between = "\"between\":[{\"path\":[\"floor\"],\"position\":[-3.1,0,1.05],\"rotation\":[0,0,0,1]},";
            const string floor = "{\"path\":[\"floor\"],\"position\":[0,0,0],\"rotation\":[0,0,0,1]}";
            YardRefused(between, "\"between\":[", "bolt_column", "between 1 parts and not anchored");
            YardRefused(between, "\"anchored\":" + floor + "," + between, "bolt_column", "between 2 parts and anchored");
            YardRefused("\"to\":\"outside\",\"anchored\"", "\"to\":\"outside\",\"later\"", "post/foot", "between 0 parts and not anchored");
        }

        public static void an_end_on_what_is_not_there_is_refused()
        {
            YardRefused("\"path\":[\"wall\",\"body\"]", "\"path\":[\"wall\",\"beam\"]", "bolt_wall", "\"beam\" is no part that outputs/parts.wall.json draws");
            // The root of the wall draws nothing.
            YardRefused("\"path\":[\"wall\",\"body\"]", "\"path\":[\"wall\",\"\"]", "bolt_wall", "is no part");
            YardRefused("\"path\":[\"wall\",\"body\"]", "\"path\":[\"wall\"]", "bolt_wall", "\"wall\" is no part");
            YardRefused("\"path\":[\"wall\",\"body\"]", "\"path\":[\"bench\",\"body\"]", "bolt_wall", "\"bench\" is no occurrence");
            YardRefused("\"path\":[\"wall\",\"body\"]", "\"path\":[]", "bolt_wall", "its path is empty");
            YardRefused("{\"id\":\"bolt_wall\",\"between\"", "{\"id\":\"bench\",\"between\"", "bench", "no point has its id");
            YardRefused("{\"id\":\"bolt_wall\",\"between\"", "{\"id\":\"bolt_column\",\"between\"", "bolt_column", "given twice");
            YardRefused("\"piece\":2,", "\"piece\":2.5,", "bolt_wall", "\"piece\" is not a whole number");
            YardRefused("\"position\":[0.5,0,0.05],\"rotation\":[0,0,0.70710677,0.70710677]", "\"position\":[0.5,0,0.05],\"rotation\":[0,0,1,1]", "bolt_wall", "is no turn");
        }

        static void OfTwoBuilds(string file, string from, string to, params string[] said) => With(file, from, to, folder =>
        {
            var build = Build.Read(folder);
            var yard = build.Outputs.Single(o => o.Id == "yard");
            Refused(() => build.CheckCarriers(yard, build.BrokenInto), said.Append("of two builds").ToArray());
        });

        public static void fixings_of_other_pieces_are_refused_as_a_whole()
        {
            OfTwoBuilds(Yard, WallMadeFrom, WallMadeFrom.Replace('3', '4'), Yard, "bolt_wall", "\"body\" of \"parts/wall\"");
            // The wall has 12.
            OfTwoBuilds(Yard, "\"piece\":2,\"made_from\":\"" + WallMadeFrom, "\"piece\":12,\"made_from\":\"" + WallMadeFrom, "bolt_wall");
            // A part that breaks, whose end names no piece, and one that names a piece while nothing breaks.
            OfTwoBuilds(Yard, ",\"piece\":2,\"made_from\":\"" + WallMadeFrom + "\"", "", "bolt_wall");
            OfTwoBuilds("outputs/parts.wall.json", "\"pieces\": {", "\"later\": {", "bolt_wall");
        }

        public static void a_build_without_fixings_is_read_as_before()
        {
            foreach (var name in new[] { "build", Path.Combine("made", "build"), Path.Combine("broken", "build") })
            {
                var build = Build.Read(BuildTests.Data(name));
                Check.That(build.Outputs.All(o => o.Fixings.Count == 0 && o.FixingsLeftOut.Count == 0), name + ": nothing is held");
                Check.That(build.Outputs.All(o => o.IsForGame == (o.Pieces != null)), name + ": only pieces are for a game");
                Check.Equal(0, build.FixingsLeftOut.Count, name + ": nothing is left out");
            }
        }

        public static void fixings_that_the_project_leaves_out_are_known() =>
            With("index.json", "\"version\": 1,", "\"version\": 1, \"left_out\": { \"destruction\": [], \"fixings\": [\"yard\"] },", folder =>
            {
                var build = Build.Read(folder);
                Check.Equal("yard", string.Join(",", build.FixingsLeftOut), "what has fixings in its script");
                Check.Equal(0, build.LeftOut.Count, "nothing to break is left out");
            });
    }
}
