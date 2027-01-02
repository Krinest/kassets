//! A part in its pieces, whatever it holds: a piece is made of bits, each of one of the shapes of the part.
//!
//! Each shape is broken alone, then the pieces of all of them are [`settled`]: some are one piece from there
//! on, with a new envelope. What is drawn of them stays as their shapes gave it.

use std::mem;

use glam::{DVec3, Vec3};
use sha2::{Digest, Sha256};

use super::super::{Budget, Refusal, Solid, grouped};
use super::once::{self, NotMeasured, Shared};
use super::settled::{Asked, Loose, NoEnvelope, Settled, Touch, is_small, settled};
use super::{Broken, Contact, Piece, Pieces, cells, fits, measure, no_envelope, stopped};
use crate::model::{SHARP_DEGREES, Surface, edges};
use crate::shape::Groups;

/// How the pieces of several shapes are settled. The number goes up when the same shapes, size and number of
/// chance give other pieces, as with another share or another distance in `settled.rs`, or with other envelopes from
/// [`convex`](crate::model::convex), which say here which pieces are one: see [`BrokenPart::made_from`]. A part of one
/// shape has none of it.
const SETTLED: &str = "several 1";
/// What [`SETTLED`] is for shapes that go into each other, by their boxes: their pieces count what they share once
/// since. The others keep their number.
const ONCE: &str = "several 1, once";

/// Two faces of an envelope that meet at less than this angle, in degrees, are one: it is found with some
/// rounding.
const ONE_FACE: f32 = 5.0;

/// A part in pieces. The same shapes, size and number give the same ones, in the same order.
#[derive(Clone, Debug)]
pub struct BrokenPart {
    /// In the order of the shapes, then as [`Broken::pieces`]. One of several bits is where its first one is.
    pub pieces: Vec<PartPiece>,
    /// By their two pieces.
    pub contacts: Vec<Contact>,
}

#[derive(Clone, Debug)]
pub struct PartPiece {
    /// In the order of the shapes, then as [`Broken::pieces`]. There is one in a part of one shape.
    pub bits: Vec<Bit>,
    /// Convex, where it is.
    pub envelope: Surface,
    /// In cubic metres. What its bits share, where their shapes go into each other, is counted once.
    pub volume: f64,
    pub centre: [f64; 3],
}

/// What a piece has of a shape.
#[derive(Clone, Debug)]
pub struct Bit {
    /// The rank of that shape in the part.
    pub of: u32,
    /// Closed, and where it was in the shape.
    pub shape: Solid,
    /// In cubic metres: what its shape gave as one piece, before it was settled with the others.
    pub volume: f64,
    /// What each triangle of the mark of the inside is, in the order of [`Solid::surfaces`].
    pub inside: Vec<Inside>,
}

/// What a triangle inside a shape is a part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inside {
    /// A contact, by its number in the part.
    Contact(u32),
    /// What was between two bits that are one piece: nobody sees it.
    Joined,
    /// Too thin to be a contact, or a face that the shape had before it was broken.
    Other,
}

impl From<Broken> for BrokenPart {
    fn from(broken: Broken) -> Self {
        Self {
            pieces: broken.pieces.into_iter().map(PartPiece::from).collect(),
            contacts: broken.contacts,
        }
    }
}

impl From<Piece> for PartPiece {
    fn from(piece: Piece) -> Self {
        let inside = piece.contacts.into_iter();
        let inside = inside.map(|contact| contact.map_or(Inside::Other, Inside::Contact));
        Self {
            bits: vec![Bit {
                of: 0,
                shape: piece.shape,
                volume: piece.volume,
                inside: inside.collect(),
            }],
            envelope: piece.envelope,
            volume: piece.volume,
            centre: piece.centre,
        }
    }
}

impl BrokenPart {
    /// Breaks the shapes of a part, each alone, as [`Solid::broken_while`] says, then settles their pieces, and counts
    /// once what the bits of each share, with the looks that are left. One shape gives what it gives there. The cells
    /// of all of them have one limit, known before any is broken.
    pub(crate) fn of(
        shapes: &[Solid],
        pieces: Pieces,
        seed: u64,
        inside: u32,
        budget: &mut Budget,
        go_on: &dyn Fn() -> bool,
    ) -> Result<Self, Refusal> {
        let mut part = Self::parted(shapes, pieces, seed, inside, budget, go_on)?;
        for piece in &mut part.pieces {
            piece.count_once(&mut budget.looks, go_on)?;
        }
        Ok(part)
    }

