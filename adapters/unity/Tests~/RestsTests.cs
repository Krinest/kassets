// SPDX-License-Identifier: MIT
using System.IO;
using System.Linq;

namespace Kassets.Tests
{
    // The reading of the pieces of two parts that rest on one another, on the yard of Data~/broken with the description of
    // Data~/held, which has none: a rest is written in it, between the wall and the same wall in a mirror, two models that the
    // yard places. Where they are does not matter here.
    public static class RestsTests
    {
        const string Yard = "outputs/yard.json";
        const string WallMadeFrom = "7cbda2cd1216bf1bc63b83214bafdb1e5b9ed44cec9000453730d740b3d7dd2c";
        const string MirroredMadeFrom = "198ae5f4596e4692281544e4cc84013dcafefddd18c3155d0a2fb365b8bdd232";
        const string Rows = "[[2,0,0.25,0.5,1,0.05,0,1,0],[3,1,0.125,-0.5,1,0.05,1,0,0]]";

        static string Rest(string between, string rows = Rows) => "\n  \"rests\": [\n    {\"between\":" + between + ",\"pieces\":" + rows + "}\n  ],\n  \"not_broken\"";

        const string Between = "[{\"path\":[\"wall\",\"body\"],\"made_from\":\"" + WallMadeFrom + "\"},{\"path\":[\"wall_mirrored\",\"body\"],\"made_from\":\"" + MirroredMadeFrom + "\"}]";

        static void WithRest(string between, string rows, System.Action<string> does) => FixingsTests.With(Yard, "\n  \"not_broken\"", Rest(between, rows), does);

        static void Refused(string between, string rows, params string[] said) =>
            WithRest(between, rows, folder => FixingsTests.Refused(() => Build.Read(folder), said.Prepend(Yard).ToArray()));

        static void OfTwoBuilds(string between, string rows, params string[] said) => WithRest(between, rows, folder =>
        {
            var build = Build.Read(folder);
            var yard = build.Outputs.Single(o => o.Id == "yard");
            FixingsTests.Refused(() => build.CheckCarriers(yard, build.BrokenInto), said.Append("of two builds").ToArray());
        });

        public static void a_rest_between_two_models_placed_by_a_third_is_read() => WithRest(Between, Rows, folder =>
        {
            var build = Build.Read(folder);
            var yard = build.Outputs.Single(o => o.Id == "yard");
            var rest = yard.Rests.Single();
            Check.Equal("wall,body | wall_mirrored,body", string.Join(" | ", rest.Between.Select(p => string.Join(",", p.Path))), "the ids, through the occurrences");
            Check.Equal("parts/wall body wall/body | parts/wall~mirrored body wall_mirrored/body",
                string.Join(" | ", Enumerable.Range(0, 2).Select(side => build.PartOf(yard, rest, side)).Select(p => p.Output.Id + " " + p.Node.Id + " " + p.Names)), "the parts");
            Check.Equal(WallMadeFrom + " " + MirroredMadeFrom, string.Join(" ", rest.Between.Select(p => p.MadeFrom)), "what they are made from");
            Check.Equal("2 0 0.25 0.5 1 0.05 0 1 0\n3 1 0.125 -0.5 1 0.05 1 0 0",
                string.Join("\n", rest.Pieces.Select(row => string.Join(" ", row.Select(n => n.ToString(System.Globalization.CultureInfo.InvariantCulture))))),
                "the rows, in the axes of Kassets: the export turns them");
            Check.That(yard.IsForGame, "the yard has something for a game");
            Check.That(build.Outputs.Where(o => o.Id != "yard").All(o => o.Rests.Count == 0), "the walls say nothing of it");
            // The numbers of the pieces are held against the files that Kassets made.
            build.CheckCarriers(yard, build.BrokenInto);
        });

        // Something of the yard that nothing else would have a game read: the rests alone are for one.
        public static void a_rest_alone_is_for_a_game() => WithRest(Between, Rows, folder =>
        {
            var yard = Build.Read(folder).Outputs.Single(o => o.Id == "yard");
            yard.Pieces = null;
            yard.Fixings.Clear();
            yard.Nodes.ForEach(n => n.Matter = null);
            Check.That(yard.IsForGame, "its rests");
        });

        public static void a_wrong_rest_is_refused()
        {
            const string row = "[[2,0,0.25,0.5,1,0.05,0,1,0]]";
            Refused("[{\"path\":[\"wall\",\"body\"],\"made_from\":\"" + WallMadeFrom + "\"}]", row, "the rest 1 is between 1 parts, and not two");
            Refused(Between, "[[2,0,0.25,0.5,1,0.05,0,1]]", "the rest 1, a row", "is not 9 numbers");
            Refused(Between, "[[2.5,0,0.25,0.5,1,0.05,0,1,0]]", "the rest 1", "not a whole number");
            Refused(Between, "[[2,-1,0.25,0.5,1,0.05,0,1,0]]", "the rest 1", "not a whole number");
            Refused(Between, "[[2,0,-0.25,0.5,1,0.05,0,1,0]]", "the rest 1", "area is below 0");
            Refused(Between, "[[2,0,0.25,0.5,1,0.05,0,2,0]]", "the rest 1", "not of length 1");
            Refused(Between.Replace("\"wall\",\"body\"", "\"wall\",\"beam\""), row, "the rest 1", "\"beam\" is no part that outputs/parts.wall.json draws");
            Refused(Between.Replace("\"wall\",\"body\"", ""), row, "the rest 1", "its path is empty");
            Refused(Between.Replace(",\"made_from\":\"" + WallMadeFrom + "\"", ""), row, "the rest 1", "\"made_from\" is not a text");
        }

        public static void a_rest_of_other_pieces_is_refused_as_a_whole()
        {
            OfTwoBuilds(Between.Replace(WallMadeFrom, WallMadeFrom.Replace('3', '4')), Rows, Yard, "the rest 1", "\"body\" of \"parts/wall\"");
            // The wall has 12.
            OfTwoBuilds(Between, "[[12,0,0.25,0.5,1,0.05,0,1,0]]", "the rest 1", "\"body\" of \"parts/wall\"");
            OfTwoBuilds(Between, "[[0,12,0.25,0.5,1,0.05,0,1,0]]", "the rest 1", "\"body\" of \"parts/wall~mirrored\"");
            // The floor does not break: nothing of it rests.
            OfTwoBuilds(Between.Replace("\"wall\",\"body\"", "\"floor\""), Rows, "the rest 1", "\"floor\" of \"yard\"");
        }

        public static void a_build_without_rests_is_read_as_before()
        {
            foreach (var name in new[] { "build", Path.Combine("made", "build"), Path.Combine("broken", "build") })
            {
                var build = Build.Read(BuildTests.Data(name));
                Check.That(build.Outputs.All(o => o.Rests.Count == 0), name + ": nothing rests");
                Check.That(build.Outputs.All(o => o.IsForGame == (o.Pieces != null)), name + ": only pieces are for a game");
            }
            FixingsTests.With(null, null, null, folder =>
            {
                var build = Build.Read(folder);
                Check.That(build.Outputs.All(o => o.Rests.Count == 0), "held: nothing rests");
                build.CheckCarriers(build.Outputs.Single(o => o.Id == "yard"), build.BrokenInto);
            });
        }
    }
}
