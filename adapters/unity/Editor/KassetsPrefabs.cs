// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using Object = UnityEngine.Object;

namespace Kassets
{
    public sealed class Result
    {
        public string Description;
        public Plan Plan;
        public string Error;
        public bool Written;

        public bool Ok => Error == null;

        public IEnumerable<string> Lines()
        {
            if (Error != null) { yield return Description + ": " + Error; yield break; }
            foreach (var piece in Plan.NewPrefabs) yield return Plan.PrefabName(piece) + ": added";
            foreach (var change in Plan.Changes) yield return change.ToString();
            foreach (var note in Plan.Notes) yield return note;
            if (Plan.Empty) yield return "nothing to do: the prefabs are as the description says";
        }
    }

    // Turns a description into prefabs, when it is asked: the plan first, then what it says. Nothing
    // is made again from nothing (docs/unity.md): each prefab is opened, changed in place, and saved
    // only when something in it changed.
    public static class KassetsPrefabs
    {
        // What an import of the description would do, without writing anything.
        public static Result Plan(string description)
        {
            Session.Open(description, out var result);
            return result;
        }

        public static Result Make(string description)
        {
            var session = Session.Open(description, out var result);
            if (session == null) return result;
            try
            {
                session.Apply(result);
            }
            catch (Exception e)
            {
                result.Error = "nothing was changed: " + e.Message;
                result.Written = false;
            }
            return result;
        }

        // For the batch mode: Unity -batchmode -nographics -quit -projectPath <project>
        //   -executeMethod Kassets.KassetsPrefabs.MakeFromCommandLine -kassetsDescription Assets/street.json
        // with -kassetsPlan to only say what would be done.
        public static void MakeFromCommandLine()
        {
            var args = Environment.GetCommandLineArgs();
            var at = Array.IndexOf(args, "-kassetsDescription");
            if (at < 0 || at + 1 >= args.Length)
            {
                Debug.LogError("Kassets: -kassetsDescription <path of the description> is missing");
                EditorApplication.Exit(2);
                return;
            }
            var result = args.Contains("-kassetsPlan") ? Plan(args[at + 1]) : Make(args[at + 1]);
            foreach (var line in result.Lines()) Debug.Log("Kassets: " + line);
            EditorApplication.Exit(result.Ok ? 0 : 1);
        }

        [MenuItem("Assets/Kassets/Make the prefabs…", true)]
        static bool CanOpen() => Selected() != null;

        [MenuItem("Assets/Kassets/Make the prefabs…", false, 2000)]
        static void Open() => KassetsWindow.Open(Selected());

        static string Selected()
        {
            var path = AssetDatabase.GetAssetPath(Selection.activeObject);
            return path.EndsWith(".json", StringComparison.OrdinalIgnoreCase) ? path : null;
        }
    }

    sealed class Session
    {
        string descriptionPath, dir, name, folder, assetPath;
        Description d;
        KassetsAssembly asset;
        readonly Dictionary<string, GameObject> replacements = new Dictionary<string, GameObject>(StringComparer.Ordinal);
        Plan plan;

        string PrefabPath(string piece) =>
            piece == d.Root.Piece ? dir + "/" + name + ".prefab" : folder + "/" + Description.PieceName(piece) + ".prefab";

        string ModelPath(string piece) => dir + "/" + piece;

        bool Replaced(string piece) => piece != d.Root.Piece && replacements.ContainsKey(Description.PieceName(piece));

        string Source(string piece) =>
            Replaced(piece) ? AssetDatabase.GetAssetPath(replacements[Description.PieceName(piece)]) : PrefabPath(piece);

        public static Session Open(string description, out Result result)
        {
            result = new Result { Description = description };
            var s = new Session();
            result.Error = s.Prepare(description, result);
            return result.Error == null ? s : null;
        }

