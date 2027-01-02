//! The shapes a script makes its parts from: `ka.box`, `ka.turned` and the others of
//! `docs/scripts.md`. Nothing here knows Luau.
//!
//! Every shape is a skin over rings, closed flat at its ends or left open. So one piece of code finds
//! its outside, its normals and its place on the picture, for a shape just made as for a warped one.
//! What is left of a cut is plain triangles, which keep what the skin gave them, and so is a shape
//! that a sign is laid on.
//!
//! The numbers come from a script that somebody else wrote. One that makes nothing is a [`Refusal`],
//! and what a shape costs is taken from a [`Budget`] before it is made. The same numbers give the
//! same bits on every machine: sines and powers are those of `libm`, never those of the system.

mod broken;
mod caps;
mod forms;
mod holes;
mod laid;
mod lines;
mod mesh;
mod place;
mod rope;
mod sign;
mod skin;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use glam::{DVec2, DVec3, Vec2, Vec3};
use laid::Laid;
use mesh::{Cut, ON};

use crate::model::Surface;
use crate::shape::Groups;
pub use broken::several::{Bit, BrokenPart, Inside, PartPiece, naming};
pub use broken::{
    Broken, Contact, Form, Piece, Pieces, Rested, Resting, Touch, Unrested, rests,
    too_many_at_one_place,
};
pub(crate) use broken::{MOST_CELLS, Sources, seed_of};
pub use forms::{Bar, Open, Outline, cuboid, extruded, flipped_skin, ring, skin, swept, turned};
pub use place::{Axis, Place};
pub use rope::{Asked as RopeAsked, Rope, rope};
use sign::Frame;
use skin::{Geometry, Source};

/// Farther than this, in metres, a number is a mistake.
pub const FARTHEST: f64 = 1e6;
/// The smallest side of something, in metres. Nothing smaller is seen.
const SMALLEST: f64 = 1e-5;
/// Points of a shape that follow each other and are nearer than this are one. It is over what
/// [`Solid::surface`] rounds to, so that two points never become one there.
const NEAR: f64 = 2e-6;
/// The least share of a pattern that is stretched to go once round a shape. Under it, the picture would
/// be wider than it should by more than a third, and by any number of times round a thin bar: a seam is
/// the lesser harm.
const THIN: f64 = 0.75;
/// The mark of the faces of the first sign of a shape: those of the others follow. Those of its cuts
/// are under it.
pub const SIGNS: u32 = 1 << 30;

/// Which sign of its shape a face of this mark is, from 0. None for one that is no sign.
pub fn sign_of(mark: u32) -> Option<usize> {
    mark.checked_sub(SIGNS).map(|sign| sign as usize)
}

/// How fine the round shapes are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Fine,
    Light,
}

impl Detail {
    /// How far from the true curve a flat face may be, in metres.
    fn tolerance(self) -> f64 {
        match self {
            Self::Fine => 0.000_25,
            Self::Light => 0.001,
        }
    }
}

/// Why a shape is not made: a plain sentence, that says which number is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub what: String,
    /// It could be made, and asks for more than what is left of the [`Budget`].
    pub over_budget: bool,
    /// The shapes of a part that `what` names, by their ranks from 0: a window shows them, where a sentence
    /// only says their places.
    pub shapes: Vec<u32>,
}

impl Refusal {
    fn new(what: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            over_budget: false,
            shapes: Vec::new(),
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.what)
    }
}

impl std::error::Error for Refusal {}

/// What is left for the shapes of a run. A shape that is thrown away does not give it back: the work
/// was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Budget {
    pub triangles: u64,
    pub bytes: u64,
    /// The looks that the pieces of parts of several shapes may take to be settled with each other. No shape takes any
    /// to be made.
    pub looks: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            triangles: 2_000_000,
            bytes: 1 << 30,
            looks: 2_000_000_000,
        }
    }
}

impl Budget {
    /// Their corners are numbered with 32 bits, whatever is allowed.
    const MOST: u64 = 300_000_000;

