// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using NUnit.Framework;
using UnityEditor;
using UnityEngine;
using UnityEngine.TestTools;

namespace Kassets.Tests
{
    // The pieces of what breaks, on a build that Kassets makes (Data~/broken): a yard with a round column, a bench, steps
    // that cannot be broken and a floor of no matter, then a wall, and the same one in a mirror. In a project that
    // has not the package com.kassets.unity.pieces, there is one test, which says so.
    public sealed partial class ExportTests
    {
        // The second build is the same yard, whose column does not break any more, and whose bench is longer.
        void Broken(string which = "build")
        {
            var from = Path.Combine(Data, "broken", which);
            Assume.That(Directory.Exists(from), from + " is not there: KA=<kassets> Data~/make.sh broken makes it");
            Directory.Delete(build, true);
            Copy(from, build);
        }

        // The build as it is without the module: no output has pieces any more.
        void WithoutPieces()
        {
            foreach (var file in new[] { "yard", "parts.wall", "parts-wall-mirrored-8c78c76c31" }) WithoutPieces("outputs/" + file + ".json");
        }

        void WithoutPieces(string file)
        {
            MattersAlone(file);
            Edit(file, t => Regex.Replace(t, "\"matter\":\\s*\"[^\"]*\",\\s*", ""));
        }

        // Its script says what its parts are made of, and has none of them break.
        void MattersAlone(string file) => Edit(file, t => Regex.Replace(t, "\"pieces\":\\s*\\{[^{}]*\\},\\s*", ""));

#if KASSETS_PIECES
        static bool HoldsPieces => true;

        static string Asset(string name) => Root + "/Kassets/Pieces/" + name + ".asset";

        static PiecesOfOutput Pieces(string name) => AssetDatabase.LoadAssetAtPath<PiecesOfOutput>(Asset(name));

        // Each part that breaks, with its object in the variant of its output.
        IEnumerable<(string Name, PartInPieces Part, GameObject Object)> Parts() =>
            from name in new[] { "yard", "wall", "wall, mirrored" }
            from part in Pieces(name).parts
            select (name + "/" + part.path, part, Load(Variant(name)).transform.Find(part.path).gameObject);

        // As a game makes it (docs/pieces.md): what is between two of them is left out.
        static Mesh Together(PartInPieces part, ICollection<int> pieces)
        {
            var (points, normals, places, triangles) = (new List<Vector3>(), new List<Vector3>(), new List<Vector2>(), new List<int>());
            foreach (var number in pieces)
            {
                var rows = part.pieces[number].runs;
                foreach (var run in part.runs.Skip(rows.first).Take(rows.count))
                {
                    if (run.contact >= 0 && pieces.Contains(part.contacts[run.contact].first) && pieces.Contains(part.contacts[run.contact].second)) continue;
                    var before = points.Count;
                    points.AddRange(part.points.Skip(run.points.first).Take(run.points.count));
                    normals.AddRange(part.normals.Skip(run.points.first).Take(run.points.count));
                    places.AddRange(part.places.Skip(run.points.first).Take(run.points.count));
                    triangles.AddRange(part.triangles.Skip(3 * run.triangles.first).Take(3 * run.triangles.count).Select(corner => before + corner));
                }
            }
            var mesh = new Mesh { indexFormat = UnityEngine.Rendering.IndexFormat.UInt32 };
            mesh.SetVertices(points);
            mesh.SetNormals(normals);
            mesh.SetUVs(0, places);
            mesh.SetTriangles(triangles, 0);
            return mesh;
        }

        static int[] All(PartInPieces part) => Enumerable.Range(0, part.pieces.Length).ToArray();

        // Above 0 when the triangles look outside.
        static double Volume(Vector3[] points, int[] triangles)
        {
            var volume = 0.0;
            for (var t = 0; t < triangles.Length; t += 3) volume += Vector3.Dot(points[triangles[t]], Vector3.Cross(points[triangles[t + 1]], points[triangles[t + 2]])) / 6.0;
            return volume;
        }

        static double Area(Vector3[] points, int[] triangles)
        {
            var area = 0.0;
            for (var t = 0; t < triangles.Length; t += 3) area += Vector3.Cross(points[triangles[t + 1]] - points[triangles[t]], points[triangles[t + 2]] - points[triangles[t]]).magnitude / 2.0;
            return area;
        }

