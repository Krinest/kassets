// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.IO;
using System.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEngine;
using UnityEngine.TestTools;

namespace Kassets.Tests
{
    // What holds two parts together, on the yard of Data~/broken with the description of Data~/held: the column and the two
    // walls are bolted to the floor, the column is anchored, and a hook is too far from the floor to hold.
    public sealed partial class ExportTests
    {
        const string YardFile = "outputs/yard.json";

        void Held()
        {
            Broken();
            Copy(Path.Combine(Data, "held", "build"), build);
        }

#if KASSETS_PIECES
        // The build of the same yard, whose script holds nothing: its points stay.
        void NothingHeld() => Edit(YardFile, t => System.Text.RegularExpressions.Regex.Replace(t, "  \"fixings(_left_out)?\": \\[\n(    .*\n)*  \\],\n", ""));

        // What the yard says of the hook at each export.
        static void ExpectHook() => LogAssert.Expect(LogType.Warning, Said("said, and the export goes on", YardFile, "\"hook\" is 0.4 m from"));

        void ExportHeld()
        {
            Held();
            ExpectHook();
            Export.Run(folders);
        }

        static FixingOfOutput[] Fixings(string name) => Pieces(name).fixings;

        static EndOfFixing[] Ends(FixingOfOutput fixing) => fixing.between.Concat(fixing.anchored).ToArray();

        static Transform At(Transform root, string path) => path.Length == 0 ? root : root.Find(path);

        [Test]
        public void a_game_reads_what_holds_two_parts()
        {
            ExportHeld();

            Assert.That(Load(Variant("yard")).GetComponent<HasPieces>().pieces, Is.EqualTo(Pieces("yard")), "the variant shows it");
            Assert.That(Fixings("yard").Select(f => f.id + " | " + f.path + " | " + f.role), Is.EqualTo(new[]
            {
                "post/foot | post/foot | footing", "bolt_column | bolt_column | bolt", "bolt_wall | bolt_wall | bolt", "bolt_mirrored | bolt_mirrored | bolt",
            }));
            var bolt = Fixings("yard").Single(f => f.id == "bolt_wall");
            Assert.That(bolt.between.Select(e => string.Join(",", e.ids)), Is.EqualTo(new[] { "floor", "wall,body" }), "in the order of the script");
            Assert.That((bolt.between[0].piece, bolt.between[0].madeFrom), Is.EqualTo((-1, "")), "the floor does not break");
            foreach (var fixing in Fixings("yard"))
                foreach (var end in Ends(fixing).Where(e => e.piece >= 0))
                {
                    // As a game goes from an end to its pieces, in an instance or in what it places.
                    var has = At(Load(Variant("yard")).transform, end.path).GetComponentInParent<HasPieces>(true);
                    var part = has.pieces.parts.Single(p => p.id == end.ids.Last());
                    Assert.That(end.madeFrom, Is.EqualTo(part.madeFrom), fixing.id);
                    var form = part.pieces[end.piece].envelopePoints;
                    var around = new Bounds(part.envelopePoints[form.first], Vector3.zero);
                    foreach (var point in part.envelopePoints.Skip(form.first).Take(form.count)) around.Encapsulate(point);
                    Assert.That(Mathf.Sqrt(around.SqrDistance(end.position)), Is.LessThan(0.0101f), fixing.id + ": the piece is where the bolt is");
                }
            Assert.That(Fixings("wall"), Is.Empty, "the wall says nothing of what holds it");
        }

        // Each end of an output is on its part, where the point of its fixing is, and turned as it.
        void AreAtTheirPoints(string name)
        {
            var root = Load(Variant(name)).transform;
            foreach (var fixing in Fixings(name))
            {
                var point = root.Find(fixing.path);
                foreach (var end in Ends(fixing))
                {
                    var part = root.Find(end.path);
                    var bounds = part.GetComponent<MeshFilter>().sharedMesh.bounds;
                    Assert.That(Mathf.Sqrt(bounds.SqrDistance(end.position)), Is.LessThan(0.0101f), fixing.id + " is on " + end.path);
                    Assert.That(Vector3.Distance(part.TransformPoint(end.position), point.position), Is.LessThan(1e-5f), fixing.id + ", its place from " + end.path);
                    Assert.That(Quaternion.Angle(part.rotation * end.rotation, point.rotation), Is.LessThan(0.05f), fixing.id + ", its way from " + end.path);
                }
            }
        }

