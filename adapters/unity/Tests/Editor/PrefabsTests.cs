// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using Object = UnityEngine.Object;

namespace Kassets.Tests
{
    // The scenarios of the package in the editor, on the street of Data~ (made by its make.sh). Each
    // test has a folder of its own in Assets, taken away after it.
    public sealed class PrefabsTests
    {
        const string Lamp = "street-2c3a658b", Row = "street-9a9610cc", Street = "street-0644fafa", Bench = "street-fd1b4ef4";
        string folder, description;

        string Prefabs => folder + "/street_prefabs";
        string AssemblyPrefab => folder + "/street.prefab";
        string PiecePrefab(string piece) => Prefabs + "/" + piece + ".prefab";

        static string Data() =>
            UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(PrefabsTests).Assembly).resolvedPath + "/Tests/Editor/Data~";

        [SetUp]
        public void Before()
        {
            folder = "Assets/KassetsTests/" + TestContext.CurrentContext.Test.MethodName;
            AssetDatabase.DeleteAsset(folder);
            Directory.CreateDirectory(folder);
            File.Copy(Data() + "/street.json", folder + "/street.json");
            Copy(Data() + "/street_pieces", folder + "/street_pieces");
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            description = folder + "/street.json";
        }

        [TearDown]
        public void After()
        {
            EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
            AssetDatabase.DeleteAsset(folder);
            AssetDatabase.DeleteAsset("Assets/KassetsTests");
            KassetsSettings.instance.filter = PictureFilter.AsImported;
        }

        static void Copy(string from, string to)
        {
            Directory.CreateDirectory(to);
            foreach (var file in Directory.GetFiles(from)) File.Copy(file, Path.Combine(to, Path.GetFileName(file)));
            foreach (var dir in Directory.GetDirectories(from)) Copy(dir, Path.Combine(to, Path.GetFileName(dir)));
        }

        Result Make()
        {
            var result = KassetsPrefabs.Make(description);
            Assert.That(result.Error, Is.Null, "the import failed");
            return result;
        }

        // The description changed as a second export would: its text, one replacement after the other.
        void Change(params string[] pairs)
        {
            var text = File.ReadAllText(description);
            for (var i = 0; i < pairs.Length; i += 2)
            {
                Assert.That(text.Contains(pairs[i]), "not in the description: " + pairs[i]);
                text = text.Replace(pairs[i], pairs[i + 1]);
            }
            File.WriteAllText(description, text);
            AssetDatabase.ImportAsset(description);
        }

        static void InContents(string prefab, Action<GameObject> look)
        {
            var root = PrefabUtility.LoadPrefabContents(prefab);
            try { look(root); }
            finally { PrefabUtility.UnloadPrefabContents(root); }
        }

        static bool IsInstanceOf(GameObject obj, GameObject prefab)
        {
            for (var o = PrefabUtility.GetCorrespondingObjectFromSource(obj); o != null; o = PrefabUtility.GetCorrespondingObjectFromSource(o))
                if (o == prefab) return true;
            return false;
        }

        static List<Transform> Named(GameObject root, string start) =>
            root.GetComponentsInChildren<Transform>(true).Where(t => t.name.StartsWith(start) && PrefabUtility.GetNearestPrefabInstanceRoot(t.gameObject) == t.gameObject).ToList();

        Dictionary<string, string> Files()
        {
            var sha = System.Security.Cryptography.SHA256.Create();
            return Directory.GetFiles(folder, "*", SearchOption.AllDirectories)
                .ToDictionary(f => f.Replace('\\', '/'), f => Convert.ToBase64String(sha.ComputeHash(File.ReadAllBytes(f))));
        }