    /// As [`Self::of`], with what the bits of a piece share counted as many times as they hold it.
    fn parted(
        shapes: &[Solid],
        pieces: Pieces,
        seed: u64,
        inside: u32,
        budget: &mut Budget,
        go_on: &dyn Fn() -> bool,
    ) -> Result<Self, Refusal> {
        if let [shape] = shapes {
            let broken = shape.broken_while(pieces, seed, inside, budget, go_on)?;
            return Ok(broken.into());
        }
        if shapes.len() > cells::MOST as usize {
            let (count, most) = (grouped(shapes.len() as u64), grouped(cells::MOST.into()));
            return Err(Refusal::new(format!(
                "it holds {count} shapes, each a piece at least, and {most} are made at most: share them out among several parts"
            )));
        }
        let mut count = 0.0;
        for shape in shapes {
            count += shape.grid(pieces)?.count();
        }
        fits(pieces, count)?;
        let mut all = Vec::with_capacity(shapes.len());
        for (rank, shape) in shapes.iter().enumerate() {
            let seed = seed_in(seed, rank);
            let broken = shape.broken_while(pieces, seed, inside, budget, go_on);
            all.push(broken.map_err(|why| match go_on() {
                true => said_in(&[rank as u32], why),
                false => why,
            })?);
        }
        let loose = (0_u32..).zip(&all).flat_map(|(shape, broken)| {
            let is_whole = broken.pieces.len() == 1;
            broken.pieces.iter().map(move |piece| Loose {
                shape,
                is_whole,
                envelope: &piece.envelope,
                volume: piece.volume,
                centre: piece.centre,
            })
        });
        let loose: Vec<Loose> = loose.collect();
        let asked = Asked::new(budget.looks, go_on);
        let settled = settled(&loose, &asked);
        budget.looks = asked.left().unwrap_or_default();
        let settled = settled.ok_or_else(|| match asked.left() {
            Some(_) => stopped(),
            None => too_long(loose.len()),
        })?;
        let settled = settled.map_err(|NoEnvelope { why, holds }| {
            // In the order of the shapes, as the pieces are.
            let mut of: Vec<u32> = holds.iter().map(|&it| loose[it as usize].shape).collect();
            of.dedup();
            said_in(&of, no_envelope(why).why)
        })?;
        Ok(Self::joined(all, settled))
    }

    /// Whether a part of several shapes stays in one piece, where it is known without cutting any of them: each
    /// [stays whole](Solid::stays_whole), and all but one are small, as a plate with its bolts. They are then settled as
    /// [`Self::of`] does, for any number of chance. False for the others, which may stay in one too.
    pub fn stays_in_one(shapes: &[Solid], pieces: Pieces, go_on: &dyn Fn() -> bool) -> bool {
        // They are refused, and each is compared with all.
        if shapes.len() > cells::MOST as usize {
            return false;
        }
        let volumes = shapes.iter().map(|shape| {
            let geometry = &shape.geometry;
            let place = |at: u32| geometry.vertices[at as usize].place;
            measure(geometry.triangles.iter().map(|it| it.map(place))).volume
        });
        let volumes: Vec<f64> = volumes.collect();
        let mut large = volumes.iter().filter(|&&own| !is_small(own, &volumes));
        if large.nth(1).is_some() || !shapes.iter().all(|shape| shape.stays_whole(pieces)) {
            return false;
        }
        // No face is made inside: its mark is of nothing. How many pieces there are does not ask for their volumes.
        let broken = Self::parted(shapes, pieces, 0, 0, &mut Budget::default(), go_on);
        broken.is_ok_and(|broken| broken.pieces.len() == 1)
    }

    /// The pieces of each shape of a part, in the order of the shapes, once it is known which of them are one.
    fn joined(mut all: Vec<Broken>, settled: Settled) -> Self {
        // Of each of them, as they follow each other.
        let mut piece_of = vec![0; all.iter().map(|own| own.pieces.len()).sum()];
        for (piece, its) in (0_u32..).zip(&settled.pieces) {
            for &at in its {
                piece_of[at as usize] = piece;
            }
        }

        // Those of the shapes first, each with its place among them all, then what touches across two shapes.
        let mut contacts: Vec<(usize, Contact)> = Vec::new();
        let (mut first, mut count) = (0, 0);
        // The place of the first one of each shape.
        let mut firsts = Vec::with_capacity(all.len());
        for own in &mut all {
            firsts.push(count);
            let its = &piece_of[first..];
            for contact in mem::take(&mut own.contacts) {
                let pieces = contact.pieces.map(|piece| its[piece as usize]);
                if pieces[0] != pieces[1] {
                    contacts.push((count, in_order(Contact { pieces, ..contact })));
                }
                count += 1;
            }
            first += own.pieces.len();
        }
        contacts.extend(settled.touches.into_iter().map(|touch| {
            let Touch {
                pieces,
                area,
                centre,
                way,
            } = touch;
            let contact = Contact {
                pieces,
                area,
                centre,
                way,
                cracks: Vec::new(),
            };
            (count, in_order(contact))
        }));
        contacts.sort_by_key(|(_, contact)| contact.pieces);
        // What is not found again was between two that are one. No triangle is of what touches.
        let mut became = vec![Inside::Joined; count];
        for (number, (at, _)) in (0_u32..).zip(&contacts) {
            if let Some(it) = became.get_mut(*at) {
                *it = Inside::Contact(number);
            }
        }

        let envelopes = settled.envelopes.into_iter();
        let pieces = envelopes.map(|envelope| PartPiece {
            bits: Vec::new(),
            envelope,
            volume: 0.0,
            centre: [0.0; 3],
        });
        let mut pieces: Vec<PartPiece> = pieces.collect();
        let mut piece_of = piece_of.into_iter();
        for ((of, own), first) in (0_u32..).zip(all).zip(firsts) {
            for (piece, to) in own.pieces.into_iter().zip(piece_of.by_ref()) {
                let inside = piece.contacts.into_iter();
                let inside = inside.map(|contact| {
                    contact.map_or(Inside::Other, |contact| became[first + contact as usize])
                });
                let bit = Bit {
                    of,
                    shape: piece.shape,
                    volume: piece.volume,
                    inside: inside.collect(),
                };
                pieces[to as usize].take(bit, piece.centre);
            }
        }
        let contacts = contacts.into_iter().map(|(_, contact)| contact).collect();
        Self { pieces, contacts }
    }

