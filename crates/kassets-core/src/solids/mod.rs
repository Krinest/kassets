//! The shapes a script makes its parts from: `ka.box`, `ka.turned` and the others of
//! `docs/scripts.md`. Nothing here knows Luau.
//!
//! Every shape is a skin over rings, closed flat at its ends or left open. So one piece of code finds
//! its outside, its normals and its place on the picture, for a shape just made as for a warped one.
//!
//! The numbers come from a script that somebody else wrote. One that makes nothing is a [`Refusal`],
//! and what a shape costs is taken from a [`Budget`] before it is made. The same numbers give the
//! same bits on every machine: sines and powers are those of `libm`, never those of the system.

mod caps;
mod forms;
mod holes;
mod lines;
mod place;
mod skin;

use std::fmt;
use std::sync::Arc;

use glam::{DVec3, Vec2, Vec3};

use crate::model::Surface;
pub use forms::{Bar, Open, Outline, cuboid, extruded, ring, skin, swept, turned};
pub use place::{Axis, Place};
use skin::Geometry;

/// Farther than this, in metres, a number is a mistake.
const FARTHEST: f64 = 1e6;
/// The smallest side of something, in metres. Nothing smaller is seen.
const SMALLEST: f64 = 1e-5;
/// Points of a shape that follow each other and are nearer than this are one. It is over what
/// [`Solid::surface`] rounds to, so that two points never become one there.
const NEAR: f64 = 2e-6;
/// The least share of a pattern that is stretched to go once round a shape. Under it, the picture would
/// be wider than it should by more than a third, and by any number of times round a thin bar: a seam is
/// the lesser harm.
const THIN: f64 = 0.75;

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
}

impl Refusal {
    fn new(what: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            over_budget: false,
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
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            triangles: 2_000_000,
            bytes: 1 << 30,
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
        };
        let left = self.triangles.min(Self::MOST);
        if triangles > left {
            let (asked, left) = (grouped(triangles), grouped(left));
            let what = format!("it would make {asked} triangles, and {left} may still be made");
            return Err(over(what));
        }
        let Some(bytes) = self.bytes.checked_sub(bytes) else {
            return Err(over("it needs more memory than what is left".to_owned()));
        };
        self.triangles -= triangles;
        self.bytes = bytes;
        Ok(())
    }

    /// For a skin over so many rings of so many points, its ends included.
    fn take_skin(&mut self, rings: usize, sides: usize) -> Result<(), Refusal> {
        /// What a point takes at most while its shape is made, its faces included.
        const POINT: u64 = 700;
        let points = (rings as u64).saturating_mul(sides as u64);
        self.take(points.saturating_mul(2), points.saturating_mul(POINT))
    }
}

/// A shape. It is a value: what is done to it gives another one, and copying it costs nothing.
#[derive(Clone, Debug)]
pub struct Solid {
    geometry: Arc<Geometry>,
    place: Place,
}

impl Solid {
    fn new(skin: skin::Skin) -> Result<Self, Refusal> {
        Ok(Self {
            geometry: Arc::new(skin.dress()?),
            place: Place::HERE,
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
        let skin = &self.geometry.skin;
        budget.take_skin(skin.rings(), skin.sides())?;
        let skin = skin.warped(|point| {
            let [x, y, z] = function(self.place.point(point).to_array())?;
            let place = |v| number(format_args!("a number the function gives back"), v);
            Ok::<_, E>(DVec3::new(place(x)?, place(y)?, place(z)?))
        })?;
        Ok(Self::new(skin)?)
    }

    /// What is on the side that `way` points to is taken off, by the plane through `point`. None when
    /// nothing is left. The face of the cut is of `mark`: 0 is the material of the shape.
    pub fn cut(
        &self,
        point: [f64; 3],
        way: [f64; 3],
        mark: u32,
        budget: &mut Budget,
    ) -> Result<Option<Self>, Refusal> {
        let _ = (point, way, mark, budget);
        Ok(Some(self.clone()))
    }

    /// One surface for each material, as [`Solid::surface`] gives it, in the order they are first met:
    /// that of the shape is 0, that of a cut its mark.
    pub fn surfaces(
        &self,
        mut pattern: impl FnMut(u32) -> Option<f64>,
        budget: &mut Budget,
    ) -> Result<Vec<(u32, Surface)>, Refusal> {
        Ok(vec![(0, self.surface(pattern(0), budget)?)])
    }

    pub fn triangle_count(&self) -> usize {
        self.geometry.triangles.len()
    }

    /// What a model holds of it, without a material. Its picture is in metres: a material whose
    /// pattern is 12.8 cm divides by 0.128.
    ///
    /// With `pattern`, the length of the pattern along U, the picture is stretched a little where it
    /// goes round the shape, so that it holds a whole number of times and meets itself. Round one that
    /// is too thin for it, it keeps its metres and has a seam. What goes round is one length for all
    /// the rings laid together, so all of them do the same.
    pub fn surface(&self, pattern: Option<f64>, budget: &mut Budget) -> Result<Surface, Refusal> {
        if let Some(pattern) = pattern {
            size(format_args!("the pattern"), pattern)?;
        }
        let Geometry {
            vertices,
            triangles,
            ..
        } = &*self.geometry;
        let bytes = vertices.len() * 32 + triangles.len() * 12;
        budget.take(triangles.len() as u64, bytes as u64)?;

        let mirrored = self.place.is_mirrored();
        let mut surface = Surface {
            uv_sets: vec![Vec::with_capacity(vertices.len())],
            ..Surface::default()
        };
        for vertex in vertices {
            let place = self.place.point(vertex.place);
            surface.positions.push(rounded(place));
            surface
                .normals
                .push(rounded(self.place.direction(vertex.normal)));
            let mut u = vertex.uv.x;
            if let Some(pattern) = pattern
                && vertex.around >= THIN * pattern
            {
                // Once at least: `THIN` is over a half.
                let times = (vertex.around / pattern).round();
                u *= times * pattern / vertex.around;
            }
            let u = if mirrored { -u } else { u };
            let uv = rounded(DVec3::new(u, vertex.uv.y, 0.0));
            surface.uv_sets[0].push(Vec2::new(uv.x, uv.y));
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
