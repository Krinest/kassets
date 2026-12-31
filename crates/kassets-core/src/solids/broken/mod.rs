//! A closed shape broken into pieces that fit: see `docs/broken.md`.
//!
//! Nothing is cut plane after plane. The outside of the shape is shared out among the cells of points at
//! random, each edge and each face of it split where the planes between the cells go through. What two
//! cells share inside is one polygon, made once, for both: its sides are where the outside was split, and
//! the parts of the lines between three cells that are in the shape. A point is named by what meets there
//! and is there once, for all the pieces that have it: so what takes a point away takes it from all of
//! them, and they stay closed and side by side.
//!
//! What a cell has of the shape may be a crumb: how much it is, and what it touches, is known once the
//! faces are filled. When there is one, the sides of what it is joined to are taken again from the
//! triangles, without the wall between the two, and all is filled a second time.

mod cells;
mod flats;
mod settled;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::f64::consts::TAU;
use std::sync::Arc;
use std::{iter, mem};

use glam::{DVec2, DVec3, Vec3};
use serde::Serialize;
use sha2::{Digest, Sha256};

use self::cells::{Cells, Corner, Grid, Name, common, is_box, sorted};
use self::flats::{FLAT, Flats};
use super::mesh::{Loop, MOST_CUT, Mesh, ON, Unfilled, filled, rings};
use super::skin::{Face, Plane, Sets, Source, Vertex};
use super::{Budget, Made, Refusal, Said, Solid, grouped, rounded};
use crate::model::{self, MOST_CORNERS, NotConvex, SHARP_DEGREES, Surface, convex, edges};

/// The smallest size of the pieces, in metres: points nearer than a hundredth of it are made one.
const LEAST: f64 = 0.001;
/// How many times other points are tried when those of a number of chance do not fit: by such a chance,
/// four planes meet almost at one point, or a plane goes almost through a point of the shape, and what
/// rounding says of it from two sides differs. Once is rare. Each time is as sure to give the same.
const TRIALS: u32 = 8;
/// Under this, in cubic metres, a bit is nothing: points that are one hold it.
const NOTHING: f64 = 1e-15;
/// Under this share of the mean volume of what the cells hold, a bit is too small to be a piece. It is far
/// under the least cell of a box, which is about a half of it. The volume of a whole square of the grid is
/// no measure: no bit of a thin pipe would be large enough.
const SPLINTER: f64 = 0.05;
/// Two faces of an envelope that meet at less than this angle, in degrees, are one: it is found with some
/// rounding.
const ONE_FACE: f32 = 5.0;

/// How many times as long as it is wide a splinter is, about. **It is judged on a render before it ships.**
/// Another one gives other splinters, and by itself another [`Solid::broken_from`]. What is left to do by hand is
/// the documents that say it, the tests that count splinters, and the sentence of `NotBroken::Splinters`, in
/// `matters.rs`: the sixteenth that it says is `1 / (2 * LONG)`. Another rule than this number and the axis of the
/// grain, in [`Pieces::shares`], is not read there: the word that [`Solid::broken_from`] adds for them,
/// `"splinters 2"`, changes with it. [`WAY`] is of lumps too, whose noted pieces would be lost: it goes up only for a
/// rule that both share.
const LONG: f64 = 8.0;
/// The sides of a box that are shorter than its longest by less than this share of it are as long.
const AS_LONG: f64 = 0.01;

/// How shapes are broken. It goes up when the same shape, size and number give other pieces, so that what
/// noted some of them is not matched with others: see [`Solid::broken_from`].
const WAY: u32 = 2;

/// The number of chance of a shape among all those that one number was given for, by its name: that of
/// `ka.random`, as a whole number.
pub(crate) fn seed_of(seed: u64, name: &str) -> u64 {
    cells::whole(seed, name)
}

/// What a shape is broken into, where it is not lumps, as those of concrete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// Long along the grain, as those of wood.
    Splinters,
}

/// What is asked of the pieces of a shape. A size alone asks for lumps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pieces {
    /// In metres. That of splinters is across the grain.
    pub size: f64,
    pub into: Option<Form>,
}

impl From<f64> for Pieces {
    fn from(size: f64) -> Self {
        Self { size, into: None }
    }
}

impl Pieces {
    /// How much of a length counts along each axis of a box with these sides, to tell which point is the
    /// nearest and in how many squares a side is cut: all of it, but along the grain of splinters.
    fn shares(self, sides: DVec3) -> DVec3 {
        let mut shares = DVec3::ONE;
        if let Some(grain) = self.grain(sides) {
            shares[grain] = 1.0 / LONG;
        }
        shares
    }

    /// The axis of the grain in a box with these sides. None for lumps.
    fn grain(self, sides: DVec3) -> Option<usize> {
        (self.into == Some(Form::Splinters)).then(|| grain_of(sides))
    }

    /// In how many squares each side of a box is cut, 0 for one that is far shorter than a square.
    pub(super) fn squares(self, sides: DVec3) -> DVec3 {
        (sides * self.shares(sides) / self.size).round()
    }
}

/// The axis that the grain of a box goes along: its longest side, and the first of those that are as long.
fn grain_of(sides: DVec3) -> usize {
    let least = sides.max_element() * (1.0 - AS_LONG);
    (0..3).find(|&axis| sides[axis] >= least).unwrap_or(0)
}

/// A shape in pieces. The same shape, size and number give the same ones, in the same order.
#[derive(Clone, Debug)]
pub struct Broken {
    /// By the squares of their points in the box of the shape as it was made, before it was moved and
    /// turned: along X first, then Y, then Z. The bits of one cell follow each other. One that others were
    /// joined to keeps its place.
    pub pieces: Vec<Piece>,
    /// By their two pieces.
    pub contacts: Vec<Contact>,
}

#[derive(Clone, Debug)]
pub struct Piece {
    /// Closed, and where it was in the shape.
    pub shape: Solid,
    /// A convex form that holds it, to a few micrometres, where it is.
    pub envelope: Surface,
    /// In cubic metres.
    pub volume: f64,
    pub centre: [f64; 3],
    /// The contact that each triangle of the mark of the inside is a part of, in the order of
    /// [`Solid::surfaces`]. None for a face that the shape had before it was broken.
    pub contacts: Vec<Option<u32>>,
}

/// A flat face that two pieces share. Two that meet in several places, around a hole, or in several planes
/// have several.
#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    /// Their numbers, the lower first.
    pub pieces: [u32; 2],
    /// In square metres.
    pub area: f64,
    pub centre: [f64; 3],
    /// Of length 1, across it, from the first piece to the second.
    pub way: [f64; 3],
    /// The sides of its outline that are on the outside of the shape, where a crack is seen. Their ends
    /// are points of both pieces, as [`Solid::surface`] gives them, to the last bit. None deep inside.
    pub cracks: Vec<[Vec3; 2]>,
}

impl Broken {
    /// The side of a cube of the mean volume of the pieces, in metres.
    pub fn mean_size(&self) -> f64 {
        let whole: f64 = self.pieces.iter().map(|piece| piece.volume).sum();
        (whole / self.pieces.len() as f64).cbrt()
    }
}

