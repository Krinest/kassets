// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.Linq;

namespace Kassets.Tests
{
    // The sample "Free a part", on a wall that is anchored, with a gutter on two clamps.
    public static class HeldPartTests
    {
        static EndOfFixing End(string path, int piece = -1) => new EndOfFixing { path = path, piece = piece };

        static FixingOfOutput Between(string id, EndOfFixing one, EndOfFixing other) =>
            new FixingOfOutput { id = id, between = new[] { one, other }, anchored = new EndOfFixing[0] };

        static FixingOfOutput Anchor(string id, EndOfFixing end) =>
            new FixingOfOutput { id = id, between = new EndOfFixing[0], anchored = new[] { end } };

        static ContactOfPart Contact(int first, int second) => new ContactOfPart { first = first, second = second };

        // Four courses, one on the other: the foot carries the lowest, and the clamps the highest.
        static PiecesOfOutput House() => new PiecesOfOutput
        {
            parts = new[] { new PartInPieces { path = "wall", pieces = new PieceOfPart[4], contacts = new[] { Contact(0, 1), Contact(1, 2), Contact(2, 3) } } },
            fixings = new[]
            {
                Anchor("foot", End("wall", 0)),
                Between("left_screw", End("wall", 3), End("clamp_left")), Between("left_hold", End("clamp_left"), End("gutter")),
                Between("right_screw", End("wall", 3), End("clamp_right")), Between("right_hold", End("clamp_right"), End("gutter")),
            },
        };

        static string Said(IEnumerable<string> parts) => string.Join(",", parts.OrderBy(p => p, System.StringComparer.Ordinal));

        public static void what_stands_is_told_from_what_is_held()
        {
            var held = House();
            var gone = new HashSet<string>();
            Check.Equal("clamp_left,clamp_right,gutter,wall", Said(HeldPart.Standing(held, gone)), "all of it, from the foot");

            HeldPart.TakeOff(held, "wall", new[] { 3 }, gone);
            Check.Equal("left_screw,right_screw", Said(gone), "the wall let go of the clamps");
            foreach (var part in new[] { "gutter", "clamp_left", "clamp_right" })
                Check.That(!HeldPart.IsFree(held, part, gone), part + " is still held");
            Check.Equal("wall", Said(HeldPart.Standing(held, gone)), "and none of them stands");
            Check.Equal("clamp_left,clamp_right,gutter,wall", Said(HeldPart.Standing(held, gone, new[] { "gutter" })), "but on what is known to stand");
        }

        public static void what_stands_of_a_wall_that_is_cut_in_two_is_its_foot()
        {
            var held = House();
            var gone = new HashSet<string>();
            HeldPart.TakeOff(held, "wall", new[] { 1 }, gone);
            Check.Equal(0, gone.Count, "this piece carries nothing");
            var groups = HeldPart.Groups(held.parts[0], new[] { 0, 2, 3 });
            Check.Equal("0;2,3", string.Join(";", groups.Select(g => string.Join(",", g.OrderBy(p => p)))), "what still touches");
            // By whole parts, the clamps would stand on the foot of a wall that is not under them any more.
            Check.Equal("clamp_left,clamp_right,gutter,wall", Said(HeldPart.Standing(held, gone)), "by whole parts");
            var stand = HeldPart.StandingGroups(held, gone, new Dictionary<string, List<HashSet<int>>> { ["wall"] = groups });
            Check.Equal("wall 0", Said(stand.Select(s => s.part + " " + s.group)), "the foot alone");
            // The courses of the foot and of the clamps are gone, and TakeOff was not told: no two of them are one body.
            groups = HeldPart.Groups(held.parts[0], new[] { 1, 2 });
            stand = HeldPart.StandingGroups(held, gone, new Dictionary<string, List<HashSet<int>>> { ["wall"] = groups });
            Check.Equal("", Said(stand.Select(s => s.part + " " + s.group)), "nothing stands on a piece that is gone");
        }

        // How many times it is asked for the groups of a part.
        sealed class Counted : Dictionary<string, List<HashSet<int>>>, IDictionary<string, List<HashSet<int>>>
        {
            public int Times;

            bool IDictionary<string, List<HashSet<int>>>.TryGetValue(string key, out List<HashSet<int>> value)
            {
                Times++;
                return TryGetValue(key, out value);
            }
        }

        public static void a_long_chain_is_gone_through_once()
        {
            // Given from its far end, so that each one waits for the next.
            const int count = 300;
            var chain = Enumerable.Range(0, count).Select(i => Between("pin_" + i, End("bar_" + i), End("bar_" + (i + 1))));
            var held = new PiecesOfOutput { parts = new PartInPieces[0], fixings = chain.Append(Anchor("foot", End("bar_" + count))).ToArray() };
            var asked = new Counted();
            var stand = HeldPart.StandingGroups(held, new HashSet<string>(), asked);
            Check.Equal(count + 1, stand.Count, "all of it stands");
            Check.That(asked.Times <= 5 * (count + 1), "a few times for each fixing, and not " + asked.Times);
        }

        static PiecesThatTouch Touch(int first, int second, float x, float y, float z = 0) =>
            new PiecesThatTouch { first = first, second = second, area = 0.05f, direction = new UnityEngine.Vector3(x, y, z) };

        static RestOfOutput Rests(string under, string over, params PiecesThatTouch[] pieces) =>
            new RestOfOutput { between = new[] { new PartOfRest { path = under }, new PartOfRest { path = over } }, pieces = pieces };

        static PartInPieces Course(string path, int count) => new PartInPieces
        {
            path = path,
            pieces = new PieceOfPart[count],
            contacts = Enumerable.Range(0, count - 1).Select(i => Contact(i, i + 1)).ToArray(),
        };

