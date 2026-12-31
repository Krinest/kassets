// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;

namespace Kassets
{
    // The pixels of a picture where something of the model is seen, from the top left corner, row by row.
    public sealed class Outline
    {
        public readonly int Width, Height;
        public readonly bool[] Seen;

        public Outline(int width, int height, bool[] seen)
        {
            Width = width;
            Height = height;
            Seen = seen;
        }

        // The same with one more pixel all around.
        internal bool[] Wider()
        {
            var wider = new bool[Seen.Length];
            for (var y = 0; y < Height; y++)
                for (var x = 0; x < Width; x++)
                {
                    if (!Seen[y * Width + x]) continue;
                    for (var v = Math.Max(y - 1, 0); v <= Math.Min(y + 1, Height - 1); v++)
                        for (var u = Math.Max(x - 1, 0); u <= Math.Min(x + 1, Width - 1); u++) wider[v * Width + u] = true;
                }
            return wider;
        }

        // The box around it, without a pixel when nothing is seen.
        public Box Around()
        {
            var box = new Box();
            for (var i = 0; i < Seen.Length; i++)
                if (Seen[i]) box.Take(i % Width, i / Width);
            return box;
        }
    }

    // A box of pixels, from the top left corner of the picture.
    public struct Box
    {
        public int X, Y, Width, Height;
        // How many of its pixels were taken.
        public int Pixels;

        internal void Take(int x, int y)
        {
            if (Pixels++ == 0)
            {
                X = x;
                Y = y;
                Width = Height = 1;
                return;
            }
            int right = Math.Max(X + Width, x + 1), bottom = Math.Max(Y + Height, y + 1);
            X = Math.Min(X, x);
            Y = Math.Min(Y, y);
            Width = right - X;
            Height = bottom - Y;
        }
    }

    // What of the outline of a model is not the same in Unity as in Kassets.
    public sealed class Difference
    {
        public enum Kind : byte
        {
            Nothing,
            // In both, or in one of them at a pixel from the other: two programs do not draw an edge alike.
            Same,
            Missing,
            Added,
        }

        // Of each pixel.
        public Kind[] Kinds;
        // Of all the pixels where one of the two sees something, how many differ, in %.
        public double Share;
        // The largest place that differs in one piece, and in which way. Without a pixel when nothing differs.
        public Box Largest;
        public Kind LargestIs;
        // Whether the outline of Unity, moved and resized as a whole, is that of Kassets, but for Left %. Its size there is
        // Scale times that of Kassets, and its middle is Right and Down pixels from the one of Kassets. Parts that are missing
        // at the ends can leave such an outline too: one crate of a square of four is a smaller square.
        public bool IsMoved;
        public double Scale = 1, Right, Down, Left;

        // Two outlines of the same size.
        public static Difference Between(Outline kassets, Outline unity)
        {
            var difference = new Difference();
            difference.Kinds = Compared(kassets, unity, out difference.Share);
            if (difference.Share == 0) return difference;
            difference.FindLargest(kassets.Width);
            difference.TryMoved(kassets, unity);
            return difference;
        }

        static Kind[] Compared(Outline kassets, Outline unity, out double share)
        {
            bool[] nearKassets = kassets.Wider(), nearUnity = unity.Wider();
            var kinds = new Kind[kassets.Seen.Length];
            int seen = 0, differs = 0;
            for (var i = 0; i < kinds.Length; i++)
            {
                if (!kassets.Seen[i] && !unity.Seen[i]) continue;
                seen++;
                kinds[i] = !nearUnity[i] ? Kind.Missing : !nearKassets[i] ? Kind.Added : Kind.Same;
                if (kinds[i] != Kind.Same) differs++;
            }
            share = seen == 0 ? 0 : 100.0 * differs / seen;
            return kinds;
        }

