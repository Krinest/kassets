// SPDX-License-Identifier: MIT
using UnityEditor;
using UnityEngine.UIElements;

namespace Kassets
{
    public enum PictureFilter { AsImported, Point, Bilinear, Trilinear }

    // The settings of the project, in ProjectSettings/Kassets.asset: read as a picture is imported,
    // where an asset of the project may not be yet.
    [FilePath("ProjectSettings/Kassets.asset", FilePathAttribute.Location.ProjectFolder)]
    public sealed class KassetsSettings : ScriptableSingleton<KassetsSettings>
    {
        public PictureFilter filter = PictureFilter.AsImported;

        public void Keep() => Save(true);

        [SettingsProvider]
        static SettingsProvider Provider() => new SettingsProvider("Project/Kassets", SettingsScope.Project)
        {
            label = "Kassets",
            activateHandler = (search, root) =>
            {
                root.style.paddingLeft = 10;
                root.style.paddingTop = 10;
                var field = new EnumField("Filter of the pictures", instance.filter)
                {
                    tooltip = "Given to each picture of an export in pieces as it is imported. What is set by hand on a picture is lost with its next content.",
                };
                field.RegisterValueChangedCallback(e =>
                {
                    instance.filter = (PictureFilter)e.newValue;
                    instance.Keep();
                });
                root.Add(field);
            },
        };
    }
}
