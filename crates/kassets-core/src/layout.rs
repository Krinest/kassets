//! The islands of a model that a script made, and where they lie in one picture: see
//! `docs/one-picture.md`. Nothing is painted here.
//!
//! # Whole texels
//!
//! A place in metres becomes a texel in [`texel`] alone: the metres times the texels by metre, in
//! `f64`, rounded down where an island starts and up where it ends. Nothing else is rounded, and no
//! order comes from the memory, a hash or a thread: the same script gives the same picture on every
//! machine.

use std::cmp::Reverse;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use glam::{DVec2, Vec2};

use crate::checks::maps;
use crate::model::{Material, Model};
use crate::solids::grouped;

/// Around each island, in texels: what comes next on its surface.
pub const MARGIN: i64 = 4;

/// An island starts and ends on blocks of 4 x 4 texels, those of a compressed picture.
pub const BLOCK: i64 = 4;

/// The longest side of the picture.
pub const LONGEST: u32 = 8192;

/// The texels by metre that a script may ask for, the two included.
pub const DENSITIES: [u32; 2] = [16, 4096];

/// Islands with texels of their own. Laying one looks at each column of 4 texels of each width that is
/// tried, some 4,096 in all: so many make 270 million looks. Each takes 8 x 8 texels at least, so
/// 1,048,576 would fill the largest picture.
pub const MOST_ISLANDS: usize = 65_536;

/// Texels looked at to find those that are on a triangle. Past them, the share is not said.
const MOST_LOOKS: u64 = 400_000_000;

/// The side of the block of a plain material with its margin: 4 texels, the block, 4 texels.
const PLAIN: i64 = MARGIN * 2 + BLOCK;

/// The most texels by metre of an island of a plain material: one a micrometre. A smaller island
/// lies within one texel all the same.
const MOST_PLAIN: f64 = 1e6;

/// Farther, in texels, a place is a mistake. An `f64` holds each whole number up to 2^53.
const FARTHEST: f64 = (1_u64 << 40) as f64;

/// What a script asks of its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// Texels by metre, within [`DENSITIES`].
    pub density: u32,
}

/// How many texels a metre of an island has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Texels {
    /// So many: those of the model, or those of a sign.
    ByMetre(f64),
    /// Its material has no picture: it is one colour, and its islands share one block.
    Plain,
}

/// Triangles of one surface that share their corners: a piece of it, laid flat in metres by the
/// script.
#[derive(Clone, Debug, PartialEq)]
pub struct Island {
    /// The mesh, and the rank of the surface in it.
    pub mesh: usize,
    pub surface: usize,
    /// Their ranks in the surface, in its order.
    pub triangles: Vec<u32>,
    /// The key of its material: the same key at the same metres is the same texels.
    pub material: String,
    /// Its rectangle in metres, in the first set of coordinates.
    pub low: Vec2,
    pub high: Vec2,
    pub texels: Texels,
}

/// Where an island lies: the texel of a place is its metres times `by_metre`, moved by `moved` whole
/// texels. It is never turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub by_metre: f64,
    pub moved: [i64; 2],
    /// The rectangle it lies in, its margin included: where it starts in the picture and its size, in
    /// texels. The islands that lie there share it.
    pub at: [u32; 2],
    pub size: [u32; 2],
}

impl Place {
    /// Where a place in metres is in the picture, in texels.
    pub fn of(&self, metres: Vec2) -> DVec2 {
        let moved = DVec2::new(self.moved[0] as f64, self.moved[1] as f64);
        metres.as_dvec2() * self.by_metre + moved
    }
}

/// The islands in one picture, whose sides are powers of two.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    /// One for each island, in their order.
    pub places: Vec<Place>,
}

/// Why the islands are not laid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotLaid {
    /// So many have texels of their own: more than [`MOST_ISLANDS`].
    TooMany(usize),
    /// They need more than [`LONGEST`] texels on a side.
    TooLarge,
    /// The metres of one are not numbers, or are too far to be counted in texels.
    TooFar,
}

