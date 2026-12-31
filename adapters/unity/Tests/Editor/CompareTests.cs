// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.SceneManagement;
using UnityEngine.TestTools;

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
                foreach (var (middle, sides) in boxes) Put(root, middle, sides);
                var path = Root + "/" + name + ".prefab";
                PrefabUtility.SaveAsPrefabAsset(root, path);
                return path;
            }
            finally
            {
                Object.DestroyImmediate(root);
            }
        }

        static void Put(GameObject inside, Vector3 middle, Vector3 sides)
        {
            var box = GameObject.CreatePrimitive(PrimitiveType.Cube);
            box.transform.SetParent(inside.transform, false);
            box.transform.localPosition = middle;
            box.transform.localScale = sides;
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

        // There is no chair in the builds of the tests: this yard has more, a gate, a lamp of glass and its mirror, a
        // crate with a variant. Nothing of it is cut out. The crate is in front of the floor in the first picture, which is
        // the same without it: the second one, from the front, has it against the sky.
        [Test]
        public void the_outline_of_the_demo_chair_is_the_same()
        {
            var made = Path.Combine(Data, "outline");
            Assume.That(Directory.Exists(made), made + " is not there: KA=<kassets> Data~/make.sh outline makes it");
            var names = new[] { "yard", "yard_front" };
            foreach (var file in names.SelectMany(name => new[] { name + ".json", name + ".png" })) File.Copy(Path.Combine(made, file), Path.Combine(pictures, file));
            Export.Run(new Folders { Build = Path.Combine(Data, "made", "build"), Generated = Root + "/Kassets", Variants = Root + "/Prefabs" });

            foreach (var name in names)
            {
                var difference = Compare.Run(Path.Combine(pictures, name + ".json"), Root + "/Prefabs/yard.prefab");

                Assert.That(difference.Share, Is.LessThan(0.1), name + ": " + string.Join("\n", difference.Sentences()));
            }
        }

        // A child that is turned, in a mirror and twice as large one way, in a root that is not at 0, and what is under an
        // object that is not active: the asset is read, and no instance is there to say where each one is.
        [Test]
        public void a_prefab_is_seen_as_it_is_saved()
        {
            var root = new GameObject("saved");
            try
            {
                root.transform.localPosition = new Vector3(0.25f, 0, 0.375f);
                var turned = new GameObject("turned");
                turned.transform.SetParent(root.transform, false);
                turned.transform.localRotation = Quaternion.Euler(0, 90, 0);
                turned.transform.localScale = new Vector3(-2, 1, 1);
                Put(turned, new Vector3(0, 0.1f, 0), new Vector3(0.625f, 0.2f, 1.5f));
                Put(turned, new Vector3(0.15f, 0.475f, 0.5f), new Vector3(0.25f, 0.55f, 0.5f));
                var off = new GameObject("off");
                off.transform.SetParent(root.transform, false);
                Put(off, new Vector3(-0.55f, 0.6f, 0), new Vector3(0.3f, 0.3f, 0.3f));
                off.SetActive(false);
                PrefabUtility.SaveAsPrefabAsset(root, Root + "/saved.prefab");
            }
            finally
            {
                Object.DestroyImmediate(root);
            }
            var plain = Prefab("plain", Floor, (new Vector3(0.75f, 0.475f, 0.675f), new Vector3(0.5f, 0.55f, 0.5f)));
            var sight = Sight.Read(Render, "box.json");

            var saved = Compare.Draw(AssetDatabase.LoadAssetAtPath<GameObject>(Root + "/saved.prefab"), sight, out _);
            var same = Compare.Draw(AssetDatabase.LoadAssetAtPath<GameObject>(plain), sight, out _);

            Assert.That(saved.Around().Pixels, Is.GreaterThan(1000), "it is seen");
            var difference = Difference.Between(same, saved);
            Assert.That(difference.Share, Is.EqualTo(0), string.Join("\n", difference.Sentences()));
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
                // A scale below 0 turns its triangles over, and not its front.
                plane.transform.localScale = new Vector3(-1, 1, 1);
                PrefabUtility.SaveAsPrefabAsset(plane, Root + "/front in a mirror.prefab");
                plane.transform.localRotation = Quaternion.identity;
                PrefabUtility.SaveAsPrefabAsset(plane, Root + "/back in a mirror.prefab");
            }
            finally
            {
                Object.DestroyImmediate(plane);
            }

            foreach (var mirror in new[] { "", " in a mirror" })
            {
                Assert.That(Compare.Draw(AssetDatabase.LoadAssetAtPath<GameObject>(Root + "/back" + mirror + ".prefab"), sight, out _).Around().Pixels, Is.EqualTo(0), "from its back" + mirror);
                Assert.That(Compare.Draw(AssetDatabase.LoadAssetAtPath<GameObject>(Root + "/front" + mirror + ".prefab"), sight, out _).Around().Pixels, Is.GreaterThan(1000), "from its front" + mirror);
            }
        }

        static bool Urp => GraphicsSettings.currentRenderPipeline != null;

        // Where a quad is seen whose material cuts out one half of it, in the shader that the package gives to a material.
        static Box Cut(float turn, bool isTwoSided)
        {
            var quad = GameObject.CreatePrimitive(PrimitiveType.Quad);
            var picture = new Texture2D(2, 1, TextureFormat.RGBA32, false) { filterMode = FilterMode.Point, wrapMode = TextureWrapMode.Clamp };
            var material = new Material(Shader.Find(Urp ? "Universal Render Pipeline/Lit" : "Standard"));
            try
            {
                quad.transform.localRotation = Quaternion.Euler(0, turn, 0);
                quad.GetComponent<MeshRenderer>().sharedMaterial = material;
                // Its right is under the threshold only once the opacity of the material is counted, and the scale turns it
                // round: what is left of the quad is where u is more than a half.
                picture.SetPixels32(new[] { new Color32(255, 255, 255, 255), new Color32(255, 255, 255, 153) });
                picture.Apply();
                var map = Urp ? "_BaseMap" : "_MainTex";
                material.SetTexture(map, picture);
                material.SetTextureScale(map, new Vector2(-1, 1));
                material.SetTextureOffset(map, new Vector2(1, 0));
                material.SetColor(Urp ? "_BaseColor" : "_Color", new Color(1, 1, 1, 0.7f));
                material.SetFloat("_Cutoff", 0.5f);
                material.EnableKeyword("_ALPHATEST_ON");
                if (isTwoSided) material.SetFloat("_Cull", (float)CullMode.Off);
                return Compare.Draw(quad, Sight.Read(Render, "box.json"), out _).Around();
            }
            finally
            {
                Object.DestroyImmediate(quad);
                Object.DestroyImmediate(material);
                Object.DestroyImmediate(picture);
            }
        }

        // The quad is from 321.5 to 476.1 in the picture, and its middle from 387.3 at its foot to 393 at its top.
        [Test]
        public void a_material_that_is_cut_out_is_cut_at_its_threshold()
        {
            var seen = Cut(180, false);

            Assert.That(seen.X, Is.EqualTo(387.3).Within(2), "the left: the middle of the quad");
            Assert.That(seen.X + seen.Width, Is.EqualTo(476.1).Within(2), "the right");
        }

        [Test]
        public void a_material_of_two_sides_is_seen_from_its_back()
        {
            Assume.That(Urp, "Standard draws one side");

            var seen = Cut(0, true);

            // From there, the half that is left is on the other side.
            Assert.That(seen.X, Is.EqualTo(321.5).Within(2), "the left");
            Assert.That(seen.X + seen.Width, Is.EqualTo(393).Within(2), "the right: the middle of the quad");
        }

        [Test]
        public void a_picture_that_would_be_an_asset_is_refused()
        {
            foreach (var folder in new[] { "Assets", "Packages" })
                Assert.That(Assert.Throws<Build.Error>(() => Compare.Run(Application.dataPath + "/../" + folder + "/yard/yard.json", Root + "/yard.prefab")).Message, Does.Contain("is in " + folder + "/"));
        }

        [Test]
        public void what_differs_is_said_when_its_picture_cannot_be_written()
        {
            var render = Pictured(Prefab("yard", Floor, Crate));
            Directory.CreateDirectory(Path.Combine(pictures, "box.unity.png"));
            LogAssert.Expect(LogType.Log, new Regex("The outline is the same"));

            Assert.That(Assert.Throws<IOException>(() => Compare.Run(render, Root + "/yard.prefab")).Message, Does.Contain("cannot be written"));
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
                Assert.That(EditorSceneManager.previewSceneCount, Is.EqualTo(previews), "no scene of preview is left");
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
