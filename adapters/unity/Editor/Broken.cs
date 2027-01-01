// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using UnityEditor;
using UnityEngine;

namespace Kassets
{
    // What the export makes of the pieces of a build: one asset for each output that has some, which its base names
    // (docs/unity.md). What holds them is in a player, so it is in a package of its own, which who breaks nothing
    // does not install: KASSETS_PIECES says that it is there.
    sealed partial class Exporter
    {
        const string PiecesPackage = "com.kassets.unity.pieces";
        const string PiecesInstall = "Window › Package Manager › + › Install package from git URL, https://github.com/Krinest/kassets.git?path=adapters/unity-pieces";
        // Named by its text: its fileID is derived from it, with the package and without.
        const string PiecesComponent = "Kassets.HasPieces";

        string PiecesFolder => folders.Generated + "/Pieces";

#if KASSETS_PIECES
        static bool HoldsPieces => true;

        // The pieces of each output that this export has made or found.
        readonly Dictionary<string, PiecesOfOutput> inPieces = new Dictionary<string, PiecesOfOutput>();

        // What the asset of an output is made from, kept by its importer: when it is the same, the asset is not written,
        // and the file of the build is not read. The number is that of the form of the asset. Whether it is in text or in
        // binary is not in it: an asset changes to the other when something else has it written.
        string PiecesMadeOf(Output output)
        {
            var parts = new StringBuilder();
            foreach (var node in output.OfMatter)
                parts.Append(node.Id).Append('\n').Append(output.PathOf(node)).Append('\n').Append(node.Matter).Append('\n').Append(node.MeshNode == null ? "" : string.Join("\n", node.Materials)).Append("\n\n");
            return "kassets pieces 4\n" + output.PiecesContent + "\n" + Hash(Encoding.UTF8.GetBytes(parts.ToString())) + FixingsMadeOf(output) + RopesMadeOf(output) + RestsMadeOf(output);
        }

        bool ArePieces(string path, Output output) => Fingerprint.Get(AssetImporter.GetAtPath(path)?.userData, MadeOf) == PiecesMadeOf(output);

        static Component PiecesOn(GameObject root) => root.TryGetComponent<HasPieces>(out var has) ? has : null;

        // The asset that the base of an output names, null when it names none. A base that was lost named the one that has
        // the guid of the output.
        PiecesOfOutput PiecesBefore(Output output)
        {
            PiecesOfOutput asset = null;
            if (bases.TryGetValue(output.Id, out var path))
            {
                if (AssetDatabase.LoadAssetAtPath<GameObject>(path).TryGetComponent<HasPieces>(out var has)) asset = has.pieces;
            }
            else if (variants.ContainsKey(output.Id)) asset = AssetDatabase.LoadAssetAtPath<PiecesOfOutput>(AssetDatabase.GUIDToAssetPath(Ids.Guid("pieces", output.Id)));
            return asset;
        }

        // The base of an output, or its variant when that base was lost.
        string Shown(Output output) => bases.TryGetValue(output.Id, out var path) ? path : variants[output.Id];

        // What is wrong in a file of pieces is told before anything is written, but for a form that is flat, and so are
        // the pieces that go and those that are others now. It is read again when its asset is made: all of them may not
        // fit in the memory.
        void CheckPieces(Export.Findings found)
        {
            foreach (var output in build.Outputs.Where(o => !broken.Contains(o.Id)))
            {
                CheckFixings(found, output);
                var path = output.IsForGame ? Existing(Ids.Guid("pieces", output.Id)) : null;
                if (path != null && ArePieces(path, output)) continue;
                var asset = PiecesBefore(output);
                var before = asset == null ? new PartInPieces[0] : asset.parts;
                if (build.LeftOut.Contains(output.Id) && output.Pieces == null && before.Length > 0)
                    found.Going.Add(Shown(output) + ": the pieces of " + Counted(before.Length, "part") + ": the project of Kassets has destruction = false");
                else if (output.Pieces == null)
                    foreach (var part in before) found.Going.Add(Gone(output, part));
                // A part that goes takes its matter with it, and one that was in pieces is told already.
                var matters = (asset == null ? new MatterOfPart[0] : asset.matters)
                    .Where(m => output.ById.TryGetValue(m.id, out var node) && node.Matter == null && before.All(p => p.id != m.id)).Select(m => Called(m.id)).ToList();
                if (matters.Count > 0)
                    found.Going.Add(Shown(output) + ": the matter of " + FewOf(matters) + ": its script does not say it any more, or the project of Kassets has destruction = false");
                if (!output.IsForGame && bases.TryGetValue(output.Id, out var named) && AssetDatabase.LoadAssetAtPath<GameObject>(named).TryGetComponent<HasPieces>(out var has) && has.pieces == null)
                    found.Going.Add(named + ": the file of its pieces, matters, fixings or ropes, which is not there any more: the build has none for it");
                if (output.Pieces == null) continue;

                try
                {
                    var now = BrokenInto(output);
                    foreach (var part in before)
                        if (!now.TryGetValue(part.id, out var other)) found.Going.Add(Gone(output, part));
                        else if (other.MadeFrom != part.madeFrom)
                            found.Said.Add(Shown(output) + ": " + Called(part.id) + " breaks into other pieces now. What a game saved of them, by their numbers, is of the ones before");
                }
                catch (Build.Error e)
                {
                    if (!found.Stops.Contains(e.Message)) found.Stops.Add(e.Message);
                }
            }
        }

