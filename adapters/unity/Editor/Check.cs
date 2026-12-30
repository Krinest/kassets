// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace Kassets
{
    // What the check looks at before anything is written (docs/unity.md): the files of the package, which
    // nobody else changes, and the pieces that the build takes away or moves, with what the project holds
    // of them.
    sealed partial class Exporter
    {
        const string PutBack = "Put it back from Git, or take it away with its .meta: the export makes it again. When Unity alone wrote it again, "
            + "after an update of Unity or of the package, accept it: Tools › Kassets › Accept the generated files as they are (docs/unity.md)";

        // The files of the package: those of the generated folder, and those found by the guid of their
        // identity wherever they were moved. A variant is the project's, wherever it is.
        internal List<string> Own()
        {
            var own = new SortedSet<string>(StringComparer.Ordinal);
            if (Directory.Exists(folders.Generated))
                foreach (var file in Directory.GetFiles(folders.Generated, "*", SearchOption.AllDirectories))
                {
                    var path = file.Replace('\\', '/');
                    if (!path.EndsWith(".meta", StringComparison.Ordinal)) own.Add(path);
                }
            var guids = build.Outputs.SelectMany(o => new[] { Ids.Guid("model", o.Id), Ids.Guid("base", o.Id) })
                .Concat(build.Materials.SelectMany(m => new[] { Ids.Guid("material", m.Id), Ids.Guid("metal", m.Id) }))
                .Concat(build.Pictures.Select(p => Ids.Guid("picture", p.Id)));
            foreach (var guid in guids)
            {
                var path = Existing(guid);
                if (path != null) own.Add(path);
            }
            var variants = new HashSet<string>(build.Outputs.Select(o => Ids.Guid("variant", o.Id)));
            own.RemoveWhere(path => variants.Contains(AssetDatabase.AssetPathToGUID(path)));
            return own.ToList();
        }

        // A file of the package that is not as it wrote it, or its .meta, is somebody's work.
        void Fingerprints(Export.Findings found)
        {
            foreach (var path in Own())
            {
                // A file that Unity does not import is nobody's that the package knows.
                var importer = AssetImporter.GetAtPath(path);
                if (importer == null) continue;
                var file = Fingerprint.Get(importer.userData, Fingerprint.File);
                if (file == null)
                    found.Stops.Add(path + ": it has no fingerprint, so this version of the package did not make it, or somebody put it there. " + PutBack);
                else if (file != Fingerprint.Of(File.ReadAllBytes(path)))
                    found.Stops.Add(path + ": it was changed since Kassets wrote it. " + PutBack);
                else if (Fingerprint.Get(importer.userData, Fingerprint.Meta) != Fingerprint.OfMeta(File.ReadAllText(path + ".meta")))
                    found.Stops.Add(path + ".meta: it was changed since Kassets wrote it. " + PutBack);
            }
        }

        // Each file of the package that this export wrote gets its fingerprints, once Unity wrote its .meta.
        public void Stamp()
        {
            var written = new HashSet<string>(disk.Written.Select(p => p.EndsWith(".meta", StringComparison.Ordinal) ? p.Substring(0, p.Length - 5) : p));
            foreach (var path in Own().Where(written.Contains)) disk.Stamp(path);
        }

        // A piece of a base, by its object in the asset.
        sealed class Piece
        {
            public string Base, Path;
            public GameObject Object;
            // Again when the build still has it, and makes it another: what the project says of it is lost then,
            // that something of it was taken away too.
            public bool Goes, Again;
        }

        // The pieces that the build takes away or makes again, and those that it moves.
        void Pieces(Export.Findings found)
        {
            var pieces = new List<Piece>();
            foreach (var output in build.Outputs)
            {
                if (broken.Contains(output.Id) || !bases.TryGetValue(output.Id, out var path)) continue;
                if (output.Nodes.Any(n => n.Output != null && broken.Contains(n.Output))) continue;
                var asset = AssetDatabase.LoadAssetAtPath<GameObject>(path);
                var objects = Objects(output, path, asset);
                var nodes = output.Nodes.ToDictionary(n => n.Id);
                foreach (var pair in objects.Where(p => p.Key.Length > 0).OrderBy(p => p.Key, StringComparer.Ordinal))
                {
                    var piece = new Piece { Base = path, Path = NamePath(pair.Value.transform, asset.transform), Object = pair.Value, Goes = true, Again = nodes.ContainsKey(pair.Key) };
                    var placed = Outer(pair.Value, asset) == pair.Value ? AssetDatabase.AssetPathToGUID(AssetDatabase.GetAssetPath(PrefabUtility.GetCorrespondingObjectFromSource(pair.Value))) : null;
                    if (!nodes.TryGetValue(pair.Key, out var node) || (node.Kind == "occurrence") != (placed != null)) pieces.Add(piece);
                    // A variant that cannot be read, since its base was lost, is read again once the base is made.
                    else if (node.Kind == "occurrence" && placed.Length > 0 && placed != VariantGuid(node.Output))
                    {
                        // Made again with another variant: what is on the one of before does not follow.
                        pieces.Add(piece);
                        found.Asked.Add(Followed(piece, placed, node.Output));
                    }
                    else if (Moves(pair.Value.transform, node)) pieces.Add(new Piece { Base = path, Path = piece.Path, Object = pair.Value });
                }
                Colliders(found, output, path, objects);
            }
            if (pieces.Count == 0) return;
            if (pieces.Any(p => p.Goes)) Unsaved(found);
            var hits = Search(pieces).OrderBy(h => h.File, StringComparer.Ordinal).ThenBy(h => h.Piece.Path, StringComparer.Ordinal).ToList();
            foreach (var hit in hits.Where(h => h.Piece.Goes))
                found.Stops.Add(hit.File + ": " + hit.What + " " + hit.Piece.Path + ", which the build takes away from " + hit.Piece.Base
                    + ". Take that away there, or keep the piece in the script, then export again");
            var places = hits.Where(h => !h.Piece.Goes && h.Property != null && h.Property.StartsWith("m_Local", StringComparison.Ordinal) && !h.Property.StartsWith("m_LocalEulerAnglesHint", StringComparison.Ordinal));
            foreach (var group in places.GroupBy(h => (h.File, h.Piece)))
                found.Said.Add(group.Key.File + ": " + group.Key.Piece.Path + " has a place of its own there (" + string.Join(", ", group.Select(h => h.Property).Distinct())
                    + "), and the script moves it in " + group.Key.Piece.Base + ": that move is not seen there. Look at it");
        }

        // The variant that an occurrence of this output places once the export is done.
        string VariantGuid(string output) => bases.TryGetValue(output, out var path) ? records[path].Variant : Ids.Guid("variant", output);

        string Followed(Piece piece, string placed, string output)
        {
            var before = AssetDatabase.GUIDToAssetPath(placed);
            var now = AssetDatabase.GUIDToAssetPath(VariantGuid(output));
            var name = build.Outputs.First(o => o.Id == output).Name;
            return piece.Base + ": " + piece.Path + " placed " + (before.Length == 0 ? "a variant that is not there" : before) + ", it now places "
                + (now.Length > 0 && File.Exists(now) ? now : "a new variant, " + name + " (\"" + output + "\")")
                + ". What the project added on " + (before.Length == 0 ? "it" : before) + " is not on it: " + Added(before) + ". " + (before.Length == 0 ? "" : before + " stays, and is not written");
        }

        // What a variant holds beside its base.
        static string Added(string path)
        {
            var root = path.Length == 0 ? null : AssetDatabase.LoadAssetAtPath<GameObject>(path);
            if (root == null) return "nothing that can be read";
            string Where(Transform t) => t == root.transform ? root.name : NamePath(t, root.transform);
            var added = PrefabUtility.GetAddedComponents(root).Where(c => c.instanceComponent != null).Select(c => "a " + c.instanceComponent.GetType().Name + " on " + Where(c.instanceComponent.transform))
                .Concat(PrefabUtility.GetAddedGameObjects(root).Where(g => g.instanceGameObject != null).Select(g => "the object " + Where(g.instanceGameObject.transform)))
                .Concat(PrefabUtility.GetRemovedComponents(root).Where(c => c.assetComponent != null).Select(c => "a " + c.assetComponent.GetType().Name + " taken away"))
                .Concat(PrefabUtility.GetObjectOverrides(root).Where(o => o.instanceObject != null).Select(o => "a change of " + o.instanceObject.GetType().Name
                    + (o.instanceObject is Component c ? " on " + Where(c.transform) : o.instanceObject is GameObject g ? " on " + Where(g.transform) : "")))
                .Distinct().ToList();
            return added.Count == 0 ? "nothing" : string.Join(", ", added);
        }

        // Unity rounds what it is given: a place is the same within that.
        static bool Moves(Transform t, Node node) =>
            (t.localPosition - PositionOf(node)).sqrMagnitude > 1e-10f || Quaternion.Angle(t.localRotation, RotationOf(node).normalized) > 1e-3f
            || (t.localScale - ScaleOf(node)).sqrMagnitude > 1e-10f;

        // A collider added on the variant keeps its size when the model changes. Only the variant is looked at.
        void Colliders(Export.Findings found, Output output, string path, Dictionary<string, GameObject> objects)
        {
            if (output.Model == null) return;
            var model = Existing(Ids.Guid("model", output.Id));
            var importer = model == null ? null : AssetImporter.GetAtPath(model);
            if (importer == null || Fingerprint.Get(importer.userData, Fingerprint.File) == Fingerprint.Of(File.ReadAllBytes(Path.Combine(build.Folder, output.Model)))) return;
            var variantPath = AssetDatabase.GUIDToAssetPath(records[path].Variant);
            var variant = AssetDatabase.LoadAssetAtPath<GameObject>(variantPath);
            var drawn = new HashSet<GameObject>(objects.Values.Where(o => o.GetComponent<MeshFilter>() != null));
            foreach (var collider in variant.GetComponentsInChildren<Collider>(true).Where(PrefabUtility.IsAddedComponentOverride))
                if (drawn.Contains(PrefabUtility.GetCorrespondingObjectFromSource(collider.gameObject)))
                    found.Said.Add(variantPath + ": " + NamePath(collider.transform, variant.transform) + " has a " + collider.GetType().Name
                        + " added by hand, which keeps its size while the model " + model + " changes. Look at it");
        }

        // What is in memory only is not on the disk, where what refers to a piece is looked for.
        static void Unsaved(Export.Findings found)
        {
            const string ToDo = ": it has changes that are not saved, which the check cannot read. Save them, or let them go, then export again";
            for (var i = 0; i < SceneManager.sceneCount; i++)
            {
                var scene = SceneManager.GetSceneAt(i);
                // A scene that has no file yet is not looked at: nothing on the disk refers to it.
                if (scene.isDirty && scene.path.Length > 0) found.Stops.Add(scene.path + ToDo);
            }
            var stage = PrefabStageUtility.GetCurrentPrefabStage();
            if (stage != null && stage.scene.isDirty) found.Stops.Add(stage.assetPath + ToDo);
        }

        // The names from the root, which tell apart two objects of one name.
        static string NamePath(Transform t, Transform root)
        {
            var steps = new List<string>();
            for (; t != root && t != null; t = t.parent) steps.Insert(0, t.name);
            return string.Join("/", steps);
        }

        sealed class Hit
        {
            public string File, What, Property;
            public Piece Piece;
        }

        // One of a list has no key of its own. Unity cuts a long one over two lines, unless the project keeps
        // them whole (Project Settings › Editor).
        static readonly Regex Reference = new Regex(@"(?:(\w+):\s+)?\{fileID: (-?\d+),\s+guid: ([0-9a-f]{32}),\s+type: -?\d+\}(?:\s+propertyPath: ([^\r\n]+))?");
        // What a variant takes away of its base.
        static readonly Regex Taken = new Regex(@"^( *)m_Removed(?:Components|GameObjects):\r?\n(?:\1(?:- | ).*(?:\r?\n|\z))*", RegexOptions.Multiline);

        // Each file of the project that refers to an object of a piece, in its text: the base, and every
        // prefab that holds it, a variant, an assembly, their variants, as deep as they go. The files of the
        // package are not looked at for what they refer to: they place variants, never pieces.
        List<Hit> Search(List<Piece> pieces)
        {
            // Each object of a piece that goes, with what it holds; the place only of one that moves.
            var of = new Dictionary<UnityEngine.Object, Piece>();
            foreach (var piece in pieces.Where(p => p.Goes).OrderBy(p => p.Path.Count(c => c == '/')))
                foreach (var t in piece.Object.GetComponentsInChildren<Transform>(true))
                {
                    of[t.gameObject] = piece;
                    foreach (var c in t.GetComponents<Component>().Where(c => c != null)) of[c] = piece;
                }
            foreach (var piece in pieces.Where(p => !p.Goes))
                if (!of.ContainsKey(piece.Object.transform)) of[piece.Object.transform] = piece;

            var ids = new Dictionary<(string, long), UnityEngine.Object>();
            var next = new Queue<string>();
            var seen = new HashSet<string>();
            foreach (var o in of.Keys)
            {
                var guid = AssetDatabase.AssetPathToGUID(AssetDatabase.GetAssetPath(o));
                ids[(guid, Local(o))] = o;
                if (seen.Add(guid)) next.Enqueue(guid);
            }
            var index = Index();
            while (next.Count > 0)
            {
                if (!index.TryGetValue(next.Dequeue(), out var files)) continue;
                foreach (var file in files.Where(f => f.EndsWith(".prefab", StringComparison.OrdinalIgnoreCase)))
                {
                    var guid = AssetDatabase.AssetPathToGUID(file);
                    if (!seen.Add(guid)) continue;
                    var prefab = AssetDatabase.LoadAssetAtPath<GameObject>(file);
                    if (prefab == null) continue;
                    var holds = false;
                    foreach (var t in prefab.GetComponentsInChildren<Transform>(true))
                        foreach (var o in t.GetComponents<Component>().Where(c => c != null).Cast<UnityEngine.Object>().Append(t.gameObject))
                            for (var source = PrefabUtility.GetCorrespondingObjectFromSource(o); source != null; source = PrefabUtility.GetCorrespondingObjectFromSource(source))
                                if (of.ContainsKey(source))
                                {
                                    ids[(guid, Local(o))] = source;
                                    holds = true;
                                    break;
                                }
                    if (holds) next.Enqueue(guid);
                }
            }

            var own = new HashSet<string>(Own().Concat(bases.Values));
            var hits = new List<Hit>();
            foreach (var file in ids.Keys.Select(k => k.Item1).Distinct().Where(index.ContainsKey).SelectMany(g => index[g]).Distinct().Where(f => !own.Contains(f)))
            {
                var text = File.ReadAllText(file);
                var taken = Taken.Matches(text).Cast<Match>().ToList();
                var best = new Dictionary<Piece, Hit>();
                foreach (Match m in Reference.Matches(text))
                {
                    if (!long.TryParse(m.Groups[2].Value, out var id) || !ids.TryGetValue((m.Groups[3].Value, id), out var o)) continue;
                    var isTaken = taken.Any(t => m.Index >= t.Index && m.Index < t.Index + t.Length);
                    // It was taken away there, and the build takes it away too: nothing is lost.
                    if (isTaken && !of[o].Again) continue;
                    var key = m.Groups[1].Value;
                    var property = key == "target" && m.Groups[4].Success ? m.Groups[4].Value.Trim() : null;
                    var hit = new Hit
                    {
                        File = file,
                        Piece = of[o],
                        Property = property,
                        What = key == "targetCorrespondingSourceObject" ? "something is added there on" : property != null ? "a value is changed there (" + property + ") on"
                            : isTaken ? "something is taken away there from" : "it refers to",
                    };
                    // What is added says most, then a change. A place is said for each value.
                    if (!hit.Piece.Goes) hits.Add(hit);
                    else if (!best.TryGetValue(hit.Piece, out var known) || Rank(hit) > Rank(known)) best[hit.Piece] = hit;
                }
                hits.AddRange(best.Values);
            }
            return hits;
        }

        static int Rank(Hit hit) => hit.What.StartsWith("something", StringComparison.Ordinal) ? 2 : hit.Property != null ? 1 : 0;

        // Which text file of Assets/ names which guid, in one reading of them all. A file that Unity keeps
        // as binary is not read, nor what is outside Assets/.
        static Dictionary<string, List<string>> Index()
        {
            var index = new Dictionary<string, List<string>>();
            var files = Directory.GetFiles("Assets", "*", SearchOption.AllDirectories).Where(f => !f.EndsWith(".meta", StringComparison.Ordinal)).ToList();
            var shown = !Application.isBatchMode;
            try
            {
                var head = new byte[5];
                for (var i = 0; i < files.Count; i++)
                {
                    if (shown && i % 50 == 0 && EditorUtility.DisplayCancelableProgressBar(Export.Trial, "What refers to the pieces that the build takes away or moves: " + i + " of " + files.Count + " files", (float)i / files.Count))
                        throw new Build.Error("the search of what refers to the pieces that the build takes away or moves was stopped, and nothing was written");
                    using (var stream = File.OpenRead(files[i]))
                        if (stream.Read(head, 0, 5) != 5 || Encoding.ASCII.GetString(head) != "%YAML") continue;
                    var path = files[i].Replace('\\', '/');
                    var text = File.ReadAllText(path);
                    var named = new HashSet<string>();
                    for (var at = text.IndexOf("guid: ", StringComparison.Ordinal); at >= 0; at = text.IndexOf("guid: ", at + 6, StringComparison.Ordinal))
                        if (at + 38 <= text.Length && named.Add(text.Substring(at + 6, 32)))
                        {
                            if (!index.TryGetValue(text.Substring(at + 6, 32), out var list)) index[text.Substring(at + 6, 32)] = list = new List<string>();
                            list.Add(path);
                        }
                }
            }
            finally
            {
                if (shown) EditorUtility.ClearProgressBar();
            }
            return index;
        }
    }
}