        // The importer turns the meshes: a place that is not turned with them is on the other side of a wall that goes to one.
        [Test]
        public void the_place_of_a_fixing_is_right_from_both_sides_and_in_a_mirror()
        {
            ExportHeld();

            AreAtTheirPoints("yard");
            // [0.5, 0, 0.05] in the wall of Kassets, and the same in its mirror.
            Assert.That(Fixings("yard").Single(f => f.id == "bolt_wall").between[1].position, Is.EqualTo(new Vector3(-0.5f, 0, 0.05f)));
            Assert.That(Fixings("yard").Single(f => f.id == "bolt_mirrored").between[1].position, Is.EqualTo(new Vector3(0.5f, 0, 0.05f)));
        }

        // A street that places the yard of Data~/made, whose crate it ties to one beside it, which has a size. In that yard, the
        // gate has two leaves of one name, and the second is anchored.
        void Joined()
        {
            Made();
            Copy(Path.Combine(Data, "joined", "build"), build);
        }

        [Test]
        public void a_path_goes_through_two_occurrences_to_the_root_of_a_model()
        {
            Joined();

            Export.Run(folders);

            var tie = Fixings("street").Single();
            Assert.That(tie.between.Select(e => string.Join(",", e.ids)), Is.EqualTo(new[] { "yard,crate_red,", "crate_wide," }), "a root has an empty id");
            Assert.That(tie.between.Select(e => e.path), Is.EqualTo(new[] { "yard/crate_red", "crate_wide" }), "and no name of its own");
            AreAtTheirPoints("street");
        }

        // [-0.3, 0.3, 0.1] in the crate, before its size: 0.6 from its middle in the street.
        [Test]
        public void the_place_of_a_fixing_is_right_on_a_part_that_has_a_size()
        {
            Joined();

            Export.Run(folders);

            var end = Fixings("street").Single().between[1];
            Assert.That(Load(Variant("street")).transform.Find(end.path).localScale, Is.EqualTo(new Vector3(2, 1, 1)));
            Assert.That(end.position, Is.EqualTo(new Vector3(0.3f, 0.3f, 0.1f)), "as the points of its mesh");
            AreAtTheirPoints("street");
        }

        [Test]
        public void a_fixing_is_on_the_second_of_two_parts_of_one_name()
        {
            Joined();

            Export.Run(folders);

            var hinge = Fixings("gate").Single();
            Assert.That((hinge.path, hinge.anchored.Single().path), Is.EqualTo(("leaf#2/hinge", "leaf#2")));
            Assert.That(Load(Variant("gate")).transform.Find("leaf"), Is.Not.Null, "the first has that name");
            AreAtTheirPoints("gate");
        }

        // The floor is of no matter, and the wall is of another output: neither is in what the pieces of the yard are made from.
        [Test]
        public void a_part_that_is_renamed_is_found_by_its_new_path()
        {
            ExportHeld();
            foreach (var (file, before, after, path) in new[] { (YardFile, "floor", "slab", "slab"), ("outputs/parts.wall.json", "body", "panel", "wall/panel") })
            {
                Edit(file, t => t.Replace("\"name\":\"" + before + "\"", "\"name\":\"" + after + "\""));

                ExpectHook();
                Assert.That(Export.Run(folders).Written, Does.Contain(Asset("yard")), before);

                var bolt = Fixings("yard").Single(f => f.id == "bolt_wall");
                Assert.That(bolt.between.Select(e => string.Join(",", e.ids)), Is.EqualTo(new[] { "floor", "wall,body" }), "what a game saved is the same");
                Assert.That(bolt.between.Select(e => e.path), Has.Some.EqualTo(path));
                AreAtTheirPoints("yard");
            }
        }