        // Everything is read and checked here, before anything is written.
        string Prepare(string description, Result result)
        {
            descriptionPath = (description ?? "").Replace('\\', '/');
            if (!descriptionPath.StartsWith("Assets/") || !descriptionPath.EndsWith(".json", StringComparison.OrdinalIgnoreCase))
                return "a description is a .json file in Assets";
            d = Description.ReadFile(descriptionPath, out var error);
            if (d == null) return error;
            dir = Path.GetDirectoryName(descriptionPath).Replace('\\', '/');
            name = Path.GetFileNameWithoutExtension(descriptionPath);
            folder = dir + "/" + name + "_prefabs";
            assetPath = folder + "/kassets.asset";
            asset = AssetDatabase.LoadAssetAtPath<KassetsAssembly>(assetPath);
            if (asset != null)
                foreach (var r in asset.replacements)
                    if (r != null && !string.IsNullOrEmpty(r.piece) && r.prefab != null) replacements[r.piece] = r.prefab;

            var models = new Dictionary<string, GameObject>(StringComparer.Ordinal);
            foreach (var piece in d.Occurrences.Select(o => o.Piece).Distinct().Where(p => !Replaced(p)))
            {
                var model = AssetDatabase.LoadAssetAtPath<GameObject>(ModelPath(piece));
                if (model == null) return "the piece " + piece + " is not in the project, or Unity did not import it";
                models[piece] = model;
            }
            var byPath = d.Occurrences.ToDictionary(o => o.Path, StringComparer.Ordinal);
            foreach (var o in d.Occurrences.Skip(1))
            {
                var holder = byPath[o.Holder].Piece;
                if (Replaced(holder)) continue;
                if (Unity.FindPart(models[holder].transform, o.Parent) == null)
                    return o.Path + ": its parent " + o.Parent + " is not in the piece " + holder;
            }
            var root = AssetDatabase.LoadAssetAtPath<GameObject>(PrefabPath(d.Root.Piece));
            if (root != null)
            {
                var model = AssetDatabase.GetAssetPath(PrefabUtility.GetCorrespondingObjectFromSource(root));
                if (model != ModelPath(d.Root.Piece))
                    return name + ".prefab is made of " + model + ", and the assembly is now " + d.Root.Piece
                        + ": the model itself was given another piece, which this package does not follow yet";
            }

            var made = new List<Made>();
            var contents = new Dictionary<string, GameObject>(StringComparer.Ordinal);
            try
            {
                foreach (var record in asset != null ? asset.made : new List<KassetsAssembly.MadeObject>())
                {
                    var m = new Made { Holder = record.holder, Slot = record.slot, Given = Unity.PlaceOf(record) };
                    var obj = Unity.Find(record.target, contents);
                    if (obj != null && m.Given != null)
                    {
                        m.Now = Unity.PlaceOf(obj.transform);
                        m.Changed = Unity.HasChanges(obj);
                        m.Source = AssetDatabase.GetAssetPath(PrefabUtility.GetCorrespondingObjectFromSource(obj));
                    }
                    made.Add(m);
                }
            }
            finally
            {
                foreach (var c in contents.Values) PrefabUtility.UnloadPrefabContents(c);
            }
            var prefabs = new HashSet<string>(d.Occurrences.Select(o => o.Piece)
                .Where(p => AssetDatabase.LoadAssetAtPath<GameObject>(PrefabPath(p)) != null), StringComparer.Ordinal);
            plan = Kassets.Plan.Make(d, made, Source, replacements.Keys, prefabs);
            result.Plan = plan;
            return null;
        }

        public void Apply(Result result)
        {
            // A copy, so that an import that fails leaves the asset as it was in memory too.
            var records = (asset != null ? asset.made : new List<KassetsAssembly.MadeObject>()).Where(r => r != null)
                .Select(r => new KassetsAssembly.MadeObject { holder = r.holder, slot = r.slot, target = r.target, position = r.position, rotation = r.rotation, scale = r.scale })
                .ToList();
            var backup = new Dictionary<string, byte[]>(StringComparer.Ordinal);
            foreach (var path in plan.Holders.Select(PrefabPath).Append(assetPath).Where(File.Exists))
                backup[path] = File.ReadAllBytes(path);
            var created = new List<string>();
            try
            {
                if (!plan.Empty)
                {
                    if (!AssetDatabase.IsValidFolder(folder))
                    {
                        AssetDatabase.CreateFolder(dir, name + "_prefabs");
                        created.Add(folder);
                    }
                    MakePrefabs(created);
                    foreach (var holder in plan.Holders) Fill(holder, records);
                    if (asset == null)
                    {
                        asset = ScriptableObject.CreateInstance<KassetsAssembly>();
                        AssetDatabase.CreateAsset(asset, assetPath);
                        created.Add(assetPath);
                    }
                    asset.made = records.OrderBy(r => r.holder, StringComparer.Ordinal).ThenBy(r => r.slot, StringComparer.Ordinal).ToList();
                    EditorUtility.SetDirty(asset);
                    AssetDatabase.SaveAssetIfDirty(asset);
                    result.Written = true;
                }
            }
            catch
            {
                foreach (var file in backup) File.WriteAllBytes(file.Key, file.Value);
                for (var i = created.Count - 1; i >= 0; i--) AssetDatabase.DeleteAsset(created[i]);
                foreach (var file in backup.Keys) AssetDatabase.ImportAsset(file, ImportAssetOptions.ForceUpdate);
                throw;
            }
            // What is given to the pieces, once the prefabs are there.
            foreach (var piece in d.Occurrences.Select(o => o.Piece).Distinct(StringComparer.Ordinal).Where(p => !Replaced(p)))
                if (GiveMaterials(ModelPath(piece)) | MarkNormalMaps(ModelPath(piece))) result.Written = true;
        }

