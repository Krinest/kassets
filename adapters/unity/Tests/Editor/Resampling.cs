// SPDX-License-Identifier: MIT
using UnityEditor;

namespace Kassets.Tests
{
    // A script of a project that changes how a model is imported, as it imports it: it resamples the clips of
    // the gate, while a test says so.
    public sealed class Resampling : AssetPostprocessor
    {
        public static bool On;

        void OnPreprocessModel()
        {
            if (On && assetPath.EndsWith("/gate.fbx", System.StringComparison.Ordinal)) ((ModelImporter)assetImporter).resampleCurves = true;
        }
    }
}
