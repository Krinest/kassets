// SPDX-License-Identifier: MIT
#if KASSETS_PIECES
using System.Globalization;
using System.IO;
using System.Linq;
using NUnit.Framework;
using UnityEngine;

namespace Kassets.Tests
{
    // The pieces of two parts that rest on one another, on the yard of Data~/broken with the description of Data~/held, whose
    // build has none: each test writes one in the description, with the numbers of a contact that the pieces file of Kassets
    // has in the space of its part, so that the rest is read as that contact is. Where the two parts are does not matter here.
    public sealed partial class ExportTests
    {
        // The first contact of a part, as the file of the pieces of its output has it in the axes of Kassets, and the first piece of it.
        (PiecesFile.Contact Contact, int Piece) ContactOf(string piecesFile, string part)
        {
            var file = PiecesFile.Read(Path.Combine(build, "pieces", piecesFile));
            var of = file.Parts.Single(p => p.Id == part);
            Assume.That(of.Contacts.Count, Is.GreaterThan(0), part + " has a contact");
            var contact = file.Contacts[of.Contacts.First];
            return (contact, contact.First - of.Pieces.First);
        }

        static string Written(double n) => n.ToString("R", CultureInfo.InvariantCulture);

        // A rest of the yard between two parts, by their paths and made_froms, of one row from the first piece of a contact of the first
        // part, with its area, centre and direction.
        static string Rest(string[] first, string firstMadeFrom, string[] second, string secondMadeFrom, PiecesFile.Contact contact, int piece) =>
            "{\"between\":[{\"path\":[" + string.Join(",", first.Select(s => "\"" + s + "\"")) + "],\"made_from\":\"" + firstMadeFrom + "\"},"
            + "{\"path\":[" + string.Join(",", second.Select(s => "\"" + s + "\"")) + "],\"made_from\":\"" + secondMadeFrom + "\"}],"
            + "\"pieces\":[[" + piece + ",0," + string.Join(",", new[] { contact.Area }.Concat(contact.Centre).Concat(contact.Direction).Select(n => Written(n))) + "]]}";

        void WithRests(params string[] rests) => Edit(YardFile, t => t.Replace("\n  \"not_broken\"", "\n  \"rests\": [\n    " + string.Join(",\n    ", rests) + "\n  ],\n  \"not_broken\""));

        static string MadeFrom(string output, string part) => Pieces(output).parts.Single(p => p.id == part).madeFrom;

        // As the first contact of the part, which the export turned to the axes of Unity.
        static void IsAsTheContact(PiecesThatTouch row, PartInPieces part, string what)
        {
            Assert.That(row.centre, Is.EqualTo(part.contacts[0].centre), what + ": the centre is where the part has it");
            Assert.That(row.direction, Is.EqualTo(part.contacts[0].direction), what + ": the direction is the way the part has it");
            Assert.That(row.area, Is.EqualTo(part.contacts[0].area), what + ": the area");
        }

        [Test]
        public void rests_are_in_the_axes_of_unity()
        {
            ExportHeld();
            var (contact, piece) = ContactOf("yard.pieces", "post/column");
            WithRests(Rest(new[] { "post/column" }, MadeFrom("yard", "post/column"), new[] { "wall", "body" }, MadeFrom("wall", "body"), contact, piece));

            ExpectHook();
            Assert.That(Export.Run(folders).Written, Does.Contain(Asset("yard")));

            var rest = Pieces("yard").rests.Single();
            Assert.That(rest.between.Select(p => p.path), Is.EqualTo(new[] { "post/column", "wall/body" }));
            var row = rest.pieces.Single();
            Assert.That((row.first, row.second), Is.EqualTo((piece, 0)));
            IsAsTheContact(row, Pieces("yard").parts.Single(p => p.id == "post/column"), "post/column");
            // X goes the other way in Unity: a direction across X of Kassets is turned, one up is not.
            Assert.That(row.direction.x, Is.EqualTo(0f - contact.Direction[0]));
            Assert.That(row.direction.y, Is.EqualTo(contact.Direction[1]));
        }