        // The prefab of a piece is a variant of its model.
        void MakePrefabs(List<string> created)
        {
            if (plan.NewPrefabs.Count == 0) return;
            var scene = EditorSceneManager.NewPreviewScene();
            try
            {
                foreach (var piece in plan.NewPrefabs)
                {
                    var model = AssetDatabase.LoadAssetAtPath<GameObject>(ModelPath(piece));
                    var instance = (GameObject)PrefabUtility.InstantiatePrefab(model, scene);
                    var path = PrefabPath(piece);
                    PrefabUtility.SaveAsPrefabAsset(instance, path, out var saved);
                    Object.DestroyImmediate(instance);
                    if (!saved) throw new Exception(path + " cannot be written");
                    created.Add(path);
                }
            }
            finally
            {
                EditorSceneManager.ClosePreviewScene(scene);
            }
        }

        void Fill(string holder, List<KassetsAssembly.MadeObject> records)
        {
            var changes = plan.Changes.Where(c => c.Holder == holder && c.Kind != Kind.Kept).ToList();
            if (changes.Count == 0) return;
            var path = PrefabPath(holder);
            var root = PrefabUtility.LoadPrefabContents(path);
            try
            {
                var placed = new List<KeyValuePair<KassetsAssembly.MadeObject, GameObject>>();
                foreach (var c in changes)
                {
                    var record = records.FirstOrDefault(r => r.holder == holder && r.slot == c.Slot);
                    var obj = record != null && record.target != null && AssetDatabase.GetAssetPath(record.target) == path
                        ? Unity.Follow(root.transform, Unity.Steps(record.target.transform)) : null;
                    if (c.Kind == Kind.Removed)
                    {
                        if (obj != null) Object.DestroyImmediate(obj);
                        records.Remove(record);
                        continue;
                    }
                    var source = AssetDatabase.LoadAssetAtPath<GameObject>(c.Source);
                    if (source == null) throw new Exception(c.Source + " is not there");
                    if (c.Kind == Kind.Added)
                    {
                        var parent = Unity.FindPart(root.transform, c.Parent);
                        if (parent == null) throw new Exception(c.Parent + " is not in " + path);
                        obj = (GameObject)PrefabUtility.InstantiatePrefab(source, parent);
                    }
                    else if (obj == null) throw new Exception(string.Join(", ", c.Paths) + " is not in " + path);
                    else if (c.Kind == Kind.Replaced)
                        PrefabUtility.ReplacePrefabAssetOfPrefabInstance(obj, source, InteractionMode.AutomatedAction);
                    obj.name = c.Key ?? obj.name;
                    Unity.Place(obj.transform, c.Place);
                    if (record == null)
                    {
                        record = new KassetsAssembly.MadeObject { holder = holder, slot = c.Slot };
                        records.Add(record);
                    }
                    record.position = c.Place.Position;
                    record.rotation = c.Place.Rotation;
                    record.scale = c.Place.Scale;
                    placed.Add(new KeyValuePair<KassetsAssembly.MadeObject, GameObject>(record, obj));
                }
                var steps = placed.Select(p => Unity.Steps(p.Value.transform)).ToList();
                PrefabUtility.SaveAsPrefabAsset(root, path, out var saved);
                if (!saved) throw new Exception(path + " cannot be written");
                var written = AssetDatabase.LoadAssetAtPath<GameObject>(path);
                for (var i = 0; i < placed.Count; i++) placed[i].Key.target = Unity.Follow(written.transform, steps[i]);
            }
            finally
            {
                PrefabUtility.UnloadPrefabContents(root);
            }
        }

        // A material of the project given to a name takes the place of the material of that name.
        bool GiveMaterials(string model)
        {
            if (asset == null || !(AssetImporter.GetAtPath(model) is ModelImporter importer)) return false;
            var map = importer.GetExternalObjectMap();
            var changed = false;
            foreach (var m in asset.materials.Where(m => m != null && !string.IsNullOrEmpty(m.name) && m.material != null))
            {
                var id = new AssetImporter.SourceAssetIdentifier(typeof(Material), m.name);
                if (map.TryGetValue(id, out var given) && given == m.material) continue;
                importer.AddRemap(id, m.material);
                changed = true;
            }
            if (changed) importer.SaveAndReimport();
            return changed;
        }

        // The importer reads a normal map as a colour: it is marked as what it is.
        static bool MarkNormalMaps(string model)
        {
            var changed = false;
            foreach (var material in AssetDatabase.LoadAllAssetsAtPath(model).OfType<Material>())
            {
                var texture = material.HasProperty("_BumpMap") ? material.GetTexture("_BumpMap") : null;
                if (texture == null || !(AssetImporter.GetAtPath(AssetDatabase.GetAssetPath(texture)) is TextureImporter importer)) continue;
                if (importer.textureType == TextureImporterType.NormalMap) continue;
                importer.textureType = TextureImporterType.NormalMap;
                importer.SaveAndReimport();
                changed = true;
            }
            return changed;
        }
    }

