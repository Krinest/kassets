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
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt;
use std::ops::Range;
use std::path::PathBuf;

use glam::{DVec2, Vec2};
use sha2::{Digest, Sha256};

use crate::checks::maps;
use crate::model::{Material, Model, Surface};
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

/// Settings that share one picture, each a run of the script, beside the script as written.
pub const MOST_SHARING: usize = 16;

/// Rectangles with texels of their own that an island looks at to find one that holds it: those of
/// its material on the cell of its origin. Past them it has texels of its own: never wrong, less shared.
const MOST_HOLDERS: usize = 64;

/// The side of those cells, in texels.
const CELL: i64 = 64;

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
    /// Those of the picture of the distances, within [`DISTANCES`](crate::distances::DISTANCES). None
    /// for a quarter of `density`.
    pub distances: Option<u32>,
}

/// How many texels a metre of an island has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Texels {
    /// So many: those of the model.
    ByMetre(f64),
    /// Its material has no picture: it is one colour, and its islands share one block.
    Plain,
    /// It is a sign, laid in the pixels of its image: so many texels a pixel. 1, but in a picture whose
    /// texels were halved.
    ByPixel(f64),
}

/// The image that a material of a model lays with `:sign`, over the material it lies on.
#[derive(Clone, Debug, PartialEq)]
pub struct Signed {
    pub image: PathBuf,
    /// Its pixels, across and down.
    pub pixels: [u32; 2],
    /// The material it lies on, which shows where the image is seen through and around it: None for
    /// the neutral one.
    pub under: Option<usize>,
}

/// The materials of a model that lay an image, by their index. Their faces have the place on the image
/// as their second set of coordinates.
pub type Signs = BTreeMap<usize, Signed>;

/// Triangles of one surface that share their corners: a piece of it, laid flat in metres by the
/// script.
#[derive(Clone, Debug, PartialEq)]
pub struct Island {
    /// The mesh, and the rank of the surface in it.
    pub mesh: usize,
    pub surface: usize,
    /// Their ranks in the surface, in its order.
    pub triangles: Vec<u32>,
    /// The key of its material, which names it.
    pub material: String,
    /// What it is painted from, among the materials of that key in the runs of a script: 0 for the
    /// first, and the rank of another as it comes. The same key painted the same way, at the same
    /// metres, is the same texels: see [`Contents`](crate::export::painting::Contents).
    pub painted: u32,
    /// Its rectangle in metres, in the first set of coordinates. That of a sign is in the pixels of its
    /// image, the whole of it: from 0 to its pixels across and down.
    pub low: Vec2,
    pub high: Vec2,
    pub texels: Texels,
    /// For a sign, a number of the places of its corners on the surface and on the image: two of one
    /// number are painted the same, what shows under them too. 0 for another island.
    pub same: u64,
}

impl Island {
    /// Where a corner of its surface is in what it is laid by: its metres, or the pixels of the image of
    /// a sign.
    pub fn spot(&self, surface: &Surface, corner: u32) -> Vec2 {
        let at = corner as usize;
        match self.texels {
            Texels::ByPixel(_) => surface.uv_sets[1][at] * self.high,
            Texels::ByMetre(_) | Texels::Plain => surface.uv_sets[0][at],
        }
    }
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
    /// A setting that shares the picture gives no model, or their runs took too long: why, in a
    /// sentence.
    Unmade(String),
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
            Self::Unmade(why) => f.write_str(why),
        }
    }
}

