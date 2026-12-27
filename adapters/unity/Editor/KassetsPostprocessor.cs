// SPDX-License-Identifier: MIT
using System.IO;
using System.Text.RegularExpressions;
using UnityEditor;
using UnityEditor.AssetImporters;
using UnityEngine;

namespace Kassets
{
    // What the importer does not take from the files of Kassets, given as they are imported, to those
    // files only (docs/unity.md).
    sealed class KassetsPostprocessor : AssetPostprocessor
    {
        // After the preprocessors of the pipelines, which make the material.
        public override int GetPostprocessOrder() => 1000;

        // The metal is in ReflectionFactor, which no preprocessor of Unity gives to a Standard or a Lit
        // material. KassetsTransparency is written by Kassets on each of its materials, by no other tool.
        void OnPreprocessMaterialDescription(MaterialDescription description, Material material, AnimationClip[] clips)
        {
            if (!description.TryGetProperty("KassetsTransparency", out string _)) return;
            if (description.TryGetProperty("ReflectionFactor", out float metal) && material.HasProperty("_Metallic"))
                material.SetFloat("_Metallic", metal);
        }

        static readonly Regex Picture = new Regex("^(.*)/([^/]+)_pieces/[^/]+_textures/[^/]+$");

        // A picture of Kassets is named after its content: one that changes is a new file, which keeps
        // nothing that was set by hand on the one before. The filter is the project's.
        void OnPreprocessTexture()
        {
            var filter = KassetsSettings.instance.filter;
            if (filter == PictureFilter.AsImported) return;
            var match = Picture.Match(assetPath);
            if (!match.Success || !File.Exists(match.Groups[1].Value + "/" + match.Groups[2].Value + ".json")) return;
            ((TextureImporter)assetImporter).filterMode =
                filter == PictureFilter.Point ? FilterMode.Point : filter == PictureFilter.Bilinear ? FilterMode.Bilinear : FilterMode.Trilinear;
        }
    }
}