    // What the package does to objects of Unity.
    static class Unity
    {
        // Kassets is right-handed, Unity left-handed: X is mirrored, as the importer does to the pieces.
        public static void Place(Transform t, Place p)
        {
            t.localPosition = new Vector3((float)-p.Position[0], (float)p.Position[1], (float)p.Position[2]);
            t.localRotation = new Quaternion((float)p.Rotation[0], (float)-p.Rotation[1], (float)-p.Rotation[2], (float)p.Rotation[3]);
            t.localScale = new Vector3((float)p.Scale[0], (float)p.Scale[1], (float)p.Scale[2]);
        }

        public static Place PlaceOf(Transform t)
        {
            Vector3 p = t.localPosition, s = t.localScale;
            var q = t.localRotation;
            return new Place(new double[] { -p.x, p.y, p.z }, new double[] { q.x, -q.y, -q.z, q.w }, new double[] { s.x, s.y, s.z });
        }

        public static Place PlaceOf(KassetsAssembly.MadeObject r) =>
            r.position != null && r.position.Length == 3 && r.rotation != null && r.rotation.Length == 4 && r.scale != null && r.scale.Length == 3
                ? new Place(r.position, r.rotation, r.scale) : null;

        static bool IsOccurrence(Transform t) =>
            PrefabUtility.GetNearestPrefabInstanceRoot(t.gameObject) == t.gameObject || PrefabUtility.IsAddedGameObjectOverride(t.gameObject);

        // A part as the description names it: the root of the piece, then the names under it; `#2` is
        // the second of one name, and ~0 ~1 ~2 are ~ / #. What was placed or added in it is no part.
        public static Transform FindPart(Transform root, string path)
        {
            var steps = path.Split('/');
            var t = root;
            for (var i = 1; i < steps.Length && t != null; i++)
            {
                var step = steps[i];
                var rank = 1;
                var hash = step.LastIndexOf('#');
                if (hash >= 0)
                {
                    if (!int.TryParse(step.Substring(hash + 1), out rank)) return null;
                    step = step.Substring(0, hash);
                }
                step = step.Replace("~1", "/").Replace("~2", "#").Replace("~0", "~");
                Transform found = null;
                var n = 0;
                foreach (Transform child in t)
                    if (child.name == step && !IsOccurrence(child) && ++n == rank) { found = child; break; }
                t = found;
            }
            return t;
        }

        // Where an object is in its prefab, by the rank of each object under its parent: the contents
        // that LoadPrefabContents gives are the asset, in the same order.
        public static List<int> Steps(Transform t)
        {
            var steps = new List<int>();
            for (; t.parent != null; t = t.parent) steps.Insert(0, t.GetSiblingIndex());
            return steps;
        }

        public static GameObject Follow(Transform root, List<int> steps)
        {
            var t = root;
            foreach (var i in steps)
            {
                if (i >= t.childCount) return null;
                t = t.GetChild(i);
            }
            return t.gameObject;
        }

        // The object of a prefab asset, in the contents of that prefab, which are loaded once.
        public static GameObject Find(GameObject target, Dictionary<string, GameObject> contents)
        {
            if (target == null) return null;
            var path = AssetDatabase.GetAssetPath(target);
            if (string.IsNullOrEmpty(path)) return null;
            if (!contents.TryGetValue(path, out var root)) contents[path] = root = PrefabUtility.LoadPrefabContents(path);
            return Follow(root.transform, Steps(target.transform));
        }

        static bool IsPlace(string property) =>
            property.StartsWith("m_LocalPosition") || property.StartsWith("m_LocalRotation") || property.StartsWith("m_LocalScale")
            || property.StartsWith("m_LocalEulerAnglesHint") || property == "m_RootOrder" || property == "m_ConstrainProportionsScale";

        // Whether an occurrence holds something that the package did not put: its place and its name are its own.
        public static bool HasChanges(GameObject instance)
        {
            var source = PrefabUtility.GetCorrespondingObjectFromSource(instance);
            foreach (var m in PrefabUtility.GetPropertyModifications(instance) ?? new PropertyModification[0])
            {
                if (source != null && m.target == source.transform && IsPlace(m.propertyPath)) continue;
                if (source != null && m.target == source && m.propertyPath == "m_Name") continue;
                return true;
            }
            return PrefabUtility.GetAddedComponents(instance).Count > 0 || PrefabUtility.GetAddedGameObjects(instance).Count > 0
                || PrefabUtility.GetRemovedComponents(instance).Count > 0 || PrefabUtility.GetRemovedGameObjects(instance).Count > 0;
        }
    }
}