        static string Called(string part) => part.Length == 0 ? "the root" : "the part \"" + part + "\"";

        string Gone(Output output, PartInPieces part) => Shown(output) + ": the pieces of " + Called(part.id) + ": "
            + (output.NotBroken.Contains(part.id) ? "Kassets could not break it, and ka export says why"
                : output.Nodes.Any(n => n.Id == part.id) ? "its script does not break it any more" : "it is not in the build any more");

        // Before the base of the output, which names it.
        void MakePieces(Output output, string name)
        {
            if (!output.IsForGame) return;
            var guid = Ids.Guid("pieces", output.Id);
            var path = Existing(guid);
            if (path == null || !ArePieces(path, output))
            {
                path ??= NewPath(PiecesFolder, name, ".asset");
                var made = ScriptableObject.CreateInstance<PiecesOfOutput>();
                try
                {
                    made.name = Path.GetFileNameWithoutExtension(path);
                    made.parts = output.Pieces == null ? new PartInPieces[0] : PartsOf(output, path);
                    made.fixings = FixingsOf(output);
                    made.rests = RestsOf(output);
                    made.ropes = RopesOf(output);
                    made.ties = TiesOf(output);
                    made.matters = output.OfMatter.Select(n => new MatterOfPart { id = n.Id, path = output.PathOf(n), matter = n.Matter }).ToArray();
                    disk.Whole(made, path, guid, !Attribute.IsDefined(typeof(PiecesOfOutput), typeof(PreferBinarySerialization)));
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(made);
                }
                // Without an importer, Unity cannot read it, which is said below.
                var importer = AssetImporter.GetAtPath(path);
                if (importer != null) disk.ImporterLater(importer, i => i.userData = Fingerprint.With(i.userData, MadeOf, PiecesMadeOf(output)));
            }
            var asset = AssetDatabase.LoadAssetAtPath<PiecesOfOutput>(path);
            if (asset == null) throw new Build.Error(path + " cannot be read by Unity. Take it away with its .meta: it is made again with the same guid");
            inPieces[output.Id] = asset;
        }

        PartInPieces[] PartsOf(Output output, string path)
        {
            var file = build.PiecesOf(output);
            var simpler = 0;
            var beyond = 0.0;
            var parts = file.Parts.Select(part => InPieces(file, part, output.ById[part.Id], output.PathOf(output.ById[part.Id]), envelope =>
            {
                if (envelope.Before == 0) return;
                simpler++;
                beyond = Math.Max(beyond, envelope.Beyond);
            })).ToArray();
            if (simpler > 0)
                Debug.Log(Export.Trial + ": " + path + ": " + Counted(simpler, "convex form") + (simpler == 1 ? " around a piece" : " around pieces") + " had more than the " + Envelope.MostOfUnity
                    + " triangles that Unity takes, and " + (simpler == 1 ? "was made simpler: its piece goes out of it by " : "were made simpler: their pieces go out of them by ") + (1000 * beyond).ToString("0.##", CultureInfo.InvariantCulture) + " mm at most");
            return parts;
        }