        [Test]
        public void an_output_with_pieces_has_an_asset_that_its_base_names()
        {
            Broken();

            Export.Run(folders);

            foreach (var (name, id, parts) in new[]
            {
                ("yard", "yard", new[] { "bench", "post/column" }),
                ("wall", "parts/wall", new[] { "body" }),
                ("wall, mirrored", "parts/wall~mirrored", new[] { "body" }),
            })
            {
                var asset = Pieces(name);
                Assert.That(asset, Is.Not.Null, "the asset of the " + name);
                Assert.That(AssetDatabase.AssetPathToGUID(Asset(name)), Is.EqualTo(Ids.Guid("pieces", id)), "its guid is derived");
                var has = Load(Base(name)).GetComponent<HasPieces>();
                Assert.That(has.pieces, Is.EqualTo(asset), "the base of the " + name + " names it");
                Assert.That(Local(has), Is.EqualTo(Ids.FileId("base\n" + id, "", typeof(HasPieces).FullName)), "the fileID of its component is derived");
                Assert.That(Load(Variant(name)).GetComponent<HasPieces>().pieces, Is.EqualTo(asset), "and so does its variant");
                Assert.That(asset.parts.Select(p => p.id), Is.EquivalentTo(parts), "neither the floor nor the steps");
                foreach (var part in asset.parts)
                {
                    Assert.That(Load(Variant(name)).transform.Find(part.path).GetComponent<MeshFilter>(), Is.Not.Null, part.id + " is found by its path");
                    Assert.That(part.matter, Is.EqualTo("concrete"), part.id);
                    Assert.That(part.madeFrom, Does.Match("^[0-9a-f]{64}$"), part.id);
                }
            }
        }

        static string[] Matters(string name) => Pieces(name).matters.Select(m => m.id + " | " + m.path + " | " + m.matter).ToArray();

        // The steps are of concrete, and Kassets could not break them. The floor is of no matter.
        [Test]
        public void the_matter_of_a_part_that_does_not_break_is_in_unity()
        {
            Broken();
            Export.Run(folders);
            Assert.That(Matters("yard"), Is.EqualTo(new[] { "post/column | post/column | concrete", "bench | bench | concrete", "steps | steps | concrete" }), "in the order of the build");
            Assert.That(Pieces("yard").parts.Select(p => p.id), Has.None.EqualTo("steps"));
            Assert.That(Matters("wall"), Is.EqualTo(new[] { "body | body | concrete" }), "what is placed says its own");

            // The root, and a part that draws nothing itself. The steps have another name, and the same id.
            Edit(YardFile, t => t.Replace("\"name\":\"yard\",\"label\":null,\"kind\":\"part\",", "\"name\":\"yard\",\"label\":null,\"kind\":\"part\",\"matter\":\"earth\",")
                .Replace("\"name\":\"post\",\"label\":null,\"kind\":\"part\",", "\"name\":\"post\",\"label\":null,\"kind\":\"part\",\"matter\":\"timber\",")
                .Replace("\"name\":\"steps\"", "\"name\":\"stairs\""));
            Assert.That(Export.Run(folders).Written, Does.Contain(Asset("yard")));

            Assert.That(Matters("yard"), Is.EqualTo(new[]
            {
                " |  | earth", "post | post | timber", "post/column | post/column | concrete", "bench | bench | concrete", "steps | stairs | concrete",
            }));
            foreach (var part in Pieces("yard").matters.Where(m => m.path.Length > 0)) Assert.That(Load(Variant("yard")).transform.Find(part.path), Is.Not.Null, part.id + " is found by its path");
        }

        [Test]
        public void a_model_with_a_matter_alone_has_it_in_unity()
        {
            Broken();
            MattersAlone("outputs/parts.wall.json");

            Export.Run(folders);

            Assert.That(Pieces("wall"), Is.Not.Null, "it has its file");
            Assert.That(AssetDatabase.AssetPathToGUID(Asset("wall")), Is.EqualTo(Ids.Guid("pieces", "parts/wall")), "its guid is derived");
            Assert.That(Load(Base("wall")).GetComponent<HasPieces>().pieces, Is.EqualTo(Pieces("wall")), "its base names it");
            Assert.That(Load(Variant("wall")).GetComponent<HasPieces>().pieces, Is.EqualTo(Pieces("wall")), "and so does its variant");
            Assert.That(Pieces("wall").parts, Is.Empty);
            Assert.That(Matters("wall"), Is.EqualTo(new[] { "body | body | concrete" }));
            var files = Files();
            Assert.That(Export.Run(folders).Written, Is.Empty);
            NothingWritten(files);
        }

        // The build of a project that turns the module off says no matter.
        [Test]
        public void a_project_with_destruction_false_has_no_matter_in_unity()
        {
            Broken();
            WithoutPieces();
            Edit("index.json", t => t.Replace("\"version\": 1,", "\"version\": 1, \"left_out\": { \"destruction\": [\"yard\", \"parts/wall\", \"parts/wall~mirrored\"] },"));

            Export.Run(folders);

            foreach (var name in new[] { "yard", "wall", "wall, mirrored" }) Assert.That(Load(Base(name)).GetComponent<HasPieces>(), Is.Null, name);
            Assert.That(Files().Keys, Has.None.Contain("/Pieces"), "no folder of pieces");
        }