    /// Takes both or nothing.
    fn take(&mut self, triangles: u64, bytes: u64) -> Result<(), Refusal> {
        let over = |what| Refusal {
            what,
            over_budget: true,
            shapes: Vec::new(),
        };
        let left = self.triangles.min(Self::MOST);
        if triangles > left {
            let (asked, left) = (grouped(triangles), grouped(left));
            let what = format!("it would make {asked} triangles, and {left} may still be made");
            return Err(over(what));
        }
        let Some(bytes_left) = self.bytes.checked_sub(bytes) else {
            return Err(over("it needs more memory than what is left".to_owned()));
        };
        let is_pooled = POOL.with_borrow_mut(|pool| {
            pool.as_mut().is_none_or(|(pool, from)| {
                let is_taken = pool.take(triangles, bytes);
                match is_taken {
                    true => {
                        from.taken[0] += triangles;
                        from.taken[1] += bytes;
                    }
                    false => from.is_short = true,
                }
                is_taken
            })
        });
        if !is_pooled {
            return Err(over(
                "the others that are made at once took what is left".to_owned(),
            ));
        }
        self.triangles -= triangles;
        self.bytes = bytes_left;
        Ok(())
    }

    /// For a skin over so many rings of so many points, its ends included.
    fn take_skin(&mut self, rings: usize, sides: usize) -> Result<(), Refusal> {
        /// What a point takes at most while its shape is made, its faces included.
        const POINT: u64 = 700;
        let points = (rings as u64).saturating_mul(sides as u64);
        self.take(points.saturating_mul(2), points.saturating_mul(POINT))
    }

    /// For plain triangles, as many as these, cut or moved.
    fn take_faces(&mut self, faces: usize) -> Result<(), Refusal> {
        /// What a face takes at most while it is cut, what closes the cut included.
        const FACE: u64 = 400;
        let faces = faces as u64;
        self.take(faces, faces.saturating_mul(FACE))
    }

    /// Takes what something took when it was made before, for one that is not made again: from the pool too,
    /// as making it would. False, and nothing taken, when it is not left: making it would be refused.
    pub(crate) fn take_again(&mut self, taken: &Budget) -> bool {
        if taken.looks > self.looks || self.take(taken.triangles, taken.bytes).is_err() {
            return false;
        }
        self.looks -= taken.looks;
        true
    }
}

/// What several budgets spent at once on several threads may take together, of the triangles and of the bytes: see
/// [`pooled`].
#[derive(Debug)]
pub struct Pool(Mutex<[u64; 2]>);

impl Pool {
    pub fn new(budget: &Budget) -> Self {
        Self(Mutex::new([budget.triangles, budget.bytes]))
    }

    fn lock(&self) -> MutexGuard<'_, [u64; 2]> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The triangles that are left.
    pub fn triangles(&self) -> u64 {
        self.lock()[0]
    }

    /// Gives back what [`pooled`] said was taken.
    pub fn give(&self, [triangles, bytes]: [u64; 2]) {
        let mut left = self.lock();
        left[0] += triangles;
        left[1] += bytes;
    }

    /// Takes both or nothing.
    fn take(&self, triangles: u64, bytes: u64) -> bool {
        let mut left = self.lock();
        let is_left = triangles <= left[0] && bytes <= left[1];
        if is_left {
            left[0] -= triangles;
            left[1] -= bytes;
        }
        is_left
    }
}

/// What a work took from a pool: see [`pooled`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FromPool {
    /// The triangles and the bytes.
    pub taken: [u64; 2],
    /// The pool had not enough, once at least: a refusal may then come of what the others took, and not of the
    /// budget alone.
    pub is_short: bool,
}

thread_local! {
    /// The pool that what a budget gives on this thread is taken from too, while [`pooled`] runs, and what was.
    static POOL: RefCell<Option<(Arc<Pool>, FromPool)>> = const { RefCell::new(None) };
}

/// Does `work` with what any budget gives on this thread taken from `pool` too, and gives what was taken from it:
/// a budget refuses, as past its end, once the pool has not enough. A budget goes down through every shape that
/// is made: the pool goes along with it without a change to each of them.
pub fn pooled<T>(pool: &Arc<Pool>, work: impl FnOnce() -> T) -> (T, FromPool) {
    /// What this thread had before, put back after a panic too.
    struct Before(Option<(Arc<Pool>, FromPool)>);
    impl Drop for Before {
        fn drop(&mut self) {
            POOL.set(self.0.take());
        }
    }
    let before = Before(POOL.replace(Some((Arc::clone(pool), FromPool::default()))));
    let done = work();
    let from = POOL.with_borrow(|pool| {
        pool.as_ref()
            .map_or_else(FromPool::default, |(_, from)| *from)
    });
    drop(before);
    (done, from)
}

