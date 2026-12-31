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
        const string PutBack = "Put it back from Git, or take it away with its .meta: the export makes it again. " + Accepted;
        const string Accepted = "When Unity alone wrote it again, after an update of Unity or of the package, accept it: Tools › Kassets › Accept the generated files as they are (docs/unity.md)";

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
            foreach (var guid in Derived())
            {
                var path = Existing(guid);
                if (path != null) own.Add(path);
            }
            var variants = new HashSet<string>(build.Outputs.Select(o => Ids.Guid("variant", o.Id)));
            own.RemoveWhere(path => variants.Contains(AssetDatabase.AssetPathToGUID(path)));
            return own.ToList();
        }

        // The guids of the files that the package makes of this build.
        HashSet<string> derived;

        HashSet<string> Derived() =>
            derived ??= new HashSet<string>(build.Outputs.SelectMany(o => new[] { Ids.Guid("model", o.Id), Ids.Guid("base", o.Id) })
                .Concat(build.Materials.SelectMany(m => new[] { Ids.Guid("material", m.Id), Ids.Guid("metal", m.Id) }))
                .Concat(build.Pictures.Select(p => Ids.Guid("picture", p.Id)))
                .Concat(build.Outputs.Where(o => o.IsForGame).Select(o => Ids.Guid("pieces", o.Id))));

        // A file of the generated folder that the package made: its guid is one of the build, or its .meta
        // holds what the package writes. Another is the project's, which the package never writes.
        internal bool Made(string path)
        {
            var importer = AssetImporter.GetAtPath(path);
            return importer != null && (Fingerprint.IsOfPackage(importer.userData) || Derived().Contains(AssetDatabase.AssetPathToGUID(path)));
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
                if (!File.Exists(path + ".meta"))
                    found.Stops.Add(path + ": its .meta is not there, and Unity has not read the file again. Put it back from Git, then export again");
                else if (file == null)
                    found.Stops.Add(path + (Made(path) ? ": it has no fingerprint, so this version of the package did not make it. " + PutBack
                        : ": Kassets did not make it, and the generated folder is the package's. Move it out of the folder, with its .meta, then export again"));
                else if (File.ReadAllBytes(path) is var bytes && file != Fingerprint.Of(path, bytes))
                    found.Stops.Add(path + ": it was changed since Kassets wrote it. " + (Fingerprint.InBinary(path, bytes) ? Damaged(path) : PutBack));
                else if (Fingerprint.Get(importer.userData, Fingerprint.Meta) != Fingerprint.OfMeta(File.ReadAllText(path + ".meta")))
                    found.Stops.Add(path + ".meta: it was changed since Kassets wrote it. " + PutBack);
            }
        }

        // Git gives back the file that it damaged. A space ends the pattern of a line, where ? is any character.
        static string Damaged(string path) =>
            "It is in binary, and Git takes bytes out of it when a .gitattributes says that *.asset is text. Write this line there, after the one of *.asset, with the path as that file sees it: "
            + Path.GetDirectoryName(path).Replace('\\', '/').Replace(' ', '?') + "/*.asset -text -merge. Then take the file away with its .meta: the export makes it again. " + Accepted;

        // Each file of the package that this export wrote gets its fingerprints, once Unity wrote its .meta.
        public void Stamp()
        {
            var written = new HashSet<string>(disk.Written.Select(p => p.EndsWith(".meta", StringComparison.Ordinal) ? p.Substring(0, p.Length - 5) : p));
            disk.Step(() => disk.Stamps(Own().Where(written.Contains)));
        }

        // A piece of a base, by its object in the asset.
        sealed class Piece
        {
            // The last step of its identity, as a script writes it.
            public string Base, Path, Id;
            public GameObject Object;
            // What goes of it, or changes, when it is not the object with all it holds: the components that draw a
            // part, a collider, or a mesh of a model, which has no object. Named so.
            public UnityEngine.Object[] Only;
            public string Name;
            public string Told => Name ?? Path;
            // Again when the build still has it, and makes it another: what the project says of it is lost then,
            // that something of it was taken away too.
            public bool Goes, Again;
            // What changes of its place in what holds it, as a variant names it.
            public HashSet<string> Moves = new HashSet<string>();
            // Its shape goes elsewhere in the piece, or has another size.
            public bool Shifts;
            // What keeps it, when that is not said in its script.
            public string Keep;
            // Of a part that has other materials now: the properties of its renderer that change, as a variant names them.
            public HashSet<string> Materials;
        }

        // The pieces that the build takes away or makes again, and those that it moves.
        void Pieces(Export.Findings found)
        {
            var pieces = new List<Piece>();
            foreach (var output in build.Outputs)
            {
                if (broken.Contains(output.Id)) continue;
                var model = Changing(output);
                if (model != null) Meshes(pieces, output, model);
                if (model != null && output.Model == null)
                    found.Said.Add(model + ": the output \"" + output.Id + "\" draws nothing any more, and has no model in the build. This one stays, and does not follow the script. "
                        + "Once nothing needs it, take it away by hand with its .meta");
                if (!bases.TryGetValue(output.Id, out var path)) continue;
                var asset = AssetDatabase.LoadAssetAtPath<GameObject>(path);
                if (!output.IsForGame && PiecesOn(asset) is Component named)
                    pieces.Add(new Piece { Base = path, Path = asset.name, Object = asset, Goes = true, Only = new UnityEngine.Object[] { named }, Name = "the " + named.GetType().Name + " of " + asset.name, Keep = "have its script break it, say what it is made of or what holds it, or draw its rope, again" });
                var objects = Objects(output, path, asset);
                var nodes = output.Nodes.ToDictionary(n => n.Id);
                foreach (var pair in objects.OrderBy(p => p.Key, StringComparer.Ordinal))
                {
                    nodes.TryGetValue(pair.Key, out var node);
                    // What an output that stops the export places cannot be read: the other pieces are looked at.
                    if (node?.Output != null && broken.Contains(node.Output)) continue;
                    var isRoot = pair.Key.Length == 0;
                    var piece = new Piece { Base = path, Path = isRoot ? asset.name : NamePath(pair.Value.transform, asset.transform), Id = pair.Key.Split('/').Last(), Object = pair.Value, Goes = true, Again = node != null };
                    var placed = Outer(pair.Value, asset) == pair.Value ? AssetDatabase.AssetPathToGUID(AssetDatabase.GetAssetPath(PrefabUtility.GetCorrespondingObjectFromSource(pair.Value))) : null;
                    if (!isRoot && (node == null || (node.Kind == "occurrence") != (placed != null))) pieces.Add(piece);
                    // A variant that cannot be read, since its base was lost, is read again once the base is made.
                    else if (!isRoot && node.Kind == "occurrence" && placed.Length > 0 && placed != VariantGuid(node.Output))
                    {
                        // Made again with another variant: what is on the one of before does not follow.
                        pieces.Add(piece);
                        found.Asked.Add(Followed(piece, placed, node.Output));
                    }
                    else
                    {
                        var moves = isRoot ? new HashSet<string>() : Moves(pair.Value.transform, node);
                        var shifts = Shifts(pair.Value, node);
                        if (moves.Count > 0 || shifts) pieces.Add(new Piece { Base = path, Path = piece.Path, Object = pair.Value, Moves = moves, Shifts = shifts });
                        // A part that has no mesh any more loses the components that drew it, and only those.
                        var drawing = new Component[] { pair.Value.GetComponent<MeshFilter>(), pair.Value.GetComponent<MeshRenderer>() }.Where(c => c != null).ToArray();
                        if (node.Kind != "occurrence" && node.MeshNode == null && drawing.Length > 0)
                            pieces.Add(new Piece
                            {
                                Base = path, Path = piece.Path, Object = pair.Value, Goes = true, Only = drawing,
                                Name = "the " + string.Join(" and ", drawing.Select(c => c.GetType().Name)) + " of " + piece.Path,
                            });
                        // The material that a variant gives is kept by its rank, whatever the script puts there.
                        var changed = node.MeshNode != null && pair.Value.TryGetComponent<MeshRenderer>(out var renderer) ? Changed(renderer.sharedMaterials, node.Materials) : new HashSet<string>();
                        if (changed.Count > 0)
                            pieces.Add(new Piece { Base = path, Path = piece.Path, Object = pair.Value, Only = drawing.Where(c => c is MeshRenderer).ToArray(), Materials = changed, Name = "the MeshRenderer of " + piece.Path });
                        // A volume that is no longer for collisions, or whose shape is of another kind, loses its collider.
                        var colliders = node.Kind == "occurrence" ? new Collider[0] : pair.Value.GetComponents<Collider>().Where(c => !Collides(node, c)).ToArray();
                        if (colliders.Length > 0)
                            pieces.Add(new Piece
                            {
                                Base = path, Path = piece.Path, Object = pair.Value, Goes = true, Only = colliders,
                                // Of another kind, it has a collider again, which nobody took away.
                                Again = Shaped(node),
                                Name = "the " + string.Join(" and ", colliders.Select(c => c.GetType().Name)) + " of " + piece.Path,
                            });
                        // The size that a variant gives to a box hides the one of the script.
                        if (Shaped(node) && node.Box != null && pair.Value.TryGetComponent<BoxCollider>(out var box) && (box.size - SizeOf(node)).sqrMagnitude > 1e-10f)
                            pieces.Add(new Piece { Base = path, Path = piece.Path, Object = pair.Value, Only = new UnityEngine.Object[] { box }, Name = "the BoxCollider of " + piece.Path });
                        if (Shaped(node) && !pair.Value.GetComponents<Collider>().Any(c => Collides(node, c))) Doubled(found, path, pair.Value, node);
                    }
                }
                if (model != null && output.Model != null) Colliders(found, path, objects.Where(p => nodes.TryGetValue(p.Key, out var n) && (n.Bounds == null || Shifts(p.Value, n))).Select(p => p.Value), model);
            }
            Lost(found);
            if (pieces.Count == 0) return;
            if (pieces.Any(p => p.Goes)) Unsaved(found);
            var hits = Search(pieces).OrderBy(h => h.File, StringComparer.Ordinal).ThenBy(h => h.Piece.Told, StringComparer.Ordinal).ToList();
            foreach (var hit in hits.Where(h => h.Piece.Goes))
                found.Stops.Add(hit.File + (hit.Object == null ? "" : ", in the object " + hit.Object) + ": " + hit.What + " " + hit.Piece.Told + ", which the build takes away from " + hit.Piece.Base
                    + ". Take that away there, or " + Kept(hit.Piece) + ", then export again");
            // What is under a piece follows its place, and nothing makes it follow a shape that goes elsewhere in it.
            foreach (var group in hits.Where(h => h.Piece.Shifts && h.What == AddedOn).GroupBy(h => (h.File, h.Piece)))
                found.Said.Add(group.Key.File + ": " + Under(group.Key.File, group.Key.Piece.Object) + " added by hand under " + group.Key.Piece.Path
                    + ", and the script moves or resizes the shape of " + group.Key.Piece.Path + " in " + group.Key.Piece.Base + ": what was added stays where it is. Look at it");
            // Unity keeps each number of a place by itself: one that the script does not change hides nothing.
            var places = hits.Where(h => h.Property != null && h.Piece.Moves.Contains(h.Property));
            foreach (var group in places.GroupBy(h => (h.File, h.Piece)))
                found.Said.Add(group.Key.File + ": " + group.Key.Piece.Path + " has a place of its own there (" + string.Join(", ", group.Select(h => h.Property).Distinct())
                    + "), which the script changes in " + group.Key.Piece.Base + ": that change is not seen there. Look at it");
            var sizes = hits.Where(h => !h.Piece.Goes && h.Piece.Only != null && h.Property != null
                && (h.Property.StartsWith("m_Size", StringComparison.Ordinal) || h.Property.StartsWith("m_Center", StringComparison.Ordinal)));
            foreach (var group in sizes.GroupBy(h => (h.File, h.Piece)))
                found.Said.Add(group.Key.File + ": " + group.Key.Piece.Told + " has a shape of its own there (" + string.Join(", ", group.Select(h => h.Property).Distinct())
                    + "), and the script changes it in " + group.Key.Piece.Base + ": that change is not seen there. Look at it");
            var worn = hits.Where(h => h.Piece.Materials != null && h.Property != null && h.Piece.Materials.Contains(h.Property));
            foreach (var group in worn.GroupBy(h => (h.File, h.Piece)))
                found.Said.Add(group.Key.File + ": " + group.Key.Piece.Told + " has materials of its own there (" + string.Join(", ", group.Select(h => h.Property).Distinct())
                    + "), and the script changes the list of its materials in " + group.Key.Piece.Base + ": Unity keeps them by their rank, which may be another surface now, or none. Look at it, and put each on its surface again");
        }

        // What keeps in the script a piece that goes, which a new name is enough to lose.
        static string Kept(Piece piece) =>
            piece.Keep ?? (piece.Object == null ? "give it back its name in the script"
            : piece.Only == null && !piece.Again ? "keep the piece in the script: when it only has another name, give it the identity it had, id = \"" + piece.Id + "\""
            : "keep it in the script");

        // What changes in the list of the materials of a renderer, as Unity names it in what a variant changes.
        static HashSet<string> Changed(Material[] before, List<string> after)
        {
            var changed = new HashSet<string>();
            if (before.Length != after.Count) changed.Add("m_Materials.Array.size");
            for (var i = 0; i < Math.Max(before.Length, after.Count); i++)
            {
                // The file of this one was lost: which it was is not known, and it is often made again the same.
                if (i < before.Length && before[i] == null) continue;
                var was = i < before.Length ? AssetDatabase.AssetPathToGUID(AssetDatabase.GetAssetPath(before[i])) : null;
                if (was != (i < after.Count ? Ids.Guid("material", after[i]) : null)) changed.Add("m_Materials.Array.data[" + i + "]");
            }
            return changed;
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
        static HashSet<string> Moves(Transform t, Node node)
        {
            var moves = new HashSet<string>();
            var (moved, scaled) = (t.localPosition - PositionOf(node), t.localScale - ScaleOf(node));
            for (var i = 0; i < 3; i++)
            {
                if (Mathf.Abs(moved[i]) > 1e-5f) moves.Add("m_LocalPosition." + "xyz"[i]);
                if (Mathf.Abs(scaled[i]) > 1e-5f) moves.Add("m_LocalScale." + "xyz"[i]);
            }
            // The four numbers of a turn are one.
            if (Quaternion.Angle(t.localRotation, RotationOf(node).normalized) > 1e-3f)
                foreach (var axis in "xyzw") moves.Add("m_LocalRotation." + axis);
            return moves;
        }

        // A shape that is elsewhere in its part, or of another size, by a millimetre: X goes the other way in Unity.
        static bool Shifts(GameObject part, Node node)
        {
            if (node.Bounds == null || !part.TryGetComponent<MeshFilter>(out var filter) || filter.sharedMesh == null) return false;
            var bounds = node.Bounds.Select(n => (float)n).ToArray();
            var (min, max) = (new Vector3(-bounds[3], bounds[1], bounds[2]), new Vector3(-bounds[0], bounds[4], bounds[5]));
            var before = filter.sharedMesh.bounds;
            // Far from the middle, a number has fewer digits after the point.
            var within = 1e-3f + 1e-6f * Mathf.Max(min.magnitude, max.magnitude);
            bool Far(Vector3 a, Vector3 b) => Mathf.Abs(a.x - b.x) > within || Mathf.Abs(a.y - b.y) > within || Mathf.Abs(a.z - b.z) > within;
            return Far(before.min, min) || Far(before.max, max);
        }

        // What a prefab adds under a piece, by its names. A scene is not opened to be read.
        static string Under(string file, GameObject piece)
        {
            var root = AssetDatabase.LoadAssetAtPath<GameObject>(file);
            var names = root == null ? new List<string>() : PrefabUtility.GetAddedGameObjects(root).Select(a => a.instanceGameObject)
                .Where(o => o != null && o.transform.parent != null && Comes(o.transform.parent.gameObject, piece)).Select(o => o.name).Distinct().ToList();
            return names.Count == 0 ? "something was" : string.Join(", ", names) + (names.Count == 1 ? " was" : " were");
        }

        static bool Comes(GameObject from, GameObject piece)
        {
            for (var source = from; source != null; source = PrefabUtility.GetCorrespondingObjectFromSource(source))
                if (source == piece) return true;
            return false;
        }

        // The model of an output, when the build gives it other bytes, or none any more.
        string Changing(Output output)
        {
            var model = Existing(Ids.Guid("model", output.Id));
            var importer = model == null ? null : AssetImporter.GetAtPath(model);
            if (importer == null || output.Model != null && Fingerprint.Get(importer.userData, Fingerprint.File) == Fingerprint.Of(File.ReadAllBytes(Path.Combine(build.Folder, output.Model)))) return null;
            return model;
        }

        // Unity derives the id of a mesh of a model from its name: a mesh that no node of the build reaches any
        // more, renamed or gone, is lost to what refers to it. A mesh that keeps its name keeps its id. So does a
        // clip, whose movement the build may no longer have.
        void Meshes(List<Piece> pieces, Output output, string model)
        {
            var prefab = AssetDatabase.LoadAssetAtPath<GameObject>(model);
            if (prefab == null) return;
            var nodes = output.Nodes.Select(n => n.MeshNode ?? n.ShapeNode).Where(n => n != null);
            var kept = new HashSet<Mesh>(nodes.Select(n => MeshAt(prefab, n)).Where(m => m != null));
            foreach (var mesh in AssetDatabase.LoadAllAssetsAtPath(model).OfType<Mesh>().Where(m => !kept.Contains(m)).OrderBy(m => m.name, StringComparer.Ordinal))
                pieces.Add(new Piece { Base = model, Path = mesh.name, Name = "the mesh " + mesh.name, Only = new UnityEngine.Object[] { mesh }, Goes = true });
            var clips = new HashSet<string>(output.Movements.Select(m => m.Clip));
            // Unity makes a clip of each for its preview, which nothing refers to.
            foreach (var clip in AssetDatabase.LoadAllAssetsAtPath(model).OfType<AnimationClip>().Where(c => !clips.Contains(c.name) && !c.name.StartsWith("__preview__", StringComparison.Ordinal)).OrderBy(c => c.name, StringComparer.Ordinal))
                pieces.Add(new Piece { Base = model, Path = clip.name, Name = "the clip " + clip.name, Only = new UnityEngine.Object[] { clip }, Goes = true });
        }

        // A volume that this export gives a collider, while the project had put one of its own on it.
        void Doubled(Export.Findings found, string path, GameObject volume, Node node)
        {
            var variantPath = AssetDatabase.GUIDToAssetPath(records[path].Variant);
            var variant = AssetDatabase.LoadAssetAtPath<GameObject>(variantPath);
            if (variant == null) return;
            foreach (var collider in variant.GetComponentsInChildren<Collider>(true).Where(PrefabUtility.IsAddedComponentOverride))
                if (PrefabUtility.GetCorrespondingObjectFromSource(collider.gameObject) == volume)
                    found.Said.Add(variantPath + ": " + NamePath(collider.transform, variant.transform) + " has a " + collider.GetType().Name + " added by hand, and the export gives it a "
                        + (node.Box != null ? nameof(BoxCollider) : nameof(MeshCollider)) + " of its shape: it has both. Take away the one that is too much");
        }

        // A collider added on the variant keeps its size when the shape of its piece changes. Only the variant is
        // looked at, and every piece of a model that changes when the build does not say the box of its shape.
        // A MeshCollider of a mesh of the model follows it, and what refers to a mesh that goes stops.
        void Colliders(Export.Findings found, string path, IEnumerable<GameObject> objects, string model)
        {
            var variantPath = AssetDatabase.GUIDToAssetPath(records[path].Variant);
            var variant = AssetDatabase.LoadAssetAtPath<GameObject>(variantPath);
            var drawn = new HashSet<GameObject>(objects.Where(o => o.GetComponent<MeshFilter>() != null));
            foreach (var collider in variant.GetComponentsInChildren<Collider>(true).Where(PrefabUtility.IsAddedComponentOverride))
                if (!(collider is MeshCollider m && m.sharedMesh != null && AssetDatabase.GetAssetPath(m.sharedMesh) == model)
                    && drawn.Contains(PrefabUtility.GetCorrespondingObjectFromSource(collider.gameObject)))
                    found.Said.Add(variantPath + ": " + NamePath(collider.transform, variant.transform) + " has a " + collider.GetType().Name
                        + " added by hand, which keeps its size while the model " + model + " changes. Look at it");
        }

        // What is in memory only is not on the disk, where what refers to a piece is looked for: a scene, a
        // prefab opened alone, an asset of the project. Those of the package are read again before the export.
        void Unsaved(Export.Findings found)
        {
            const string ToDo = ": it has changes that are not saved, which the check cannot read. Save them, or let them go, then export again";
            var paths = new SortedSet<string>(StringComparer.Ordinal);
            for (var i = 0; i < SceneManager.sceneCount; i++)
            {
                var scene = SceneManager.GetSceneAt(i);
                // A scene that has no file yet is not looked at: nothing on the disk refers to it.
                if (scene.isDirty && scene.path.Length > 0) paths.Add(scene.path);
            }
            var stage = PrefabStageUtility.GetCurrentPrefabStage();
            if (stage != null && stage.scene.isDirty) paths.Add(stage.assetPath);
            var own = new HashSet<string>(Own());
            foreach (var path in Dirty().Select(o => AssetDatabase.GetAssetPath(o)).Where(p => !own.Contains(p) && !p.StartsWith(folders.Generated + "/", StringComparison.Ordinal)))
                paths.Add(path);
            foreach (var path in paths) found.Stops.Add(path + ToDo);
        }

        // The assets of Assets/ that are changed in memory and not saved.
        static IEnumerable<UnityEngine.Object> Dirty() =>
            Resources.FindObjectsOfTypeAll<UnityEngine.Object>().Where(o => EditorUtility.IsPersistent(o) && EditorUtility.IsDirty(o)
                && AssetDatabase.GetAssetPath(o).StartsWith("Assets/", StringComparison.Ordinal));

        // What somebody else changed in memory of a file of the package, and could not save, is let go of: the
        // export reads the file as it is on the disk, and never writes that. An object of a prefab is read
        // from the disk as it is opened.
        public void ReadAgain()
        {
            var own = new HashSet<string>(Own());
            foreach (var o in Dirty().Where(o => !(o is GameObject) && !(o is Component) && own.Contains(AssetDatabase.GetAssetPath(o))).ToList())
                Resources.UnloadAsset(o);
        }

        // A base that was lost is made again from the build, and its variant waits for it: what the variant, or
        // any file, holds of an object that the build no longer has is lost then. Such an object is told by the
        // guid of the base and an id that no identity of the build gives.
        void Lost(Export.Findings found)
        {
            List<string> own = null;
            foreach (var output in build.Outputs.Where(o => variants.ContainsKey(o.Id)))
            {
                var guid = Ids.Guid("base", output.Id);
                var owner = "base\n" + output.Id;
                // 100100000 is the prefab itself, which a variant names as its source.
                var kept = new HashSet<long> { 100100000 };
                // The collider that a volume had when its shape was of the other kind. It has one again, which what
                // the project took away there would not take away.
                var others = new HashSet<long>();
                if (HoldsPieces && output.IsForGame) kept.Add(Ids.FileId(owner, "", PiecesComponent));
                foreach (var node in output.Nodes)
                {
                    if (node.Kind != "occurrence")
                    {
                        kept.Add(Ids.FileId(owner, node.Id, typeof(GameObject).FullName));
                        kept.Add(Ids.FileId(owner, node.Id, typeof(Transform).FullName));
                        if (Shaped(node))
                        {
                            kept.Add(Ids.FileId(owner, node.Id, (node.Box != null ? typeof(BoxCollider) : typeof(MeshCollider)).FullName));
                            others.Add(Ids.FileId(owner, node.Id, (node.Box != null ? typeof(MeshCollider) : typeof(BoxCollider)).FullName));
                        }
                        if (node.MeshNode == null) continue;
                        kept.Add(Ids.FileId(owner, node.Id, typeof(MeshFilter).FullName));
                        kept.Add(Ids.FileId(owner, node.Id, typeof(MeshRenderer).FullName));
                        continue;
                    }
                    var instance = Ids.FileId(owner, node.Id, "PrefabInstance");
                    kept.Add(instance);
                    foreach (var o in AssetDatabase.LoadAllAssetsAtPath(AssetDatabase.GUIDToAssetPath(VariantGuid(node.Output))).Where(o => o != null))
                        kept.Add(Ids.Stripped(instance, Local(o)));
                }
                if (!Indexed().TryGetValue(guid, out var files)) continue;
                own ??= Own();
                foreach (var file in files.Where(f => !own.Contains(f)))
                {
                    var text = File.ReadAllText(file);
                    var taken = Taken.Matches(text).Cast<Match>().ToList();
                    var lost = Reference.Matches(text).Cast<Match>()
                        .Where(m => m.Groups[3].Value == guid && long.TryParse(m.Groups[2].Value, out var id) && !kept.Contains(id))
                        // What the project took away there is not lost.
                        .Where(m => others.Contains(long.Parse(m.Groups[2].Value)) || !taken.Any(t => m.Index >= t.Index && m.Index < t.Index + t.Length))
                        .Select(m => m.Groups[2].Value).Distinct().ToList();
                    if (lost.Count > 0)
                        found.Stops.Add(file + ": it holds objects of the base of \"" + output.Id + "\" that the build no longer has (fileID " + string.Join(", ", lost)
                            + "). That base is not there, and is made again without them. Take that away there, or keep those pieces in the script, then export again");
                }
            }
        }

        // The names from the root, which tell apart two objects of one name.
        static string NamePath(Transform t, Transform root)
        {
            var steps = new List<string>();
            for (; t != root && t != null; t = t.parent) steps.Insert(0, t.name);
            return string.Join("/", steps);
        }

        const string AddedOn = "something is added there on";

        sealed class Hit
        {
            public string File, What, Property;
            // In a scene, the closest object that has a name.
            public string Object;
            public Piece Piece;
        }

        // One of a list has no key of its own. Unity cuts a long one over two lines, unless the project keeps
        // them whole (Project Settings › Editor).
        static readonly Regex Reference = new Regex(@"(?:\b(\w+):\s+)?\{fileID: (-?\d+),\s+guid: ([0-9a-f]{32}),\s+type: -?\d+\}(?:\s+propertyPath: ([^\r\n]+))?");
        // What a variant takes away of its base.
        static readonly Regex Taken = new Regex(@"^( *)m_Removed(?:Components|GameObjects):\r?\n(?:\1(?:- | ).*(?:\r?\n|\z))*", RegexOptions.Multiline);

        // Each file of the project that refers to an object of a piece, in its text: the base, and every
        // prefab that holds it, a variant, an assembly, their variants, as deep as they go. The files of the
        // package are not looked at for what they refer to: they place variants, never pieces.
        List<Hit> Search(List<Piece> pieces)
        {
            // Each object of a piece that goes, with what it holds; the place only of one that moves, which what is
            // added under it refers to as well.
            var of = new Dictionary<UnityEngine.Object, Piece>();
            foreach (var piece in pieces.Where(p => p.Goes && p.Only == null).OrderBy(p => p.Path.Count(c => c == '/')))
                foreach (var t in piece.Object.GetComponentsInChildren<Transform>(true))
                {
                    of[t.gameObject] = piece;
                    foreach (var c in t.GetComponents<Component>().Where(c => c != null)) of[c] = piece;
                }
            foreach (var piece in pieces.Where(p => p.Only != null))
                foreach (var o in piece.Only) of[o] = piece;
            foreach (var piece in pieces.Where(p => !p.Goes && p.Only == null))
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
            var index = Indexed();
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
                var refs = new List<(Match Match, UnityEngine.Object Object, bool Taken)>();
                foreach (Match m in Reference.Matches(text))
                    if (long.TryParse(m.Groups[2].Value, out var id) && ids.TryGetValue((m.Groups[3].Value, id), out var o))
                        refs.Add((m, o, taken.Any(t => m.Index >= t.Index && m.Index < t.Index + t.Length)));
                // What the project took away there goes with what it holds, and with what is left of its changes.
                var gone = refs.Where(r => r.Taken).Select(r => r.Object).ToList();
                bool Gone(UnityEngine.Object o) =>
                    gone.Any(g => g == o || g is GameObject held && (o as GameObject ?? (o as Component)?.gameObject) is GameObject go && go.transform.IsChildOf(held.transform));
                var best = new Dictionary<Piece, Hit>();
                var scene = file.EndsWith(".unity", StringComparison.OrdinalIgnoreCase) ? new SceneText(text) : null;
                foreach (var (m, o, isTaken) in refs)
                {
                    // It was taken away there, and the build takes it away too: nothing is lost.
                    if ((isTaken || Gone(o)) && !of[o].Again) continue;
                    var key = m.Groups[1].Value;
                    // Unity puts a path that has brackets between quotes.
                    var property = key == "target" && m.Groups[4].Success ? m.Groups[4].Value.Trim().Trim('\'') : null;
                    var hit = new Hit
                    {
                        File = file,
                        Piece = of[o],
                        Property = property,
                        What = key == "targetCorrespondingSourceObject" ? AddedOn : property != null ? "a value is changed there (" + property + ") on"
                            : isTaken ? "something is taken away there from" : "it refers to",
                        Object = scene?.ObjectAt(scene.UseOf(m.Index) ?? m.Index),
                    };
                    // What is added says most, then a change. A place is said for each value.
                    if (!hit.Piece.Goes) hits.Add(hit);
                    else if (!best.TryGetValue(hit.Piece, out var known) || Rank(hit) > Rank(known)) best[hit.Piece] = hit;
                }
                hits.AddRange(best.Values);
            }
            return hits;
        }

        // The objects of the text of a scene, which is read and not opened. A document is an object, a
        // component, or an instance of a prefab; one that is stripped is of an instance, and has no name.
        sealed class SceneText
        {
            static readonly Regex Head = new Regex(@"^--- !u!(\d+) &(-?\d+)", RegexOptions.Multiline);
            static readonly Regex Name = new Regex(@"^  m_Name: ([^\r\n]*)", RegexOptions.Multiline);
            // That of an instance: what its root is named there.
            static readonly Regex Renamed = new Regex(@"propertyPath: m_Name\r?\n\s*value: ([^\r\n]*)");
            static readonly Regex Holder = new Regex(@"^ +(m_GameObject|m_PrefabInstance|m_TransformParent|m_Father): \{fileID: (-?\d+)\}", RegexOptions.Multiline);
            static readonly Regex Stripped = new Regex(@"\A--- !u!\d+ &-?\d+ stripped");
            // GameObject, Transform, RectTransform, PrefabInstance.
            static readonly Regex Holds = new Regex(@"\A--- !u!(?:1|4|224|1001) ");
            readonly string text;
            readonly List<(int At, string Id)> heads = new List<(int, string)>();
            readonly Dictionary<string, int> of = new Dictionary<string, int>();

            public SceneText(string text)
            {
                this.text = text;
                foreach (Match m in Head.Matches(text))
                {
                    of[m.Groups[2].Value] = heads.Count;
                    heads.Add((m.Index, m.Groups[2].Value));
                }
            }

            // Unity writes what a scene uses of an instance once, stripped, and each object that uses it refers to that. Where the first
            // of them is: null when none does, as for what is added there.
            public int? UseOf(int at)
            {
                var (used, head) = Document(heads.FindLastIndex(h => h.At <= at));
                if (!Stripped.IsMatch(used)) return null;
                foreach (Match m in new Regex(@"\{fileID: " + Regex.Escape(head) + @"\}").Matches(text))
                {
                    var (user, _) = Document(heads.FindLastIndex(h => h.At <= m.Index));
                    // An object, a transform and an instance only say what they hold, and what holds them.
                    if (Stripped.IsMatch(user) || Holds.IsMatch(user)) continue;
                    // Nor is a component that is added to it.
                    var line = text.LastIndexOf('\n', m.Index) + 1;
                    if (text.IndexOf("m_GameObject:", line, m.Index - line, StringComparison.Ordinal) >= 0) continue;
                    return m.Index;
                }
                return null;
            }

            (string Body, string Id) Document(int which)
            {
                if (which < 0) return ("", "");
                var end = which + 1 < heads.Count ? heads[which + 1].At : text.Length;
                return (text.Substring(heads[which].At, end - heads[which].At), heads[which].Id);
            }

            // The name of the closest object of what is written there: itself, the object of a component,
            // or what holds an instance.
            public string ObjectAt(int at)
            {
                var document = heads.FindLastIndex(h => h.At <= at);
                for (var steps = 0; document >= 0 && steps < 32; steps++)
                {
                    var (body, _) = Document(document);
                    var name = body.StartsWith("--- !u!1 ", StringComparison.Ordinal) ? Name.Match(body) : Renamed.Match(body);
                    if (name.Success) return name.Groups[1].Value.Trim().Trim('\'', '"');
                    var holder = Holder.Matches(body).Cast<Match>().Select(m => m.Groups[2].Value).FirstOrDefault(id => id != "0" && of.ContainsKey(id));
                    if (holder == null) return null;
                    document = of[holder];
                }
                return null;
            }
        }

        static int Rank(Hit hit) => hit.What.StartsWith("something", StringComparison.Ordinal) ? 2 : hit.Property != null ? 1 : 0;

        Dictionary<string, List<string>> index;

        Dictionary<string, List<string>> Indexed() => index ??= Index();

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
