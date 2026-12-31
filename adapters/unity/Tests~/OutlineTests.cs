// SPDX-License-Identifier: MIT
using System;
using System.Globalization;
using System.Linq;

namespace Kassets.Tests
{
    // The camera of a picture of Kassets as Unity has it, and what is said of two outlines, on pictures of a few pixels.
    public static class OutlineTests
    {
        // What ka render --json says of a box from (-1, 0, -0.25) to (0.5, 0.75, 1), at three quarters, but for the fields
        // that the package does not read.
        const string Render = @"{
  ""version"": 1, ""error"": null, ""file"": ""shots/box.png"", ""width"": 640, ""height"": 360,
  ""camera"": { ""target"": [-0.25, 0.375, 0.375], ""yaw"": 35.0, ""pitch"": 18.0, ""distance"": 3.4910824, ""field_of_view"": 32.0 },
  ""light"": ""inside"", ""motion"": null, ""broken"": null, ""other"": null
}";

        // Where Kassets sees each corner of that box, from the top left corner of the picture.
        static readonly (double[] Corner, double X, double Y)[] Corners =
        {
            (new[] { -1, 0, -0.25 }, 284.33, 189.13),
            (new[] { 0.5, 0, -0.25 }, 485.73, 236.45),
            (new[] { -1, 0.75, -0.25 }, 282.39, 84.80),
            (new[] { 0.5, 0.75, -0.25 }, 496.86, 110.57),
            (new[] { -1.0, 0, 1 }, 146.96, 247.93),
            (new[] { 0.5, 0, 1 }, 379.25, 330.00),
            (new[] { -1, 0.75, 1 }, 134.80, 116.92),
            (new[] { 0.5, 0.75, 1 }, 384.79, 163.41),
        };

        public static void the_camera_is_the_same_to_the_pixel()
        {
            var sight = Sight.Read(Render, "box.json");
            foreach (var (corner, x, y) in Corners)
            {
                // Where the importer of Unity puts it.
                var at = Times(sight.Projection(), Times(sight.View(), new[] { -corner[0], corner[1], corner[2], 1 }));
                var across = (at[0] / at[3] + 1) / 2 * sight.Width;
                var down = (1 - at[1] / at[3]) / 2 * sight.Height;
                var said = string.Join(", ", corner.Select(n => n.ToString(CultureInfo.InvariantCulture)));
                Check.That(Math.Abs(across - x) < 1 && Math.Abs(down - y) < 1, "the corner " + said + " is seen at " + across + ", " + down + ", and not at " + x + ", " + y);
                Check.That(at[2] / at[3] > -1 && at[2] / at[3] < 1, "the corner " + said + " is between the near and the far planes");
            }
        }

        static double[] Times(double[] rows, double[] point) =>
            Enumerable.Range(0, 4).Select(row => Enumerable.Range(0, 4).Sum(column => rows[4 * row + column] * point[column])).ToArray();

        // Each rectangle is its left, its top, its width and its height.
        static Outline Seen(params int[][] rectangles)
        {
            const int width = 100, height = 60;
            var seen = new bool[width * height];
            foreach (var r in rectangles)
                for (var y = r[1]; y < r[1] + r[3]; y++)
                    for (var x = r[0]; x < r[0] + r[2]; x++) seen[y * width + x] = true;
            return new Outline(width, height, seen);
        }

        static readonly int[] Floor = { 10, 40, 80, 10 }, Lamp = { 20, 20, 4, 20 }, Crate = { 60, 28, 12, 12 };

        static void Said(Box box, int x, int y, int width, int height) =>
            Check.Equal((x, y, width, height), (box.X, box.Y, box.Width, box.Height), "the largest place that differs");

