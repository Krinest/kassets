// SPDX-License-Identifier: MIT
using System;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace Kassets.Tests
{
    // The reading of what only pulls, on the build of Data~/tied: a mast with its stay, a cord with a lamp in its middle and a
    // second rope that hangs from it, and a boat that a quay ties to a post.
    public static class RopesTests
    {
        const string Mast = "outputs/mast.json", Quay = "outputs/quay.json", Street = "outputs/street.json";

        // What is done with a copy of that build, where one text of one file is another.
        static void With(string file, string from, string to, Action<string> does) => With(file, text =>
        {
            Check.That(text.Contains(from), file + " does not hold " + from);
            return text.Replace(from, to);
        }, does);

        static void With(string file, Func<string, string> change, Action<string> does)
        {
            var data = BuildTests.Data(Path.Combine("tied", "build"));
            var folder = Path.Combine(Path.GetTempPath(), "kassets-build-" + Guid.NewGuid().ToString("N"));
            try
            {
                foreach (var path in Directory.GetFiles(data, "*", SearchOption.AllDirectories))
                {
                    var target = Path.Combine(folder, path.Substring(data.Length + 1));
                    Directory.CreateDirectory(Path.GetDirectoryName(target));
                    File.Copy(path, target, true);
                }
                File.WriteAllText(Path.Combine(folder, file), change(File.ReadAllText(Path.Combine(folder, file))));
                does(folder);
            }
            finally
            {
                if (Directory.Exists(folder)) Directory.Delete(folder, true);
            }
        }

        static void Refused(string file, string from, string to, params string[] said) => With(file, from, to, folder =>
        {
            string message = null;
            try
            {
                Build.Read(folder);
            }
            catch (Build.Error e)
            {
                message = e.Message;
            }
            Check.That(message != null && message.Contains(file) && said.All(s => message.Contains(s)), "expected " + string.Join(", ", said) + ", got " + (message ?? "no refusal"));
        });

        static string Written(params double[] numbers) => string.Join(" ", numbers.Select(n => Math.Round(n, 3).ToString(System.Globalization.CultureInfo.InvariantCulture)));

        // What is expected is what the scripts of tied/project say.
        public static void the_ropes_of_a_build_are_read()
        {
            var build = Build.Read(BuildTests.Data(Path.Combine("tied", "build")));
            string Ropes(string id) => string.Join("\n", build.Outputs.Single(o => o.Id == id).Ropes.Select(r =>
                string.Join(" | ", r.Id, Written(r.Width), Written(r.Line[0]), Written(r.Line.Last()), Written(r.Metres[0], r.Metres.Last()), r.Line.Count + " " + r.Metres.Count)));
            string Ties(string id)
            {
                var output = build.Outputs.Single(o => o.Id == id);
                return string.Join("\n", output.Ties.Select(t => string.Join(" | ", t.Id, build.RopeOf(output, t).Names, Written(t.Along),
                    t.Other == null ? "outside" : build.OtherOf(output, t).Names + " " + Written(t.Other.Position.Concat(t.Other.Rotation).ToArray()))));
            }
            Check.Equal("stay | 0.012 | 0.06 5.8 0 | 3 0 0 | 0 6.503 | 17 17", Ropes("mast"), "the stay");
            Check.Equal("stay_top | stay | 0 | pole 0.06 5.8 0 0 0 0 1\nstay_foot | stay | 6.503 | outside", Ties("mast"), "what holds the stay");
            Check.Equal("cord | 0.012 | -3 4 0 | 3 4 0 | 0 6.1 | 62 62\npull | 0.012 | 1.5 3.7 0 | 1.5 2.7 0 | 0 1 | 17 17", Ropes("street"), "the cord and the pull");
            Check.Equal(string.Join("\n",
                "cord_left | cord | 0 | post_left 0.05 4 0 0 0 0 1",
                "cord_middle | cord | 3.047 | lamp 0 0 0 0 0 0 1",
                "knot | cord | 4.56 | pull 1.5 3.7 0 0 0 0 1",
                "knot | pull | 0 | cord 1.5 3.7 0 0 0 0 1",
                "cord_right | cord | 6.1 | post_right -0.05 4 0 0 0 0 1"), Ties("street"), "each of two ropes has its tie");
            // Through what is placed: a part of the boat, and the root of the post, which has no name of its own.
            Check.Equal("line_bow | line | 0 | boat/hull 0 0.5 1.5 0 0 0 1\nline_ring | line | 7 | post -0.1 0.8 0 0 0 0 1", Ties("quay"), "what holds the line");
            Check.Equal("mast,quay,street", string.Join(",", build.Outputs.Where(o => o.IsForGame).Select(o => o.Id)), "what a game reads");
            Check.That(build.Outputs.All(o => o.Fixings.Count == 0), "the project has destruction = false");
        }

        public static void a_rope_that_is_wrong_is_refused()
        {
            Refused(Mast, "{\"id\":\"stay\",\"width\"", "{\"id\":\"guy\",\"width\"", "the rope \"guy\"", "no part that is drawn");
            Refused(Mast, "\"width\":0.012", "\"width\":0", "the rope \"stay\"", "its width is not above 0");
            Refused(Mast, "[0.06,5.8,0,0]", "[0.06,5.8,0,0.5]", "the rope \"stay\"", "do not go up from 0");
            Refused(Mast, "[0.06,5.8,0,0]", "[0.06,5.8,0]", "the rope \"stay\"", "is not 4 numbers");
            Refused(Mast, "[3,0,0,6.502584]", "[3,0,0,0.2]", "the rope \"stay\"", "do not go up from 0");
        }

        public static void a_tie_on_what_is_not_there_is_refused()
        {
            Refused(Mast, "{\"id\":\"stay_top\",\"rope\"", "{\"id\":\"pole\",\"rope\"", "the tie \"pole\"", "no point has its id");
            Refused(Mast, "\"rope\":{\"path\":[\"stay\"],\"along\":0", "\"rope\":{\"path\":[\"pole\"],\"along\":0", "stay_top", "\"pole\" is no rope of \"mast\"");
            Refused(Mast, "\"along\":6.502584", "\"along\":6.6", "stay_foot", "has no place at 6.6 m");
            Refused(Mast, "\"to\":\"outside\"", "\"to\":\"above\"", "stay_foot", "it is tied to nothing");
            Refused(Quay, "\"path\":[\"boat\",\"hull\"]", "\"path\":[\"boat\",\"mast\"]", "line_bow", "\"mast\" is no part that outputs/boat.json draws");
            Refused(Street, "\"other\":{\"path\":[\"lamp\"]", "\"other\":{\"path\":[]", "cord_middle", "its path is empty");
        }

        // A Kassets of now says where on the rope a tie is, and does not name in the index an output whose fixings are all on ropes.
        public static void a_build_of_before_and_one_of_now_are_read_the_same()
        {
            string Ties(string folder)
            {
                var build = Build.Read(folder);
                var mast = build.Outputs.Single(o => o.Id == "mast");
                return string.Join("\n", mast.Ties.Select(t => string.Join(" | ", t.Id, build.RopeOf(mast, t).Names, Written(t.Along), t.Other == null ? "outside" : Written(t.Other.Position))));
            }
            string On(string text, string position) => Regex.Replace(text, "(\"rope\":\\{[^}]*\"along\":[^,}]+)[^}]*\\}", "$1" + position + "}");
            const string expected = "stay_top | stay | 0 | 0.06 5.8 0\nstay_foot | stay | 6.503 | outside";
            With(Mast, text => On(text, ""), folder => Check.Equal(expected, Ties(folder), "without the place on the rope"));
            With(Mast, text => On(text, ",\"position\":[1,2,3]"), folder => Check.Equal(expected, Ties(folder), "with it"));

            string Index(string text, string leftOut) => Regex.Replace(text, ",\n  \"left_out\": [^\n]*", "").Replace("\"version\": 1,", "\"version\": 1," + leftOut);
            With("index.json", text => Index(text, " \"left_out\": { \"destruction\": [], \"fixings\": [\"mast\"] },"), folder =>
            {
                Check.Equal("mast", string.Join(",", Build.Read(folder).FixingsLeftOut), "named before");
                Check.Equal(expected, Ties(folder), "its ties are there");
            });
            With("index.json", text => Index(text, ""), folder =>
            {
                Check.Equal(0, Build.Read(folder).FixingsLeftOut.Count, "not named now");
                Check.Equal(expected, Ties(folder), "and they still are");
            });
        }

        public static void a_build_without_ropes_is_read_as_before()
        {
            foreach (var name in new[] { "build", Path.Combine("made", "build"), Path.Combine("broken", "build") })
                Check.That(Build.Read(BuildTests.Data(name)).Outputs.All(o => o.Ropes.Count + o.Ties.Count == 0), name + ": nothing only pulls");
        }
    }
}