impl Piece {
    /// Its width, height and depth, along the axes of its part.
    pub fn size(&self) -> Vec3 {
        let corners = || self.envelope.positions.iter().copied();
        let ends = corners().reduce(Vec3::max).zip(corners().reduce(Vec3::min));
        ends.map_or(Vec3::ZERO, |(high, low)| high - low)
    }

    /// The edges that are drawn of it: the sides of its contacts, and what is not smooth of its outside.
    /// `inside` is the mark that the faces inside were given.
    pub fn outline(&self, inside: u32) -> Vec<[Vec3; 2]> {
        // A piece is less than the shape, which was in such a budget.
        let surfaces = self.shape.surfaces(|_| None, &mut Budget::default());
        let surfaces = surfaces.unwrap_or_default();
        let triangles = surfaces.iter().flat_map(move |(mark, surface)| {
            let triangles = surface.triangles.iter().enumerate();
            triangles.map(move |(at, triangle)| {
                let contact = self.contacts.get(at).copied().flatten();
                let contact = contact.filter(|_| *mark == inside);
                let corners = triangle.map(|index| surface.positions[index as usize]);
                (corners, contact.map_or(0, |contact| contact + 1))
            })
        });
        edges(triangles, Some(SHARP_DEGREES))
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

impl Solid {
    /// Breaks a closed shape into the pieces that are asked for, by a number of chance. Side by side they
    /// are the shape: two that touch have the same points there, to the last bit. What was outside keeps
    /// its picture, its light and its marks; the faces inside are flat, laid in metres as those of a cut,
    /// and of the mark `inside`.
    ///
    /// It is refused, before anything is made, when it would be in too many cells, and as soon as the
    /// budget does not hold it. So is a shape that is not closed. One that goes through itself is not
    /// told: its pieces are closed, or it is refused, but some of them are in others.
    pub fn broken(
        &self,
        pieces: impl Into<Pieces>,
        seed: u64,
        inside: u32,
        budget: &mut Budget,
    ) -> Result<Broken, Refusal> {
        self.broken_while(pieces, seed, inside, budget, &|| true)
    }

    /// The same, for whoever may stop it: `go_on` is asked all along, for each face, each cell and each side that is
    /// shared out, and stays false from its first false on.
    pub fn broken_while(
        &self,
        pieces: impl Into<Pieces>,
        seed: u64,
        inside: u32,
        budget: &mut Budget,
        go_on: &dyn Fn() -> bool,
    ) -> Result<Broken, Refusal> {
        let pieces = pieces.into();
        let size = super::size(format_args!("the size of the pieces"), pieces.size)?;
        if size < LEAST {
            let size = Said(size);
            return Err(Refusal::new(format!(
                "the size of the pieces is {size}: a millimetre at least"
            )));
        }
        let [low, high] = self.ends();
        let grid = Grid::new(low, high, pieces);
        if grid.count() > f64::from(cells::MOST) {
            let (size, count) = (Said(size), grouped(grid.count() as u64));
            let most = grouped(cells::MOST.into());
            return Err(Refusal::new(format!(
                "pieces of {size} m would be {count}, and {most} are made at most: a larger size makes fewer"
            )));
        }
        if !go_on() {
            return Err(stopped());
        }
        budget.take_faces(self.geometry.triangles.len())?;
        let faced;
        let mesh = match &self.geometry.source {
            Source::Skin(skin) => {
                faced = skin.faces()?;
                &faced
            }
            Source::Mesh(mesh) => mesh,
        };
        let Some(flats) = Flats::new(mesh, go_on) else {
            let open = "the shape is not closed: nothing says what is inside it, to be broken";
            return Err(match go_on() {
                true => Refusal::new(open),
                false => stopped(),
            });
        };
        let mut first = None;
        for trial in 0..TRIALS {
            let Some(cells) = Cells::new(&grid, seed, trial, go_on) else {
                if !go_on() {
                    return Err(stopped());
                }
                continue;
            };
            let mut split = Split::new(&flats, &cells, go_on);
            let made = split
                .made(budget)
                .and_then(|filled| self.assembled(&split, &filled, mesh.cuts, inside));
            match made {
                Ok(broken) => return Ok(broken),
                // The first is said: those of other points tell no more of the shape.
                Err(failed) if failed.is_by_chance => {
                    first.get_or_insert(failed.why);
                }
                Err(failed) => return Err(failed.why),
            }
        }
        Err(first.unwrap_or_else(|| crossed().why))
    }

    /// The lowest and the highest corner of its box as it was made, before it was moved or turned.
    fn ends(&self) -> [DVec3; 2] {
        let places = self.geometry.vertices.iter().map(|vertex| vertex.place);
        let around = [DVec3::INFINITY, DVec3::NEG_INFINITY];
        places.fold(around, |[low, high], p| [low.min(p), high.max(p)])
    }

    /// What the pieces of [`Self::broken`] are made from, in a number: two that have one have the same pieces,
    /// at the same places and in the same order. It goes by what the breaking reads, to the last bit: how many
    /// squares a side is cut in may hang on it. It says nothing of what the faces look like, and breaks
    /// nothing.
    pub fn broken_from(&self, pieces: impl Into<Pieces>, seed: u64) -> [u8; 32] {
        let Pieces { size, into } = pieces.into();
        let mut hash = Sha256::new();
        hash.update(WAY.to_le_bytes());
        hash.update(size.to_le_bytes());
        hash.update(seed.to_le_bytes());
        hash.update((self.geometry.vertices.len() as u64).to_le_bytes());
        let places = self.geometry.vertices.iter();
        let places = places.flat_map(|vertex| vertex.place.to_array());
        for number in places.chain(self.place.numbers()) {
            // -0 is 0.
            hash.update((number + 0.0).to_le_bytes());
        }
        for corner in self.geometry.triangles.iter().flatten() {
            hash.update(corner.to_le_bytes());
        }
        // Nothing for lumps: what games noted of them stays.
        if into == Some(Form::Splinters) {
            let [low, high] = self.ends();
            hash.update("splinters 2");
            hash.update([grain_of(high - low) as u8]);
            hash.update(LONG.to_le_bytes());
        }
        let mut number = [0; 32];
        number.copy_from_slice(&hash.finalize());
        number
    }

    /// What its pieces look like, in a number: two shapes that have one, and one [`Self::broken_from`], have the
    /// same pieces, with the same marks, the same light and the same places on the picture.
    pub(crate) fn looks_from(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        for vertex in &self.geometry.vertices {
            let ([x, y, z], [u, v]) = (vertex.normal.to_array(), vertex.uv.to_array());
            for number in [x, y, z, u, v, vertex.around] {
                hash.update(number.to_le_bytes());
            }
            hash.update(vertex.piece.to_le_bytes());
        }
        for mark in &self.geometry.marks {
            hash.update(mark.to_le_bytes());
        }
        // Where its signs and its pattern lie.
        hash.update(format!("{:?}", self.made).as_bytes());
        let mut number = [0; 32];
        number.copy_from_slice(&hash.finalize());
        number
    }

    /// The pieces, once their faces are known.
    fn assembled(
        &self,
        split: &Split<'_>,
        filled: &Filled,
        cuts: u32,
        inside: u32,
    ) -> Result<Broken, Failed> {
        let Filled {
            patches, shared, ..
        } = filled;
        let mut bits: Vec<(usize, &Bit)> = Vec::new();
        // The piece of each patch of each owner.
        let mut piece_of: Vec<Vec<Option<u32>>> = Vec::with_capacity(patches.len());
        for (owner, its) in filled.bits.iter().enumerate() {
            let mut piece = vec![None; patches[owner].len()];
            for bit in its {
                for &patch in &bit.patches {
                    piece[patch] = Some(bits.len() as u32);
                }
                bits.push((owner, bit));
            }
            piece_of.push(piece);
        }
        let whole = split.whole();
        let sum: f64 = bits.iter().map(|(_, bit)| bit.measure.volume).sum();
        // Points nearer than `ON` were made one, on the outside too.
        if (sum - whole.volume).abs() > 2.0 * ON * whole.area {
            return Err(crossed());
        }

        let outside = split.outside();
        let mut contacts: Vec<(usize, Contact)> = Vec::with_capacity(shared.len());
        for (index, both) in shared.iter().enumerate() {
            split.goes_on()?;
            // Too thin.
            if !both.is_contact {
                continue;
            }
            let [one, other] = both.between.owners.map(|owner| owner as usize);
            let pieces = [
                piece_of[one][both.patches[0]],
                piece_of[other][both.patches[1]],
            ];
            let [Some(first), Some(second)] = pieces else {
                continue;
            };
            let triangles = &patches[one][both.patches[0]].triangles;
            let measure = split.measure(triangles.iter().copied());
            let sides = triangles
                .iter()
                .flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)]);
            let cracks = sides
                .filter(|&(from, to)| outside.contains(&(both.between.owners[0], to, from)))
                .map(|(from, to)| [from, to].map(|point| self.seen(split.places[point as usize])));
            contacts.push((
                index,
                Contact {
                    pieces: [first, second],
                    area: measure.area,
                    centre: self.place.point(measure.middle).to_array(),
                    way: self
                        .place
                        .direction(split.way(both.between.cells))
                        .to_array(),
                    cracks: cracks.collect(),
                },
            ));
        }
        contacts.sort_by_key(|(_, contact)| contact.pieces);
        let mut contact_of = vec![None; shared.len()];
        for (contact, (index, _)) in (0_u32..).zip(&contacts) {
            contact_of[*index] = Some(contact);
        }

