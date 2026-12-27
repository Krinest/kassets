// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;

namespace Kassets
{
    public enum Kind { Added, Moved, Replaced, Removed, Kept }

    // An object that the package made in the prefab of a holder, as it finds it before an import.
    public sealed class Made
    {
        public string Holder;   // the piece whose prefab holds it
        public string Slot;     // Occurrence.Slot
        public string Source;   // what it is an instance of, as the editor names it
        public Place Given;     // the last place the package gave it
        public Place Now;       // where it is now in that prefab; null when it is gone
        public bool Changed;    // it holds something that the package did not put on it
        public string Tail, ChangedIn;
        public bool Unpacked;
    }

    public sealed class Change
    {
        public Kind Kind;
        public string Holder, Slot, Key, Parent, Piece, Source, Note;
        public Place Place;
        public bool KeepsItsPlace;
        public List<string> Paths = new List<string>();

        public override string ToString()
        {
            var verb = Kind == Kind.Added ? "added" : Kind == Kind.Moved ? "moved" : Kind == Kind.Replaced ? "made of " + Description.PieceName(Piece)
                : Kind == Kind.Removed ? "taken away" : "left";
            return string.Join(", ", Paths) + ": " + verb + (Note == null ? "" : " (" + Note + ")");
        }
    }

    // What an import does, decided from the description and from what the package finds, before
    // anything is written. The same inputs, in whatever order, give the same plan.
    public sealed class Plan
    {
        public string Root;                                   // the piece of the assembly itself
        public List<string> NewPrefabs = new List<string>();  // pieces whose prefab is to be made
        public List<string> Holders = new List<string>();     // pieces whose prefab holds others, inner ones first
        public List<Change> Changes = new List<Change>();
        public List<string> Notes = new List<string>();
        public List<string> Materials = new List<string>(), NormalMaps = new List<string>();
        public const string SceneWarning = "not written yet";
        public IEnumerable<string> Lines() => Notes;

        public bool Empty => NewPrefabs.Count == 0 && Changes.Count == 0;

        public string PrefabName(string piece) =>
            piece == Root ? "the prefab of the assembly" : "the prefab of " + Description.PieceName(piece);