        [Test]
        public void pieces_that_go_leave_the_matter_of_their_part()
        {
            Broken();
            Export.Run(folders);
            var has = Bytes(Base("wall"));
            MattersAlone("outputs/parts.wall.json");

            var going = Export.Check(folders).Going;
            Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
            Assert.That(going[0], Does.Contain("the pieces of the part \"body\"").And.Contain("does not break it any more"));
            Export.Run(folders, question => true);

            Assert.That(Bytes(Base("wall")), Is.EqualTo(has), "the base names the same file");
            Assert.That(Pieces("wall").parts, Is.Empty);
            Assert.That(Matters("wall"), Is.EqualTo(new[] { "body | body | concrete" }));
        }

        [Test]
        public void a_matter_does_not_go_in_silence()
        {
            Broken();
            Export.Run(folders);
            Edit(YardFile, t => t.Replace("\"name\":\"steps\",\"label\":null,\"kind\":\"part\",\"matter\":\"concrete\",", "\"name\":\"steps\",\"label\":null,\"kind\":\"part\","));
            var files = Files();

            var going = Export.Check(folders).Going;
            Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
            Assert.That(going[0], Does.Contain(Base("yard")).And.Contain("the matter of the part \"steps\""));
            Assert.Throws<Build.Error>(() => Export.Run(folders, question => false));
            NothingWritten(files);

            Export.Run(folders, question => true);
            Assert.That(Pieces("yard").matters.Select(m => m.id), Is.EqualTo(new[] { "post/column", "bench" }));
            Assert.That(Export.Check(folders).Going, Is.Empty, "it is asked once");
        }