        let mut pieces = Vec::with_capacity(bits.len());
        for (owner, bit) in bits {
            let patches = bit.patches.iter().map(|&patch| &patches[owner][patch]);
            let mut made = Making::new(split, shared, owner as u32, cuts, inside);
            for patch in patches {
                split.goes_on()?;
                made.add(patch, &contact_of);
            }
            let geometry = Arc::new(made.mesh().dress());
            let laid = self.made.laid.as_ref();
            let laid = laid.map(|laid| Arc::new(laid.completed(&geometry)));
            let centre = self.place.point(bit.measure.centre);
            pieces.push(Piece {
                envelope: self.envelope(&geometry.vertices, centre, split.go_on)?,
                shape: Self {
                    geometry,
                    place: self.place,
                    made: Made {
                        laid,
                        ..self.made.clone()
                    },
                },
                volume: bit.measure.volume,
                centre: centre.to_array(),
                contacts: made.contacts,
            });
        }
        let contacts = contacts.into_iter().map(|(_, contact)| contact).collect();
        Ok(Broken { pieces, contacts })
    }

    /// A place as [`Solid::surface`] gives it.
    fn seen(&self, place: DVec3) -> Vec3 {
        rounded(self.place.point(place))
    }

    /// The convex form around some vertices. It is found from the centre of the piece: far from the
    /// origin, a number of 32 bits is too coarse for a small piece.
    fn envelope(
        &self,
        vertices: &[Vertex],
        centre: DVec3,
        go_on: &dyn Fn() -> bool,
    ) -> Result<Surface, Failed> {
        let from_centre = |vertex: &Vertex| (self.place.point(vertex.place) - centre).as_vec3();
        let surface = Surface {
            positions: vertices.iter().map(from_centre).collect(),
            ..Surface::default()
        };
        let points = model::Mesh {
            name: String::new(),
            surfaces: vec![surface],
        };
        let form = convex(&points, go_on).map_err(|why| match why {
            NotConvex::TooManyCorners(count) => Failed::from(Refusal::new(format!(
                "the envelope of a piece has {count} corners, and an engine takes {MOST_CORNERS} at most: give the shape fewer sides, or the pieces a smaller size"
            ))),
            NotConvex::Flat => {
                Failed::by_chance("a piece is so thin that it has no envelope")
            }
            NotConvex::Stopped => stopped().into(),
        })?;
        let mut envelope = form.surfaces.into_iter().next().unwrap_or_default();
        for position in &mut envelope.positions {
            *position = rounded(centre + position.as_dvec3());
        }
        Ok(envelope)
    }
}

/// Why a shape is not broken by the points of a trial.
struct Failed {
    why: Refusal,
    /// Whether other points may fit. What the shape or the budget refuses, they refuse for any.
    is_by_chance: bool,
}

impl Failed {
    fn by_chance(what: &str) -> Self {
        Self {
            why: Refusal::new(what),
            is_by_chance: true,
        }
    }
}

impl From<Refusal> for Failed {
    fn from(why: Refusal) -> Self {
        Self {
            why,
            is_by_chance: false,
        }
    }
}

fn crossed() -> Failed {
    Failed::by_chance("where it is broken, the shape crosses itself")
}

fn stopped() -> Refusal {
    Refusal::new("it was stopped")
}

/// From a point to the next one.
type Side = (u32, u32);

/// What the side of a part of a face lies along.
#[derive(Clone, Copy, Debug)]
enum Along {
    /// An edge of the shape, by its points.
    Edge([u32; 2]),
    /// The plane of another cell.
    Cell(u32),
}

/// What a facet is between: two owners, the lower first, and the cell of each there. An owner is a cell,
/// then a bit with those that were joined to it, which are of several cells.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Between {
    owners: [u32; 2],
    cells: [u32; 2],
}

impl Between {
    fn cells(cells: [u32; 2]) -> Self {
        Self {
            owners: cells,
            cells,
        }
    }
}

/// A shape shared out among cells.
struct Split<'a> {
    flats: &'a Flats<'a>,
    cells: &'a Cells,
    /// Asked all along: false stops it.
    go_on: &'a dyn Fn() -> bool,
    /// The points of all the pieces, by what meets there, and their places.
    names: Vec<Name>,
    places: Vec<DVec3>,
    known: HashMap<Name, u32>,
    /// Where the line between three cells goes through the outside.
    meets: HashMap<[u32; 3], Vec<u32>>,
    /// The sides of what each owner has of each flat piece of the outside, turning anticlockwise as it is
    /// seen.
    skins: BTreeMap<(u32, u32), Vec<Side>>,
    /// The same of what two owners share inside, seen from the second.
    facets: BTreeMap<Between, Vec<Side>>,
}

