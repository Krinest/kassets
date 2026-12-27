// SPDX-License-Identifier: MIT
using System.Linq;
using UnityEditor;
using UnityEngine;
using UnityEngine.UIElements;

namespace Kassets
{
    // What an import is about to do, shown before it is done: added, moved, taken away. An error is
    // said in place, and nothing is written.
    public sealed class KassetsWindow : EditorWindow
    {
        [SerializeField] string description;
        Result result;

        public static void Open(string description)
        {
            var window = GetWindow<KassetsWindow>(true, "Kassets", true);
            window.description = description;
            window.minSize = new Vector2(420, 260);
            window.Check();
        }

        void CreateGUI()
        {
            if (result == null && description != null) result = KassetsPrefabs.Plan(description);
            Draw();
        }

        void Check()
        {
            result = KassetsPrefabs.Plan(description);
            Draw();
        }

        void Draw()
        {
            var root = rootVisualElement;
            root.Clear();
            root.style.paddingLeft = root.style.paddingRight = 12;
            root.style.paddingTop = root.style.paddingBottom = 10;
            var title = new Label(description) { tooltip = "The description" };
            title.style.unityFontStyleAndWeight = FontStyle.Bold;
            title.style.marginBottom = 8;
            root.Add(title);
            if (result == null) return;

            var list = new ScrollView();
            list.style.flexGrow = 1;
            root.Add(list);
            if (!result.Ok)
            {
                var error = new Label(result.Error);
                error.style.whiteSpace = WhiteSpace.Normal;
                error.style.color = new Color(0.86f, 0.33f, 0.28f);
                list.Add(error);
            }
            else
            {
                var plan = result.Plan;
                Section(list, "Prefabs added", plan.NewPrefabs.Select(plan.PrefabName));
                Section(list, "Added", plan.Changes.Where(c => c.Kind == Kind.Added).Select(Text));
                Section(list, "Moved", plan.Changes.Where(c => c.Kind == Kind.Moved).Select(Text));
                Section(list, "Made of another piece", plan.Changes.Where(c => c.Kind == Kind.Replaced).Select(Text));
                Section(list, "Taken away", plan.Changes.Where(c => c.Kind == Kind.Removed).Select(Text));
                Section(list, "Left as they are", plan.Changes.Where(c => c.Kind == Kind.Kept).Select(Text));
                Section(list, "To know", plan.Notes);
                if (plan.Empty)
                    list.Add(Line(result.Written ? "Done: the prefabs are as the description says." : "Nothing to do: the prefabs are as the description says."));
                else
                    list.Add(Line("A scene, or a variant of a prefab, that changed an occurrence taken away loses that change, and Unity says nothing of it."));
            }

            var buttons = new VisualElement();
            buttons.style.flexDirection = FlexDirection.Row;
            buttons.style.justifyContent = Justify.FlexEnd;
            buttons.style.marginTop = 8;
            buttons.Add(new Button(Check) { text = "Check again" });
            var make = new Button(() =>
            {
                var done = KassetsPrefabs.Make(description);
                result = done.Ok ? KassetsPrefabs.Plan(description) : done;
                if (done.Ok) result.Written = done.Written;
                Draw();
            }) { text = "Make the prefabs" };
            make.SetEnabled(result.Ok && !result.Plan.Empty);
            buttons.Add(make);
            root.Add(buttons);
        }

        static string Text(Change c) => string.Join(", ", c.Paths) + (c.Note == null ? "" : ": " + c.Note);

        static Label Line(string text)
        {
            var label = new Label(text);
            label.style.whiteSpace = WhiteSpace.Normal;
            label.style.marginTop = 6;
            label.style.opacity = 0.7f;
            return label;
        }

        static void Section(VisualElement parent, string title, System.Collections.Generic.IEnumerable<string> lines)
        {
            var all = lines.ToList();
            if (all.Count == 0) return;
            var heading = new Label(title + " (" + all.Count + ")");
            heading.style.unityFontStyleAndWeight = FontStyle.Bold;
            heading.style.marginTop = 6;
            parent.Add(heading);
            foreach (var line in all)
            {
                var label = new Label(line);
                label.style.whiteSpace = WhiteSpace.Normal;
                label.style.paddingLeft = 8;
                parent.Add(label);
            }
        }
    }
}