        [Test]
        public void a_rest_in_a_model_that_is_mirrored_is_where_its_pieces_are()
        {
            ExportHeld();
            var (contact, piece) = ContactOf("parts-wall-mirrored-8c78c76c31.pieces", "body");
            // The mirrored wall comes first, for the rest to be in its space: the order of the nodes is not what is read here.
            WithRests(Rest(new[] { "wall_mirrored", "body" }, MadeFrom("wall, mirrored", "body"), new[] { "post/column" }, MadeFrom("yard", "post/column"), contact, piece));

            ExpectHook();
            Export.Run(folders);

            var row = Pieces("yard").rests.Single().pieces.Single();
            IsAsTheContact(row, Pieces("wall, mirrored").parts.Single(), "the mirrored wall");
            // In the world, the centre is on the mesh of the mirrored wall, and not on its other side.
            var body = Load(Variant("yard")).transform.Find("wall_mirrored/body");
            var bounds = body.GetComponent<MeshFilter>().sharedMesh.bounds;
            Assert.That(Mathf.Sqrt(bounds.SqrDistance(row.centre)), Is.LessThan(0.0101f), "in its mesh");
        }

        [Test]
        public void a_rest_between_two_models_is_in_what_places_both()
        {
            ExportHeld();
            var (contact, piece) = ContactOf("parts.wall.pieces", "body");
            WithRests(Rest(new[] { "wall", "body" }, MadeFrom("wall", "body"), new[] { "wall_mirrored", "body" }, MadeFrom("wall, mirrored", "body"), contact, piece));

            ExpectHook();
            Export.Run(folders);

            var rest = Pieces("yard").rests.Single();
            Assert.That(rest.between.Select(p => string.Join(",", p.ids)), Is.EqualTo(new[] { "wall,body", "wall_mirrored,body" }), "through the occurrences");
            Assert.That(rest.between.Select(p => p.path), Is.EqualTo(new[] { "wall/body", "wall_mirrored/body" }));
            Assert.That(rest.between.Select(p => p.madeFrom), Is.EqualTo(new[] { MadeFrom("wall", "body"), MadeFrom("wall, mirrored", "body") }));
            foreach (var p in rest.between)
            {
                // As a game goes from a part to its pieces: the closest HasPieces from its object up.
                var has = Load(Variant("yard")).transform.Find(p.path).GetComponentInParent<HasPieces>(true);
                Assert.That(has.pieces.parts.Single(part => part.id == p.ids.Last()).madeFrom, Is.EqualTo(p.madeFrom), p.path);
            }
            Assert.That(Pieces("wall").rests, Is.Empty, "the wall says nothing of what lies on it");
            Assert.That(Pieces("wall, mirrored").rests, Is.Empty);
        }

        [Test]
        public void a_build_without_rests_has_none()
        {
            ExportHeld();
            Assert.That(Pieces("yard").rests, Is.Not.Null.And.Empty);
            var (contact, piece) = ContactOf("parts.wall.pieces", "body");
            var held = File.ReadAllText(Path.Combine(build, YardFile));

            WithRests(Rest(new[] { "wall", "body" }, MadeFrom("wall", "body"), new[] { "wall_mirrored", "body" }, MadeFrom("wall, mirrored", "body"), contact, piece));
            ExpectHook();
            Assert.That(Export.Run(folders).Written, Does.Contain(Asset("yard")));
            File.WriteAllText(Path.Combine(build, YardFile), held);
            ExpectHook();
            Export.Run(folders);

            Assert.That(Pieces("yard").rests, Is.Empty, "what rested is not there any more");
            Assert.That(Fixings("yard").Length, Is.EqualTo(4), "and what holds is the same");
        }

        [Test]
        public void a_rest_of_the_pieces_of_another_build_is_refused()
        {
            ExportHeld();
            var (contact, piece) = ContactOf("parts.wall.pieces", "body");
            var files = Files();
            WithRests(Rest(new[] { "wall", "body" }, new string('0', 64), new[] { "wall_mirrored", "body" }, MadeFrom("wall, mirrored", "body"), contact, piece));

            Assert.That(Assert.Throws<Build.Error>(() => Export.Run(folders)).Message, Does.Contain("the rest 1").And.Contain("two builds"));
            NothingWritten(files);
        }
    }
}
#endif
