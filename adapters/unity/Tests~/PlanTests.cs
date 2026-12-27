// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;

namespace Kassets.Tests
{
    public static class PlanTests
    {
        static string Source(string piece) => "street_prefabs/" + Description.PieceName(piece) + ".prefab";

        static Plan Make(Description d, IEnumerable<Made> made, ICollection<string> prefabs = null, ICollection<string> replaced = null) =>
            Plan.Make(d, made, Source, replaced ?? new HashSet<string>(), prefabs ?? new HashSet<string>());

        // What the package knows once it made what the plan says.
        static List<Made> Done(Plan plan) => plan.Changes.Where(c => c.Kind != Kind.Removed)
            .Select(c => new Made
            {
                Holder = c.Holder, Slot = c.Slot, Tail = c.Paths[0].Substring(c.Paths[0].IndexOf('/', HolderPath(c).Length) + 1),
                Source = c.Source, Given = c.Place, Now = c.Place,
            }).ToList();

        // The path of the first occurrence of the holder, which starts the first of the paths said.
        static string HolderPath(Change c) => c.Holder == Street.StreetPiece ? "street" : "street/north";

        static HashSet<string> All(Description d) => new HashSet<string>(d.Occurrences.Select(o => o.Piece));

        static string Text(Plan plan) =>
            string.Join("\n", plan.NewPrefabs.Concat(plan.Holders).Concat(plan.Changes.Select(c => c.Kind + " " + c.Holder + " " + c.Slot + " " + c)).Concat(plan.Notes));

        public static void a_first_import_adds_each_occurrence_once_for_its_piece()
        {
            var d = Street.Make().Read();
            var plan = Make(d, new Made[0]);
            Check.Equal(3, plan.NewPrefabs.Count, "prefabs");
            Check.Equal(Street.RowPiece + "," + Street.StreetPiece, string.Join(",", plan.Holders), "holders, inner first");
            Check.Equal(5, plan.Changes.Count, "two rows in the street, three lamps in the row");
            Check.That(plan.Changes.All(c => c.Kind == Kind.Added), "not all added");
            var lamp = plan.Changes.Single(c => c.Slot == "street-5d02a9f4/lamp_4");
            Check.Equal("street/north/lamp_4, street/south/lamp_4: added", lamp.ToString(), "what is said");
        }

        public static void the_same_description_again_does_nothing()
        {
            var d = Street.Make().Read();
            var plan = Make(d, Done(Make(d, new Made[0])), All(d));
            Check.That(plan.Empty, "not empty: " + Text(plan));
        }

        public static void what_is_to_be_done_is_the_same_whatever_the_order()
        {
            var first = Street.Make();
            var made = Done(Make(first.Read(), new Made[0]));
            // A second export: a lamp moved, one taken away, one added, one changed by hand.
            var second = Street.Make();
            foreach (var e in second.Lamps(4)) e.Position[0] = 40;
            second.Entries.RemoveAll(e => e.Key == "lamp_2");
            foreach (var row in new[] { "north", "south" })
                second.Entries.Add(new Street.Entry
                {
                    Path = "street/" + row + "/lamp_0", Key = "lamp_0", Piece = Street.LampPiece,
                    Holder = "street/" + row, Parent = "street-5d02a9f4", Position = new double[] { -12, 0, 0 },
                });
            made.Single(m => m.Slot.EndsWith("/lamp_2")).Changed = true;
            var expected = Text(Make(second.Read(), made, All(first.Read())));
            Check.That(expected.Contains("Moved") && expected.Contains("Added") && expected.Contains("Kept"), expected);

            var random = new Random(394);
            for (var i = 0; i < 20; i++)
            {
                var shuffled = new Street { Entries = second.Entries.Take(1).Concat(second.Entries.Skip(1).OrderBy(_ => random.Next())).ToList() };
                var madeShuffled = made.OrderBy(_ => random.Next()).ToList();
                var prefabs = new HashSet<string>(All(first.Read()).OrderBy(_ => random.Next()));
                Check.Equal(expected, Text(Make(shuffled.Read(), madeShuffled, prefabs)), "another order");
            }
        }

