//! How far each place of a model is from an edge and from a hollow, in a picture of its own: see
//! `docs/one-picture.md`. Its places are the second set of coordinates, of each face of each part,
//! which lightmaps take too: no two faces of a written mesh share a texel there.
//!
//! # The same bytes
//!
//! The distances are those of the [masks](crate::masks), found by the processor on one thread: a
//! graphics card finds none of them. A place in metres becomes a texel by the rule of
//! [`layout`](crate::layout), the bytes are rounded in one place, and the rectangles come in the order
//! of what they hold, never in the order they were found: the same settings give the same picture, in
//! any order.

use std::fmt;

use glam::Vec2;

use crate::layout::{Asked, LONGEST, NotLaid};
use crate::made_of::MadeOf;
use crate::masks::NoMasks;
use crate::model::Model;
use crate::solids::grouped;

/// The texels by metre that `distances` may ask for, the two included.
pub const DISTANCES: [u32; 2] = [1, 4096];

/// The share of the texels by metre of the model, when `distances` is not said.
const QUARTER: f64 = 0.25;

/// Texels painted for all the settings and their parts, counted before: as many as the largest
/// picture holds. Those of the parts that are the same are painted all the same, to be compared.
const MOST_TEXELS: u64 = LONGEST as u64 * LONGEST as u64;

/// Texels looked at to find which triangle holds them, to cut and to paint. A look is some
/// nanoseconds, by estimate.
const MOST_LOOKS: u64 = 400_000_000;

/// The picture of the distances of the settings of a script, and where each face lies in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Distances {
    pub by_metre: f64,
    /// 255 in the picture, in metres: that of the largest setting.
    pub reach: f32,
    /// Powers of two.
    pub width: u32,
    pub height: u32,
    /// Red the edge, green the hollow, row after row from the top.
    pub texels: Vec<[u8; 2]>,
    /// One for each model, in their order.
    pub settings: Vec<Setting>,
}

/// The meshes of a setting as they are written with their distances.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    /// For each part, the rank of its mesh in `meshes`. None for a part that shows none.
    pub parts: Vec<Option<usize>>,
    pub meshes: Vec<Written>,
}

/// A mesh of the model, for the parts whose distances are the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    /// Its rank in the model.
    pub mesh: usize,
    /// For each surface, for each triangle, where its corners are in the picture, from 0 to 1. None for
    /// a triangle that is in no island.
    pub corners: Vec<Vec<Option<[Vec2; 3]>>>,
}

/// Why there is no picture of the distances.
#[derive(Clone, Debug, PartialEq)]
pub enum NotPainted {
    Laid(NotLaid),
    Masks(NoMasks),
    /// So many texels to paint: more than [`MOST_TEXELS`].
    TooMany(u64),
    /// More than [`MOST_LOOKS`].
    TooLong,
}

impl fmt::Display for NotPainted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Laid(why) => write!(f, "{why}"),
            Self::Masks(NoMasks::TooLarge) => f.write_str("the model is too large for its masks"),
            Self::Masks(NoMasks::NotWanted) => f.write_str("it is not wanted any more"),
            Self::TooMany(count) => write!(
                f,
                "{} texels to paint: {} at most",
                grouped(*count),
                grouped(MOST_TEXELS)
            ),
            Self::TooLong => write!(
                f,
                "its triangles need more than {} looks",
                grouped(MOST_LOOKS)
            ),
        }
    }
}

impl From<NotLaid> for NotPainted {
    fn from(why: NotLaid) -> Self {
        Self::Laid(why)
    }
}

/// The texels by metre of the picture of the distances.
pub fn by_metre(asked: Asked) -> f64 {
    asked
        .distances
        .map_or(f64::from(asked.density) * QUARTER, f64::from)
}

/// The reach of the picture, in metres: that of the largest of the models, whose distances are all
/// kept as far.
pub fn reach(models: &[&Model]) -> f32 {
    todo!("{}", models.len())
}

/// Why one picture is not made for a model, when a file placed with `ka.file` shows a mesh in it:
/// its coordinates are not in metres, and may go over each other. Said in place of the picture, by
/// whatever lays it.
pub fn placed_file(model: &Model, made_of: &MadeOf) -> Option<String> {
    todo!("{} {}", model.parts.len(), made_of.parts.len())
}

impl Distances {
    /// The models are those of the settings that share a picture. Takes seconds for a large model:
    /// away from the window. `still_wanted` is asked all along the masks.
    pub fn of(
        models: &[&Model],
        asked: Asked,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<Self, NotPainted> {
        todo!("{} {asked:?} {}", models.len(), still_wanted())
    }
}
