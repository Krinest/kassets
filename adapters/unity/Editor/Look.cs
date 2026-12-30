// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using UnityEditor;
using UnityEngine;
using UnityEngine.Rendering;

namespace Kassets
{
    // A material of the description given to a URP Lit or a built-in Standard: only what changed is
    // set, and nothing is written when that is nothing. The texture coordinates of the FBX already hold the repeat
    // of the pictures.
    static class Look
    {
        // metal: the picture made of the orm picture of the material, or null (Exporter.MakeMetal).
        public static void Apply(Material material, MaterialEntry entry, Dictionary<string, Texture> pictures, Texture metal, bool urp)
        {
            var look = new Setter(material);
            look.Shader(urp ? "Universal Render Pipeline/Lit" : "Standard");
            var color = new Color((float)entry.Color[0], (float)entry.Color[1], (float)entry.Color[2], (float)entry.Color[3]);
            var emissive = new Color((float)entry.Emissive[0], (float)entry.Emissive[1], (float)entry.Emissive[2], 1);
            var lit = entry.EmissiveMap != null || emissive.r > 0 || emissive.g > 0 || emissive.b > 0;
            Texture Map(string id) => id == null ? null : pictures[id];

            look.Color(urp ? "_BaseColor" : "_Color", color);
            look.Texture(urp ? "_BaseMap" : "_MainTex", Map(entry.ColorMap));
            // With the picture, its values are in it: the metal of the material is not read, the smoothness of
            // Lit and the scale of Standard multiply its alpha.
            look.Float("_Metallic", (float)entry.Metallic);
            look.Float(urp ? "_Smoothness" : "_Glossiness", urp && metal != null ? 1 : 1 - (float)entry.Roughness);
            look.Float("_GlossMapScale", 1);
            look.Float("_SmoothnessTextureChannel", 0);
            look.Keyword("_SMOOTHNESS_TEXTURE_ALBEDO_CHANNEL_A", false);
            look.Texture("_MetallicGlossMap", metal);
            look.Keyword(urp ? "_METALLICSPECGLOSSMAP" : "_METALLICGLOSSMAP", metal != null);
            look.Texture("_OcclusionMap", metal);
            look.Float("_OcclusionStrength", 1);
            if (urp) look.Keyword("_OCCLUSIONMAP", metal != null);
            look.Texture("_BumpMap", Map(entry.NormalMap));
            look.Keyword("_NORMALMAP", entry.NormalMap != null);
            look.Color("_EmissionColor", lit ? emissive : Color.black);
            look.Texture("_EmissionMap", Map(entry.EmissiveMap));
            look.Keyword("_EMISSION", lit);
            // URP keeps _EMISSION only with a direct emission (BaseShaderGUI.SetMaterialKeywords).
            var flags = lit ? MaterialGlobalIlluminationFlags.RealtimeDirectEmission : MaterialGlobalIlluminationFlags.EmissiveIsBlack;
            if (material.globalIlluminationFlags != flags) { material.globalIlluminationFlags = flags; }

            var mask = entry.Transparency == "mask";
            var blend = entry.Transparency == "blend";
            if (entry.Transparency != "opaque" && !mask && !blend)
                Debug.LogWarning(Export.Trial + ": the material " + entry.Id + " is \"" + entry.Transparency + "\", which the package does not know: it is made opaque");
            look.Float("_Cutoff", mask ? (float)(entry.Cutoff ?? 0.5) : 0.5f);
            look.Keyword("_ALPHATEST_ON", mask);
            if (urp)
            {
                look.Float("_Surface", blend ? 1 : 0);
                look.Float("_Blend", 0);
                // With it, URP writes _SrcBlend and _ALPHAPREMULTIPLY_ON again in its own way each time it
                // reads a transparent material (BaseShaderGUI.SetupMaterialBlendModeInternal).
                look.Float("_BlendModePreserveSpecular", 0);
                look.Keyword("_ALPHAPREMULTIPLY_ON", false);
                look.Float("_AlphaClip", mask ? 1 : 0);
                look.Float("_SrcBlend", blend ? (float)BlendMode.SrcAlpha : (float)BlendMode.One);
                look.Float("_DstBlend", blend ? (float)BlendMode.OneMinusSrcAlpha : (float)BlendMode.Zero);
                look.Float("_ZWrite", blend ? 0 : 1);
                look.Keyword("_SURFACE_TYPE_TRANSPARENT", blend);
                look.Float("_Cull", entry.DoubleSided ? (float)CullMode.Off : (float)CullMode.Back);
            }
            else
            {
                // The Standard shader draws one side only, whatever is asked.
                look.Float("_Mode", blend ? 2 : mask ? 1 : 0);
                look.Float("_SrcBlend", blend ? (float)BlendMode.SrcAlpha : (float)BlendMode.One);
                look.Float("_DstBlend", blend ? (float)BlendMode.OneMinusSrcAlpha : (float)BlendMode.Zero);
                look.Float("_ZWrite", blend ? 0 : 1);
                look.Keyword("_ALPHABLEND_ON", blend);
            }
            look.Tag("RenderType", blend ? "Transparent" : mask ? "TransparentCutout" : "Opaque");
            var queue = blend ? (int)RenderQueue.Transparent : mask ? (int)RenderQueue.AlphaTest : -1;
            if (material.renderQueue != (queue < 0 ? material.shader.renderQueue : queue)) { material.renderQueue = queue; }
            // What the shader makes of these values, as URP does by itself each time it reads the material again.
            var editor = (MaterialEditor)Editor.CreateEditor(material);
            editor.customShaderGUI?.ValidateMaterial(material);
            Object.DestroyImmediate(editor);
        }

        sealed class Setter
        {
            readonly Material material;

            public Setter(Material material) { this.material = material; }

            public void Shader(string name)
            {
                if (material.shader != null && material.shader.name == name) return;
                material.shader = UnityEngine.Shader.Find(name);
            }

            public void Color(string name, Color value)
            {
                if (!material.HasProperty(name)) return;
                // A build has linear numbers, and Unity takes those of a colour as sRGB. A HDR one is left as it
                // is in a linear project (_EmissionColor of URP, not that of Standard).
                var flags = material.shader.GetPropertyFlags(material.shader.FindPropertyIndex(name));
                var isLeft = (flags & ShaderPropertyFlags.HDR) != 0 && QualitySettings.activeColorSpace == ColorSpace.Linear;
                if (!isLeft) value = value.gamma;
                if (material.GetColor(name) == value) return;
                material.SetColor(name, value);
            }

            public void Float(string name, float value)
            {
                if (!material.HasProperty(name)) return;
                // A linear project takes such a number as sRGB: the metal of Standard, not that of Lit.
                var flags = material.shader.GetPropertyFlags(material.shader.FindPropertyIndex(name));
                if ((flags & ShaderPropertyFlags.Gamma) != 0 && QualitySettings.activeColorSpace == ColorSpace.Linear)
                    value = Mathf.LinearToGammaSpace(value);
                if (material.GetFloat(name) == value) return;
                material.SetFloat(name, value);
            }

            public void Texture(string name, Texture value)
            {
                if (!material.HasProperty(name) || material.GetTexture(name) == value) return;
                material.SetTexture(name, value);
            }

            public void Keyword(string name, bool on)
            {
                if (material.IsKeywordEnabled(name) == on) return;
                if (on) material.EnableKeyword(name);
                else material.DisableKeyword(name);
            }

            public void Tag(string name, string value)
            {
                if (material.GetTag(name, false, "") == value) return;
                material.SetOverrideTag(name, value);
            }
        }
    }
}
