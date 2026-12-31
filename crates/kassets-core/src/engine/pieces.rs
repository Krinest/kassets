//! The file of what is broken before the game runs, one for each output that has something to break.
//! `docs/pieces.md` says how it is written, for whoever reads it.

use std::collections::HashMap;

use glam::Vec2;

use super::breaks::Break;
use super::worn::Laid;
use crate::matters::{Matter, cover};
use crate::model::Surface;
use crate::solids::{Budget, Refusal};

/// The first bytes of the file.
const MARK: [u8; 4] = *b"KAPC";

/// The version of the file, which is not that of the build. A reader refuses one that it does not know.
const VERSION: u32 = 1;

/// What a run has in the place of a contact when it is on the outside of the shape.
const OUTSIDE: u32 = u32::MAX;
/// The same for faces inside that are too thin to be a contact.
const THIN: u32 = u32::MAX - 1;

/// A number of the file.
type Word = [u8; 4];

fn whole(number: u32) -> Word {
    number.to_le_bytes()
}

fn real(number: f32) -> Word {
    // -0 is 0.
    (number + 0.0).to_le_bytes()
}

/// Rows of as many numbers each.
#[derive(Default)]
struct Table {
    rows: u32,
    bytes: Vec<u8>,
}

impl Table {
    fn add<const N: usize>(&mut self, row: [Word; N]) {
        self.bytes.extend_from_slice(row.as_flattened());
        self.rows += 1;
    }
}

/// A part that is to be broken.
pub(super) struct Breaking<'a> {
    /// Its identity in its output.
    pub id: String,
    /// To say it.
    pub path: String,
    pub matter: &'a Matter,
    pub made: Break,
    /// The materials of the model that its mesh wears, each with the one of the output that it became.
    pub worn: Vec<(Option<usize>, usize)>,
}

/// A material of the output: its identity, and how its pictures lie.
pub(super) type Worn = (String, Option<Laid>);

/// The pieces of the parts of an output, as they are added.
#[derive(Default)]
pub(super) struct Pieces {
    parts: Table,
    materials: Table,
    pieces: Table,
    runs: Table,
    contacts: Table,
    cracks: Table,
    points: Table,
    normals: Table,
    uvs: Table,
    triangles: Table,
    envelope_points: Table,
    envelope_triangles: Table,
    texts: Vec<u8>,
    /// The places of the materials, by their identities.
    known: HashMap<String, u32>,
    /// What is left for the parts that come after: all of them have one, or each would add as much.
    budget: Budget,
}

impl Pieces {
    pub fn is_empty(&self) -> bool {
        self.parts.rows == 0
    }

    /// Breaks a part and adds its pieces. `faces` are the materials of its [`Break::breakable`], in the order of
    /// its faces. Nothing is added when it is refused, nor when `go_on` stops it.
    pub fn add(
        &mut self,
        part: &Breaking,
        faces: &[Worn],
        inside: &Worn,
        go_on: &dyn Fn() -> bool,
    ) -> Result<(), Refusal> {
        let (broken, drawn) = part.made.drawn(&mut self.budget, go_on)?;
        let given = &part.made.breakable.faces;
        let of_mark = |mark: u32| given.iter().position(|it| it.mark == mark);

        let (first_piece, first_contact) = (self.pieces.rows, self.contacts.rows);
        for (piece, surfaces) in broken.pieces.iter().zip(drawn) {
            let first_run = self.runs.rows;
            for (mark, mut surface) in surfaces {
                let Some(at) = of_mark(mark) else {
                    let material = self.material(&inside.0);
                    let uvs = laid(&surface, inside);
                    let mut left = &surface.triangles[..];
                    for same in piece.contacts.chunk_by(|a, b| a == b) {
                        let (run, after) = left.split_at(same.len());
                        left = after;
                        let contact = same[0].map_or(THIN, |contact| first_contact + contact);
                        self.run((&surface, &uvs[..]), run, material, contact);
                    }
                    continue;
                };
                if let Some(pattern) = given[at].cover {
                    cover(&mut surface, pattern);
                }
                let material = self.material(&faces[at].0);
                let uvs = laid(&surface, &faces[at]);
                self.run((&surface, &uvs[..]), &surface.triangles, material, OUTSIDE);
            }
            let first_point = self.envelope_points.rows;
            let first_triangle = self.envelope_triangles.rows;
            // The form has a corner once for each of its flat faces, for their normals. Here it is there once.
            let mut known: HashMap<[Word; 3], u32> = HashMap::new();
            for triangle in &piece.envelope.triangles {
                let places = triangle.map(|corner| {
                    let place = piece.envelope.positions[corner as usize];
                    place.to_array().map(real)
                });
                let [a, b, c] = places;
                // Two corners that were rounded to one place: the triangles beside this one meet there.
                if a == b || b == c || c == a {
                    continue;
                }
                let corners = places.map(|place| {
                    *known.entry(place).or_insert_with(|| {
                        self.envelope_points.add(place);
                        self.envelope_points.rows - 1 - first_point
                    })
                });
                self.envelope_triangles.add(corners.map(whole));
            }
            let [x, y, z] = piece.centre.map(|number| real(number as f32));
            self.pieces.add([
                real(piece.volume as f32),
                x,
                y,
                z,
                whole(first_run),
                whole(self.runs.rows - first_run),
                whole(first_point),
                whole(self.envelope_points.rows - first_point),
                whole(first_triangle),
                whole(self.envelope_triangles.rows - first_triangle),
            ]);
        }
        for contact in &broken.contacts {
            let first_crack = self.cracks.rows;
            for [from, to] in &contact.cracks {
                let [a, b, c] = from.to_array().map(real);
                let [d, e, f] = to.to_array().map(real);
                self.cracks.add([a, b, c, d, e, f]);
            }
            let [one, other] = contact.pieces.map(|piece| whole(first_piece + piece));
            let [x, y, z] = contact.centre.map(|number| real(number as f32));
            let [across, up, deep] = contact.way.map(|number| real(number as f32));
            self.contacts.add([
                one,
                other,
                real(contact.area as f32),
                x,
                y,
                z,
                across,
                up,
                deep,
                whole(first_crack),
                whole(self.cracks.rows - first_crack),
            ]);
        }
        let mut row = [[0; 4]; 14];
        let [start, length] = self.text(&part.id);
        let numbers = [
            start,
            length,
            first_piece,
            self.pieces.rows - first_piece,
            first_contact,
            self.contacts.rows - first_contact,
        ];
        let (head, from) = row.split_at_mut(numbers.len());
        head.copy_from_slice(&numbers.map(whole));
        from.as_flattened_mut().copy_from_slice(&part.made.from);
        self.parts.add(row);
        Ok(())
    }

