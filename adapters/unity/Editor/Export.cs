// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using UnityEditor;
using UnityEngine;

namespace Kassets
{
    // Reads a build of Kassets and makes native files of it: the models, the pictures, the materials,
    // and for each output a base, changed in place, and a variant, made once and never written again
    // (docs/unity.md). Nothing is written when something would be lost: the check comes first.
    public static class Export
    {
        public const string Trial = "Kassets (trial)";

        public sealed class Result
        {
            public List<string> Written = new List<string>();
            public int Outputs;
        }

        // What the check found: what stops the export, what is said and does not stop, what is asked once.
        public sealed class Findings
        {
            public readonly List<string> Stops = new List<string>(), Said = new List<string>(), Asked = new List<string>();
            // Asked too, with a head of its own: the pieces of what breaks, what holds them and the ropes, that a game has, and the build no more.
            public readonly List<string> Going = new List<string>();

            public bool Asks => Asked.Count + Going.Count > 0;

            // Of the check without a window: 0 nothing to say, 1 stopped, 3 something is said (2 is an error).
            public int Code => Stops.Count > 0 ? 1 : Said.Count > 0 || Asks ? 3 : 0;

            // Before a first export, what it would make: it has nothing of before to lose. Null after one.
            public string First;
        }

        [MenuItem("Tools/Kassets/Export the build")]
        static void FromMenu()
        {
            try
            {
                Run(Settings.instance.Folders);
            }
            catch (Build.Error e)
            {
                Debug.LogError(Trial + ": Nothing was exported: " + e.Message);
            }
        }

        [MenuItem("Tools/Kassets/Check the build")]
        static void CheckFromMenu() => Tell(Check(Settings.instance.Folders));

        [MenuItem("Tools/Kassets/Accept the generated files as they are")]
        static void AcceptFromMenu()
        {
            if (!EditorUtility.DisplayDialog(Trial, "Each generated file that is not as Kassets wrote it is taken as it is now, and the next export may write over what was changed in it. "
                + "Do it once the diff shows that Unity alone wrote them again, after an update of Unity or of the package.", "Accept", "Cancel")) return;
            try
            {
                var written = Accept(Settings.instance.Folders);
                Debug.Log(Trial + ": " + (written.Count == 0 ? "every generated file was as Kassets wrote it." : written.Count + " .meta written:\n" + string.Join("\n", written)));
            }
            catch (Build.Error e)
            {
                Debug.LogError(Trial + ": nothing was accepted. " + e.Message);
            }
        }

        // Unity -batchmode -nographics -projectPath <project> -executeMethod Kassets.Export.CheckFromCommandLine
        // The code is that of Findings, 1 too when the export would ask, 2 for an error.
        public static void CheckFromCommandLine()
        {
            var code = 2;
            try
            {
                var found = Check(Settings.instance.Folders);
                Tell(found);
                // The export of the command line asks nobody.
                code = found.Asks && !Yes ? 1 : found.Code;
            }
            catch (Exception e)
            {
                Debug.LogException(e);
            }
            EditorApplication.Exit(code);
        }

        static void Tell(Findings found)
        {
            if (found.Stops.Count > 0) Debug.LogError(Trial + ": Nothing is written, " + Stopped(found));
            else if (found.First != null) Debug.Log(Trial + ": " + found.First + ".");
            else if (found.Code == 0) Debug.Log(Trial + ": the check has nothing to say.");
            if (found.Said.Count > 0) Debug.LogWarning(Trial + ": " + Lines("said, and the export goes on:", found.Said));
            if (found.Asked.Count > 0) Debug.LogWarning(Trial + ": " + Lines("the export asks first, and without a window it stops, unless " + YesOption + " is given:", found.Asked));
            if (found.Going.Count > 0) Debug.LogWarning(Trial + ": " + Lines("the export asks before these pieces of what breaks, what holds them, or these ropes, go, and without a window it stops, unless " + YesOption + " is given:", found.Going));
        }

        static string Lines(string head, List<string> lines) => head + "\n" + string.Join("\n", lines.Select(line => "- " + line));

        // The end of a sentence: the check and the export begin it.
        static string Stopped(Findings found) =>
            Lines(found.Stops.Count == 1 ? "for this reason:" : "for these " + found.Stops.Count + " reasons:", found.Stops);

        // What the export would find, written nowhere: an export that was stopped is not put back.
        public static Findings Check(Folders folders)
        {
            var found = new Findings();
            if (Journal.IsPending(Recovery.Root))
            {
                found.Stops.Add(Journal.Folder + ": an export was stopped, and is not put back yet. Open the editor, or export: it is put back first");
                return found;
            }
            Refresh();
            try
            {
                new Exporter(Build.Read(Path.GetFullPath(folders.Build)), folders, null).Check(found);
            }
            catch (Build.Error e)
            {
                found.Stops.Add(e.Message);
            }
            return found;
        }

        // Each generated file and its .meta are taken as they are now: their fingerprints are written again.
        // The .meta that were written are listed.
        public static List<string> Accept(Folders folders)
        {
            Recovery.PutBack();
            Refresh();
            var build = Build.Read(Path.GetFullPath(folders.Build));
            var journal = new Journal(Recovery.Root);
            var disk = new Disk(journal);
            var export = new Exporter(build, folders, disk);
            Protection.Open++;
            try
            {
                journal.Run(() =>
                {
                    // A file that the package did not make stays as it is: it is to be moved out of the folder.
                    disk.Step(() => disk.Stamps(export.Own().Where(export.Made)));
                });
            }
            catch
            {
                Recovery.ReadAgain(disk.Touched);
                throw;
            }
            finally
            {
                Protection.Open--;
            }
            return disk.Written;
        }

        // What changed on the disk, by Git or by another program, is read by Unity first: the fingerprints are
        // compared with what it read.
        static void Refresh() => AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);

        // Given to Unity on its command line, it says yes to what the export asks.
        const string YesOption = "-kassetsYes";

        static bool Yes => Environment.GetCommandLineArgs().Contains(YesOption);

        // With a window, a dialog; without one, nobody answers.
        static bool Ask(string question) => Yes || !Application.isBatchMode && EditorUtility.DisplayDialog(Trial, question, "Export", "Cancel");

