// SPDX-License-Identifier: MIT
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.SceneManagement;
using UnityEngine.TestTools;
using Object = UnityEngine.Object;

namespace Kassets.Tests
{
    // What only pulls, on the build of Data~/tied, of a project that breaks nothing: a mast with a taut stay, a cord with a lamp in its
    // middle and a second rope that hangs from it, and a boat that a quay ties to a post. Then the sample Hang a rope, on them and
    // on a cord of 10 m that is made here.
    public sealed partial class ExportTests
    {
        const string MastFile = "outputs/mast.json";

        void Tied()
        {
            Directory.Delete(build, true);
            Copy(Path.Combine(Data, "tied", "build"), build);
        }

#if KASSETS_PIECES
        [Test]
        public void a_game_reads_the_ropes_and_what_they_are_tied_to()
        {
            Tied();

            Export.Run(folders);

            Assert.That(Load(Variant("mast")).GetComponent<HasPieces>().pieces, Is.EqualTo(Pieces("mast")), "the variant shows it");
            Assert.That(Pieces("street").ropes.Select(r => (r.id, r.path, r.width)), Is.EqualTo(new[] { ("cord", "cord", 0.012f), ("pull", "pull", 0.012f) }));
            Assert.That(Pieces("street").ties.Select(t => t.id + " | " + t.role + " | " + t.rope + " | " + string.Join(",", t.other.Select(e => e.path))), Is.EqualTo(new[]
            {
                "cord_left | hook | cord | post_left", "cord_middle | hook | cord | lamp", "knot | knot | cord | pull", "knot | knot | pull | cord", "cord_right | hook | cord | post_right",
            }), "two ropes that are tied to each other have a tie each");
            Assert.That(Pieces("mast").ties.Select(t => t.other.Length), Is.EqualTo(new[] { 1, 0 }), "the foot of the stay is held outside");
            Assert.That(Pieces("quay").ties.Select(t => string.Join(",", t.other[0].ids) + " | " + t.other[0].path), Is.EqualTo(new[] { "boat,hull | boat/hull", "post, | post" }), "through what is placed");

            foreach (var name in new[] { "mast", "street", "quay" })
            {
                var root = Load(Variant(name)).transform;
                var pieces = Pieces(name);
                foreach (var rope in pieces.ropes)
                {
                    // The importer turns the mesh: a line that is not turned with it is on the other side.
                    var corners = root.Find(rope.path).GetComponent<MeshFilter>().sharedMesh.vertices;
                    // The disc that closes an end has a corner on the line itself.
                    foreach (var point in rope.line)
                        Assert.That(corners.Select(c => Vector3.Distance(c, point)).Where(far => far > 0.0001f).Min(), Is.EqualTo(rope.width / 2).Within(0.0005f), name + "/" + rope.path + ": the tube is around the line");
                    Assert.That(rope.metres[0], Is.EqualTo(0));
                    Assert.That(rope.metres, Is.Ordered.And.Length.EqualTo(rope.line.Length));
                }
                foreach (var tie in pieces.ties)
                {
                    var point = root.Find(tie.path);
                    var rope = pieces.ropes.Single(r => r.path == tie.rope);
                    var at = Array.FindIndex(rope.metres, m => Mathf.Abs(m - tie.along) < 1e-5f);
                    Assert.That(Vector3.Distance(root.Find(tie.rope).TransformPoint(rope.line[at]), point.position), Is.LessThan(1e-4f), tie.id + " is at its metres");
                    foreach (var end in tie.other)
                    {
                        var part = root.Find(end.path);
                        Assert.That(Vector3.Distance(part.TransformPoint(end.position), point.position), Is.LessThan(1e-4f), tie.id + ", its place from " + end.path);
                        Assert.That(Quaternion.Angle(part.rotation * end.rotation, point.rotation), Is.LessThan(0.05f), tie.id + ", its way from " + end.path);
                    }
                }
                Assert.That(root.GetComponentsInChildren<Component>(true).Any(c => c is Joint || c is Rigidbody), Is.False, "the game decides of the rest");
            }
        }

        [Test]
        public void an_output_with_a_rope_alone_has_its_file()
        {
            Tied();

            Export.Run(folders);

            foreach (var name in new[] { "mast", "street", "quay" })
            {
                var pieces = Load(Base(name)).GetComponent<HasPieces>().pieces;
                Assert.That(pieces, Is.EqualTo(Pieces(name)).And.Not.Null, name);
                Assert.That(pieces.parts, Is.Empty, name);
                Assert.That(pieces.fixings, Is.Empty, name + ": the project has destruction = false");
                Assert.That(pieces.matters, Is.Not.Null.And.Empty, name + ": and so no matter");
            }
            foreach (var name in new[] { "boat", "post" }) Assert.That(Load(Base(name)).GetComponent<HasPieces>(), Is.Null, name + " knows of no rope");
            Assert.That(Drawn("mast", "stay").isReadable, "a game sees how the picture lies on it");
            Assert.That(Drawn("boat", "hull").isReadable, Is.False, "and the others stay as they were");
            var files = Files();
            Assert.That(Export.Run(folders).Written, Is.Empty);
            NothingWritten(files);
        }