        [Test]
        public void the_variant_is_not_written_for_the_pieces()
        {
            Broken();
            WithoutPieces();
            Export.Run(folders);
            Assert.That(Load(Base("wall")).GetComponent<HasPieces>(), Is.Null);
            var variants = new[] { "yard", "wall", "wall, mirrored" }.Select(Variant).SelectMany(p => new[] { p, p + ".meta" }).ToDictionary(p => p, Bytes);
            Broken();

            var written = Export.Run(folders).Written;

            Assert.That(written, Does.Contain(Base("wall")).And.Contain(Asset("wall")));
            Assert.That(written.Where(p => p.StartsWith(Root + "/Prefabs")), Is.Empty);
            foreach (var pair in variants) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), pair.Key);
            Assert.That(Load(Variant("wall")).GetComponent<HasPieces>(), Is.Not.Null, "it shows what its base has");
        }

        [Test]
        public void the_pieces_together_are_the_intact_mesh()
        {
            Broken();
            Export.Run(folders);

            foreach (var (name, part, go) in Parts())
            {
                var intact = go.GetComponent<MeshFilter>().sharedMesh;
                var mesh = Together(part, All(part));
                try
                {
                    Assert.That(Vector3.Distance(mesh.bounds.min, intact.bounds.min), Is.LessThan(1e-4f), name + ", where it begins");
                    Assert.That(Vector3.Distance(mesh.bounds.max, intact.bounds.max), Is.LessThan(1e-4f), name + ", where it ends");
                    var volume = Volume(intact.vertices, intact.triangles);
                    Assert.That(volume, Is.GreaterThan(0), name + ", the intact mesh looks outside");
                    Assert.That(Volume(mesh.vertices, mesh.triangles), Is.EqualTo(volume).Within(1e-4), name + ", its volume, and the side of its triangles");
                    Assert.That(part.pieces.Sum(p => (double)p.volume), Is.EqualTo(volume).Within(1e-4), name + ", the volumes of the pieces");
                    // What is too thin to be a contact is in the mesh, and nobody sees it.
                    var outside = part.runs.Where(r => r.contact == -1).Sum(r =>
                        Area(part.points.Skip(r.points.first).Take(r.points.count).ToArray(), part.triangles.Skip(3 * r.triangles.first).Take(3 * r.triangles.count).ToArray()));
                    Assert.That(outside, Is.EqualTo(Area(intact.vertices, intact.triangles)).Within(1e-3), name + ", the area of its outside");
                    foreach (var run in part.runs)
                        for (var t = run.triangles.first; t < run.triangles.first + run.triangles.count; t++)
                        {
                            var corners = Enumerable.Range(0, 3).Select(i => run.points.first + part.triangles[3 * t + i]).ToArray();
                            var way = Vector3.Cross(part.points[corners[1]] - part.points[corners[0]], part.points[corners[2]] - part.points[corners[0]]);
                            Assert.That(Vector3.Dot(way, corners.Aggregate(Vector3.zero, (sum, c) => sum + part.normals[c])), Is.GreaterThanOrEqualTo(0), name + ", a triangle and its normals have one side");
                        }
                }
                finally
                {
                    Object.DestroyImmediate(mesh);
                }
            }
        }

        [Test]
        public void an_envelope_makes_a_convex_collider()
        {
            Broken();
            Export.Run(folders);
            var said = new List<string>();
            void Hear(string message, string stack, LogType type) => said.Add(message);
            Application.logMessageReceived += Hear;
            try
            {
                foreach (var (name, part, _) in Parts())
                    foreach (var piece in part.pieces)
                    {
                        Assert.That(piece.envelopeTriangles.count, Is.InRange(4, 255), name);
                        var mesh = new Mesh
                        {
                            vertices = part.envelopePoints.Skip(piece.envelopePoints.first).Take(piece.envelopePoints.count).ToArray(),
                            triangles = part.envelopeTriangles.Skip(3 * piece.envelopeTriangles.first).Take(3 * piece.envelopeTriangles.count).ToArray(),
                        };
                        var go = new GameObject("piece");
                        try
                        {
                            Assert.That(Volume(mesh.vertices, mesh.triangles), Is.GreaterThan(0), name + ": the form looks outside");
                            var collider = go.AddComponent<MeshCollider>();
                            collider.convex = true;
                            collider.sharedMesh = mesh;
                            Assert.That(collider.bounds.size.magnitude, Is.GreaterThan(0), name + ": Unity made it");
                        }
                        finally
                        {
                            Object.DestroyImmediate(go);
                            Object.DestroyImmediate(mesh);
                        }
                    }
            }
            finally
            {
                Application.logMessageReceived -= Hear;
            }
            Assert.That(said, Is.Empty, "Unity makes each of them without a word");
        }

        // What a piece wears, as a game finds it.
        static Material Worn(PartInPieces part, int material, MeshRenderer renderer) =>
            part.ranks[material] < 0 ? part.materials[material] : renderer.sharedMaterials[part.ranks[material]];

        [Test]
        public void the_material_of_the_inside_is_on_no_renderer()
        {
            Broken();
            Export.Run(folders);
            var raw = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/raw.mat");
            Assert.That(raw, Is.Not.Null, "the material of the inside");

            foreach (var name in new[] { "yard", "wall", "wall, mirrored" })
                Assert.That(Load(Variant(name)).GetComponentsInChildren<MeshRenderer>(true).SelectMany(r => r.sharedMaterials), Has.None.EqualTo(raw), name);
            foreach (var (name, part, go) in Parts())
            {
                var renderer = go.GetComponent<MeshRenderer>();
                foreach (var run in part.runs)
                    Assert.That(Worn(part, run.material, renderer), Is.EqualTo(run.contact == -1 ? renderer.sharedMaterial : raw), name);
                // The asset holds no other: what is on the outside is a rank.
                Assert.That(part.materials.Where(m => m != null), Is.EqualTo(new[] { raw }), name);
            }
        }

        [Test]
        public void a_material_put_on_a_variant_is_on_its_pieces()
        {
            Broken();
            Export.Run(folders);
            var stone = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/stone.mat");
            OnVariant("wall", v => v.transform.Find("body").GetComponent<MeshRenderer>().sharedMaterial = stone);

            var part = Pieces("wall").parts.Single();
            var renderer = Load(Variant("wall")).transform.Find("body").GetComponent<MeshRenderer>();
            foreach (var run in part.runs.Where(r => r.contact == -1)) Assert.That(Worn(part, run.material, renderer), Is.EqualTo(stone));
        }

        [Test]
        public void the_same_build_with_pieces_writes_nothing()
        {
            Broken();
            Export.Run(folders);
            var files = Files();
            var times = files.Keys.ToDictionary(f => f, f => File.GetLastWriteTimeUtc(f));

            Assert.That(Export.Run(folders).Written, Is.Empty);

            NothingWritten(files);
            foreach (var pair in times) Assert.That(File.GetLastWriteTimeUtc(pair.Key), Is.EqualTo(pair.Value), pair.Key);
        }

        [Test]
        public void the_pieces_are_the_same_in_two_clones()
        {
            Broken();
            Export.Run(folders);
            var first = Files();
            Assert.That(first.Keys, Has.Some.EqualTo(Asset("yard")));
            AssetDatabase.SaveAssets();
            NothingWritten(first);

            AssetDatabase.DeleteAsset(Root);
            Export.Run(folders);

            NothingWritten(first);
        }

        // A clone that had the build of before, and one that never had: an asset is written whole each time.
        [Test]
        public void pieces_that_change_are_as_in_a_first_export()
        {
            Broken("second/build");
            Export.Run(folders);
            var wanted = Files().Where(p => p.Key.StartsWith(Asset("yard"))).ToDictionary(p => p.Key, p => p.Value);
            AssetDatabase.DeleteAsset(Root);
            Broken();
            Export.Run(folders);
            Broken("second/build");

            var written = Export.Run(folders, question => true).Written;

            Assert.That(written, Does.Contain(Asset("yard")).And.Not.Contain(Asset("wall")));
            foreach (var pair in wanted) Assert.That(Bytes(pair.Key), Is.EqualTo(pair.Value), pair.Key);
        }

        [Test]
        public void an_export_that_fails_after_the_pieces_is_put_back()
        {
            foreach (var second in new[] { false, true })
            {
                Broken(second ? "second/build" : "build");
                var files = Files();
                var asset = second ? Bytes(Asset("yard")) : null;
                var stopped = false;
                Journal.Hook = _ =>
                {
                    if (stopped || !File.Exists(Asset("yard")) || second && Bytes(Asset("yard")).SequenceEqual(asset)) return;
                    stopped = true;
                    throw new IOException("the disk is full");
                };

                Assert.Throws<IOException>(() => Export.Run(folders, question => true));
                Journal.Hook = null;

                NothingWritten(files);
                Assert.That(Directory.Exists(Journal.Folder), Is.False, "the journal");
                if (second) Assert.That(Pieces("yard").parts.Select(p => p.id), Has.Some.EqualTo("post/column"), "Unity has read it again");
                else Export.Run(folders);
            }
        }

        // The three reasons that the build gives: what the project chose, what Kassets could not do, what the script says.
        [Test]
        public void what_an_engine_has_is_not_taken_away_in_silence()
        {
            foreach (var why in new[] { "destruction = false", "could not break it", "does not break it any more" })
            {
                AssetDatabase.DeleteAsset(Root);
                Broken();
                Export.Run(folders);
                var variant = Bytes(Variant("wall"));
                var asset = Bytes(Asset("wall"));
                WithoutPieces("outputs/parts.wall.json");
                if (why == "destruction = false") Edit("index.json", t => t.Replace("\"version\": 1,", "\"version\": 1, \"left_out\": { \"destruction\": [\"parts/wall\"] },"));
                if (why == "could not break it") Edit("outputs/parts.wall.json", t => t.Replace("\"nodes\": [", "\"not_broken\": [\"body\"],\n  \"nodes\": ["));
                var files = Files();

                var found = Export.Check(folders);
                Assert.That(found.Stops, Is.Empty, why);
                Assert.That(found.Asked, Is.Empty, why + ": nothing that the project added is concerned");
                Assert.That(found.Going.Count, Is.EqualTo(1), why);
                Assert.That(found.Going[0], Does.Contain(Base("wall")).And.Contain(why));
                Assert.That(found.Code, Is.EqualTo(3), why);
                string asked = null;
                Assert.Throws<Build.Error>(() => Export.Run(folders, question => { asked = question; return false; }));
                Assert.That(asked, Does.Contain(found.Going[0]).And.Not.Contain("does not follow"));
                // Without a window nobody answers. With one, it would be a dialog.
                if (Application.isBatchMode) Assert.That(Assert.Throws<Build.Error>(() => Export.Run(folders)).Message, Does.Contain("-kassetsYes"));
                NothingWritten(files);

                LogAssert.Expect(LogType.Warning, Said(Asset("wall"), "This file stays"));
                Export.Run(folders, question => true);

                Assert.That(Load(Base("wall")).GetComponent<HasPieces>(), Is.Null, why);
                Assert.That(Bytes(Asset("wall")), Is.EqualTo(asset), why + ": the asset stays");
                Assert.That(Bytes(Variant("wall")), Is.EqualTo(variant), why + ": the variant is not written");
                Assert.That(Load(Base("yard")).GetComponent<HasPieces>(), Is.Not.Null, "the other outputs keep theirs");
                Assert.That(Export.Run(folders, question => throw new AssertionException("asked once only: " + question)).Written, Is.Empty);
            }
        }

        [Test]
        public void what_refers_to_pieces_that_go_stops()
        {
            Broken();
            Export.Run(folders);
            Hold(Load(Variant("wall")).GetComponent<HasPieces>());
            WithoutPieces("outputs/parts.wall.json");
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders, question => true));

            Assert.That(Said(Root + "/holder.asset", "the HasPieces of wall", Base("wall")).IsMatch(e.Message), e.Message);
            NothingWritten(files);
        }

        [Test]
        public void a_part_that_has_no_pieces_any_more_is_asked()
        {
            Broken();
            Export.Run(folders);
            Broken("second/build");
            var files = Files();
            string asked = null;

            Assert.Throws<Build.Error>(() => Export.Run(folders, question => { asked = question; return false; }));

            Assert.That(asked, Does.Contain(Base("yard")).And.Contain("post/column").And.Contain("does not break it any more").And.Not.Contain("bench"));
            NothingWritten(files);
            Export.Run(folders, question => true);
            Assert.That(Pieces("yard").parts.Select(p => p.id), Is.EqualTo(new[] { "bench" }));
        }

        [Test]
        public void pieces_made_from_another_shape_are_said()
        {
            Broken();
            Export.Run(folders);
            Broken("second/build");

            var said = Export.Check(folders).Said;

            Assert.That(said.Count, Is.EqualTo(1), string.Join("\n", said));
            Assert.That(said[0], Does.Contain(Base("yard")).And.Contain("bench").And.Contain("other pieces now"));
        }

        [Test]
        public void a_file_of_pieces_that_is_wrong_writes_nothing()
        {
            Broken();
            File.WriteAllText(Path.Combine(build, "pieces", "yard.pieces"), "no pieces");

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain("yard.pieces").And.Contain("KAPC"));
            Assert.That(Files(), Is.Empty, "it is found before the first write");
        }

        [Test]
        public void a_lost_base_keeps_what_refers_to_its_pieces()
        {
            Broken();
            Export.Run(folders);
            var holder = Hold(Load(Base("wall")).GetComponent<HasPieces>());
            var id = Local(holder.target);
            // Unity says of each prefab that holds the wall that its base is not there.
            LogAssert.ignoreFailingMessages = true;
            Assert.That(AssetDatabase.DeleteAsset(Base("wall")), "the base is taken away");

            Export.Run(folders);
            LogAssert.ignoreFailingMessages = false;

            var has = Load(Base("wall")).GetComponent<HasPieces>();
            Assert.That(Local(has), Is.EqualTo(id));
            Assert.That(has.pieces, Is.EqualTo(Pieces("wall")));
        }

        // A letter changed is seen as a byte that Git took out is, and Unity still reads the file.
        [Test]
        public void pieces_that_git_damaged_say_the_line_to_write()
        {
            Broken();
            Export.Run(folders);
            var latin = Encoding.GetEncoding("ISO-8859-1");
            File.WriteAllBytes(Asset("wall"), latin.GetBytes(latin.GetString(Bytes(Asset("wall"))).Replace("concrete", "concretE")));
            var files = Files();

            var e = Assert.Throws<Build.Error>(() => Export.Run(folders));

            Assert.That(e.Message, Does.Contain(Asset("wall") + ": it was changed since").And.Contain(".gitattributes").And.Contain(" " + Root + "/Kassets/Pieces/*.asset -text -merge").And.Not.Contain("Put it back from Git"));
            NothingWritten(files);
        }

        [Test]
        public void a_material_of_the_inside_that_leaves_the_build_is_said_with_its_pieces()
        {
            Broken();
            Export.Run(folders);
            // The build of other scripts, that has neither the walls nor the material of their inside.
            Directory.Delete(build, true);
            Copy(Path.Combine(Data, "build"), build);

            var said = Export.Check(folders).Said;

            var raw = said.Single(s => s.StartsWith(Root + "/Kassets/Materials/raw.mat"));
            Assert.That(raw, Does.Contain(Asset("wall")).And.Contain(Asset("wall, mirrored")).And.Not.Contain("nothing refers to it"));
            Assert.That(said.Single(s => s.StartsWith(Asset("wall") + ":")), Does.Contain("it is not in this build, and stays").And.Contain(Base("wall")));
            // Without its base, it is said still. What holds the wall goes first.
            foreach (var path in new[] { Variant("yard"), Base("yard"), Variant("wall"), Base("wall") }) Assert.That(AssetDatabase.DeleteAsset(path), path);
            said = Export.Check(folders).Said;
            Assert.That(said.Single(s => s.StartsWith(Asset("wall") + ":")), Does.Contain("nothing refers to it"));
        }

        [Test]
        public void a_lost_base_asks_before_its_pieces_go()
        {
            Broken();
            Export.Run(folders);
            WithoutPieces("outputs/parts.wall.json");
            // Unity says of each prefab that holds the wall that its base is not there.
            LogAssert.ignoreFailingMessages = true;
            Assert.That(AssetDatabase.DeleteAsset(Base("wall")), "the base is taken away");
            var files = Files();

            var found = Export.Check(folders);
            Assert.That(found.Stops, Is.Empty);
            Assert.That(found.Going.Count, Is.EqualTo(1), string.Join("\n", found.Going));
            Assert.That(found.Going[0], Does.Contain(Variant("wall")).And.Contain("body").And.Contain("does not break it any more"));
            Assert.Throws<Build.Error>(() => Export.Run(folders, question => false));
            NothingWritten(files);

            Export.Run(folders, question => true);
            LogAssert.ignoreFailingMessages = false;
            Assert.That(Load(Base("wall")).GetComponent<HasPieces>(), Is.Null);
        }

        [Test]
        public void a_base_whose_pieces_are_not_there_asks_before_it_names_none()
        {
            Broken();
            Export.Run(folders);
            Assert.That(AssetDatabase.DeleteAsset(Asset("wall")), "the pieces are taken away");
            WithoutPieces("outputs/parts.wall.json");

            var going = Export.Check(folders).Going;

            Assert.That(going.Count, Is.EqualTo(1), string.Join("\n", going));
            Assert.That(going[0], Does.Contain(Base("wall")).And.Contain("the file of its pieces, matters, fixings or ropes, which is not there any more"));
        }

        [Test]
        public void pieces_that_come_back_have_the_same_ids()
        {
            Broken();
            Export.Run(folders);
            var id = Local(Load(Base("wall")).GetComponent<HasPieces>());
            OnVariant("wall", v => Object.DestroyImmediate(v.GetComponent<HasPieces>()));
            var variant = Bytes(Variant("wall"));
            WithoutPieces("outputs/parts.wall.json");
            Export.Run(folders, question => true);
            Assert.That(Load(Base("wall")).GetComponent<HasPieces>(), Is.Null, "they went");
            Broken();

            Export.Run(folders);

            var has = Load(Base("wall")).GetComponent<HasPieces>();
            Assert.That(Local(has), Is.EqualTo(id));
            Assert.That(has.pieces, Is.EqualTo(Pieces("wall")));
            Assert.That(Bytes(Variant("wall")), Is.EqualTo(variant), "the variant is not written");
            Assert.That(Load(Variant("wall")).GetComponent<HasPieces>(), Is.Null, "what the project took away stays so");
        }

        [Test]
        public void two_materials_in_another_order_are_on_the_same_pieces()
        {
            Broken();
            const string wall = SecondMaterial.Wall;
            Edit("outputs/parts.wall.json", t => t.Replace("\"name\": \"wall\"", "\"name\": \"" + wall + "\"").Replace("[\"plaster\"]", "[\"plaster\",\"stone\"]"));
            Export.Run(folders);
            Edit("outputs/parts.wall.json", t => t.Replace("[\"plaster\",\"stone\"]", "[\"stone\",\"plaster\"]"));

            Assert.That(Export.Run(folders).Written, Does.Contain(Asset(wall)));

            var part = Pieces(wall).parts.Single();
            var renderer = Load(Variant(wall)).transform.Find("body").GetComponent<MeshRenderer>();
            var plaster = AssetDatabase.LoadAssetAtPath<Material>(Root + "/Kassets/Materials/plaster.mat");
            Assert.That(renderer.sharedMaterials[1], Is.EqualTo(plaster), "the second now");
            foreach (var run in part.runs.Where(r => r.contact == -1)) Assert.That(Worn(part, run.material, renderer), Is.EqualTo(plaster));
        }

        // The importer of the FBX makes the tangents of the intact mesh, and Unity those of the pieces: a bump is a
        // hollow where the two have not one sign.
        [Test]
        public void a_normal_map_is_the_same_on_the_pieces_in_a_mirror()
        {
            Broken();
            Export.Run(folders);

            foreach (var name in new[] { "wall", "wall, mirrored" })
            {
                var part = Pieces(name).parts.Single();
                var intact = Load(Variant(name)).transform.Find(part.path).GetComponent<MeshFilter>().sharedMesh;
                var mesh = Together(part, All(part));
                try
                {
                    mesh.RecalculateTangents();
                    var (points, normals, places, tangents) = (mesh.vertices, mesh.normals, mesh.uv, mesh.tangents);
                    var (wantedPoints, wantedNormals, wantedPlaces, wantedTangents) = (intact.vertices, intact.normals, intact.uv, intact.tangents);
                    Assert.That(wantedTangents.Length, Is.EqualTo(wantedPoints.Length), name + ": the importer made tangents");
                    for (var i = 0; i < wantedPoints.Length; i++)
                    {
                        var same = Enumerable.Range(0, points.Length).Where(p => Vector3.Distance(points[p], wantedPoints[i]) < 1e-4f && Vector3.Dot(normals[p], wantedNormals[i]) > 0.999f
                            && Vector2.Distance(places[p], wantedPlaces[i]) < 1e-4f).ToList();
                        Assert.That(same, Is.Not.Empty, name + ": the corner at " + wantedPoints[i] + " is on the pieces");
                        foreach (var p in same)
                        {
                            Assert.That(tangents[p].w, Is.EqualTo(wantedTangents[i].w), name + ": the sign of the tangent at " + wantedPoints[i]);
                            Assert.That(Vector3.Angle(tangents[p], wantedTangents[i]), Is.LessThan(1f), name + ": the tangent at " + wantedPoints[i]);
                        }
                    }
                }
                finally
                {
                    Object.DestroyImmediate(mesh);
                }
            }
        }