impl fmt::Display for NotLaid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooMany(count) => write!(
                f,
                "{} islands have texels of their own: {} at most",
                grouped(*count as u64),
                grouped(MOST_ISLANDS as u64)
            ),
            Self::TooLarge => write!(
                f,
                "the islands need more than {} texels on a side",
                grouped(LONGEST.into())
            ),
            Self::TooFar => f.write_str("an island is too far to be counted in texels"),
        }
    }
}

/// The picture that a script asks for: its islands, and where they lie.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub asked: Asked,
    pub islands: Vec<Island>,
    pub layout: Result<Layout, NotLaid>,
}

/// A rectangle of the picture with texels of its own, and the islands that lie in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Rectangle<'a> {
    pub at: [u32; 2],
    pub size: [u32; 2],
    pub material: &'a str,
    /// Plain, or the texels by metre of its islands.
    pub texels: Texels,
    pub islands: usize,
}

impl Picture {
    pub fn of(model: &Model, asked: Asked) -> Self {
        let islands = islands(model, asked);
        let layout = lay(&islands);
        Self {
            asked,
            islands,
            layout,
        }
    }

    /// The rectangles with texels of their own: the highest first, then the widest, then by their
    /// place. None when the islands are not laid.
    pub fn rectangles(&self) -> Option<Vec<Rectangle<'_>>> {
        let layout = self.layout.as_ref().ok()?;
        let mut found = BTreeMap::new();
        for (island, place) in self.islands.iter().zip(&layout.places) {
            let [width, height] = place.size;
            let key = (Reverse(height), Reverse(width), place.at);
            let rectangle = found.entry(key).or_insert(Rectangle {
                at: place.at,
                size: place.size,
                material: &island.material,
                texels: island.texels,
                islands: 0,
            });
            rectangle.islands += 1;
        }
        Some(found.into_values().collect())
    }

    /// The texels by metre of each surface whose material has a picture, by its mesh and its rank.
    pub fn by_surface(&self) -> BTreeMap<(usize, usize), f64> {
        let islands = self.islands.iter();
        let dense = islands.filter_map(|island| match island.texels {
            Texels::ByMetre(by_metre) => Some(((island.mesh, island.surface), by_metre)),
            Texels::Plain => None,
        });
        dense.collect()
    }
}

/// The islands of the parts of a model that a script made, whose first set of coordinates is in
/// metres. A mesh that no part shows has none, and one that several show has them once. They come in
/// the order of the meshes, of their surfaces, and of their first triangles.
pub fn islands(model: &Model, asked: Asked) -> Vec<Island> {
    todo!("#502: the islands are not laid yet")
}

fn root(parent: &mut [u32], mut at: u32) -> u32 {
    while parent[at as usize] != at {
        let above = parent[parent[at as usize] as usize];
        parent[at as usize] = above;
        at = above;
    }
    at
}

fn join(parent: &mut [u32], a: u32, b: u32) {
    let (a, b) = (root(parent, a), root(parent, b));
    parent[a.max(b) as usize] = a.min(b);
}

/// The one rule of rounding: a place in metres is in the texel that holds it, or in the next one when
/// `up` and it is between two.
pub fn texel(metres: f32, by_metre: f64, up: bool) -> Option<i64> {
    let texels = f64::from(metres) * by_metre;
    let texels = if up { texels.ceil() } else { texels.floor() };
    // Not a number is not within.
    (texels.abs() <= FARTHEST).then_some(texels as i64)
}

fn corner(metres: Vec2, by_metre: f64, up: bool) -> Result<[i64; 2], NotLaid> {
    let texel = |metres| texel(metres, by_metre, up).ok_or(NotLaid::TooFar);
    Ok([texel(metres.x)?, texel(metres.y)?])
}