/// The picture that a script asks for: its islands, and where they lie.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub asked: Asked,
    /// Those of each setting that shares it, one after the other.
    pub islands: Vec<Island>,
    pub layout: Result<Layout, NotLaid>,
    /// Those of the model that is shown, among `islands`.
    pub shown: Range<usize>,
    /// The texels by metre that were asked, when the islands did not fit at them: `asked` is then
    /// what they were halved to.
    pub halved_from: Option<u32>,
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
    /// Of a model whose materials `signs` lay an image.
    pub fn of(model: &Model, asked: Asked, signs: &Signs) -> Self {
        Self::laid(asked, islands(model, asked, signs))
    }

    /// Of the islands of one model, or of several runs of its script: all are shown. When they need
    /// more than [`LONGEST`] texels on a side, all their texels by metre are halved until they fit.
    pub fn laid(mut asked: Asked, mut islands: Vec<Island>) -> Self {
        let wanted = asked.density;
        let mut layout = lay(&islands);
        while matches!(layout, Err(NotLaid::TooLarge)) && asked.density > 1 {
            asked.density /= 2;
            for island in &mut islands {
                if let Texels::ByMetre(by_metre) | Texels::ByPixel(by_metre) = &mut island.texels {
                    *by_metre /= 2.0;
                }
            }
            layout = lay(&islands);
        }
        Self {
            asked,
            shown: 0..islands.len(),
            islands,
            layout,
            halved_from: (asked.density != wanted).then_some(wanted),
        }
    }

    /// Says that the texels by metre were halved, of a model of this name, and which signs are no more
    /// pixel for pixel.
    pub fn halved(&self, name: &str) -> Option<String> {
        let wanted = self.halved_from?;
        let mut said = format!(
            "{name}: painted at {} texels by metre, not {wanted}: {} is the most on a side",
            self.asked.density,
            grouped(LONGEST.into())
        );
        let mut signs = BTreeSet::new();
        for island in &self.islands {
            if let Texels::ByPixel(by_pixel) = island.texels {
                let [across, down] = [island.high.x, island.high.y].map(|it| it as u32);
                let texels = |pixels: u32| (f64::from(pixels) * by_pixel).ceil() as u32;
                signs.insert((&island.material, across, down, texels(across), texels(down)));
            }
        }
        for (material, across, down, wide, high) in signs {
            said.push_str(&format!(
                "; the sign {material} of {} x {} pixels has {} x {} texels",
                grouped(across.into()),
                grouped(down.into()),
                grouped(wide.into()),
                grouped(high.into())
            ));
        }
        Some(said)
    }

    /// A picture that is not laid, for this reason.
    pub fn unmade(asked: Asked, why: String) -> Self {
        Self {
            asked,
            islands: Vec::new(),
            layout: Err(NotLaid::Unmade(why)),
            shown: 0..0,
            halved_from: None,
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
        let islands = self.islands[self.shown.clone()].iter();
        let dense = islands.filter_map(|island| match island.texels {
            Texels::ByMetre(by_metre) => Some(((island.mesh, island.surface), by_metre)),
            // `density` does not judge a sign: it has the texels of its image.
            Texels::Plain | Texels::ByPixel(_) => None,
        });
        dense.collect()
    }

    /// How many texels have their middle on a triangle of `model`, whose islands are those shown.
    /// None when it is not laid, and past [`MOST_LOOKS`].
    pub fn on_triangles(&self, model: &Model) -> Option<u64> {
        let layout = self.layout.as_ref().ok()?;
        let shown = self.shown.clone();
        let places = layout.places.get(shown.clone())?;
        count_on(model, &self.islands[shown], places, layout)
    }
}

/// The islands of the parts of a model that a script made, whose first set of coordinates is in
/// metres. A mesh that no part shows has none, and one that several show has them once. They come in
/// the order of the meshes, of their surfaces, and of their first triangles. Those of `signs` are laid
/// in the pixels of their images. A material that is kept apart has none.
pub fn islands(model: &Model, asked: Asked, signs: &Signs) -> Vec<Island> {
    let mut found = islands_of_all(model, asked, signs);
    found.retain(|it| !model.is_apart(model.meshes[it.mesh].surfaces[it.surface].material));
    found
}

