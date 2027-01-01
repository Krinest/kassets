//! The file of what is broken before the game runs, one for each output that has something to break.
//! `docs/pieces.md` says how it is written, for whoever reads it.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;

use glam::{Vec2, Vec3};

use super::MOST_TEXT;
use super::breaks::{Break, Drawn};
use super::worn::Laid;
use crate::fixings::Face;
use crate::matters::{Matter, cover};
use crate::model::Surface;
use crate::solids::{BrokenPart, Inside};

/// The first bytes of the file.
const MARK: [u8; 4] = *b"KAPC";

/// The version of the file, which is not that of the build. A reader refuses one that it does not know.
const VERSION: u32 = 1;

/// What a run has in the place of a contact when it is on the outside of the shape.
const OUTSIDE: u32 = u32::MAX;
/// The same for faces inside that are no contact: too thin, or between two bits of one piece.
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

/// What a shape of a part wears in the output.
pub(super) struct WornShape {
    /// For each of its [`faces`](crate::matters::Painted::faces).
    pub faces: Vec<Worn>,
    pub inside: Worn,
}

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
}

impl Pieces {
    pub fn is_empty(&self) -> bool {
        self.parts.rows == 0
    }

    /// Adds the pieces of a part. `worn` is for each shape of its [`Break::breakable`].
    pub fn add(
        &mut self,
        part: &Breaking,
        (broken, drawn): (&BrokenPart, Drawn),
        worn: &[WornShape],
    ) {
        let shapes = &part.made.breakable.shapes;
        let (first_piece, first_contact) = (self.pieces.rows, self.contacts.rows);
        let mut drawn = drawn.into_iter();
        for piece in &broken.pieces {
            let first_run = self.runs.rows;
            let bits = piece.bits.iter().zip(drawn.by_ref());
            let surfaces = bits.flat_map(|(bit, own)| own.into_iter().map(move |own| (bit, own)));
            for (bit, (mark, mut surface)) in surfaces {
                let of = bit.of as usize;
                let (given, worn) = (&shapes[of].faces, &worn[of]);
                let Some(at) = given.iter().position(|it| it.mark == mark) else {
                    let material = self.material(&worn.inside.0);
                    let uvs = laid(&surface, &worn.inside);
                    let mut left = &surface.triangles[..];
                    for same in bit.inside.chunk_by(|a, b| a == b) {
                        let (run, after) = left.split_at(same.len());
                        left = after;
                        let contact = match same[0] {
                            Inside::Contact(contact) => first_contact + contact,
                            Inside::Joined | Inside::Other => THIN,
                        };
                        self.run((&surface, &uvs[..]), run, material, contact);
                    }
                    continue;
                };
                if let Some(pattern) = given[at].cover {
                    cover(&mut surface, pattern);
                }
                let material = self.material(&worn.faces[at].0);
                let uvs = laid(&surface, &worn.faces[at]);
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

/// The bytes of the head, and those of a row of the parts.
const HEAD: u64 = 116;
const PART: usize = 56;
/// The place of the texts among the tables.
const TEXTS: usize = 12;

/// The parts of a file of pieces, by their identities, each with what it was made from. Nothing else of the file
/// is read. None for one that is not understood: it may be any.
pub(super) fn made_from(file: &mut (impl Read + Seek)) -> Option<HashMap<String, [u8; 32]>> {
    let length = file.seek(SeekFrom::End(0)).ok()?;
    // Many rows may name one long text.
    let mut left = MOST_TEXT as u64;
    let mut read = |start: u64, size: u64| {
        left = left.checked_sub(size)?;
        if start.checked_add(size)? > length {
            return None;
        }
        let mut bytes = vec![0; size as usize];
        file.seek(SeekFrom::Start(start)).ok()?;
        file.read_exact(&mut bytes).ok()?;
        Some(bytes)
    };
    let number = |bytes: &[u8], at: usize| {
        let word: Word = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u64::from(u32::from_le_bytes(word)))
    };
    let head = read(0, HEAD)?;
    if head[..4] != MARK || number(&head, 4)? != u64::from(VERSION) {
        return None;
    }
    let table = |at: usize| Some((number(&head, 12 + 8 * at)?, number(&head, 16 + 8 * at)?));
    let ((first, rows), (texts, _)) = (table(0)?, table(TEXTS)?);
    let rows = read(first, rows * PART as u64)?;
    let parts = rows.as_chunks::<PART>().0.iter().map(|row| {
        let id = read(texts + number(row, 0)?, number(row, 4)?)?;
        let from: [u8; 32] = row[24..].try_into().ok()?;
        Some((String::from_utf8(id).ok()?, from))
    });
    parts.collect()
}

/// The bytes of a row of each table.
const ROWS: [usize; 13] = [PART, 8, 40, 24, 44, 24, 12, 12, 8, 12, 12, 12, 1];
/// The places of some of them.
const PARTS: usize = 0;
const PIECES: usize = 2;
const RUNS: usize = 3;
const CONTACTS: usize = 4;
const POINTS: usize = 6;
const TRIANGLES: usize = 9;
const ENVELOPE_POINTS: usize = 10;
const ENVELOPE_TRIANGLES: usize = 11;

/// The pieces of a part of a file, by its identity.
pub(super) struct OfPart {
    /// What it was made from.
    pub from: [u8; 32],
    /// Their triangles, each with the number of its piece in the part.
    pub triangles: Vec<Face>,
    /// The pieces that one shape was cut into there, two by two: what only touches has no triangle.
    pub cut: HashSet<[u32; 2]>,
}

/// A whole file, to read the pieces of its parts back. It may be any: what is wrong with it is a sentence.
pub(super) struct OfFile<'a> {
    rows: Rows<'a>,
    /// The row of each part, by its identity: many of them may be asked for.
    parts: HashMap<&'a [u8], u32>,
}

impl<'a> OfFile<'a> {
    pub fn open(file: &'a [u8]) -> Result<Self, String> {
        let rows = Rows::open(file)?;
        let first = rows.start(TEXTS)?;
        let mut parts = HashMap::new();
        for part in 0..rows.count(PARTS)? {
            let text = rows.range(TEXTS, rows.row(PARTS, part)?, 0)?;
            let text = file.get(first + text.start as usize..first + text.end as usize);
            parts.entry(text.ok_or("it is cut")?).or_insert(part);
        }
        Ok(Self { rows, parts })
    }

    /// The pieces of a part. None when it has none there.
    pub fn part(&self, id: &str) -> Result<Option<OfPart>, String> {
        let Some(&part) = self.parts.get(id.as_bytes()) else {
            return Ok(None);
        };
        let file = &self.rows;
        let row = file.row(PARTS, part)?;
        // Each triangle is of one run, and each run of one piece: a file that says more is wrong.
        let mut runs = file.count(RUNS)?;
        let mut left = file.count(TRIANGLES)?;
        let (mut triangles, mut cut) = (Vec::new(), HashSet::new());
        let pieces = file.range(PIECES, row, 8)?;
        for (number, piece) in (0..).zip(pieces.clone()) {
            for run in file.range(RUNS, file.row(PIECES, piece)?, 16)? {
                runs = runs.checked_sub(1).ok_or("its pieces share their runs")?;
                let run = file.row(RUNS, run)?;
                let contact = word(run, 20)?;
                if contact < THIN {
                    let contact = file.row(CONTACTS, contact)?;
                    let of_part = |at: usize| {
                        let piece = word(contact, at)?.checked_sub(pieces.start);
                        piece.ok_or_else(|| "a contact is of a piece of another part".to_owned())
                    };
                    cut.insert([of_part(0)?, of_part(4)?]);
                }
                let points = file.range(POINTS, run, 0)?;
                for triangle in file.range(TRIANGLES, run, 8)? {
                    left = left
                        .checked_sub(1)
                        .ok_or("its runs share their triangles")?;
                    let row = file.row(TRIANGLES, triangle)?;
                    let mut corners = [Vec3::ZERO; 3];
                    for (at, corner) in corners.iter_mut().enumerate() {
                        let point = points.start.checked_add(word(row, 4 * at)?);
                        let point = point.filter(|point| points.contains(point));
                        let point =
                            point.ok_or("a triangle has a corner that is no point of its run")?;
                        *corner = place(file.row(POINTS, point)?)?;
                    }
                    triangles.push((number, corners));
                }
            }
        }
        let from: [u8; 32] = row[24..].try_into().map_err(|_| "it is cut")?;
        Ok(Some(OfPart {
            from,
            triangles,
            cut,
        }))
    }
}

/// What a part was made from, and the envelope of each of its pieces, in their order.
pub(super) type Envelopes = ([u8; 32], Vec<Surface>);

impl OfFile<'_> {
    /// Those of a part. None when it has none there.
    pub fn envelopes(&self, id: &str) -> Result<Option<Envelopes>, String> {
        let Some(&part) = self.parts.get(id.as_bytes()) else {
            return Ok(None);
        };
        let file = &self.rows;
        let row = file.row(PARTS, part)?;
        // Each point and each triangle is of one envelope, as in `part`: a file that says more is wrong.
        let mut points_left = file.count(ENVELOPE_POINTS)?;
        let mut triangles_left = file.count(ENVELOPE_TRIANGLES)?;
        let mut envelopes = Vec::new();
        for piece in file.range(PIECES, row, 8)? {
            let piece = file.row(PIECES, piece)?;
            let points = file.range(ENVELOPE_POINTS, piece, 24)?;
            points_left = points_left
                .checked_sub(points.end - points.start)
                .ok_or("its pieces share their envelopes")?;
            let positions = points
                .clone()
                .map(|point| place(file.row(ENVELOPE_POINTS, point)?));
            let positions = positions.collect::<Result<Vec<Vec3>, String>>()?;
            let mut triangles = Vec::new();
            let all = file.range(ENVELOPE_TRIANGLES, piece, 32)?;
            triangles_left = triangles_left
                .checked_sub(all.end - all.start)
                .ok_or("its envelopes share their triangles")?;
            for triangle in all {
                let triangle = file.row(ENVELOPE_TRIANGLES, triangle)?;
                let mut corners = [0; 3];
                for (at, corner) in corners.iter_mut().enumerate() {
                    *corner = word(triangle, 4 * at)?;
                }
                if corners.iter().any(|&it| it >= points.end - points.start) {
                    return Err("an envelope has a corner that is none of its points".to_owned());
                }
                triangles.push(corners);
            }
            envelopes.push(Surface {
                positions,
                triangles,
                ..Surface::default()
            });
        }
        let from: [u8; 32] = row[24..].try_into().map_err(|_| "it is cut")?;
        Ok(Some((from, envelopes)))
    }
}

/// A number of a row, from its byte.
fn word(row: &[u8], at: usize) -> Result<u32, String> {
    let word = row.get(at..at + 4).and_then(|it| Word::try_from(it).ok());
    Ok(u32::from_le_bytes(word.ok_or("it is cut")?))
}

fn place(row: &[u8]) -> Result<Vec3, String> {
    let [x, y, z] = [word(row, 0)?, word(row, 4)?, word(row, 8)?].map(f32::from_bits);
    let place = Vec3::new(x, y, z);
    match place.is_finite() {
        true => Ok(place),
        false => Err("a point of it is nowhere".to_owned()),
    }
}

/// The tables of a file, whose head was looked at.
struct Rows<'a>(&'a [u8]);

