// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;
using Kassets;

// How a game knows that nothing holds a part any more: a leaf, once the pieces that carried its hinges came off. And which
// parts still stand, which is another thing: a gutter and its clamps hold each other in the air. It moves nothing.
// Copy it, and change it.
//
// "held" is what one HasPieces names, and "part" is the path of a part from the root that has it: the wall of a yard is
// "wall/body" there, and not "body", which its own PartInPieces says. "gone" is for the game to keep, and to save: the id
// of each fixing of "held" that gave way, for one instance of it, since two yards of a scene have the same ids.
//
// A wall may be anchored by its own model, and bolted by the yard that places it. So each HasPieces is to be asked, from the
// object of the part up, each with the path from its own root and with its own "gone": the part is free when all say so.
public static class HeldPart
{
    // To be called when pieces of a part come off: a fixing goes with the piece that carries one of its ends.
    public static void TakeOff(PiecesOfOutput held, string part, ICollection<int> pieces, ICollection<string> gone)
    {
        foreach (var fixing in held.fixings)
            foreach (var end in fixing.between.Concat(fixing.anchored))
                if (end.path == part && pieces.Contains(end.piece) && !gone.Contains(fixing.id)) gone.Add(fixing.id);
    }

    // The same for a part that goes whole, as a floor that does not break: no piece carries what is fixed to it.
    public static void TakeOffWhole(PiecesOfOutput held, string part, ICollection<string> gone)
    {
        foreach (var fixing in held.fixings)
            if (!gone.Contains(fixing.id) && fixing.between.Concat(fixing.anchored).Any(end => end.path == part)) gone.Add(fixing.id);
    }

    // Then asked for each part that a fixing which just went was on, the one that lost pieces too: when it is free, the game
    // lets it fall, or gives it a Rigidbody. Not for the others: a part that no fixing names is free from the start, as a
    // bench on the floor, and to ask for all of them reads every fixing each time.
    //
    // It is not whether the part stands, which Standing says: a leaf is still held by the hinge of a post that is itself free.
    public static bool IsFree(PiecesOfOutput held, string part, ICollection<string> gone) =>
        !held.fixings.Any(fixing => !gone.Contains(fixing.id) && fixing.between.Concat(fixing.anchored).Any(end => end.path == part));

    // The parts that stand: those that an anchor still holds, those of "known", then all that a fixing holds to one of
    // them. The others of held.fixings fall, as a gutter and its clamps once the wall let go of them. "known" is what stands
    // and that no anchor of "held" says: what rests on the ground, or what is anchored in the HasPieces of its own model.
    //
    // A rope counts as any fixing: right for a lamp that hangs, and wrong for a mast that has nothing left but its stays.
    // By whole parts: for one that is in several bodies since it was hit, ask StandingGroups.
    public static HashSet<string> Standing(PiecesOfOutput held, ICollection<string> gone, IEnumerable<string> known = null) =>
        Walk(held, gone, known, end => end.path);

    // The same by groups of pieces, as a wall that is half gone has one on the ground and one in the air. "broken" has what
    // Groups gives for each part that lost pieces, by its path. What stands is a path and the rank of a group there, 0 for a
    // part that is not in "broken". The groups that are not in it fall, those that no fixing is on too.
    public static HashSet<(string part, int group)> StandingGroups(PiecesOfOutput held, ICollection<string> gone,
        IDictionary<string, List<HashSet<int>>> broken, IEnumerable<(string part, int group)> known = null) =>
        Walk<(string part, int group)>(held, gone, known, end => (end.path, broken.TryGetValue(end.path, out var groups) ? groups.FindIndex(group => group.Contains(end.piece)) : 0));

    // The pieces of a part that are left, by what still touches: each group is one body. "part" is that of the closest
    // HasPieces from the object of the part up.
    public static List<HashSet<int>> Groups(PartInPieces part, IEnumerable<int> left)
    {
        var beside = part.contacts.SelectMany(c => new[] { (from: c.first, to: c.second), (from: c.second, to: c.first) }).ToLookup(c => c.from, c => c.to);
        var rest = new HashSet<int>(left);
        var groups = new List<HashSet<int>>();
        while (rest.Count > 0)
        {
            var group = new HashSet<int>();
            var next = new Stack<int>(rest.Take(1));
            while (next.Count > 0)
            {
                var piece = next.Pop();
                if (!rest.Remove(piece)) continue;
                group.Add(piece);
                foreach (var other in beside[piece]) next.Push(other);
            }
            groups.Add(group);
        }
        return groups;
    }

    static HashSet<T> Walk<T>(PiecesOfOutput held, ICollection<string> gone, IEnumerable<T> known, Func<EndOfFixing, T> body)
    {
        var alive = held.fixings.Where(fixing => !gone.Contains(fixing.id)).ToList();
        var stand = new HashSet<T>(alive.SelectMany(fixing => fixing.anchored).Select(body).Concat(known ?? Enumerable.Empty<T>()));
        for (var before = -1; before != stand.Count;)
        {
            before = stand.Count;
            foreach (var fixing in alive)
                if (fixing.between.Any(end => stand.Contains(body(end)))) stand.UnionWith(fixing.between.Select(body));
        }
        return stand;
    }
}