/// The line between three cells, from the lowest, along the plane between the first two as the second
/// sees it.
struct Line {
    cells: [u32; 3],
    ends: [Corner<u32>; 2],
    /// Where it goes through the outside, in order, and whether it leaves the shape there.
    meets: Vec<(u32, bool)>,
}

/// Triangles of an owner that hold together, in one plane.
struct Patch {
    of: Of,
    triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Copy)]
enum Of {
    /// A flat piece of the outside.
    Skin(u32),
    /// What it shares with another one, by its number among [`Filled::shared`].
    Inside(usize),
}

/// A polygon between two owners, by the number of its patch in each.
struct Shared {
    between: Between,
    patches: [usize; 2],
    /// Whether it is not too thin to be one.
    is_contact: bool,
}

impl Shared {
    /// The two that have it, when each patch has another owner than before.
    fn owners(&self, owner_of: &[Vec<u32>]) -> [u32; 2] {
        [0, 1].map(|side| owner_of[self.between.owners[side] as usize][self.patches[side]])
    }
}

/// The patches and the bits of each owner, and what is between two of them.
struct Filled {
    patches: Vec<Vec<Patch>>,
    bits: Vec<Vec<Bit>>,
    shared: Vec<Shared>,
}

/// Patches that are closed together.
struct Bit {
    patches: Vec<usize>,
    measure: Measure,
}

/// What some triangles hold.
struct Measure {
    area: f64,
    /// The middle of their area.
    middle: DVec3,
    /// When they are closed: less than 0 for a hollow.
    volume: f64,
    /// The middle of their volume.
    centre: DVec3,
}

impl<'a> Split<'a> {
    fn new(flats: &'a Flats<'a>, cells: &'a Cells, go_on: &'a dyn Fn() -> bool) -> Self {
        Self {
            flats,
            cells,
            go_on,
            names: Vec::new(),
            places: Vec::new(),
            known: HashMap::new(),
            meets: HashMap::new(),
            skins: BTreeMap::new(),
            facets: BTreeMap::new(),
        }
    }

    fn goes_on(&self) -> Result<(), Failed> {
        match (self.go_on)() {
            true => Ok(()),
            false => Err(stopped().into()),
        }
    }

    /// What each piece has, all the steps done.
    fn made(&mut self, budget: &mut Budget) -> Result<Filled, Failed> {
        self.share_out(budget)?;
        self.goes_on()?;
        self.join_inside()?;
        self.join_points()?;
        let filled = self.fill(budget)?;
        let Some(owner_of) = self.joined(&filled)? else {
            return Ok(filled);
        };
        self.share_again(&filled, &owner_of)?;
        // A point where only two bits that are one now met is on a line for nothing.
        self.join_points()?;
        self.fill(budget)
    }

    /// The number of a point, given the first time it is met.
    fn number(&mut self, name: Name, place: DVec3) -> u32 {
        if let Some(&number) = self.known.get(&name) {
            return number;
        }
        let number = self.names.len() as u32;
        self.names.push(name);
        self.places.push(place);
        self.known.insert(name, number);
        if let Name::Face(_, cells) = name {
            self.meets.entry(cells).or_default().push(number);
        }
        number
    }

    /// Cuts each face along the planes between the cells. From the cell that holds a corner of it, each
    /// side that is along the plane of another cell leads to that one.
    fn share_out(&mut self, budget: &mut Budget) -> Result<(), Failed> {
        /// What a part of a face takes at most: its points, their names, and its sides in both lists.
        const PART: u64 = 1_000;
        let left = budget.triangles;
        let mut near = 0;
        for face in 0..self.flats.faces.len() as u32 {
            self.goes_on()?;
            let first = self.flats.faces[face as usize].points[0];
            near = self.cells.holding(self.flats.points[first as usize], near);
            let flat = self.flats.of[face as usize];
            let mut found = vec![near];
            let mut at = 0;
            while let Some(&cell) = found.get(at) {
                at += 1;
                let corners = self.part(face, cell);
                if corners.is_empty() {
                    continue;
                }
                budget.take(1, PART).map_err(|_| Refusal {
                    what: format!(
                        "in pieces so small, it would make more than the {} triangles that may still be made, or need more memory than what is left",
                        grouped(left)
                    ),
                    over_budget: true,
                })?;
                let numbers: Vec<u32> = corners
                    .iter()
                    .map(|corner| self.number(corner.name, corner.place))
                    .collect();
                let next = numbers.iter().copied().cycle().skip(1);
                for ((corner, &from), to) in corners.iter().zip(&numbers).zip(next) {
                    let skin = self.skins.entry((cell, flat)).or_default();
                    skin.push((from, to));
                    let Along::Cell(other) = corner.along else {
                        continue;
                    };
                    if cell < other {
                        let between = Between::cells([cell, other]);
                        let facet = self.facets.entry(between).or_default();
                        facet.push((to, from));
                    }
                    if !found.contains(&other) {
                        found.push(other);
                    }
                }
            }
        }
        Ok(())
    }

    /// What a cell has of a face.
    fn part(&self, face: u32, cell: u32) -> Vec<Corner<Along>> {
        let points = self.flats.faces[face as usize].points;
        let corners = [0, 1, 2].map(|corner| {
            let point = points[corner];
            Corner {
                name: Name::Corner(point),
                place: self.flats.points[point as usize],
                along: Along::Edge(sorted([point, points[(corner + 1) % 3]])),
            }
        });
        let mut corners = corners.to_vec();
        for facet in self.cells.facets(cell) {
            let other = facet.to;
            let crossing = |along| match along {
                Along::Edge(edge) => {
                    let both = sorted([cell, other]);
                    (Name::Edge(edge, both), self.on_edge(edge, both))
                }
                Along::Cell(third) => {
                    let three = sorted([cell, other, third]);
                    (Name::Face(face, three), self.on_face(face, three))
                }
            };
            corners = self
                .cells
                .clip(&corners, [cell, other], Along::Cell(other), crossing);
            if corners.is_empty() {
                break;
            }
        }
        corners
    }

    /// Where an edge of the shape goes through the plane between two cells.
    fn on_edge(&self, edge: [u32; 2], [one, other]: [u32; 2]) -> DVec3 {
        let [p, q] = edge.map(|point| self.flats.points[point as usize]);
        let (way, far) = self.cells.plane(one, other);
        let from = self.cells.point(one);
        let [here, there] = [p, q].map(|place| (place - from).dot(way) - far);
        p.lerp(q, (here / (here - there)).clamp(0.0, 1.0))
    }