/// A shape. It is a value: what is done to it gives another one, and copying it costs nothing.
#[derive(Clone, Debug)]
pub struct Solid {
    geometry: Arc<Geometry>,
    place: Place,
    made: Made,
}

/// What is known of how a shape was made, that its triangles do not say.
#[derive(Clone, Debug, Default)]
struct Made {
    /// It is a `turned` of that many sides: its axis is its own Y.
    turned: Option<usize>,
    /// A function moved its points: a sign would no longer lie on its picture as an image does.
    is_bent: bool,
    /// Where each of its signs lies on its picture, by their numbers.
    signs: Arc<[Frame]>,
    /// Where the pattern starts and how it is turned, once that was asked.
    laid: Option<Arc<Laid>>,
    /// The line of the rope that it is.
    rope: Option<Arc<rope::Line>>,
}

/// What [`Solid::sign`] is asked, where the shape is now.
#[derive(Clone, Copy, Debug)]
pub struct Sign {
    pub point: [f64; 3],
    /// Where it is seen from.
    pub way: [f64; 3],
    /// Its width and its height, in metres.
    pub size: [f64; 2],
    /// In degrees, the other way to a clock as it is seen.
    pub turn: f64,
}

/// What tells the surfaces of a shape from those of any other: see [`Solid::told`].
///
/// It holds the block of memory of the geometry, and not what the shape has there: as long as it is there,
/// no other geometry takes that address, even once the shape has left.
#[derive(Clone, Debug)]
pub struct Told {
    geometry: Weak<Geometry>,
    place: [u64; 12],
}

impl Told {
    /// What one holds at most, in bytes, once the shape has left.
    pub const WEIGHT: usize = size_of::<Self>() + size_of::<Geometry>();
}

impl PartialEq for Told {
    fn eq(&self, other: &Self) -> bool {
        self.geometry.ptr_eq(&other.geometry) && self.place == other.place
    }
}

impl Eq for Told {}

impl Hash for Told {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.geometry.as_ptr().hash(state);
        self.place.hash(state);
    }
}

impl Solid {
    fn new(skin: skin::Skin) -> Result<Self, Refusal> {
        Ok(Self {
            geometry: Arc::new(skin.dress()?),
            place: Place::HERE,
            made: Made::default(),
        })
    }

    pub fn moved(&self, by: [f64; 3]) -> Result<Self, Refusal> {
        Ok(self.at(self.place.moved(by)?))
    }

    /// Around the axis of that name, by the right hand.
    pub fn turned(&self, axis: Axis, degrees: f64) -> Result<Self, Refusal> {
        Ok(self.at(self.place.turned(axis, degrees)?))
    }

    /// As in a mirror that stands at the origin, across the axis. Its outside stays outside, and its
    /// picture is not reversed.
    pub fn mirrored(&self, axis: Axis) -> Self {
        self.at(self.place.mirrored(axis))
    }

    fn at(&self, place: Place) -> Self {
        Self {
            geometry: Arc::clone(&self.geometry),
            place,
            made: self.made.clone(),
        }
    }

    /// Each point goes where the function says, from where the shape is now. The outside, the normals
    /// and the place on the picture are found again. What the function fails with stops it, and is
    /// given back.
    pub fn warped<E: From<Refusal>>(
        &self,
        budget: &mut Budget,
        mut function: impl FnMut([f64; 3]) -> Result<[f64; 3], E>,
    ) -> Result<Self, E> {
        let mut moved = |point| {
            let [x, y, z] = function(self.place.point(point).to_array())?;
            let place = |v| number(format_args!("a number the function gives back"), v);
            Ok::<_, E>(DVec3::new(place(x)?, place(y)?, place(z)?))
        };
        let made = Made {
            is_bent: true,
            ..self.made.clone()
        };
        match &self.geometry.source {
            Source::Skin(skin) => {
                budget.take_skin(skin.rings(), skin.sides())?;
                let warped = skin.warped(&mut moved)?;
                let mut solid = Self {
                    made,
                    ..Self::new(warped)?
                };
                // The picture is laid again: so is the pattern on it, from where the function moves its start.
                if let Some(laid) = &self.made.laid {
                    let at = laid.at.map(&mut moved).transpose()?;
                    let mirrors = match &solid.geometry.source {
                        Source::Skin(after) => after.mirrors(skin),
                        Source::Mesh(_) => false,
                    };
                    solid.made.laid = Some(Arc::new(laid.again(at, mirrors, &solid.geometry)));
                }
                Ok(solid)
            }
            Source::Mesh(mesh) => {
                budget.take_faces(mesh.faces())?;
                let (mesh, mirrors) = mesh.warped(&mut moved)?;
                // Each point keeps its place on the picture, and the pattern its start: where that is asked
                // is only for the cuts that follow.
                let laid = match &self.made.laid {
                    Some(laid) => {
                        let at = laid.at.map(&mut moved).transpose()?;
                        Some(Arc::new(laid.moved(at, mirrors)))
                    }
                    None => None,
                };
                let signs = made
                    .signs
                    .iter()
                    .map(|frame| if mirrors { frame.turned_back() } else { *frame });
                Ok(Self {
                    geometry: Arc::new(mesh.dress()),
                    place: Place::HERE,
                    made: Made {
                        signs: signs.collect(),
                        laid,
                        ..made
                    },
                })
            }
        }
    }

