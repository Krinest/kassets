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

        public Disk(Journal journal) { this.journal = journal; }

        // Unity writes the .meta of a file that it imports when it has none or completes it: both are
        // about to change. Nothing else is written by an import, but for what a script of the project does.
        void Before(string path)
        {
            Touched.Add(path);
            journal.Before(path + ".meta", path);
        }

        void BeforeMeta(string path)
        {
            Touched.Add(path);
            journal.Before(path + ".meta");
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
                journal.After();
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
            journal.After();
            return true;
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
            journal.After();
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
            journal.After();
        }

        // The settings of an import, in the .meta. They are changed after the journal: an importer that
        // is changed in memory and not saved is written by the next import of its file.
        public void Importer<T>(T importer, System.Action<T> change) where T : AssetImporter
        {
            BeforeMeta(importer.assetPath);
            change(importer);
            Wrote(importer.assetPath + ".meta");
            importer.SaveAndReimport();
            journal.After();
        }

        // The fingerprints of a file and of its .meta, in its userData. Unity may complete the .meta as it
        // imports it: it is read again until it holds.
        public void Stamp(string path)
        {
            for (var i = 0; i < 3; i++)
            {
                var importer = AssetImporter.GetAtPath(path);
                if (importer == null) return;
                var text = Fingerprint.Mark(importer.userData, System.IO.File.ReadAllBytes(path), System.IO.File.ReadAllText(path + ".meta"));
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
            journal.After();
        }

        // A new material, its text written whole: AssetDatabase.CreateAsset would give it a guid of its own.
        public void NewMaterial(Material material, string path, string guid)
        {
            Meta(path, guid);
            Before(path);
            InternalEditorUtility.SaveToSerializedFileAndForget(new Object[] { material }, path, true);
            Wrote(path);
            AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
            HaveSharedIds(path, guid);
            journal.After();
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
            journal.After();
        }
    }
}
