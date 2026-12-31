// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;

namespace Kassets
{
    // A picture that Kassets made, as `ka render --json` says it: its file, its size and its camera, which looks at a
    // point from around it.
    public sealed class Sight
    {
        // What a picture is to be made with, for its opacity to be the model and nothing else.
        public const string Options = "--background transparent --light inside --json";
        const int LongestSide = 8192;

        public string Picture;
        public int Width, Height;
        // In the space of Kassets, in metres and in degrees. The field of view is from the bottom to the top.
        public double[] Target;
        public double Yaw, Pitch, Distance, FieldOfView;

        public static Sight Read(string text, string where)
        {
            object parsed;
            try
            {
                parsed = Json.Parse(text);
            }
            catch (Json.Error e)
            {
                throw new Build.Error(where + ": " + e.Message);
            }
            var said = Object(parsed, where);
            if (said.TryGetValue("error", out var error) && error != null)
            {
                Object(error, where + ", its error").TryGetValue("message", out var message);
                throw new Build.Error(where + " says an error of Kassets, and no picture was made: " + message);
            }
            if (Number(said, "version", where) != 1) throw new Build.Error(where + " is of a version that the package does not know: update the package");
            foreach (var (field, what) in new[] { ("other", "another model"), ("broken", "the pieces of the model"), ("motion", "a moment of a movement") })
                if (said.TryGetValue(field, out var value) && value != null)
                    throw new Build.Error(where + " is of a picture with " + what + ": a prefab is compared with the model alone, whole and at rest");
            // The other light leaves a shadow on the ground, which is in the opacity of the picture.
            if (!said.TryGetValue("light", out var light) || !"inside".Equals(light))
                throw new Build.Error(where + " is of a picture with a shadow on the ground: make it with ka render " + Options);
            if (!said.TryGetValue("file", out var file) || !(file is string picture)) throw new Build.Error(where + ": \"file\" is not a text");
            if (!said.TryGetValue("camera", out var its)) throw new Build.Error(where + " has no camera: it is what ka render " + Options + " says");
            var camera = Object(its, where + ", its camera");
            var sight = new Sight
            {
                Picture = picture,
                Width = Side(said, "width", where),
                Height = Side(said, "height", where),
                Yaw = Number(camera, "yaw", where),
                Pitch = Number(camera, "pitch", where),
                Distance = Number(camera, "distance", where),
                FieldOfView = Number(camera, "field_of_view", where),
            };
            if (!camera.TryGetValue("target", out var target) || !(target is List<object> three) || three.Count != 3 || !three.All(n => n is double))
                throw new Build.Error(where + ": \"target\" is not three numbers");
            sight.Target = three.Cast<double>().ToArray();
            if (!(sight.Distance > 0) || !(sight.FieldOfView > 0 && sight.FieldOfView < 180))
                throw new Build.Error(where + ": its camera has no distance, or a field of view that is not between 0 and 180 degrees");
            return sight;
        }

        static Dictionary<string, object> Object(object value, string where) =>
            value as Dictionary<string, object> ?? throw new Build.Error(where + " is not what ka render --json says");

        static double Number(Dictionary<string, object> e, string name, string where) =>
            e.TryGetValue(name, out var value) && value is double number ? number : throw new Build.Error(where + ": \"" + name + "\" is not a number");

        static int Side(Dictionary<string, object> e, string name, string where)
        {
            var side = Number(e, name, where);
            if (!(side >= 1 && side <= LongestSide) || side != Math.Floor(side)) throw new Build.Error(where + ": \"" + name + "\" is not from 1 to " + LongestSide + " pixels");
            return (int)side;
        }

        // From the world of Unity to the camera: its right, its top, and the way from what it looks at to it, as Unity
        // has the matrix of a camera. Four rows of four. X is mirrored, as the importer does to the FBX: a point
        // (x, y, z) of Kassets is at (-x, y, z), and is seen at the same place of the picture.
        public double[] View()
        {
            double yaw = Yaw * Math.PI / 180, pitch = Pitch * Math.PI / 180;
            double sy = Math.Sin(yaw), cy = Math.Cos(yaw), sp = Math.Sin(pitch), cp = Math.Cos(pitch);
            var axes = new[]
            {
                new[] { cy, 0, -sy },
                new[] { -sp * sy, cp, -sp * cy },
                new[] { sy * cp, sp, cy * cp },
            };
            var view = new double[16];
            for (var row = 0; row < 3; row++)
            {
                var axis = axes[row];
                view[4 * row] = -axis[0];
                view[4 * row + 1] = axis[1];
                view[4 * row + 2] = axis[2];
                view[4 * row + 3] = -(axis[0] * Target[0] + axis[1] * Target[1] + axis[2] * Target[2]);
            }
            view[11] -= Distance;
            view[15] = 1;
            return view;
        }

        // From the camera to the picture, from -1 to 1, as Unity has the matrix of a projection. The shader of the
        // outline does not read the depth: the near and the far planes only have to be some.
        public double[] Projection()
        {
            var high = 1 / Math.Tan(FieldOfView * Math.PI / 360);
            double near = Distance / 1000, far = Distance * 1000;
            var projection = new double[16];
            projection[0] = high * Height / Width;
            projection[5] = high;
            projection[10] = -(far + near) / (far - near);
            projection[11] = -2 * far * near / (far - near);
            projection[14] = -1;
            return projection;
        }
    }
}
