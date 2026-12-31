// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.TestTools;

namespace Kassets.Tests
{
    // The scenarios of the package, on builds written by hand (Data~): a lamp with a point, a yard that
    // places two of them on a slab, a place that holds two yards, a gate of two leaves. Each test has
    // its own folders in the project and its own copy of the build.
    public sealed partial class ExportTests
    {
        const string Root = "Assets/KassetsTests";
        string build;
        Folders folders;

        static string Data => Path.Combine(UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(Export).Assembly).resolvedPath, "Tests", "Editor", "Data~");

        [SetUp]
        public void Make()
        {
            build = Path.Combine(Path.GetTempPath(), "kassets-build-" + System.Guid.NewGuid().ToString("N"));
            Copy(Path.Combine(Data, "build"), build);
            AssetDatabase.DeleteAsset(Root);
            folders = new Folders { Build = build, Generated = Root + "/Kassets", Variants = Root + "/Prefabs" };
        }

        [TearDown]
        public void Clean()
        {
            Journal.Hook = null;
            if (Directory.Exists(Journal.Folder)) Directory.Delete(Journal.Folder, true);
            AssetDatabase.DeleteAsset(Root);
            if (Directory.Exists(build)) Directory.Delete(build, true);
        }

        static void Copy(string from, string to)
        {
            foreach (var file in Directory.GetFiles(from, "*", SearchOption.AllDirectories))
            {
                var target = Path.Combine(to, file.Substring(from.Length + 1));
                Directory.CreateDirectory(Path.GetDirectoryName(target));
                File.Copy(file, target, true);
            }
        }

        // What a merge leaves when it keeps the .meta of one branch: the record of a base without one of
        // the objects of its file.
        static void Forget(string path, string identity)
        {
            var importer = AssetImporter.GetAtPath(path);
            var record = Record.Read(importer.userData);
            Assert.That(record.Objects.Remove(identity), identity + " was in the record");
            importer.userData = Fingerprint.Keep(importer.userData, record.Write());
            importer.SaveAndReimport();
        }

        // What Unity says of a prefab that asks for one that is not there, as it reads it.
        static void ExpectMissing(params string[] readers)
        {
            foreach (var reader in readers)
                LogAssert.Expect(LogType.Error, new Regex(Regex.Escape(reader) + "(.|\n)*Missing Prefab with guid"));
        }

        // The second build: the post of the lamp is named pole, and the yard has a lamp before the others.
        void Second() => Copy(Path.Combine(Data, "second"), build);

        string Base(string name) => Root + "/Kassets/Bases/" + name + ".base.prefab";
        string Variant(string name) => Root + "/Prefabs/" + name + ".prefab";

        static GameObject Load(string path) => AssetDatabase.LoadAssetAtPath<GameObject>(path);

        static long Local(Object o)
        {
            AssetDatabase.TryGetGUIDAndLocalFileIdentifier(o, out string _, out long id);
            return id;
        }

        static byte[] Bytes(string path) => File.ReadAllBytes(path);

        // Every file of the tests in the project, by its path as Unity writes it, with its bytes.
        static Dictionary<string, byte[]> Files() =>
            !Directory.Exists(Root) ? new Dictionary<string, byte[]>() : Directory.GetFiles(Root, "*", SearchOption.AllDirectories).ToDictionary(f => f.Replace('\\', '/'), Bytes);

        [Test]
        public void a_first_export_makes_a_base_and_its_variant()
        {
            Export.Run(folders);

            var lamp = Load(Base("lamp"));
            Assert.That(lamp, Is.Not.Null, "the base of the lamp");
            Assert.That(PrefabUtility.GetPrefabAssetType(lamp), Is.EqualTo(PrefabAssetType.Regular), "a native prefab, not a variant of the model");
            Assert.That(lamp.transform.Cast<Transform>().Select(t => t.name), Is.EqualTo(new[] { "post", "head", "light" }));
            var post = lamp.transform.Find("post");
            Assert.That(AssetDatabase.GetAssetPath(post.GetComponent<MeshFilter>().sharedMesh), Is.EqualTo(Root + "/Kassets/Models/lamp.fbx"));
            Assert.That(post.GetComponent<MeshRenderer>().sharedMaterial, Is.EqualTo(AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/steel.mat")));
            Assert.That(lamp.transform.Find("head").localPosition, Is.EqualTo(new Vector3(0, 3.1f, 0)));
            Assert.That(lamp.transform.Find("light").GetComponents<Component>().Length, Is.EqualTo(1), "a point is an empty object");
            Assert.That(lamp.GetComponentsInChildren<Component>(true).All(c => c.GetType().Assembly == typeof(GameObject).Assembly || c.GetType().Namespace.StartsWith("UnityEngine")), "no component of the package");

            var variant = Load(Variant("lamp"));
            Assert.That(PrefabUtility.GetPrefabAssetType(variant), Is.EqualTo(PrefabAssetType.Variant));
            Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(variant), Is.EqualTo(lamp));
            Assert.That(variant.transform.childCount, Is.EqualTo(3));
            Assert.That(PrefabUtility.GetObjectOverrides(variant).Count + PrefabUtility.GetAddedComponents(variant).Count + PrefabUtility.GetAddedGameObjects(variant).Count, Is.EqualTo(0), "empty");

            var stone = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/stone.mat");
            Assert.That(stone.mainTexture, Is.EqualTo(AssetDatabase.LoadAssetAtPath<Texture>(Root + "/Kassets/Pictures/stone.png")));
            var steel = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/steel.mat");
            Assert.That(steel.GetFloat("_Metallic"), Is.EqualTo(1));
            Assert.That(steel.GetFloat(steel.HasProperty("_Smoothness") ? "_Smoothness" : "_Glossiness"), Is.EqualTo(0.5f));

            // The ids are derived from the identities: another clone that exports the same makes the same files.
            Assert.That(AssetDatabase.AssetPathToGUID(Base("lamp")), Is.EqualTo(Ids.Guid("base", "parts/lamp")));
            Assert.That(AssetDatabase.AssetPathToGUID(Variant("lamp")), Is.EqualTo(Ids.Guid("variant", "parts/lamp")));
            Assert.That(Local(post.gameObject), Is.EqualTo(Ids.FileId("base\nparts/lamp", "post", typeof(GameObject).FullName)));
            // Those of a nested prefab are mixed by Unity, as Ids.Stripped does.
            var placed = Load(Base("yard")).transform.Find("lamp_west/post").gameObject;
            Assert.That(Local(placed), Is.EqualTo(Ids.Stripped(Ids.FileId("base\nyard", "lamp_left", "PrefabInstance"), Local(variant.transform.Find("post").gameObject))));
        }

        [Test]
        public void a_second_export_never_writes_a_variant()
        {
            Export.Run(folders);
            var variants = new[] { "lamp", "yard", "place", "gate" }.ToDictionary(n => n, n => Bytes(Variant(n)));
            var metas = variants.Keys.ToDictionary(n => n, n => Bytes(Variant(n) + ".meta"));
            Second();

            var written = Export.Run(folders).Written;

            Assert.That(written, Does.Contain(Base("lamp")), "the base changed");
            Assert.That(written.Where(p => p.StartsWith(Root + "/Prefabs")), Is.Empty);
            foreach (var name in variants.Keys)
            {
                Assert.That(Bytes(Variant(name)), Is.EqualTo(variants[name]), name);
                Assert.That(Bytes(Variant(name) + ".meta"), Is.EqualTo(metas[name]), name + ".meta");
            }
        }

        [Test]
        public void an_object_that_is_renamed_keeps_its_file_id()
        {
            Export.Run(folders);
            var post = Local(Load(Base("lamp")).transform.Find("post").gameObject);
            var placed = Local(Load(Base("yard")).transform.Find("lamp_west/post").gameObject);
            Second();

            Export.Run(folders);

            var lamp = Load(Base("lamp"));
            Assert.That(lamp.transform.Find("post"), Is.Null);
            Assert.That(Local(lamp.transform.Find("pole").gameObject), Is.EqualTo(post));
            Assert.That(Local(Load(Base("yard")).transform.Find("lamp_west/pole").gameObject), Is.EqualTo(placed), "as placed in the yard");
            Assert.That(lamp.transform.Find("pole").GetComponent<MeshFilter>().sharedMesh.name, Is.EqualTo("pole"), "the mesh of the new model");
        }

        [Test]
        public void an_occurrence_put_first_moves_no_other()
        {
            Export.Run(folders);
            var yard = Load(Base("yard"));
            var before = new[] { "slab", "lamp_west", "lamp_east" }.ToDictionary(n => n, n => (Local(yard.transform.Find(n).gameObject), yard.transform.Find(n).localPosition, yard.transform.Find(n).localRotation));
            Second();

            Export.Run(folders);

            yard = Load(Base("yard"));
            Assert.That(yard.transform.Cast<Transform>().Select(t => t.name), Is.EqualTo(new[] { "lamp_first", "slab", "lamp_west", "lamp_east" }));
            foreach (var pair in before)
            {
                var t = yard.transform.Find(pair.Key);
                Assert.That(Local(t.gameObject), Is.EqualTo(pair.Value.Item1), pair.Key);
                Assert.That(t.localPosition, Is.EqualTo(pair.Value.Item2), pair.Key);
                Assert.That(t.localRotation, Is.EqualTo(pair.Value.Item3), pair.Key);
            }
        }

        [Test]
        public void an_assembly_places_the_variants()
        {
            Export.Run(folders);

            var yard = Load(Base("yard"));
            var lamp = Load(Variant("lamp"));
            foreach (var name in new[] { "lamp_west", "lamp_east" })
            {
                var placed = yard.transform.Find(name).gameObject;
                Assert.That(PrefabUtility.GetOutermostPrefabInstanceRoot(placed), Is.EqualTo(placed), name);
                Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(placed), Is.EqualTo(lamp), name + " is the variant of the lamp");
            }
            // Kassets is right-handed: X is mirrored, a half turn around Y stays one.
            Assert.That(yard.transform.Find("lamp_west").localPosition, Is.EqualTo(new Vector3(3, 0.2f, 1)));
            Assert.That(Quaternion.Angle(yard.transform.Find("lamp_east").localRotation, Quaternion.Euler(0, 180, 0)), Is.LessThan(0.01f));
            Assert.That(yard.transform.Find("lamp_east").localScale, Is.EqualTo(Vector3.one));
        }