/// A length in texels, up to a whole number of blocks.
fn in_blocks(texels: i64) -> i64 {
    (texels + BLOCK - 1).div_euclid(BLOCK) * BLOCK
}

/// A rectangle with texels of its own, in the order of the page: from the highest, then the widest,
/// then by the name of its material and its metres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Own<'a> {
    height: Reverse<i64>,
    width: Reverse<i64>,
    material: &'a str,
    is_plain: bool,
    /// Where it starts, in texels of its metres. Nothing for a plain one.
    start: [i64; 2],
    /// The bits of its texels by metre, which are above 0: their order is that of the numbers.
    by_metre: u64,
}

/// Lays islands, of several runs of a script too, in one picture. Those of the same material whose
/// texels by metre and rectangles in texels are the same lie at the same place: they are the same
/// texels. So the order they are given in changes nothing.
pub fn lay(islands: &[Island]) -> Result<Layout, NotLaid> {
    todo!("#502: the islands are not laid yet")
}

/// Where each rectangle starts, in their order: each where it ends lowest over those before, then the
/// leftmost. Of the widths that are powers of two, the one that gives the smallest picture, and the
/// narrowest of those. None when none is within [`LONGEST`].
fn pack(sizes: &[[i64; 2]]) -> Option<(Vec<[i64; 2]>, u32, u32)> {
    let widest = sizes.iter().map(|it| it[0]).max().unwrap_or(BLOCK);
    let tallest = sizes.iter().map(|it| it[1]).max().unwrap_or(BLOCK);
    let mut width = u32::try_from(widest).ok()?.next_power_of_two();
    let mut best: Option<(Vec<[i64; 2]>, u32, u32)> = None;
    let mut window = VecDeque::new();
    while width <= LONGEST {
        // No wider picture can be smaller than this one at its least.
        let least = u64::from(width) * (tallest as u64).next_power_of_two();
        if best
            .as_ref()
            .is_some_and(|(_, w, h)| least >= u64::from(*w) * u64::from(*h))
        {
            break;
        }
        let mut tops = vec![0_i64; (width / BLOCK as u32) as usize];
        let mut spots = Vec::with_capacity(sizes.len());
        for &[w, h] in sizes {
            let wide = (w / BLOCK) as usize;
            let (x, y) = lowest(&tops, wide, &mut window);
            tops[x..x + wide].fill(y + h);
            spots.push([x as i64 * BLOCK, y]);
        }
        let high = tops.iter().copied().max().unwrap_or(0).max(BLOCK);
        if high <= i64::from(LONGEST) {
            let height = (high as u32).next_power_of_two();
            let area = u64::from(width) * u64::from(height);
            if best
                .as_ref()
                .is_none_or(|(_, w, h)| area < u64::from(*w) * u64::from(*h))
            {
                best = Some((spots, width, height));
            }
        }
        width *= 2;
    }
    best
}

/// The leftmost column where `wide` columns end lowest, and that height. `window` holds the columns
/// that may still be the highest of those under it, the highest first.
fn lowest(tops: &[i64], wide: usize, window: &mut VecDeque<usize>) -> (usize, i64) {
    window.clear();
    let mut best = (0, i64::MAX);
    for (at, &top) in tops.iter().enumerate() {
        while window.back().is_some_and(|&last| tops[last] <= top) {
            window.pop_back();
        }
        window.push_back(at);
        if window.front().is_some_and(|&first| first + wide <= at) {
            window.pop_front();
        }
        if at + 1 >= wide {
            let high = window.front().map_or(0, |&first| tops[first]);
            if high < best.1 {
                best = (at + 1 - wide, high);
            }
        }
    }
    best
}

/// How many texels of the picture have their middle on a triangle of its islands. None past
/// [`MOST_LOOKS`].
pub fn on_triangles(model: &Model, islands: &[Island], layout: &Layout) -> Option<u64> {
    todo!("#502: the islands are not laid yet")
}