        // Two courses of three blocks, the upper one tied to the lower one at its ends, and a cap on the block between the ties,
        // that nothing ties. The foot holds the lower course at its ends.
        static PiecesOfOutput Wall() => new PiecesOfOutput
        {
            parts = new[] { Course("course_0", 3), Course("course_1", 3), Course("cap", 1) },
            fixings = new[]
            {
                Anchor("foot_left", End("course_0", 0)), Anchor("foot_right", End("course_0", 2)),
                Between("tie_left", End("course_0", 0), End("course_1", 0)), Between("tie_right", End("course_0", 2), End("course_1", 2)),
            },
            rests = new[] { Rests("course_0", "course_1", Touch(0, 0, 0, 1), Touch(1, 1, 0, 1), Touch(2, 2, 0, 1)), Rests("course_1", "cap", Touch(1, 0, 0, 1)) },
        };

        static UnityEngine.Vector3 AsIs(string part, UnityEngine.Vector3 direction) => direction;

        static string Groups(IEnumerable<(string part, int group)> stand) => Said(stand.Select(s => s.part + " " + s.group));

        public static void a_block_that_rests_stands_in_standing_groups()
        {
            var held = Wall();
            var gone = new HashSet<string>();
            // The two blocks of the ties go, and the one between them lies on the course below.
            HeldPart.TakeOff(held, "course_1", new[] { 0, 2 }, gone);
            var broken = new Dictionary<string, List<HashSet<int>>> { ["course_1"] = HeldPart.Groups(held.parts[1], new[] { 1 }) };
            Check.Equal("course_0 0", Groups(HeldPart.StandingGroups(held, gone, broken)), "without the world, as before: nothing ties it");
            Check.Equal("cap 0,course_0 0,course_1 0", Groups(HeldPart.StandingGroups(held, gone, broken, null, AsIs)), "it lies on what stands, and the cap on it");

            // What was under it goes: it falls, and takes the cap with it.
            broken["course_0"] = HeldPart.Groups(held.parts[0], new[] { 0, 2 });
            Check.Equal("course_0 0,course_0 1", Groups(HeldPart.StandingGroups(held, gone, broken, null, AsIs)), "what bore them is gone");
        }

        public static void a_rest_holds_nothing_aside_nor_up()
        {
            var held = Wall();
            var gone = new HashSet<string>();
            HeldPart.TakeOff(held, "course_1", new[] { 0, 2 }, gone);
            var broken = new Dictionary<string, List<HashSet<int>>> { ["course_1"] = HeldPart.Groups(held.parts[1], new[] { 1 }) };
            // The wall upside down: the block hangs under the course, which does not hold it.
            Check.Equal("course_0 0", Groups(HeldPart.StandingGroups(held, gone, broken, null, (part, d) => new UnityEngine.Vector3(d.x, -d.y, d.z))), "upside down");
            // What lies on it does not hold it either, even when it stands.
            broken["course_0"] = HeldPart.Groups(held.parts[0], new[] { 0, 2 });
            Check.Equal("cap 0,course_0 0,course_0 1", Groups(HeldPart.StandingGroups(held, gone, broken, new[] { ("cap", 0) }, AsIs)), "the cap holds nothing up");

            // A roof on a floor that the ground holds, at an angle from upright, and the same given from the roof, downward: a rest
            // of 50 degrees bears it, one of 70 does not. The roof never makes one body of the two.
            foreach (var (degrees, stands) in new[] { (0, true), (50, true), (70, false), (90, false) })
            {
                var (sin, cos) = ((float)System.Math.Sin(degrees * System.Math.PI / 180), (float)System.Math.Cos(degrees * System.Math.PI / 180));
                foreach (var rest in new[] { Rests("floor", "roof", Touch(0, 0, sin, cos)), Rests("roof", "floor", Touch(0, 0, -sin, -cos)) })
                {
                    var roof = new PiecesOfOutput { parts = new PartInPieces[0], fixings = new[] { Anchor("ground", End("floor", 0)) }, rests = new[] { rest } };
                    Check.Equal(stands ? "floor 0,roof 0" : "floor 0", Groups(HeldPart.StandingGroups(roof, new HashSet<string>(), new Dictionary<string, List<HashSet<int>>>(), null, AsIs)),
                        degrees + " degrees, from " + rest.between[0].path);
                }
            }
            var hanging = new PiecesOfOutput { parts = new PartInPieces[0], fixings = new[] { Anchor("hook", End("roof", 0)) }, rests = new[] { Rests("floor", "roof", Touch(0, 0, 0, 1)) } };
            Check.Equal("roof 0", Groups(HeldPart.StandingGroups(hanging, new HashSet<string>(), new Dictionary<string, List<HashSet<int>>>(), null, AsIs)), "a floor under a roof that hangs falls");
        }

        public static void a_long_pile_is_gone_through_once()
        {
            // Given from its top, so that each one waits for the one under it.
            const int count = 300;
            var held = new PiecesOfOutput
            {
                parts = new PartInPieces[0],
                fixings = new[] { Anchor("ground", End("block_0")) },
                rests = Enumerable.Range(0, count).Reverse().Select(i => Rests("block_" + i, "block_" + (i + 1), Touch(0, 0, 0, 1))).ToArray(),
            };
            var asked = new Counted();
            var stand = HeldPart.StandingGroups(held, new HashSet<string>(), asked, null, AsIs);
            Check.Equal(count + 1, stand.Count, "all of it stands");
            Check.That(asked.Times <= 5 * (count + 1), "a few times for each rest, and not " + asked.Times);
        }
    }
}
