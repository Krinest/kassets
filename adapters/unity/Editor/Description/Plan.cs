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
    }

    public sealed class Change
    {
        public Kind Kind;
        public string Holder, Slot, Key, Parent, Piece, Source, Note;
        public Place Place;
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
        public List<string> NewPrefabs = new List<string>();  // pieces whose prefab is to be made
        public List<string> Holders = new List<string>();     // pieces whose prefab holds others, inner ones first
        public List<Change> Changes = new List<Change>();
        public List<string> Notes = new List<string>();

        public bool Empty => NewPrefabs.Count == 0 && Changes.Count == 0;

        // source: what an occurrence of a piece is to be an instance of. replaced: the names of the
        // pieces that a prefab of the project takes the place of. prefabs: the pieces whose prefab is there.
        public static Plan Make(Description d, IEnumerable<Made> made, Func<string, string> source,
            ICollection<string> replaced, ICollection<string> prefabs)
        {
            throw new NotImplementedException();
        }
    }
}