        [Test]
        public void ten_lamps_are_ten_instances_of_one_prefab()
        {
            Make();
            var lamp = AssetDatabase.LoadAssetAtPath<GameObject>(PiecePrefab(Lamp));
            Assert.That(lamp, Is.Not.Null, "no prefab for the lamp");
            InContents(AssemblyPrefab, street =>
            {
                var lamps = Named(street, "lamp_");
                Assert.That(lamps.Count, Is.EqualTo(10));
                Assert.That(lamps.All(l => IsInstanceOf(l.gameObject, lamp)), "a lamp is not an instance of the prefab of the lamp");
            });
            // To change that prefab changes the ten.
            InContents(PiecePrefab(Lamp), root =>
            {
                root.AddComponent<BoxCollider>();
                PrefabUtility.SaveAsPrefabAsset(root, PiecePrefab(Lamp));
            });
            InContents(AssemblyPrefab, street =>
                Assert.That(Named(street, "lamp_").Count(l => l.GetComponent<BoxCollider>() != null), Is.EqualTo(10)));
        }

        [Test]
        public void an_assembly_inside_another_is_a_prefab()
        {
            Make();
            var row = AssetDatabase.LoadAssetAtPath<GameObject>(PiecePrefab(Row));
            Assert.That(row, Is.Not.Null, "no prefab for the row");
            Assert.That(PrefabUtility.GetPrefabAssetType(row), Is.EqualTo(PrefabAssetType.Variant), "the row is not a variant of its model");
            Assert.That(AssetDatabase.GetAssetPath(PrefabUtility.GetCorrespondingObjectFromSource(row)), Is.EqualTo(folder + "/street_pieces/" + Row + ".fbx"));
            InContents(PiecePrefab(Row), r => Assert.That(Named(r, "lamp_").Count, Is.EqualTo(5), "lamps in the row"));
            var street = AssetDatabase.LoadAssetAtPath<GameObject>(AssemblyPrefab);
            Assert.That(PrefabUtility.GetPrefabAssetType(street), Is.EqualTo(PrefabAssetType.Variant), "the street is not a variant of its model");
            InContents(AssemblyPrefab, s =>
            {
                var rows = s.transform.Cast<Transform>().Where(t => t.name == "north" || t.name == "south").ToList();
                Assert.That(rows.Count, Is.EqualTo(2));
                Assert.That(rows.All(t => PrefabUtility.GetCorrespondingObjectFromSource(t.gameObject) == row), "a row is not an instance of its prefab");
            });
        }

        // The place of each occurrence in the space of Kassets, from the description alone: the parts
        // that hold them are the roots of their pieces, at the origin.
        static Dictionary<string, KeyValuePair<double[], double[]>> Expected(Description d)
        {
            var world = new Dictionary<string, KeyValuePair<double[], double[]>>();
            foreach (var o in d.Occurrences)
            {
                double[] p = o.Place.Position, q = o.Place.Rotation;
                if (o.Holder != null)
                {
                    var h = world[o.Holder];
                    p = Add(h.Key, Turn(h.Value, p));
                    q = Mul(h.Value, q);
                }
                world[o.Path] = new KeyValuePair<double[], double[]>(p, q);
            }
            return world;
        }

        static double[] Add(double[] a, double[] b) => new[] { a[0] + b[0], a[1] + b[1], a[2] + b[2] };

        static double[] Mul(double[] a, double[] b) => new[]
        {
            a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
            a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
            a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
            a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
        };

        static double[] Turn(double[] q, double[] v)
        {
            var r = Mul(Mul(q, new[] { v[0], v[1], v[2], 0 }), new[] { -q[0], -q[1], -q[2], q[3] });
            return new[] { r[0], r[1], r[2] };
        }