impl<'a> Rows<'a> {
    fn open(file: &'a [u8]) -> Result<Self, String> {
        if !file.starts_with(&MARK) {
            return Err("it is no file of pieces".to_owned());
        }
        let version = word(file, 4)?;
        if version != VERSION {
            return Err(format!(
                "it is of the version {version}, and not of {VERSION}"
            ));
        }
        if word(file, 8)? as usize != file.len() {
            return Err("it is cut".to_owned());
        }
        let rows = Self(file);
        for (table, size) in ROWS.iter().enumerate() {
            let (start, count) = (rows.start(table)?, rows.count(table)?);
            let bytes = u64::from(count) * *size as u64;
            if start as u64 + bytes > file.len() as u64 {
                return Err("a table goes out of it".to_owned());
            }
        }
        Ok(rows)
    }

    fn start(&self, table: usize) -> Result<usize, String> {
        Ok(word(self.0, 12 + 8 * table)? as usize)
    }

    fn count(&self, table: usize) -> Result<u32, String> {
        word(self.0, 16 + 8 * table)
    }

    fn row(&self, table: usize, row: u32) -> Result<&'a [u8], String> {
        if row >= self.count(table)? {
            return Err("it names a row that is not there".to_owned());
        }
        let start = self.start(table)? + row as usize * ROWS[table];
        let row = self.0.get(start..start + ROWS[table]);
        row.ok_or_else(|| "it is cut".to_owned())
    }

    /// The rows of a table that a row names, from its byte `at`: the first one, and how many.
    fn range(&self, table: usize, row: &[u8], at: usize) -> Result<Range<u32>, String> {
        let (first, count) = (word(row, at)?, word(row, at + 4)?);
        let end = first.checked_add(count);
        let most = self.count(table)?;
        let end = end.filter(|end| *end <= most);
        Ok(first..end.ok_or("it names rows that are not there")?)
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

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn a_file_that_is_not_understood_has_no_parts() {
        let mut pieces = Pieces::default();
        for (id, from) in [("", 1), ("wall", 2)] {
            let [start, length] = pieces.text(id);
            let mut row = [[0; 4]; 14];
            row[0] = whole(start);
            row[1] = whole(length);
            row[6..].as_flattened_mut().fill(from);
            pieces.parts.add(row);
        }
        let bytes = pieces.bytes();
        let read = |bytes: &[u8]| made_from(&mut Cursor::new(bytes));
        let wanted = [("", 1), ("wall", 2)].map(|(id, from)| (id.to_owned(), [from; 32]));
        assert_eq!(read(&bytes), Some(HashMap::from(wanted)));

        // Cut, of another version, or with a table that goes out of it.
        assert_eq!(read(&bytes[..bytes.len() - 4]), None);
        assert_eq!(read(b""), None);
        for (at, word) in [(4, 2), (12, u32::MAX), (16, u32::MAX), (116, u32::MAX)] {
            let mut other = bytes.clone();
            other[at..at + 4].copy_from_slice(&whole(word));
            assert_eq!(read(&other), None, "{at}");
        }
    }

    /// A post in two pieces of two triangles each, after a part that has none.
    fn post() -> Vec<u8> {
        let mut pieces = Pieces::default();
        let leaf = pieces.text("leaf");
        for piece in 0..2_u16 {
            let corners = [[0, 0], [1, 0], [1, 1], [0, 1]];
            let corners =
                corners.map(|[x, y]| Vec3::new(f32::from(x + 2 * piece), f32::from(y), 0.0));
            let surface = Surface {
                positions: corners.to_vec(),
                normals: vec![Vec3::Z; 4],
                ..Surface::default()
            };
            let first = pieces.runs.rows;
            // Each in a run of its own.
            for triangle in [[0, 1, 2], [0, 2, 3]] {
                pieces.run((&surface, &[]), &[triangle], 0, OUTSIDE);
            }
            let mut row = [[0; 4]; 10];
            (row[4], row[5]) = (whole(first), whole(2));
            pieces.pieces.add(row);
        }
        let post = pieces.text("post");
        for ([start, length], first, count) in [(leaf, 0, 0), (post, 0, 2)] {
            let mut row = [[0; 4]; 14];
            let numbers = [start, length, first, count].map(whole);
            row[..4].copy_from_slice(&numbers);
            row[6..].as_flattened_mut().fill(7);
            pieces.parts.add(row);
        }
        pieces.bytes()
    }

    fn part_of(file: &[u8], id: &str) -> Result<Option<OfPart>, String> {
        OfFile::open(file)?.part(id)
    }

    #[test]
    fn the_parts_of_a_file_are_gone_through_once() {
        let file = post();
        let mut file = OfFile::open(&file).unwrap();
        let known = [(&b"leaf"[..], 0), (&b"post"[..], 1)];
        assert_eq!(file.parts, HashMap::from(known));
        // Nothing else is asked which row is that of a part.
        file.parts.clear();
        assert!(file.part("post").unwrap().is_none());
    }

    #[test]
    fn the_pieces_of_a_part_are_read_back() {
        let file = post();
        let read = part_of(&file, "post").unwrap().unwrap();
        assert_eq!(read.from, [7; 32]);
        let of_piece: Vec<u32> = read.triangles.iter().map(|(piece, _)| *piece).collect();
        assert_eq!(of_piece, [0, 0, 1, 1]);
        let corners = [[2.0, 0.0], [3.0, 1.0], [2.0, 1.0]];
        let corners = corners.map(|[x, y]| Vec3::new(x, y, 0.0));
        assert_eq!(read.triangles[3].1, corners);
        assert!(
            part_of(&file, "leaf")
                .unwrap()
                .unwrap()
                .triangles
                .is_empty()
        );
        assert!(part_of(&file, "pos").unwrap().is_none());
    }

    #[test]
    fn a_file_that_is_wrong_is_refused_with_a_sentence() {
        let file = post();
        let refused = |file: &[u8]| part_of(file, "post").err().unwrap_or_default();
        assert_eq!(refused(b""), "it is no file of pieces");
        assert_eq!(refused(&file[..file.len() - 4]), "it is cut");
        let mut other = file.clone();
        other[4] = 2;
        assert_eq!(refused(&other), "it is of the version 2, and not of 1");
        // Whatever a number of it says, it is read or refused, and nothing is made without an end.
        for at in (0..file.len()).step_by(4) {
            for word in [0, 1, 3, 1 << 20, 0x7fc0_0000, u32::MAX - 1, u32::MAX] {
                let mut other = file.clone();
                other[at..at + 4].copy_from_slice(&whole(word));
                match part_of(&other, "post") {
                    Ok(read) => assert!(read.is_none_or(|it| it.triangles.len() <= 4)),
                    Err(why) => assert!(!why.is_empty()),
                }
                match OfFile::open(&other).and_then(|file| file.envelopes("post")) {
                    Ok(read) => assert!(read.is_none_or(|(_, all)| all.len() <= 2)),
                    Err(why) => assert!(!why.is_empty()),
                }
            }
        }
    }

    #[test]
    fn pieces_that_share_their_envelopes_are_refused() {
        let mut pieces = Pieces::default();
        for corner in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            pieces
                .envelope_points
                .add(corner.map(|it| whole(it.to_bits())));
        }
        pieces.envelope_triangles.add([0, 1, 2].map(whole));
        // Two pieces of the same rows.
        let mut row = [[0; 4]; 10];
        row[6..].copy_from_slice(&[0, 3, 0, 1].map(whole));
        pieces.pieces.add(row);
        pieces.pieces.add(row);
        let [start, length] = pieces.text("post");
        let mut part = [[0; 4]; 14];
        part[..4].copy_from_slice(&[start, length, 0, 2].map(whole));
        pieces.parts.add(part);
        let file = pieces.bytes();
        let read = OfFile::open(&file).and_then(|file| file.envelopes("post"));
        assert_eq!(
            read.err().as_deref(),
            Some("its pieces share their envelopes")
        );
    }

    #[test]
    fn many_parts_of_one_long_name_are_not_read_for_ever() {
        let mut pieces = Pieces::default();
        let [start, length] = pieces.text(&"a".repeat(1 << 20));
        for _ in 0..=MOST_TEXT >> 20 {
            let mut row = [[0; 4]; 14];
            row[0] = whole(start);
            row[1] = whole(length);
            pieces.parts.add(row);
        }
        assert_eq!(made_from(&mut Cursor::new(pieces.bytes())), None);
    }
}