        public static void a_moved_occurrence_is_moved_and_one_that_is_gone_is_taken_away()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            foreach (var e in d.Lamps(4)) e.Position[0] = 40;
            d.Entries.RemoveAll(e => e.Key == "lamp_2");
            var plan = Make(d.Read(), made, All(d.Read()));
            var moved = plan.Changes.Single(c => c.Kind == Kind.Moved);
            Check.Equal("street-5d02a9f4/lamp_4", moved.Slot, "moved");
            Check.Equal(40.0, moved.Place.Position[0], "to 40 m");
            Check.Equal("street-5d02a9f4/lamp_2", plan.Changes.Single(c => c.Kind == Kind.Removed).Slot, "taken away");
            Check.Equal(2, plan.Changes.Count, "nothing else");
        }

        public static void what_was_changed_is_never_taken_away_and_it_is_said()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            made.Single(m => m.Slot.EndsWith("/lamp_2")).Changed = true;
            var byHand = made.Single(m => m.Slot.EndsWith("/lamp_1"));
            byHand.Now = new Place(new double[] { 0, 1, 0 }, byHand.Given.Rotation, byHand.Given.Scale);
            d.Entries.RemoveAll(e => e.Key == "lamp_2" || e.Key == "lamp_1");
            var plan = Make(d.Read(), made, All(d.Read()));
            Check.Equal(2, plan.Changes.Count(c => c.Kind == Kind.Kept && c.Note.Contains("no longer in the description")), Text(plan));
            Check.That(plan.Changes.All(c => c.Kind != Kind.Removed), "taken away: " + Text(plan));
        }

        public static void a_place_given_by_hand_stays()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            var byHand = made.Single(m => m.Slot.EndsWith("/lamp_4"));
            byHand.Now = new Place(new double[] { 36, 1, 0 }, byHand.Given.Rotation, byHand.Given.Scale);
            Check.That(Make(d.Read(), made, All(d.Read())).Empty, "a place by hand is undone");
            foreach (var e in d.Lamps(4)) e.Position[0] = 40;
            var plan = Make(d.Read(), made, All(d.Read()));
            Check.Equal(Kind.Kept, plan.Changes.Single().Kind, "the description moves it");
            Check.That(plan.Changes.Single().Note.Contains("by hand"), "not said");
        }

        public static void another_piece_for_an_occurrence_replaces_its_prefab()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            var prefabs = All(d.Read());
            foreach (var e in d.Lamps(1)) e.Piece = "street_pieces/street-11111111.fbx";
            var plan = Make(d.Read(), made, prefabs);
            Check.Equal("street_pieces/street-11111111.fbx", string.Join(",", plan.NewPrefabs), "its prefab is made");
            var c = plan.Changes.Single();
            Check.Equal(Kind.Replaced, c.Kind, "kind");
            Check.Equal("street_prefabs/street-11111111.prefab", c.Source, "source");
        }

        public static void a_prefab_of_the_project_takes_the_place_of_a_piece()
        {
            var d = Street.Make().Read();
            var replaced = new HashSet<string> { "street-c3a1e980", "street-00000000" };
            Func<string, string> source = p => Description.PieceName(p) == "street-c3a1e980" ? "Assets/Lamp.prefab" : Source(p);
            var plan = Plan.Make(d, new Made[0], source, replaced, new HashSet<string>());
            Check.That(!plan.NewPrefabs.Contains(Street.LampPiece), "a prefab is made for a replaced piece");
            Check.That(plan.Changes.Where(c => c.Piece == Street.LampPiece).All(c => c.Source == "Assets/Lamp.prefab"), "not of the project's prefab");
            Check.Equal("no piece is named street-00000000 any more: the prefab given for it takes the place of nothing",
                string.Join("|", plan.Notes), "what is said");
        }

        public static void a_replaced_holder_places_nothing_in_it()
        {
            var d = Street.Make().Read();
            var plan = Plan.Make(d, new Made[0], Source, new HashSet<string> { "street-5d02a9f4" }, new HashSet<string>());
            Check.Equal(Street.StreetPiece, string.Join(",", plan.NewPrefabs), "only the street is made");
            Check.Equal(2, plan.Changes.Count, "the two rows");
            Check.That(plan.Notes.Single().Contains("is not placed"), "not said");
        }
    
        public static void an_occurrence_inside_a_part_is_said_by_its_path()
        {
            var d = Street.Make().WithBench();
            var plan = Make(d.Read(), new Made[0]);
            Check.Equal("street/benches/bench: added", plan.Changes.Single(c => c.Piece == Street.BenchPiece).ToString(), "added");
            var made = Done(plan);
            Check.Equal("benches/bench", made.Single(m => m.Slot.EndsWith("/bench")).Tail, "what the package keeps");
            d.Entries.RemoveAll(e => e.Key == "bench");
            plan = Make(d.Read(), made, All(Street.Make().WithBench().Read()));
            Check.Equal("street/benches/bench: taken away", plan.Changes.Single().ToString(), "taken away");
        }

        public static void a_replaced_occurrence_keeps_a_place_given_by_hand()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            var byHand = made.Single(m => m.Slot.EndsWith("/lamp_4"));
            byHand.Now = new Place(new double[] { 36, 1, 0 }, byHand.Given.Rotation, byHand.Given.Scale);
            foreach (var e in d.Lamps(4)) e.Piece = "street_pieces/street-11111111.fbx";
            var c = Make(d.Read(), made, All(Street.Make().Read())).Changes.Single();
            Check.Equal(Kind.Replaced, c.Kind, "kind");
            Check.That(c.KeepsItsPlace, "its place is given again");
            Check.That(c.Note != null && c.Note.Contains("by hand"), "not said: " + c);
        }

        public static void a_prefab_that_is_no_longer_placed_is_said_and_kept()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            foreach (var e in d.Entries.Where(e => e.Piece == Street.LampPiece)) e.Piece = "street_pieces/street-11111111.fbx";
            var plan = Make(d.Read(), made, All(Street.Make().Read()));
            Check.Equal("the prefab of street-c3a1e980 is no longer placed: it stays, with what was added to it", string.Join("|", plan.Notes), "what is said");
        }

        public static void an_occurrence_changed_by_hand_is_not_made_of_another_prefab()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            made.Single(m => m.Slot.EndsWith("/lamp_4")).Changed = true;
            foreach (var e in d.Lamps(4)) e.Piece = "street_pieces/street-11111111.fbx";
            var c = Make(d.Read(), made, All(Street.Make().Read())).Changes.Single();
            Check.Equal(Kind.Kept, c.Kind, "kind");
            Check.That(c.Note.Contains("changes made by hand"), "not said: " + c);
        }

        public static void an_occurrence_unpacked_by_hand_is_left_as_it_is()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            foreach (var m in made.Where(m => m.Slot.EndsWith("/lamp_4") || m.Slot.EndsWith("/lamp_2")))
            {
                m.Unpacked = true;
                m.Source = "";
            }
            d.Entries.RemoveAll(e => e.Key == "lamp_2");
            var plan = Make(d.Read(), made, All(d.Read()));
            Check.Equal(2, plan.Changes.Count(c => c.Kind == Kind.Kept && c.Note.Contains("unpacked by hand")), Text(plan));
            Check.Equal(2, plan.Changes.Count, Text(plan));
        }

        public static void a_change_upward_is_said_where_it_is()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            var lamp = made.Single(m => m.Slot.EndsWith("/lamp_2"));
            lamp.Changed = true;
            lamp.ChangedIn = "the prefab of the assembly";
            d.Entries.RemoveAll(e => e.Key == "lamp_2");
            var c = Make(d.Read(), made, All(d.Read())).Changes.Single();
            Check.Equal(Kind.Kept, c.Kind, "kind");
            Check.That(c.Note.Contains("in the prefab of the assembly"), "where: " + c);
        }

        public static void the_plan_says_the_materials_and_the_normal_maps()
        {
            var d = Street.Make().Read();
            var plan = Make(d, Done(Make(d, new Made[0])), All(d));
            plan.Materials.Add("iron: Assets/iron.mat, on street-c3a1e980");
            plan.NormalMaps.Add("Assets/street_pieces/x_textures/wood_normal.png");
            Check.That(!plan.Empty, "empty");
            Check.Equal("iron: Assets/iron.mat, on street-c3a1e980|Assets/street_pieces/x_textures/wood_normal.png: marked as a normal map",
                string.Join("|", plan.Lines()), "what is said");
        }

        public static void what_is_taken_away_is_said_with_what_a_scene_may_lose()
        {
            var d = Street.Make();
            var made = Done(Make(d.Read(), new Made[0]));
            d.Entries.RemoveAll(e => e.Key == "lamp_2");
            var lines = Make(d.Read(), made, All(d.Read())).Lines().ToList();
            Check.Equal("street/north/lamp_2, street/south/lamp_2: taken away|" + Plan.SceneWarning, string.Join("|", lines), "what is said");
        }
    }
}