    /// What the pieces of [`Self::of`] are made from, in a number, as [`Solid::broken_from`] says it. That of one
    /// shape is its own.
    pub(crate) fn made_from(shapes: &[Solid], pieces: Pieces, seed: u64) -> [u8; 32] {
        if let [shape] = shapes {
            return shape.broken_from(pieces, seed);
        }
        let own = shapes.iter().enumerate();
        let own = own.map(|(rank, shape)| shape.broken_from(pieces, seed_in(seed, rank)));
        let word = match once::go_into_each_other(shapes) {
            true => ONCE,
            false => SETTLED,
        };
        number_of(word, own)
    }

    /// What they look like, in the same way: see [`Solid::looks_from`].
    pub(crate) fn looks_from(shapes: &[Solid]) -> [u8; 32] {
        number_of("", shapes.iter().map(Solid::looks_from))
    }

    /// How many groups its pieces are in before anything hits it, by their contacts: in one, all of them hold together.
    pub fn group_count(&self) -> usize {
        let mut groups = Groups::new(self.pieces.len());
        for contact in &self.contacts {
            let [one, other] = contact.pieces;
            groups.join(one, other, false);
        }
        let all = 0..self.pieces.len() as u32;
        all.filter(|&piece| groups.root(piece).0 == piece).count()
    }

    /// The side of a cube of the mean volume of the pieces, in metres.
    pub fn mean_size(&self) -> f64 {
        let whole: f64 = self.pieces.iter().map(|piece| piece.volume).sum();
        (whole / self.pieces.len() as f64).cbrt()
    }
}

/// Why so many pieces are not settled with each other.
fn too_long(count: usize) -> Refusal {
    let count = grouped(count as u64);
    Refusal {
        what: format!(
            "it takes too long to part its {count} pieces from each other, as too many of them are at one place: put its shapes apart, give them fewer sides, or share them out among several parts"
        ),
        over_budget: true,
        shapes: Vec::new(),
    }
}

/// The number of chance of a shape of a part that has several, by its rank: two that are the same break in two ways.
fn seed_in(seed: u64, rank: usize) -> u64 {
    cells::whole(seed, &rank.to_string())
}

/// A refusal, with the shapes of the part that it is of, by their places in the script. `of` has their ranks.
fn said_in(of: &[u32], why: Refusal) -> Refusal {
    if of.is_empty() {
        return why;
    }
    let shapes: String = naming(of).into_iter().map(|(words, _)| words).collect();
    Refusal {
        what: format!("in {shapes}, {}", why.what),
        shapes: of.to_vec(),
        ..why
    }
}

/// How a refusal says the shapes of a part that it is of, in turn: plain words, or those that stand for some of them,
/// with their ranks. `its shapes 2, 3 and 4 more`: the last words stand for all of them.
pub fn naming(of: &[u32]) -> Vec<(String, &[u32])> {
    let plain = |words: &str| (words.to_owned(), &[][..]);
    let one = |at: usize| ((of[at] + 1).to_string(), &of[at..=at]);
    match of.len() {
        0 => Vec::new(),
        1 => vec![plain("its "), (format!("shape {}", of[0] + 1), of)],
        2 => vec![plain("its shapes "), one(0), plain(" and "), one(1)],
        count => vec![
            plain("its shapes "),
            one(0),
            plain(", "),
            one(1),
            plain(" and "),
            (format!("{} more", count - 2), of),
        ],
    }
}

/// One number for those of several shapes, in their order.
fn number_of(word: &str, all: impl Iterator<Item = [u8; 32]>) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(word);
    for own in all {
        hash.update(own);
    }
    let mut number = [0; 32];
    number.copy_from_slice(&hash.finalize());
    number
}

/// The lower of its two pieces first: they may not be in the order that they had in their shape.
fn in_order(mut contact: Contact) -> Contact {
    if contact.pieces[0] > contact.pieces[1] {
        contact.pieces.reverse();
        contact.way = contact.way.map(|along| -along);
    }
    contact
}

impl Solid {
    /// Its edges, as those of a piece are drawn: where its faces meet at an angle.
    pub fn outline(&self) -> Vec<[Vec3; 2]> {
        // No more than what it was made in.
        let surfaces = self.surfaces(|_| None, &mut Budget::default());
        let surfaces = surfaces.unwrap_or_default();
        let triangles = surfaces.iter().flat_map(|(_, surface)| {
            let corners = |at: &[u32; 3]| at.map(|index| surface.positions[index as usize]);
            surface.triangles.iter().map(move |at| (corners(at), 0))
        });
        edges(triangles, Some(SHARP_DEGREES))
    }
}

impl PartPiece {
    /// Adds a bit, after those that it has.
    fn take(&mut self, bit: Bit, centre: [f64; 3]) {
        let volume = bit.volume;
        self.volume += volume;
        // All of it for the first one, whose centre stays to the last bit.
        let share = volume / self.volume;
        let (before, own) = (DVec3::from_array(self.centre), DVec3::from_array(centre));
        self.centre = (before * (1.0 - share) + own * share).to_array();
        self.bits.push(bit);
    }

