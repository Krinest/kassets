//! Where a layer goes, told from the shape of a model: its edges, its hollows, what looks up, and
//! patches. `docs/masks.md` says how each is found, what was measured, and where it fails.
//!
//! [`Masks`] holds what has to be computed, once for a model: how far each place is from an edge and
//! from a hollow. The two others are [`from_above`] and [`patches`]. A shader does the same as the
//! functions of this module: it gets the same mask.
//!
//! # A distance for each corner, or a few lines for a face
//!
//! A face smaller than the fade has two distances for each of its corners, and what is between them
//! is even. In a larger one that would make a blot of a thin line, so it has the lines that are near
//! it, and the distance is found at each place. No face is ever cut.

mod bends;
mod meets;
mod near;
pub(crate) mod space;

use std::collections::HashMap;
use std::f64::consts::FRAC_PI_3;

use glam::Vec3;

use crate::model::Model;
use crate::shape::Shape;
use bends::Sides;
use space::{Segment, Triangle};

/// The farthest distance that is kept, a share of the diagonal of the model.
const REACH: f32 = 0.03;
/// The length of a fade to begin with, a share of the reach.
const LENGTH: f32 = 0.5;
/// The angle under which a surface that turns is no edge and no hollow, in radians, and the one from
/// which it is one in full: 25° and 60°.
const GENTLE: f64 = 0.436;
const FULL: f64 = FRAC_PI_3;
/// The triangles of a model that gets masks. It takes some hundreds of bytes for each while they
/// are made.
const MOST: usize = 4_000_000;
/// The work done between two questions about whether the masks are still wanted.
const PAUSE: usize = 1 << 16;

/// How far the patches are from each other, in reaches, how much smaller the small ones are, and
/// their share.
const PATCH: f32 = 3.0;
const SMALLER: f32 = 2.7;
const SMALL: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Edge = 0,
    Hollow = 1,
}

/// Why a model has no masks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoMasks {
    NotWanted,
    /// More than four million triangles.
    TooLarge,
}

/// An edge or a hollow, or a piece of one, in the space of the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearLine {
    pub from: Vec3,
    pub to: Vec3,
    pub kind: Kind,
    /// What is added to the distance, in metres: nothing for a sharp bend, more for a gentle one.
    pub late: f32,
}

/// How much a place is an edge, and how much a hollow, from 0 to 1. Never both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Amounts {
    pub edge: f32,
    pub hollow: f32,
}

/// How far each place of a model is from its edges and from its hollows.
///
/// The triangles are those of each part, surface after surface: see [`Masks::first_face`].
#[derive(Clone, Debug)]
pub struct Masks {
    reach: f32,
    firsts: HashMap<(usize, usize), usize>,
    corners: Vec<[[u8; 2]; 3]>,
    starts: Vec<u32>,
    of_faces: Vec<u32>,
    lines: Vec<NearLine>,
}

impl Masks {
    /// Takes seconds for a large model: away from the window. `still_wanted` is asked all along,
    /// except while the corners are joined, and the work stops when it says no.
    pub fn new(model: &Model, still_wanted: &dyn Fn() -> bool) -> Result<Self, NoMasks> {
        if model.triangle_count() > MOST {
            return Err(NoMasks::TooLarge);
        }
        let mut work = Work {
            looks: 0,
            still_wanted,
        };
        Self::make(model, None, &mut work).map_err(|Stopped| NoMasks::NotWanted)
    }

