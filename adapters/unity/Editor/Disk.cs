// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using System.IO;
using System.Linq;
using UnityEditor;
using UnityEditorInternal;
using UnityEngine;

namespace Kassets
{
    // Every file that an export writes, and every .meta, goes through here, and only through here. The
    // journal is told of each file before it is touched, by the package or by Unity, and again when it was
    // written. What was written is listed.
    public sealed class Disk
    {
        public readonly List<string> Written = new List<string>();
        // The files that Unity may hold in memory otherwise than on the disk, when the export is stopped.
        public readonly List<string> Touched = new List<string>();
        readonly Journal journal;
        // The files of the step that is not ended, which the journal was told of, and when it last was.
        readonly HashSet<string> open = new HashSet<string>();
        bool grouped;
        System.DateTime told;
        // The files whose .meta was written and not imported yet, with its userData: Stamps imports them. The
        // importer that Unity gives may have lost it meanwhile, when what the file places was imported.
        readonly Dictionary<string, string> later = new Dictionary<string, string>();
        // A file that a step wrote is known as its own by its time, until a minute after the last line of the
        // journal (docs/unity.md): a step is ended well before.
        const double StepSeconds = 10;
        // How many files are imported together, and how large they are in all.
        const int Most = 100;
        const long MostBytes = 64L << 20;

        public Disk(Journal journal) { this.journal = journal; }

        // The writes of the work are one step of the journal: each file is told once, and its end is said
        // once. A step that grows old is ended, and the next write begins another.
        public void Step(System.Action work)
        {
            if (grouped)
            {
                work();
                return;
            }
            grouped = true;
            try
            {
                work();
            }
            finally
            {
                grouped = false;
            }
            End();
        }

        // Unity writes the .meta of a file that it imports when it has none or completes it: both are
        // about to change. Nothing else is written by an import, but for what a script of the project does.
        void Before(string path)
        {
            Touched.Add(path);
            Tell(path + ".meta", path);
        }

        void BeforeMeta(string path)
        {
            Touched.Add(path);
            Tell(path + ".meta");
        }

        void Tell(params string[] paths)
        {
            if (grouped && open.Count > 0 && (System.DateTime.UtcNow - told).TotalSeconds > StepSeconds) End();
            var fresh = paths.Where(open.Add).ToArray();
            if (fresh.Length == 0) return;
            journal.Before(fresh);
            told = System.DateTime.UtcNow;
        }

        // Files that the step is about to make, told at once: a flush of the journal for each would cost more.
        public void Will(params string[] paths)
        {
            Touched.AddRange(paths);
            Tell(paths.SelectMany(path => new[] { path + ".meta", path }).ToArray());
        }

        void After()
        {
            if (!grouped) End();
        }

        void End()
        {
            if (open.Count == 0) return;
            journal.After();
            open.Clear();
        }

        void Wrote(string path)
        {
            if (!Written.Contains(path)) Written.Add(path);
        }

        // A file of the project, written only when its bytes change. A new one is imported once with
        // the .meta that Unity makes, whose settings are those of a file put there by hand, then given
        // the guid of its identity before anything refers to it (docs/unity.md).
        public bool File(string path, byte[] bytes, string guid)
        {
            var exists = System.IO.File.Exists(path);
            if (exists && System.IO.File.ReadAllBytes(path).SequenceEqual(bytes)) return false;
            if (!exists) CheckGuid(path, guid);
            Before(path);
            System.IO.File.WriteAllBytes(path, bytes);
            Wrote(path);
            AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
            if (exists)
            {
                After();
                return true;
            }
            var meta = System.IO.File.ReadAllText(path + ".meta");
            var made = AssetDatabase.AssetPathToGUID(path);
            if (made != guid)
            {
                System.IO.File.WriteAllText(path + ".meta", meta.Replace("guid: " + made, "guid: " + guid));
                Wrote(path + ".meta");
                AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
                if (AssetDatabase.AssetPathToGUID(path) != guid) throw new Build.Error(path + ": Unity did not take the guid " + guid);
            }
            After();
            return true;
        }