        // Unity -batchmode -nographics -projectPath <project> -executeMethod Kassets.Export.FromCommandLine
        // The code is 0 when all went well.
        public static void FromCommandLine()
        {
            var code = 0;
            try
            {
                Run(Settings.instance.Folders);
            }
            catch (Build.Error e)
            {
                Debug.LogError(Trial + ": Nothing was exported: " + e.Message);
                code = 1;
            }
            catch (Exception e)
            {
                Debug.LogException(e);
                code = 2;
            }
            EditorApplication.Exit(code);
        }

        public static Result Run(Folders folders, Func<string, bool> ask = null)
        {
            Recovery.PutBack();
            Refresh();
            var build = Build.Read(Path.GetFullPath(folders.Build));
            var journal = new Journal(Recovery.Root);
            var disk = new Disk(journal);
            var export = new Exporter(build, folders, disk);
            var found = new Findings();
            export.Check(found);
            if (found.Stops.Count > 0)
                throw new Build.Error("the check stops it, " + Stopped(found) + (found.Said.Count > 0 ? "\n" + Lines("And this is said:", found.Said) : "")
                    + (found.Asks ? "\n" + Lines("And this would be asked:", found.Asked.Concat(found.Going).ToList()) : ""));
            if (found.Said.Count > 0) Debug.LogWarning(Trial + ": " + Lines("said, and the export goes on:", found.Said));
            if (found.Asks)
            {
                var questions = new List<string>();
                if (found.Asked.Count > 0) questions.Add(Lines("what the project added does not follow these pieces:", found.Asked));
                if (found.Going.Count > 0) questions.Add(Lines("a game that uses these has nothing of them any more:", found.Going));
                var question = string.Join("\n", questions);
                if (!(ask ?? Ask)(question))
                    throw new Build.Error(question + "\n" + (Application.isBatchMode
                        ? "Without a window, nobody is asked: look at it, then export again with " + YesOption + ", or from the editor, which asks." : "Export again to say yes."));
            }
            Protection.Open++;
            try
            {
                journal.Run(() =>
                {
                    export.Write();
                    export.Stamp();
                });
            }
            catch
            {
                Recovery.ReadAgain(disk.Touched);
                throw;
            }
            finally
            {
                Protection.Open--;
            }
            var result = new Result { Written = disk.Written, Outputs = build.Outputs.Count };
            Debug.Log(Trial + ": " + result.Outputs + (result.Outputs == 1 ? " output" : " outputs") + " read in " + folders.Build + ". "
                + (result.Written.Count == 0 ? "Nothing to write." : result.Written.Count + (result.Written.Count == 1 ? " file" : " files") + " written:\n" + string.Join("\n", result.Written)));
            var unknown = build.RolesAlone.Where(n => !Exporter.Shaped(n))
                .GroupBy(n => n.Role).OrderBy(g => g.Key, StringComparer.Ordinal).ToList();
            if (unknown.Count > 0)
                Debug.LogWarning(Trial + ": a role that the package does not know, or that is not for a point, does nothing, and its object is empty: "
                    + string.Join(", ", unknown.Select(g => "\"" + g.Key + "\" on " + g.Count() + (g.Count() == 1 ? " point or volume" : " points or volumes"))));
            return result;
        }
    }

    sealed partial class Exporter
    {
        readonly Build build;
        readonly Folders folders;
        readonly Disk disk;
        // What is found before anything is written: the base of each output that has one, and the
        // variant of each that lost its base.
        readonly Dictionary<string, string> bases = new Dictionary<string, string>();
        readonly Dictionary<string, string> variants = new Dictionary<string, string>();
        readonly Dictionary<string, Record> records = new Dictionary<string, Record>();
        readonly Dictionary<string, Material> materials = new Dictionary<string, Material>();
        readonly Dictionary<string, Texture> pictures = new Dictionary<string, Texture>();
        readonly Dictionary<string, Texture> metals = new Dictionary<string, Texture>();
        readonly Dictionary<string, Picture> pictureOf;
        readonly Dictionary<string, Names.Listed> listed = new Dictionary<string, Names.Listed>();
        // The outputs whose base or variant stops the export: what is in them is not looked at.
        readonly HashSet<string> broken = new HashSet<string>();

        public Exporter(Build build, Folders folders, Disk disk)
        {
            this.build = build;
            this.folders = folders;
            this.disk = disk;
            if (!HoldsPieces) build.LeaveOutInside();
            pictureOf = build.Pictures.ToDictionary(p => p.Id);
        }

        // A build may be of some scripts: what is not in it may only not be asked for this time.
        const string BuildAll = "If the build was made of some scripts only, build all with ka export --all --engine. ";

        string Bases => folders.Generated + "/Bases";

        // What the build and the project can tell is found before the first write, all of it, then said at
        // once. What only the import of a model tells, a mesh that is not there or that has other parts, stops
        // the export later, and it is put back.
        public void Check(Export.Findings found)
        {
            if (EditorSettings.serializationMode != SerializationMode.ForceText)
                throw new Build.Error("the project does not keep its assets as text (Edit › Project Settings › Editor › Asset Serialization: Force Text). The package writes the ids of its objects in the text of its files");
            if (!Names.InAssets(folders.Generated) || !Names.InAssets(folders.Variants))
                throw new Build.Error("the generated folder and the folder of the variants are to be inside Assets/, with no empty, . or .. step: " + folders.Generated + ", " + folders.Variants);
            // The variants are the project's, and what is in the generated folder is closed to it.
            if (folders.Variants == folders.Generated || folders.Variants.StartsWith(folders.Generated + "/", StringComparison.Ordinal))
                throw new Build.Error("the folder of the variants, " + folders.Variants + ", is in the generated folder, " + folders.Generated
                    + ", where the project can change nothing. Give the variants a folder of their own in Edit › Project Settings › Kassets");
            Shader();
            var byOutput = new Dictionary<string, List<string>>();
            void Add(string path, Record record)
            {
                if (!byOutput.TryGetValue(record.Output, out var list)) byOutput[record.Output] = list = new List<string>();
                list.Add(path);
                records[path] = record;
            }
            if (AssetDatabase.IsValidFolder(Bases))
                foreach (var guid in AssetDatabase.FindAssets("t:Prefab", new[] { Bases }))
                {
                    var path = AssetDatabase.GUIDToAssetPath(guid);
                    var record = Record.Read(AssetImporter.GetAtPath(path)?.userData);
                    if (record != null) Add(path, record);
                }
            // A base that was moved elsewhere is still the one: its guid is derived from its output.
            foreach (var output in build.Outputs)
            {
                var path = Existing(Ids.Guid("base", output.Id));
                if (path == null) continue;
                var known = records.TryGetValue(path, out var record);
                if (!known) record = Record.Read(AssetImporter.GetAtPath(path)?.userData);
                if (record == null || record.Output != output.Id)
                {
                    found.Stops.Add(path + " is the base of the output \"" + output.Id + "\", and its .meta does not say so any more. Put its .meta back from Git, or take that base away with its .meta: it is made again with the same ids, and its variant is kept");
                    broken.Add(output.Id);
                    continue;
                }
                if (!known) Add(path, record);
            }
            foreach (var pair in byOutput.Where(p => p.Value.Count > 1).OrderBy(p => p.Key, StringComparer.Ordinal))
            {
                found.Stops.Add("two bases are of the output \"" + pair.Key + "\": " + string.Join(" and ", pair.Value.OrderBy(p => p, StringComparer.Ordinal))
                    + ". Two branches each made it, and were merged. Keep one base and one variant, take the others away, put the .meta of the two that are kept back from Git, since Unity may have given them another guid, then export again (docs/unity.md)");
                broken.Add(pair.Key);
            }
            foreach (var output in build.Outputs)
            {
                if (broken.Contains(output.Id)) continue;
                if (!byOutput.TryGetValue(output.Id, out var list))
                {
                    // Its base was lost: the variant is the project's, and waits for the same base.
                    var kept = Existing(Ids.Guid("variant", output.Id));
                    if (kept != null) variants[output.Id] = kept;
                    continue;
                }
                var path = list[0];
                // The variant refers to the guid of its output: a base with another one is nobody's.
                if (AssetDatabase.AssetPathToGUID(path) != Ids.Guid("base", output.Id))
                {
                    found.Stops.Add(path + " is the base of the output \"" + output.Id + "\", and has not its guid any more: its variant refers to a base that is not there. Put its .meta back from Git, then export again (docs/unity.md)");
                    broken.Add(output.Id);
                    continue;
                }
                bases[output.Id] = path;
                var variant = records[path].Variant;
                var variantPath = variant == null ? "" : AssetDatabase.GUIDToAssetPath(variant);
                if (variantPath.Length == 0 || !File.Exists(variantPath))
                {
                    found.Stops.Add("the variant of " + path + " is not there any more (guid " + variant + "). It is the project's, and is never made a second time: put it back from Git, or take the base away with it to start this output again");
                    broken.Add(output.Id);
                    continue;
                }
                var read = AssetDatabase.LoadAssetAtPath<GameObject>(variantPath);
                if (read == null)
                {
                    found.Stops.Add(variantPath + ", the variant of " + path + ", cannot be read by Unity: the Console says why. Mend it, or put it back from Git, then export again");
                    broken.Add(output.Id);
                    continue;
                }
                var source = PrefabUtility.GetCorrespondingObjectFromSource(read);
                var sourcePath = source == null ? "" : AssetDatabase.GetAssetPath(source);
                if (sourcePath != path)
                {
                    found.Stops.Add(variantPath + " is the variant of " + path + " in the .meta of that base, and its base is another: " + (sourcePath.Length == 0 ? "none" : sourcePath)
                        + ". Put the .meta of " + path + " back from Git, or the variant, then export again");
                    broken.Add(output.Id);
                }
            }
            var asked = new HashSet<string>(build.Outputs.Select(o => o.Id));
            foreach (var pair in records.Where(p => !asked.Contains(p.Value.Output)).OrderBy(p => p.Key, StringComparer.Ordinal))
            {
                var variantPath = pair.Value.Variant == null ? "" : AssetDatabase.GUIDToAssetPath(pair.Value.Variant);
                found.Said.Add(pair.Key + ": the output \"" + pair.Value.Output + "\" is not in this build. It stays" + (variantPath.Length == 0 ? "" : ", and so does its variant " + variantPath)
                    + ", and does not follow the script. " + BuildAll + "Otherwise nobody asks for it any more");
            }
            // Those of an output that the build has, whole now, are said below.
            var whole = new HashSet<string>(build.Outputs.Where(o => !o.IsForGame).Select(o => Ids.Guid("pieces", o.Id)));
            foreach (var path in Own().Where(p => new[] { folders.Generated + "/Materials", folders.Generated + "/Pictures", PiecesFolder }.Any(f => p.StartsWith(f + "/", StringComparison.Ordinal))
                && Made(p) && !Derived().Contains(AssetDatabase.AssetPathToGUID(p)) && !whole.Contains(AssetDatabase.AssetPathToGUID(p))))
            {
                var users = Users(path);
                found.Said.Add(users.Count == 0
                    ? path + ": it is not in this build, and nothing refers to it. Take it away by hand, with its .meta"
                    : path + ": it is not in this build, and stays: " + FewOf(users) + (users.Count == 1 ? " refers" : " refer") + " to it. " + BuildAll
                        + "Otherwise put there the one that its script gives now, then take this one away by hand, with its .meta");
            }
            // A base names it no more, and nothing is ever taken away.
            foreach (var output in build.Outputs.Where(o => !o.IsForGame))
            {
                var path = Existing(Ids.Guid("pieces", output.Id));
                if (path != null)
                    found.Said.Add(path + ": nothing of the output \"" + output.Id + "\" is in pieces nor held by a fixing in this build, it has no rope, and none of its parts has a matter. This file stays. Once nothing refers to it, take it away by hand, with its .meta");
            }
            Fingerprints(found);
            CheckPieces(found);
            Pieces(found);
            if (records.Count == 0 && Own().Count == 0)
                found.First = "a first export makes " + Counted(build.Outputs.Count, "output") + ", each a base and its variant, with "
                    + Counted(build.Materials.Count, "material") + " and " + Counted(build.Pictures.Count, "picture");
        }

        static string Counted(int count, string what) => count + " " + what + (count == 1 ? "" : "s");

        // The files of the project that refer to one of the package, by their text, and the pieces that do, which are in
        // binary: Unity says it of them. Those that the export writes again are not, nor the file itself.
        List<string> Users(string path)
        {
            var guid = AssetDatabase.AssetPathToGUID(path);
            var pieces = Own().Where(f => f.StartsWith(PiecesFolder + "/", StringComparison.Ordinal) && AssetDatabase.GetDependencies(f, false).Contains(path));
            var files = Indexed().TryGetValue(guid, out var named) ? named.Union(pieces) : pieces;
            return files.Where(f => f != path && !Derived().Contains(AssetDatabase.AssetPathToGUID(f))).OrderBy(f => f, StringComparer.Ordinal).ToList();
        }

        // The first three, and how many more.
        static string FewOf(List<string> all) =>
            all.Count <= 3 ? string.Join(", ", all) : string.Join(", ", all.Take(3)) + " and " + (all.Count - 3) + " more";

        public void Write()
        {
            ReadAgain();
            foreach (var folder in new[] { "Models", "Pictures", "Materials", "Bases" })
                disk.Folder(folders.Generated + "/" + folder, Ids.Guid("folder", folders.Generated + "/" + folder));
            // A project that breaks nothing has no such folder.
            if (HoldsPieces && build.Outputs.Any(o => o.IsForGame)) disk.Folder(PiecesFolder, Ids.Guid("folder", PiecesFolder));
            disk.Folder(folders.Variants, Ids.Guid("folder", folders.Variants));
            // The orm picture is read by neither shader: one is made for each material that has it.
            var read = new HashSet<string>(build.Materials.SelectMany(m => new[] { m.ColorMap, m.NormalMap, m.EmissiveMap }).Where(id => id != null));
            // A step of the journal for each of them: a flush of the disk costs more than a small file.
            disk.Step(() => MakePictures(build.Pictures.Where(p => read.Contains(p.Id)).ToList()));
            foreach (var material in build.Materials) disk.Step(() => MakeMaterial(material));
            // The names are given in the order of the outputs, as their bases are made.
            var names = build.Outputs.ToDictionary(o => o.Id, Name);
            var models = new Dictionary<string, string>();
            disk.Step(() => MakeModels(names, models));
            foreach (var output in build.Outputs)
                disk.Step(() =>
                {
                    models.TryGetValue(output.Id, out var model);
                    MakePieces(output, names[output.Id]);
                    MakeOutput(output, names[output.Id], model);
                });
        }

        // The path of a file the package made, found by its guid, which is derived from its identity: a
        // file that was moved inside the generated folder is still the one.
        static string Existing(string guid)
        {
            var path = AssetDatabase.GUIDToAssetPath(guid);
            return path.Length > 0 && File.Exists(path) ? path : null;
        }

        Names.Listed Listed(string folder)
        {
            if (!listed.TryGetValue(folder, out var files)) listed[folder] = files = new Names.Listed(folder);
            return files;
        }

        string NewPath(string folder, string name, string extension)
        {
            var files = Listed(folder);
            var free = Names.Free(name, n => files.Has(n + extension) || File.Exists(folder + "/" + n + extension));
            files.Add(free + extension);
            return folder + "/" + free + extension;
        }

        // The name of the base of a new output, and of its variant when it has none yet.
        string NewName(string name, bool hasVariant)
        {
            var bases = Listed(Bases);
            var variants = Listed(folders.Variants);
            // The disk has the last word: a script of the project may have made a file since the listing.
            var free = Names.Free(name, n => bases.Has(n + ".base.prefab") || File.Exists(Bases + "/" + n + ".base.prefab")
                || !hasVariant && (variants.Has(n + ".prefab") || File.Exists(folders.Variants + "/" + n + ".prefab")));
            bases.Add(free + ".base.prefab");
            if (!hasVariant) variants.Add(free + ".prefab");
            return free;
        }

        void MakePictures(List<Picture> read)
        {
            var files = new List<Disk.Copied>();
            foreach (var picture in read)
            {
                var guid = Ids.Guid("picture", picture.Id);
                var type = picture.Holds == "normal" ? TextureImporterType.NormalMap : TextureImporterType.Default;
                var srgb = picture.Holds == "color";
                // The id of a picture that is a file is its path, which has the extension already.
                var extension = Path.GetExtension(picture.File).ToLowerInvariant();
                var name = picture.Id.EndsWith(extension, StringComparison.OrdinalIgnoreCase) ? picture.Id[..^extension.Length] : picture.Id;
                files.Add(new Disk.Copied
                {
                    Path = Existing(guid) ?? NewPath(folders.Generated + "/Pictures", name, extension),
                    Guid = guid,
                    From = Path.Combine(build.Folder, picture.File),
                    Wrong = i => ((TextureImporter)i).textureType != type || ((TextureImporter)i).sRGBTexture != srgb,
                    Set = i =>
                    {
                        ((TextureImporter)i).textureType = type;
                        ((TextureImporter)i).sRGBTexture = srgb;
                    },
                });
            }
            disk.Files(files);
            for (var k = 0; k < read.Count; k++) pictures[read[k].Id] = AssetDatabase.LoadAssetAtPath<Texture2D>(files[k].Path);
        }

        static bool Urp => UnityEngine.Rendering.GraphicsSettings.currentRenderPipeline != null;

        static Shader Shader()
        {
            var name = Urp ? "Universal Render Pipeline/Lit" : "Standard";
            return UnityEngine.Shader.Find(name)
                ?? throw new Build.Error("the shader " + name + " is not there: the package makes materials for URP or for the built-in pipeline");
        }

        // From the description, never from what the importer reads of the FBX.
        void MakeMaterial(MaterialEntry entry)
        {
            var guid = Ids.Guid("material", entry.Id);
            var path = Existing(guid);
            var material = path == null ? null : AssetDatabase.LoadAssetAtPath<Material>(path);
            if (path != null && material == null)
                throw new Build.Error(path + " cannot be read by Unity. Take it away with its .meta: it is made again with the same guid");
            // On a copy: nothing changes in memory before the journal knows it.
            var wanted = material == null ? new Material(Shader()) { name = Names.File(entry.Name) } : new Material(material);
            if (entry.OrmMap != null) MakeMetal(entry);
            Look.Apply(wanted, entry, pictures, metals.TryGetValue(entry.Id, out var metal) ? metal : null, Urp);
            if (path == null)
            {
                path = NewPath(folders.Generated + "/Materials", entry.Name, ".mat");
                disk.NewMaterial(wanted, path, guid);
                material = AssetDatabase.LoadAssetAtPath<Material>(path);
            }
            else disk.Asset(material, wanted);
            UnityEngine.Object.DestroyImmediate(wanted);
            materials[entry.Id] = material;
        }

        // What Standard and Lit read of a material: the metal in red and the smoothness in alpha, each with the
        // value of the material in it, since neither shader multiplies the picture by them; the occlusion in
        // green. Unity encodes it, and another version may give other bytes for the same pixels: it is made
        // again only when what it is made from changes, or when it is not the one that was made then. Its
        // importer keeps both (docs/unity.md).
        void MakeMetal(MaterialEntry entry)
        {
            var guid = Ids.Guid("metal", entry.Id);
            var picture = pictureOf[entry.OrmMap];
            var orm = File.ReadAllBytes(Path.Combine(build.Folder, picture.File));
            var from = "kassets metal 2\n" + Hash(orm) + "\n" + entry.Metallic.ToString("R", CultureInfo.InvariantCulture)
                + "\n" + entry.Roughness.ToString("R", CultureInfo.InvariantCulture) + "\n";
            var path = Existing(guid);
            var importer = path == null ? null : AssetImporter.GetAtPath(path) as TextureImporter;
            if (importer == null || Fingerprint.Get(importer.userData, MadeOf) != from + Hash(File.ReadAllBytes(path)))
            {
                path ??= NewPath(folders.Generated + "/Pictures", entry.Name + " metal", ".png");
                disk.File(path, Metal(entry, picture, orm), guid);
                importer = (TextureImporter)AssetImporter.GetAtPath(path);
            }
            var mark = from + Hash(File.ReadAllBytes(path));
            // All that the numbers need: a project in 2D, or with a preset of its own, gives a new picture others.
            if (importer.textureType != TextureImporterType.Default || importer.textureShape != TextureImporterShape.Texture2D || importer.sRGBTexture
                || importer.alphaSource != TextureImporterAlphaSource.FromInput || importer.alphaIsTransparency || Fingerprint.Get(importer.userData, MadeOf) != mark)
                disk.Importer(importer, i =>
                {
                    i.textureType = TextureImporterType.Default;
                    i.textureShape = TextureImporterShape.Texture2D;
                    i.sRGBTexture = false;
                    i.alphaSource = TextureImporterAlphaSource.FromInput;
                    i.alphaIsTransparency = false;
                    i.userData = Fingerprint.With(i.userData, MadeOf, mark);
                });
            var metal = AssetDatabase.LoadAssetAtPath<Texture2D>(path);
            if (metal == null) throw new Build.Error(path + " cannot be read by Unity as a picture");
            metals[entry.Id] = metal;
        }

        // What a picture made for a material is made from, in the userData of its importer.
        const string MadeOf = "made_of";

        static string Hash(byte[] bytes)
        {
            using (var sha = SHA256.Create()) return string.Concat(sha.ComputeHash(bytes).Select(b => b.ToString("x2")));
        }

        byte[] Metal(MaterialEntry entry, Picture picture, byte[] bytes)
        {
            var orm = new Texture2D(2, 2);
            var made = (Texture2D)null;
            try
            {
                if (!ImageConversion.LoadImage(orm, bytes))
                    throw new Build.Error("the picture \"" + picture.Id + "\" (" + picture.File + ") of the material \"" + entry.Id + "\" cannot be read: it is no PNG nor JPEG that Unity reads");
                // The halves are common, 0.5 of an odd number: each processor rounds them the same way so.
                static byte Byte(double value) => (byte)Math.Round(value, MidpointRounding.AwayFromZero);
                var pixels = orm.GetPixels32();
                for (var i = 0; i < pixels.Length; i++)
                {
                    var p = pixels[i];
                    pixels[i] = new Color32(Byte(p.b * entry.Metallic), p.r, 0, Byte(255 - p.g * entry.Roughness));
                }
                made = new Texture2D(orm.width, orm.height, TextureFormat.RGBA32, false, true);
                made.SetPixels32(pixels);
                return made.EncodeToPNG();
            }
            finally
            {
                UnityEngine.Object.DestroyImmediate(orm);
                if (made != null) UnityEngine.Object.DestroyImmediate(made);
            }
        }

        // The name of the files of an output: that of its base, or a new one.
        string Name(Output output) =>
            bases.TryGetValue(output.Id, out var basePath) ? Path.GetFileName(basePath).Replace(".base.prefab", "") : NewName(output.Name, variants.ContainsKey(output.Id));

        void MakeOutput(Output output, string name, string model)
        {
            if (bases.TryGetValue(output.Id, out var basePath)) Change(output, basePath, model);
            else New(output, name, model);
        }

        // The model of each output that has one.
        void MakeModels(Dictionary<string, string> names, Dictionary<string, string> models)
        {
            var outputs = build.Outputs.Where(o => o.Model != null).ToList();
            var files = new List<Disk.Copied>();
            foreach (var output in outputs)
            {
                var guid = Ids.Guid("model", output.Id);
                var path = Existing(guid) ?? NewPath(folders.Generated + "/Models", names[output.Id], ".fbx");
                var made = !File.Exists(path);
                files.Add(new Disk.Copied
                {
                    Path = path,
                    Guid = guid,
                    From = Path.Combine(build.Folder, output.Model),
                    Wrong = i => made || !Imported((ModelImporter)i, output),
                    Set = i =>
                    {
                        var m = (ModelImporter)i;
                        // The materials are the package's, made from the description.
                        m.materialImportMode = ModelImporterMaterialImportMode.None;
                        // A clip plays the keys of the file, straight lines between them, as Kassets chose them: no
                        // key is taken away, none is made at 30 images a second, and a size that stays is played.
                        m.animationType = ModelImporterAnimationType.Generic;
                        m.importAnimation = true;
                        m.resampleCurves = false;
                        m.animationCompression = ModelImporterAnimationCompression.Off;
                        m.removeConstantScaleCurves = false;
                        if (IsRead(output)) m.isReadable = true;
                    },
                });
            }
            disk.Files(files);
            for (var k = 0; k < outputs.Count; k++)
            {
                var output = outputs[k];
                var path = files[k].Path;
                if (!Imported((ModelImporter)AssetImporter.GetAtPath(path), output))
                    Debug.LogWarning(Export.Trial + ": " + path + ": something of the project changes how this model is imported, as an OnPreprocessModel does. Its clips may not be played as they are written, "
                        + "and each export writes its .meta again. Leave the generated folder out of it");
                var clips = new HashSet<string>(AssetDatabase.LoadAllAssetsAtPath(path).OfType<AnimationClip>().Select(c => c.name));
                foreach (var movement in output.Movements)
                    if (!clips.Contains(movement.Clip))
                        throw new Build.Error(path + ": the movement \"" + movement.Name + "\" is played by the clip \"" + movement.Clip + "\", which is not in the model");
                models[output.Id] = path;
            }
        }

        // A game that draws a rope again reads on its mesh at rest how the picture lies. The other models stay as they were: a mesh
        // that a player reads is in its memory twice.
        static bool IsRead(Output output) => HoldsPieces && output.Ropes.Count > 0;

        static bool Imported(ModelImporter i, Output output) =>
            (i.isReadable || !IsRead(output)) &&
            i.materialImportMode == ModelImporterMaterialImportMode.None && i.animationType == ModelImporterAnimationType.Generic && i.importAnimation
            && !i.resampleCurves && i.animationCompression == ModelImporterAnimationCompression.Off && !i.removeConstantScaleCurves;

        // The role of a volume that has a collider. Kassets reads no meaning in a role: this package reads this one.
        internal const string Collision = "collision";

        // Whether a node has a collider: a volume for collisions, whose shape is a box or a mesh.
        internal static bool Shaped(Node node) => node.Kind == "volume" && node.Role == Collision;

        // Whether a collider is the one of the shape of a volume for collisions.
        static bool Collides(Node node, Collider collider) =>
            Shaped(node) && (collider is BoxCollider && node.Box != null || collider is MeshCollider && node.ShapeNode != null);

        static Vector3 SizeOf(Node node) => new Vector3((float)node.Box[0], (float)node.Box[1], (float)node.Box[2]);

        // A first export of this output: its base, then its variant, empty. When the base alone was lost,
        // it is made again with the same ids, and the variant is left as it is.
        void New(Output output, string name, string model)
        {
            var path = Bases + "/" + name + ".base.prefab";
            var owner = "base\n" + output.Id;
            Dictionary<string, string> identities;
            var made = variants.ContainsKey(output.Id) ? new[] { path } : new[] { path, folders.Variants + "/" + name + ".prefab" };
            // The names were given before the models were imported.
            var taken = made.FirstOrDefault(File.Exists);
            if (taken != null) throw new Build.Error(taken + " was made by something else while the export ran, and is not written over. Export again: another name is then taken");
            disk.Will(made);
            var root = new GameObject(name);
            try
            {
                var tree = new Tree(root, new Dictionary<string, GameObject> { [""] = root }, this, model);
                tree.Apply(output);
                disk.Meta(path, Ids.Guid("base", output.Id));
                identities = tree.Identities();
                disk.Prefab(root, path);
                Settle(path, owner, identities, new HashSet<long>());
            }
            finally
            {
                UnityEngine.Object.DestroyImmediate(root);
            }

            // Unity reads again the variant, and what places it, that were without their base.
            if (variants.TryGetValue(output.Id, out var variantPath)) AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
            else variantPath = NewVariant(output, name, path);

            var record = new Record { Output = output.Id, Variant = AssetDatabase.AssetPathToGUID(variantPath) };
            Remember(path, record, identities);
            bases[output.Id] = path;
            records[path] = record;
        }

        string NewVariant(Output output, string name, string path)
        {
            var variantPath = folders.Variants + "/" + name + ".prefab";
            var basePrefab = AssetDatabase.LoadAssetAtPath<GameObject>(path);
            var instance = (GameObject)PrefabUtility.InstantiatePrefab(basePrefab);
            try
            {
                instance.name = name;
                disk.Meta(variantPath, Ids.Guid("variant", output.Id));
                disk.Prefab(instance, variantPath);
            }
            finally
            {
                UnityEngine.Object.DestroyImmediate(instance);
            }
            Settle(variantPath, "variant\n" + output.Id, new Dictionary<string, string> { [""] = "" }, new HashSet<long>());
            return variantPath;
        }

        // A later export: the base is opened, changed in place, and saved only when something changed.
        void Change(Output output, string path, string model)
        {
            var record = records[path];
            var owner = "base\n" + output.Id;
            var before = new HashSet<long>(AssetDatabase.LoadAllAssetsAtPath(path).Where(o => o != null).Select(Local));
            var asset = AssetDatabase.LoadAssetAtPath<GameObject>(path);
            // An object of the asset and the same one in the contents have the same place in the tree.
            var places = Objects(output, path, asset).ToDictionary(p => p.Key, p => Place(p.Value.transform, asset.transform));
            Dictionary<string, string> identities;
            var contents = PrefabUtility.LoadPrefabContents(path);
            try
            {
                var found = new Dictionary<string, GameObject>();
                foreach (var pair in places)
                {
                    var t = Find(contents.transform, pair.Value);
                    if (t != null) found[pair.Key] = t.gameObject;
                }
                var tree = new Tree(contents, found, this, model);
                var changed = tree.Apply(output);
                identities = tree.Identities();
                if (changed)
                {
                    disk.Prefab(contents, path);
                    Settle(path, owner, identities, before);
                }
            }
            finally
            {
                PrefabUtility.UnloadPrefabContents(contents);
            }
            Remember(path, record, identities);
        }

        // The object of each identity in a base, the root as "", and those that the build takes away too.
        Dictionary<string, GameObject> Objects(Output output, string path, GameObject asset)
        {
            var owner = "base\n" + output.Id;
            var byId = records[path].Objects.ToDictionary(p => p.Value, p => p.Key);
            var objects = new Dictionary<string, GameObject>();
            var unknown = new List<Transform>();
            foreach (var t in asset.GetComponentsInChildren<Transform>(true))
                if (!byId.TryGetValue(Local(t.gameObject), out var identity)) unknown.Add(t);
                else if (!objects.ContainsKey(identity)) objects[identity] = t.gameObject;
            objects[""] = asset;
            // After a merge, the record may miss an object that the other branch made: its id, derived from
            // its identity, says which one it is. Made again, it would have the id of the one that is there.
            var derived = new Dictionary<long, string>();
            foreach (var node in output.Nodes.Where(n => !objects.ContainsKey(n.Id)))
            {
                // It may be there as the other kind: it is then made again, as when the record has it.
                derived[Ids.FileId(owner, node.Id, "PrefabInstance")] = node.Id;
                derived[Ids.FileId(owner, node.Id, typeof(GameObject).FullName)] = node.Id;
            }
            foreach (var t in unknown)
            {
                var go = t.gameObject;
                var id = Outer(go, asset) == go ? Local(PrefabUtility.GetPrefabInstanceHandle(go)) : Local(go);
                if (derived.TryGetValue(id, out var identity)) objects[identity] = go;
            }
            return objects;
        }

        // The ids of the objects of the base, as they are now in its file, kept in its .meta when they
        // changed. The places in the tree are those of the save.
        void Remember(string path, Record record, Dictionary<string, string> identities)
        {
            var asset = AssetDatabase.LoadAssetAtPath<GameObject>(path);
            var objects = new SortedDictionary<string, long>(StringComparer.Ordinal);
            foreach (var t in asset.GetComponentsInChildren<Transform>(true))
                if (identities.TryGetValue(Place(t, asset.transform), out var identity)) objects[identity] = Local(t.gameObject);
            record.Objects = objects;
            var importer = AssetImporter.GetAtPath(path);
            var text = Fingerprint.Keep(importer.userData, record.Write());
            if (importer.userData == text) return;
            disk.ImporterLater(importer, i => i.userData = text);
        }

        // The objects that this save made get the ids of their identities, before anything refers to
        // them: the anchors and the references in the text, then Unity saves the file once more, which
        // puts its objects in the order of their ids. What was there before keeps its ids.
        void Settle(string path, string owner, Dictionary<string, string> identities, HashSet<long> before)
        {
            var asset = AssetDatabase.LoadAssetAtPath<GameObject>(path);
            var map = new Dictionary<long, long>();
            var instances = new Dictionary<long, long>();
            foreach (var t in asset.GetComponentsInChildren<Transform>(true))
            {
                var go = t.gameObject;
                if (!identities.TryGetValue(Place(t, asset.transform), out var identity)) continue;
                if (Outer(go, asset) == go)
                {
                    var handle = Local(PrefabUtility.GetPrefabInstanceHandle(go));
                    if (!before.Contains(handle)) map[handle] = instances[handle] = Ids.FileId(owner, identity, "PrefabInstance");
                    continue;
                }
                if (PrefabUtility.IsPartOfPrefabInstance(go)) continue;
                if (!before.Contains(Local(go))) map[Local(go)] = Ids.FileId(owner, identity, typeof(GameObject).FullName);
                foreach (var group in go.GetComponents<Component>().Where(c => c != null).GroupBy(c => c.GetType().FullName))
                {
                    var i = 0;
                    foreach (var component in group)
                    {
                        if (!before.Contains(Local(component))) map[Local(component)] = Ids.FileId(owner, identity, group.Key + (i == 0 ? "" : "#" + i));
                        i++;
                    }
                }
            }
            foreach (var o in AssetDatabase.LoadAllAssetsAtPath(path))
            {
                if (o == null) continue;
                var id = Local(o);
                if (map.ContainsKey(id) || before.Contains(id)) continue;
                var go = o is Component c ? c.gameObject : o as GameObject;
                if (go == null) continue;
                var outer = Outer(go, asset);
                if (outer == null) continue;
                var handle = Local(PrefabUtility.GetPrefabInstanceHandle(outer));
                var source = PrefabUtility.GetCorrespondingObjectFromSource(o);
                if (source != null && instances.TryGetValue(handle, out var instance))
                    map[id] = Ids.Stripped(instance, Local(source));
            }
            if (map.All(p => p.Key == p.Value)) return;
            var text = File.ReadAllText(path);
            if (FileIds.Twice(text, map) is long twice)
                throw new Build.Error(path + ": two of its objects would have the id " + twice + ". Put that base and its .meta back from Git, then export again");
            disk.File(path, System.Text.Encoding.UTF8.GetBytes(FileIds.Rewrite(text, map)), null);
            var contents = PrefabUtility.LoadPrefabContents(path);
            try
            {
                disk.Prefab(contents, path);
            }
            finally
            {
                PrefabUtility.UnloadPrefabContents(contents);
            }
        }

        // The outermost instance of a prefab that holds the object, in an asset: the root of a variant
        // is an instance of its base.
        static GameObject Outer(GameObject go, GameObject asset)
        {
            var outer = PrefabUtility.GetOutermostPrefabInstanceRoot(go);
            return outer == null && PrefabUtility.IsPartOfVariantPrefab(asset) ? asset : outer;
        }

        internal static long Local(UnityEngine.Object o)
        {
            AssetDatabase.TryGetGUIDAndLocalFileIdentifier(o, out string _, out long id);
            return id;
        }

        // The place of an object in its tree: the rank of each step under its parent.
        internal static string Place(Transform t, Transform root)
        {
            var steps = new List<string>();
            for (; t != root && t != null; t = t.parent) steps.Insert(0, t.GetSiblingIndex().ToString());
            return string.Join("/", steps);
        }

        static Transform Find(Transform root, string place)
        {
            if (place.Length == 0) return root;
            foreach (var step in place.Split('/'))
            {
                var i = int.Parse(step);
                if (i >= root.childCount) return null;
                root = root.GetChild(i);
            }
            return root;
        }

        // 0 less a number, so that 0 does not become -0, which a variant would hold as a value of its own.
        static Vector3 PositionOf(double[] place) => new Vector3(0f - (float)place[0], (float)place[1], (float)place[2]);

        static Vector3 PositionOf(Node node) => PositionOf(node.Position);

        static Quaternion RotationOf(double[] turn) => new Quaternion((float)turn[0], 0f - (float)turn[1], 0f - (float)turn[2], (float)turn[3]);

        static Quaternion RotationOf(Node node) => RotationOf(node.Rotation);

        static Vector3 ScaleOf(Node node) => new Vector3((float)node.Scale[0], (float)node.Scale[1], (float)node.Scale[2]);

        internal Material MaterialOf(string id) => materials[id];

        internal GameObject VariantOf(string output)
        {
            var record = records[bases[output]];
            return AssetDatabase.LoadAssetAtPath<GameObject>(AssetDatabase.GUIDToAssetPath(record.Variant));
        }

        // The objects of a base, made or changed after the description.
        sealed class Tree
        {
            readonly GameObject root;
            readonly Dictionary<string, GameObject> found;
            readonly Exporter exporter;
            readonly string model;
            bool changed;

            public Tree(GameObject root, Dictionary<string, GameObject> found, Exporter exporter, string model)
            {
                this.root = root;
                this.found = found;
                this.exporter = exporter;
                this.model = model;
            }

            // The identity of each object, by its place in the tree, as it is about to be saved.
            public Dictionary<string, string> Identities() =>
                found.Where(p => p.Value != null).ToDictionary(p => Place(p.Value.transform, root.transform), p => p.Key);

            // True when something changed.
            public bool Apply(Output output)
            {
                var keep = new HashSet<string>(output.Nodes.Select(n => n.Id));
                foreach (var node in output.Ordered())
                {
                    found.TryGetValue(node.Id, out var go);
                    if (go != null && node.Parent != null && !Fits(go, node))
                    {
                        // An occurrence of another output, or a part that is now an occurrence: another object.
                        found.Remove(node.Id);
                        UnityEngine.Object.DestroyImmediate(go);
                        go = null;
                        changed = true;
                    }
                    if (go == null)
                    {
                        go = node.Kind == "occurrence"
                            ? (GameObject)PrefabUtility.InstantiatePrefab(exporter.VariantOf(node.Output), found[node.Parent].transform)
                            : new GameObject(node.Name);
                        go.transform.SetParent(found[node.Parent].transform, false);
                        found[node.Id] = go;
                        changed = true;
                    }
                    if (node.Parent != null)
                    {
                        var parent = found[node.Parent].transform;
                        if (go.transform.parent != parent) { go.transform.SetParent(parent, false); changed = true; }
                        if (go.name != node.Name) { go.name = node.Name; changed = true; }
                    }
                    Put(go.transform, node);
                    if (node.Kind != "occurrence")
                    {
                        Draw(go, node);
                        Collide(go, node);
                    }
                }
                if (exporter.NamePieces(root, output)) changed = true;
                foreach (var gone in found.Where(p => !keep.Contains(p.Key)).ToList())
                {
                    found.Remove(gone.Key);
                    if (gone.Value != null) UnityEngine.Object.DestroyImmediate(gone.Value);
                    changed = true;
                }
                // The children in the order of the description, after what the project added.
                foreach (var siblings in output.Nodes.Where(n => n.Parent != null).GroupBy(n => n.Parent))
                {
                    var children = siblings.Select(n => found[n.Id].transform).ToList();
                    var first = children.Min(c => c.GetSiblingIndex());
                    for (var i = 0; i < children.Count; i++)
                        if (children[i].GetSiblingIndex() != first + i) { children[i].SetSiblingIndex(first + i); changed = true; }
                }
                return changed;
            }

            bool Fits(GameObject go, Node node)
            {
                var instance = PrefabUtility.GetOutermostPrefabInstanceRoot(go) == go;
                if (node.Kind != "occurrence") return !instance;
                return instance && PrefabUtility.GetCorrespondingObjectFromSource(go) == exporter.VariantOf(node.Output);
            }

            // Kassets is right-handed, Unity left-handed: X is mirrored, as the importer of the FBX does
            // to the meshes (docs/unity.md).
            void Put(Transform t, Node node)
            {
                var position = PositionOf(node);
                var rotation = RotationOf(node);
                var scale = ScaleOf(node);
                if (!Same(t.localPosition, position)) { t.localPosition = position; changed = true; }
                // Unity makes the length of a turn 1 when it is set, which may change its last digit: what is
                // read back is compared, never what was asked.
                var before = t.localRotation;
                t.localRotation = rotation;
                var after = t.localRotation;
                if (after.x != before.x || after.y != before.y || after.z != before.z || after.w != before.w) changed = true;
                if (!Same(t.localScale, scale)) { t.localScale = scale; changed = true; }
            }

            static bool Same(Vector3 a, Vector3 b) => a.x == b.x && a.y == b.y && a.z == b.z;

            // The mesh of the model and the materials of the package; a node without a mesh has neither.
            void Draw(GameObject go, Node node)
            {
                var filter = go.GetComponent<MeshFilter>();
                var renderer = go.GetComponent<MeshRenderer>();
                if (node.MeshNode == null)
                {
                    if (renderer != null) { UnityEngine.Object.DestroyImmediate(renderer); changed = true; }
                    if (filter != null) { UnityEngine.Object.DestroyImmediate(filter); changed = true; }
                    return;
                }
                var mesh = MeshIn(model, node.MeshNode);
                if (mesh.subMeshCount != node.Materials.Count)
                    throw new Build.Error(model + ": the mesh of " + node.MeshNode + " has " + mesh.subMeshCount + " parts, the description gives " + node.Materials.Count + " materials");
                if (filter == null) { filter = go.AddComponent<MeshFilter>(); changed = true; }
                if (renderer == null) { renderer = go.AddComponent<MeshRenderer>(); changed = true; }
                if (filter.sharedMesh != mesh) { filter.sharedMesh = mesh; changed = true; }
                var wanted = node.Materials.Select(exporter.MaterialOf).ToArray();
                if (!renderer.sharedMaterials.SequenceEqual(wanted)) { renderer.sharedMaterials = wanted; changed = true; }
            }

            // A volume for collisions has the collider of its shape, which follows it. The rest of the collider, as
            // whether it is convex, is the project's to set on its variant.
            void Collide(GameObject go, Node node)
            {
                foreach (var c in go.GetComponents<Collider>())
                    if (!Collides(node, c)) { UnityEngine.Object.DestroyImmediate(c); changed = true; }
                if (!Shaped(node)) return;
                if (node.Box != null)
                {
                    if (!go.TryGetComponent<BoxCollider>(out var box)) { box = go.AddComponent<BoxCollider>(); changed = true; }
                    var size = SizeOf(node);
                    if (!Same(box.size, size)) { box.size = size; changed = true; }
                    if (!Same(box.center, Vector3.zero)) { box.center = Vector3.zero; changed = true; }
                }
                else if (node.ShapeNode != null)
                {
                    var mesh = MeshIn(model, node.ShapeNode);
                    if (!go.TryGetComponent<MeshCollider>(out var collider)) { collider = go.AddComponent<MeshCollider>(); changed = true; }
                    if (collider.sharedMesh != mesh) { collider.sharedMesh = mesh; changed = true; }
                }
            }

            static Mesh MeshIn(string model, string node) =>
                MeshAt(AssetDatabase.LoadAssetAtPath<GameObject>(model), node) ?? throw new Build.Error(model + ": no mesh at " + node);
        }

        // The root node of the FBX is the root of the model that Unity makes of it, named after the file.
        static Mesh MeshAt(GameObject prefab, string node)
        {
            var under = Names.UnderRoot(node);
            var t = under.Length == 0 ? prefab.transform : prefab.transform.Find(under) ?? prefab.transform.Find(node);
            // A component that is not there is no null of C# in the editor: neither ?. nor ?? see it.
            Mesh mesh = null;
            if (t != null && t.TryGetComponent<MeshFilter>(out var filter)) mesh = filter.sharedMesh;
            else if (t != null && t.TryGetComponent<SkinnedMeshRenderer>(out var skinned)) mesh = skinned.sharedMesh;
            // A mesh that Unity lost is no null of C# either.
            return mesh == null ? null : mesh;
        }
    }
}