        public static void a_part_that_is_missing_is_seen()
        {
            var yard = Seen(Floor, Lamp, Crate);

            var without = Difference.Between(yard, Seen(Floor, Lamp));

            // The last row of the crate is on the edge of the floor: 132 pixels of 1024.
            Check.Equal(12.890625, without.Share, "the share that differs");
            Said(without.Largest, 60, 28, 12, 11);
            Check.Equal(Difference.Kind.Missing, without.LargestIs, "what it is");
            Check.That(!without.IsMoved, "a crate that is missing does not move the yard");
            Check.Equal("12.89 % of the outline differs, its edge put aside.\n"
                + "The largest place that differs is 12 x 11 pixels, at 60, 28 from the top left corner: it is in Kassets, and missing in Unity.",
                string.Join("\n", without.Sentences()), "what is said");
            // The top of the yard goes with the lamp, and the last of a row makes it half as wide: neither is another size.
            Check.That(!Difference.Between(yard, Seen(Floor, Crate)).IsMoved, "a lamp that is missing does not resize the yard");
            int[] first = { 10, 10, 20, 20 }, last = { 31, 10, 20, 20 };
            Check.That(!Difference.Between(Seen(first, last), Seen(first)).IsMoved, "a crate that is missing does not resize a row");

            var added = Difference.Between(Seen(Floor, Lamp), yard);
            Check.Equal(Difference.Kind.Added, added.LargestIs, "what only Unity has");
            Check.That(added.Sentences()[1].EndsWith("it is in Unity, and not in Kassets."), added.Sentences()[1]);

            var nothing = Difference.Between(yard, Seen());
            Check.Equal(100.0, nothing.Share, "the share, when Unity shows nothing");
            Check.That(!nothing.IsMoved, "nothing is not moved");
        }

        public static void what_moves_the_whole_is_said_of_the_whole()
        {
            var yard = Seen(Floor, Lamp, Crate);

            var moved = Difference.Between(yard, Seen(new[] { 15, 37, 80, 10 }, new[] { 25, 17, 4, 20 }, new[] { 65, 25, 12, 12 }));
            Check.That(moved.IsMoved, "it is moved");
            Check.Equal((1.0, 5.0, -3.0, 0.0), (moved.Scale, moved.Right, moved.Down, moved.Left), "its size, its place, and what is left");
            Check.Equal("With the whole as large in Unity, and its middle 5 pixels to the right and 3 up, 0 % would be left to explain: "
                + "look for a size or a place first, then for parts that are missing at the ends.",
                moved.Sentences()[2], "what is said");

            var small = Difference.Between(yard, Seen(new[] { 30, 30, 40, 5 }, new[] { 35, 20, 2, 10 }, new[] { 55, 24, 6, 6 }));
            Check.That(small.IsMoved, "it is resized");
            Check.Equal((0.5, 0.0, -7.5), (small.Scale, small.Right, small.Down), "its size and its place");

            // One crate of a square of four is a smaller square: nothing tells the two apart, and the sentence says both.
            int[] first = { 10, 10, 20, 20 };
            var alone = Difference.Between(Seen(first, new[] { 32, 10, 20, 20 }, new[] { 10, 32, 20, 20 }, new[] { 32, 32, 20, 20 }), Seen(first));
            Check.Equal((75.0, true, 0.0), (alone.Share, alone.IsMoved, alone.Left), "three crates of four that are missing");
            Check.That(alone.Sentences()[2].EndsWith("then for parts that are missing at the ends."), alone.Sentences()[2]);
        }

        public static void the_edge_of_an_outline_is_put_aside()
        {
            var beside = Difference.Between(Seen(Floor, Lamp, Crate), Seen(new[] { 11, 40, 80, 10 }, new[] { 21, 20, 4, 20 }, new[] { 61, 28, 12, 12 }));

            Check.Equal(0.0, beside.Share, "one pixel aside");
            Check.Equal("The outline is the same, its edge put aside. A part in front of another is not told: look from another side.", string.Join("\n", beside.Sentences()), "what is said");
        }

        public static void a_picture_that_says_no_outline_is_refused()
        {
            void Refused(string was, string now, string why)
            {
                var text = Render.Replace(was, now);
                Check.That(text != Render, was + " is in the text");
                try
                {
                    Sight.Read(text, "box.json");
                }
                catch (Build.Error e)
                {
                    Check.That(e.Message.StartsWith("box.json") && e.Message.Contains(why), e.Message);
                    return;
                }
                throw new Exception(now + " is not refused");
            }
            Refused(@"""light"": ""inside""", @"""light"": null", "shadow");
            Refused(@"""other"": null", @"""other"": { ""way"": ""beside"" }", "another model");
            Refused(@"""broken"": null", @"""broken"": { ""apart"": 0.5 }", "pieces");
            Refused(@"""motion"": null", @"""motion"": { ""name"": ""open"" }", "movement");
            Refused(@"""error"": null", @"""error"": { ""kind"": ""usage"", ""message"": ""the file exists"" }", "error of Kassets, and no picture was made: the file exists");
            Refused(@"""version"": 1", @"""version"": 2", "version");
            Refused(@"""width"": 640", @"""width"": 640.5", "width");
            Refused(@"""distance"": 3.4910824", @"""distance"": 0", "distance");
            Refused("[-0.25, 0.375, 0.375]", "[-0.25, 0.375]", "target");
            Refused("{\n", "", "line 1");
        }
    }
}