        [Test]
        public void an_anchor_has_one_end_and_is_between_nothing()
        {
            ExportHeld();

            var foot = Fixings("yard").Single(f => f.id == "post/foot");

            Assert.That(foot.between, Is.Empty, "who asks for the second of two has an error");
            Assert.That(foot.anchored.Single().path, Is.EqualTo("post/column"));
            Assert.That(Fixings("yard").Where(f => f != foot).Select(f => (f.between.Length, f.anchored.Length)), Is.All.EqualTo((2, 0)));
        }

        // An author writes the two names the other way round: what a game noted of an end is found by its ids.
        [Test]
        public void an_end_is_found_by_its_path_when_the_order_changes()
        {
            ExportHeld();
            Dictionary<string, (string, Vector3, int, string)> Noted() => Fixings("yard").Single(f => f.id == "bolt_column").between.ToDictionary(e => string.Join(",", e.ids), e => (e.path, e.position, e.piece, e.madeFrom));
            var before = Noted();
            Edit(YardFile, t => System.Text.RegularExpressions.Regex.Replace(t, "(\"id\":\"bolt_column\",\"between\":\\[)(\\{.*\\}),(\\{\"path\":\\[\"post/column\"\\].*\\})\\]\\}", "$1$3,$2]}"));

            ExpectHook();
            Assert.That(Export.Run(folders).Written, Does.Contain(Asset("yard")).And.Not.Contain(Base("yard")));

            Assert.That(Fixings("yard").Single(f => f.id == "bolt_column").between.Select(e => e.path), Is.EqualTo(new[] { "post/column", "floor" }), "the other way round");
            var after = Noted();
            foreach (var end in before) Assert.That(after[end.Key], Is.EqualTo(end.Value), end.Key);
        }

        [Test]
        public void fixings_of_other_pieces_write_nothing_and_what_was_there_stays()
        {
            ExportHeld();
            var files = Files();
            var made = Pieces("wall").parts.Single().madeFrom;

            // The description of another build, then the pieces of another one: the yard is then the same as before.
            Edit(YardFile, t => t.Replace(made, new string('0', 64)));
            Assert.That(Assert.Throws<Build.Error>(() => Export.Run(folders)).Message, Does.Contain("bolt_wall").And.Contain("two builds"));
            Held();
            WithoutPieces("outputs/parts.wall.json");
            Assert.That(Assert.Throws<Build.Error>(() => Export.Run(folders, question => true)).Message, Does.Contain("bolt_wall").And.Contain("two builds"));

            NothingWritten(files);
            Assert.That(Fixings("yard").Length, Is.EqualTo(4));
        }

        [Test]
        public void a_fixing_that_is_left_out_is_said_with_its_reason()
        {
            Held();

            var found = Export.Check(folders);

            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Said.Count, Is.EqualTo(1), string.Join("\n", found.Said));
            Assert.That(found.Said[0], Does.Contain(YardFile).And.Contain("\"hook\"").And.Contain("0.4 m from the part \"floor\": 0.01 m at most"));
        }

        [Test]
        public void what_holds_two_parts_does_not_go_in_silence()
        {
            foreach (var why in new[] { "destruction = false", "0.034 m from", "does not say it any more" })
            {
                AssetDatabase.DeleteAsset(Root);
                ExportHeld();
                // The bolt of the wall alone goes, on its line. Its point stays.
                Edit(YardFile, t => string.Join("\n", t.Split('\n').Where(l => !l.Contains("{\"id\":\"bolt_wall\",\"between\""))));
                if (why == "destruction = false") Edit("index.json", t => t.Replace("\"version\": 1,", "\"version\": 1, \"left_out\": { \"destruction\": [], \"fixings\": [\"yard\"] },"));
                if (why == "0.034 m from") Edit(YardFile, t => t.Replace("\"fixings_left_out\": [", "\"fixings_left_out\": [\n    {\"id\":\"bolt_wall\",\"reason\":\"too_far\",\"what\":\"it is 0.034 m from the floor\"},"));
                var files = Files();

                var going = Export.Check(folders).Going;
                Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
                Assert.That(going[0], Does.Contain(Base("yard")).And.Contain("\"bolt_wall\"").And.Contain(why));
                Assert.That(Export.Check(folders).Said, Has.Count.EqualTo(1).And.All.Contain("\"hook\""), "what is asked is not said too");
                LogAssert.Expect(LogType.Warning, Said("said, and the export goes on"));
                Assert.Throws<Build.Error>(() => Export.Run(folders, question => false));
                NothingWritten(files);

                LogAssert.Expect(LogType.Warning, Said("said, and the export goes on"));
                Export.Run(folders, question => true);
                Assert.That(Fixings("yard").Select(f => f.id), Is.EqualTo(new[] { "post/foot", "bolt_column", "bolt_mirrored" }));
                Assert.That(Export.Check(folders).Going, Is.Empty, "it is asked once");
            }
        }