/// The same, with those of the materials that are kept apart: their faces have their distances too.
pub(crate) fn islands_of_all(model: &Model, asked: Asked, signs: &Signs) -> Vec<Island> {
    let mut shown = vec![false; model.meshes.len()];
    for part in &model.parts {
        if let Some(mesh) = part.mesh
            && let Some(it) = shown.get_mut(mesh)
        {
            *it = true;
        }
    }
    let mut found = Vec::new();
    for (m, mesh) in model.meshes.iter().enumerate() {
        if !shown[m] {
            continue;
        }
        for (s, surface) in mesh.surfaces.iter().enumerate() {
            let spots = model.metres(surface);
            let signed = surface.material.and_then(|at| signs.get(&at));
            let signed = signed.filter(|_| surface.uv_sets.len() > 1);
            let material = surface.material.and_then(|at| model.materials.get(at));
            let texels = match material {
                _ if signed.is_some() => Texels::ByPixel(1.0),
                Some(material) if maps(material).next().is_some() => {
                    Texels::ByMetre(f64::from(asked.density))
                }
                _ => Texels::Plain,
            };
            let material = material.map_or_else(String::new, Material::key);
            let mut count = spots.len().min(surface.positions.len());
            if signed.is_some() {
                count = count.min(surface.uv_sets[1].len());
            }
            let first = found.len();
            let is_whole = |triangle: &[u32; 3]| triangle.iter().all(|&c| (c as usize) < count);
            let mut parent: Vec<u32> = (0..count as u32).collect();
            for triangle in surface.triangles.iter().filter(|it| is_whole(it)) {
                let [a, b, c] = *triangle;
                join(&mut parent, a, b);
                join(&mut parent, a, c);
            }
            if signed.is_some() {
                join_same(&mut parent, surface);
            }
            let mut of_root = vec![usize::MAX; count];
            for (t, triangle) in surface.triangles.iter().enumerate() {
                if !is_whole(triangle) {
                    continue;
                }
                let top = root(&mut parent, triangle[0]) as usize;
                if of_root[top] == usize::MAX {
                    of_root[top] = found.len();
                    found.push(Island {
                        mesh: m,
                        surface: s,
                        triangles: Vec::new(),
                        material: material.clone(),
                        painted: 0,
                        low: Vec2::INFINITY,
                        high: Vec2::NEG_INFINITY,
                        texels,
                        same: 0,
                    });
                }
                let island = &mut found[of_root[top]];
                island.triangles.push(t as u32);
                for &corner in triangle {
                    let spot = spots[corner as usize];
                    if !spot.is_finite() {
                        // Kept, for the island to be refused: `min` would leave it out.
                        island.low = Vec2::NAN;
                        island.high = Vec2::NAN;
                    } else if !island.low.is_nan() {
                        island.low = island.low.min(spot);
                        island.high = island.high.max(spot);
                    }
                }
            }
            if let Some(signed) = signed {
                for island in &mut found[first..] {
                    signed_island(island, surface, signed);
                }
            }
        }
    }
    found
}

/// A sign has the whole of its image, a pixel to a texel, wherever its corners are on it: a texel is
/// never between two pixels. Its number is that of the places of its corners, on the surface and on the
/// image, in the order of its triangles.
fn signed_island(island: &mut Island, surface: &Surface, signed: &Signed) {
    let [across, down] = signed.pixels.map(|it| it as f32);
    let has_number = island.low.is_finite();
    island.low = if has_number { Vec2::ZERO } else { Vec2::NAN };
    island.high = Vec2::new(across, down);
    let mut said = Sha256::new();
    for &t in &island.triangles {
        for corner in surface.triangles[t as usize] {
            for set in &surface.uv_sets[..2] {
                let spot = set[corner as usize];
                said.update(spot.x.to_bits().to_le_bytes());
                said.update(spot.y.to_bits().to_le_bytes());
            }
        }
    }
    let number = said.finalize();
    let mut first = [0; 8];
    first.copy_from_slice(&number[..8]);
    // Never 0, which is no sign.
    island.same = u64::from_le_bytes(first).max(1);
}

/// A sign is one piece of its image, even where its faces have corners of their own at one place:
/// around the axis of a lid, or after `:warp`. Corners whose place on the shape, in metres and on the
/// image have the same bits are joined. Two signs side by side are not at the same place on the image.
fn join_same(parent: &mut [u32], surface: &Surface) {
    let mut first: HashMap<[u32; 7], u32> = HashMap::new();
    for corner in 0..parent.len() as u32 {
        let at = corner as usize;
        let (place, metres, image) = (
            surface.positions[at],
            surface.uv_sets[0][at],
            surface.uv_sets[1][at],
        );
        let bits = [
            place.x, place.y, place.z, metres.x, metres.y, image.x, image.y,
        ];
        let seen = *first.entry(bits.map(f32::to_bits)).or_insert(corner);
        join(parent, seen, corner);
    }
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

pub(crate) fn corner(metres: Vec2, by_metre: f64, up: bool) -> Result<[i64; 2], NotLaid> {
    let of = |metres| texel(metres, by_metre, up).ok_or(NotLaid::TooFar);
    Ok([of(metres.x)?, of(metres.y)?])
}

/// A length in texels, up to a whole number of blocks.
pub(crate) fn in_blocks(texels: i64) -> i64 {
    (texels + BLOCK - 1).div_euclid(BLOCK) * BLOCK
}

/// A rectangle with texels of its own, in the order of the page: from the highest, then the widest,
/// then by the name of its material and its metres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Own<'a> {
    height: Reverse<i64>,
    width: Reverse<i64>,
    material: &'a str,
    painted: u32,
    is_plain: bool,
    /// Where it starts, in texels of its metres. Nothing for a plain one.
    start: [i64; 2],
    /// The bits of its texels by metre, which are above 0: their order is that of the numbers.
    by_metre: u64,
    /// That of a sign: only the same sign lies in its texels.
    same: u64,
}