        [Test]
        public void each_occurrence_is_where_the_description_says()
        {
            Make();
            var d = Description.ReadFile(description, out var error);
            Assert.That(error, Is.Null);
            var expected = Expected(d);
            var checkedCount = 0;
            InContents(AssemblyPrefab, street =>
            {
                foreach (var o in d.Occurrences.Skip(1))
                {
                    var t = street.transform;
                    foreach (var step in o.Path.Split('/').Skip(1))
                        t = t.Cast<Transform>().Single(c => c.name == step && PrefabUtility.GetNearestPrefabInstanceRoot(c.gameObject) == c.gameObject);
                    var e = expected[o.Path];
                    var position = new Vector3((float)-e.Key[0], (float)e.Key[1], (float)e.Key[2]);
                    var rotation = new Quaternion((float)e.Value[0], (float)-e.Value[1], (float)-e.Value[2], (float)e.Value[3]);
                    Assert.That(Vector3.Distance(t.position, position), Is.LessThan(0.0001f), o.Path + " is at " + t.position.ToString("F5"));
                    Assert.That(Quaternion.Angle(t.rotation, rotation), Is.LessThan(0.01f), o.Path + " is turned " + t.rotation.eulerAngles.ToString("F4"));
                    checkedCount++;
                }
            });
            Assert.That(checkedCount, Is.EqualTo(13));
        }

        [Test]
        public void a_prefab_of_the_project_takes_the_place_of_a_piece()
        {
            Make();
            var cube = GameObject.CreatePrimitive(PrimitiveType.Cube);
            var mine = PrefabUtility.SaveAsPrefabAsset(cube, folder + "/my_bench.prefab");
            Object.DestroyImmediate(cube);
            var asset = AssetDatabase.LoadAssetAtPath<KassetsAssembly>(Prefabs + "/kassets.asset");
            asset.replacements.Add(new KassetsAssembly.Replacement { piece = Bench, prefab = mine });
            EditorUtility.SetDirty(asset);
            AssetDatabase.SaveAssetIfDirty(asset);

            var plan = KassetsPrefabs.Plan(description).Plan;
            Assert.That(plan.Changes.Single().Kind, Is.EqualTo(Kind.Replaced), "what is said first");
            Make();
            for (var i = 0; i < 2; i++)
            {
                InContents(AssemblyPrefab, street =>
                {
                    var bench = street.transform.Find("bench");
                    Assert.That(AssetDatabase.GetAssetPath(PrefabUtility.GetCorrespondingObjectFromSource(bench.gameObject)), Is.EqualTo(folder + "/my_bench.prefab"));
                    Assert.That(bench.localPosition.x, Is.EqualTo(-6f).Within(0.0001f), "its place");
                });
                // It stays after the next import.
                Assert.That(KassetsPrefabs.Plan(description).Plan.Empty, "the next import changes something");
                Make();
            }
        }

        [Test]
        public void no_scene_is_changed()
        {
            var scenePath = folder + "/street.unity";
            var scene = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
            new GameObject("something of the scene");
            EditorSceneManager.SaveScene(scene, scenePath);
            Make();
            Assert.That(scene.isDirty, Is.False, "the first import marks the open scene as modified");

            PrefabUtility.InstantiatePrefab(AssetDatabase.LoadAssetAtPath<GameObject>(AssemblyPrefab), scene);
            EditorSceneManager.SaveScene(scene);
            var before = File.ReadAllBytes(scenePath);
            Change("[36.0, 0.0, 0.0]", "[40.0, 0.0, 0.0]");
            Assert.That(KassetsPrefabs.Plan(description).Plan.Changes.Single().Kind, Is.EqualTo(Kind.Moved));
            Make();
            Assert.That(scene.isDirty, Is.False, "an import marks the open scene as modified");
            Assert.That(File.ReadAllBytes(scenePath), Is.EqualTo(before), "the file of the scene changed");
        }

        [Test]
        public void a_failed_import_leaves_the_prefabs_as_they_were()
        {
            Make();
            var before = Files();
            // A lamp moved, and the bench under a part that its holder does not have.
            Change("[36.0, 0.0, 0.0]", "[40.0, 0.0, 0.0]", "\"parent\": \"street-0644fafa\",\n      \"position\": [6.0", "\"parent\": \"street-0644fafa/nowhere\",\n      \"position\": [6.0");
            var result = KassetsPrefabs.Make(description);
            Assert.That(result.Error, Does.Contain("street-0644fafa/nowhere"), "what is said");
            before.Remove(description);
            var after = Files();
            after.Remove(description);
            Assert.That(after, Is.EquivalentTo(before), "a file changed");

            // A piece that is not there.
            Change("street-0644fafa/nowhere", "street-0644fafa", "street_pieces/" + Lamp + ".fbx", "street_pieces/street-00000000.fbx");
            result = KassetsPrefabs.Make(description);
            Assert.That(result.Error, Does.Contain("street-00000000"), "what is said");
            after = Files();
            after.Remove(description);
            Assert.That(after, Is.EquivalentTo(before), "a file changed");
        }