        static Mesh Drawn(string name, string path) => Load(Root + "/Prefabs/" + name + ".prefab").transform.Find(path).GetComponent<MeshFilter>().sharedMesh;

        [Test]
        public void a_build_without_a_rope_gives_the_same_files()
        {
            Held();
            ExpectHook();
            Export.Run(folders);
            var files = Files();
            foreach (var name in new[] { "yard", "wall" })
            {
                Assert.That(Pieces(name).ropes, Is.Not.Null.And.Empty, name);
                Assert.That(Pieces(name).ties, Is.Not.Null.And.Empty, name);
            }
            AssetDatabase.DeleteAsset(Root);
            Edit(YardFile, t => t.Replace("\"movements\": [],", "\"movements\": [],\n  \"ropes\": [],\n  \"ties\": [],"));

            ExpectHook();
            Export.Run(folders);

            NothingWritten(files);
        }

        [Test]
        public void a_rope_does_not_go_in_silence()
        {
            Tied();
            Export.Run(folders);
            Edit(MastFile, t => Regex.Replace(t, "},\n    {\"id\":\"stay_foot\",\"rope\"[^\n]*\n", "}\n"));
            var going = Export.Check(folders).Going;
            Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
            Assert.That(going[0], Does.Contain(Base("mast")).And.Contain("what holds a rope by \"stay_foot\""));
            Edit(MastFile, t => Regex.Replace(t, ",\n  \"(ropes|ties)\": \\[\n(    .*\n)*  \\]", ""));
            going = Export.Check(folders).Going;
            Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
            Assert.That(going[0], Does.Contain(Base("mast")).And.Contain("1 rope, \"stay\"").And.Contain("does not draw it any more"), "what it was tied to goes with it");
            var files = Files();
            Assert.Throws<Build.Error>(() => Export.Run(folders, question => false));
            NothingWritten(files);

            LogAssert.Expect(LogType.Warning, Said(Asset("mast"), "it has no rope", "This file stays"));
            Export.Run(folders, question => true);

            Assert.That(Load(Base("mast")).GetComponent<HasPieces>(), Is.Null);
            Assert.That(Export.Check(folders).Going, Is.Empty, "it is asked once");
        }

        [Test]
        public void one_of_the_two_ties_of_a_knot_does_not_go_in_silence()
        {
            Tied();
            Export.Run(folders);
            // The other one has the same id, and stays.
            Edit("outputs/street.json", t => Regex.Replace(t, "    {\"id\":\"knot\",\"rope\":{\"path\":\\[\"pull\"[^\n]*\n", ""));

            var going = Export.Check(folders).Going;

            Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
            Assert.That(going[0], Does.Contain(Base("street")).And.Contain("what holds a rope by \"knot\""));
        }

        // A Kassets of now does not name in its index an output whose fixings are all on ropes: they are in its ties.
        [Test]
        public void a_fixing_on_a_rope_that_the_project_leaves_out_is_said_so()
        {
            Tied();
            const string Fixings = "\n  \"fixings\": [{\"id\":\"stay_top\",\"between\":[{\"path\":[\"pole\"],\"position\":[0.06,5.8,0],\"rotation\":[0,0,0,1]},{\"path\":[\"stay\"],\"position\":[0.06,5.8,0],\"rotation\":[0,0,0,1]}]}],";
            Edit(MastFile, t => t.Replace("\"movements\": [],", "\"movements\": []," + Fixings));
            Export.Run(folders);
            Assert.That(Pieces("mast").fixings.Single().id, Is.EqualTo("stay_top"));
            Edit(MastFile, t => t.Replace(Fixings, ""));

            foreach (var isNamed in new[] { false, true })
            {
                var index = Path.Combine(build, "index.json");
                var text = Regex.Replace(File.ReadAllText(index), ",\n  \"left_out\": [^\n]*", "");
                File.WriteAllText(index, isNamed ? text.Replace("\"version\": 1,", "\"version\": 1, \"left_out\": { \"destruction\": [], \"fixings\": [\"mast\"] },") : text);

                var going = Export.Check(folders).Going;

                Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
                Assert.That(going[0], Does.Contain(Base("mast")).And.Contain("\"stay_top\"").And.Contain("destruction = false"), "named: " + isNamed);
            }
        }