        // A file of the project that is copied from the build, and what its importer is to be.
        public sealed class Copied
        {
            public string Path, Guid;
            // The file of the build. It is read when it is its turn: all of them may not fit in the memory.
            public string From;
            // Whether the importer is not as wanted, and what makes it so.
            public System.Func<AssetImporter, bool> Wrong;
            public System.Action<AssetImporter> Set;
        }

        // Files of the project, as File does, many at once: an import of each, one at a time, costs more than
        // the import itself. Those whose bytes change are written, then imported together. Then each new one
        // gets the guid of its identity, and each importer what it is to be, in its .meta, and they are
        // imported together once more: a model is never imported a third time for its settings.
        public void Files(IReadOnlyList<Copied> files)
        {
            foreach (var some in Several(files, f => new System.IO.FileInfo(f.From).Length)) Copy(some);
        }

        void Copy(List<Copied> files)
        {
            var written = files.Where(f => !Same(f)).ToList();
            var made = new HashSet<string>(written.Where(f => !System.IO.File.Exists(f.Path)).Select(f => f.Path));
            foreach (var f in written.Where(f => made.Contains(f.Path))) CheckGuid(f.Path, f.Guid);
            Touched.AddRange(written.Select(f => f.Path));
            Tell(written.SelectMany(f => new[] { f.Path + ".meta", f.Path }).ToArray());
            foreach (var f in written)
            {
                System.IO.File.WriteAllBytes(f.Path, System.IO.File.ReadAllBytes(f.From));
                Wrote(f.Path);
            }
            Import(written.Select(f => f.Path));
            End();

            var again = new List<(Copied file, AssetImporter importer, string guid, bool wrong)>();
            foreach (var f in files)
            {
                var importer = AssetImporter.GetAtPath(f.Path);
                var guid = made.Contains(f.Path) ? AssetDatabase.AssetPathToGUID(f.Path) : f.Guid;
                var wrong = f.Wrong(importer);
                if (guid != f.Guid || wrong) again.Add((f, importer, guid, wrong));
            }
            // All are told before the first is written: the import that follows may write each of them once more.
            Touched.AddRange(again.Select(a => a.file.Path));
            Tell(again.Select(a => a.file.Path + ".meta").ToArray());
            foreach (var (f, importer, guid, wrong) in again)
            {
                if (wrong)
                {
                    f.Set(importer);
                    AssetDatabase.WriteImportSettingsIfDirty(f.Path);
                }
                if (guid != f.Guid) System.IO.File.WriteAllText(f.Path + ".meta", System.IO.File.ReadAllText(f.Path + ".meta").Replace("guid: " + guid, "guid: " + f.Guid));
                Wrote(f.Path + ".meta");
            }
            Import(again.Select(a => a.file.Path));
            foreach (var f in files.Where(f => made.Contains(f.Path)))
                if (AssetDatabase.AssetPathToGUID(f.Path) != f.Guid) throw new Build.Error(f.Path + ": Unity did not take the guid " + f.Guid);
            End();
        }

        static bool Same(Copied f) =>
            System.IO.File.Exists(f.Path) && new System.IO.FileInfo(f.Path).Length == new System.IO.FileInfo(f.From).Length
            && System.IO.File.ReadAllBytes(f.Path).SequenceEqual(System.IO.File.ReadAllBytes(f.From));

        // Together, but never so many that their import takes a minute: the recovery would not know what Unity
        // writes at its end as the export's.
        static IEnumerable<List<T>> Several<T>(IEnumerable<T> all, System.Func<T, long> size)
        {
            var some = new List<T>();
            long bytes = 0;
            foreach (var one in all)
            {
                var more = size(one);
                if (some.Count > 0 && (some.Count == Most || bytes + more > MostBytes))
                {
                    yield return some;
                    some = new List<T>();
                    bytes = 0;
                }
                some.Add(one);
                bytes += more;
            }
            if (some.Count > 0) yield return some;
        }