        // Turned once, here, as the importer turns the FBX (Pieces.cs), and counted from the first row of the part.
        PartInPieces InPieces(PiecesFile file, PiecesFile.Part part, Node node, string path, Action<Envelope> look)
        {
            var (points, normals, around, cracks) = (new List<Vector3>(), new List<Vector3>(), new List<Vector3>(), new List<Vector3>());
            var places = new List<Vector2>();
            var (triangles, aroundTriangles) = (new List<int>(), new List<int>());
            var pieces = new List<PieceOfPart>();
            var runs = new List<RunOfPiece>();
            var contacts = new List<ContactOfPart>();
            // The rows of the materials of the file that the part wears.
            var worn = new List<int>();
            for (var number = 0; number < part.Pieces.Count; number++)
            {
                var piece = file.Pieces[part.Pieces.First + number];
                var envelope = file.EnvelopeOf(part, number);
                look(envelope);
                pieces.Add(new PieceOfPart
                {
                    volume = piece.Volume,
                    centre = Turned(piece.Centre, 0),
                    runs = RowsFrom(runs.Count, piece.Runs.Count),
                    envelopePoints = RowsFrom(around.Count, envelope.Points.Length / 3),
                    envelopeTriangles = RowsFrom(aroundTriangles.Count / 3, envelope.Triangles.Length / 3),
                });
                for (var i = 0; i < envelope.Points.Length / 3; i++) around.Add(Turned(envelope.Points, i));
                for (var i = 0; i < envelope.Triangles.Length / 3; i++) AddTurned(aroundTriangles, envelope.Triangles, i);
                for (var r = piece.Runs.First; r < piece.Runs.End; r++)
                {
                    var run = file.Runs[r];
                    if (!worn.Contains(run.Material)) worn.Add(run.Material);
                    runs.Add(new RunOfPiece
                    {
                        points = RowsFrom(points.Count, run.Points.Count),
                        triangles = RowsFrom(triangles.Count / 3, run.Triangles.Count),
                        material = worn.IndexOf(run.Material),
                        contact = run.Contact < 0 ? run.Contact : run.Contact - part.Contacts.First,
                    });
                    for (var i = run.Points.First; i < run.Points.End; i++)
                    {
                        points.Add(Turned(file.Points, i));
                        normals.Add(Turned(file.Normals, i));
                        places.Add(new Vector2(file.Places[2 * i], file.Places[2 * i + 1]));
                    }
                    for (var i = run.Triangles.First; i < run.Triangles.End; i++) AddTurned(triangles, file.Triangles, i);
                }
            }
            for (var c = part.Contacts.First; c < part.Contacts.End; c++)
            {
                var contact = file.Contacts[c];
                contacts.Add(new ContactOfPart
                {
                    first = contact.First - part.Pieces.First,
                    second = contact.Second - part.Pieces.First,
                    area = contact.Area,
                    centre = Turned(contact.Centre, 0),
                    direction = Turned(contact.Direction, 0),
                    cracks = RowsFrom(cracks.Count / 2, contact.Cracks.Count),
                });
                for (var i = 2 * contact.Cracks.First; i < 2 * contact.Cracks.End; i++) cracks.Add(Turned(file.Cracks, i));
            }
            var ids = worn.Select(m => file.Materials[m]).ToList();
            // Two ranks of a renderer may have one material: the pieces, which know it by its id, follow the first.
            var ranks = ids.Select(id => node.Materials.IndexOf(id)).ToArray();
            return new PartInPieces
            {
                id = part.Id,
                path = path,
                matter = node.Matter,
                madeFrom = part.MadeFrom,
                ranks = ranks,
                materials = ids.Select((id, i) => ranks[i] < 0 ? MaterialOf(id) : null).ToArray(),
                points = points.ToArray(),
                normals = normals.ToArray(),
                places = places.ToArray(),
                triangles = triangles.ToArray(),
                envelopePoints = around.ToArray(),
                envelopeTriangles = aroundTriangles.ToArray(),
                pieces = pieces.ToArray(),
                runs = runs.ToArray(),
                contacts = contacts.ToArray(),
                cracks = cracks.ToArray(),
            };
        }

        static RowsOfPart RowsFrom(int first, int count) => new RowsOfPart { first = first, count = count };

        // 0 less a number, so that 0 does not become -0.
        static Vector3 Turned(float[] numbers, int row) => new Vector3(0f - numbers[3 * row], numbers[3 * row + 1], numbers[3 * row + 2]);

        // The mirror puts the other side of a triangle outside: its corners go the other way.
        static void AddTurned(List<int> triangles, int[] corners, int row)
        {
            triangles.Add(corners[3 * row]);
            triangles.Add(corners[3 * row + 2]);
            triangles.Add(corners[3 * row + 1]);
        }

        // The root of a base names the pieces of its output, or nothing. True when that changed.
        bool NamePieces(GameObject root, Output output)
        {
            var named = root.TryGetComponent<HasPieces>(out var has);
            if (!inPieces.TryGetValue(output.Id, out var asset))
            {
                if (named) UnityEngine.Object.DestroyImmediate(has);
                return named;
            }
            if (named && has.pieces == asset) return false;
            if (!named) has = root.AddComponent<HasPieces>();
            has.pieces = asset;
            return true;
        }
#else
        static bool HoldsPieces => false;

        // The export goes on as if the build had no pieces, unless a base names some: Unity would lose that name
        // when it saves the base.
        void CheckPieces(Export.Findings found)
        {
            foreach (var (count, what) in new[] { (build.Outputs.Count(o => o.Pieces != null), "pieces of what breaks"), (build.Outputs.Count(o => o.Fixings.Count > 0), "fixings"),
                (build.Outputs.Count(o => o.Ropes.Count + o.Ties.Count > 0), "ropes") }.Where(p => p.Item1 > 0))
                found.Said.Add(Counted(count, "output") + (count == 1 ? " has" : " have") + " " + what + " in this build, and nothing is made of them: the package " + PiecesPackage
                    + " is not there, or is of a version that this one does not know. For a game to have them, install the one that goes with this one: " + PiecesInstall);
            foreach (var pair in bases.OrderBy(p => p.Value, StringComparer.Ordinal))
                if (File.ReadAllText(pair.Value).Contains("guid: " + Ids.Guid("pieces", pair.Key)))
                    found.Stops.Add(pair.Value + ": it names the pieces, the matters, the fixings or the ropes of \"" + pair.Key + "\", and the package that holds them, " + PiecesPackage + ", is not there any more, or is of a version that this one does not know. Install the one that goes with this one: "
                        + PiecesInstall + ". Or take that base away with its .meta: it is made again without them, with the same ids");
        }

        static Component PiecesOn(GameObject root) => null;

        void MakePieces(Output output, string name) { }

        bool NamePieces(GameObject root, Output output) => false;
#endif
    }
}
