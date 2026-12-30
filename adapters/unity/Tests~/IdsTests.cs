// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.IO;

namespace Kassets.Tests
{
    public static class IdsTests
    {
        // A project keeps these ids in Git: the way they are derived never changes.
        public static void the_ids_of_an_identity_never_change()
        {
            Check.Equal("5e78de28cd34fcf01dfa6a1f8c5a6df0", Ids.Guid("base", "parts/lamp"), "the guid of the base of the lamp");
            Check.Equal(2024016875273423188L, Ids.FileId("base\nparts/lamp", "post", "UnityEngine.GameObject"), "the fileID of its post");
            Check.That(Ids.Guid("variant", "parts/lamp") != Ids.Guid("base", "parts/lamp"), "a variant and its base are two files");
        }

        public static void a_stripped_object_mixes_its_instance_and_its_source()
        {
            Check.Equal(0x0F0FL, Ids.Stripped(0x0FF0L, 0x00FFL), "the bits of both");
            Check.That(Ids.Stripped(long.MaxValue, long.MinValue) >= 0, "never below 0");
        }

        public static void the_ids_of_a_prefab_are_rewritten_and_not_those_of_another_file()
        {
            var text = "--- !u!1 &11\nGameObject:\n  m_Component:\n  - component: {fileID: 22}\n--- !u!4 &22 stripped\n  m_GameObject: {fileID: 11}\n"
                + "  m_Mesh: {fileID: 11, guid: 0123456789abcdef0123456789abcdef, type: 3}\n  m_Father: {fileID: 0}\n";
            var map = new Dictionary<long, long> { [11] = 1111, [22] = 2222 };
            Check.Equal("--- !u!1 &1111\nGameObject:\n  m_Component:\n  - component: {fileID: 2222}\n--- !u!4 &2222 stripped\n  m_GameObject: {fileID: 1111}\n"
                + "  m_Mesh: {fileID: 11, guid: 0123456789abcdef0123456789abcdef, type: 3}\n  m_Father: {fileID: 0}\n", FileIds.Rewrite(text, map), "the text");
        }

        public static void an_id_given_to_two_objects_is_found()
        {
            var text = "--- !u!1 &11\nGameObject:\n--- !u!1 &22\nGameObject:\n--- !u!4 &33 stripped\nTransform:\n";
            Check.Equal(null, FileIds.Twice(text, new Dictionary<long, long> { [11] = 1111, [22] = 2222 }), "ids that are free");
            Check.Equal(null, FileIds.Twice(text, new Dictionary<long, long> { [11] = 22, [22] = 2222 }), "one that is given up by another object");
            Check.Equal((long?)33, FileIds.Twice(text, new Dictionary<long, long> { [11] = 33 }), "one that another object keeps");
            Check.Equal((long?)44, FileIds.Twice(text, new Dictionary<long, long> { [11] = 44, [22] = 44 }), "one that is given twice");
        }

        public static void a_name_that_looks_like_an_id_is_left_alone()
        {
            var text = "--- !u!1 &11\nGameObject:\n  m_Name: '{fileID: 99999999999999999999}'\n";
            Check.Equal(text.Replace("&11", "&1111"), FileIds.Rewrite(text, new Dictionary<long, long> { [11] = 1111 }), "the text");
        }

        public static void a_record_is_read_as_it_was_written()
        {
            var record = new Record { Output = "parts/\"lamp\"", Variant = "0123456789abcdef0123456789abcdef" };
            record.Objects["post"] = 2024016875273423188L;
            record.Objects[""] = 1;
            var text = record.Write();
            Check.Equal("{\"kassets\":1,\"output\":\"parts/\\\"lamp\\\"\",\"variant\":\"0123456789abcdef0123456789abcdef\",\"objects\":{\"\":\"1\",\"post\":\"2024016875273423188\"}}", text, "the text");
            var read = Record.Read(text);
            Check.Equal(record.Output, read.Output, "the output");
            Check.Equal(2024016875273423188L, read.Objects["post"], "an id, to the last digit");
            Check.Equal(null, Record.Read("{\"something\":\"else\"}"), "the userData of somebody else");
            Check.Equal(null, Record.Read("not json"), "a userData that is no JSON");
        }

        public static void a_name_that_is_taken_takes_a_suffix()
        {
            var taken = new HashSet<string> { "lamp", "lamp 2" };
            Check.Equal("lamp 3", Names.Free("lamp", taken.Contains), "the next free one");
            Check.Equal("gate", Names.Free("gate", taken.Contains), "a free one");
            Check.Equal("a_b", Names.File("a/b"), "a name that is a file name");
        }

        public static void a_name_is_taken_whatever_its_case()
        {
            var folder = Path.Combine(Path.GetTempPath(), "kassets-names-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(folder);
            try
            {
                File.WriteAllText(Path.Combine(folder, "Steel.mat"), "");
                var listed = new Names.Listed(folder);
                Check.That(listed.Has("steel.mat"), "the same name in another case");
                Check.That(!listed.Has("steel 2.mat"), "another name");
                File.WriteAllText(Path.Combine(folder, "glass.mat"), "");
                Check.That(!listed.Has("glass.mat"), "listed once");
                listed.Add("Stone.mat");
                Check.That(listed.Has("stone.mat"), "what the export makes");
                // The same name on a Mac: the accent in its letter, or after it.
                listed.Add("Cafe\u0301.prefab");
                Check.That(listed.Has("Caf\u00e9.prefab"), "the same name, its accent written otherwise");
            }
            finally
            {
                Directory.Delete(folder, true);
            }
        }

        public static void a_name_is_one_that_every_system_takes()
        {
            Check.Equal("_CON", Names.File("CON"), "a device of Windows");
            Check.Equal("_com1.old", Names.File("com1.old"), "a device of Windows, with an extension");
            Check.Equal("console", Names.File("console"), "a name that begins as one");
            Check.Equal("_lamp", Names.File(".lamp"), "a file that Unity does not see");
            Check.Equal("_", Names.File(".."), "a name of points");
            Check.Equal(new string('a', Names.MaxBytes), Names.File(new string('a', 1000)), "a long name");
            Check.Equal(new string('\u00e9', Names.MaxBytes / 2), Names.File(new string('\u00e9', 1000)), "a long name, counted in bytes");
        }

        // The journal takes no path that holds one: the export would stop.
        public static void a_name_holds_no_control_character()
        {
            foreach (var c in new[] { '\t', '\u007f', '\u0085', '\u009f' })
                Check.Equal("a_b", Names.File("a" + c + "b"), "U+" + ((int)c).ToString("X4"));
        }

        public static void a_mesh_is_found_from_the_root_of_the_model()
        {
            Check.Equal("", Names.UnderRoot("lamp"), "the root itself");
            Check.Equal("post", Names.UnderRoot("lamp/post"), "a part of the root");
            Check.Equal("arm/lamp", Names.UnderRoot("lamp/arm/lamp"), "a part further down");
        }

        public static void a_folder_that_leaves_assets_is_refused()
        {
            Check.That(Names.InAssets("Assets/Kassets") && Names.InAssets("Assets/Art/Kassets"), "folders of the project");
            foreach (var folder in new[] { "", "Assets", "Assets/", "Library/Kassets", "Assets/../../Kassets", "Assets/./Kassets", "Assets//Kassets" })
                Check.That(!Names.InAssets(folder), "\"" + folder + "\" is not one");
        }
    }
}