        // What the sample gives, called by its names: it is not in the assembly of the tests.
        sealed class Hung
        {
            public readonly Component Real;
            public readonly Action<float> Step, Draw;
            public readonly Func<float, Vector3> PlaceAt;

            public Hung(object real)
            {
                Real = (Component)real;
                Step = Method<Action<float>>("Step");
                Draw = Method<Action<float>>("Draw");
                PlaceAt = Method<Func<float, Vector3>>("PlaceAt");
            }

            T Method<T>(string name) where T : Delegate => (T)Delegate.CreateDelegate(typeof(T), Real, Real.GetType().GetMethod(name));

            T Read<T>(string name) => (T)Real.GetType().GetProperty(name).GetValue(Real);

            public float From => Read<float>("From");
            public float To => Read<float>("To");
            public bool Moved => Read<bool>("Moved");
            public bool Sleeps => Read<bool>("Sleeps");
            public Mesh Tube => Real.GetComponent<MeshFilter>().sharedMesh;

            public void Set(string field, object value) => Real.GetType().GetField(field).SetValue(Real, value);

            List<object> Ties => ((IEnumerable)Real.GetType().GetField("ties").GetValue(Real)).Cast<object>().ToList();

            static T Of<T>(object tie, string field) => (T)tie.GetType().GetField(field).GetValue(tie);

            public string[] Tied => Ties.Select(t => Of<string>(t, "id")).ToArray();

            public void LetGo(string id) => Real.GetType().GetMethod("LetGo").Invoke(Real, new[] { Ties.Single(t => Of<string>(t, "id") == id) });

            public void Tighten() => Real.GetType().GetMethod("Tighten").Invoke(Real, null);

            public Hung Cut(float at)
            {
                var rest = Real.GetType().GetMethod("Cut").Invoke(Real, new object[] { at });
                return rest == null ? null : new Hung(rest);
            }

            // The way along it, at each centimetre: more than its length when it is stretched.
            public float Way()
            {
                var way = 0f;
                for (var m = From; m < To; m += 0.01f) way += Vector3.Distance(PlaceAt(m), PlaceAt(Mathf.Min(m + 0.01f, To)));
                return way;
            }
        }

        Type rope;
        // What the tests of the sample put in the scene.
        readonly List<GameObject> hung = new List<GameObject>();

        [TearDown]
        public void TakeRopesAway()
        {
            foreach (var root in hung)
            {
                foreach (var filter in root.GetComponentsInChildren<MeshFilter>(true))
                    if (filter.sharedMesh != null && !AssetDatabase.Contains(filter.sharedMesh)) Object.DestroyImmediate(filter.sharedMesh);
                Object.DestroyImmediate(root);
            }
            hung.Clear();
        }

        IEnumerator WithRopes()
        {
            Tied();
            Export.Run(folders);
            for (var compiling = Compile("Hang a rope", a => rope = a.GetType("HangingRope")); compiling.MoveNext();) yield return null;
        }

        Dictionary<string, Hung> Hang(GameObject root)
        {
            if (!hung.Contains(root)) hung.Add(root);
            return ((IEnumerable)rope.GetMethod("Hang").Invoke(null, new object[] { root, 0.1f })).Cast<object>().Select(r => new Hung(r)).ToDictionary(r => r.Real.name);
        }

        Dictionary<string, Hung> Hang(string name) => Hang((GameObject)PrefabUtility.InstantiatePrefab(Load(Variant(name))));

        // Two posts that are 10 m apart, a taut cord between them, and a lamp in its middle.
        Hung Cord()
        {
            var root = new GameObject("two posts");
            var pieces = ScriptableObject.CreateInstance<PiecesOfOutput>();
            pieces.parts = new PartInPieces[0];
            pieces.ropes = new[] { new RopeOfOutput { id = "cord", path = "cord", width = 0.02f, line = new[] { new Vector3(0, 3, 0), new Vector3(5, 3, 0), new Vector3(10, 3, 0) }, metres = new[] { 0f, 5, 10 } } };
            var ties = new List<TieOfOutput>();
            foreach (var (name, along) in new[] { ("left", 0f), ("lamp", 5f), ("right", 10f) })
            {
                new GameObject(name).transform.SetParent(root.transform, false);
                root.transform.Find(name).localPosition = new Vector3(along, 3, 0);
                ties.Add(new TieOfOutput { id = name, path = name, role = "", ids = new[] { "cord" }, rope = "cord", along = along, other = new[] { new EndOfTie { ids = new[] { name }, path = name, rotation = Quaternion.identity } } });
            }
            pieces.ties = ties.ToArray();
            new GameObject("cord", typeof(MeshFilter), typeof(MeshRenderer)).transform.SetParent(root.transform, false);
            root.AddComponent<HasPieces>().pieces = pieces;
            return Hang(root)["cord"];
        }

