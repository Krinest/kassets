// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using UnityEditor;
using UnityEngine;

namespace Kassets
{
    // An export that was stopped with the editor is put back when the editor starts, before anything
    // else, and before the next export when it could not be. The files are the work of the journal; what
    // Unity holds of them in memory and in Library is read again here.
    [InitializeOnLoad]
    static class Recovery
    {
        // The editor works in the folder of the project.
        public static string Root => Directory.GetCurrentDirectory();

        // What was put back, and that Unity has not read again. The session keeps it: the scripts may be
        // loaded once more before Unity can import. No path has the end of a line.
        const string Key = "Kassets.Recovery.Unread";
        static List<string> Unread
        {
            get => SessionState.GetString(Key, "").Split('\n').Where(path => path.Length > 0).ToList();
            set => SessionState.SetString(Key, string.Join("\n", value));
        }

        static Recovery()
        {
            // Unity has other processes on the project, which run this in the middle of an export: those that
            // import, and the secondary ones, as the Profiler in its own window.
            if (AssetDatabase.IsAssetImportWorkerProcess() || UnityEditor.MPE.ProcessService.level == UnityEditor.MPE.ProcessLevel.Secondary) return;
            var back = Unread;
            var known = back.Count;
            try
            {
                Journal.Recover(Root, back);
                if (back.Count > known) Debug.LogWarning(Export.Trial + ": the last export was stopped before its end. The project is put back as it was before it: export again");
            }
            catch (Exception e)
            {
                // Some files may be back all the same.
                Debug.LogError(Export.Trial + ": " + e.Message);
            }
            if (back.Count == 0) return;
            Unread = back;
            // The files are back at once. Assets cannot be imported while the editor starts.
            EditorApplication.delayCall += ReadUnread;
        }

        // Before an export: throws when an earlier one cannot be put back.
        public static void PutBack()
        {
            var back = Unread;
            try
            {
                Journal.Recover(Root, back);
            }
            finally
            {
                Unread = back;
                ReadUnread();
            }
        }

        static void ReadUnread()
        {
            var paths = Unread;
            if (paths.Count == 0) return;
            ReadAgain(paths);
            Unread = new List<string>();
        }

        // Unity reads again the files as they are on the disk. A material may have been changed in memory only,
        // and an import, even a forced one, leaves it so when the bytes did not change: it is let go of first.
        public static void ReadAgain(IEnumerable<string> paths)
        {
            Protection.Open++;
            try
            {
                AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
                foreach (var path in paths.Select(p => p.EndsWith(".meta", StringComparison.Ordinal) ? p.Substring(0, p.Length - 5) : p).Distinct().ToList())
                {
                    if (!path.StartsWith("Assets/", StringComparison.Ordinal) || !File.Exists(path)) continue;
                    if (AssetDatabase.GetMainAssetTypeAtPath(path) == typeof(Material)) Resources.UnloadAsset(AssetDatabase.LoadMainAssetAtPath(path));
                    AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
                }
            }
            finally
            {
                Protection.Open--;
            }
        }
    }
}
