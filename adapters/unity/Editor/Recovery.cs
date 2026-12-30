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

        // What was put back at the start, and that Unity has not read again.
        static List<string> unread = new List<string>();

        static Recovery()
        {
            // Unity has other processes on the project, which run this in the middle of an export: those that
            // import, and the secondary ones, as the Profiler in its own window.
            if (AssetDatabase.IsAssetImportWorkerProcess() || UnityEditor.MPE.ProcessService.level == UnityEditor.MPE.ProcessLevel.Secondary) return;
            try
            {
                unread = Journal.Recover(Root);
            }
            catch (Exception e)
            {
                Debug.LogError(Export.Trial + ": " + e.Message);
            }
            if (unread.Count == 0) return;
            Debug.LogWarning(Export.Trial + ": the last export was stopped before its end. The project is put back as it was before it: export again");
            // The files are back at once. Assets cannot be imported while the editor starts.
            EditorApplication.delayCall += ReadUnread;
        }

        // Before an export: throws when an earlier one cannot be put back.
        public static void PutBack()
        {
            unread.AddRange(Journal.Recover(Root));
            ReadUnread();
        }

        static void ReadUnread()
        {
            if (unread.Count == 0) return;
            var paths = unread;
            unread = new List<string>();
            ReadAgain(paths);
        }

        // Unity reads again the files as they are on the disk. Each is imported even when its bytes did not
        // change: a material may have been changed in memory only.
        public static void ReadAgain(IEnumerable<string> paths)
        {
            AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            foreach (var path in paths.Select(p => p.EndsWith(".meta", StringComparison.Ordinal) ? p.Substring(0, p.Length - 5) : p).Distinct().ToList())
                if (path.StartsWith("Assets/", StringComparison.Ordinal) && File.Exists(path))
                    AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
        }
    }
}