        // A dialog with a line for each of a thousand would have its buttons off the screen.
        [Test]
        public void many_fixings_that_go_are_asked_in_few_lines()
        {
            ExportHeld();
            NothingHeld();
            var going = Export.Check(folders).Going;
            Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
            Assert.That(going[0], Does.Contain("4 fixings, \"post/foot\", \"bolt_column\", \"bolt_wall\" and 1 more").And.Contain("does not say it any more"));

            Edit("index.json", t => t.Replace("\"version\": 1,", "\"version\": 1, \"left_out\": { \"destruction\": [], \"fixings\": [\"yard\"] },"));
            going = Export.Check(folders).Going;
            Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
            Assert.That(going[0], Does.Contain("4 fixings").And.Contain("destruction = false"));

            // Each for a reason of its own.
            var ids = new[] { "post/foot", "bolt_column", "bolt_wall", "bolt_mirrored" };
            Held();
            NothingHeld();
            Edit(YardFile, t => t.Replace("\"movements\": [],", "\"movements\": [],\n  \"fixings\": [],\n  \"fixings_left_out\": ["
                + string.Join(", ", ids.Select(id => "{\"id\":\"" + id + "\",\"reason\":\"too_far\",\"what\":\"" + id + " is too far\"}")) + "],"));
            var found = Export.Check(folders);
            Assert.That(found.Going.Count, Is.EqualTo(4), string.Join("\n", found.Going));
            Assert.That(found.Going[3], Does.Contain("1 other fixing that the build leaves out"));
            foreach (var id in ids)
                Assert.That(found.Going.Concat(found.Said).Count(line => line.Contains(id + " is too far")), Is.EqualTo(1), id + ": its reason is told once");
        }

        // All that goes at once, as when the project turns the module off, then comes back.
        [Test]
        public void fixings_that_go_and_come_back_leave_the_ids()
        {
            ExportHeld();
            var first = Files();
            var id = Local(Load(Base("yard")).GetComponent<HasPieces>());
            NothingHeld();

            Export.Run(folders, question => true);

            Assert.That(Fixings("yard"), Is.Empty, "the pieces are there alone");
            Assert.That(Load(Base("yard")).GetComponent<HasPieces>().pieces, Is.EqualTo(Pieces("yard")));
            ExportHeld();
            NothingWritten(first);
            Assert.That(Local(Load(Base("yard")).GetComponent<HasPieces>()), Is.EqualTo(id));
            Assert.That(Load(Variant("yard")).GetComponent<HasPieces>().pieces, Is.EqualTo(Pieces("yard")));
        }