    /// Adds triangles of a piece, of one material and one contact, with corners of their own: what leaves
    /// them out leaves nothing of them.
    fn run(
        &mut self,
        (surface, uvs): (&Surface, &[Vec2]),
        triangles: &[[u32; 3]],
        material: u32,
        contact: u32,
    ) {
        let (first_point, first_triangle) = (self.points.rows, self.triangles.rows);
        let mut known: HashMap<u32, u32> = HashMap::new();
        for triangle in triangles {
            let corners = triangle.map(|corner| {
                *known.entry(corner).or_insert_with(|| {
                    let at = corner as usize;
                    let uv = uvs.get(at).copied().unwrap_or_default();
                    self.points.add(surface.positions[at].to_array().map(real));
                    self.normals.add(surface.normals[at].to_array().map(real));
                    // V goes up in the file, as in the FBX, and down in the model.
                    self.uvs.add([uv.x, 1.0 - uv.y].map(real));
                    self.points.rows - 1 - first_point
                })
            });
            self.triangles.add(corners.map(whole));
        }
        let row = [
            first_point,
            self.points.rows - first_point,
            first_triangle,
            self.triangles.rows - first_triangle,
            material,
            contact,
        ];
        self.runs.add(row.map(whole));
    }

    /// The place of a material, which is added the first time.
    fn material(&mut self, id: &str) -> u32 {
        if let Some(&known) = self.known.get(id) {
            return known;
        }
        let place = self.materials.rows;
        let text = self.text(id);
        self.materials.add(text.map(whole));
        self.known.insert(id.to_owned(), place);
        place
    }

    /// Where a text begins among the others, and its length in bytes.
    fn text(&mut self, text: &str) -> [u32; 2] {
        let start = self.texts.len() as u32;
        self.texts.extend_from_slice(text.as_bytes());
        [start, text.len() as u32]
    }

    /// The whole file: its head, which says where each table begins and how many rows it has, then the tables.
    /// The budget holds it far under what its places can say.
    pub fn bytes(mut self) -> Vec<u8> {
        let length = self.texts.len() as u32;
        self.texts.resize(self.texts.len().next_multiple_of(4), 0);
        let tables = [
            self.parts,
            self.materials,
            self.pieces,
            self.runs,
            self.contacts,
            self.cracks,
            self.points,
            self.normals,
            self.uvs,
            self.triangles,
            self.envelope_points,
            self.envelope_triangles,
            Table {
                rows: length,
                bytes: self.texts,
            },
        ];
        let head = 4 * (3 + 2 * tables.len());
        let size = head + tables.iter().map(|it| it.bytes.len()).sum::<usize>();
        let mut file = Vec::with_capacity(size);
        file.extend_from_slice(&MARK);
        file.extend_from_slice(&whole(VERSION));
        file.extend_from_slice(&whole(size as u32));
        let mut start = head;
        for table in &tables {
            file.extend_from_slice(&whole(start as u32));
            file.extend_from_slice(&whole(table.rows));
            start += table.bytes.len();
        }
        for table in &tables {
            file.extend_from_slice(&table.bytes);
        }
        file
    }
}

/// The coordinates of a surface that an engine reads: those of the pictures of its material, or the first ones
/// that it has. The FBX has the same.
fn laid(surface: &Surface, (_, laid): &Worn) -> Vec<Vec2> {
    match laid {
        Some(laid) => laid.on(surface),
        None => surface.uv_sets.first().cloned().unwrap_or_default(),
    }
}