        [Test]
        public void a_variant_that_was_moved_is_found()
        {
            Export.Run(folders);
            AssetDatabase.CreateFolder(Root, "Elsewhere");
            Assert.That(AssetDatabase.MoveAsset(Variant("lamp"), Root + "/Elsewhere/street lamp.prefab"), Is.Empty);
            Second();

            var written = Export.Run(folders).Written;

            var moved = Load(Root + "/Elsewhere/street lamp.prefab");
            Assert.That(File.Exists(Variant("lamp")), Is.False, "no second variant");
            Assert.That(written.Where(p => p.EndsWith(".prefab") && !p.Contains("/Kassets/Bases/")), Is.Empty);
            var first = Load(Base("yard")).transform.Find("lamp_first").gameObject;
            Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(first), Is.EqualTo(moved));
        }

        [Test]
        public void a_base_that_was_lost_comes_back_to_its_variant()
        {
            Export.Run(folders);
            // What the project puts on its variant.
            var contents = PrefabUtility.LoadPrefabContents(Variant("lamp"));
            contents.AddComponent<Light>();
            PrefabUtility.SaveAsPrefabAsset(contents, Variant("lamp"));
            PrefabUtility.UnloadPrefabContents(contents);
            var variant = Bytes(Variant("lamp"));
            var post = Local(Load(Base("lamp")).transform.Find("post").gameObject);
            ExpectMissing(Variant("lamp"));
            Assert.That(AssetDatabase.DeleteAsset(Base("lamp")), "the base is taken away");

            var written = Export.Run(folders).Written;

            Assert.That(written.Where(p => p.StartsWith(Root + "/Prefabs")), Is.Empty);
            Assert.That(File.Exists(Variant("lamp 2")), Is.False, "no second variant");
            Assert.That(Bytes(Variant("lamp")), Is.EqualTo(variant));
            Assert.That(Local(Load(Base("lamp")).transform.Find("post").gameObject), Is.EqualTo(post), "the same ids");
            Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(Load(Variant("lamp"))), Is.EqualTo(Load(Base("lamp"))));
            foreach (var name in new[] { "lamp_west", "lamp_east" })
            {
                var placed = Load(Base("yard")).transform.Find(name).gameObject;
                Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(placed), Is.EqualTo(Load(Variant("lamp"))), name);
                Assert.That(placed.GetComponent<Light>() != null, name + " has what the project added");
            }
        }

        [Test]
        public void a_base_without_its_record_is_named()
        {
            Export.Run(folders);
            var importer = AssetImporter.GetAtPath(Base("lamp"));
            importer.userData = "";
            importer.SaveAndReimport();
            Second();
            var files = Directory.GetFiles(Root, "*", SearchOption.AllDirectories).ToDictionary(f => f, Bytes);

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.StartWith("the check stops it, for these 2 reasons:\n- "), "it ends the sentence of the Console");
            Assert.That(e.Message, Does.Contain(Base("lamp")).And.Contain("parts/lamp").And.Contain("Git"));
            Assert.That(Directory.GetFiles(Root, "*", SearchOption.AllDirectories), Is.EquivalentTo(files.Keys));
            foreach (var pair in files) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), "nothing is written: " + pair.Key);
        }

        [Test]
        public void a_base_that_was_moved_is_found()
        {
            Export.Run(folders);
            // As Git does: the editor moves nothing in the generated folder, and would name the root after the file.
            File.Move(Base("lamp"), Root + "/Kassets/a.prefab");
            File.Move(Base("lamp") + ".meta", Root + "/Kassets/a.prefab.meta");
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            Second();

            var written = Export.Run(folders).Written;

            Assert.That(written, Does.Contain(Root + "/Kassets/a.prefab"));
            Assert.That(File.Exists(Base("lamp")), Is.False, "no second base");
            Assert.That(written.Where(p => p.StartsWith(Root + "/Prefabs")), Is.Empty);
            Assert.That(Load(Root + "/Kassets/a.prefab").transform.Find("pole"), Is.Not.Null);
        }

        [Test]
        public void a_generated_folder_that_was_moved_makes_no_second_variant()
        {
            Export.Run(folders);
            Assert.That(AssetDatabase.MoveAsset(Root + "/Kassets", Root + "/Moved"), Is.Empty);

            var written = Export.Run(folders).Written;

            Assert.That(written.Where(p => p.EndsWith(".prefab") || p.EndsWith(".prefab.meta")), Is.Empty);
            Assert.That(AssetDatabase.AssetPathToGUID(Root + "/Moved"), Is.EqualTo(Ids.Guid("folder", Root + "/Kassets")), "the folder that was moved keeps its guid");
        }

        // Kassets writes the index first with that mark, and again without it at the end (#579).
        [Test]
        public void a_build_that_is_not_finished_is_refused()
        {
            var index = Path.Combine(build, "index.json");
            File.WriteAllText(index, File.ReadAllText(index).Replace("\"version\": 1,", "\"version\": 1, \"unfinished\": true,"));

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain("index.json").And.Contain("not finished").And.Contain("Export again from Kassets"));
            Assert.That(Directory.Exists(Root), Is.False, "nothing is written");
        }

        // The renamed build: the left leaf of the gate is named leaf_west, in its description and in its model.
        void Renamed() => Copy(Path.Combine(Data, "renamed"), build);

        // A clip of a model, by its name.
        AnimationClip Clip(string name) =>
            AssetDatabase.LoadAllAssetsAtPath(Root + "/Kassets/Models/gate.fbx").OfType<AnimationClip>().SingleOrDefault(c => c.name == name);

        // The angle between two turns, in degrees, to the precision of their numbers: Quaternion.Angle says 0 below
        // a tenth of a degree.
        static float Between(Quaternion a, Quaternion b)
        {
            var d = Quaternion.Inverse(a) * b;
            return 2 * Mathf.Rad2Deg * Mathf.Atan2(new Vector3(d.x, d.y, d.z).magnitude, Mathf.Abs(d.w));
        }

        // The gate of the variant, at a moment of a clip, as an animator of the project plays it on an instance.
        void Played(AnimationClip clip, string left, params float[] moments)
        {
            var gate = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("gate")));
            try
            {
                foreach (var t in moments)
                {
                    clip.SampleAnimation(gate, t);
                    // A quarter turn in a second, evenly: Unity plays the keys of the file, straight lines between them.
                    Assert.That(Between(gate.transform.Find(left).localRotation, Quaternion.Euler(0, 90 * t, 0)), Is.LessThan(1e-3f), left + " at " + t);
                    Assert.That(Between(gate.transform.Find("leaf_right").localRotation, Quaternion.Euler(0, -90 * t, 0)), Is.LessThan(1e-3f), "leaf_right at " + t);
                }
            }
            finally
            {
                Object.DestroyImmediate(gate);
            }
        }

        [Test]
        public void a_clip_moves_the_objects_of_the_base()
        {
            Export.Run(folders);

            var clip = Clip("open");
            Assert.That(clip, Is.Not.Null, "the clip of the movement, under its name");
            Assert.That(clip.length, Is.EqualTo(1).Within(1e-6f), "its seconds");
            Played(clip, "leaf_left", 0, 0.125f, 0.25f, 0.6f, 1);
            // No player, no controller: the project makes its own.
            var gate = Load(Base("gate"));
            Assert.That(gate.GetComponentsInChildren<Animator>(true), Is.Empty);
            Assert.That(gate.GetComponentsInChildren<Animation>(true), Is.Empty);
            Assert.That(AssetDatabase.FindAssets("t:AnimatorController t:AnimationClip", new[] { Root + "/Kassets/Bases", Root + "/Prefabs" }), Is.Empty);
        }

        [Test]
        public void a_clip_still_moves_a_part_that_was_renamed()
        {
            Export.Run(folders);
            // As an Animator Controller of the project refers to it.
            var holder = Hold(Clip("open"));
            AssetDatabase.TryGetGUIDAndLocalFileIdentifier(Clip("open"), out string guid, out long id);
            Renamed();

            Export.Run(folders);

            var clip = Clip("open");
            AssetDatabase.TryGetGUIDAndLocalFileIdentifier(clip, out string guidAfter, out long idAfter);
            Assert.That((guidAfter, idAfter), Is.EqualTo((guid, id)), "the same guid and fileID");
            Resources.UnloadAsset(holder);
            Assert.That(AssetDatabase.LoadAssetAtPath<Holder>(Root + "/holder.asset").target, Is.EqualTo(clip));
            Assert.That(Load(Base("gate")).transform.Find("leaf_left"), Is.Null, "renamed");
            Played(clip, "leaf_west", 0.25f, 1);
        }

        // The build that Kassets made of Data~/made/project, in the place of the one written by hand.
        void Made()
        {
            Directory.Delete(build, true);
            Copy(Path.Combine(Data, "made", "build"), build);
        }

        [Test]
        public void a_clip_moves_the_second_of_two_parts_of_one_name()
        {
            Made();
            Export.Run(folders);

            var gate = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("gate")));
            try
            {
                foreach (var t in new[] { 0.25f, 1 })
                {
                    Clip("open").SampleAnimation(gate, t);
                    Assert.That(Between(gate.transform.GetChild(0).localRotation, Quaternion.identity), Is.LessThan(1e-3f), "the first leaf stays, at " + t);
                    Assert.That(Between(gate.transform.GetChild(1).localRotation, Quaternion.Euler(0, -90 * t, 0)), Is.LessThan(1e-3f), "the second leaf opens, at " + t);
                }
            }
            finally
            {
                Object.DestroyImmediate(gate);
            }
        }

        [Test]
        public void a_build_that_kassets_made_is_exported()
        {
            Made();
            Export.Run(folders);

            // An assembly that draws a floor of its own, whose name has a space and an accent, and places the variants.
            var yard = Load(Base("yard"));
            Assert.That(yard.transform.Cast<Transform>().Select(t => t.name), Is.EqualTo(new[] { "café floor", "lamp_west", "lamp_east", "gate", "crate_red" }));
            var floor = yard.transform.Find("café floor");
            Assert.That(floor.GetComponent<MeshFilter>().sharedMesh, Is.Not.Null, "the mesh of the floor");
            var stone = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/stone.mat");
            Assert.That(floor.GetComponent<MeshRenderer>().sharedMaterial, Is.EqualTo(stone));
            Assert.That(AssetDatabase.GetAssetPath(stone.mainTexture), Is.EqualTo(Root + "/Kassets/Pictures/textures_stone_color.png"), "its picture, whose id is a path, with one extension");
            var placed = new Dictionary<string, string> { ["lamp_west"] = "lamp", ["lamp_east"] = "lamp, mirrored", ["gate"] = "gate", ["crate_red"] = "crate, red" };
            foreach (var pair in placed)
                Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(yard.transform.Find(pair.Key).gameObject), Is.EqualTo(Load(Variant(pair.Value))), pair.Key);

            // A point, and the mirror: X goes the other way in Unity.
            Assert.That(Load(Base("lamp")).transform.Find("light").localPosition, Is.EqualTo(new Vector3(-0.3f, 3, 0)));
            Assert.That(Load(Base("lamp, mirrored")).transform.Find("light").localPosition, Is.EqualTo(new Vector3(0.3f, 3, 0)));

            // A variant, of a model of one part: its root draws.
            var crate = Load(Base("crate, red"));
            Assert.That(crate.GetComponent<MeshFilter>().sharedMesh, Is.Not.Null, "the mesh of the crate");
            Assert.That(crate.GetComponent<MeshRenderer>().sharedMaterial, Is.EqualTo(AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/oak, red.mat")));

            // A volume that is a box, and one that is not.
            var gate = Load(Base("gate"));
            Assert.That(gate.transform.Find("stop").GetComponent<BoxCollider>().size, Is.EqualTo(new Vector3(0.2f, 0.4f, 0.6f)));
            Assert.That(gate.transform.Find("sweep").GetComponent<MeshCollider>().sharedMesh, Is.Not.Null, "the mesh of the sweep");

            // A material with an orm picture.
            var brass = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/brass.mat");
            Assert.That(brass.GetTexture("_MetallicGlossMap"), Is.EqualTo(AssetDatabase.LoadAssetAtPath<Texture>(Metal("brass"))));
            HasPixels("brass", 1, 1);
        }

        [Test]
        public void a_volume_for_collisions_has_a_collider_that_follows_its_shape()
        {
            Export.Run(folders);

            var gate = Load(Base("gate"));
            var stop = gate.transform.Find("stop").GetComponent<BoxCollider>();
            Assert.That(stop, Is.Not.Null, "a box");
            Assert.That(stop.size, Is.EqualTo(new Vector3(0.2f, 0.2f, 0.2f)));
            Assert.That(stop.center, Is.EqualTo(Vector3.zero), "around the place of the node");
            Assert.That(Local(stop), Is.EqualTo(Ids.FileId("base\ngate", "stop", typeof(BoxCollider).FullName)), "a derived id");
            var sweep = gate.transform.Find("sweep").GetComponent<MeshCollider>();
            Assert.That(sweep, Is.Not.Null, "a mesh");
            Assert.That(sweep.sharedMesh, Is.EqualTo(AssetDatabase.LoadAllAssetsAtPath(Root + "/Kassets/Models/gate.fbx").OfType<Mesh>().Single(m => m.name == "sweep")));
            Assert.That(sweep.convex, Is.False, "the shape as it is");
            foreach (var name in new[] { "stop", "sweep" })
                Assert.That(gate.transform.Find(name).GetComponents<Component>().Length, Is.EqualTo(2), name + " is not drawn");

            // What the project sets on it stays, and the shape follows the build.
            OnVariant("gate", v => v.transform.Find("stop").GetComponent<BoxCollider>().isTrigger = true);
            Edit("outputs/gate.json", t => t.Replace("\"box\": [0.2, 0.2, 0.2]", "\"box\": [0.4, 0.2, 0.3]"));
            Export.Run(folders);

            stop = Load(Base("gate")).transform.Find("stop").GetComponent<BoxCollider>();
            Assert.That(stop.size, Is.EqualTo(new Vector3(0.4f, 0.2f, 0.3f)));
            Assert.That(Local(stop), Is.EqualTo(Ids.FileId("base\ngate", "stop", typeof(BoxCollider).FullName)), "the same collider");
            var placed = Load(Variant("gate")).transform.Find("stop").GetComponent<BoxCollider>();
            Assert.That(placed.isTrigger, Is.True, "what the variant sets");
            Assert.That(placed.size, Is.EqualTo(new Vector3(0.4f, 0.2f, 0.3f)));
        }

        [Test]
        public void a_volume_without_a_role_has_none()
        {
            LogAssert.Expect(LogType.Warning, Said("does not know", "\"sound\"", "1 point or volume"));

            Export.Run(folders);

            var gate = Load(Base("gate"));
            foreach (var name in new[] { "reach", "bell" })
                Assert.That(gate.transform.Find(name).GetComponents<Component>().Length, Is.EqualTo(1), name + " is an empty object");
        }

        [Test]
        public void a_collider_that_goes_stops_what_refers_to_it()
        {
            Export.Run(folders);
            var holder = Hold(Load(Variant("gate")).transform.Find("stop").GetComponent<BoxCollider>());
            Edit("outputs/gate.json", t => t.Replace("\"name\": \"stop\", \"label\": null, \"kind\": \"volume\", \"role\": \"collision\"",
                "\"name\": \"stop\", \"label\": null, \"kind\": \"volume\", \"role\": \"step\""));
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(Said(Root + "/holder.asset", "BoxCollider", "stop").IsMatch(e.Message), e.Message);
            NothingWritten(files);
            holder.target = null;
            EditorUtility.SetDirty(holder);
            AssetDatabase.SaveAssetIfDirty(holder);
            Export.Run(folders);
            Assert.That(Load(Base("gate")).transform.Find("stop").GetComponents<Component>().Length, Is.EqualTo(1), "the collider went");
        }

        // The box of the gate is the mesh of its sweep now.
        void MeshForStop() => Edit("outputs/gate.json", t => t.Replace("\"box\": [0.2, 0.2, 0.2]", "\"mesh\": { \"node\": \"gate/sweep\", \"materials\": [] }"));

        void NoColliderOnTheVariant() => OnVariant("gate", v => Object.DestroyImmediate(v.transform.Find("stop").GetComponent<BoxCollider>()));

        [Test]
        public void a_collider_taken_away_does_not_come_back_with_another_shape()
        {
            Export.Run(folders);
            NoColliderOnTheVariant();
            MeshForStop();
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(Said(Variant("gate"), "taken away there", "BoxCollider", "stop").IsMatch(e.Message), e.Message);
            NothingWritten(files);
        }

        [Test]
        public void a_collider_taken_away_does_not_come_back_with_a_lost_base()
        {
            Export.Run(folders);
            NoColliderOnTheVariant();
            LogAssert.ignoreFailingMessages = true;
            Assert.That(AssetDatabase.DeleteAsset(Base("gate")), "the base is taken away");
            LogAssert.ignoreFailingMessages = false;
            MeshForStop();
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Variant("gate")).And.Contain(Ids.FileId("base\ngate", "stop", typeof(BoxCollider).FullName).ToString()));
            NothingWritten(files);
        }

        [Test]
        public void a_size_that_hides_the_one_of_the_script_is_said()
        {
            Export.Run(folders);
            OnVariant("gate", v => v.transform.Find("stop").GetComponent<BoxCollider>().size = new Vector3(1, 0.2f, 0.2f));
            Assert.That(Export.Check(folders).Said, Is.Empty, "the script changed nothing");
            Edit("outputs/gate.json", t => t.Replace("\"box\": [0.2, 0.2, 0.2]", "\"box\": [0.4, 0.2, 0.3]"));

            var found = Export.Check(folders);

            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Said.Count(s => Said(Variant("gate"), "BoxCollider", "stop", "m_Size.x").IsMatch(s)), Is.EqualTo(1), string.Join("\n", found.Said));
        }

        [Test]
        public void a_material_put_on_a_variant_whose_list_changes_is_said()
        {
            Export.Run(folders);
            var mine = new Material(AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/steel.mat"));
            AssetDatabase.CreateAsset(mine, Root + "/mine.mat");
            OnVariant("lamp", v =>
            {
                v.transform.Find("post").GetComponent<MeshRenderer>().sharedMaterial = mine;
                var head = v.transform.Find("head").GetComponent<MeshRenderer>();
                head.sharedMaterials = new[] { head.sharedMaterial, mine };
            });
            Assert.That(Export.Check(folders).Said, Is.Empty, "the script changed nothing");

            // One more at the end: the one of the post stays where it is, that of the head was at that rank.
            Edit("outputs/lamp.json", t => t.Replace("\"materials\": [\"steel\"]", "\"materials\": [\"steel\", \"stone\"]").Replace("\"materials\": [\"glass\"]", "\"materials\": [\"glass\", \"stone\"]"));
            var found = Export.Check(folders);

            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Said.Count, Is.EqualTo(1), string.Join("\n", found.Said));
            Assert.That(found.Said[0], Does.Contain(Variant("lamp")).And.Contain("the MeshRenderer of head").And.Contain("m_Materials.Array.size").And.Contain("m_Materials.Array.data[1]").And.Not.Contain("data[0]"));

            // The two of the post in the other order.
            Edit("outputs/lamp.json", t => t.Replace("[\"steel\", \"stone\"]", "[\"stone\", \"steel\"]"));
            found = Export.Check(folders);

            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Said.Count(s => Said(Variant("lamp"), "the MeshRenderer of post", "m_Materials.Array.data[0]", Base("lamp")).IsMatch(s)), Is.EqualTo(1), string.Join("\n", found.Said));
        }

        [Test]
        public void a_volume_that_gets_a_second_collider_is_said()
        {
            Edit("outputs/gate.json", t => t.Replace("\"kind\": \"volume\", \"role\": \"collision\"", "\"kind\": \"volume\", \"role\": null"));
            Export.Run(folders);
            OnVariant("gate", v => v.transform.Find("stop").gameObject.AddComponent<SphereCollider>());
            Edit("outputs/gate.json", t => t.Replace("\"kind\": \"volume\", \"role\": null", "\"kind\": \"volume\", \"role\": \"collision\""));

            var found = Export.Check(folders);

            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Said.Count(s => Said(Variant("gate"), "stop", "SphereCollider", "BoxCollider").IsMatch(s)), Is.EqualTo(1), string.Join("\n", found.Said));
        }

        [Test]
        public void a_point_for_collisions_is_said()
        {
            Edit("outputs/gate.json", t => t.Replace("\"role\": \"sound\"", "\"role\": \"collision\""));
            LogAssert.Expect(LogType.Warning, Said("not for a point", "\"collision\"", "1 point or volume"));

            Export.Run(folders);

            Assert.That(Load(Base("gate")).transform.Find("bell").GetComponents<Component>().Length, Is.EqualTo(1), "an empty object");
        }

        [Test]
        public void a_clip_that_goes_stops_what_refers_to_it()
        {
            Export.Run(folders);
            Hold(Clip("open"));
            // A model without the clip, and a build without the movement.
            Edit("outputs/gate.json", t => t.Replace("models/gate.fbx", "models/lamp.fbx").Substring(0, t.IndexOf("\"movements\"")) + "\"movements\": []\n}\n");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(Said(Root + "/holder.asset", "the clip open", Root + "/Kassets/Models/gate.fbx").IsMatch(e.Message), e.Message);
            NothingWritten(files);
        }

        // A player of a scene that holds the variants: no assembly, script, component nor word of the package.
        [Test, Timeout(1200000)]
        public void a_player_holds_nothing_of_kassets()
        {
            var target = EditorUserBuildSettings.activeBuildTarget;
            Assume.That(target == BuildTarget.StandaloneLinux64 || target == BuildTarget.StandaloneWindows64 || target == BuildTarget.StandaloneOSX, "a player of the editor's own system");
            Assume.That(BuildPipeline.IsBuildTargetSupported(BuildTargetGroup.Standalone, target), "its build support is installed");
            Assume.That(!HoldsPieces, "a project without the package that holds the pieces, which is for a player");
            Export.Run(folders);
            // Its path is in the player: it is not the word that is looked for.
            var scene = "Assets/PlayerOfTheTests.unity";
            var player = Path.Combine(Path.GetTempPath(), "player-of-the-tests-" + System.Guid.NewGuid().ToString("N"));
            var placed = new[] { "place", "gate" }.Select(n => (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant(n)))).ToList();
            try
            {
                Assert.That(EditorSceneManager.SaveScene(placed[0].scene, scene, true), "the scene");
                placed.ForEach(Object.DestroyImmediate);
                placed.Clear();

                var report = BuildPipeline.BuildPlayer(new BuildPlayerOptions
                {
                    scenes = new[] { scene },
                    locationPathName = Path.Combine(player, target == BuildTarget.StandaloneWindows64 ? "game.exe" : target == BuildTarget.StandaloneOSX ? "game.app" : "game.x86_64"),
                    target = target,
                    options = BuildOptions.None,
                });

                Assert.That(report.summary.result, Is.EqualTo(UnityEditor.Build.Reporting.BuildResult.Succeeded), "the player is built");
                var packed = report.packedAssets.SelectMany(p => p.contents).ToList();
                Assert.That(packed.Select(c => c.sourceAssetPath), Has.Some.EqualTo(Root + "/Kassets/Models/gate.fbx"), "what the scene holds is in it");
                // URP brings scripts of its own: those of the package are in its folder.
                Assert.That(packed.Where(c => c.sourceAssetPath.StartsWith("Packages/com.kassets.unity")).Select(c => c.sourceAssetPath), Is.Empty, "nothing of the package, no script");
                // What Unity keeps beside the player, and says not to ship, is passed over.
                foreach (var file in Directory.GetFiles(player, "*", SearchOption.AllDirectories).Where(f => !f.Contains("_ButDontShipItWithYourGame")))
                {
                    Assert.That(Path.GetFileName(file), Does.Not.Contain("Kassets").IgnoreCase, "an assembly or a file of the package");
                    var bytes = File.ReadAllBytes(file);
                    Assert.That(Holds(bytes, "kassets"), Is.False, "the word, in " + file);
                }
            }
            finally
            {
                placed.ForEach(Object.DestroyImmediate);
                AssetDatabase.DeleteAsset(scene);
                if (Directory.Exists(player)) Directory.Delete(player, true);
            }
        }

        // The word in a file, whatever its case, in ASCII.
        static bool Holds(byte[] bytes, string word)
        {
            for (var i = 0; i + word.Length <= bytes.Length; i++)
            {
                var j = 0;
                while (j < word.Length && char.ToLowerInvariant((char)bytes[i + j]) == word[j]) j++;
                if (j == word.Length) return true;
            }
            return false;
        }

        [Test]
        public void two_new_outputs_of_one_name_have_their_own_files()
        {
            var gate = Path.Combine(build, "outputs", "gate.json");
            File.WriteAllText(gate, File.ReadAllText(gate).Replace("\"name\": \"gate\",\n  \"source\"", "\"name\": \"lamp\",\n  \"source\""));

            Export.Run(folders);

            foreach (var (name, id) in new[] { ("lamp", "parts/lamp"), ("lamp 2", "gate") })
            {
                Assert.That(AssetDatabase.AssetPathToGUID(Base(name)), Is.EqualTo(Ids.Guid("base", id)), name);
                Assert.That(AssetDatabase.AssetPathToGUID(Variant(name)), Is.EqualTo(Ids.Guid("variant", id)), name);
            }
        }

        [Test]
        public void a_guid_that_another_file_has_is_refused()
        {
            Export.Run(folders);

            var e = Assert.Throws<Build.Error>(() => new Disk(new Journal(Directory.GetCurrentDirectory())).Meta(Variant("lamp 2"), Ids.Guid("variant", "parts/lamp")));

            Assert.That(e.Message, Does.Contain(Variant("lamp")).And.Contain(Variant("lamp 2")));
            Assert.That(File.Exists(Variant("lamp 2") + ".meta"), Is.False);
        }

        // The numbers of a build are linear. Unity takes those of a colour as sRGB, but for a HDR one in a
        // linear project: measured on what each of the two shaders draws, in both spaces.
        [Test]
        public void a_colour_of_the_build_is_drawn_as_it_is_there()
        {
            Export.Run(folders);
            var materials = AssetDatabase.FindAssets("t:Material", new[] { Root })
                .Select(guid => AssetDatabase.LoadAssetAtPath<Material>(AssetDatabase.GUIDToAssetPath(guid))).ToList();
            var urp = UnityEngine.Rendering.GraphicsSettings.currentRenderPipeline != null;
            var steel = materials.Single(material => material.name == "steel").GetColor(urp ? "_BaseColor" : "_Color");
            Assert.That(steel.r, Is.EqualTo(0.4731f).Within(0.001f));
            Assert.That(steel.b, Is.EqualTo(0.5371f).Within(0.001f));
            var pane = materials.Single(material => material.name == "pane").GetColor(urp ? "_BaseColor" : "_Color");
            Assert.That(pane.a, Is.EqualTo(0.3f).Within(0.001f), "an opacity is no colour");
            var glass = materials.Single(material => material.name == "glass").GetColor("_EmissionColor");
            var asIs = urp && QualitySettings.activeColorSpace == ColorSpace.Linear;
            Assert.That(glass.b, Is.EqualTo(asIs ? 0.6f : 0.7977f).Within(0.001f));
        }

        // Standard takes its metal as sRGB in a linear project, Lit never: measured on what each draws. In a
        // gamma project both take it as it is, and this says nothing of the change.
        [Test]
        public void a_metal_of_the_build_is_drawn_as_it_is_there()
        {
            var index = Path.Combine(build, "index.json");
            File.WriteAllText(index, File.ReadAllText(index).Replace("\"metallic\": 1, \"roughness\": 0.5", "\"metallic\": 0.6, \"roughness\": 0.5"));

            Export.Run(folders);

            var steel = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/steel.mat");
            var urp = UnityEngine.Rendering.GraphicsSettings.currentRenderPipeline != null;
            var asIs = urp || QualitySettings.activeColorSpace != ColorSpace.Linear;
            Assert.That(steel.GetFloat("_Metallic"), Is.EqualTo(asIs ? 0.6f : 0.7977f).Within(0.001f));
            Assume.That(QualitySettings.activeColorSpace, Is.EqualTo(ColorSpace.Linear), "the project of the tests is linear");
            AssetDatabase.SaveAssets();
            Assert.That(Export.Run(folders).Written, Is.Empty, "the same build again");
        }

        // The picture that Standard and Lit read, made from the orm picture of the build: the metal in red,
        // the occlusion in green and the smoothness in alpha, each value of the material in it.
        string Metal(string material) => Root + "/Kassets/Pictures/" + material + " metal.png";

        static Color32[] Pixels(string path)
        {
            var texture = new Texture2D(2, 2);
            try
            {
                Assert.That(ImageConversion.LoadImage(texture, Bytes(path)), path);
                return texture.GetPixels32();
            }
            finally
            {
                Object.DestroyImmediate(texture);
            }
        }

        void HasPixels(string material, float metallic, float roughness)
        {
            var made = Pixels(Metal(material));
            Assert.That(made.Length, Is.EqualTo(64));
            for (var i = 0; i < made.Length; i++)
            {
                // What make.sh draws, whose first row is the top one: Unity has it last.
                int x = i % 8, y = 7 - i / 8;
                Assert.That((float)made[i].r, Is.EqualTo((255 - 30 * x) * metallic).Within(0.51f), material + ", the metal of the pixel " + i);
                Assert.That(made[i].g, Is.EqualTo(160 + 12 * x), material + ", the occlusion of the pixel " + i);
                Assert.That((float)made[i].a, Is.EqualTo(255 - (20 + 30 * y) * roughness).Within(0.51f), material + ", the smoothness of the pixel " + i);
            }
        }

        [Test]
        public void a_material_has_the_metal_and_the_roughness_of_its_picture()
        {
            Export.Run(folders);

            var brass = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/brass.mat");
            var metal = AssetDatabase.LoadAssetAtPath<Texture>(Metal("brass"));
            Assert.That(metal, Is.Not.Null, "the picture made for Unity");
            Assert.That(brass.GetTexture("_MetallicGlossMap"), Is.EqualTo(metal));
            Assert.That(brass.GetTexture("_OcclusionMap"), Is.EqualTo(metal));
            Assert.That(brass.GetFloat("_OcclusionStrength"), Is.EqualTo(1));
            var urp = UnityEngine.Rendering.GraphicsSettings.currentRenderPipeline != null;
            Assert.That(brass.IsKeywordEnabled(urp ? "_METALLICSPECGLOSSMAP" : "_METALLICGLOSSMAP"));
            if (urp) Assert.That(brass.IsKeywordEnabled("_OCCLUSIONMAP"));
            // What multiplies the alpha of the picture: the smoothness is in it.
            Assert.That(brass.GetFloat(urp ? "_Smoothness" : "_GlossMapScale"), Is.EqualTo(1));
            Assert.That(brass.GetFloat("_SmoothnessTextureChannel"), Is.EqualTo(0));
            var importer = (TextureImporter)AssetImporter.GetAtPath(Metal("brass"));
            Assert.That(importer.sRGBTexture, Is.False, "numbers, not a colour");
            HasPixels("brass", 1, 1);
            Assert.That(File.Exists(Root + "/Kassets/Pictures/brass~orm.png"), Is.False, "the orm picture is read by none");
            var steel = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/steel.mat");
            Assert.That(steel.GetTexture("_MetallicGlossMap"), Is.Null, "a material without a picture");
        }

        [Test]
        public void a_value_multiplies_the_picture_of_a_material()
        {
            Export.Run(folders);
            HasPixels("bronze", 0.5f, 0.5f);

            var index = Path.Combine(build, "index.json");
            File.WriteAllText(index, File.ReadAllText(index).Replace("\"metallic\": 0.5, \"roughness\": 0.5", "\"metallic\": 0.25, \"roughness\": 0.75"));
            var written = Export.Run(folders).Written;

            Assert.That(written, Does.Contain(Metal("bronze")));
            Assert.That(written, Does.Not.Contain(Metal("brass")));
            HasPixels("bronze", 0.25f, 0.75f);
        }

        // What a merge leaves when it keeps the picture of one branch and the .meta of the other.
        [Test]
        public void a_made_picture_that_is_another_is_made_again()
        {
            Export.Run(folders);
            File.WriteAllBytes(Metal("brass"), Bytes(Metal("bronze")));
            AssetDatabase.Refresh();
            Assert.Throws<Build.Error>(() => Export.Run(folders), "it is not the one that Kassets wrote");
            Export.Accept(folders);

            var written = Export.Run(folders).Written;

            Assert.That(written, Does.Contain(Metal("brass")), "accepted, it is still not what it is made from");
            HasPixels("brass", 1, 1);
        }

        // The build gives the picture of the user as it is, when one holds the three: of any size, in 16 bits
        // or in grey.
        [Test]
        public void a_made_picture_follows_the_one_of_the_build()
        {
            Export.Run(folders);
            foreach (var (format, colour, expected) in new[]
            {
                (TextureFormat.RGB48, new Color(0.8f, 0.2f, 0.4f), new Color32(102, 204, 0, 204)),
                (TextureFormat.R16, new Color(0.6f, 0, 0), new Color32(153, 153, 0, 102)),
                (TextureFormat.RGBA32, new Color(1, 0, 1, 0), new Color32(255, 255, 0, 255)),
            })
            {
                var picture = new Texture2D(6, 3, format, false, true);
                picture.SetPixels(Enumerable.Repeat(colour, 18).ToArray());
                File.WriteAllBytes(Path.Combine(build, "pictures", "brass.orm.png"), picture.EncodeToPNG());
                Object.DestroyImmediate(picture);

                Export.Run(folders);

                var made = Pixels(Metal("brass"));
                Assert.That(made.Length, Is.EqualTo(18), format.ToString());
                foreach (var pixel in made)
                    Assert.That(Mathf.Max(Mathf.Abs(pixel.r - expected.r), Mathf.Abs(pixel.g - expected.g), Mathf.Abs(pixel.b - expected.b), Mathf.Abs(pixel.a - expected.a)),
                        Is.LessThanOrEqualTo(1), format + ": " + pixel + ", not " + expected);
            }
        }

        [Test]
        public void a_material_that_loses_its_picture_has_its_values_again()
        {
            Export.Run(folders);
            var index = Path.Combine(build, "index.json");
            File.WriteAllText(index, File.ReadAllText(index).Replace("\"orm\": \"brass~orm\"", "\"orm\": null"));

            Export.Run(folders);

            var bronze = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/bronze.mat");
            var urp = UnityEngine.Rendering.GraphicsSettings.currentRenderPipeline != null;
            Assert.That(bronze.GetTexture("_MetallicGlossMap"), Is.Null);
            Assert.That(bronze.GetTexture("_OcclusionMap"), Is.Null);
            Assert.That(bronze.IsKeywordEnabled(urp ? "_METALLICSPECGLOSSMAP" : "_METALLICGLOSSMAP"), Is.False);
            Assert.That(bronze.GetFloat(urp ? "_Smoothness" : "_Glossiness"), Is.EqualTo(0.5f));
        }

        // What a merge leaves in a material, whose .meta is whole.
        [Test]
        public void a_material_that_unity_cannot_read_is_named()
        {
            Export.Run(folders);
            var steel = Root + "/Kassets/Materials/steel.mat";
            LogAssert.ignoreFailingMessages = true;
            File.WriteAllText(steel, "<<<<<<< ours\n" + File.ReadAllText(steel) + ">>>>>>> theirs\n");
            AssetDatabase.Refresh();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(steel + ": it was changed"));
            Export.Accept(folders);
            e = Assert.Throws<Build.Error>(() => Export.Run(folders));
            Assert.That(e.Message, Does.Contain(steel + " cannot be read by Unity"));
        }

        // Made by Unity, decided by what it is made from: the bytes of the picture and the two values.
        [Test]
        public void a_picture_made_for_unity_is_the_same_in_two_clones()
        {
            Export.Run(folders);
            Assert.That(AssetDatabase.AssetPathToGUID(Metal("brass")), Is.EqualTo(Ids.Guid("metal", "brass")));
            var first = new[] { Metal("brass"), Metal("bronze") }.SelectMany(p => new[] { p, p + ".meta" }).ToDictionary(p => p, Bytes);

            AssetDatabase.DeleteAsset(Root);
            Export.Run(folders);

            foreach (var pair in first) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), pair.Key + ", in another clone");
            AssetDatabase.SaveAssets();
            Assert.That(Export.Run(folders).Written, Is.Empty, "the same build again");
            foreach (var pair in first) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), pair.Key + ", once saved");
        }

        [Test]
        public void a_picture_that_cannot_be_read_is_said_with_its_material()
        {
            File.WriteAllText(Path.Combine(build, "pictures", "brass.orm.png"), "no picture");

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain("\"brass~orm\"").And.Contain("the material \"brass\""));
            Assert.That(Files(), Is.Empty, "the export is put back");
        }

        [Test]
        public void the_same_build_writes_nothing()
        {
            Export.Run(folders);
            var files = Directory.GetFiles(Root, "*", SearchOption.AllDirectories).ToDictionary(f => f, f => (Bytes(f), File.GetLastWriteTimeUtc(f)));

            // The yard to the south is turned by 30 degrees: a turn that Unity may round when it is set.
            var written = Export.Run(folders).Written;

            Assert.That(written, Is.Empty);
            Assert.That(Directory.GetFiles(Root, "*", SearchOption.AllDirectories), Is.EquivalentTo(files.Keys));
            foreach (var pair in files)
            {
                Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value.Item1), pair.Key);
                Assert.That(File.GetLastWriteTimeUtc(pair.Key), Is.EqualTo(pair.Value.Item2), pair.Key);
            }
        }

        // URP puts an object of its own in each new material, with an id drawn by lot, and saves it later.
        [Test]
        public void what_unity_saves_after_an_export_is_the_same_in_two_clones()
        {
            System.Collections.Generic.Dictionary<string, byte[]> Files() =>
                Directory.GetFiles(Root, "*", SearchOption.AllDirectories).ToDictionary(f => f, Bytes);
            Export.Run(folders);
            var first = Files();
            AssetDatabase.SaveAssets();
            foreach (var pair in Files()) Assert.That(pair.Value, Is.EqualTo(first[pair.Key]), pair.Key + ", once the project is saved");

            AssetDatabase.DeleteAsset(Root);
            Export.Run(folders);
            foreach (var pair in Files()) Assert.That(pair.Value, Is.EqualTo(first[pair.Key]), pair.Key + ", in another clone");
        }

        [Test]
        public void an_assembly_inside_another_places_its_variant()
        {
            Export.Run(folders);

            var place = Load(Base("place"));
            var yard = Load(Variant("yard"));
            foreach (var name in new[] { "yard_south", "yard_north" })
            {
                var placed = place.transform.Find(name).gameObject;
                Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(placed), Is.EqualTo(yard), name);
                Assert.That(placed.transform.Find("lamp_west"), Is.Not.Null, name + " holds its lamps");
            }
            Assert.That(Quaternion.Angle(place.transform.Find("yard_south").localRotation, Quaternion.Euler(0, -30, 0)), Is.LessThan(0.01f));
            Assert.That(place.transform.Find("yard_north").localPosition, Is.EqualTo(new Vector3(0, 0, 12)));
            Assert.That(Quaternion.Angle(place.transform.Find("yard_north").localRotation, Quaternion.Euler(0, -90, 0)), Is.LessThan(0.01f));
        }

        [Test]
        public void an_object_that_the_record_misses_is_found()
        {
            Export.Run(folders);
            Second();
            Export.Run(folders);
            var head = Local(Load(Base("lamp")).transform.Find("head").gameObject);
            var first = Local(Load(Base("yard")).transform.Find("lamp_first").gameObject);
            Forget(Base("lamp"), "head");
            Forget(Base("yard"), "lamp_first");

            Export.Run(folders);

            var lamp = Load(Base("lamp"));
            Assert.That(lamp.transform.Cast<Transform>().Select(t => t.name), Is.EqualTo(new[] { "pole", "head", "light" }), "no second head");
            Assert.That(Local(lamp.transform.Find("head").gameObject), Is.EqualTo(head));
            var yard = Load(Base("yard"));
            Assert.That(yard.transform.Cast<Transform>().Select(t => t.name), Is.EqualTo(new[] { "lamp_first", "slab", "lamp_west", "lamp_east" }), "no second lamp");
            Assert.That(Local(yard.transform.Find("lamp_first").gameObject), Is.EqualTo(first));
            Assert.That(Record.Read(AssetImporter.GetAtPath(Base("lamp")).userData).Objects["head"], Is.EqualTo(head), "it is in the record again");
            Assert.That(Record.Read(AssetImporter.GetAtPath(Base("yard")).userData).Objects["lamp_first"], Is.EqualTo(first), "it is in the record again");
        }

        [Test]
        public void two_bases_of_one_identity_are_named()
        {
            Export.Run(folders);
            // What a merge of two branches leaves, when each made the base of the lamp under another name.
            var other = Root + "/Kassets/Bases/lamp 2.base.prefab";
            File.Copy(Base("lamp"), other);
            File.WriteAllText(other + ".meta", File.ReadAllText(Base("lamp") + ".meta").Replace(Ids.Guid("base", "parts/lamp"), "0123456789abcdef0123456789abcdef"));
            AssetDatabase.Refresh();
            Second();
            var files = Directory.GetFiles(Root, "*", SearchOption.AllDirectories).ToDictionary(f => f, Bytes);

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Base("lamp")).And.Contain(other).And.Contain("parts/lamp"));
            foreach (var pair in files) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), "nothing is written: " + pair.Key);
        }

        [Test]
        public void a_base_that_unity_gave_another_guid_is_named()
        {
            Export.Run(folders);
            var meta = File.ReadAllText(Base("lamp") + ".meta");
            File.WriteAllText(Base("lamp") + ".meta", meta.Replace(Ids.Guid("base", "parts/lamp"), "0123456789abcdef0123456789abcdef"));
            ExpectMissing(Variant("lamp"), Base("yard"));
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Base("lamp")).And.Contain(".meta").And.Contain("Git"));
        }

        [Test]
        public void two_bases_are_one_again_with_the_meta_files_of_git()
        {
            Export.Run(folders);
            var baseMeta = File.ReadAllText(Base("lamp") + ".meta");
            var variantMeta = File.ReadAllText(Variant("lamp") + ".meta");
            // The other branch had the name taken. The pair that is kept is the one that Unity gave new guids.
            File.Copy(Base("lamp"), Base("lamp 2"));
            File.Copy(Variant("lamp"), Variant("lamp 2"));
            File.WriteAllText(Base("lamp 2") + ".meta", baseMeta.Replace(Ids.Guid("base", "parts/lamp"), "0123456789abcdef0123456789abcdef"));
            File.WriteAllText(Variant("lamp 2") + ".meta", variantMeta.Replace(Ids.Guid("variant", "parts/lamp"), "123456789abcdef0123456789abcdef0"));
            AssetDatabase.Refresh();
            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));
            Assert.That(e.Message, Does.Contain(".meta").And.Contain("Git"));

            // What the document says to do.
            // Unity says of each prefab in turn, some of them twice, that its base is not there.
            LogAssert.ignoreFailingMessages = true;
            Assert.That(AssetDatabase.DeleteAsset(Base("lamp")) && AssetDatabase.DeleteAsset(Variant("lamp")), "the other pair is taken away");
            LogAssert.ignoreFailingMessages = false;
            File.WriteAllText(Base("lamp 2") + ".meta", baseMeta);
            File.WriteAllText(Variant("lamp 2") + ".meta", variantMeta);
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            var written = Export.Run(folders).Written;

            Assert.That(written.Where(p => p.StartsWith(Root + "/Prefabs")), Is.Empty);
            Assert.That(File.Exists(Variant("lamp")), Is.False, "no second variant");
            Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(Load(Variant("lamp 2"))), Is.EqualTo(Load(Base("lamp 2"))));
            Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(Load(Base("yard")).transform.Find("lamp_west").gameObject), Is.EqualTo(Load(Variant("lamp 2"))));
        }

        [Test]
        public void what_the_editor_holds_in_memory_is_read_again()
        {
            Export.Run(folders);
            var steel = Root + "/Kassets/Materials/steel.mat";
            var color = AssetDatabase.LoadAssetAtPath<Material>(steel).color;
            var files = Files();
            Second();
            var index = Path.Combine(build, "index.json");
            File.WriteAllText(index, File.ReadAllText(index).Replace("[0.19, 0.22, 0.25, 1]", "[1, 0, 0, 1]"));

            // Stopped when the material is changed in memory only, when it is written, when the base is.
            foreach (var written in new[] { null, steel, Base("lamp") })
            {
                Journal.Hook = what =>
                {
                    if (what == "line" && (written == null || !Bytes(written).SequenceEqual(files[written]))) throw new IOException("the disk is full");
                };
                Assert.That(Assert.Throws<IOException>(() => Export.Run(folders)).Message, Is.EqualTo("the disk is full"));
                Journal.Hook = null;

                Assert.That(AssetDatabase.LoadAssetAtPath<Material>(steel).color, Is.EqualTo(color), "the material, stopped at " + written);
                var lamp = Load(Base("lamp"));
                Assert.That(lamp.transform.Cast<Transform>().Select(t => t.name), Is.EqualTo(new[] { "post", "head", "light" }), "the base, stopped at " + written);
                Assert.That(lamp.transform.Find("post").GetComponent<MeshFilter>().sharedMesh.name, Is.EqualTo("post"), "the mesh, stopped at " + written);
                // What was in memory only would be written now.
                AssetDatabase.SaveAssets();
                foreach (var pair in files) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), pair.Key + ", stopped at " + written);
            }

            Export.Run(folders);
            Assert.That(AssetDatabase.LoadAssetAtPath<Material>(steel).color, Is.EqualTo(Color.red));
            Assert.That(Load(Base("lamp")).transform.Find("pole"), Is.Not.Null);
        }

        // The same as without Unity (Tests~), with what Unity writes: a first export, then a second one,
        // stopped at some of their writes. All of them would take too long.
        [Test]
        public void an_export_of_the_editor_that_fails_is_put_back()
        {
            foreach (var second in new[] { false, true })
            {
                if (second) Second();
                var files = Files();
                var stops = 0;
                // The second one writes less.
                for (var at = 1; ; at += second ? 7 : 25)
                {
                    var lines = 0;
                    Journal.Hook = what =>
                    {
                        if (what == "line" && ++lines == at) throw new IOException("the disk is full");
                    };
                    try
                    {
                        Export.Run(folders);
                        break;
                    }
                    catch (IOException)
                    {
                        stops++;
                    }
                    Assert.That(Files().Keys, Is.EquivalentTo(files.Keys), "stopped at the line " + at);
                    foreach (var pair in files) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), pair.Key + ", stopped at the line " + at);
                    Assert.That(Directory.Exists(Root), Is.EqualTo(second), "the folders");
                    Assert.That(Directory.Exists(Journal.Folder), Is.False, "the journal");
                }
                Journal.Hook = null;
                Assert.That(stops, Is.GreaterThan(1));
            }
            Assert.That(Load(Base("lamp")).transform.Find("pole"), Is.Not.Null);
        }

        [Test]
        public void no_export_starts_until_the_last_one_is_put_back()
        {
            Export.Run(folders);
            Second();
            var lamp = Bytes(Base("lamp"));
            using (var journal = new Journal(Directory.GetCurrentDirectory()))
            {
                journal.Before(Base("lamp"));
                File.WriteAllText(Base("lamp"), "what the export left");
                journal.After();
            }
            File.WriteAllText(Base("lamp"), "somebody's");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Base("lamp")).And.Contain("Git").And.Contain(Journal.Folder));
            foreach (var pair in files) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), "nothing is written: " + pair.Key);

            File.WriteAllBytes(Base("lamp"), lamp);
            Assert.That(Export.Run(folders).Written, Does.Contain(Base("lamp")));
            Assert.That(Directory.Exists(Journal.Folder), Is.False);
        }

        // A file of the build, changed as the next build of Kassets would write it.
        void Edit(string file, System.Func<string, string> change)
        {
            var path = Path.Combine(build, file);
            var text = File.ReadAllText(path);
            var changed = change(text);
            Assert.That(changed, Is.Not.EqualTo(text), "the build is changed: " + file);
            File.WriteAllText(path, changed);
        }

        static string Node(string id, string parent, string name, string kind = "point") =>
            ",\n    { \"id\": \"" + id + "\", \"parent\": \"" + parent + "\", \"name\": \"" + name + "\", \"label\": null, \"kind\": \"" + kind + "\","
            + " \"position\": [0, 1, 0], \"rotation\": [0, 0, 0, 1], \"scale\": [1, 1, 1] }";

        void AddNodes(string nodes) => Edit("outputs/lamp.json", t => t.Replace("\n  ],\n  \"movements\"", nodes + "\n  ],\n  \"movements\""));

        // A node without a mesh, which the build no longer has.
        void RemoveNode(string id) => Edit("outputs/lamp.json", t => Regex.Replace(t, ",\\s*\\{ \"id\": \"" + Regex.Escape(id) + "\",[^{}]*\\}", ""));

        // A tall lamp, another output of the same script, before the yard.
        void Tall()
        {
            File.WriteAllText(Path.Combine(build, "outputs", "tall.json"), File.ReadAllText(Path.Combine(build, "outputs", "lamp.json"))
                .Replace("\"id\": \"parts/lamp\"", "\"id\": \"parts/lamp~tall\"").Replace("\"name\": \"lamp\"", "\"name\": \"lamp tall\""));
            Edit("index.json", t => t.Replace("    { \"id\": \"yard\"", "    { \"id\": \"parts/lamp~tall\", \"file\": \"outputs/tall.json\", \"content\": \"c5\", \"asked\": \"needed\", \"needed_by\": [\"yard\"] },\n    { \"id\": \"yard\""));
        }

        // What the project puts on a variant.
        void OnVariant(string name, System.Action<GameObject> change)
        {
            var contents = PrefabUtility.LoadPrefabContents(Variant(name));
            change(contents);
            PrefabUtility.SaveAsPrefabAsset(contents, Variant(name));
            PrefabUtility.UnloadPrefabContents(contents);
        }

        static void NothingWritten(Dictionary<string, byte[]> files)
        {
            Assert.That(Files().Keys, Is.EquivalentTo(files.Keys), "no file is made nor taken away");
            foreach (var pair in files) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), "nothing is written: " + pair.Key);
        }

        static Regex Said(params string[] parts) => new Regex(string.Join("[\\s\\S]*", parts.Select(Regex.Escape)));

        [Test]
        public void a_variant_that_is_not_there_stops_everything()
        {
            Export.Run(folders);
            // The record of the gate names the variant of the yard, whose base is another.
            var importer = AssetImporter.GetAtPath(Base("gate"));
            var record = Record.Read(importer.userData);
            record.Variant = AssetDatabase.AssetPathToGUID(Variant("yard"));
            importer.userData = Fingerprint.Keep(importer.userData, record.Write());
            importer.SaveAndReimport();
            // Unity says of each prefab that holds the lamp that it is not there.
            LogAssert.ignoreFailingMessages = true;
            File.Delete(Variant("lamp"));
            File.Delete(Variant("lamp") + ".meta");
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            LogAssert.ignoreFailingMessages = false;
            Second();
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Base("lamp")).And.Contain("not there"), "the variant that is not there");
            Assert.That(e.Message, Does.Contain(Base("gate")).And.Contain("another"), "the variant whose base is another, in the same go");
            NothingWritten(files);
        }

        [Test]
        public void a_piece_that_carries_something_is_not_taken_away()
        {
            Export.Run(folders);
            OnVariant("lamp", v => v.transform.Find("light").gameObject.AddComponent<Light>());
            RemoveNode("light");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Variant("lamp")).And.Contain("light"));
            NothingWritten(files);
            // Taken away there first, it goes.
            OnVariant("lamp", v => Object.DestroyImmediate(v.transform.Find("light").GetComponent<Light>()));
            Export.Run(folders);
            Assert.That(Load(Base("lamp")).transform.Find("light"), Is.Null);
        }

        [Test]
        public void a_reference_from_a_scriptable_object_is_found()
        {
            Export.Run(folders);
            var holder = ScriptableObject.CreateInstance<Holder>();
            holder.target = Load(Variant("lamp")).transform.Find("light");
            AssetDatabase.CreateAsset(holder, Root + "/holder.asset");
            RemoveNode("light");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Root + "/holder.asset").And.Contain("light"));
            NothingWritten(files);
        }

        [Test]
        public void a_reference_from_a_list_is_found()
        {
            Export.Run(folders);
            var holder = ScriptableObject.CreateInstance<Holder>();
            holder.others = new Object[] { Load(Variant("lamp")).transform.Find("light") };
            AssetDatabase.CreateAsset(holder, Root + "/holder.asset");
            RemoveNode("light");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Root + "/holder.asset").And.Contain("light"));
            NothingWritten(files);
        }

        // Unity cuts a long reference so, in a project that does not keep them whole.
        static void Cut(string path)
        {
            var text = File.ReadAllText(path);
            var cut = text.Replace(", guid: ", ",\n        guid: ").Replace(", type: ", ",\n        type: ");
            Assert.That(cut, Is.Not.EqualTo(text), path + " refers to something");
            File.WriteAllText(path, cut);
            AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
        }

        [Test]
        public void a_reference_that_is_cut_over_lines_is_found()
        {
            Export.Run(folders);
            var holder = ScriptableObject.CreateInstance<Holder>();
            holder.target = Load(Variant("lamp")).transform.Find("light");
            AssetDatabase.CreateAsset(holder, Root + "/holder.asset");
            Cut(Root + "/holder.asset");
            OnVariant("lamp", v => v.transform.Find("head").localPosition = new Vector3(0, 4, 0));
            Cut(Variant("lamp"));
            var kept = File.ReadAllText(Path.Combine(build, "outputs/lamp.json"));
            RemoveNode("light");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Root + "/holder.asset").And.Contain("light"));
            NothingWritten(files);
            // A place that is changed there too.
            File.WriteAllText(Path.Combine(build, "outputs/lamp.json"), kept);
            Edit("outputs/lamp.json", t => t.Replace("\"position\": [0, 3.1, 0]", "\"position\": [0, 3.3, 0]"));
            LogAssert.Expect(LogType.Warning, Said(Variant("lamp"), "head"));
            Export.Run(folders);
        }

        [Test]
        public void a_piece_that_the_project_took_away_too_goes()
        {
            Export.Run(folders);
            OnVariant("lamp", v => Object.DestroyImmediate(v.transform.Find("light").gameObject));
            Assert.That(File.ReadAllText(Variant("lamp")), Does.Match(@"m_RemovedGameObjects:\s+- \{fileID"), "it is taken away there");
            RemoveNode("light");

            Export.Run(folders);

            Assert.That(Load(Base("lamp")).transform.Find("light"), Is.Null);
        }

        [Test]
        public void two_pieces_of_one_name_are_told_apart()
        {
            AddNodes(Node("left", "", "left", "part") + Node("left/peg", "left", "peg") + Node("right", "", "right", "part") + Node("right/peg", "right", "peg"));
            Export.Run(folders);
            OnVariant("lamp", v =>
            {
                v.transform.Find("left/peg").gameObject.AddComponent<Light>();
                v.transform.Find("right/peg").gameObject.AddComponent<Light>();
            });
            RemoveNode("right/peg");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain("right/peg").And.Not.Contain("left/peg"));
            NothingWritten(files);
        }

        [Test]
        public void a_generated_file_that_was_changed_stops_everything()
        {
            Export.Run(folders);
            var steel = Root + "/Kassets/Materials/steel.mat";
            // What Git gives on another system is the same file.
            foreach (var path in new[] { steel, Base("gate") + ".meta" }) File.WriteAllText(path, File.ReadAllText(path).Replace("\n", "\r\n"));
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            Assert.That(Export.Run(folders).Written, Is.Empty, "the ends of the lines of another system");
            File.WriteAllText(steel, Regex.Replace(File.ReadAllText(steel), "_Metallic: [0-9.]+", "_Metallic: 0.25"));
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            Second();
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(steel).And.Contain("Git"));
            NothingWritten(files);
        }

        [Test]
        public void a_meta_that_was_changed_stops_everything()
        {
            Export.Run(folders);
            var model = Root + "/Kassets/Models/lamp.fbx";
            File.WriteAllText(model + ".meta", Regex.Replace(File.ReadAllText(model + ".meta"), "globalScale: [0-9.]+", "globalScale: 2"));
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            Second();
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(model + ".meta").And.Contain("Git"));
            NothingWritten(files);
            // As after an update of Unity that wrote it again: it is accepted, once.
            Assert.That(Export.Accept(folders), Is.EqualTo(new[] { model + ".meta" }));
            Assert.That(Export.Run(folders).Written, Does.Contain(Base("lamp")));
        }

        [Test]
        public void a_place_that_hides_the_one_of_the_script_is_said()
        {
            Export.Run(folders);
            OnVariant("lamp", v => v.transform.Find("head").localPosition = new Vector3(0, 4, 0));
            Edit("outputs/lamp.json", t => t.Replace("\"position\": [0, 3.1, 0]", "\"position\": [0, 3.3, 0]"));
            LogAssert.Expect(LogType.Warning, Said(Variant("lamp"), "head"));

            var written = Export.Run(folders).Written;

            Assert.That(written, Does.Contain(Base("lamp")), "it does not stop");
            Assert.That(Load(Base("lamp")).transform.Find("head").localPosition.y, Is.EqualTo(3.3f).Within(1e-5f));
            Assert.That(Load(Variant("lamp")).transform.Find("head").localPosition.y, Is.EqualTo(4), "the place of the variant");
        }

        [Test]
        public void a_place_changed_on_another_axis_hides_nothing()
        {
            Export.Run(folders);
            // Unity keeps the height alone: the script moves the head aside, and it is seen there.
            OnVariant("lamp", v => v.transform.Find("head").localPosition = new Vector3(0, 4, 0));
            Edit("outputs/lamp.json", t => t.Replace("\"position\": [0, 3.1, 0]", "\"position\": [0.5, 3.1, 0]"));

            Assert.That(Export.Check(folders).Said, Is.Empty);

            Export.Run(folders);
            Assert.That(Load(Variant("lamp")).transform.Find("head").localPosition, Is.EqualTo(new Vector3(-0.5f, 4, 0)));
        }

        [Test]
        public void a_collider_of_a_shape_that_stays_is_not_said()
        {
            Made();
            Export.Run(folders);
            OnVariant("lamp", v => { v.transform.Find("post").gameObject.AddComponent<BoxCollider>(); v.transform.Find("head").gameObject.AddComponent<BoxCollider>(); });
            // Another model, where the shape of the post alone is elsewhere.
            File.Copy(Path.Combine(build, "models/yard.fbx"), Path.Combine(build, "models/parts.lamp.fbx"), true);
            Edit("outputs/parts.lamp.json", t => Regex.Replace(t, "(\"node\":\"lamp/post\".*\"bounds\":\\[)[^,]+,", "$1-0.5,"));

            var said = Export.Check(folders).Said;

            Assert.That(said.Count(s => s.Contains("BoxCollider")), Is.EqualTo(1), string.Join("\n", said));
            Assert.That(said, Has.Some.Contain("post has a BoxCollider"));
        }

        [Test]
        public void what_is_added_under_a_shape_that_moves_is_said()
        {
            Made();
            Export.Run(folders);
            void Add(GameObject v, string under, string name) => new GameObject(name).transform.SetParent(v.transform.Find(under), false);
            OnVariant("lamp", v => { Add(v, "post", "Grip"); Add(v, "head", "Glow"); });
            OnVariant("yard", v => Add(v, "lamp_west/post", "Sign"));
            Assert.That(Export.Check(folders).Said, Is.Empty, "the script changed nothing");
            // The shape of the post goes elsewhere in its part, whose place stays. The head and its place move together.
            Edit("outputs/parts.lamp.json", t => Regex.Replace(t, "(\"node\":\"lamp/post\".*\"bounds\":\\[)[^,]+,", "$1-0.5,").Replace("[0.3,3.1,0]", "[0.3,3.4,0]"));

            var found = Export.Check(folders);

            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Said.Count, Is.EqualTo(2), string.Join("\n", found.Said));
            Assert.That(found.Said, Has.Some.Match("^" + Regex.Escape(Variant("lamp")) + ": Grip was added by hand under post,.*" + Regex.Escape(Base("lamp"))));
            Assert.That(found.Said, Has.Some.Match("^" + Regex.Escape(Variant("yard")) + ": Sign was added by hand under post,"));
        }

        [Test]
        public void a_piece_whose_output_changed_says_what_does_not_follow()
        {
            Export.Run(folders);
            OnVariant("lamp", v => v.AddComponent<Light>());
            Tall();
            Edit("outputs/yard.json", t => t.Replace("\"name\": \"lamp_east\", \"label\": null, \"kind\": \"occurrence\",\n      \"output\": \"parts/lamp\"",
                "\"name\": \"lamp_east\", \"label\": null, \"kind\": \"occurrence\",\n      \"output\": \"parts/lamp~tall\""));
            var files = Files();
            string asked = null;

            Assert.Throws<Build.Error>(() => Export.Run(folders, question => { asked = question; return false; }));

            Assert.That(asked, Does.Contain(Base("yard")).And.Contain("lamp_east").And.Contain(Variant("lamp")).And.Contain("lamp tall").And.Contain("Light"));
            NothingWritten(files);
            Export.Run(folders, question => true);
            var east = Load(Base("yard")).transform.Find("lamp_east").gameObject;
            Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(east), Is.EqualTo(Load(Variant("lamp tall"))));
            Export.Run(folders, question => throw new AssertionException("asked once only: " + question));
        }

        [Test]
        public void the_variant_of_before_stays()
        {
            Export.Run(folders);
            var variant = Bytes(Variant("lamp"));
            var meta = Bytes(Variant("lamp") + ".meta");
            // The two configurations became one: the yard places the tall lamp only, and nobody asks for the lamp.
            Tall();
            Edit("index.json", t => Regex.Replace(t, "    \\{ \"id\": \"parts/lamp\",[^\n]*\n", ""));
            Edit("outputs/yard.json", t => t.Replace("\"output\": \"parts/lamp\"", "\"output\": \"parts/lamp~tall\""));
            LogAssert.Expect(LogType.Warning, Said(Base("lamp"), "is not in this build"));

            Export.Run(folders, question => true);

            Assert.That(Bytes(Variant("lamp")), Is.EqualTo(variant), "the variant of before");
            Assert.That(Bytes(Variant("lamp") + ".meta"), Is.EqualTo(meta));
            Assert.That(File.Exists(Base("lamp")), "its base");
            Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(Load(Base("yard")).transform.Find("lamp_west").gameObject), Is.EqualTo(Load(Variant("lamp tall"))));
        }

        [Test]
        public void a_piece_under_another_holder_is_one_that_goes_and_one_that_comes()
        {
            AddNodes(Node("left", "", "left", "part") + Node("right", "", "right", "part") + Node("left/peg", "left", "peg"));
            Export.Run(folders);
            var peg = Local(Load(Base("lamp")).transform.Find("left/peg").gameObject);
            OnVariant("lamp", v => v.transform.Find("left/peg").gameObject.AddComponent<Light>());
            Edit("outputs/lamp.json", t => t.Replace("\"id\": \"left/peg\", \"parent\": \"left\"", "\"id\": \"right/peg\", \"parent\": \"right\""));
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Variant("lamp")).And.Contain("left/peg"));
            NothingWritten(files);
            OnVariant("lamp", v => Object.DestroyImmediate(v.transform.Find("left/peg").GetComponent<Light>()));
            Export.Run(folders);
            var lamp = Load(Base("lamp"));
            Assert.That(lamp.transform.Find("left/peg"), Is.Null, "the one that goes");
            Assert.That(Local(lamp.transform.Find("right/peg").gameObject), Is.Not.EqualTo(peg).And.EqualTo(Ids.FileId("base\nparts/lamp", "right/peg", typeof(GameObject).FullName)), "the one that comes");
        }

        [Test]
        public void the_editor_writes_nothing_in_the_generated_folder()
        {
            var generated = Settings.instance.generated;
            Settings.instance.generated = Root + "/Kassets";
            try
            {
                Export.Run(folders);
                var steel = Root + "/Kassets/Materials/steel.mat";
                var files = Files();

                Assert.That(AssetDatabase.IsOpenForEdit(steel), Is.False, "closed to the editor");
                var material = AssetDatabase.LoadAssetAtPath<Material>(steel);
                material.color = Color.red;
                EditorUtility.SetDirty(material);
                AssetDatabase.SaveAssets();
                Resources.UnloadAsset(material);
                Assert.That(AssetDatabase.MoveAsset(Base("lamp"), Root + "/Kassets/a.prefab"), Is.Not.Empty, "a move");
                Assert.That(AssetDatabase.DeleteAsset(steel), Is.False, "a deletion");
                NothingWritten(files);

                // A scene that holds a variant is saved.
                var lamp = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("lamp")));
                Assert.That(EditorSceneManager.SaveScene(lamp.scene, Root + "/scene.unity", true), "the scene");
                Object.DestroyImmediate(lamp);
                Assert.That(File.ReadAllText(Root + "/scene.unity"), Does.Contain(AssetDatabase.AssetPathToGUID(Variant("lamp"))));

                // The export itself writes there.
                Second();
                Assert.That(Export.Run(folders).Written, Does.Contain(Base("lamp")));
            }
            finally
            {
                Settings.instance.generated = generated;
            }
        }

        [Test]
        public void the_check_alone_writes_nothing()
        {
            Assert.That(Export.Check(folders).Code, Is.EqualTo(0), "a first export loses nothing");
            Assert.That(Directory.Exists(Root), Is.False, "nothing is made");
            Export.Run(folders);
            Assert.That(Export.Check(folders).Code, Is.EqualTo(0), "nothing to say");
            Edit("index.json", t => Regex.Replace(t, ",\n    \\{ \"id\": \"gate\",[^\n]*", ""));
            var files = Files();

            var said = Export.Check(folders);

            Assert.That(said.Code, Is.EqualTo(3), "something is said");
            Assert.That(said.Said, Has.Some.Contain(Base("gate")));
            NothingWritten(files);
            LogAssert.ignoreFailingMessages = true;
            File.Delete(Variant("lamp"));
            File.Delete(Variant("lamp") + ".meta");
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            LogAssert.ignoreFailingMessages = false;
            files = Files();
            var stopped = Export.Check(folders);
            Assert.That(stopped.Code, Is.EqualTo(1), "stopped");
            Assert.That(stopped.Stops, Has.Some.Contain(Base("lamp")));
            NothingWritten(files);
        }

        [Test]
        public void a_first_check_says_what_it_would_make()
        {
            var found = Export.Check(folders);

            Assert.That(found.Code, Is.EqualTo(0), "nothing stops it");
            Assert.That(found.First, Is.EqualTo("a first export makes 4 outputs, each a base and its variant, with 7 materials and 2 pictures"));
            Export.Run(folders);
            Assert.That(Export.Check(folders).First, Is.Null, "not a first any more");
        }

        [Test]
        public void a_picture_that_left_says_what_refers_to_it()
        {
            Export.Run(folders);
            var stone = Root + "/Kassets/Pictures/stone.png";
            Hold(AssetDatabase.LoadAssetAtPath<Texture>(stone));
            Edit("index.json", t => t.Replace("\"color\": \"stone\"", "\"color\": \"slate\"").Replace("\"id\": \"stone\", \"file\"", "\"id\": \"slate\", \"file\""));

            var found = Export.Check(folders);

            Assert.That(found.Said.Count, Is.EqualTo(1), string.Join("\n", found.Said));
            Assert.That(found.Said[0], Does.StartWith(stone + ": it is not in this build, and stays: " + Root + "/holder.asset refers to it.").And.Not.Contain("stone.mat"));
            AssetDatabase.DeleteAsset(Root + "/holder.asset");
            found = Export.Check(folders);
            Assert.That(found.Said, Is.EqualTo(new[] { stone + ": it is not in this build, and nothing refers to it. Take it away by hand, with its .meta" }));
        }

        [Test]
        public void an_object_of_a_scene_that_refers_to_a_piece_is_named()
        {
            Export.Run(folders);
            var path = Root + "/scene.unity";
            var lamp = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("lamp")));
            try
            {
                lamp.name = "Lamp by the door";
                lamp.transform.Find("light").gameObject.AddComponent<Light>();
                Assert.That(EditorSceneManager.SaveScene(lamp.scene, path, true), "the scene");
            }
            finally
            {
                Object.DestroyImmediate(lamp);
            }
            RemoveNode("light");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(path + ", in the object Lamp by the door: something is added there on light, which the build takes away from " + Base("lamp")));
            NothingWritten(files);
        }

        [Test]
        public void what_refers_to_a_piece_of_another_object_of_the_scene_is_named()
        {
            Export.Run(folders);
            var path = Root + "/scene.unity";
            var lamp = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("lamp")));
            var moth = new GameObject("Moth");
            try
            {
                lamp.name = "Lamp by the door";
                moth.AddComponent<UnityEngine.Animations.PositionConstraint>()
                    .AddSource(new UnityEngine.Animations.ConstraintSource { sourceTransform = lamp.transform.Find("light"), weight = 1 });
                Assert.That(EditorSceneManager.SaveScene(lamp.scene, path, true), "the scene");
            }
            finally
            {
                Object.DestroyImmediate(lamp);
                Object.DestroyImmediate(moth);
            }
            RemoveNode("light");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(path + ", in the object Moth: it refers to light, which the build takes away from " + Base("lamp")));
            NothingWritten(files);
        }

        [Test]
        public void a_material_that_leaves_the_build_is_said()
        {
            Export.Run(folders);
            Assert.That(Export.Check(folders).Said, Is.Empty, "all is in the build");
            // Both have another identity now, as when their script names them again without an id.
            Edit("index.json", t => t.Replace("\"id\": \"pane\", \"name\": \"pane\"", "\"id\": \"pane_dark\", \"name\": \"pane_dark\"")
                .Replace("\"color\": \"stone\"", "\"color\": \"slate\"").Replace("\"id\": \"stone\", \"file\"", "\"id\": \"slate\", \"file\""));
            var left = new[] { Root + "/Kassets/Materials/pane.mat", Root + "/Kassets/Pictures/stone.png" };
            var before = left.ToDictionary(p => p, Bytes);

            var found = Export.Check(folders);

            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Said.Count, Is.EqualTo(2), string.Join("\n", found.Said));
            foreach (var path in left)
                Assert.That(found.Said, Has.Some.Contain(path + ": it is not in this build"));
            Export.Run(folders);
            Assert.That(File.Exists(Root + "/Kassets/Materials/pane_dark.mat"), "the new one");
            foreach (var path in left) Assert.That(Bytes(path), Is.EqualTo(before[path]), path + " stays");
        }

        [Test]
        public void an_output_of_another_build_is_not_said_to_be_taken_away()
        {
            Export.Run(folders);
            // A build of the place alone, with all that it places.
            Edit("index.json", t => Regex.Replace(t, ",\n    \\{ \"id\": \"gate\",[^\n]*", ""));

            var found = Export.Check(folders);

            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Said.Count, Is.EqualTo(1), string.Join("\n", found.Said));
            Assert.That(found.Said[0], Does.Contain(Base("gate")).And.Contain(Variant("gate")).And.Contain("is not in this build").And.Contain("ka export --all --engine").And.Not.Contain("take"));
        }

        // A holder of the project that refers to an object, saved.
        static Holder Hold(Object target)
        {
            var holder = ScriptableObject.CreateInstance<Holder>();
            holder.target = target;
            AssetDatabase.CreateAsset(holder, Root + "/holder.asset");
            return holder;
        }

        void Steel(string metallic)
        {
            var steel = Root + "/Kassets/Materials/steel.mat";
            File.WriteAllText(steel, Regex.Replace(File.ReadAllText(steel), "_Metallic: [0-9.]+", "_Metallic: " + metallic));
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
        }

        [Test]
        public void a_part_that_loses_its_mesh_stops_what_refers_to_its_renderer()
        {
            Export.Run(folders);
            var head = Load(Variant("lamp")).transform.Find("head");
            var holder = Hold(head.GetComponent<MeshRenderer>());
            Edit("outputs/lamp.json", t => t.Replace(",\n      \"mesh\": { \"node\": \"lamp/head\", \"materials\": [\"glass\"] }", ""));
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(Said(Root + "/holder.asset", "MeshRenderer", "head").IsMatch(e.Message), e.Message);
            NothingWritten(files);
            // What refers to the object itself loses nothing.
            holder.target = head.gameObject;
            EditorUtility.SetDirty(holder);
            AssetDatabase.SaveAssetIfDirty(holder);
            Export.Run(folders);
            Assert.That(Load(Base("lamp")).transform.Find("head").GetComponent<MeshRenderer>(), Is.Null);
        }

        // The part keeps its name, and the model of before has a mesh of that name.
        [Test]
        public void a_mesh_that_goes_with_its_part_stops_what_refers_to_it()
        {
            Export.Run(folders);
            Hold(Load(Base("lamp")).transform.Find("head").GetComponent<MeshFilter>().sharedMesh);
            Second();
            Edit("outputs/lamp.json", t => Regex.Replace(t, ",\\s*\"mesh\": \\{ \"node\": \"lamp/head\"[^{}]*\\}", ""));
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(Said(Root + "/holder.asset", "the mesh head", Root + "/Kassets/Models/lamp.fbx").IsMatch(e.Message), e.Message);
            NothingWritten(files);
        }

        [Test]
        public void a_root_that_loses_its_mesh_stops_what_refers_to_its_renderer()
        {
            // The mesh of the head is the one of the root.
            const string Mesh = ",\n      \"mesh\": { \"node\": \"lamp/head\", \"materials\": [\"glass\"] }";
            string plain = null;
            Edit("outputs/lamp.json", t =>
            {
                plain = t;
                var end = t.IndexOf("}", t.IndexOf("\"id\": \"\", \"parent\": null"));
                return t.Substring(0, end).TrimEnd() + Mesh + " " + t.Substring(end);
            });
            Export.Run(folders);
            Hold(Load(Variant("lamp")).GetComponent<MeshRenderer>());
            Edit("outputs/lamp.json", t => plain);
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(Said(Root + "/holder.asset", "MeshRenderer", "lamp").IsMatch(e.Message), e.Message);
            NothingWritten(files);
        }

        [Test]
        public void an_asset_that_is_not_saved_stops_when_a_piece_goes()
        {
            Export.Run(folders);
            var holder = Hold(null);
            holder.target = Load(Variant("lamp")).transform.Find("light");
            EditorUtility.SetDirty(holder);
            RemoveNode("light");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(Said(Root + "/holder.asset", "not saved").IsMatch(e.Message), e.Message);
            NothingWritten(files);
        }

        [Test]
        public void a_lost_base_keeps_what_its_variant_holds_of_a_piece_that_goes()
        {
            Export.Run(folders);
            var clean = Bytes(Variant("lamp"));
            OnVariant("lamp", v => v.transform.Find("light").gameObject.AddComponent<Light>());
            // Unity says of each prefab that holds the lamp that it is not there.
            LogAssert.ignoreFailingMessages = true;
            Assert.That(AssetDatabase.DeleteAsset(Base("lamp")), "the base is taken away");
            LogAssert.ignoreFailingMessages = false;
            RemoveNode("light");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Variant("lamp")).And.Contain("parts/lamp"));
            NothingWritten(files);
            // Without what was added there, the base is made again without the piece.
            File.WriteAllBytes(Variant("lamp"), clean);
            LogAssert.ignoreFailingMessages = true;
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            Export.Run(folders);
            LogAssert.ignoreFailingMessages = false;
            Assert.That(Load(Base("lamp")).transform.Find("light"), Is.Null);
            Assert.That(PrefabUtility.GetCorrespondingObjectFromSource(Load(Variant("lamp"))), Is.EqualTo(Load(Base("lamp"))));
        }

        [Test]
        public void a_mesh_that_the_model_no_longer_has_stops_what_refers_to_it()
        {
            Export.Run(folders);
            var post = Load(Base("lamp")).transform.Find("post").GetComponent<MeshFilter>().sharedMesh;
            var id = Local(post);
            Hold(post);
            Second();
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(Said(Root + "/holder.asset", "post", Root + "/Kassets/Models/lamp.fbx").IsMatch(e.Message), e.Message);
            NothingWritten(files);
            // Unity derives the id of a mesh from its name: the post that is named pole has another.
            AssetDatabase.DeleteAsset(Root + "/holder.asset");
            Export.Run(folders);
            Assert.That(Local(Load(Base("lamp")).transform.Find("pole").GetComponent<MeshFilter>().sharedMesh), Is.Not.EqualTo(id));
        }

        [Test]
        public void a_mesh_of_an_output_that_draws_nothing_any_more_is_looked_for()
        {
            Export.Run(folders);
            var holder = Hold(Load(Base("yard")).transform.Find("slab").GetComponent<MeshFilter>().sharedMesh);
            holder.others = new Object[] { Clip("open") };
            EditorUtility.SetDirty(holder);
            AssetDatabase.SaveAssetIfDirty(holder);
            // As Kassets writes an output that draws nothing: no model, no mesh, no movement.
            Edit("outputs/gate.json", t => t.Replace("\"mesh\": { \"node\": \"gate/sweep\", \"materials\": [] }", "\"box\": [1, 1, 1]"));
            foreach (var name in new[] { "yard", "gate" })
                Edit("outputs/" + name + ".json", t => Regex.Replace(Regex.Replace(t.Replace("\"model\": \"models/" + name + ".fbx\"", "\"model\": null"),
                    ",\\s*\"mesh\": \\{[^{}]*\\}", ""), "\"movements\": \\[[\\s\\S]*\\]", "\"movements\": []"));
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(Said(Root + "/holder.asset", "the mesh slab", Root + "/Kassets/Models/yard.fbx").IsMatch(e.Message), e.Message);
            Assert.That(Said(Root + "/holder.asset", "the clip open", Root + "/Kassets/Models/gate.fbx").IsMatch(e.Message), e.Message);
            NothingWritten(files);
            // Once nothing refers to them, the export goes on, and the models stay.
            AssetDatabase.DeleteAsset(Root + "/holder.asset");
            var found = Export.Check(folders);
            Assert.That(found.Stops, Is.Empty);
            foreach (var name in new[] { "yard", "gate" })
                Assert.That(found.Said.Count(s => Said(Root + "/Kassets/Models/" + name + ".fbx", "draws nothing any more", "stays").IsMatch(s)), Is.EqualTo(1), string.Join("\n", found.Said));
            Export.Run(folders);
            Assert.That(File.Exists(Root + "/Kassets/Models/yard.fbx"), "the model stays");
            Assert.That(Load(Base("yard")).transform.Find("slab").GetComponent<MeshFilter>(), Is.Null);
        }

        [Test]
        public void a_mesh_collider_follows_its_mesh()
        {
            Export.Run(folders);
            OnVariant("lamp", v =>
            {
                var head = v.transform.Find("head").gameObject;
                head.AddComponent<MeshCollider>().sharedMesh = head.GetComponent<MeshFilter>().sharedMesh;
                head.AddComponent<BoxCollider>();
            });
            // The model changes, and its head keeps its name.
            Second();

            var found = Export.Check(folders);

            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Said, Has.Some.Contain("BoxCollider"));
            Assert.That(found.Said, Has.None.Contain("MeshCollider"));
        }

        [Test]
        public void a_long_line_is_read_at_once()
        {
            Export.Run(folders);
            var holder = ScriptableObject.CreateInstance<Holder>();
            holder.target = Load(Variant("lamp")).transform.Find("light");
            // As a mesh kept in a scene: one line of 200,000 hexadecimal characters.
            holder.data = string.Concat(Enumerable.Range(0, 200000).Select(i => "0123456789abcdef"[i % 16]));
            AssetDatabase.CreateAsset(holder, Root + "/holder.asset");
            Assert.That(File.ReadAllLines(Root + "/holder.asset").Max(l => l.Length), Is.GreaterThanOrEqualTo(200000));
            RemoveNode("light");
            var clock = System.Diagnostics.Stopwatch.StartNew();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Root + "/holder.asset"));
            Assert.That(clock.Elapsed.TotalSeconds, Is.LessThan(10));
        }

        [Test]
        public void a_folder_of_variants_in_the_generated_folder_is_refused()
        {
            foreach (var variants in new[] { Root + "/Kassets/Prefabs", Root + "/Kassets" })
            {
                folders.Variants = variants;

                var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

                Assert.That(e.Message, Does.Contain(variants).And.Contain("Project Settings › Kassets"));
                Assert.That(Export.Check(folders).Stops, Has.Some.Contain(variants));
                Assert.That(Directory.Exists(Root), Is.False, "nothing is made");
            }
        }

        [Test]
        public void a_variant_that_unity_cannot_read_is_named()
        {
            Export.Run(folders);
            var text = File.ReadAllText(Variant("gate"));
            File.WriteAllText(Variant("gate"), "<<<<<<< ours\n" + text + "=======\n" + text + ">>>>>>> theirs\n");
            LogAssert.ignoreFailingMessages = true;
            Steel("0.25");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));
            LogAssert.ignoreFailingMessages = false;

            Assert.That(e.Message, Does.Contain(Variant("gate")).And.Contain("cannot be read").And.Contain(Root + "/Kassets/Materials/steel.mat"));
            NothingWritten(files);
        }

        [Test]
        public void a_file_that_kassets_never_made_is_left_as_it_is()
        {
            Export.Run(folders);
            var mine = Root + "/Kassets/Pictures/mine.png";
            File.Copy(Path.Combine(build, "pictures/stone.png"), mine);
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            var meta = Bytes(mine + ".meta");

            var found = Export.Check(folders);

            Assert.That(found.Stops.Single(s => s.Contains(mine)), Does.Contain("Move it out of").And.Not.Contain("take it away"));
            Assert.That(Export.Accept(folders), Does.Not.Contain(mine + ".meta"));
            Assert.That(Bytes(mine + ".meta"), Is.EqualTo(meta), "left as it is");
        }

        [Test]
        public void no_stop_hides_another()
        {
            Export.Run(folders);
            OnVariant("yard", v => v.transform.Find("slab").gameObject.AddComponent<Light>());
            Edit("outputs/yard.json", t => Regex.Replace(t, "\n    \\{ \"id\": \"slab\",[\\s\\S]*?\\} \\},", ""));
            LogAssert.ignoreFailingMessages = true;
            File.Delete(Variant("lamp"));
            File.Delete(Variant("lamp") + ".meta");
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            LogAssert.ignoreFailingMessages = false;
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Base("lamp")).And.Contain("not there"), "the variant that is not there");
            Assert.That(Said(Variant("yard"), "slab").IsMatch(e.Message), "the piece of the yard that carries something, in the same go: " + e.Message);
            NothingWritten(files);
        }

        [Test]
        public void what_would_be_asked_is_said_with_the_stops()
        {
            Export.Run(folders);
            Tall();
            Edit("outputs/yard.json", t => t.Replace("\"name\": \"lamp_east\", \"label\": null, \"kind\": \"occurrence\",\n      \"output\": \"parts/lamp\"",
                "\"name\": \"lamp_east\", \"label\": null, \"kind\": \"occurrence\",\n      \"output\": \"parts/lamp~tall\""));
            Steel("0.25");

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders, question => throw new AssertionException("nothing is asked when it stops: " + question)));

            Assert.That(e.Message, Does.Contain(Root + "/Kassets/Materials/steel.mat").And.Contain("lamp_east").And.Contain("lamp tall"));
        }

        [Test]
        public void what_another_put_in_memory_of_a_generated_file_is_never_written()
        {
            Export.Run(folders);
            var steel = Root + "/Kassets/Materials/steel.mat";
            var material = AssetDatabase.LoadAssetAtPath<Material>(steel);
            material.enableInstancing = true;
            EditorUtility.SetDirty(material);
            Edit("index.json", t => t.Replace("\"color\": [0.19, 0.22, 0.25, 1]", "\"color\": [0.3, 0.22, 0.25, 1]"));

            Assert.That(Export.Run(folders).Written, Does.Contain(steel));

            Assert.That(File.ReadAllText(steel), Does.Contain("m_EnableInstancingVariants: 0"));
            Assert.That(AssetDatabase.LoadAssetAtPath<Material>(steel).enableInstancing, Is.False, "read again");
        }

        [Test]
        public void files_changed_on_the_disk_are_read_first()
        {
            Export.Run(folders);
            var steel = Root + "/Kassets/Materials/steel.mat";
            var before = new[] { steel, steel + ".meta" }.ToDictionary(p => p, Bytes);
            Edit("index.json", t => t.Replace("\"color\": [0.19, 0.22, 0.25, 1]", "\"color\": [0.3, 0.22, 0.25, 1]"));
            Assert.That(Export.Run(folders).Written, Does.Contain(steel));
            // As Git puts back the files of before, with no window to have Unity read them.
            foreach (var pair in before) File.WriteAllBytes(pair.Key, pair.Value);
            var stone = Root + "/Kassets/Pictures/stone.png";
            File.Delete(stone + ".meta");

            var found = Export.Check(folders);

            Assert.That(found.Stops, Has.None.Contain(steel), "as Kassets wrote it");
            Assert.That(found.Stops, Has.Some.Contain(stone), "a line, never an exception");
        }

        [Test]
        public void a_piece_that_the_project_changed_then_took_away_goes()
        {
            Export.Run(folders);
            OnVariant("lamp", v => v.transform.Find("light").localPosition = new Vector3(0, 5, 0));
            OnVariant("lamp", v => Object.DestroyImmediate(v.transform.Find("light").gameObject));
            Assert.That(File.ReadAllText(Variant("lamp")), Does.Match(@"m_RemovedGameObjects:\s+- \{fileID"), "it is taken away there");
            RemoveNode("light");

            Export.Run(folders);

            Assert.That(Load(Base("lamp")).transform.Find("light"), Is.Null);
        }

        // What an editor that is killed leaves on the disk: the files of the tests and the journal, with their
        // times, which the recovery reads.
        sealed class Left
        {
            readonly List<string> folders = new List<string>();
            readonly Dictionary<string, (byte[] bytes, System.DateTime time)> files = new Dictionary<string, (byte[], System.DateTime)>();

            public Left()
            {
                foreach (var top in new[] { Root, Journal.Folder }.Where(Directory.Exists))
                {
                    folders.Add(top);
                    folders.AddRange(Directory.GetDirectories(top, "*", SearchOption.AllDirectories));
                    foreach (var file in Directory.GetFiles(top, "*", SearchOption.AllDirectories))
                        files[file] = (File.ReadAllBytes(file), File.GetLastWriteTimeUtc(file));
                }
            }

            public void Back()
            {
                foreach (var top in new[] { Root, Journal.Folder }.Where(Directory.Exists)) Directory.Delete(top, true);
                foreach (var folder in folders) Directory.CreateDirectory(folder);
                foreach (var pair in files)
                {
                    File.WriteAllBytes(pair.Key, pair.Value.bytes);
                    File.SetLastWriteTimeUtc(pair.Key, pair.Value.time);
                }
            }
        }

        // The files of a step are written, then imported, together, and their end is said once: the editor
        // that is killed in the middle of one has its export put back as it starts again.
        [Test]
        public void an_editor_killed_in_the_middle_of_a_step_is_put_back()
        {
            foreach (var second in new[] { false, true })
            {
                if (second) Second();
                var files = Files();
                var kills = 0;
                for (var at = 1; ; at += second ? 5 : 17)
                {
                    var said = 0;
                    Left left = null;
                    Journal.Hook = what =>
                    {
                        if ((what == "line" || what == "flush") && ++said == at)
                        {
                            left = new Left();
                            throw new IOException("killed");
                        }
                    };
                    try
                    {
                        Export.Run(folders);
                        break;
                    }
                    catch (IOException)
                    {
                        kills++;
                    }
                    finally
                    {
                        Journal.Hook = null;
                    }
                    left.Back();

                    // As the editor does when it starts.
                    Journal.Recover(Directory.GetCurrentDirectory());
                    AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);

                    Assert.That(Files().Keys, Is.EquivalentTo(files.Keys), "killed at " + at);
                    foreach (var pair in files) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), pair.Key + ", killed at " + at);
                    Assert.That(Directory.Exists(Journal.Folder), Is.False, "killed at " + at + ": the journal");
                }
                Assert.That(kills, Is.GreaterThan(3));
            }
            Assert.That(Load(Base("lamp")).transform.Find("pole"), Is.Not.Null);
        }

        // A script of the project changes a setting of the gate as it imports it, after the package wrote its own:
        // the other models are as the package wants them, the gate is said, and its fingerprints hold.
        [Test]
        public void a_model_that_the_project_imports_otherwise_is_said()
        {
            var gate = Root + "/Kassets/Models/gate.fbx";
            var said = new Regex(Regex.Escape(gate) + ": something of the project changes how this model is imported");
            Resampling.On = true;
            try
            {
                LogAssert.Expect(LogType.Warning, said);
                Export.Run(folders);

                Assert.That(((ModelImporter)AssetImporter.GetAtPath(gate)).resampleCurves, Is.True, "as the project imports it");
                var lamp = (ModelImporter)AssetImporter.GetAtPath(Root + "/Kassets/Models/lamp.fbx");
                Assert.That(lamp.resampleCurves || lamp.materialImportMode != ModelImporterMaterialImportMode.None || lamp.animationCompression != ModelImporterAnimationCompression.Off, Is.False, "as the package wants it");
                Assert.That(Export.Check(folders).Stops, Is.Empty, "the fingerprints hold");

                LogAssert.Expect(LogType.Warning, said);
                var written = Export.Run(folders).Written;

                Assert.That(written.Where(p => !p.StartsWith(gate, System.StringComparison.Ordinal)), Is.Empty, "only the gate is written again");
                Assert.That(Export.Check(folders).Stops, Is.Empty, "the fingerprints hold again");
            }
            finally
            {
                Resampling.On = false;
            }
        }

        // The models are imported together: one that cannot be imported puts the others back too, the one before
        // it in the build as well.
        [Test]
        public void a_build_whose_second_model_cannot_be_imported_writes_nothing()
        {
            var yard = Path.Combine(build, "models", "yard.fbx");
            foreach (var second in new[] { false, true })
            {
                if (second) Second();
                var files = Files();
                var good = Bytes(yard);
                File.WriteAllText(yard, "this is no model");

                LogAssert.ignoreFailingMessages = true;
                var error = Assert.Throws<Build.Error>(() => Export.Run(folders));
                LogAssert.ignoreFailingMessages = false;

                Assert.That(error.Message, Does.Contain("yard.fbx"));
                Assert.That(Files().Keys, Is.EquivalentTo(files.Keys), second ? "the second export" : "the first export");
                foreach (var pair in files) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), pair.Key);
                Assert.That(Directory.Exists(Journal.Folder), Is.False, "the journal");
                File.WriteAllBytes(yard, good);
                if (!second) Export.Run(folders);
            }
            Export.Run(folders);
            Assert.That(Load(Base("lamp")).transform.Find("pole"), Is.Not.Null);
        }

        // The names are given before the models are imported, and a script of the project runs meanwhile.
        [Test]
        public void a_file_that_comes_during_the_export_is_not_written_over()
        {
            Directory.CreateDirectory(Root + "/Prefabs");
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            var files = Files();
            const string theirs = "the work of somebody";
            Journal.Hook = what =>
            {
                if (File.Exists(Root + "/Kassets/Models/gate.fbx") && !File.Exists(Variant("gate"))) File.WriteAllText(Variant("gate"), theirs);
            };

            // Unity says that it is no prefab.
            LogAssert.ignoreFailingMessages = true;
            var error = Assert.Throws<Build.Error>(() => Export.Run(folders));
            LogAssert.ignoreFailingMessages = false;
            Journal.Hook = null;

            Assert.That(error.Message, Does.Contain(Variant("gate") + " was made by something else"));
            Assert.That(File.ReadAllText(Variant("gate")), Is.EqualTo(theirs));
            // Unity gives it a .meta, as to any file.
            Assert.That(Files().Keys, Is.EquivalentTo(files.Keys.Append(Variant("gate")).Append(Variant("gate") + ".meta")), "all the rest is as before");
            Assert.That(Directory.Exists(Journal.Folder), Is.False, "the journal");
        }

        // The end of a grouped import: Unity wrote a .meta that is there already once more, and the export stops
        // before its next line.
        [Test]
        public void a_meta_that_a_grouped_import_writes_again_is_put_back()
        {
            Resampling.On = true;
            LogAssert.ignoreFailingMessages = true;
            try
            {
                foreach (var second in new[] { false, true })
                {
                    var files = Files();
                    var index = Path.Combine(build, "outputs", "gate.json");
                    var good = File.ReadAllText(index);
                    Assert.That(good, Does.Contain("\"clip\": \""));
                    File.WriteAllText(index, good.Replace("\"clip\": \"", "\"clip\": \"no "));

                    var error = Assert.Throws<Build.Error>(() => Export.Run(folders));

                    Assert.That(error.Message, Does.Contain("which is not in the model").And.Not.Contain("could not be put back"));
                    Assert.That(Files().Keys, Is.EquivalentTo(files.Keys));
                    foreach (var pair in files) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), pair.Key);
                    File.WriteAllText(index, good);
                    if (!second) Export.Run(folders);
                }
            }
            finally
            {
                LogAssert.ignoreFailingMessages = false;
                Resampling.On = false;
            }
        }
    }
}