        void FindLargest(int width)
        {
            var height = Kinds.Length / width;
            var done = new bool[Kinds.Length];
            var next = new Stack<int>();
            for (var start = 0; start < Kinds.Length; start++)
            {
                var kind = Kinds[start];
                if (done[start] || kind != Kind.Missing && kind != Kind.Added) continue;
                var box = new Box();
                done[start] = true;
                next.Push(start);
                while (next.Count > 0)
                {
                    var at = next.Pop();
                    int x = at % width, y = at / width;
                    box.Take(x, y);
                    for (var v = Math.Max(y - 1, 0); v <= Math.Min(y + 1, height - 1); v++)
                        for (var u = Math.Max(x - 1, 0); u <= Math.Min(x + 1, width - 1); u++)
                        {
                            var beside = v * width + u;
                            if (done[beside] || Kinds[beside] != kind) continue;
                            done[beside] = true;
                            next.Push(beside);
                        }
                }
                if (box.Pixels <= Largest.Pixels) continue;
                Largest = box;
                LargestIs = kind;
            }
        }

        // One scale for both sides: with two, a row that lost its last crate would be a row that is wider.
        void TryMoved(Outline kassets, Outline unity)
        {
            Box ours = kassets.Around(), theirs = unity.Around();
            if (ours.Pixels == 0 || theirs.Pixels == 0) return;
            var scale = Math.Sqrt((double)theirs.Width * theirs.Height / ((double)ours.Width * ours.Height));
            // Each side is known to one pixel at each of its ends.
            if (Math.Abs(scale - 1) * Math.Max(ours.Width, ours.Height) < 2) scale = 1;
            double fromX = ours.X + ours.Width / 2.0, fromY = ours.Y + ours.Height / 2.0;
            double toX = theirs.X + theirs.Width / 2.0, toY = theirs.Y + theirs.Height / 2.0;
            var back = new bool[unity.Seen.Length];
            for (var y = 0; y < kassets.Height; y++)
                for (var x = 0; x < kassets.Width; x++)
                {
                    double u = Math.Floor(toX + (x + 0.5 - fromX) * scale), v = Math.Floor(toY + (y + 0.5 - fromY) * scale);
                    back[y * kassets.Width + x] = u >= 0 && u < unity.Width && v >= 0 && v < unity.Height && unity.Seen[(int)v * unity.Width + (int)u];
                }
            Compared(kassets, new Outline(kassets.Width, kassets.Height, back), out var left);
            // A part that is missing is still missing from an outline that is moved.
            if (left > Share / 4) return;
            IsMoved = true;
            Scale = scale;
            Right = toX - fromX;
            Down = toY - fromY;
            Left = left;
        }

        // One sentence for each thing to say.
        public List<string> Sentences()
        {
            var said = new List<string>();
            if (Share == 0)
            {
                said.Add("The outline is the same, its edge put aside. A part in front of another is not told: look from another side.");
                return said;
            }
            said.Add(Percent(Share) + " of the outline differs, its edge put aside.");
            said.Add("The largest place that differs is " + Largest.Width + " x " + Largest.Height + " pixels, at " + Largest.X + ", " + Largest.Y
                + " from the top left corner: " + (LargestIs == Kind.Missing ? "it is in Kassets, and missing in Unity." : "it is in Unity, and not in Kassets."));
            if (IsMoved)
                said.Add("With the whole " + (Scale == 1 ? "as large" : Number(Scale, "0.###") + " times as large") + " in Unity, and its middle "
                    + Number(Math.Abs(Right), "0.#") + " pixels to the " + (Right < 0 ? "left" : "right") + " and " + Number(Math.Abs(Down), "0.#") + " " + (Down < 0 ? "up" : "down")
                    + ", " + Percent(Left) + " would be left to explain: look for a size or a place first, then for parts that are missing at the ends.");
            return said;
        }

        static string Percent(double share) => share > 0 && share < 0.01 ? "less than 0.01 %" : Number(share, "0.##") + " %";

        static string Number(double number, string format) => number.ToString(format, CultureInfo.InvariantCulture);
    }
}