    /// The same, with a reach of another length in metres: that of a larger model that they are
    /// compared with. The edges and the hollows are found as they are.
    pub fn reaching(
        model: &Model,
        reach: f32,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<Self, NoMasks> {
        if model.triangle_count() > MOST {
            return Err(NoMasks::TooLarge);
        }
        let mut work = Work {
            looks: 0,
            still_wanted,
        };
        Self::make(model, Some(reach), &mut work).map_err(|Stopped| NoMasks::NotWanted)
    }

    fn make(model: &Model, reach: Option<f32>, work: &mut Work) -> Result<Self, Stopped> {
        let mut surfaces = Vec::new();
        let mut firsts = HashMap::new();
        let mut count = 0;
        for (index, part) in model.parts.iter().enumerate() {
            let mesh = part.mesh.map(|mesh| &model.meshes[mesh]);
            for (rank, surface) in mesh.into_iter().flat_map(|mesh| &mesh.surfaces).enumerate() {
                if !surface.triangles.is_empty() {
                    firsts.insert((index, rank), count);
                    count += surface.triangles.len();
                    surfaces.push((surface, part.world));
                }
            }
        }
        work.ask()?;
        let shape = Shape::of(&surfaces);
        work.ask()?;
        let diagonal = diagonal(&shape);
        let reach = reach.map_or(diagonal * f64::from(REACH), f64::from);
        let sides = Sides::new(&shape, work)?;
        let mut lines = sides.lines(&shape, diagonal, work)?;
        meets::meet(&shape, &sides, &mut lines, diagonal, work)?;
        let near = near::near(&shape, &lines, reach, work)?;

        let share = |away: f32| (away / reach as f32 * 255.0).round() as u8;
        let corners = near.corners.iter();
        let mut starts = Vec::with_capacity(count + 1);
        let mut of_faces = Vec::new();
        starts.push(0);
        for list in &near.lines {
            of_faces.extend(list);
            starts.push(of_faces.len() as u32);
        }
        Ok(Self {
            reach: reach as f32,
            firsts,
            corners: corners.map(|face| face.map(|two| two.map(share))).collect(),
            starts,
            of_faces,
            lines: lines.iter().map(|line| line.shown(reach)).collect(),
        })
    }

    /// The rank of the first triangle of a surface of a part. None when it has no triangle.
    pub fn first_face(&self, part: usize, surface: usize) -> Option<usize> {
        self.firsts.get(&(part, surface)).copied()
    }

    /// The farthest distance that is kept, in metres. A fade is not longer.
    pub fn reach(&self) -> f32 {
        self.reach
    }

    /// The length of a fade to begin with, in metres.
    pub fn length(&self) -> f32 {
        self.reach * LENGTH
    }

    /// For each corner of each triangle, how far it is from an edge and from a hollow: 255 is the
    /// reach, or more.
    pub fn corners(&self) -> &[[[u8; 2]; 3]] {
        &self.corners
    }

    /// Where the lines of each triangle begin in [`Self::of_faces`], and the end. Those of a triangle
    /// that has any are used in place of its corners.
    pub fn starts(&self) -> &[u32] {
        &self.starts
    }

    /// The lines of each triangle, one triangle after the other, by their rank in [`Self::lines`].
    pub fn of_faces(&self) -> &[u32] {
        &self.of_faces
    }

    pub fn lines(&self) -> &[NearLine] {
        &self.lines
    }

    /// How far a place of a triangle is from an edge and from a hollow, in metres, the reach at
    /// most. `place` is in the space of the model, and `weights` are those of the corners there.
    pub fn away(&self, face: usize, place: Vec3, weights: [f32; 3]) -> [f32; 2] {
        let own = &self.of_faces[self.starts[face] as usize..self.starts[face + 1] as usize];
        if own.is_empty() {
            let of_kind = |kind: usize| {
                let corners = self.corners[face].iter().zip(weights);
                let sum: f32 = corners.map(|(own, by)| f32::from(own[kind]) * by).sum();
                (sum / 255.0).min(1.0) * self.reach
            };
            return [of_kind(0), of_kind(1)];
        }
        let mut away = [self.reach; 2];
        for &line in own {
            let line = &self.lines[line as usize];
            let along = line.to - line.from;
            let long = along.length_squared().max(f32::MIN_POSITIVE);
            let share = ((place - line.from).dot(along) / long).clamp(0.0, 1.0);
            let own = place.distance(line.from + along * share) + line.late;
            let known = &mut away[line.kind as usize];
            *known = known.min(own);
        }
        away
    }

    /// The masks at a place of a triangle, for a fade of this length in metres.
    pub fn at(&self, face: usize, place: Vec3, weights: [f32; 3], length: f32) -> Amounts {
        amounts(self.away(face, place, weights), length)
    }
}

/// The two masks from the two distances. Each fades evenly, and gives way where the other is as
/// near: an edge that ends in a hollow stops there.
pub fn amounts(away: [f32; 2], length: f32) -> Amounts {
    let [edge, hollow] = away.map(|away| (1.0 - away / length).clamp(0.0, 1.0));
    let more = |own: f32, other: f32| {
        if own > other {
            own * (own - other) / (own * (1.0 - other) + other * (1.0 - own))
        } else {
            0.0
        }
    };
    Amounts {
        edge: more(edge, hollow),
        hollow: more(hollow, edge),
    }
}

/// How much a place looks up, by the direction out of the surface, of length 1.
pub fn from_above(normal: Vec3) -> f32 {
    smooth(0.35, 0.95, normal.y)
}

/// Patches that stay where they are on the model, the same each time. `reach` is the one of the
/// [`Masks`]: the patches follow the size of the model.
pub fn patches(place: Vec3, reach: f32) -> f32 {
    let place = place / (reach * PATCH);
    let mixed = noise(place) * (1.0 - SMALL) + noise(place * SMALLER) * SMALL;
    smooth(0.42, 0.62, mixed)
}

/// The reach of a model, without its masks: for the patches alone.
pub fn reach_of(diagonal: f32) -> f32 {
    diagonal * REACH
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let x = ((x - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A number from 0 to 1 at each whole place, and what is between them.
fn noise(place: Vec3) -> f32 {
    let low = place.floor();
    let part = place - low;
    let part = part * part * (Vec3::splat(3.0) - part * 2.0);
    let low = low.to_array().map(|x| x as i32);
    let row = |y: i32, z: i32| {
        let at = |x: i32| {
            chance(
                [x, y, z]
                    .into_iter()
                    .zip(low)
                    .map(|(a, b)| a.wrapping_add(b)),
            )
        };
        at(0) + (at(1) - at(0)) * part.x
    };
    let square = |z: i32| row(0, z) + (row(1, z) - row(0, z)) * part.y;
    square(0) + (square(1) - square(0)) * part.z
}

/// Whole numbers only: every graphics card finds the same.
fn chance(at: impl Iterator<Item = i32>) -> f32 {
    let by = [1_597_334_673_u32, 3_812_015_801, 2_798_796_415];
    let mixed = at.zip(by).map(|(at, by)| (at as u32).wrapping_mul(by));
    let mut mixed = mixed.fold(0, |all, one| all ^ one);
    for _ in 0..2 {
        mixed = (mixed ^ (mixed >> 16)).wrapping_mul(0x045d_9f3b);
    }
    mixed ^= mixed >> 16;
    (mixed >> 8) as f32 / 16_777_216.0
}

/// An edge or a hollow while the masks are made.
#[derive(Clone, Copy, Debug)]
struct Line {
    ends: Segment,
    kind: Kind,
    /// From 0 to 1.
    strength: f64,
    /// The two faces that meet there.
    faces: [u32; 2],
    /// The side of a face it was found on, or none where two pieces cross.
    side: u32,
}

impl Line {
    /// Added to the distance: a fade of the first length gives the strength on the line itself.
    fn late(&self, reach: f64) -> f64 {
        (1.0 - self.strength) * reach * f64::from(LENGTH)
    }

    fn shown(&self, reach: f64) -> NearLine {
        let [from, to] = self.ends.map(|end| end.as_vec3());
        NearLine {
            from,
            to,
            kind: self.kind,
            late: self.late(reach) as f32,
        }
    }
}

fn strength(turn: f64) -> f64 {
    ((turn - GENTLE) / (FULL - GENTLE)).clamp(0.0, 1.0)
}

fn diagonal(shape: &Shape) -> f64 {
    let points = shape.points.iter();
    let (min, max) = points.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(min, max), point| {
        (min.min(*point), max.max(*point))
    });
    if shape.points.is_empty() {
        return 0.0;
    }
    min.as_dvec3().distance(max.as_dvec3())
}

/// What was looked at, and whether to go on.
struct Work<'a> {
    looks: usize,
    still_wanted: &'a dyn Fn() -> bool,
}

/// The masks are not wanted any more.
struct Stopped;

impl Work<'_> {
    fn look(&mut self) -> Result<(), Stopped> {
        self.looks += 1;
        if self.looks.is_multiple_of(PAUSE) {
            self.ask()
        } else {
            Ok(())
        }
    }

    fn ask(&self) -> Result<(), Stopped> {
        if (self.still_wanted)() {
            Ok(())
        } else {
            Err(Stopped)
        }
    }
}

impl Shape {
    fn triangle(&self, face: usize) -> Option<Triangle> {
        self.corners(face).map(|corners| Triangle {
            corners,
            normal: self.faces[face].normal.as_dvec3(),
        })
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat4;

    use super::*;
    use crate::model::{Mesh, Part, Surface};

    /// Stairs of small squares: `side` along each way, a step every twenty.
    fn stairs(side: u32) -> Surface {
        let mut surface = Surface::default();
        for z in 0..=side {
            for x in 0..=side {
                // Along, up, along…
                let (step, rest) = (z / 40, z % 40);
                let (far, high) = (step * 20 + rest.min(20), step * 20 + rest.max(20) - 20);
                let place = [x, high, far].map(|at| at as f32 / 100.0);
                surface.positions.push(Vec3::from(place));
            }
        }
        for z in 0..side {
            for x in 0..side {
                let a = z * (side + 1) + x;
                let [b, c, d] = [a + side + 1, a + side + 2, a + 1];
                surface.triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
        surface
    }

    /// The work is counted, not timed: the machine of the tests is slow and shared.
    #[test]
    fn the_masks_of_a_million_faces_are_made_in_time() {
        let mut model = Model::default();
        // A small one goes through the large one.
        for (side, place) in [(708, Vec3::ZERO), (60, Vec3::new(2.0, 0.55, 0.5))] {
            let world = Mat4::from_translation(place);
            model.parts.push(Part {
                name: String::new(),
                rank: 1,
                parent: None,
                local: world,
                world,
                mesh: Some(model.meshes.len()),
                volume: None,
            });
            model.meshes.push(Mesh {
                name: String::new(),
                surfaces: vec![stairs(side)],
            });
        }
        let count = model.triangle_count();
        assert!(count > 1_000_000);
        let mut work = Work {
            looks: 0,
            still_wanted: &|| true,
        };
        let Ok(masks) = Masks::make(&model, None, &mut work) else {
            panic!("they are wanted");
        };
        // Twenty to build the tree of the pieces, and some for the rest.
        assert!(work.looks < count * 80, "{} looks", work.looks);
        // Ten bytes for each face, and little more: only what is crossed has lines.
        assert_eq!(masks.corners().len(), count);
        assert!(
            masks.of_faces().len() < count / 10,
            "{}",
            masks.of_faces().len()
        );
        let of_kind = |kind: Kind| {
            masks
                .lines()
                .iter()
                .filter(|line| line.kind == kind)
                .count()
        };
        assert!(of_kind(Kind::Edge) > 10_000 && of_kind(Kind::Hollow) > 10_000);
        let crossed = (0..count).filter(|&face| masks.starts()[face] < masks.starts()[face + 1]);
        assert!(crossed.count() > 0, "the two pieces meet");
    }
}