        // Unity imports them once the last one is asked for.
        static void Import(IEnumerable<string> paths)
        {
            var list = paths.ToList();
            if (list.Count == 0) return;
            AssetDatabase.StartAssetEditing();
            try
            {
                foreach (var path in list) AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
            }
            finally
            {
                AssetDatabase.StopAssetEditing();
            }
        }

        // Unity gives another guid to one of two files that have the same, and what refers to that one is
        // lost: the second is never made.
        static void CheckGuid(string path, string guid)
        {
            var other = AssetDatabase.GUIDToAssetPath(guid);
            if (other.Length > 0 && other != path && System.IO.File.Exists(other))
                throw new Build.Error(path + " is not made: " + other + " already has its guid " + guid);
        }

        // Before the first import of a file that is about to be made.
        public void Meta(string path, string guid)
        {
            CheckGuid(path, guid);
            BeforeMeta(path);
            System.IO.File.WriteAllText(path + ".meta", "fileFormatVersion: 2\nguid: " + guid + "\n");
            Wrote(path + ".meta");
            After();
        }

        public void Folder(string path, string guid)
        {
            if (AssetDatabase.IsValidFolder(path)) return;
            var parent = Path.GetDirectoryName(path).Replace('\\', '/');
            if (!AssetDatabase.IsValidFolder(parent)) Folder(parent, Ids.Guid("folder", parent));
            Before(path);
            Directory.CreateDirectory(path);
            // A folder that was moved keeps its guid. Nothing refers to a folder: Unity gives one to this one.
            if (!AssetDatabase.IsValidFolder(AssetDatabase.GUIDToAssetPath(guid)))
                System.IO.File.WriteAllText(path + ".meta", "fileFormatVersion: 2\nguid: " + guid + "\nfolderAsset: yes\nDefaultImporter:\n  externalObjects: {}\n  userData: \n  assetBundleName: \n  assetBundleVariant: \n");
            Wrote(path + ".meta");
            AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport);
            After();
        }

        // The settings of an import, in the .meta. They are changed after the journal: an importer that
        // is changed in memory and not saved is written by the next import of its file.
        public void Importer<T>(T importer, System.Action<T> change) where T : AssetImporter
        {
            BeforeMeta(importer.assetPath);
            change(importer);
            Wrote(importer.assetPath + ".meta");
            importer.SaveAndReimport();
            After();
        }

        // The settings of an import, written in the .meta and imported with the fingerprints, by Stamps.
        public void ImporterLater<T>(T importer, System.Action<T> change) where T : AssetImporter
        {
            BeforeMeta(importer.assetPath);
            change(importer);
            AssetDatabase.WriteImportSettingsIfDirty(importer.assetPath);
            Wrote(importer.assetPath + ".meta");
            later[importer.assetPath] = importer.userData;
            After();
        }

        // The fingerprints of these files, written in their .meta, then imported together. Each is then read
        // again, as Stamp does, for what Unity wrote as it imported it.
        public void Stamps(IEnumerable<string> paths)
        {
            // In one group: a file that waits for its fingerprints may place one of another group.
            var list = paths.ToList();
            var marks = new List<(AssetImporter importer, string text)>();
            foreach (var path in list)
            {
                var importer = AssetImporter.GetAtPath(path);
                if (importer == null) continue;
                if (later.TryGetValue(path, out var kept)) importer.userData = kept;
                var text = Fingerprint.Mark(importer.userData, path, System.IO.File.ReadAllBytes(path), System.IO.File.ReadAllText(path + ".meta"));
                if (importer.userData != text) marks.Add((importer, text));
            }
            var imported = marks.Select(m => m.importer.assetPath).Union(list.Where(later.Remove)).ToList();
            Touched.AddRange(imported);
            Tell(imported.Select(path => path + ".meta").ToArray());
            foreach (var (importer, text) in marks)
            {
                importer.userData = text;
                AssetDatabase.WriteImportSettingsIfDirty(importer.assetPath);
                Wrote(importer.assetPath + ".meta");
            }
            Import(imported);
            foreach (var path in list) Stamp(path);
            End();
        }