        static void AreNear(Vector3 got, Vector3 expected, float far, string what) => Assert.That(Vector3.Distance(got, expected), Is.LessThan(far), what + ": " + got.ToString("F4") + " for " + expected.ToString("F4"));

        // The measures of docs/unity.md are of the same rule outside of Unity: 7 mm for the line, 9 mm for the cord.
        [UnityTest]
        public IEnumerator a_rope_hangs_as_it_was_drawn()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var (stay, street, line) = (Hang("mast")["stay"], Hang("street"), Hang("quay")["line"]);
            var rest = Drawn("mast", "stay");

            // The cord is looked at as far as the lamp: past it, it is drawn through a knot that only a rope pulls down.
            foreach (var (name, one, to) in new[] { ("mast", stay, stay.To), ("street", street["cord"], 3.0468f), ("quay", line, line.To) })
            {
                var made = Pieces(name).ropes[0];
                // Two that are tied to each other move together, when one of them is told the time: as a game, it is told to both.
                void Step(float seconds)
                {
                    foreach (var each in name == "street" ? street.Values.ToArray() : new[] { one }) each.Step(seconds);
                }
                for (var second = 0; second < 5; second++)
                {
                    Step(1);
                    for (var i = 0; i < made.line.Length && made.metres[i] <= to; i++)
                        AreNear(one.PlaceAt(made.metres[i]), one.Real.transform.TransformPoint(made.line[i]), 0.03f, name + ", after " + (second + 1) + " s, at " + made.metres[i] + " m");
                }
                Step(25);
                Assert.That(one.Sleeps, name + " does nothing once it is still");
            }
            stay.Draw(1);
            Assert.That(stay.Moved, Is.False);
            Assert.That(stay.Tube, Is.EqualTo(rest), "the mesh at rest is there as long as nothing moves");
        }

        // From the mesh of the model to the one of the sample, nothing is seen to change.
        [UnityTest]
        public IEnumerator the_tube_is_that_of_the_mesh_at_rest()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var stay = Hang("mast")["stay"];
            var rest = stay.Tube;
            const int sides = 12;
            stay.Set("sides", sides);
            var material = stay.Real.GetComponent<MeshRenderer>().sharedMaterial;

            // Cut before anything moves, so that both bits are where the rope was drawn.
            var end = stay.Cut(3);
            stay.Draw(1);
            end.Draw(1);