        // What a component had in its hands before the export, as in a game that is played in the scene that is open. Only the
        // file of the fixings is written, so nothing has Unity read the component again.
        [Test]
        public void what_was_loaded_before_an_export_has_its_fixings()
        {
            Held();
            NothingHeld();
            Export.Run(folders);
            var placed = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("yard")));
            try
            {
                var loaded = new[] { ("the base", Load(Base("yard"))), ("its variant", Load(Variant("yard"))), ("an instance in the open scene", placed) }.Select(p => (Name: p.Item1, Has: p.Item2.GetComponent<HasPieces>())).ToList();
                void HaveAll(string when, params string[] ids)
                {
                    foreach (var (name, has) in loaded)
                    {
                        Assert.That(has != null && has.pieces != null, when + ", " + name + " names its pieces");
                        Assert.That(has.pieces.fixings.Select(f => f.id), Is.EqualTo(ids), when + ", " + name);
                        Assert.That(has.pieces.parts.Length, Is.EqualTo(2), when + ", " + name + " has its pieces still");
                    }
                }
                HaveAll("before");

                Held();
                ExpectHook();
                Assert.That(Export.Run(folders).Written, Does.Contain(Asset("yard")).And.Not.Contain(Base("yard")));
                HaveAll("with fixings", "post/foot", "bolt_column", "bolt_wall", "bolt_mirrored");

                Edit(YardFile, t => string.Join("\n", t.Split('\n').Where(l => !l.Contains("{\"id\":\"bolt_wall\",\"between\""))));
                ExpectHook();
                string asked = null;
                Export.Run(folders, question => { asked = question; return true; });
                Assert.That(asked, Does.Contain("\"bolt_wall\""), "it does not go in silence");
                HaveAll("without the bolt", "post/foot", "bolt_column", "bolt_mirrored");
            }
            finally
            {
                Object.DestroyImmediate(placed);
            }
        }

        // The text of an asset of the version that had no fixings: the list is not in it.
        [Test]
        public void an_asset_without_the_list_of_fixings_has_an_empty_one()
        {
            var made = ScriptableObject.CreateInstance<PiecesOfOutput>();
            try
            {
                Assert.That(made.fixings, Is.Not.Null.And.Empty, "one made by a script");
                AssetDatabase.CreateFolder("Assets", Path.GetFileName(Root));
                var script = AssetDatabase.AssetPathToGUID(AssetDatabase.GetAssetPath(MonoScript.FromScriptableObject(made)));
                File.WriteAllText(Root + "/before.asset", "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!114 &11400000\nMonoBehaviour:\n  m_ObjectHideFlags: 0\n  m_CorrespondingSourceObject: {fileID: 0}\n"
                    + "  m_PrefabInstance: {fileID: 0}\n  m_PrefabAsset: {fileID: 0}\n  m_GameObject: {fileID: 0}\n  m_Enabled: 1\n  m_EditorHideFlags: 0\n  m_Script: {fileID: 11500000, guid: " + script
                    + ", type: 3}\n  m_Name: before\n  m_EditorClassIdentifier: \n  parts: []\n");
                AssetDatabase.ImportAsset(Root + "/before.asset", ImportAssetOptions.ForceSynchronousImport);

                var before = AssetDatabase.LoadAssetAtPath<PiecesOfOutput>(Root + "/before.asset");

                Assert.That(before, Is.Not.Null, "Unity reads it");
                Assert.That(before.fixings, Is.Not.Null.And.Empty);
                Assert.That(before.matters, Is.Not.Null.And.Empty);
            }
            finally
            {
                Object.DestroyImmediate(made);
            }
        }

        // The mark of the version that had no matters is put back on an asset, whose bytes it does not change.
        [Test]
        public void an_asset_of_the_form_of_before_is_written_once_more()
        {
            Broken();
            Export.Run(folders);
            var first = Files();
            foreach (var name in new[] { "yard", "wall", "wall, mirrored" })
            {
                var importer = AssetImporter.GetAtPath(Asset(name));
                var mark = Fingerprint.Get(importer.userData, "made_of");
                Assert.That(mark, Does.StartWith("kassets pieces 4\n"), name);
                importer.userData = Fingerprint.With(importer.userData, "made_of", mark.Replace("kassets pieces 4\n", "kassets pieces 3\n"));
                importer.SaveAndReimport();
            }

            var written = Export.Run(folders, question => throw new AssertionException("nothing goes: " + question)).Written;

            Assert.That(written.Where(p => !p.EndsWith(".meta")), Is.EquivalentTo(new[] { Asset("yard"), Asset("wall"), Asset("wall, mirrored") }), "each asset, and no base");
            NothingWritten(first);
            Assert.That(Export.Run(folders).Written, Is.Empty, "and never after");
        }

        [Test]
        public void the_same_build_with_fixings_writes_nothing()
        {
            ExportHeld();
            var files = Files();

            ExpectHook();
            Assert.That(Export.Run(folders).Written, Is.Empty);

            NothingWritten(files);
        }

        // Every fixing of the yard left out, and a word that no reader knew before.
        [Test]
        public void a_build_without_fixings_is_the_same_to_the_byte()
        {
            Broken();
            Export.Run(folders);
            var files = Files();
            Assert.That(Fixings("yard"), Is.Empty);
            AssetDatabase.DeleteAsset(Root);
            Edit(YardFile, t => t.Replace("\"movements\": [],", "\"movements\": [],\n  \"fixings\": [],"));

            Export.Run(folders);

            NothingWritten(files);
        }

        // A gate that nothing breaks, whose right leaf is turned by a quarter: [0, 1, 0.3] in the gate is [-0.3, 1, 0] in it.
        void GateHeld() =>
            Edit("outputs/gate.json", t => t
                .Replace("\"position\": [1, 0, 0], \"rotation\": [0, 0, 0, 1]", "\"position\": [1, 0, 0], \"rotation\": [0, 0.7071068, 0, 0.7071068]")
                .Replace("\"position\": [0, 2, 0], \"rotation\": [0, 0, 0, 1]", "\"position\": [1, 1, 0.3], \"rotation\": [0, 0, 0, 1]")
                .Replace("\"movements\": [", "\"fixings\": [ { \"id\": \"bell\", \"between\": ["
                    + " { \"path\": [\"leaf_left\"], \"position\": [2, 1, 0.3], \"rotation\": [0, 0, 0, 1] },"
                    + " { \"path\": [\"leaf_right\"], \"position\": [-0.3, 1, 0], \"rotation\": [0, -0.7071068, 0, 0.7071068] } ] } ],\n  \"movements\": ["));

        [Test]
        public void an_output_that_does_not_break_has_its_fixings()
        {
            Export.Run(folders);
            Assert.That(Load(Base("gate")).GetComponent<HasPieces>(), Is.Null);
            var variant = Bytes(Variant("gate"));
            GateHeld();

            Export.Run(folders);

            var gate = Load(Variant("gate"));
            Assert.That(gate.GetComponent<HasPieces>().pieces.parts, Is.Empty);
            var bell = Fixings("gate").Single();
            foreach (var end in bell.between)
            {
                var part = gate.transform.Find(end.path);
                Assert.That(end.piece, Is.EqualTo(-1), end.path);
                Assert.That(Vector3.Distance(part.TransformPoint(end.position), gate.transform.Find(bell.path).position), Is.LessThan(1e-5f), end.path);
                Assert.That(Quaternion.Angle(part.rotation * end.rotation, gate.transform.Find(bell.path).rotation), Is.LessThan(0.05f), end.path);
            }
            Assert.That(Bytes(Variant("gate")), Is.EqualTo(variant), "the variant is not written");
            Assert.That(gate.GetComponentsInChildren<Component>(true).Any(c => c is Joint || c is Rigidbody), Is.False, "the game decides of the rest");
        }

        // It never broke: no sentence says so.
        [Test]
        public void what_refers_to_fixings_that_go_stops()
        {
            GateHeld();
            Export.Run(folders);
            Hold(Load(Variant("gate")).GetComponent<HasPieces>());
            Edit("outputs/gate.json", t => System.Text.RegularExpressions.Regex.Replace(t, "  \"fixings\": [^\n]*\n", ""));
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders, question => true));

            Assert.That(Said(Root + "/holder.asset", "the HasPieces of gate", Base("gate"), "or have its script break it, say what it is made of or what holds it, or draw its rope, again").IsMatch(e.Message), e.Message);
            NothingWritten(files);
            // Taken away there first, they go.
            Assert.That(AssetDatabase.DeleteAsset(Root + "/holder.asset"));
            LogAssert.Expect(LogType.Warning, Said(Asset("gate"), "nothing of the output \"gate\" is in pieces nor held by a fixing", "This file stays"));
            Export.Run(folders, question => true);
            Assert.That(Load(Base("gate")).GetComponent<HasPieces>(), Is.Null);
        }
#else
        // For a project of tests without that package.
        [Test]
        public void fixings_without_their_package_are_said()
        {
            Held();

            var said = Export.Check(folders);

            Assert.That(said.Stops, Is.Empty);
            Assert.That(said.Said.Count, Is.EqualTo(2), string.Join("\n", said.Said));
            Assert.That(said.Said[1], Does.Contain("1 output has fixings").And.Contain("com.kassets.unity.pieces"));
        }
#endif
    }
}