    /// Where the line between three cells goes through the plane of a face.
    fn on_face(&self, face: u32, [one, a, b]: [u32; 3]) -> DVec3 {
        let face = &self.flats.faces[face as usize];
        let from = self.cells.point(one);
        let on = self.flats.points[face.points[0] as usize] - from;
        let [a, b] = [a, b].map(|other| self.cells.plane(one, other));
        from + common([(face.area, on.dot(face.area)), a, b])
    }

    /// The way across the plane between two cells, of length 1, from the first to the second.
    fn way(&self, [one, other]: [u32; 2]) -> DVec3 {
        self.cells.plane(one, other).0.normalize_or_zero()
    }

    /// Adds to what two cells share its sides along a third one: the parts of the lines between three
    /// cells that are in the shape. It fails when what is known of the lines does not agree.
    fn join_inside(&mut self) -> Result<(), Failed> {
        let lines = self.lines()?;
        let inside = ends_inside(&lines).ok_or_else(crossed)?;
        for line in lines {
            self.goes_on()?;
            let [starts, stops] = line.ends.map(|end| inside.get(&end.name).copied());
            let (Some(starts), Some(stops)) = (starts, stops) else {
                return Err(crossed());
            };
            let [first, last] = line.ends;
            let mut points = Vec::with_capacity(line.meets.len() + 2);
            if starts {
                points.push(self.number(first.name, first.place));
            }
            let mut is_in = starts;
            for &(point, leaves) in &line.meets {
                if leaves != is_in {
                    return Err(crossed());
                }
                is_in = !is_in;
                points.push(point);
            }
            if is_in != stops {
                return Err(crossed());
            }
            if stops {
                points.push(self.number(last.name, last.place));
            }
            let [a, b, c] = line.cells;
            for &[from, to] in points.as_chunks::<2>().0 {
                // Around the line, each of the three planes is met from the cell before it.
                for (both, side) in [
                    ([a, b], (from, to)),
                    ([b, c], (from, to)),
                    ([a, c], (to, from)),
                ] {
                    let facet = self.facets.entry(Between::cells(both)).or_default();
                    facet.push(side);
                }
            }
        }
        // What is left goes through the outside along no line that was found.
        match self.meets.is_empty() {
            true => Ok(()),
            false => Err(crossed()),
        }
    }

    /// The lines between three cells, each found by the lowest of them.
    fn lines(&mut self) -> Result<Vec<Line>, Failed> {
        let cells = self.cells;
        let mut lines = Vec::new();
        for one in 0..cells.count() {
            self.goes_on()?;
            for facet in cells.facets(one).filter(|facet| facet.to > one) {
                let next = facet.corners.iter().cycle().skip(1);
                for (corner, next) in facet.corners.iter().zip(next) {
                    let third = corner.along;
                    if third < facet.to || is_box(third) {
                        continue;
                    }
                    let of = [one, facet.to, third];
                    let from = cells.point(one);
                    let [across, over] = [facet.to, third].map(|other| cells.plane(one, other).0);
                    let way = across.cross(over);
                    let meets = self.meets.remove(&of).unwrap_or_default();
                    let mut meets: Vec<(f64, u32, bool)> = meets
                        .into_iter()
                        .map(|point| {
                            let leaves = match self.names[point as usize] {
                                Name::Face(face, _) => {
                                    self.flats.faces[face as usize].area.dot(way) > 0.0
                                }
                                _ => false,
                            };
                            let along = (self.places[point as usize] - from).dot(way);
                            (along, point, leaves)
                        })
                        .collect();
                    meets.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                    lines.push(Line {
                        cells: of,
                        ends: [*corner, *next],
                        meets: meets
                            .into_iter()
                            .map(|(_, point, leaves)| (point, leaves))
                            .collect(),
                    });
                }
            }
        }
        Ok(lines)
    }

    /// Takes off the points that are only on a straight line between two others: where the outside was
    /// split inside a flat piece, there is one on the way for nothing. Then makes one of those that are
    /// nearer than [`ON`] along a side. In this order, as a point that moves bends the lines through it,
    /// and what is on them would stay. All is done for all the pieces at once.
    fn join_points(&mut self) -> Result<(), Failed> {
        // The sides inside a flat piece go there and back.
        let same: Vec<u32> = (0..self.names.len() as u32).collect();
        self.rename(&same)?;
        self.take_straight()?;
        self.join_near()?;
        self.take_straight()
    }

    fn join_near(&mut self) -> Result<(), Failed> {
        let mut one: Vec<u32> = (0..self.names.len() as u32).collect();
        for sides in self.skins.values().chain(self.facets.values()) {
            self.goes_on()?;
            for &(p, q) in sides {
                let (p, q) = (last_of(&one, p), last_of(&one, q));
                let [a, b] = [p, q].map(|point| self.places[point as usize]);
                if p == q || a.distance(b) >= ON {
                    continue;
                }
                // A point of the shape is kept before one of an edge, and that before one of a face.
                let is_first = self.names[p as usize] < self.names[q as usize];
                let (kept, other) = if is_first { (p, q) } else { (q, p) };
                if !matches!(self.names[other as usize], Name::Corner(_)) {
                    one[other as usize] = kept;
                }
            }
        }
        self.rename(&one)
    }

    fn take_straight(&mut self) -> Result<(), Failed> {
        let mut beside: Vec<Vec<u32>> = vec![Vec::new(); self.names.len()];
        for sides in self.skins.values().chain(self.facets.values()) {
            self.goes_on()?;
            for &(p, q) in sides {
                beside[p as usize].push(q);
                beside[q as usize].push(p);
            }
        }
        for others in &mut beside {
            others.sort_unstable();
            others.dedup();
        }
        let mut one: Vec<u32> = (0..self.names.len() as u32).collect();
        for point in 0..self.names.len() as u32 {
            // There may be a million, each looked at in no time.
            if point % 1_024 == 0 {
                self.goes_on()?;
            }
            let &[a, b] = &beside[point as usize][..] else {
                continue;
            };
            let [from, at, to] = [a, point, b].map(|point| self.places[point as usize]);
            let (way, step) = (to - from, at - from);
            let along = step.dot(way);
            let is_straight = step.cross(way).length() <= FLAT * way.length()
                && along > 0.0
                && along < way.length_squared();
            if !is_straight {
                continue;
            }
            // Every side that comes from one of the two goes on to the other: it goes there at once.
            one[point as usize] = b;
            for (end, other) in [(a, b), (b, a)] {
                let others = &mut beside[end as usize];
                others.retain(|&it| it != point);
                if !others.contains(&other) {
                    others.push(other);
                }
            }
        }
        self.rename(&one)
    }