            void IsOnRest(Mesh tube, int ring, string what)
            {
                for (var s = 0; s <= sides; s++)
                {
                    var (corner, place, normal) = (tube.vertices[ring * (sides + 1) + s], tube.uv[ring * (sides + 1) + s], tube.normals[ring * (sides + 1) + s]);
                    Assert.That(Enumerable.Range(0, rest.vertexCount).Any(i => Vector3.Distance(rest.vertices[i], corner) < 1e-4f && Vector2.Distance(rest.uv[i], place) < 1e-3f && Vector3.Angle(rest.normals[i], normal) < 1),
                        what + ", corner " + s + ": " + corner.ToString("F4") + ", " + place.ToString("F4"));
                }
            }
            IsOnRest(stay.Tube, 0, "where it starts");
            IsOnRest(end.Tube, (end.Tube.vertexCount - 2 * sides) / (sides + 1) - 1, "where it ends");
            var volume = Volume(stay.Tube.vertices, stay.Tube.triangles) + Volume(end.Tube.vertices, end.Tube.triangles);
            Assert.That(volume, Is.EqualTo(Volume(rest.vertices, rest.triangles)).Within(0.1).Percent, "both bits are the whole rope");
            Assert.That(end.Real.GetComponent<MeshRenderer>().sharedMaterial, Is.EqualTo(material).And.Not.Null);
            Assert.That(AssetDatabase.Contains(rest), "the mesh of the model is still there");
        }

        [UnityTest]
        public IEnumerator a_rope_only_pulls()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var line = Hang("quay")["line"];
            var root = line.Real.transform.parent;
            var (boat, post) = (root.Find("boat"), root.Find("post"));
            // Towards the post, on the other side of X in Unity.
            boat.position += new Vector3(-2, 0, 0);
            var (one, other) = (boat.position, post.position);

            line.Step(5);

            AreNear(line.PlaceAt(0), root.Find("line_bow").position + new Vector3(-2, 0, 0), 1e-4f, "it is still on the bow");
            Assert.That((boat.position, post.position), Is.EqualTo((one, other)), "nothing is pushed away");
            Assert.That(Vector3.Distance(line.PlaceAt(0), line.PlaceAt(7)), Is.LessThan(4.5f), "its ends stay as near as they were put");
            Assert.That(line.Way(), Is.LessThan(7 * 1.01f), "and it is no longer");
            Assert.That(Enumerable.Range(0, 71).Min(i => line.PlaceAt(i / 10f).y), Is.LessThan(-1.5f), "it hangs lower");
        }

        [UnityTest]
        public IEnumerator a_rope_follows_what_it_is_tied_to()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var stay = Hang("mast")["stay"];
            var tie = Pieces("mast").ties[0].other[0];
            var pole = stay.Real.transform.parent.Find(tie.path);
            var rest = stay.Tube;

            // The mast leans towards the foot of its stay.
            for (var step = 0; step < 100; step++)
            {
                pole.localRotation = Quaternion.Euler(0, 0, Mathf.Min(step, 50) * 0.5f);
                stay.Step(0.02f);
                AreNear(stay.PlaceAt(0), pole.TransformPoint(tie.position), 1e-4f, "step " + step);
            }
            AreNear(stay.PlaceAt(stay.To), new Vector3(-3, 0, 0), 1e-4f, "what is held outside stays there");
            Assert.That(stay.Way(), Is.LessThan(stay.To * 1.01f), "it follows, and does not stretch");
            stay.Draw(1);
            Assert.That(stay.Moved);
            Assert.That(stay.Tube, Is.Not.EqualTo(rest).And.Not.Null, "its tube is in the place of the mesh at rest");
        }

        [UnityTest]
        public IEnumerator a_rope_that_is_let_go_of_falls_from_that_end()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var stay = Hang("mast")["stay"];
            stay.Set("ground", 0f);
            stay.Step(2);
            Assert.That(stay.Sleeps);

            stay.LetGo("stay_top");
            stay.Step(1);

            Assert.That(stay.PlaceAt(0).y, Is.LessThan(3), "it falls");
            stay.Step(19);
            for (var m = 0f; m < stay.To; m += 0.1f) Assert.That(stay.PlaceAt(m).y, Is.InRange(-0.0001f, 0.05f), "it lies on the ground, at " + m + " m");
            AreNear(stay.PlaceAt(stay.To), new Vector3(-3, 0, 0), 1e-4f, "its foot is still held");
            Assert.That(stay.Tied, Is.EqualTo(new[] { "stay_foot" }));

            // The two that are tied to each other: each is free of the other.
            var street = Hang("street");
            street["pull"].LetGo("knot");
            Assert.That(street["cord"].Tied, Is.EqualTo(new[] { "cord_left", "cord_middle", "cord_right" }));
            foreach (var one in street.Values) one.Step(1);
            Assert.That(street["pull"].PlaceAt(0).y, Is.LessThan(0));
            Assert.That(street["cord"].PlaceAt(4.5f).y, Is.GreaterThan(3.5f));
        }

        [UnityTest]
        public IEnumerator a_rope_that_is_cut_twice_keeps_its_metres()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var cord = Cord();

            var middle = cord.Cut(3);
            // Said in the metres of the rope as it was made.
            Assert.That(cord.Cut(7), Is.Null, "this bit has not that place any more");
            var end = middle.Cut(7);

            var bits = new[] { cord, middle, end };
            Assert.That(bits.Select(b => (b.From, b.To)), Is.EqualTo(new[] { (0f, 3f), (3f, 7f), (7f, 10f) }));
            Assert.That(bits.Select(b => string.Join(",", b.Tied)), Is.EqualTo(new[] { "left", "lamp", "right" }), "the lamp is on the middle one");
            foreach (var bit in bits)
            {
                bit.Step(5);
                Assert.That(bit.Way(), Is.EqualTo(bit.To - bit.From).Within(1).Percent);
                bit.Draw(1);
                // The volume of what is closed is the same from anywhere.
                var (corners, triangles) = (bit.Tube.vertices, bit.Tube.triangles);
                Assert.That(Volume(corners, triangles), Is.GreaterThan(0).And.EqualTo(Volume(corners.Select(c => c + new Vector3(1, 2, 3)).ToArray(), triangles)).Within(1).Percent, "its ends are closed");
            }
            AreNear(middle.PlaceAt(5), new Vector3(5, 3, 0), 1e-4f, "and still holds it");
            Assert.That(cord.PlaceAt(3).y, Is.LessThan(0.5f), "the first one hangs from its post");
        }

        [UnityTest]
        public IEnumerator a_body_is_held_by_a_joint_as_long_as_the_rope()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var cord = Hang("street")["cord"];
            var root = cord.Real.transform.parent;
            Assert.That(root.GetComponentsInChildren<Joint>(), Is.Empty, "no body, no joint");
            var lamp = root.Find("lamp").gameObject.AddComponent<Rigidbody>();

            cord.Tighten();

            var joints = lamp.GetComponents<ConfigurableJoint>();
            var along = Pieces("street").ties.Single(t => t.id == "cord_middle").along;
            Assert.That(joints.Select(j => j.linearLimit.limit).OrderBy(l => l), Is.EqualTo(new[] { along, 6.1f - along }).Within(1e-4f), "what there is of rope to each post");
            foreach (var joint in joints)
            {
                Assert.That(new[] { joint.xMotion, joint.yMotion, joint.zMotion }, Is.All.EqualTo(ConfigurableJointMotion.Limited), "it may come nearer");
                Assert.That(new[] { joint.angularXMotion, joint.angularYMotion, joint.angularZMotion }, Is.All.EqualTo(ConfigurableJointMotion.Free));
                AreNear(lamp.transform.TransformPoint(joint.anchor), root.Find("cord_middle").position, 1e-4f, "on the lamp");
                Assert.That(joint.connectedBody == null, "the posts are no bodies");
                Assert.That(joint.enableCollision);
            }
            var ends = new[] { root.Find("cord_left").position, root.Find("cord_right").position };
            foreach (var end in ends) Assert.That(joints.Any(j => Vector3.Distance(j.connectedAnchor, end) < 1e-4f), "to the post at " + end);

            cord.LetGo("cord_left");
            Assert.That(lamp.GetComponents<ConfigurableJoint>().Single().linearLimit.limit, Is.EqualTo(6.1f - along).Within(1e-4f), "one is left");

            // Between two bodies, from the whole of the boat to the post.
            var line = Hang("quay")["line"];
            var boat = line.Real.transform.parent.Find("boat").gameObject.AddComponent<Rigidbody>();
            var post = line.Real.transform.parent.Find("post").gameObject.AddComponent<Rigidbody>();
            line.Tighten();
            var mooring = boat.GetComponent<ConfigurableJoint>();
            Assert.That((mooring.connectedBody, mooring.linearLimit.limit), Is.EqualTo((post, 7f)));
            AreNear(post.transform.TransformPoint(mooring.connectedAnchor), line.Real.transform.parent.Find("line_ring").position, 1e-4f, "on the ring");
        }

        [UnityTest]
        public IEnumerator a_rope_moves_in_the_same_way_whatever_the_images()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var (one, other) = (Cord(), Cord());
            foreach (var cord in new[] { one, other })
            {
                cord.LetGo("right");
                cord.Draw(1);
            }

            for (var image = 0; image < 300; image++) one.Step(1 / 60f);
            for (var image = 0; image < 720; image++) other.Step(1 / 144f);

            for (var m = 0f; m <= 10; m += 0.5f) AreNear(one.PlaceAt(m), other.PlaceAt(m), 1e-5f, "at " + m + " m");
            // Its tube is made at the first image: the next ones change it in place.
            one.Step(0.02f);
            one.Draw(1);
            Assert.That(() =>
            {
                one.Step(0.02f);
                one.Draw(1);
            }, UnityEngine.TestTools.Constraints.ConstraintExtensions.AllocatingGCMemory(Is.Not), "nothing is left for the collector");
        }

        // One of the two moves both, and a game cannot know which.
        [UnityTest]
        public IEnumerator a_rope_goes_on_when_the_one_it_is_tied_to_is_disabled()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            foreach (var (off, on, knot) in new[] { ("cord", "pull", 0f), ("pull", "cord", 4.5600915f) })
            {
                var street = Hang("street");
                var root = street[off].Real.transform.parent;
                // By its component, then by its object.
                void Enable(bool yes)
                {
                    if (off == "cord") ((Behaviour)street[off].Real).enabled = yes;
                    else street[off].Real.gameObject.SetActive(yes);
                }
                foreach (var one in street.Values) one.Step(40);
                Assert.That(street[on].Sleeps);
                var rest = street[on].PlaceAt(knot);

                Enable(false);
                root.position += Vector3.forward;
                street[on].Step(0.2f);

                Assert.That(street[on].Sleeps, Is.False, on + " moves without " + off);
                Enable(true);
                foreach (var one in street.Values) one.Step(0.02f);
                Assert.That(street[on].Sleeps, Is.False, off + " slept when it was disabled, and does not stop " + on);
                foreach (var one in street.Values) one.Step(20);
                AreNear(street[on].PlaceAt(knot), rest + Vector3.forward, 0.05f, on + " is with its instance");
            }
        }

        static List<string> WarningsOf(Action does)
        {
            var said = new List<string>();
            void Hear(string text, string from, LogType type)
            {
                if (type == LogType.Warning) said.Add(text);
            }
            Application.logMessageReceived += Hear;
            try
            {
                does();
            }
            finally
            {
                Application.logMessageReceived -= Hear;
            }
            return said;
        }

        [UnityTest]
        public IEnumerator an_object_that_is_gone_is_passed_over_and_the_others_hang()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            foreach (var (name, hangs, tied) in new[]
            {
                ("lamp", new[] { "cord", "pull" }, new[] { "cord_left", "knot", "cord_right" }),
                ("pull", new[] { "cord" }, new[] { "cord_left", "cord_middle", "cord_right" }),
            })
            {
                var root = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("street")));
                root.transform.Find(name).name = "renamed";
                Dictionary<string, Hung> street = null;

                var said = WarningsOf(() => street = Hang(root));

                Assert.That(said.Count, Is.EqualTo(1), string.Join("\n", said));
                Assert.That(said[0], Does.Contain("\"" + name + "\" is not there"));
                Assert.That(street.Keys, Is.EquivalentTo(hangs));
                Assert.That(street["cord"].Tied, Is.EqualTo(tied));
                foreach (var one in street.Values)
                {
                    one.Step(1);
                    one.Draw(1);
                }
            }
        }

        [UnityTest]
        public IEnumerator a_rope_does_not_hang_before_it_has_a_size()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var root = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("mast")));
            root.transform.localScale = Vector3.zero;
            Dictionary<string, Hung> mast = null;

            var said = WarningsOf(() => mast = Hang(root));

            Assert.That(mast, Is.Empty);
            Assert.That(said.Count, Is.EqualTo(1), string.Join("\n", said));
            Assert.That(said[0], Does.Contain("\"stay\" has a size of 0"));
            root.transform.localScale = Vector3.one;
            Assert.That(WarningsOf(() => mast = Hang(root)), Is.Empty);
            mast["stay"].Step(1);
            AreNear(mast["stay"].PlaceAt(0), root.transform.Find("stay_top").position, 1e-4f, "it hangs once it has one");
        }

        // In 32 bits, half the last digit of a place at 1 km is as much as the fall of a part of a step.
        [UnityTest]
        public IEnumerator a_rope_that_is_carried_far_still_falls_and_sleeps()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var cord = Cord();
            for (var step = 0; step < 120; step++)
            {
                cord.Real.transform.parent.position += 25 * Vector3.up;
                cord.Step(0.02f);
            }
            // Once it hangs there as it did: it was carried at more than 1,000 m/s.
            cord.Step(10);
            var end = cord.PlaceAt(10).y;
            Assert.That(end, Is.EqualTo(3003f).Within(0.01f));

            cord.LetGo("right");
            cord.Step(1);

            Assert.That(end - cord.PlaceAt(10).y, Is.GreaterThan(3), "it falls as it would from where it was hung");

            // By the rule outside of Unity, it sleeps after 29 s, and never does when its places are counted from where it was.
            var line = Hang("quay")["line"];
            line.Real.transform.parent.position += 5000 * Vector3.right;
            line.Step(60);
            Assert.That(line.Sleeps, "it is still once it is there");
        }

        [UnityTest]
        public IEnumerator a_rope_that_sleeps_wakes_when_its_tie_moves()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var stay = Hang("mast")["stay"];
            var tie = Pieces("mast").ties[0].other[0];
            var pole = stay.Real.transform.parent.Find(tie.path);
            stay.Step(2);
            Assert.That(stay.Sleeps);

            pole.localRotation = Quaternion.Euler(0, 0, 5);
            stay.Step(0.02f);

            Assert.That(stay.Sleeps, Is.False);
            AreNear(stay.PlaceAt(0), pole.TransformPoint(tie.position), 1e-4f, "it is on the pole");
        }

        [UnityTest]
        public IEnumerator a_rope_hangs_in_an_instance_that_is_moved_turned_and_scaled()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var root = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("quay")));
            root.transform.SetPositionAndRotation(new Vector3(3, 1, -2), Quaternion.Euler(0, 90, 0));
            root.transform.localScale = 2 * Vector3.one;
            var made = Pieces("quay").ropes[0];

            var line = Hang(root)["line"];
            line.Step(5);
            line.Draw(1);

            var at = line.Real.transform;
            for (var i = 0; i < made.line.Length; i++) AreNear(line.PlaceAt(made.metres[i]), at.TransformPoint(made.line[i]), 0.06f, "at " + made.metres[i] + " m");
            Assert.That(line.Way(), Is.EqualTo(14f).Within(1).Percent, "its metres have the size of the instance");
            Assert.That(line.Moved);
            // A ring for each point, whose first corner is there twice, then the two discs.
            const int sides = 8;
            var corners = line.Tube.vertices;
            foreach (var (first, end) in new[] { (0, 0f), (corners.Length - 2 * sides - (sides + 1), 7f) })
                for (var s = 0; s <= sides; s++)
                    Assert.That(Vector3.Distance(corners[first + s], at.InverseTransformPoint(line.PlaceAt(end))), Is.EqualTo(made.width / 2).Within(1e-4f), "the tube is around the rope at " + end + " m");
            var boat = root.transform.Find("boat").gameObject.AddComponent<Rigidbody>();
            line.Tighten();
            Assert.That(boat.GetComponent<ConfigurableJoint>().linearLimit.limit, Is.EqualTo(14f).Within(1e-4f), "and so has its joint");
        }

        [UnityTest]
        public IEnumerator a_rope_falls_from_what_is_destroyed()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            var cord = Cord();

            Object.DestroyImmediate(cord.Real.transform.parent.Find("left").gameObject);
            cord.Step(1);

            Assert.That(cord.Tied, Is.EqualTo(new[] { "lamp", "right" }));
            Assert.That(cord.PlaceAt(0).y, Is.LessThan(1), "it falls from that end");
            AreNear(cord.PlaceAt(5), new Vector3(5, 3, 0), 1e-4f, "the lamp still holds it");
        }

        // That it then falls is for the physics: to be seen in play.
        [UnityTest]
        public IEnumerator a_body_that_sleeps_is_awake_once_its_rope_lets_go()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            foreach (var isCut in new[] { false, true })
            {
                var cord = Hang("street")["cord"];
                var lamp = cord.Real.transform.parent.Find("lamp").gameObject.AddComponent<Rigidbody>();
                cord.LetGo("cord_left");
                lamp.Sleep();
                Assert.That(lamp.IsSleeping(), "the lamp is still");

                if (isCut) cord.Cut(5);
                else cord.LetGo("cord_right");

                Assert.That(lamp.GetComponents<Joint>(), Is.Empty);
                Assert.That(lamp.IsSleeping(), Is.False, isCut ? "the cord is cut" : "the cord is let go of");
            }

            var line = Hang("quay")["line"];
            var bodies = new[] { "boat", "post" }.Select(name => line.Real.transform.parent.Find(name).gameObject.AddComponent<Rigidbody>()).ToArray();
            line.Tighten();
            foreach (var body in bodies) body.Sleep();
            line.LetGo("line_bow");
            Assert.That(bodies.Select(body => body.IsSleeping()), Is.All.False, "both ends are awake");
        }

        [UnityTest]
        public IEnumerator a_bit_that_is_cut_is_where_its_rope_is_and_drawn_as_it()
        {
            for (var making = WithRopes(); making.MoveNext();) yield return null;
            // A rope that is the root of its output, in a scene that is not the active one.
            var root = new GameObject("cord", typeof(MeshFilter), typeof(MeshRenderer)) { layer = 4 };
            var pieces = ScriptableObject.CreateInstance<PiecesOfOutput>();
            pieces.ropes = new[] { new RopeOfOutput { id = "", path = "", width = 0.02f, line = new[] { new Vector3(0, 3, 0), new Vector3(10, 3, 0) }, metres = new[] { 0f, 10 } } };
            root.AddComponent<HasPieces>().pieces = pieces;
            var drawn = root.GetComponent<MeshRenderer>();
            drawn.shadowCastingMode = UnityEngine.Rendering.ShadowCastingMode.Off;
            drawn.receiveShadows = false;
            drawn.renderingLayerMask = 2;
            var scene = EditorSceneManager.NewPreviewScene();
            try
            {
                SceneManager.MoveGameObjectToScene(root, scene);

                var bit = Hang(root)["cord"].Cut(4).Real.gameObject;
                hung.Add(bit);

                Assert.That(bit.scene == scene, "it goes with the scene of its rope");
                Assert.That(bit.layer, Is.EqualTo(4));
                var renderer = bit.GetComponent<MeshRenderer>();
                Assert.That((renderer.shadowCastingMode, renderer.receiveShadows, renderer.renderingLayerMask), Is.EqualTo((UnityEngine.Rendering.ShadowCastingMode.Off, false, 2u)));
            }
            finally
            {
                // Before their scene, which would leave their meshes.
                TakeRopesAway();
                EditorSceneManager.ClosePreviewScene(scene);
            }
        }
#else
        // For a project of tests without that package.
        [Test]
        public void ropes_without_their_package_are_said()
        {
            Tied();

            var said = Export.Check(folders);

            Assert.That(said.Stops, Is.Empty);
            Assert.That(said.Said.Count, Is.EqualTo(1), string.Join("\n", said.Said));
            Assert.That(said.Said[0], Does.Contain("3 outputs have ropes").And.Contain("com.kassets.unity.pieces"));
        }
#endif
    }
}