    /// The same shape, its picture moved and turned: on each piece of it, the pattern of a material starts at
    /// the place that is the nearest to `at`, where the shape is now, or at `at` itself when it is out of the
    /// piece and a flat face goes on to it. It is turned around there by `turn` degrees, the other way to a
    /// clock as it is seen. Without `at`, it starts where the shape starts it. It takes the place of what was
    /// asked before.
    pub fn laid(
        &self,
        at: Option<[f64; 3]>,
        turn: f64,
        budget: &mut Budget,
    ) -> Result<Self, Refusal> {
        /// What the start of a piece takes at most.
        const START: u64 = 192;
        let at = match at {
            Some([x, y, z]) => {
                let place = |v| number(format_args!("a number of \"at\""), v);
                let at = DVec3::new(place(x)?, place(y)?, place(z)?);
                // A piece has a triangle at least.
                budget.take(0, self.geometry.triangles.len() as u64 * START)?;
                Some(self.place.point_back(at))
            }
            None => None,
        };
        let (sin, cos) = place::sin_cos(number(format_args!("the turn"), turn)?);
        // The picture is not reversed in a mirror: there, it is the shape that sees it the other way.
        let sin = if self.place.is_mirrored() { -sin } else { sin };
        Ok(Self {
            geometry: Arc::clone(&self.geometry),
            place: self.place,
            made: Made {
                laid: Some(Arc::new(Laid::new(at, (sin, cos), &self.geometry))),
                ..self.made.clone()
            },
        })
    }

    /// What is on the side that `way` points to is taken off, by the plane through `point`, both where
    /// the shape is now. None when nothing is left. A closed shape is closed again there by flat faces
    /// of `mark`, 0 being the material of the shape; an open one is left open.
    pub fn cut(
        &self,
        point: [f64; 3],
        way: [f64; 3],
        mark: u32,
        budget: &mut Budget,
    ) -> Result<Option<Self>, Refusal> {
        let [x, y, z] = point;
        let at = |v| number(format_args!("a number of the point"), v);
        let point = DVec3::new(at(x)?, at(y)?, at(z)?);
        let [x, y, z] = way;
        let along = |v| number(format_args!("a number of the way"), v);
        let way = DVec3::new(along(x)?, along(y)?, along(z)?);
        let Some(way) = way.try_normalize() else {
            return Err(Refusal::new(
                "the way goes nowhere: its three numbers are 0",
            ));
        };
        budget.take_faces(self.geometry.triangles.len())?;
        // Where its points are: its place stays as it is.
        let (point, way) = (self.place.point_back(point), self.place.direction_back(way));
        let made = match &self.geometry.source {
            Source::Skin(skin) => {
                // Most cuts by chance take nothing, or all: their faces are not needed to know it.
                let vertices = &self.geometry.vertices;
                let sides = || {
                    vertices
                        .iter()
                        .map(|vertex| (vertex.place - point).dot(way))
                };
                if sides().all(|side| side < ON) {
                    return Ok(Some(self.clone()));
                }
                if sides().all(|side| side >= ON) {
                    return Ok(None);
                }
                skin.faces()?.cut(point, way, mark)?
            }
            Source::Mesh(mesh) => mesh.cut(point, way, mark)?,
        };
        Ok(match made {
            Cut::Nothing => Some(self.clone()),
            Cut::All => None,
            Cut::Made(mesh) => {
                let geometry = Arc::new(mesh.dress());
                let laid = self.made.laid.as_ref();
                let laid = laid.map(|laid| Arc::new(laid.completed(&geometry)));
                Some(Self {
                    geometry,
                    place: self.place,
                    made: Made {
                        laid,
                        ..self.made.clone()
                    },
                })
            }
        })
    }