/// Islands with texels of their own, by their material and what it paints, their texels by metre
/// and the cells they are on.
type Cells<'a> = HashMap<(&'a str, u32, u64, [i64; 2]), Vec<usize>>;

/// An island in the texels of its metres.
struct Texelled<'a> {
    by_metre: f64,
    /// The texels it starts and ends in, its margin left out.
    low: [i64; 2],
    high: [i64; 2],
    /// Where the rectangle it would have alone starts.
    start: [i64; 2],
    own: Own<'a>,
}

/// Lays islands, of several runs of a script too, in one picture. One whose texels are inside those of
/// another of the same material, at the same texels by metre, lies there: they are the same texels.
/// The largest are looked at first, so the order they are given in changes nothing.
pub fn lay(islands: &[Island]) -> Result<Layout, NotLaid> {
    let mut found = Vec::with_capacity(islands.len());
    for island in islands {
        let texelled = match island.texels {
            Texels::ByMetre(by_metre) | Texels::ByPixel(by_metre) => {
                if !(by_metre > 0.0 && by_metre.is_finite()) {
                    return Err(NotLaid::TooFar);
                }
                let low = corner(island.low, by_metre, false)?;
                let high = corner(island.high, by_metre, true)?;
                let start = low.map(|texel| texel - MARGIN);
                let size = [0, 1].map(|axis| in_blocks(high[axis] + MARGIN - start[axis]));
                let own = Own {
                    height: Reverse(size[1]),
                    width: Reverse(size[0]),
                    material: &island.material,
                    painted: island.painted,
                    is_plain: false,
                    start,
                    by_metre: by_metre.to_bits(),
                    same: island.same,
                };
                Texelled {
                    by_metre,
                    low,
                    high,
                    start,
                    own,
                }
            }
            Texels::Plain => {
                let extent = f64::from((island.high - island.low).max_element());
                let by_metre = if extent > 0.0 {
                    (1.0 / extent).min(MOST_PLAIN)
                } else {
                    MOST_PLAIN
                };
                // It is one texel across at most, and starts in the middle 2 x 2 of the block: it ends
                // within the block, whatever the rounding.
                let low = corner(island.low, by_metre, false)?;
                let own = Own {
                    height: Reverse(PLAIN),
                    width: Reverse(PLAIN),
                    material: &island.material,
                    painted: island.painted,
                    is_plain: true,
                    start: [0, 0],
                    by_metre: 0,
                    same: 0,
                };
                Texelled {
                    by_metre,
                    low,
                    high: low,
                    start: low.map(|texel| texel - MARGIN - 1),
                    own,
                }
            }
        };
        let [Reverse(width), Reverse(height)] = [texelled.own.width, texelled.own.height];
        if width.max(height) > i64::from(LONGEST) {
            return Err(NotLaid::TooLarge);
        }
        found.push(texelled);
    }
    // The largest first: one that holds another is larger, or is the same.
    let mut order: Vec<usize> = (0..islands.len()).collect();
    order.sort_unstable_by_key(|&at| {
        let it = &found[at];
        let area = (it.high[0] - it.low[0]) * (it.high[1] - it.low[1]);
        let own = &it.own;
        let kind = (own.material, own.painted, own.is_plain, own.by_metre);
        (kind, Reverse(area), it.low, it.high)
    });
    let mut own: BTreeMap<Own<'_>, Vec<usize>> = BTreeMap::new();
    // In the order above.
    let mut cells = Cells::new();
    let most = i64::from(LONGEST) * i64::from(LONGEST);
    let mut area = 0_i64;
    for at in order {
        let it = &found[at];
        if !it.own.is_plain
            && it.own.same == 0
            && let Some(holder) = holder(&cells, &found, it)
        {
            own.entry(found[holder].own).or_default().push(at);
            continue;
        }
        let held = own.entry(it.own).or_default();
        held.push(at);
        if it.own.is_plain || held.len() > 1 || own.len() > MOST_ISLANDS {
            continue;
        }
        // Each is 8192 on a side at most: so many cells are bounded by the area of the picture.
        area += it.own.width.0 * it.own.height.0;
        if area > most {
            return Err(NotLaid::TooLarge);
        }
        let [low, high] = [it.low, it.high].map(|texel| texel.map(|one| one.div_euclid(CELL)));
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                let key = (it.own.material, it.own.painted, it.own.by_metre, [x, y]);
                cells.entry(key).or_default().push(at);
            }
        }
    }
    if own.len() > MOST_ISLANDS {
        return Err(NotLaid::TooMany(own.len()));
    }
    let sizes: Vec<[i64; 2]> = own.keys().map(|it| [it.width.0, it.height.0]).collect();
    // Each is 8192 on a side at most, and there are 65,536 of them at most.
    let area: i64 = sizes.iter().map(|[width, height]| width * height).sum();
    if area > most {
        return Err(NotLaid::TooLarge);
    }
    let (spots, width, height) = pack(&sizes).ok_or(NotLaid::TooLarge)?;
    let mut places = vec![None; islands.len()];
    for ((key, held), spot) in own.iter().zip(&spots) {
        for &at in held {
            let it = &found[at];
            // Those it holds are in its texels.
            let start = if key.is_plain { it.start } else { key.start };
            places[at] = Some(Place {
                by_metre: it.by_metre,
                moved: [spot[0] - start[0], spot[1] - start[1]],
                // Within the picture.
                at: spot.map(|it| it as u32),
                size: [key.width.0 as u32, key.height.0 as u32],
            });
        }
    }
    Ok(Layout {
        width,
        height,
        places: places.into_iter().flatten().collect(),
    })
}