#else
        static bool HoldsPieces => false;

        // For a project of tests without that package.
        [Test]
        public void pieces_without_their_package_are_said()
        {
            Broken();
            var said = Export.Check(folders);
            Assert.That(said.Stops, Is.Empty);
            Assert.That(said.Said.Count, Is.EqualTo(1), string.Join("\n", said.Said));
            Assert.That(said.Said[0], Does.Contain("3 outputs have pieces").And.Contain("com.kassets.unity.pieces").And.Contain("?path=adapters/unity-pieces"));

            LogAssert.Expect(LogType.Warning, Said("com.kassets.unity.pieces"));
            Export.Run(folders);

            var files = Files();
            Assert.That(files.Keys, Has.None.Contain("/Pieces"), "no folder of pieces");
            // The rest is what a build without them makes.
            AssetDatabase.DeleteAsset(Root);
            WithoutPieces();
            Edit("index.json", t => Regex.Replace(t, "    \\{\"id\":\"raw\",[^\n]*\n", ""));
            Export.Run(folders);
            NothingWritten(files);
        }

        // Nothing breaks there, and parts are of a matter: nobody is told to install what the project does not need.
        [Test]
        public void a_project_without_the_package_of_the_pieces_is_unchanged()
        {
            Broken();
            foreach (var file in new[] { "yard", "parts.wall", "parts-wall-mirrored-8c78c76c31" }) MattersAlone("outputs/" + file + ".json");
            var found = Export.Check(folders);
            Assert.That(found.Stops.Concat(found.Said), Is.Empty);
            Export.Run(folders);
            var files = Files();
            Assert.That(files.Keys, Has.None.Contain("/Pieces"), "no folder of pieces");

            AssetDatabase.DeleteAsset(Root);
            Broken();
            WithoutPieces();
            Export.Run(folders);

            NothingWritten(files);
        }

        [Test]
        public void the_material_of_the_inside_is_only_made_for_the_pieces()
        {
            Broken();
            var raw = Root + "/Kassets/Materials/raw.mat";
            LogAssert.Expect(LogType.Warning, Said("com.kassets.unity.pieces"));
            Export.Run(folders);
            Assert.That(File.Exists(Root + "/Kassets/Materials/plaster.mat"), "that of the outside");
            Assert.That(File.Exists(raw), Is.False, "nothing wears it");

            // A part that wears it by itself, then does not any more: what was made stays, and is said.
            Edit("outputs/parts.wall.json", t => t.Replace("[\"plaster\"]", "[\"raw\"]"));
            LogAssert.Expect(LogType.Warning, Said("com.kassets.unity.pieces"));
            Export.Run(folders);
            Assert.That(File.Exists(raw), "the wall wears it");
            Edit("outputs/parts.wall.json", t => t.Replace("[\"raw\"]", "[\"plaster\"]"));
            LogAssert.Expect(LogType.Warning, Said("com.kassets.unity.pieces"));
            Export.Run(folders);
            Assert.That(File.Exists(raw), "nothing is taken away");
            Assert.That(Export.Check(folders).Said, Has.Some.StartsWith(raw + ": it is not in this build, and nothing refers to it"));
        }
#endif
    }

    // A script of a project that parts the mesh of a model in two as Unity imports it: no build here has a part of two
    // materials. It knows that model by its name, so that no other test has it.
    public sealed class SecondMaterial : AssetPostprocessor
    {
        public const string Wall = "wall of two";

        void OnPostprocessModel(GameObject model)
        {
            if (!assetPath.EndsWith("/" + Wall + ".fbx", System.StringComparison.Ordinal)) return;
            foreach (var filter in model.GetComponentsInChildren<MeshFilter>())
            {
                var corners = filter.sharedMesh.triangles;
                filter.sharedMesh.subMeshCount = 2;
                filter.sharedMesh.SetTriangles(corners.Take(3).ToArray(), 0);
                filter.sharedMesh.SetTriangles(corners.Skip(3).ToArray(), 1);
            }
        }
    }
}
