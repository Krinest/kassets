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
    }
}