    /// Gives each point the name of the one it became. Sides that go there and back are no sides.
    fn rename(&mut self, one: &[u32]) -> Result<(), Failed> {
        let facets = self.facets.values_mut();
        for sides in self.skins.values_mut().chain(facets) {
            if !(self.go_on)() {
                return Err(stopped().into());
            }
            let mut all: Vec<(u32, u32, i32)> = Vec::with_capacity(sides.len());
            for &(p, q) in sides.iter() {
                let (p, q) = (last_of(one, p), last_of(one, q));
                if p != q {
                    all.push(if p < q { (p, q, 1) } else { (q, p, -1) });
                }
            }
            all.sort_unstable();
            sides.clear();
            for same in all.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
                let (p, q) = (same[0].0, same[0].1);
                let more: i32 = same.iter().map(|side| side.2).sum();
                let side = if more > 0 { (p, q) } else { (q, p) };
                sides.extend(iter::repeat_n(side, more.unsigned_abs() as usize));
            }
        }
        self.skins.retain(|_, sides| !sides.is_empty());
        self.facets.retain(|_, sides| !sides.is_empty());
        Ok(())
    }

    /// Joins each bit that is too small to be a piece to the neighbour that it shares the most with, the
    /// least bit first, until none is left that touches another one. It gives the owner of each patch of
    /// each cell then: a bit, by its number among them all. None when nothing is joined.
    fn joined(&self, filled: &Filled) -> Result<Option<Vec<Vec<u32>>>, Failed> {
        let Filled {
            patches,
            bits,
            shared,
        } = filled;
        let count = bits.iter().map(Vec::len).sum::<usize>() as u32;
        let mut volumes: Vec<f64> = Vec::with_capacity(count as usize);
        // The bit of each patch of each cell. After them all, one for each cell: what is in no bit.
        let mut owner_of: Vec<Vec<u32>> = Vec::with_capacity(patches.len());
        for (cell, (patches, bits)) in (0_u32..).zip(patches.iter().zip(bits)) {
            let mut its = vec![count + cell; patches.len()];
            for bit in bits {
                for &patch in &bit.patches {
                    its[patch] = volumes.len() as u32;
                }
                volumes.push(bit.measure.volume);
            }
            owner_of.push(its);
        }
        let held = bits.iter().filter(|bits| !bits.is_empty()).count();
        let least = SPLINTER * volumes.iter().sum::<f64>() / held as f64;
        // The bits of numbers that are not negative are in the order of the numbers.
        let mut small: BTreeSet<(u64, u32)> = (0..count)
            .map(|bit| (volumes[bit as usize], bit))
            .filter(|&(volume, _)| volume < least)
            .map(|(volume, bit)| (volume.to_bits(), bit))
            .collect();

        // The area between each bit and those that it touches.
        let mut beside: Vec<BTreeMap<u32, f64>> = vec![BTreeMap::new(); count as usize];
        for both in shared {
            self.goes_on()?;
            let [one, other] = both.owners(&owner_of);
            if one.max(other) >= count {
                continue;
            }
            let patch = &patches[both.between.owners[0] as usize][both.patches[0]];
            let area = self.measure(patch.triangles.iter().copied()).area;
            *beside[one as usize].entry(other).or_default() += area;
            *beside[other as usize].entry(one).or_default() += area;
        }

        // What each became, one naming the next.
        let mut became: Vec<u32> = (0..count + patches.len() as u32).collect();
        let mut is_any = false;
        while let Some((_, bit)) = small.pop_first() {
            self.goes_on()?;
            let its = mem::take(&mut beside[bit as usize]);
            let most = its
                .iter()
                .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)));
            // It is all that holds together there.
            let Some((&to, _)) = most else {
                continue;
            };
            for (&other, &area) in &its {
                beside[other as usize].remove(&bit);
                if other != to {
                    *beside[other as usize].entry(to).or_default() += area;
                    *beside[to as usize].entry(other).or_default() += area;
                }
            }
            is_any = true;
            became[bit as usize] = to;
            let before = volumes[to as usize];
            small.remove(&(before.to_bits(), to));
            let volume = before + volumes[bit as usize];
            volumes[to as usize] = volume;
            if volume < least {
                small.insert((volume.to_bits(), to));
            }
        }
        for owner in owner_of.iter_mut().flatten() {
            *owner = last_of(&became, *owner);
        }
        Ok(is_any.then_some(owner_of))
    }

    /// Takes the sides again from the triangles, by the new owners of the patches. Those inside a face go
    /// there and back, and what is between two patches of one owner is left out.
    fn share_again(&mut self, filled: &Filled, owner_of: &[Vec<u32>]) -> Result<(), Failed> {
        self.skins.clear();
        self.facets.clear();
        for (patches, owners) in filled.patches.iter().zip(owner_of) {
            self.goes_on()?;
            for (patch, &owner) in patches.iter().zip(owners) {
                if let Of::Skin(flat) = patch.of {
                    let skin = self.skins.entry((owner, flat)).or_default();
                    skin.extend(sides_of(&patch.triangles));
                }
            }
        }
        for both in &filled.shared {
            self.goes_on()?;
            let owners = both.owners(owner_of);
            let order = match owners[0].cmp(&owners[1]) {
                Ordering::Less => [0, 1],
                Ordering::Equal => continue,
                Ordering::Greater => [1, 0],
            };
            let between = Between {
                owners: order.map(|side| owners[side]),
                cells: order.map(|side| both.between.cells[side]),
            };
            let first = order[0];
            let patch = &filled.patches[both.between.owners[first] as usize][both.patches[first]];
            let facet = self.facets.entry(between).or_default();
            facet.extend(sides_of(&patch.triangles));
        }
        Ok(())
    }

    /// The outlines that some sides make, each with the points that it goes through once, and how many
    /// triangles fill them at the most.
    fn outlines<K: Copy>(
        &self,
        lists: &BTreeMap<K, Vec<Side>>,
    ) -> Result<(Vec<Outlines<K>>, usize), Failed> {
        let mut count = 0;
        let mut outlines = Vec::with_capacity(lists.len());
        for (&of, sides) in lists {
            self.goes_on()?;
            // Before they are looked at: that takes a time that goes by the square of their number.
            if sides.len() > MOST_CUT {
                let (most, count) = (grouped(MOST_CUT as u64), grouped(sides.len() as u64));
                let what = format!(
                    "where it is broken, all the outlines of a face have {most} points at most, and here are {count}"
                );
                return Err(Refusal::new(what).into());
            }
            let found = rings(&mut sides.clone()).ok_or_else(crossed)?;
            let found: Vec<Vec<u32>> = found.into_iter().flat_map(apart).collect();
            count += found.iter().map(|ring| ring.len() + 2).sum::<usize>();
            outlines.push((of, found));
        }
        Ok((outlines, count))
    }

    /// The triangles of all the owners. How many they are is known before: as many as the points of the
    /// outlines, less two for each, and two more for each hole. What two of them share counts for both.
    fn fill(&self, budget: &mut Budget) -> Result<Filled, Failed> {
        let (skins, on_skins) = self.outlines(&self.skins)?;
        let (facets, on_facets) = self.outlines(&self.facets)?;
        budget.take_faces(on_skins + 2 * on_facets)?;

        let owners = self.skins.keys().map(|of| of.0);
        let owners = owners.chain(self.facets.keys().map(|between| between.owners[1]));
        let count = owners.max().map_or(0, |last| last as usize + 1);
        let mut patches: Vec<Vec<Patch>> = Vec::new();
        patches.resize_with(count, Vec::new);
        for ((owner, flat), rings) in &skins {
            self.goes_on()?;
            let (whole, thin) = self.triangles(rings, self.flats.normal(*flat))?;
            for triangles in whole.into_iter().chain(thin) {
                let of = Of::Skin(*flat);
                patches[*owner as usize].push(Patch { of, triangles });
            }
        }
        let mut shared = Vec::new();
        for (between, rings) in &facets {
            self.goes_on()?;
            let (whole, thin) = self.triangles(rings, self.way(between.cells))?;
            let whole = whole.into_iter().map(|triangles| (triangles, true));
            let thin = thin.into_iter().map(|triangles| (triangles, false));
            for (triangles, is_contact) in whole.chain(thin) {
                let of = Of::Inside(shared.len());
                let [one, other] = between.owners.map(|owner| owner as usize);
                shared.push(Shared {
                    between: *between,
                    patches: [patches[one].len(), patches[other].len()],
                    is_contact,
                });
                let back = triangles.iter().map(|&[a, b, c]| [a, c, b]).collect();
                for (owner, triangles) in [(one, triangles), (other, back)] {
                    patches[owner].push(Patch { of, triangles });
                }
            }
        }
        let bits = patches.iter().map(|patches| {
            self.goes_on()?;
            self.bits(patches)
        });
        let bits = bits.collect::<Result<Vec<_>, Failed>>()?;
        Ok(Filled {
            patches,
            bits,
            shared,
        })
    }

    /// The triangles that fill some rings, seen from where `normal` points to: those of each outline,
    /// then those of each ring that is too thin to have an inside. These are kept, or there would be a
    /// crack along them.
    fn triangles(
        &self,
        rings: &[Vec<u32>],
        normal: DVec3,
    ) -> Result<(Vec<Triangles>, Vec<Triangles>), Failed> {
        let across = normal.any_orthonormal_vector();
        let up = normal.cross(across);
        let flat = |point: u32| {
            let place = self.places[point as usize];
            DVec2::new(place.dot(across), place.dot(up))
        };
        let (mut loops, mut thin) = (Vec::new(), Vec::new());
        for ring in rings {
            match Loop::new(ring, flat) {
                Some(found) => loops.push(found),
                None => {
                    let fan = ring[1..].windows(2);
                    thin.push(fan.map(|side| [ring[0], side[0], side[1]]).collect());
                }
            }
        }
        let whole = filled(&loops, flat).map_err(|why| match why {
            Unfilled::Crossed => crossed(),
            Unfilled::TooMany(what) => Refusal::new(format!("where it is broken, {what}")).into(),
        })?;
        Ok((whole, thin))
    }

    /// The bits of an owner: its patches that hold together by their sides. One that is a hollow goes with
    /// the bit around it.
    fn bits(&self, patches: &[Patch]) -> Result<Vec<Bit>, Failed> {
        let mut sides: Vec<(u32, u32, u32, i32)> = Vec::new();
        for (index, patch) in (0_u32..).zip(patches) {
            for &[a, b, c] in &patch.triangles {
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    let way = if p < q { 1 } else { -1 };
                    sides.push((p.min(q), p.max(q), index, way));
                }
            }
        }
        sides.sort_unstable();
        let mut sets = Sets::new(patches.len());
        for same in sides.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            if same.iter().map(|side| side.3).sum::<i32>() != 0 {
                return Err(crossed());
            }
            for side in same {
                sets.join(same[0].2, side.2);
            }
        }
        let mut together: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for index in 0..patches.len() {
            let first = sets.find(index as u32);
            together.entry(first).or_default().push(index);
        }
        let triangles_of = |list: &[usize]| -> Triangles {
            let lists = list.iter().map(|&patch| &patches[patch].triangles);
            lists.flatten().copied().collect()
        };
        let (mut bits, mut hollows) = (Vec::new(), Vec::new());
        for patches in together.into_values() {
            let measure = self.measure(triangles_of(&patches).into_iter());
            if measure.volume.abs() < NOTHING {
                continue;
            }
            let list = if measure.volume > 0.0 {
                &mut bits
            } else {
                &mut hollows
            };
            list.push(Bit { patches, measure });
        }
        for hollow in hollows {
            let point = triangles_of(&hollow.patches)[0][0];
            let place = self.places[point as usize];
            let around = bits
                .iter_mut()
                .filter(|bit| self.holds(&triangles_of(&bit.patches), place));
            let around = around.min_by(|a, b| a.measure.volume.total_cmp(&b.measure.volume));
            let around = around.ok_or_else(crossed)?;
            around.patches.extend(hollow.patches);
            around.measure = self.measure(triangles_of(&around.patches).into_iter());
        }
        Ok(bits)
    }

    /// Whether closed triangles hold a place: seen from there, they are all around.
    fn holds(&self, triangles: &[[u32; 3]], place: DVec3) -> bool {
        let seen = triangles.iter().map(|triangle| {
            let [a, b, c] = triangle.map(|point| self.places[point as usize] - place);
            let [p, q, r] = [a, b, c].map(DVec3::length);
            let across = a.dot(b.cross(c));
            let along = p * q * r + a.dot(b) * r + b.dot(c) * p + c.dot(a) * q;
            2.0 * libm::atan2(across, along)
        });
        // The whole of what is around is twice this.
        seen.sum::<f64>() > TAU
    }

    /// Of the whole shape.
    fn whole(&self) -> Measure {
        let faces = self.flats.faces.iter();
        measure(faces.map(|face| face.points.map(|point| self.flats.points[point as usize])))
    }

    fn measure(&self, triangles: impl Iterator<Item = [u32; 3]>) -> Measure {
        measure(triangles.map(|triangle| triangle.map(|point| self.places[point as usize])))
    }

    /// The sides of the outside of each owner.
    fn outside(&self) -> HashSet<(u32, u32, u32)> {
        let skins = self.skins.iter();
        let sides = skins.flat_map(|(&(owner, _), sides)| {
            let of_owner = move |&(from, to): &Side| (owner, from, to);
            sides.iter().map(of_owner)
        });
        sides.collect()
    }
}