    /// What its bits of several shapes share is counted once, with some of `looks`, and its centre follows. One whose
    /// shapes only touch keeps the sum of its bits, to the last bit. It is never more than that sum, nor less than what
    /// the bits of one of its shapes hold together, which share nothing.
    fn count_once(&mut self, looks: &mut u64, go_on: &dyn Fn() -> bool) -> Result<(), Refusal> {
        let first = self.bits.first().map(|bit| bit.of);
        if self.bits.iter().all(|bit| Some(bit.of) == first) {
            return Ok(());
        }
        let (sum, mut least) = (self.volume, 0.0_f64);
        for bits in self.bits.chunk_by(|one, other| one.of == other.of) {
            least = least.max(bits.iter().map(|bit| bit.volume).sum::<f64>());
        }
        match once::shared(&self.bits, looks, go_on) {
            Ok(None) => {}
            Ok(Some(found)) => self.take_off(found, sum, least),
            Err(NotMeasured::Stopped) => return Err(stopped()),
            // Too long to measure: it is no more than its envelope, which a bit may stand out of.
            Err(NotMeasured::TooMuch) => {
                let Surface {
                    positions,
                    triangles,
                    ..
                } = &self.envelope;
                let corners = |at: &[u32; 3]| at.map(|at| positions[at as usize].as_dvec3());
                let envelope = measure(triangles.iter().map(corners)).volume;
                self.volume = sum.min(envelope).max(least);
            }
        }
        Ok(())
    }

    /// Takes what its bits share off the `sum` of their volumes, down to `least` at the most, and its centre follows
    /// when what is taken is more than nothing.
    fn take_off(&mut self, Shared { volume, moment }: Shared, sum: f64, least: f64) {
        // Columns wider than a thin shape, or a shape that is not closed, may find too much.
        let shared = volume.min(sum - least).max(0.0);
        let whole = sum - shared;
        // What is kept of it is where all of it was.
        let moment = moment * (shared / volume);
        let centre = (DVec3::from_array(self.centre) * sum - moment) / whole;
        if shared > 0.0 && whole > 0.0 && centre.is_finite() {
            self.centre = centre.to_array();
        }
        self.volume = whole;
    }

    /// Its width, height and depth, along the axes of its part.
    pub fn size(&self) -> Vec3 {
        let corners = || self.envelope.positions.iter().copied();
        let ends = corners().reduce(Vec3::max).zip(corners().reduce(Vec3::min));
        ends.map_or(Vec3::ZERO, |(high, low)| high - low)
    }

    pub fn triangle_count(&self) -> usize {
        self.bits.iter().map(|bit| bit.shape.triangle_count()).sum()
    }

    /// The edges that are drawn of it: the sides of its contacts, and what is not smooth of its outside.
    /// `inside` is the mark that the faces inside were given.
    pub fn outline(&self, inside: u32) -> Vec<[Vec3; 2]> {
        let mut lines = Vec::new();
        // Two bits of one shape go on into each other, and have no side there.
        for bits in self.bits.chunk_by(|one, other| one.of == other.of) {
            let mut triangles = Vec::new();
            for bit in bits {
                // A bit is less than the shape, which was in such a budget.
                let surfaces = bit.shape.surfaces(|_| None, &mut Budget::default());
                for (mark, surface) in surfaces.unwrap_or_default() {
                    for (at, triangle) in surface.triangles.iter().enumerate() {
                        let group = match bit.inside.get(at).filter(|_| mark == inside) {
                            Some(Inside::Joined) => continue,
                            Some(Inside::Contact(contact)) => contact + 1,
                            Some(Inside::Other) | None => 0,
                        };
                        let corners = triangle.map(|index| surface.positions[index as usize]);
                        triangles.push((corners, group));
                    }
                }
            }
            lines.extend(edges(triangles.into_iter(), Some(SHARP_DEGREES)));
        }
        lines
    }

