// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using UnityEditor;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace Kassets
{
    // The outline of a prefab from the camera of a picture that Kassets made, compared with the one of that picture
    // (docs/unity.md). Nothing is changed in the project: the prefab is read as an asset. An instance of it
    // would run its scripts.
    public static class Compare
    {
        [MenuItem("Tools/Kassets/Compare the selected prefab with a render")]
        static void FromMenu()
        {
            var prefab = AssetDatabase.GetAssetPath(Selection.activeGameObject);
            if (prefab.Length == 0)
            {
                Debug.LogError(Export.Trial + ": nothing was compared. Select a prefab in the Project window first.");
                return;
            }
            var render = EditorUtility.OpenFilePanel("What ka render " + Sight.Options + " said", "", "json");
            if (render.Length == 0) return;
            try
            {
                Run(render, prefab);
            }
            catch (Build.Error e)
            {
                Debug.LogError(Export.Trial + ": nothing was compared. " + e.Message);
            }
            catch (IOException e)
            {
                Debug.LogError(Export.Trial + ": " + e.Message);
            }
        }

        // Unity -batchmode -projectPath <project> -executeMethod Kassets.Compare.FromCommandLine
        //   -kassetsRender <json> -kassetsPrefab <Assets/….prefab> [-kassetsMost <%>]
        // The code is 0 once it is compared, 1 when more than -kassetsMost differs, 2 for an error.
        public static void FromCommandLine()
        {
            var code = 2;
            try
            {
                var most = double.PositiveInfinity;
                var limit = Option("-kassetsMost");
                if (limit != null && !(double.TryParse(limit, NumberStyles.Float, CultureInfo.InvariantCulture, out most) && most >= 0))
                    throw new Build.Error("-kassetsMost is a share in %, such as 0.5: " + limit);
                var render = Option("-kassetsRender") ?? throw new Build.Error("-kassetsRender is not given: the file of what ka render " + Sight.Options + " said");
                var prefab = Option("-kassetsPrefab") ?? throw new Build.Error("-kassetsPrefab is not given: the path of a prefab, such as Assets/Prefabs/yard.prefab");
                code = Run(render, prefab).Share > most ? 1 : 0;
                if (code == 1) Debug.LogError(Export.Trial + ": more than " + limit + " % of the outline differs.");
            }
            catch (Build.Error e)
            {
                Debug.LogError(Export.Trial + ": nothing was compared. " + e.Message);
            }
            catch (IOException e)
            {
                Debug.LogError(Export.Trial + ": " + e.Message);
            }
            catch (Exception e)
            {
                Debug.LogException(e);
            }
            EditorApplication.Exit(code);
        }

        // What follows an option of the command line of Unity, or null without it.
        static string Option(string name)
        {
            var given = Environment.GetCommandLineArgs();
            var at = Array.IndexOf(given, name);
            if (at < 0) return null;
            if (at + 1 == given.Length || given[at + 1].StartsWith("-", StringComparison.Ordinal)) throw new Build.Error(name + " has no value");
            return given[at + 1];
        }

        // render: the file that holds what ka render --json said, with its picture beside it. What differs is said in the
        // Console, and shown in a picture beside them: an IOException when that picture cannot be written.
        public static Difference Run(string render, string prefab)
        {
            render = Path.GetFullPath(render);
            var folder = Path.GetDirectoryName(render);
            var project = Application.dataPath.Substring(0, Application.dataPath.Length - "Assets".Length);
            foreach (var assets in new[] { "Assets/", "Packages/" })
                if ((folder.Replace('\\', '/') + "/").StartsWith(project + assets, StringComparison.OrdinalIgnoreCase))
                    throw new Build.Error(render + " is in " + assets + ", where the picture that is made beside it would be an asset of the project: move it out");
            var sight = Sight.Read(From(render, File.ReadAllText), render);
            var asset = AssetDatabase.LoadAssetAtPath<GameObject>(prefab);
            if (asset == null) throw new Build.Error(prefab + " is not a prefab of the project: its path begins with Assets/");
            var picture = Path.Combine(folder, Path.GetFileName(sight.Picture));
            var kassets = Of(picture, sight);
            var unity = Draw(asset, sight, out var others);

            var difference = Difference.Between(kassets, unity);
            var shown = Path.Combine(folder, Path.GetFileNameWithoutExtension(picture) + ".unity.png");
            var said = difference.Sentences();
            if (others > 0) said.Add(others + (others == 1 ? " renderer that draws no mesh of its own is" : " renderers that draw no mesh of their own are") + " not looked at.");
            var compared = Export.Trial + ": " + prefab + " and " + picture + ", from the same camera:\n" + string.Join("\n", said.Select(line => "- " + line));
            try
            {
                Show(difference, sight, shown);
            }
            catch (IOException)
            {
                Debug.Log(compared);
                throw;
            }
            Debug.Log(compared + "\nIn " + shown + ", what both have is grey, what Unity misses is red, what it has more is blue.");
            return difference;
        }

        static T From<T>(string path, Func<string, T> read)
        {
            try
            {
                return read(path);
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
            {
                throw new Build.Error(path + " cannot be read: " + e.Message);
            }
        }

        static Outline Of(string picture, Sight sight)
        {
            var texture = new Texture2D(2, 2, TextureFormat.RGBA32, false);
            try
            {
                if (!texture.LoadImage(From(picture, File.ReadAllBytes))) throw new Build.Error(picture + " is not a picture that Unity can read");
                if (texture.width != sight.Width || texture.height != sight.Height)
                    throw new Build.Error(picture + " is " + texture.width + " x " + texture.height + " pixels, and not " + sight.Width + " x " + sight.Height + " as its .json says: make both again");
                var outline = Of(texture);
                if (!outline.Seen.Contains(true)) throw new Build.Error(picture + " is empty: its camera does not see the model");
                if (!outline.Seen.Contains(false))
                    throw new Build.Error(picture + " has no outline: the model fills it, or it was not made with ka render " + Sight.Options);
                return outline;
            }
            finally
            {
                Object.DestroyImmediate(texture);
            }
        }

        // Where the opacity is not 0. The rows of Unity go up.
        static Outline Of(Texture2D texture)
        {
            int width = texture.width, height = texture.height;
            var pixels = texture.GetPixels32();
            var seen = new bool[pixels.Length];
            for (var i = 0; i < pixels.Length; i++) seen[(height - 1 - i / width) * width + i % width] = pixels[i].a > 0;
            return new Outline(width, height, seen);
        }

        // The outline of a prefab, drawn by the graphics card without any pipeline: the same in all of them.
        // others: how many renderers were passed over, those of a skin, of particles, of a text.
        public static Outline Draw(GameObject prefab, Sight sight, out int others)
        {
            if (SystemInfo.graphicsDeviceType == GraphicsDeviceType.Null) throw new Build.Error("Unity draws nothing without a graphics card: start it without -nographics");
            var flats = new List<Material>();
            var before = RenderTexture.active;
            var commands = new CommandBuffer();
            // As many samples as Kassets: what is thinner than a pixel is then seen by both.
            var target = new RenderTexture(sight.Width, sight.Height, 0, RenderTextureFormat.ARGB32, RenderTextureReadWrite.Linear) { antiAliasing = 4 };
            var texture = new Texture2D(sight.Width, sight.Height, TextureFormat.RGBA32, false);
            try
            {
                if (!target.Create()) throw new Build.Error("the graphics card cannot draw " + sight.Width + " x " + sight.Height + " pixels");
                commands.SetRenderTarget(target);
                commands.ClearRenderTarget(false, true, Color.clear);
                commands.SetViewProjectionMatrices(Matrix(sight.View()), Matrix(sight.Projection()));
                others = 0;
                foreach (var renderer in prefab.GetComponentsInChildren<Renderer>(true))
                {
                    if (!IsActive(renderer.transform) || !renderer.enabled || renderer.shadowCastingMode == ShadowCastingMode.ShadowsOnly) continue;
                    if (!(renderer is MeshRenderer) || !renderer.TryGetComponent<MeshFilter>(out var filter) || filter.sharedMesh == null)
                    {
                        others++;
                        continue;
                    }
                    var mesh = filter.sharedMesh;
                    var worn = renderer.sharedMaterials;
                    var place = renderer.transform.localToWorldMatrix;
                    for (var i = 0; i < worn.Length; i++)
                    {
                        var flat = Flat(worn[i], place.determinant < 0);
                        flats.Add(flat);
                        // Unity draws the last part of a mesh again for each material that is one too many.
                        commands.DrawMesh(mesh, place, flat, Math.Min(i, mesh.subMeshCount - 1), 0);
                    }
                }
                Graphics.ExecuteCommandBuffer(commands);
                RenderTexture.active = target;
                texture.ReadPixels(new Rect(0, 0, sight.Width, sight.Height), 0, 0, false);
                return Of(texture);
            }
            finally
            {
                RenderTexture.active = before;
                commands.Release();
                Object.DestroyImmediate(target);
                Object.DestroyImmediate(texture);
                flats.ForEach(Object.DestroyImmediate);
            }
        }

        // Nothing of an asset is active in a hierarchy: whether it would be in a scene is asked of each object above.
        static bool IsActive(Transform at)
        {
            for (; at != null; at = at.parent)
                if (!at.gameObject.activeSelf) return false;
            return true;
        }

        static Matrix4x4 Matrix(double[] rows)
        {
            var matrix = new Matrix4x4();
            for (var i = 0; i < 16; i++) matrix[i / 4, i % 4] = (float)rows[i];
            return matrix;
        }

        // The flat colour where a material draws: all of it when it is opaque, what its opacity leaves when it is cut out, and
        // wherever it is not wholly clear when it is seen through, as in the opacity of a picture of Kassets.
        static Material Flat(Material worn, bool isMirrored)
        {
            var flat = new Material(Shader.Find("Hidden/Kassets/Outline")) { hideFlags = HideFlags.HideAndDontSave };
            // Standard has no such value, and draws one side.
            var hidden = worn != null && worn.HasProperty("_Cull") ? (CullMode)worn.GetFloat("_Cull") : CullMode.Back;
            // A mirror turns the triangles over. In a scene Unity takes the other side for the front: a buffer of commands does not.
            if (isMirrored && hidden != CullMode.Off) hidden = hidden == CullMode.Back ? CullMode.Front : CullMode.Back;
            flat.SetFloat("_Cull", (float)hidden);
            // Unity draws a part without its material whole.
            if (worn == null) return flat;
            var isCut = worn.IsKeywordEnabled("_ALPHATEST_ON") && worn.HasProperty("_Cutoff");
            if (!isCut && worn.renderQueue <= (int)RenderQueue.GeometryLast) return flat;
            // Under half a step of a picture of 8 bits, Kassets writes 0.
            flat.SetFloat("_Least", isCut ? worn.GetFloat("_Cutoff") : 0.5f / 255);
            // The names of URP first: its Lit has those of Standard too, for old scripts.
            var map = new[] { "_BaseMap", "_MainTex" }.FirstOrDefault(worn.HasProperty);
            if (map != null && worn.GetTexture(map) != null)
            {
                flat.SetTexture("_Map", worn.GetTexture(map));
                flat.SetTextureScale("_Map", worn.GetTextureScale(map));
                flat.SetTextureOffset("_Map", worn.GetTextureOffset(map));
            }
            var color = new[] { "_BaseColor", "_Color" }.FirstOrDefault(worn.HasProperty);
            if (color != null) flat.SetFloat("_Opacity", worn.GetColor(color).a);
            return flat;
        }

        static void Show(Difference difference, Sight sight, string path)
        {
            var colors = new Dictionary<Difference.Kind, Color32>
            {
                { Difference.Kind.Nothing, new Color32(0, 0, 0, 0) },
                { Difference.Kind.Same, new Color32(150, 150, 150, 255) },
                { Difference.Kind.Missing, new Color32(220, 40, 40, 255) },
                { Difference.Kind.Added, new Color32(40, 90, 230, 255) },
            };
            var pixels = new Color32[difference.Kinds.Length];
            for (var i = 0; i < pixels.Length; i++) pixels[(sight.Height - 1 - i / sight.Width) * sight.Width + i % sight.Width] = colors[difference.Kinds[i]];
            var texture = new Texture2D(sight.Width, sight.Height, TextureFormat.RGBA32, false);
            try
            {
                texture.SetPixels32(pixels);
                File.WriteAllBytes(path, texture.EncodeToPNG());
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
            {
                throw new IOException(path + " cannot be written: " + e.Message);
            }
            finally
            {
                Object.DestroyImmediate(texture);
            }
        }
    }
}
