// SPDX-License-Identifier: MIT
#if KASSETS_PIECES
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.Compilation;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.TestTools;
using Object = UnityEngine.Object;

namespace Kassets.Tests
{
    // The pieces where a game has them: in a player, and in the sample that the Package Manager gives.
    public sealed partial class ExportTests
    {
        [Test]
        public void a_player_reads_the_pieces()
        {
            var target = EditorUserBuildSettings.activeBuildTarget;
            Assume.That(target == BuildTarget.StandaloneLinux64 || target == BuildTarget.StandaloneWindows64, "a player of the editor's own system, that the test starts");
            Assume.That(BuildPipeline.IsBuildTargetSupported(BuildTargetGroup.Standalone, target), "its build support is installed");
            ExportHeld();
            var names = new[] { "yard", "wall", "wall, mirrored" };
            // What the player reads by itself, to measure it apart from the scene.
            var measured = new[] { "yard", "wall" };
            AssetDatabase.CreateFolder(Root, "Resources");
            foreach (var name in measured) Assert.That(AssetDatabase.CopyAsset(Asset(name), Root + "/Resources/" + name + ".asset"), name);
            var scene = Root + "/Player.unity";
            var player = Path.Combine(Path.GetTempPath(), "player-of-the-tests-" + Guid.NewGuid().ToString("N"));
            var placed = names.Select(n => (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant(n)))).ToList();
            placed.Add(new GameObject("reads the pieces"));
            placed.Last().AddComponent<ReadsThePieces>().measured = measured;
            try
            {
                Assert.That(EditorSceneManager.SaveScene(placed[0].scene, scene, true), "the scene");
                placed.ForEach(Object.DestroyImmediate);
                placed.Clear();

                var game = Path.Combine(player, target == BuildTarget.StandaloneWindows64 ? "game.exe" : "game.x86_64");
                var report = BuildPipeline.BuildPlayer(new BuildPlayerOptions
                {
                    scenes = new[] { scene },
                    locationPathName = game,
                    target = target,
                    // What brings the assembly of ReadsThePieces.
                    options = BuildOptions.IncludeTestAssemblies,
                });
                Assert.That(report.summary.result, Is.EqualTo(UnityEditor.Build.Reporting.BuildResult.Succeeded), "the player is built");
                var files = report.packedAssets.SelectMany(p => p.contents).Where(c => c.sourceAssetPath.StartsWith(Root + "/Kassets/Pieces/")).Sum(c => (long)c.packedSize);
                var assembly = Directory.GetFiles(player, "Kassets.Pieces.dll", SearchOption.AllDirectories).Sum(f => new FileInfo(f).Length);
                Debug.Log($"the pieces add {files} bytes of files to the player, and {assembly} of their assembly");

                var log = Path.Combine(player, "log.txt");
                var start = new System.Diagnostics.ProcessStartInfo(game, $"-batchmode -nographics -logFile \"{log}\"") { UseShellExecute = false };
                // Without a display, a player that would open a window fails instead of showing it.
                start.EnvironmentVariables.Remove("DISPLAY");
                start.EnvironmentVariables.Remove("WAYLAND_DISPLAY");
                using (var process = System.Diagnostics.Process.Start(start))
                {
                    if (!process.WaitForExit(120000)) process.Kill();
                    Assert.That(process.HasExited && process.ExitCode == 0, "the player quits by itself");
                }
                var said = File.ReadAllText(log);
                foreach (var line in said.Split('\n').Where(l => l.StartsWith("measured "))) Debug.Log(line);
                Assert.That(said, Does.Not.Contain("Exception"));
                foreach (var name in names)
                {
                    Assert.That(said, Does.Contain(ReadsThePieces.FixingsLine(name, Pieces(name))), "the same fixings as in the editor, none for the walls");
                    foreach (var part in Pieces(name).parts)
                    {
                        Assert.That(said, Does.Contain(ReadsThePieces.Line(name, part)), "the same pieces and contacts as in the editor");
                        var runs = part.runs.Skip(part.pieces[0].runs.first).Take(part.pieces[0].runs.count).ToList();
                        Assert.That(said, Does.Contain(ReadsThePieces.MeshLine(name, part, runs.Sum(r => r.points.count), runs.Sum(r => r.triangles.count))), "the mesh of a piece");
                    }
                }
                Assert.That(said.Split('\n').Count(l => l.StartsWith("measured ")), Is.EqualTo(measured.Length));
            }
            finally
            {
                placed.ForEach(Object.DestroyImmediate);
                if (Directory.Exists(player)) Directory.Delete(player, true);
            }
        }