        // The fingerprints of a file and of its .meta, in its userData. Unity may complete the .meta as it
        // imports it: it is read again until it holds.
        public void Stamp(string path)
        {
            for (var i = 0; i < 3; i++)
            {
                var importer = AssetImporter.GetAtPath(path);
                if (importer == null) return;
                var text = Fingerprint.Mark(importer.userData, path, System.IO.File.ReadAllBytes(path), System.IO.File.ReadAllText(path + ".meta"));
                if (importer.userData == text) return;
                Importer(importer, x => x.userData = text);
            }
            throw new Build.Error(path + ": Unity writes its .meta again each time it reads it, and its fingerprint cannot be kept");
        }

        // A prefab, from objects in memory, or from contents opened with LoadPrefabContents.
        public void Prefab(GameObject root, string path)
        {
            Before(path);
            PrefabUtility.SaveAsPrefabAsset(root, path, out var saved);
            if (!saved) throw new Build.Error(path + " could not be saved");
            Wrote(path);
            After();
        }

        // A new material, its text written whole.
        public void NewMaterial(Material material, string path, string guid)
        {
            Meta(path, guid);
            Save(material, path, true);
            HaveSharedIds(path, guid);
            After();
        }

        // An asset that the package alone writes, from an object in memory, new or over the one that is there: that one
        // keeps its guid, and nothing of it is changed in memory before its file is.
        public void Whole(Object asset, string path, string guid, bool text)
        {
            if (!System.IO.File.Exists(path)) Meta(path, guid);
            Save(asset, path, text);
            After();
        }

        // The file written whole: AssetDatabase.CreateAsset would give it a guid of its own. Unity gives nothing back when
        // it cannot write, and the file of before would be taken for the new one: it writes a file apart, whose bytes
        // are then put there by a write that throws.
        void Save(Object asset, string path, bool text)
        {
            Before(path);
            var apart = FileUtil.GetUniqueTempPathInProject();
            try
            {
                InternalEditorUtility.SaveToSerializedFileAndForget(new[] { asset }, apart, text);
                if (!System.IO.File.Exists(apart)) throw new Build.Error(path + ": Unity could not write what is to be in it, in " + apart);
                System.IO.File.WriteAllBytes(path, System.IO.File.ReadAllBytes(apart));
            }
            finally
            {
                System.IO.File.Delete(apart);
            }
            Wrote(path);
            AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
        }

        // URP adds the version of its shaders to a material that it imports for the first time: an object with
        // an id drawn by lot, that it saves later. It is saved now, with an id that two clones have.
        static void HaveSharedIds(string path, string guid)
        {
            var added = AssetDatabase.LoadAllAssetsAtPath(path).Where(o => o != null && !(o is Material)).ToList();
            if (added.Count == 0) return;
            foreach (var o in added) AssetDatabase.SaveAssetIfDirty(o);
            var text = System.IO.File.ReadAllText(path);
            foreach (var o in added)
                if (AssetDatabase.TryGetGUIDAndLocalFileIdentifier(o, out string _, out long id))
                    text = text.Replace("&" + id + "\n", "&" + Ids.FileId(guid, "", o.GetType().Name) + "\n");
            System.IO.File.WriteAllText(path, text);
            AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
            // Unity orders the objects of a file by their ids, when it saves them.
            var made = AssetDatabase.LoadMainAssetAtPath(path);
            EditorUtility.SetDirty(made);
            AssetDatabase.SaveAssetIfDirty(made);
        }

        // An asset that becomes as another object, which is in memory only. Nothing is written when it is so.
        public void Asset(Object asset, Object wanted)
        {
            if (EditorJsonUtility.ToJson(asset) == EditorJsonUtility.ToJson(wanted)) return;
            var path = AssetDatabase.GetAssetPath(asset);
            Before(path);
            EditorUtility.CopySerialized(wanted, asset);
            EditorUtility.SetDirty(asset);
            AssetDatabase.SaveAssetIfDirty(asset);
            Wrote(path);
            After();
        }
    }
}