/// The first of those with texels of their own on the cell of its origin whose texels hold its own.
fn holder(cells: &Cells<'_>, found: &[Texelled<'_>], it: &Texelled<'_>) -> Option<usize> {
    let cell = it.low.map(|texel| texel.div_euclid(CELL));
    let near = cells.get(&(it.own.material, it.own.painted, it.own.by_metre, cell))?;
    let mut near = near.iter().take(MOST_HOLDERS).copied();
    near.find(|&other| {
        let other = &found[other];
        (0..2).all(|axis| other.low[axis] <= it.low[axis] && it.high[axis] <= other.high[axis])
    })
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
    count_on(model, islands, &layout.places, layout)
}

fn count_on(model: &Model, islands: &[Island], places: &[Place], layout: &Layout) -> Option<u64> {
    let (width, height) = (layout.width as usize, layout.height as usize);
    let mut on = vec![0_u64; (width * height).div_ceil(64)];
    let last = DVec2::new(width as f64 - 1.0, height as f64 - 1.0);
    let mut looks = 0_u64;
    for (island, place) in islands.iter().zip(places) {
        let surface = &model.meshes[island.mesh].surfaces[island.surface];
        for &t in &island.triangles {
            let [a, b, c] =
                surface.triangles[t as usize].map(|at| place.of(island.spot(surface, at)));
            let twice = (b - a).perp_dot(c - a);
            if twice == 0.0 {
                continue;
            }
            let from = (a.min(b).min(c) - 0.5).ceil().max(DVec2::ZERO);
            let to = (a.max(b).max(c) - 0.5).floor().min(last);
            if from.x > to.x || from.y > to.y {
                continue;
            }
            looks += (to.x - from.x + 1.0) as u64 * (to.y - from.y + 1.0) as u64;
            if looks > MOST_LOOKS {
                return None;
            }
            let side = twice.signum();
            for y in from.y as usize..=to.y as usize {
                for x in from.x as usize..=to.x as usize {
                    let middle = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
                    let inside = [(a, b), (b, c), (c, a)]
                        .iter()
                        .all(|&(from, to)| (to - from).perp_dot(middle - from) * side >= 0.0);
                    if inside {
                        let at = y * width + x;
                        on[at / 64] |= 1 << (at % 64);
                    }
                }
            }
        }
    }
    Some(on.iter().map(|bits| u64::from(bits.count_ones())).sum())
}