    /// An image of `size` laid at a place of the shape, as [`Sign`] says, where the shape is now: its
    /// outline is cut in the faces, which are of the mark [`SIGNS`] and its number inside it. Refused
    /// when it is not on one piece of the picture of the shape, and on a shape that was bent: the
    /// sign first, then the bend.
    pub fn sign(&self, sign: Sign, budget: &mut Budget) -> Result<Self, Refusal> {
        if self.made.is_bent {
            return Err(Refusal::new(
                "the shape was bent already: lay the sign first, then :warp",
            ));
        }
        let [x, y, z] = sign.point;
        let at = |v| number(format_args!("a number of the point"), v);
        let point = DVec3::new(at(x)?, at(y)?, at(z)?);
        let [x, y, z] = sign.way;
        let along = |v| number(format_args!("a number of the way"), v);
        let way = DVec3::new(along(x)?, along(y)?, along(z)?);
        let Some(way) = way.try_normalize() else {
            return Err(Refusal::new(
                "the way goes nowhere: its three numbers are 0",
            ));
        };
        let [width, height] = sign.size;
        let size = DVec2::new(
            size(format_args!("the width"), width)?,
            size(format_args!("the height"), height)?,
        );
        let turn = number(format_args!("the turn"), sign.turn)?;
        let count = self.made.signs.len();
        let mark = u32::try_from(count)
            .ok()
            .and_then(|count| SIGNS.checked_add(count))
            .ok_or_else(|| Refusal::new("the shape has too many signs"))?;
        budget.take_faces(self.geometry.triangles.len())?;
        let faced;
        let mesh = match &self.geometry.source {
            Source::Skin(skin) => {
                faced = skin.faces()?;
                &faced
            }
            Source::Mesh(mesh) => mesh,
        };
        let place = &self.place;
        // Its top goes along the axis of a turned shape, or towards +Y, or towards -Z on a face that
        // looks up or down: in the world, as the shape is now.
        let mut ups = Vec::with_capacity(3);
        if self.made.turned.is_some() {
            ups.push(DVec3::Y);
        }
        ups.extend([DVec3::Y, DVec3::NEG_Z].map(|way| place.direction_back(way)));
        let asked = sign::Asked {
            point: place.point_back(point),
            way: place.direction_back(way),
            size,
            turn: place::sin_cos(turn),
            ups,
            mirrored: place.is_mirrored(),
            turned: self.made.turned,
            mark,
        };
        let (mesh, frame) = sign::lay(mesh, &asked, budget)?;
        let signs = self.made.signs.iter().copied().chain([frame]);
        Ok(Self {
            geometry: Arc::new(mesh.dress()),
            place: self.place,
            made: Made {
                signs: signs.collect(),
                ..self.made.clone()
            },
        })
    }

    /// The mark of the faces that a face of this mark lies on: that of the faces under a sign, and
    /// itself for another one.
    pub fn under(&self, mark: u32) -> u32 {
        let frame = sign_of(mark).and_then(|sign| self.made.signs.get(sign));
        frame.map_or(mark, |frame| frame.under)
    }

    /// The same shape with points enough for [`Solid::warped`] to bend it: no side of a triangle is
    /// longer than `length`, in metres. It moves nothing, and is plain triangles, as what is left of a
    /// cut. How many it makes is taken from the budget before anything is made.
    pub fn divided(&self, length: f64, budget: &mut Budget) -> Result<Self, Refusal> {
        let length = size(format_args!("the length"), length)?;
        let left = budget.triangles.min(Budget::MOST);
        let over = |least: u64| {
            let (least, left) = (grouped(least), grouped(left));
            Refusal {
                what: format!(
                    "it would make {least} triangles at least, and {left} may still be made"
                ),
                over_budget: true,
                shapes: Vec::new(),
            }
        };
        // It makes as many as it has at least: known before its faces are made.
        let has = self.geometry.triangles.len() as u64;
        if has > left {
            return Err(over(has));
        }
        let faced;
        let mesh = match &self.geometry.source {
            Source::Skin(skin) => {
                faced = skin.faces()?;
                &faced
            }
            Source::Mesh(mesh) => mesh,
        };
        // Far over what is left, it is refused at once, before each row of each face is counted.
        let least = mesh.divided_least(length);
        if least > left {
            return Err(over(least));
        }
        let count = mesh.divided_count(length);
        budget.take_faces(usize::try_from(count).unwrap_or(usize::MAX))?;
        Ok(Self {
            geometry: Arc::new(mesh.divided(length).dress()),
            place: self.place,
            made: self.made.clone(),
        })
    }