    /// The edges of its envelope.
    pub fn envelope_outline(&self) -> Vec<[Vec3; 2]> {
        let Surface {
            positions,
            triangles,
            ..
        } = &self.envelope;
        let triangles = triangles.iter();
        let triangles = triangles.map(|it| (it.map(|index| positions[index as usize]), 0));
        edges(triangles, Some(ONE_FACE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solids::{Axis, Detail, cuboid, extruded, turned};

    const INSIDE: u32 = 7;

    fn cube() -> Solid {
        cuboid([1.0; 3], 0.0, Detail::Fine, &mut Budget::default()).unwrap()
    }

    /// Why these are not broken into pieces of 5 m, which leave each of them whole.
    fn refused(shapes: &[Solid], go_on: bool) -> String {
        let budget = &mut Budget::default();
        let broken = BrokenPart::of(shapes, Pieces::from(5.0), 1, INSIDE, budget, &|| go_on);
        broken.expect_err("it is refused").what
    }

    #[test]
    fn a_part_of_one_shape_is_not_settled() {
        // A ring, whose pieces are bent: the envelope of each goes into those beside it.
        let circle = |radius: f64| -> Vec<[f64; 3]> {
            let angles = (0..32).map(|side| f64::from(side) * std::f64::consts::TAU / 32.0);
            angles
                .map(|it| [radius * libm::cos(it), 0.0, radius * libm::sin(it)])
                .collect()
        };
        let budget = &mut Budget::default();
        let ring = extruded(
            &circle(0.4),
            &[circle(0.34)],
            0.06,
            0.0,
            Detail::Light,
            budget,
        );
        let ring = ring.unwrap();
        let alone = ring.broken(0.12, 1, INSIDE, budget).unwrap();
        let of = |shapes: &[Solid], seed: u64| {
            let budget = &mut Budget::default();
            let broken = BrokenPart::of(shapes, Pieces::from(0.12), seed, INSIDE, budget, &|| true);
            broken.unwrap().pieces
        };
        let alike = |found: &[PartPiece], own: &Broken| {
            let mut both = found.iter().zip(&own.pieces);
            both.all(|(one, other)| one.envelope == other.envelope)
        };
        let part = of(std::slice::from_ref(&ring), 1);
        assert!(part.len() == alone.pieces.len() && alike(&part, &alone));
        // Beside a box that is away from it, they are cut.
        let away = cuboid([0.1; 3], 0.0, Detail::Fine, budget).unwrap();
        let away = away.moved([5.0, 0.0, 0.0]).unwrap();
        let first = ring.broken(0.12, seed_in(1, 0), INSIDE, budget).unwrap();
        let part = of(&[ring, away], 1);
        assert!(!alike(&part, &first));
    }

    #[test]
    fn more_shapes_than_pieces_are_to_be_shared_out() {
        let shapes = vec![cube(); 2_001];
        let why = "it holds 2,001 shapes, each a piece at least, and 2,000 are made at most: share them out among \
                   several parts";
        assert_eq!(refused(&shapes, true), why);
        // As many as there may be are looked at.
        assert_eq!(refused(&shapes[1..], false), "it was stopped");
    }

    #[test]
    fn a_wall_of_two_thousand_bricks_has_looks_to_spare() {
        let budget = &mut Budget::default();
        let brick = cuboid([0.25, 0.065, 0.12], 0.0, Detail::Light, budget).unwrap();
        let bricks = (0..2_000).map(|at| {
            let (row, rank) = (at / 40, at % 40);
            let along = f64::from(rank) + 0.5 * f64::from(row % 2);
            // Along Z, all of them are at one place along X, where they are sorted.
            let turned = brick.turned(Axis::Y, 90.0).unwrap();
            let place = [0.0, 0.065 * f64::from(row), 0.25 * along];
            turned.moved(place).unwrap()
        });
        let bricks: Vec<Solid> = bricks.collect();
        let before = budget.looks;
        let wall = BrokenPart::of(&bricks, Pieces::from(5.0), 1, INSIDE, budget, &|| true);
        let wall = wall.unwrap();
        assert_eq!((wall.pieces.len(), wall.group_count()), (2_000, 1));
        let took = before - budget.looks;
        // Some millions, by hand.
        assert!(took > 0 && took < before / 20, "{took}");
    }

    #[test]
    fn what_has_too_many_corners_is_named_by_its_place() {
        let rod = |radius: f64, height: f64, sides: u32| {
            let line = [0.0, height].map(|end| [radius, end, 0.0]);
            let sides = Some(f64::from(sides));
            turned(&line, sides, Detail::Light, &mut Budget::default()).unwrap()
        };
        let away = cube().moved([5.0, 0.0, 0.0]).unwrap();
        let wanted = "the envelope of a piece has ";
        let why = refused(&[cube(), away.clone(), rod(0.1, 1.0, 200)], true);
        assert!(
            why.starts_with(&format!("in its shape 3, {wanted}")),
            "{why}"
        );
        // Each has 240, and they are one piece.
        let why = refused(&[away, rod(0.1, 1.0, 120), rod(0.09, 2.0, 120)], true);
        let of = "in its shapes 2 and 3, ";
        assert!(why.starts_with(&format!("{of}{wanted}")), "{why}");
    }

    #[test]
    fn a_refusal_keeps_the_shapes_it_names() {
        let rod = |radius: f64, height: f64, sides: u32| {
            let line = [0.0, height].map(|end| [radius, end, 0.0]);
            let sides = Some(f64::from(sides));
            turned(&line, sides, Detail::Light, &mut Budget::default()).unwrap()
        };
        let refusal = |shapes: &[Solid]| {
            let budget = &mut Budget::default();
            let broken = BrokenPart::of(shapes, Pieces::from(5.0), 1, INSIDE, budget, &|| true);
            broken.expect_err("it is refused")
        };
        let away = cube().moved([5.0, 0.0, 0.0]).unwrap();
        let one = refusal(&[cube(), away.clone(), rod(0.1, 1.0, 200)]);
        assert_eq!(one.shapes, [2], "{}", one.what);
        // The sentence says what it said.
        assert!(one.what.starts_with("in its shape 3, "), "{}", one.what);
        let two = refusal(&[away, rod(0.1, 1.0, 120), rod(0.09, 2.0, 120)]);
        assert_eq!(two.shapes, [1, 2], "{}", two.what);
        let five = said_in(&[1, 2, 3, 4, 5], Refusal::new("it is refused"));
        assert_eq!(five.what, "in its shapes 2, 3 and 3 more, it is refused");
        assert_eq!(five.shapes, [1, 2, 3, 4, 5]);
        // What names no shape keeps none.
        let many = vec![cube(); 2_001];
        assert!(refusal(&many).shapes.is_empty());
    }

    #[test]
    fn pieces_that_are_one_keep_their_bits_and_lose_what_was_between_them() {
        let cube = cube();
        let broken = |seed: u64| {
            let broken = cube.broken(0.5, seed, INSIDE, &mut Budget::default());
            broken.unwrap()
        };
        let all = vec![broken(1), broken(2)];
        assert!(all.iter().all(|own| own.pieces.len() == 8));
        // Two of the first cube, with one of the other. The others are alone.
        let alone = (2..16).filter(|at| *at != 8).map(|at| vec![at]);
        let pieces: Vec<Vec<u32>> = [vec![0, 1, 8]].into_iter().chain(alone).collect();
        let settled = Settled {
            envelopes: vec![Surface::default(); pieces.len()],
            pieces,
            touches: vec![Touch {
                pieces: [9, 2],
                area: 0.5,
                centre: [0.0; 3],
                way: [1.0, 0.0, 0.0],
            }],
        };
        let found = BrokenPart::joined(all.clone(), settled);
        assert_eq!(found.pieces.len(), 14);
        let of = found.pieces[0].bits.iter().map(|bit| bit.of);
        assert_eq!(of.collect::<Vec<_>>(), [0, 0, 1]);

        // Each contact has its two pieces in order, and its triangles in both, but for what touches.
        let pairs = found.contacts.iter().map(|contact| contact.pieces);
        assert!(pairs.clone().is_sorted() && pairs.clone().all(|[one, other]| one < other));
        for (number, contact) in (0_u32..).zip(&found.contacts) {
            let has = |piece: &PartPiece| {
                let mut inside = piece.bits.iter().flat_map(|bit| &bit.inside);
                inside.any(|it| *it == Inside::Contact(number))
            };
            let with = (0_u32..)
                .zip(&found.pieces)
                .filter(|&(_, piece)| has(piece));
            let with: Vec<u32> = with.map(|(at, _)| at).collect();
            match contact.area == 0.5 {
                true => {
                    assert!(with.is_empty(), "{with:?}");
                    assert_eq!((contact.pieces, contact.way), ([2, 9], [-1.0, -0.0, -0.0]));
                }
                false => assert_eq!(with, contact.pieces),
            }
        }
        // They hold together, until nothing touches.
        assert_eq!(found.group_count(), 1);
        let loose = BrokenPart {
            contacts: Vec::new(),
            ..found.clone()
        };
        assert_eq!(loose.group_count(), 14);

        let was_between = |bit: &Bit| bit.inside.contains(&Inside::Joined);
        let bits = found.pieces.iter().flat_map(|piece| &piece.bits);
        let joined: Vec<bool> = bits.map(was_between).collect();
        assert!(joined[..2] == [true, true] && !joined[2..].contains(&true));

        // The volumes and the middles are those of the bits, to the last bit for one alone.
        assert_eq!(found.pieces[1].centre, all[0].pieces[2].centre);
        let volume = |pieces: &[f64]| pieces.iter().sum::<f64>();
        let before: Vec<f64> = all
            .iter()
            .flat_map(|own| own.pieces.iter().map(|it| it.volume))
            .collect();
        let now: Vec<f64> = found.pieces.iter().map(|it| it.volume).collect();
        assert!((volume(&before) - volume(&now)).abs() < 1e-12);
        let own = [&all[0].pieces[0], &all[0].pieces[1], &all[1].pieces[0]];
        for axis in 0..3 {
            let sum: f64 = own.iter().map(|it| it.volume * it.centre[axis]).sum();
            let middle = found.pieces[0].centre[axis];
            assert!((sum / now[0] - middle).abs() < 1e-12, "{axis}");
        }

        // The two that are of one cube have no line between them.
        let lines = found.pieces[0].outline(INSIDE).len();
        let apart = own.map(|piece| PartPiece::from(piece.clone()).outline(INSIDE).len());
        assert!(lines < apart.iter().sum::<usize>(), "{lines} {apart:?}");
    }

    /// Shapes in pieces that leave each of them whole.
    fn whole(shapes: &[Solid]) -> BrokenPart {
        let budget = &mut Budget::default();
        let broken = BrokenPart::of(shapes, Pieces::from(5.0), 1, INSIDE, budget, &|| true);
        broken.expect("pieces")
    }

    fn block(size: [f64; 3], at: [f64; 3]) -> Solid {
        let made = cuboid(size, 0.0, Detail::Fine, &mut Budget::default());
        made.and_then(|it| it.moved(at)).expect("a box")
    }

    /// Around Y, by its middle, a metre high.
    fn post(radius: f64) -> Solid {
        let line = [-0.5, 0.5].map(|end| [radius, end, 0.0]);
        turned(&line, Some(32.0), Detail::Light, &mut Budget::default()).expect("a post")
    }

    /// The box of a shape, low and high.
    fn ends(shape: &Solid) -> [DVec3; 2] {
        let points = shape.geometry.vertices.iter();
        let points = points.map(|it| shape.place.point(it.place));
        let far = [DVec3::INFINITY, DVec3::NEG_INFINITY];
        points.fold(far, |[low, high], it| [low.min(it), high.max(it)])
    }

    /// The sum of the volumes of its bits, as they are added.
    fn sum_of(piece: &PartPiece) -> f64 {
        piece.bits.iter().fold(0.0, |sum, bit| sum + bit.volume)
    }

    /// What its number would be if the pieces of its shapes counted what they share twice.
    fn as_before(shapes: &[Solid]) -> [u8; 32] {
        let own = shapes.iter().enumerate();
        let own = own.map(|(rank, shape)| shape.broken_from(Pieces::from(5.0), seed_in(1, rank)));
        number_of(SETTLED, own)
    }

    #[test]
    fn the_crate() {
        // Five boards, each through three battens.
        let boards =
            (-2..=2).map(|j| block([0.96, 0.174, 0.8], [0.0, 0.5 + f64::from(j) * 0.186, 0.0]));
        let battens =
            (-1..=1).map(|i| block([0.09, 0.984, 0.844], [f64::from(i) * 0.413, 0.5, 0.0]));
        let shapes: Vec<Solid> = boards.chain(battens).collect();
        let part = whole(&shapes);
        let bits = part.pieces.iter().flat_map(|piece| &piece.bits);
        assert_eq!(bits.count(), shapes.len());
        let mut is_through = false;
        for piece in &part.pieces {
            // The boards do not meet, nor do the battens: what is shared is where a batten is in a board.
            let mut shared = 0.0;
            for (at, one) in piece.bits.iter().enumerate() {
                for other in &piece.bits[at + 1..] {
                    let ([one_low, one_high], [other_low, other_high]) =
                        (ends(&one.shape), ends(&other.shape));
                    let both = (one_high.min(other_high) - one_low.max(other_low)).max(DVec3::ZERO);
                    shared += both.x * both.y * both.z;
                }
            }
            is_through |= shared > 0.0;
            let wanted = sum_of(piece) - shared;
            assert!(
                (piece.volume - wanted).abs() < 1e-9,
                "{} {wanted}",
                piece.volume
            );
            let all = piece.bits.iter().map(|bit| ends(&bit.shape));
            let [low, high] = all
                .reduce(|[low, high], [its_low, its_high]| [low.min(its_low), high.max(its_high)])
                .unwrap();
            // It was more than its box when they were counted twice.
            let size = high - low;
            assert!(piece.volume <= size.x * size.y * size.z + 1e-9);
        }
        assert!(is_through);
        assert_ne!(
            BrokenPart::made_from(&shapes, Pieces::from(5.0), 1),
            as_before(&shapes)
        );
    }

    #[test]
    fn two_boxes_half_in_each_other() {
        let shapes = [cube(), cube().moved([0.5, 0.0, 0.0]).unwrap()];
        let part = whole(&shapes);
        let [piece] = &part.pieces[..] else {
            panic!("{} pieces", part.pieces.len());
        };
        assert!((piece.volume - 1.5).abs() < 1e-9, "{}", piece.volume);
        // From -0.5 to 1 along X.
        let centre = DVec3::from_array(piece.centre);
        assert!(
            centre.distance(DVec3::new(0.25, 0.0, 0.0)) < 1e-9,
            "{centre}"
        );
        assert_ne!(
            BrokenPart::made_from(&shapes, Pieces::from(5.0), 1),
            as_before(&shapes)
        );
    }

    #[test]
    fn two_boxes_that_touch() {
        // Side by side, and a small one on a large one, which goes with it.
        let beside = vec![cube(), cube().moved([1.0, 0.0, 0.0]).unwrap()];
        let on = vec![cube(), block([0.1; 3], [0.0, 0.55, 0.0])];
        for shapes in [beside, on] {
            let part = whole(&shapes);
            for piece in &part.pieces {
                assert_eq!(piece.volume.to_bits(), sum_of(piece).to_bits());
            }
            assert_eq!(
                BrokenPart::made_from(&shapes, Pieces::from(5.0), 1),
                as_before(&shapes)
            );
        }
    }

    #[test]
    fn a_ring_around_a_post() {
        let circle = |radius: f64| -> Vec<[f64; 3]> {
            let angles = (0..32).map(|side| f64::from(side) * std::f64::consts::TAU / 32.0);
            angles
                .map(|it| [radius * libm::cos(it), 0.0, radius * libm::sin(it)])
                .collect()
        };
        let budget = &mut Budget::default();
        let ring = extruded(
            &circle(0.4),
            &[circle(0.34)],
            0.06,
            0.0,
            Detail::Light,
            budget,
        );
        let ring = ring.unwrap();
        // In its hole, the post is in the envelope of the ring, and shares nothing with it.
        let part = whole(&[ring.clone(), post(0.3)]);
        for piece in &part.pieces {
            assert_eq!(piece.volume.to_bits(), sum_of(piece).to_bits());
        }
        // Wider than its hole by 30 mm all around, it goes through the ring: between two polygons of 32 sides, as
        // high as the ring.
        let part = whole(&[ring, post(0.37)]);
        let [piece] = &part.pieces[..] else {
            panic!("{} pieces", part.pieces.len());
        };
        let shared =
            16.0 * libm::sin(std::f64::consts::PI / 16.0) * (0.37 * 0.37 - 0.34 * 0.34) * 0.06;
        let found = sum_of(piece) - piece.volume;
        assert!((found - shared).abs() < shared / 25.0, "{found} {shared}");
    }

    /// The only piece of shapes in pieces that leave each whole, its volume and its centre.
    fn one_piece(shapes: &[Solid]) -> (f64, DVec3) {
        let part = whole(shapes);
        let [piece] = &part.pieces[..] else {
            panic!("{} pieces", part.pieces.len());
        };
        (piece.volume, DVec3::from_array(piece.centre))
    }

    #[test]
    fn two_boxes_at_45_degrees_in_each_other() {
        // Turned around X, the other is a square across it: what both hold is an octagon, a metre long along X.
        let turned = cube().turned(Axis::X, 45.0).unwrap();
        let (volume, centre) = one_piece(&[cube(), turned]);
        let shared = 2.0 * (std::f64::consts::SQRT_2 - 1.0);
        assert!((2.0 - shared - volume).abs() < 1e-4, "{volume}");
        assert!(centre.length() < 1e-6, "{centre}");
    }

    #[test]
    fn a_box_in_a_mirror() {
        let mirrored = cube().moved([0.5, 0.0, 0.0]).unwrap().mirrored(Axis::X);
        let [low, high] = ends(&mirrored);
        let (volume, centre) = one_piece(&[cube(), mirrored]);
        assert!((volume - 1.5).abs() < 1e-9, "{volume}");
        let wanted = DVec3::new((low.x + high.x) / 4.0, 0.0, 0.0);
        assert!(centre.distance(wanted) < 1e-9, "{centre} {wanted}");
    }

    #[test]
    fn two_boxes_a_kilometre_away() {
        let far = [1_000.0, 0.0, 1_000.0];
        let shapes = [cube().moved(far), cube().moved([1_000.5, 0.0, 1_000.0])];
        let shapes = shapes.map(|it| it.unwrap());
        let (volume, centre) = one_piece(&shapes);
        assert!((volume - 1.5).abs() < 1e-9, "{volume}");
        let wanted = DVec3::new(1_000.25, 0.0, 1_000.0);
        assert!(centre.distance(wanted) < 1e-6, "{centre}");
    }

    #[test]
    fn the_crate_in_another_order() {
        let boards =
            (-2..=2).map(|j| block([0.96, 0.174, 0.8], [0.0, 0.5 + f64::from(j) * 0.186, 0.0]));
        let battens =
            (-1..=1).map(|i| block([0.09, 0.984, 0.844], [f64::from(i) * 0.413, 0.5, 0.0]));
        let shapes: Vec<Solid> = boards.chain(battens).collect();
        let volumes = |shapes: &[Solid]| {
            let part = whole(shapes);
            let mut all: Vec<f64> = part.pieces.iter().map(|piece| piece.volume).collect();
            all.sort_by(f64::total_cmp);
            all
        };
        let mut backwards = shapes.clone();
        backwards.reverse();
        let (one, other) = (volumes(&shapes), volumes(&backwards));
        assert_eq!(one.len(), other.len());
        for (one, other) in one.iter().zip(&other) {
            assert!((one - other).abs() < 1e-12, "{one} {other}");
        }
    }

    /// Two boxes half in each other, settled, with what their bits share not yet taken off.
    fn half_in() -> PartPiece {
        let shapes = [cube(), cube().moved([0.5, 0.0, 0.0]).unwrap()];
        let budget = &mut Budget::default();
        let part = BrokenPart::parted(&shapes, Pieces::from(5.0), 1, INSIDE, budget, &|| true);
        let mut part = part.expect("pieces");
        assert_eq!(part.pieces.len(), 1);
        part.pieces.remove(0)
    }

    #[test]
    fn too_much_to_measure() {
        // Without a look left, it is its envelope, a box of 1.5 m3.
        let mut piece = half_in();
        let (before, looks) = (piece.centre, &mut 0);
        piece.count_once(looks, &|| true).unwrap();
        assert!((piece.volume - 1.5).abs() < 1e-9, "{}", piece.volume);
        assert_eq!(piece.centre, before);
        // With them, it takes some.
        let mut piece = half_in();
        let mut looks = Budget::default().looks;
        let was = looks;
        piece.count_once(&mut looks, &|| true).unwrap();
        assert!((piece.volume - 1.5).abs() < 1e-9, "{}", piece.volume);
        assert!(looks < was);
    }

    #[test]
    fn too_much_is_never_less_than_its_largest_shape() {
        // An envelope far too small, as one that a bit stands out of.
        let mut piece = half_in();
        piece.envelope = Surface::default();
        piece.count_once(&mut 0, &|| true).unwrap();
        assert!((piece.volume - 1.0).abs() < 1e-9, "{}", piece.volume);
    }

    #[test]
    fn a_stop_while_it_is_measured() {
        let (mut piece, mut looks) = (half_in(), Budget::default().looks);
        let stopped = piece.count_once(&mut looks, &|| false);
        assert_eq!(stopped.expect_err("stopped").what, "it was stopped");
    }

    #[test]
    fn what_is_shared_is_never_more_than_the_others_hold() {
        // What the columns found, far too much, and nowhere.
        let mut piece = half_in();
        let (sum, centre) = (piece.volume, piece.centre);
        let found = || Shared {
            volume: 10.0,
            moment: DVec3::ZERO,
        };
        piece.take_off(found(), sum, 1.0);
        assert_eq!(piece.volume, 1.0);
        assert!(DVec3::from_array(piece.centre).is_finite());
        // Nothing is left to take off.
        let mut piece = half_in();
        piece.take_off(found(), sum, sum);
        assert_eq!((piece.volume, piece.centre), (sum, centre));
    }

    #[test]
    fn three_hundred_parts_of_twenty_boxes() {
        // Ten planks along X under ten along Z, half of their height in each other at each crossing.
        let along_x =
            (0..10).map(|at| block([2.0, 0.1, 0.1], [0.0, 0.0, 0.2 * f64::from(at) - 0.9]));
        let along_z =
            (0..10).map(|at| block([0.1, 0.1, 2.0], [0.2 * f64::from(at) - 0.9, 0.05, 0.0]));
        let shapes: Vec<Solid> = along_x.chain(along_z).collect();
        let budget = &mut Budget::default();
        let part = BrokenPart::parted(&shapes, Pieces::from(5.0), 1, INSIDE, budget, &|| true);
        let mut part = part.expect("pieces");
        let (start, was) = (std::time::Instant::now(), budget.looks);
        for piece in &mut part.pieces {
            piece.count_once(&mut budget.looks, &|| true).unwrap();
        }
        let took = start.elapsed();
        let whole: f64 = part.pieces.iter().map(|piece| piece.volume).sum();
        // A hundred crossings of 0.5 l each, when all are in one piece.
        assert!(whole > 0.4 - 0.05 - 1e-9 && whole < 0.4 + 1e-9, "{whole}");
        eprintln!(
            "{} pieces, {} looks, {took:?}: 300 such parts would take {:?}",
            part.pieces.len(),
            was - budget.looks,
            took * 300
        );
    }
}