type Triangles = Vec<[u32; 3]>;

/// What some outlines are of, and their points.
type Outlines<K> = (K, Vec<Vec<u32>>);

fn sides_of(triangles: &[[u32; 3]]) -> impl Iterator<Item = Side> + '_ {
    let triangles = triangles.iter();
    triangles.flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)])
}

fn measure(triangles: impl Iterator<Item = [DVec3; 3]>) -> Measure {
    let mut triangles = triangles.peekable();
    // From near them: far from the origin, the last bits would be lost.
    let from = triangles.peek().map_or(DVec3::ZERO, |triangle| triangle[0]);
    let (mut area, mut middle) = (0.0, DVec3::ZERO);
    let (mut volume, mut centre) = (0.0, DVec3::ZERO);
    for triangle in triangles {
        let [a, b, c] = triangle.map(|place| place - from);
        let its_area = (b - a).cross(c - a).length() / 2.0;
        let its_volume = a.dot(b.cross(c)) / 6.0;
        area += its_area;
        middle += (a + b + c) / 3.0 * its_area;
        volume += its_volume;
        centre += (a + b + c) / 4.0 * its_volume;
    }
    let share = |sum: DVec3, whole: f64| {
        if whole == 0.0 {
            from
        } else {
            from + sum / whole
        }
    };
    Measure {
        area,
        middle: share(middle, area),
        volume,
        centre: share(centre, volume),
    }
}