    /// One surface for each material, as [`Solid::surface`] gives it, in the order they are first met:
    /// that of the shape is 0, that of a cut its mark, that of a sign its mark too. A sign is laid in
    /// metres as what it lies on, and has a second set of coordinates: its image, from 0 to 1.
    pub fn surfaces(
        &self,
        mut pattern: impl FnMut(u32) -> Option<f64>,
        budget: &mut Budget,
    ) -> Result<Vec<(u32, Surface)>, Refusal> {
        if self.geometry.marks.is_empty() {
            return Ok(vec![(0, self.surface_of(pattern(0), None, budget)?)]);
        }
        let surface = |mark| -> Result<(u32, Surface), Refusal> {
            let pattern = pattern(self.under(mark));
            Ok((mark, self.surface_of(pattern, Some(mark), budget)?))
        };
        self.marks().into_iter().map(surface).collect()
    }

    /// Those of its faces, in the order they are first met: 0 for the shape, then those of its cuts.
    pub fn marks(&self) -> Vec<u32> {
        let mut met: Vec<u32> = Vec::new();
        for &mark in &self.geometry.marks {
            if !met.contains(&mark) {
                met.push(mark);
            }
        }
        if met.is_empty() {
            met.push(0);
        }
        met
    }

    /// Whether the outside that was found is sure: not on a skin left open that goes through the flat
    /// piece that closes it, and whose side nobody said.
    pub fn is_side_sure(&self) -> bool {
        match &self.geometry.source {
            Source::Skin(skin) => skin.is_side_sure(),
            Source::Mesh(_) => true,
        }
    }

    /// Whether it has a hole that nothing closes, and so no inside. A sign makes none: it is cut in the faces.
    pub fn is_open(&self) -> bool {
        match &self.geometry.source {
            Source::Skin(skin) => skin.is_open(),
            Source::Mesh(mesh) => mesh.is_open,
        }
    }

    /// Two that are told alike have the same [`Solid::surfaces`] with the same pattern, to the last bit. None
    /// for a shape that was cut, signed, divided or bent, whose geometry nothing else has, and for one whose
    /// pattern was laid.
    pub fn told(&self) -> Option<Told> {
        let is_as_made = matches!(self.geometry.source, Source::Skin(_))
            && !self.made.is_bent
            && self.made.laid.is_none();
        is_as_made.then(|| Told {
            geometry: Arc::downgrade(&self.geometry),
            place: self.place.bits(),
        })
    }

    pub fn triangle_count(&self) -> usize {
        self.geometry.triangles.len()
    }

    /// The box around it, as [`Self::surface`] places it: its lowest corner, then its highest. None for one
    /// without a point.
    pub fn placed_box(&self) -> Option<[Vec3; 2]> {
        let places = self.geometry.vertices.iter();
        let places = places.map(|vertex| rounded(self.place.point(vertex.place)));
        places.fold(None, |ends, at| match ends {
            None => Some([at, at]),
            Some([low, high]) => Some([low.min(at), high.max(at)]),
        })
    }

    /// Whether [`Self::broken`] would leave it in one piece, whatever the number of chance: its box is one square
    /// of the grid, and all its faces hold together. It breaks nothing. One that stays whole for another reason,
    /// as a hollow ball, is only known once it is broken.
    pub fn stays_whole(&self, pieces: impl Into<Pieces>) -> bool {
        let pieces = pieces.into();
        let Geometry {
            vertices,
            triangles,
            ..
        } = &*self.geometry;
        let places = || vertices.iter().map(|vertex| vertex.place);
        let ends = places().reduce(DVec3::max).zip(places().reduce(DVec3::min));
        // As the grid counts them.
        let is_one = |(high, low): (DVec3, DVec3)| pieces.squares(high - low).max_element() <= 1.0;
        if !ends.is_some_and(is_one) {
            return false;
        }
        // A place has a vertex for each of the faces that meet there.
        let mut known: HashMap<[u64; 3], u32> = HashMap::new();
        let mut groups = Groups::new(vertices.len());
        for (at, place) in (0_u32..).zip(places()) {
            // -0 is 0.
            let place = place.to_array().map(|number| (number + 0.0).to_bits());
            groups.join(*known.entry(place).or_insert(at), at, false);
        }
        for &[a, b, c] in triangles {
            groups.join(a, b, false);
            groups.join(b, c, false);
        }
        let mut firsts = triangles.iter().map(|corners| groups.root(corners[0]).0);
        let first = firsts.next();
        firsts.all(|it| Some(it) == first)
    }