        // source: what an occurrence of a piece is to be an instance of. replaced: the names of the
        // pieces that a prefab of the project takes the place of. prefabs: the pieces whose prefab is there.
        public static Plan Make(Description d, IEnumerable<Made> made, Func<string, string> source,
            ICollection<string> replaced, ICollection<string> prefabs)
        {
            var plan = new Plan { Root = d.Root.Piece };
            var ordinal = StringComparer.Ordinal;
            var rootName = Description.PieceName(d.Root.Piece);
            bool IsReplaced(string piece) => piece != d.Root.Piece && replaced.Contains(Description.PieceName(piece));

            if (replaced.Contains(rootName)) plan.Notes.Add(rootName + " is the assembly itself: no prefab takes its place");
            var names = new HashSet<string>(d.Occurrences.Select(o => Description.PieceName(o.Piece)), ordinal);
            foreach (var name in replaced.Where(n => !names.Contains(n)))
                plan.Notes.Add("no piece is named " + name + " any more: the prefab given for it takes the place of nothing");

            var children = d.Occurrences.Skip(1).GroupBy(o => o.Holder).ToDictionary(g => g.Key, g => g.ToList(), ordinal);
            List<Occurrence> Under(Occurrence o) => children.TryGetValue(o.Path, out var c) ? c : new List<Occurrence>();
            var byPiece = d.Occurrences.GroupBy(o => o.Piece)
                .ToDictionary(g => g.Key, g => g.OrderBy(o => o.Path, ordinal).ToList(), ordinal);

            // Only the pieces that are reached: what a replaced piece holds is the project's prefab.
            var reached = new HashSet<string>(ordinal);
            void Reach(string piece)
            {
                if (!reached.Add(piece) || IsReplaced(piece)) return;
                foreach (var c in Under(byPiece[piece][0])) Reach(c.Piece);
            }
            Reach(d.Root.Piece);
            foreach (var piece in reached.Where(p => IsReplaced(p) && Under(byPiece[p][0]).Count > 0))
                plan.Notes.Add(Description.PieceName(piece) + " is replaced by a prefab of the project: what the description puts in it is not placed");

            var built = reached.Where(p => !IsReplaced(p)).ToList();
            plan.NewPrefabs = built.Where(p => !prefabs.Contains(p)).OrderBy(p => p, ordinal).ToList();

            var records = made.GroupBy(m => m.Holder).ToDictionary(g => g.Key, g => g.ToList(), ordinal);
            var height = new Dictionary<string, int>(ordinal);
            int Height(string piece)
            {
                if (height.TryGetValue(piece, out var h)) return h;
                h = IsReplaced(piece) ? 0 : Under(byPiece[piece][0]).Select(c => Height(c.Piece) + 1).DefaultIfEmpty(0).Max();
                return height[piece] = h;
            }
            plan.Holders = built.Where(p => Under(byPiece[p][0]).Count > 0 || records.ContainsKey(p))
                .OrderBy(Height).ThenBy(p => p, ordinal).ToList();

            foreach (var holder in plan.Holders)
            {
                var all = byPiece[holder];
                List<string> PathsOf(string step) => all.Select(o => o.Path + "/" + step).ToList();
                var mine = records.TryGetValue(holder, out var list) ? list : new List<Made>();
                var bySlot = new Dictionary<string, Made>(ordinal);
                foreach (var m in mine) bySlot[m.Slot] = m;
                var targets = Under(all[0]);
                var wanted = new HashSet<string>(targets.Select(t => t.Slot), ordinal);
                foreach (var t in targets)
                {
                    var change = new Change
                    {
                        Holder = holder, Slot = t.Slot, Key = t.Key, Parent = t.Parent, Piece = t.Piece,
                        Source = source(t.Piece), Place = t.Place, Paths = PathsOf(t.Step),
                    };
                    bySlot.TryGetValue(t.Slot, out var m);
                    if (m == null || m.Now == null)
                    {
                        change.Kind = Kind.Added;
                        if (m != null) change.Note = "it was taken away from its prefab";
                    }
                    else if (m.Source != change.Source) change.Kind = Kind.Replaced;
                    else if (!Place.Near(m.Now, m.Given))
                    {
                        // A place given by hand is the project's: #395 says what to do of it.
                        if (Place.Near(t.Place, m.Given)) continue;
                        change.Kind = Kind.Kept;
                        change.Note = "it was placed by hand in its prefab, and the description moves it: it stays where it is";
                    }
                    else if (!Place.Near(t.Place, m.Now)) change.Kind = Kind.Moved;
                    else continue;
                    plan.Changes.Add(change);
                }
                foreach (var m in mine.Where(m => !wanted.Contains(m.Slot)))
                {
                    var step = m.Slot.Substring(m.Slot.LastIndexOf('/') + 1);
                    var change = new Change { Holder = holder, Slot = m.Slot, Source = m.Source, Paths = PathsOf(step), Kind = Kind.Removed };
                    if (m.Now == null) change.Note = "it was already taken away from its prefab";
                    else if (m.Changed || !Place.Near(m.Now, m.Given))
                    {
                        // Nothing is lost by an import that cannot tell what the change was for.
                        change.Kind = Kind.Kept;
                        change.Note = "it is no longer in the description, but it was changed in its prefab: it stays as it is";
                    }
                    plan.Changes.Add(change);
                }
            }
            foreach (var holder in records.Keys.Where(h => !plan.Holders.Contains(h)))
                plan.Notes.Add("the prefab of " + Description.PieceName(holder) + " is no longer used by the description: it stays as it is");

            plan.Changes = plan.Changes.OrderBy(c => c.Holder, ordinal).ThenBy(c => c.Slot, ordinal).ToList();
            plan.Notes = plan.Notes.OrderBy(n => n, ordinal).ToList();
            return plan;
        }
    }
}