        [Test]
        public void a_built_game_holds_nothing_of_the_package()
        {
            Make();
            var scenePath = folder + "/game.unity";
            var scene = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
            PrefabUtility.InstantiatePrefab(AssetDatabase.LoadAssetAtPath<GameObject>(AssemblyPrefab), scene);
            EditorSceneManager.SaveScene(scene, scenePath);
            var output = Path.GetFullPath("Temp/KassetsGame");
            if (Directory.Exists(output)) Directory.Delete(output, true);
            var report = BuildPipeline.BuildPlayer(new BuildPlayerOptions
            {
                scenes = new[] { scenePath },
                locationPathName = output + "/game.x86_64",
                target = BuildTarget.StandaloneLinux64,
                options = BuildOptions.None,
            });
            Assert.That(report.summary.result, Is.EqualTo(UnityEditor.Build.Reporting.BuildResult.Succeeded), "the game is not built");
            var files = Directory.GetFiles(output, "*", SearchOption.AllDirectories);
            Assert.That(files.Any(f => f.EndsWith("game.x86_64")), "no game");
            Assert.That(files.Where(f => Path.GetFileName(f).StartsWith("Kassets")), Is.Empty, "a file of the package");
            foreach (var file in files)
            {
                var text = System.Text.Encoding.ASCII.GetString(File.ReadAllBytes(file));
                foreach (var word in new[] { "Kassets.Editor", "Kassets.Description", "KassetsAssembly", "KassetsPrefabs" })
                    Assert.That(text.Contains(word), Is.False, file + " holds " + word);
            }
            Assert.That(files.Any(f => System.Text.Encoding.ASCII.GetString(File.ReadAllBytes(f)).Contains("lamp_4")), "the street is not in the game");
            Directory.Delete(output, true);
        }

        [Test]
        public void the_metal_of_a_material_is_there()
        {
            var materials = AssetDatabase.LoadAllAssetsAtPath(folder + "/street_pieces/" + Lamp + ".fbx").OfType<Material>().ToList();
            var iron = materials.Single(m => m.name == "iron");
            Assert.That(iron.HasProperty("_Metallic"), "no _Metallic on " + iron.shader.name);
            Assert.That(iron.GetFloat("_Metallic"), Is.EqualTo(1f), "the metal of " + iron.shader.name);
            var colour = iron.HasProperty("_BaseColor") ? iron.GetColor("_BaseColor") : iron.GetColor("_Color");
            Assert.That(colour.r, Is.EqualTo(0x3a / 255f).Within(0.002f), "its colour");
            var paint = AssetDatabase.LoadAllAssetsAtPath(folder + "/street_pieces/" + Row + ".fbx").OfType<Material>().Single(m => m.name == "paint");
            Assert.That(paint.GetFloat("_Metallic"), Is.EqualTo(0f), "the paint is no metal");
        }

        [Test]
        public void the_filter_that_the_project_asked_for_stays_on_a_new_picture()
        {
            KassetsSettings.instance.filter = PictureFilter.Point;
            var pictures = folder + "/street_pieces/" + Bench + "_textures";
            // The pictures of a second export: Kassets names them after their content.
            var newer = pictures + "/wood_color-000000000000.png";
            File.Copy(Directory.GetFiles(pictures, "wood_color-*.png")[0], newer);
            var elsewhere = folder + "/elsewhere.png";
            File.Copy(newer, elsewhere);
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            Assert.That(((TextureImporter)AssetImporter.GetAtPath(newer)).filterMode, Is.EqualTo(FilterMode.Point), "the new picture");
            Assert.That(((TextureImporter)AssetImporter.GetAtPath(elsewhere)).filterMode, Is.EqualTo(FilterMode.Bilinear), "a picture that is not of Kassets");
        }