    /// What a model holds of it, without a material. Its picture is in metres: a material whose
    /// pattern is 12.8 cm divides by 0.128.
    ///
    /// With `pattern`, the length of the pattern along U, the picture is stretched a little where it
    /// goes round the shape, so that it holds a whole number of times and meets itself. Round one that
    /// is too thin for it, it keeps its metres and has a seam. What goes round is one length for all
    /// the rings laid together, so all of them do the same. With a flat face, what is [laid](Self::laid) at a
    /// place keeps its metres too: from one shape to the next, the pattern goes on.
    pub fn surface(&self, pattern: Option<f64>, budget: &mut Budget) -> Result<Surface, Refusal> {
        self.surface_of(pattern, None, budget)
    }

    /// That of the triangles of a mark, or of all of them.
    fn surface_of(
        &self,
        pattern: Option<f64>,
        mark: Option<u32>,
        budget: &mut Budget,
    ) -> Result<Surface, Refusal> {
        if let Some(pattern) = pattern {
            size(format_args!("the pattern"), pattern)?;
        }
        let Geometry {
            vertices,
            triangles,
            marks,
            ..
        } = &*self.geometry;
        let (vertices, triangles) = match mark {
            None => (Cow::Borrowed(&vertices[..]), Cow::Borrowed(&triangles[..])),
            Some(mark) => {
                let chosen = triangles.iter().zip(marks);
                let chosen = chosen
                    .filter(|&(_, &its)| its == mark)
                    .map(|(triangle, _)| *triangle);
                let chosen: Vec<[u32; 3]> = chosen.collect();
                let mut at = vec![u32::MAX; vertices.len()];
                for &corner in chosen.iter().flatten() {
                    at[corner as usize] = 0;
                }
                let mut kept = Vec::new();
                for (index, vertex) in vertices.iter().enumerate() {
                    if at[index] == 0 {
                        at[index] = kept.len() as u32;
                        kept.push(*vertex);
                    }
                }
                let chosen = chosen
                    .into_iter()
                    .map(|triangle| triangle.map(|corner| at[corner as usize]));
                (Cow::Owned(kept), Cow::Owned(chosen.collect()))
            }
        };
        let laid = self.made.laid.as_ref();
        let ((vertices, triangles), steps) = match laid {
            Some(laid) => laid.unrolled((vertices, triangles)),
            None => ((vertices, triangles), Vec::new()),
        };
        let frame = mark.and_then(sign_of);
        let frame = frame.and_then(|sign| self.made.signs.get(sign));
        let bytes = vertices.len() * (32 + 8 * usize::from(frame.is_some())) + triangles.len() * 12;
        budget.take(triangles.len() as u64, bytes as u64)?;

        let mirrored = self.place.is_mirrored();
        let sets = 1 + usize::from(frame.is_some());
        let mut surface = Surface {
            positions: Vec::with_capacity(vertices.len()),
            normals: Vec::with_capacity(vertices.len()),
            uv_sets: vec![Vec::with_capacity(vertices.len()); sets],
            ..Surface::default()
        };
        for (index, vertex) in vertices.iter().enumerate() {
            let place = self.place.point(vertex.place);
            surface.positions.push(rounded(place));
            surface
                .normals
                .push(rounded(self.place.direction(vertex.normal)));
            let start = laid.map_or(DVec2::ZERO, |laid| laid.start(vertex.piece));
            let mut at = vertex.uv - start;
            at.x += steps.get(index).copied().unwrap_or(0.0);
            if let Some(pattern) = pattern
                && vertex.around >= THIN * pattern
                && !laid.is_some_and(|laid| laid.keeps_metres(vertex.piece))
            {
                // Once at least: `THIN` is over a half.
                let times = (vertex.around / pattern).round();
                at.x *= times * pattern / vertex.around;
            }
            let at = laid.map_or(at, |laid| laid.turned(at));
            let u = if mirrored { -at.x } else { at.x };
            let uv = rounded(DVec3::new(u, at.y, 0.0));
            surface.uv_sets[0].push(Vec2::new(uv.x, uv.y));
            if let Some(frame) = frame {
                let image = frame.image(vertex.uv, mirrored);
                let image = rounded(image.extend(0.0));
                surface.uv_sets[1].push(Vec2::new(image.x, image.y));
            }
        }
        let turned = |&[a, b, c]: &[u32; 3]| if mirrored { [a, c, b] } else { [a, b, c] };
        surface.triangles = triangles.iter().map(turned).collect();
        Ok(surface)
    }
}

