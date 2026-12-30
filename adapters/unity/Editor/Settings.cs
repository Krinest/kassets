// SPDX-License-Identifier: MIT
using System.Collections.Generic;
using UnityEditor;
using UnityEngine;

namespace Kassets
{
    // Where the build is read and where the files go: settings of the project, in ProjectSettings/, so
    // that they are in Git with it. Paths are from the root of the project of Unity.
    [FilePath("ProjectSettings/KassetsSettings.asset", FilePathAttribute.Location.ProjectFolder)]
    public sealed class Settings : ScriptableSingleton<Settings>
    {
        [Tooltip("The folder that ka export writes, from the root of the project of Unity.")]
        public string build = "kassets/build";
        [Tooltip("Where the models, pictures, materials and bases go. The package writes nothing else.")]
        public string generated = "Assets/Kassets";
        [Tooltip("Where a new variant is made. It is the project's: move it, rename it, the package finds it.")]
        public string variants = "Assets/Prefabs";

        public Folders Folders => new Folders { Build = build, Generated = generated.TrimEnd('/'), Variants = variants.TrimEnd('/') };

        public void Keep() => Save(true);
    }

    public struct Folders
    {
        public string Build, Generated, Variants;
    }

    static class SettingsPage
    {
        [SettingsProvider]
        static SettingsProvider Make() => new SettingsProvider("Project/Kassets", SettingsScope.Project)
        {
            label = "Kassets",
            guiHandler = _ =>
            {
                var settings = Settings.instance;
                EditorGUI.BeginChangeCheck();
                settings.build = EditorGUILayout.TextField(new GUIContent("Build", "The folder that ka export writes, from the root of the project of Unity."), settings.build);
                settings.generated = EditorGUILayout.TextField(new GUIContent("Generated", "Where the models, pictures, materials and bases go."), settings.generated);
                settings.variants = EditorGUILayout.TextField(new GUIContent("New variants", "Where a new variant is made."), settings.variants);
                if (EditorGUI.EndChangeCheck()) settings.Keep();
                EditorGUILayout.HelpBox("A trial: the check before writing, the protection of the generated folder and the recovery of an export that is stopped are not there yet.", MessageType.Info);
            },
            keywords = new HashSet<string>(new[] { "Kassets", "build", "prefab", "variant" }),
        };
    }
}