        [Test]
        public void a_picture_used_as_a_normal_map_is_marked_as_such()
        {
            Make();
            var normal = Directory.GetFiles(folder + "/street_pieces/" + Bench + "_textures", "wood_normal-*.png")[0].Replace('\\', '/');
            var colour = Directory.GetFiles(folder + "/street_pieces/" + Bench + "_textures", "wood_color-*.png")[0].Replace('\\', '/');
            Assert.That(((TextureImporter)AssetImporter.GetAtPath(normal)).textureType, Is.EqualTo(TextureImporterType.NormalMap));
            Assert.That(((TextureImporter)AssetImporter.GetAtPath(colour)).textureType, Is.EqualTo(TextureImporterType.Default));
        }

        [Test]
        public void a_material_given_to_a_name_is_on_every_piece()
        {
            Make();
            var mine = new Material(Shader.Find("Hidden/InternalErrorShader"));
            AssetDatabase.CreateAsset(mine, folder + "/my_iron.mat");
            var asset = AssetDatabase.LoadAssetAtPath<KassetsAssembly>(Prefabs + "/kassets.asset");
            asset.materials.Add(new KassetsAssembly.MaterialName { name = "iron", material = mine });
            EditorUtility.SetDirty(asset);
            AssetDatabase.SaveAssetIfDirty(asset);
            Make();
            InContents(AssemblyPrefab, street =>
            {
                // The lamps, two parts each, and the bench.
                var iron = street.GetComponentsInChildren<Renderer>(true)
                    .Where(r => r.sharedMaterials.Any(m => m != null && (m == mine || m.name == "iron"))).ToList();
                Assert.That(iron.Count, Is.GreaterThanOrEqualTo(21));
                Assert.That(iron.All(r => r.sharedMaterials.Contains(mine) && !r.sharedMaterials.Any(m => m != null && m.name == "iron")),
                    "a part is not of the project's iron");
            });
        }

        [Test]
        public void an_occurrence_that_is_gone_is_taken_away_unless_it_was_changed()
        {
            Make();
            InContents(PiecePrefab(Row), row =>
            {
                row.transform.Cast<Transform>().Single(t => t.name == "lamp_2").gameObject.AddComponent<BoxCollider>();
                PrefabUtility.SaveAsPrefabAsset(row, PiecePrefab(Row));
            });
            var text = File.ReadAllText(description);
            foreach (var gone in new[] { "lamp_2", "lamp_3" })
                foreach (var row in new[] { "north", "south" })
                {
                    var start = text.IndexOf("    {\n      \"path\": \"street/" + row + "/" + gone + "\"", StringComparison.Ordinal);
                    var end = text.IndexOf("    },\n", start, StringComparison.Ordinal) + "    },\n".Length;
                    text = text.Remove(start, end - start);
                }
            File.WriteAllText(description, text);
            AssetDatabase.ImportAsset(description);
            var plan = KassetsPrefabs.Plan(description).Plan;
            Assert.That(plan.Changes.Select(c => c.Kind + " " + c.Slot), Is.EquivalentTo(new[] { "Kept " + Row + "/lamp_2", "Removed " + Row + "/lamp_3" }));
            Make();
            InContents(PiecePrefab(Row), row =>
                Assert.That(Named(row, "lamp_").Select(t => t.name), Is.EquivalentTo(new[] { "lamp_1", "lamp_2", "lamp_4", "lamp_5" })));
        }

        [Test]
        public void the_same_description_twice_writes_nothing()
        {
            Make();
            var before = Files();
            var result = Make();
            Assert.That(result.Written, Is.False);
            Assert.That(Files(), Is.EquivalentTo(before));
        }
    }
}
