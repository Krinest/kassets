// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;
using UnityEditor;
using UnityEngine;

namespace Kassets
{
    // The generated folder of the settings is closed in the editor, to its own saves too: nothing in it is
    // edited, saved, moved or taken away, but by an export or a recovery. The folder itself may be moved or
    // taken away whole. A flag that is static: an editor that is killed in the middle of an export opens it
    // again as it starts.
    sealed class Protection : AssetModificationProcessor
    {
        internal static int Open;
        // What was not saved is said once.
        static readonly HashSet<string> told = new HashSet<string>(StringComparer.Ordinal);

        static bool Closed(string path)
        {
            if (Open > 0 || string.IsNullOrEmpty(path)) return false;
            var generated = Settings.instance.Folders.Generated;
            if (path.EndsWith(".meta", StringComparison.Ordinal)) path = path.Substring(0, path.Length - 5);
            return Names.InAssets(generated) && path.StartsWith(generated + "/", StringComparison.Ordinal);
        }

        static bool IsOpenForEdit(string[] paths, List<string> notEditable, StatusQueryOptions options)
        {
            var closed = paths.Where(Closed).ToList();
            notEditable.AddRange(closed);
            return closed.Count == 0;
        }

        static string[] OnWillSaveAssets(string[] paths)
        {
            var closed = paths.Where(Closed).ToList();
            var first = closed.Where(told.Add).ToList();
            if (first.Count > 0)
                Debug.LogWarning(Export.Trial + ": the generated folder is the package's, and is not saved by the editor: " + string.Join(", ", first)
                    + ". Change the build, or a variant, then export again (docs/unity.md)");
            return paths.Except(closed).ToArray();
        }

        static AssetMoveResult OnWillMoveAsset(string from, string to)
        {
            if (!Closed(from) && !Closed(to)) return AssetMoveResult.DidNotMove;
            Debug.LogWarning(Export.Trial + ": " + from + " is not moved to " + to + ": what is in the generated folder is the package's. Move the folder whole, and say it in Project Settings › Kassets");
            return AssetMoveResult.FailedMove;
        }

        static AssetDeleteResult OnWillDeleteAsset(string path, RemoveAssetOptions options)
        {
            if (!Closed(path)) return AssetDeleteResult.DidNotDelete;
            Debug.LogWarning(Export.Trial + ": " + path + " is not taken away: what is in the generated folder is the package's. Take it away outside Unity, with its .meta, and the export makes it again");
            return AssetDeleteResult.FailedDelete;
        }
    }
}