/// To a thousandth of a millimetre. It hides the last bits of a number that the script computed with
/// the functions of the system.
fn rounded(v: DVec3) -> Vec3 {
    // Adding 0 makes -0 a 0.
    ((v * 1e6).round() / 1e6 + 0.0).as_vec3()
}

/// A number as it is said in a sentence.
struct Said(f64);

impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0;
        if v == 0.0 || (1e-4..1e7).contains(&v.abs()) {
            write!(f, "{}", (v * 1e6).round() / 1e6)
        } else {
            write!(f, "{v:e}")
        }
    }
}

/// `10,000,000`.
pub fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Any number that may be a place or an angle.
fn number(what: fmt::Arguments<'_>, v: f64) -> Result<f64, Refusal> {
    if v.is_nan() {
        Err(Refusal::new(format!("{what} is not a number")))
    } else if v.is_infinite() {
        Err(Refusal::new(format!("{what} is infinite")))
    } else if v.abs() > FARTHEST {
        let (v, most) = (Said(v), grouped(FARTHEST as u64));
        Err(Refusal::new(format!("{what} is {v}: {most} at most")))
    } else {
        Ok(v)
    }
}

/// The side of something that is seen.
fn size(what: fmt::Arguments<'_>, v: f64) -> Result<f64, Refusal> {
    let v = number(what, v)?;
    if v <= 0.0 {
        let v = Said(v);
        Err(Refusal::new(format!(
            "{what} is {v}: more than 0 is asked for"
        )))
    } else if v < SMALLEST {
        let v = Said(v);
        Err(Refusal::new(format!(
            "{what} is {v}: under a hundredth of a millimetre nothing is seen"
        )))
    } else {
        Ok(v)
    }
}

/// A radius, or something else that may be 0.
fn not_negative(what: fmt::Arguments<'_>, v: f64) -> Result<f64, Refusal> {
    let v = number(what, v)?;
    if v < 0.0 {
        let v = Said(v);
        return Err(Refusal::new(format!("{what} is {v}: it is never under 0")));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::skin::FACES_MADE;
    use super::*;

    #[test]
    fn the_budget_is_taken_before_the_faces_of_a_shape_are_made() {
        let line = [
            [0.0, 0.0, 0.0],
            [0.2, 0.0, 0.0],
            [0.2, 0.4, 0.0],
            [0.0, 0.4, 0.0],
        ];
        let shape = turned(&line, None, Detail::Fine, &mut Budget::default()).unwrap();
        let small = || Budget {
            triangles: 10,
            ..Budget::default()
        };
        let before = FACES_MADE.with(std::cell::Cell::get);

        let asked = Sign {
            point: [0.0, 0.2, 0.2],
            way: [0.0, 0.0, 1.0],
            size: [0.1, 0.1],
            turn: 0.0,
        };
        let mut budget = small();
        assert!(shape.sign(asked, &mut budget).unwrap_err().over_budget);
        let mut budget = small();
        assert!(shape.divided(0.5, &mut budget).unwrap_err().over_budget);
        assert_eq!(budget, small(), "nothing is taken");
        assert_eq!(FACES_MADE.with(std::cell::Cell::get), before);

        // Laid, they are made.
        let laid = shape.sign(asked, &mut Budget::default());
        assert!(laid.is_ok());
        assert!(FACES_MADE.with(std::cell::Cell::get) > before);
    }

    /// Each shape leaves before the next one is made, which would then be given its address.
    #[test]
    fn a_shape_that_left_is_never_taken_for_another() {
        let mut known: Vec<Told> = Vec::new();
        for width in 1..100 {
            let size = [f64::from(width), 1.0, 1.0];
            let shape = cuboid(size, 0.0, Detail::Fine, &mut Budget::default()).unwrap();
            let told = shape.told().unwrap();
            assert_eq!(shape.clone().told().as_ref(), Some(&told));
            assert!(!known.contains(&told), "{width}");
            known.push(told);
        }
    }
}