        [Serializable]
        sealed class PackageOfPieces
        {
            public SampleOfPieces[] samples;
        }

        [Serializable]
        sealed class SampleOfPieces
        {
            public string displayName, path;
        }

        // Compiled from where the package has it, as it is given, and loaded beside the tests: no asset is added to the
        // project, which would compile it again and reload everything.
        static IEnumerator Compile(string name, Action<System.Reflection.Assembly> does)
        {
            var package = UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(PiecesOfOutput).Assembly).resolvedPath;
            var sample = JsonUtility.FromJson<PackageOfPieces>(File.ReadAllText(Path.Combine(package, "package.json"))).samples.Single(s => s.displayName == name);
            var dll = Path.Combine(Path.GetTempPath(), "sample-" + Guid.NewGuid().ToString("N") + ".dll");
            var builder = new AssemblyBuilder(dll, Directory.GetFiles(Path.Combine(package, sample.path), "*.cs", SearchOption.AllDirectories))
            {
                // As the assemblies of the project are: Kassets.Pieces names the modules.
                referencesOptions = ReferencesOptions.UseEngineModules,
            };
            var messages = new List<CompilerMessage>();
            builder.buildFinished += (_, m) => messages.AddRange(m);
            Assert.That(builder.Build(), "the compilation starts");
            while (builder.status != AssemblyBuilderStatus.Finished) yield return null;
            Assert.That(messages.Where(m => m.type == CompilerMessageType.Error).Select(m => m.message), Is.Empty, "it compiles");
            does(System.Reflection.Assembly.Load(File.ReadAllBytes(dll)));
            File.Delete(dll);
        }

        [UnityTest]
        public IEnumerator the_sample_breaks_a_part()
        {
            Broken();
            Export.Run(folders);
            Type type = null;
            for (var compiling = Compile("Break a part", a => type = a.GetType("BrokenPart")); compiling.MoveNext();) yield return null;
            T Method<T>(string name) where T : Delegate => (T)Delegate.CreateDelegate(typeof(T), type.GetMethod(name));
            var hold = Method<Action<PartInPieces, ICollection<int>, GameObject, Material[]>>("Hold");
            var takeOff = Method<Func<PartInPieces, ICollection<int>, GameObject, Material[], GameObject>>("TakeOff");
            var cracksOf = Method<Func<PartInPieces, Mesh>>("CracksOf");

            var wall = (GameObject)PrefabUtility.InstantiatePrefab(Load(Variant("wall")));
            var made = new List<Object> { wall };
            try
            {
                var part = Pieces("wall").parts.Single();
                var body = wall.transform.Find(part.path).gameObject;
                var materials = body.GetComponent<MeshRenderer>().sharedMaterials;
                var whole = Together(part, All(part));
                made.Add(whole);
                var off = new HashSet<int> { 0 };
                var rest = new HashSet<int>(All(part).Skip(1));

                hold(part, rest, body, materials);
                var piece = takeOff(part, off, body, materials);
                var cracks = cracksOf(part);

                var held = body.GetComponent<MeshFilter>().sharedMesh;
                var fell = piece.GetComponent<MeshFilter>().sharedMesh;
                made.AddRange(new Object[] { piece, held, fell, cracks });
                made.AddRange(piece.GetComponents<MeshCollider>().Select(c => c.sharedMesh));
                Assert.That(Volume(held.vertices, held.triangles) + Volume(fell.vertices, fell.triangles), Is.EqualTo(Volume(whole.vertices, whole.triangles)).Within(1e-4).Percent, "what holds and what comes off are the whole wall");
                // Faces between two pieces would not change the volume: both sides are there.
                var together = Together(part, rest);
                made.Add(together);
                Assert.That(Area(held.vertices, held.triangles), Is.EqualTo(Area(together.vertices, together.triangles)).Within(1e-4).Percent, "nothing between the pieces that hold");
                Assert.That(Volume(fell.vertices, fell.triangles), Is.EqualTo(part.pieces[0].volume).Within(1e-3).Percent, "the piece that comes off");
                foreach (var (mesh, renderer) in new[] { (held, body.GetComponent<MeshRenderer>()), (fell, piece.GetComponent<MeshRenderer>()) })
                    Assert.That(renderer.sharedMaterials, Has.Length.EqualTo(mesh.subMeshCount).And.All.Not.Null, "a material for each sub-mesh");
                Assert.That(piece.transform.parent, Is.EqualTo(body.transform.parent));
                Assert.That(piece.transform.localPosition, Is.EqualTo(body.transform.localPosition));
                var collider = piece.GetComponents<MeshCollider>().Single();
                Assert.That(collider.convex, "a convex collider for the piece");
                Assert.That(collider.sharedMesh.triangles.Length, Is.EqualTo(3 * part.pieces[0].envelopeTriangles.count));
                Assert.That(cracks.GetIndices(0), Has.Length.EqualTo(part.cracks.Length), "two points for each line");
            }
            finally
            {
                // The piece is in the wall: it goes first.
                made.AsEnumerable().Reverse().ToList().ForEach(Object.DestroyImmediate);
            }
        }

        [UnityTest]
        public IEnumerator the_sample_frees_a_part()
        {
            ExportHeld();
            Type type = null;
            for (var compiling = Compile("Free a part", a => type = a.GetType("HeldPart")); compiling.MoveNext();) yield return null;
            T Method<T>(string name) where T : Delegate => (T)Delegate.CreateDelegate(typeof(T), type.GetMethod(name));
            var takeOff = Method<Action<PiecesOfOutput, string, ICollection<int>, ICollection<string>>>("TakeOff");
            var takeOffWhole = Method<Action<PiecesOfOutput, string, ICollection<string>>>("TakeOffWhole");
            var isFree = Method<Func<PiecesOfOutput, string, ICollection<string>, bool>>("IsFree");
            var held = Pieces("yard");
            var gone = new HashSet<string>();

            takeOff(held, "wall/body", new[] { 0, 1 }, gone);
            Assert.That(gone, Is.Empty, "these pieces carry nothing");
            Assert.That(isFree(held, "wall/body", gone), Is.False, "the wall is still bolted");
            takeOff(held, "wall/body", new[] { 2 }, gone);
            Assert.That(gone, Is.EqualTo(new[] { "bolt_wall" }));
            Assert.That(isFree(held, "wall/body", gone), Is.True, "nothing holds the wall any more");
            Assert.That(isFree(held, "floor", gone), Is.False, "the floor has two other bolts");
            takeOff(held, "post/column", new[] { 0 }, gone);
            Assert.That(isFree(held, "post/column", gone), Is.True, "its bolt and its anchor went with one piece");
            Assert.That(isFree(held, "wall_mirrored/body", gone), Is.False, "the floor still holds the other wall");
            takeOffWhole(held, "floor", gone);
            Assert.That(gone, Is.EquivalentTo(new[] { "bolt_wall", "bolt_column", "post/foot", "bolt_mirrored" }), "each once");
            Assert.That(isFree(held, "wall_mirrored/body", gone), Is.True, "the floor went whole, and has no piece");
        }
    }
}
#endif
