// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.IO;
using System.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.SceneManagement;

namespace Kassets.Tests
{
    // A prefab from the camera of a picture of Kassets. They draw: without a graphics card, or with -nographics, they are
    // passed over.
    public sealed class CompareTests
    {
        const string Root = "Assets/KassetsTests";
        // A box from (-1, 0, -0.25) to (0.5, 0.75, 1) in the space of Kassets, at three quarters: that of OutlineTests.
        const string Render = @"{ ""version"": 1, ""error"": null, ""file"": ""box.png"", ""width"": 640, ""height"": 360, ""light"": ""inside"",
  ""camera"": { ""target"": [-0.25, 0.375, 0.375], ""yaw"": 35.0, ""pitch"": 18.0, ""distance"": 3.4910824, ""field_of_view"": 32.0 } }";
        string pictures;

        static string Data => Path.Combine(UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(Export).Assembly).resolvedPath, "Tests", "Editor", "Data~");

        [SetUp]
        public void Make()
        {
            Assume.That(SystemInfo.graphicsDeviceType, Is.Not.EqualTo(GraphicsDeviceType.Null), "a graphics card");
            pictures = Path.Combine(Path.GetTempPath(), "kassets-pictures-" + System.Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(pictures);
            AssetDatabase.DeleteAsset(Root);
            AssetDatabase.CreateFolder("Assets", "KassetsTests");
        }

        [TearDown]
        public void Clean()
        {
            AssetDatabase.DeleteAsset(Root);
            if (pictures != null && Directory.Exists(pictures)) Directory.Delete(pictures, true);
        }

        // A prefab of boxes, each by its middle and its sides, in the space of Unity.
        static string Prefab(string name, params (Vector3 Middle, Vector3 Sides)[] boxes)
        {
            var root = new GameObject(name);
            try
            {
                foreach (var (middle, sides) in boxes)
                {
                    var box = GameObject.CreatePrimitive(PrimitiveType.Cube);
                    box.transform.SetParent(root.transform, false);
                    box.transform.localPosition = middle;
                    box.transform.localScale = sides;
                }
                var path = Root + "/" + name + ".prefab";
                PrefabUtility.SaveAsPrefabAsset(root, path);
                return path;
            }
            finally
            {
                Object.DestroyImmediate(root);
            }
        }

        static readonly (Vector3, Vector3) Whole = (new Vector3(0.25f, 0.375f, 0.375f), new Vector3(1.5f, 0.75f, 1.25f));
        // The same box in two: a floor, and a crate on it.
        static readonly (Vector3, Vector3) Floor = (new Vector3(0.25f, 0.1f, 0.375f), new Vector3(1.5f, 0.2f, 1.25f));
        static readonly (Vector3, Vector3) Crate = (new Vector3(0.75f, 0.475f, 0.375f), new Vector3(0.5f, 0.55f, 0.5f));

        // What Kassets would give for a prefab: the outline that Unity itself draws, as a picture beside its .json.
        string Pictured(string prefab)
        {
            var outline = Compare.Draw(AssetDatabase.LoadAssetAtPath<GameObject>(prefab), Sight.Read(Render, "box.json"), out _);
            var texture = new Texture2D(outline.Width, outline.Height, TextureFormat.RGBA32, false);
            for (var y = 0; y < outline.Height; y++)
                for (var x = 0; x < outline.Width; x++) texture.SetPixel(x, outline.Height - 1 - y, outline.Seen[y * outline.Width + x] ? Color.white : Color.clear);
            File.WriteAllBytes(Path.Combine(pictures, "box.png"), texture.EncodeToPNG());
            Object.DestroyImmediate(texture);
            var render = Path.Combine(pictures, "box.json");
            File.WriteAllText(render, Render);
            return render;
        }

        [Test]
        public void the_camera_is_the_same_to_the_pixel()
        {
            var box = AssetDatabase.LoadAssetAtPath<GameObject>(Prefab("box", Whole));

            var seen = Compare.Draw(box, Sight.Read(Render, "box.json"), out var others).Around();

            // The corners of the box that are the farthest out, where OutlineTests has them. In a mirror, or upside down, it is
            // elsewhere.
            Assert.That(seen.X, Is.EqualTo(134.8).Within(1), "the left");
            Assert.That(seen.X + seen.Width, Is.EqualTo(496.86).Within(1), "the right");
            Assert.That(seen.Y, Is.EqualTo(84.8).Within(1), "the top");
            Assert.That(seen.Y + seen.Height, Is.EqualTo(330).Within(1), "the bottom");
            Assert.That(others, Is.EqualTo(0));
        }

        // There is no chair in the builds of the tests: this yard has more, a gate that is cut out, a lamp of glass and its
        // mirror, a crate with a variant.
        [Test]
        public void the_outline_of_the_demo_chair_is_the_same()
        {
            var made = Path.Combine(Data, "outline");
            Assume.That(Directory.Exists(made), made + " is not there: KA=<kassets> Data~/make.sh outline makes it");
            foreach (var file in new[] { "yard.json", "yard.png" }) File.Copy(Path.Combine(made, file), Path.Combine(pictures, file));
            Export.Run(new Folders { Build = Path.Combine(Data, "made", "build"), Generated = Root + "/Kassets", Variants = Root + "/Prefabs" });

            var difference = Compare.Run(Path.Combine(pictures, "yard.json"), Root + "/Prefabs/yard.prefab");

            Assert.That(difference.Share, Is.LessThan(0.1), string.Join("\n", difference.Sentences()));
        }

        [Test]
        public void a_part_that_is_missing_is_seen()
        {
            var render = Pictured(Prefab("yard", Floor, Crate));
            Assert.That(Compare.Run(render, Root + "/yard.prefab").Share, Is.EqualTo(0), "the same prefab");

            var difference = Compare.Run(render, Prefab("bare", Floor));

            Assert.That(difference.Share, Is.GreaterThan(5));
            Assert.That(difference.LargestIs, Is.EqualTo(Difference.Kind.Missing));
            Assert.That(difference.IsMoved, Is.False);
            var shown = new Texture2D(2, 2);
            Assert.That(shown.LoadImage(File.ReadAllBytes(Path.Combine(pictures, "box.unity.png"))));
            var at = difference.Largest;
            var red = shown.GetPixels32().Count(p => p.r > 200 && p.g < 100);
            Assert.That((shown.width, shown.height), Is.EqualTo((640, 360)));
            Assert.That(red, Is.GreaterThanOrEqualTo(at.Pixels), "what is missing is shown in red");
            Object.DestroyImmediate(shown);
        }

        // The six sides of a box hide one another, so a side too many is only seen on what is open: a plane from its back.
        [Test]
        public void a_side_that_a_material_does_not_draw_is_not_seen()
        {
            var plane = GameObject.CreatePrimitive(PrimitiveType.Quad);
            var sight = Sight.Read(Render, "box.json");
            try
            {
                // A quad is seen from its -Z, and the camera is at +Z.
                PrefabUtility.SaveAsPrefabAsset(plane, Root + "/back.prefab");
                plane.transform.localRotation = Quaternion.Euler(0, 180, 0);
                PrefabUtility.SaveAsPrefabAsset(plane, Root + "/front.prefab");
            }
            finally
            {
                Object.DestroyImmediate(plane);
            }

            Assert.That(Compare.Draw(AssetDatabase.LoadAssetAtPath<GameObject>(Root + "/back.prefab"), sight, out _).Around().Pixels, Is.EqualTo(0), "from its back");
            Assert.That(Compare.Draw(AssetDatabase.LoadAssetAtPath<GameObject>(Root + "/front.prefab"), sight, out _).Around().Pixels, Is.GreaterThan(1000), "from its front");
        }

        [Test]
        public void no_scene_is_changed()
        {
            var yard = Prefab("yard", Floor, Crate);
            var render = Pictured(yard);
            var scene = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
            try
            {
                PrefabUtility.InstantiatePrefab(AssetDatabase.LoadAssetAtPath<GameObject>(yard), scene);
                Assert.That(EditorSceneManager.SaveScene(scene, Root + "/scene.unity"), "the scene");
                AssetDatabase.SaveAssets();
                var before = Files();
                var previews = EditorSceneManager.previewSceneCount;

                Compare.Run(render, yard);
                AssetDatabase.SaveAssets();

                Assert.That(SceneManager.sceneCount, Is.EqualTo(1), "the scenes that are open");
                Assert.That(EditorSceneManager.previewSceneCount, Is.EqualTo(previews), "the scene of preview is closed");
                Assert.That(scene.isDirty, Is.False, "the scene has nothing to save");
                Assert.That(scene.rootCount, Is.EqualTo(1), "nothing is left in it");
                var after = Files();
                Assert.That(after.Keys, Is.EquivalentTo(before.Keys));
                foreach (var file in before.Keys) Assert.That(after[file], Is.EqualTo(before[file]), file);
            }
            finally
            {
                EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
            }
        }

        // The files of the tests and the settings of the project, with their bytes.
        static Dictionary<string, byte[]> Files() =>
            new[] { Root, "ProjectSettings" }.SelectMany(f => Directory.GetFiles(f, "*", SearchOption.AllDirectories)).ToDictionary(f => f, File.ReadAllBytes);
    }
}