/// Whether the ends of the lines between three cells are in the shape. A line that goes through the
/// outside tells it of both its ends, and another one has both on one side: from the ends that are
/// known, and those on the box, all are found, as the lines join them all to the box. None when two
/// lines do not agree.
fn ends_inside(lines: &[Line]) -> Option<HashMap<Name, bool>> {
    let mut inside: HashMap<Name, bool> = HashMap::new();
    let mut joined: HashMap<Name, Vec<Name>> = HashMap::new();
    let mut waiting: Vec<Name> = Vec::new();
    for line in lines {
        let [first, last] = line.ends.map(|end| end.name);
        let mut told = Vec::with_capacity(4);
        for end in [first, last] {
            if matches!(end, Name::Cells(cells) if cells.into_iter().any(is_box)) {
                told.push((end, false));
            }
        }
        if let (Some(&(_, leaves)), Some(&(_, leaves_last))) =
            (line.meets.first(), line.meets.last())
        {
            told.extend([(first, leaves), (last, !leaves_last)]);
        } else {
            joined.entry(first).or_default().push(last);
            joined.entry(last).or_default().push(first);
        }
        for (end, is_in) in told {
            if *inside.entry(end).or_insert(is_in) != is_in {
                return None;
            }
            waiting.push(end);
        }
    }
    while let Some(end) = waiting.pop() {
        let is_in = *inside.get(&end)?;
        for &next in joined.get(&end).into_iter().flatten() {
            match inside.get(&next) {
                Some(&known) if known != is_in => return None,
                Some(_) => {}
                None => {
                    inside.insert(next, is_in);
                    waiting.push(next);
                }
            }
        }
    }
    Some(inside)
}

/// What a point became, each one naming the next.
fn last_of(one: &[u32], mut point: u32) -> u32 {
    while one[point as usize] != point {
        point = one[point as usize];
    }
    point
}

/// A ring that goes twice through a point, as several that go once.
fn apart(ring: Vec<u32>) -> Vec<Vec<u32>> {
    let mut found = Vec::new();
    let mut left: Vec<u32> = Vec::with_capacity(ring.len());
    let mut at: HashMap<u32, usize> = HashMap::with_capacity(ring.len());
    for point in ring {
        if let Some(&start) = at.get(&point) {
            let off = left.split_off(start + 1);
            for other in &off {
                at.remove(other);
            }
            found.push(iter::once(point).chain(off).collect());
        } else {
            at.insert(point, left.len());
            left.push(point);
        }
    }
    found.push(left);
    found
}

/// A piece, as its patches are added.
struct Making<'a> {
    split: &'a Split<'a>,
    shared: &'a [Shared],
    owner: u32,
    inside: u32,
    /// The number of the last cut, and the cells on this side of it and across it.
    cut: u32,
    across: Option<[u32; 2]>,
    points: Vec<DVec3>,
    vertices: Vec<Vertex>,
    faces: Vec<Face>,
    /// The points of the piece, by their number in the shape.
    known: HashMap<u32, u32>,
    /// Its vertices, by their point and the bits of what they are drawn with.
    laid: HashMap<(u32, [u64; 6], u32), u32>,
    contacts: Vec<Option<u32>>,
}

impl<'a> Making<'a> {
    fn new(split: &'a Split<'a>, shared: &'a [Shared], owner: u32, cuts: u32, inside: u32) -> Self {
        Self {
            split,
            shared,
            owner,
            inside,
            cut: cuts,
            across: None,
            points: Vec::new(),
            vertices: Vec::new(),
            faces: Vec::new(),
            known: HashMap::new(),
            laid: HashMap::new(),
            contacts: Vec::new(),
        }
    }

    fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::new(&self.points, &self.vertices, self.faces.clone(), false);
        mesh.cuts = self.cut;
        mesh
    }

    fn add(&mut self, patch: &Patch, contact_of: &[Option<u32>]) {
        let split = self.split;
        match patch.of {
            Of::Skin(flat) => {
                let Face { cut, mark, .. } = *split.flats.face(flat);
                let contact = (mark == self.inside).then_some(None);
                for &triangle in &patch.triangles {
                    let names = triangle.map(|point| split.names[point as usize]);
                    let round = [0, 1, 2].map(|side| {
                        let (from, to) = (names[side], names[(side + 1) % 3]);
                        split.flats.is_round(flat, from, to)
                    });
                    let draw = |name, place| split.flats.vertex(flat, name, place);
                    self.add_face(triangle, draw, (cut, mark), round);
                    self.contacts.extend(contact);
                }
            }
            Of::Inside(number) => {
                let Between { owners, mut cells } = self.shared[number].between;
                if owners[0] != self.owner {
                    cells.reverse();
                }
                // Those between two cells follow each other: one plane is one cut.
                if self.across != Some(cells) {
                    self.across = Some(cells);
                    self.cut += 1;
                }
                let plane = Plane::facing(split.way(cells));
                let drawn = Vertex {
                    place: DVec3::ZERO,
                    normal: plane.normal(),
                    uv: DVec2::ZERO,
                    around: 0.0,
                    // As the face of a cut.
                    piece: u32::MAX - self.cut,
                };
                let draw = |_, place| Vertex {
                    place,
                    uv: plane.lay(place),
                    ..drawn
                };
                let contact = contact_of[number];
                for &triangle in &patch.triangles {
                    self.add_face(triangle, draw, (self.cut, self.inside), [false; 3]);
                    self.contacts.push(contact);
                }
            }
        }
    }

    fn add_face(
        &mut self,
        triangle: [u32; 3],
        draw: impl Fn(Name, DVec3) -> Vertex,
        (cut, mark): (u32, u32),
        round: [bool; 3],
    ) {
        let split = self.split;
        let corners = triangle.map(|point| {
            let (name, place) = (split.names[point as usize], split.places[point as usize]);
            let points = &mut self.points;
            let own = *self.known.entry(point).or_insert_with(|| {
                points.push(place);
                points.len() as u32 - 1
            });
            let vertex = draw(name, place);
            let Vertex {
                normal, uv, around, ..
            } = vertex;
            let bits = [normal.x, normal.y, normal.z, uv.x, uv.y, around].map(f64::to_bits);
            let vertices = &mut self.vertices;
            let laid = self.laid.entry((own, bits, vertex.piece));
            let spot = *laid.or_insert_with(|| {
                vertices.push(vertex);
                vertices.len() as u32 - 1
            });
            (own, spot)
        });
        self.faces.push(Face {
            points: corners.map(|(point, _)| point),
            spots: corners.map(|(_, spot)| spot),
            round,
            area: DVec3::ZERO,
            is_half: false,
            cut,
            mark,
        });
    }
}
