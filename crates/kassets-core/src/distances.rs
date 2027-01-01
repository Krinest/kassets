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

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt;

use glam::{DVec2, Mat4, Vec2, Vec3};

use crate::layout::{self, Asked, Island, LONGEST, MARGIN, NotLaid, Texels};
use crate::made_of::MadeOf;
use crate::masks::{self, Masks, NoMasks};
use crate::model::{Model, Surface};
use crate::solids::grouped;
use crate::times;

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

/// The last pieces of an island that a triangle tries before it starts a piece of its own. Each has
/// a byte for each texel of the island.
const TRIED: usize = 4;

/// Nearer than this to a side of a triangle, in texels, a middle is on that side.
const ON_SIDE: f64 = 1e-6;

/// What no triangle and no margin has: the reach.
const FAR: [u8; 2] = [255, 255];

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
    let reaches = models.iter().map(|model| masks::reach_of(diagonal(model)));
    reaches.fold(0.0, f32::max)
}

/// Why one picture is not made for a model, when a file placed with `ka.file` shows a mesh in it:
/// its coordinates are not in metres, and may go over each other. Said in place of the picture, by
/// whatever lays it.
pub fn placed_file(model: &Model, made_of: &MadeOf) -> Option<String> {
    file_in(model, made_of)
}

fn file_in(model: &Model, made_of: &MadeOf) -> Option<String> {
    let of_part = |part: usize| {
        let ranks = made_of.parts.get(part)?.as_deref()?;
        let file = ranks
            .iter()
            .find_map(|&rank| made_of.sources.get(rank)?.file.as_deref());
        file.map(|file| file.file_name().unwrap_or(file.as_os_str()))
    };
    // The parts inside the one a file gives are no occurrences: they hold its source through it.
    let mut files = Vec::with_capacity(model.parts.len());
    for (at, part) in model.parts.iter().enumerate() {
        let above = part
            .parent
            .and_then(|parent| files.get(parent).copied().flatten());
        files.push(of_part(at).or(above));
    }
    let mut shown = model.parts.iter().zip(files);
    let (_, name) = shown.find(|(part, file)| part.mesh.is_some() && file.is_some())?;
    Some(format!(
        "{} is placed with ka.file: one picture takes only what a script made, in metres",
        name?.to_string_lossy()
    ))
}

/// The diagonal of the box around the triangles of the parts, in the space of the model.
fn diagonal(model: &Model) -> f32 {
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for part in &model.parts {
        let Some(mesh) = part.mesh.and_then(|at| model.meshes.get(at)) else {
            continue;
        };
        for surface in &mesh.surfaces {
            let corners = surface.triangles.iter().flatten();
            for place in corners.filter_map(|&at| surface.positions.get(at as usize)) {
                let place = part.world.transform_point3(*place);
                (low, high) = (low.min(place), high.max(place));
            }
        }
    }
    if low.cmple(high).all() {
        low.distance(high)
    } else {
        0.0
    }
}

/// A piece of an island in which no two faces share a texel. Most islands are one.
#[derive(Clone, Debug)]
struct Piece {
    surface: usize,
    /// Their ranks in the surface.
    triangles: Vec<u32>,
    /// Where its rectangle starts and its size, in texels of its metres, margin included.
    start: [i64; 2],
    size: [i64; 2],
    /// Its rectangle in metres.
    low: Vec2,
    high: Vec2,
}

/// The pieces of a mesh painted for a part: the texels of each, by their rank among those painted.
type Painted = Vec<usize>;

/// A rectangle of texels: its height, its width, and its bytes.
type Content = (Reverse<i64>, Reverse<i64>, Vec<[u8; 2]>);

/// What is known of the texels while the settings are painted.
#[derive(Default)]
struct Found {
    /// Each content once, with its rank and the rectangle in metres of the first piece that has it.
    contents: BTreeMap<Content, usize>,
    firsts: Vec<(Vec2, Vec2)>,
    /// How many pieces of one written mesh have each content at most: each needs a place.
    needed: Vec<usize>,
    /// Their area, in texels.
    area: i64,
    looks: u64,
}

/// A written mesh while its settings are painted: each piece, and the place it takes.
struct Laying {
    mesh: usize,
    pieces: Vec<(Piece, usize, usize)>,
}

impl Distances {
    /// The models are those of the settings that share a picture. Takes seconds for a large model:
    /// away from the window. `still_wanted` is asked all along the masks.
    pub fn of(
        models: &[&Model],
        asked: Asked,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<Self, NotPainted> {
        times::spent(times::DISTANCES, || {
            Self::painted(models, asked, still_wanted)
        })
    }

    fn painted(
        models: &[&Model],
        asked: Asked,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<Self, NotPainted> {
        let by_metre = by_metre(asked);
        let reach = reach(models);
        let islands: Vec<Vec<Island>> = models
            .iter()
            // Each face has its place for its distances, a sign as the rest, in metres.
            .map(|model| layout::islands_of_all(model, asked, &layout::Signs::new()))
            .collect();
        // What is painted is counted before.
        let mut count = 0_u64;
        for (model, islands) in models.iter().zip(&islands) {
            let mut shown = vec![0_u64; model.meshes.len()];
            for mesh in model.parts.iter().filter_map(|part| part.mesh) {
                if let Some(times) = shown.get_mut(mesh) {
                    *times += 1;
                }
            }
            for island in islands {
                let (_, [width, height]) = frame(island.low, island.high, by_metre)?;
                let texels = (width * height) as u64 * shown[island.mesh];
                count = count.saturating_add(texels);
            }
        }
        if count > MOST_TEXELS {
            return Err(NotPainted::TooMany(count));
        }

        let mut found = Found::default();
        let mut layings = Vec::with_capacity(models.len());
        for (model, islands) in models.iter().zip(&islands) {
            let masks = Masks::reaching(model, reach, still_wanted).map_err(NotPainted::Masks)?;
            let mut pieces = vec![Vec::new(); model.meshes.len()];
            for island in islands {
                let surface = &model.meshes[island.mesh].surfaces[island.surface];
                let metres = model.metres(surface);
                let cut = cut(surface, metres, island, by_metre, &mut found.looks)?;
                pieces[island.mesh].extend(cut);
            }
            layings.push(paint_setting(
                model, &pieces, &masks, reach, by_metre, &mut found,
            )?);
        }

        let (layout, of_content) = lay(&found, by_metre)?;
        let (width, height) = (layout.width, layout.height);
        let mut texels = vec![FAR; width as usize * height as usize];
        // The places, by the rank of the content and of the piece among those that have it.
        let at =
            |content: usize, occurrence: usize| layout.places[of_content[content] + occurrence];
        for (content, rank) in &found.contents {
            let (Reverse(tall), Reverse(wide), bytes) = content;
            for occurrence in 0..found.needed[*rank] {
                let [x, y] = at(*rank, occurrence).at.map(|it| it as usize);
                for row in 0..*tall as usize {
                    let from = &bytes[row * *wide as usize..(row + 1) * *wide as usize];
                    let to = (y + row) * width as usize + x;
                    texels[to..to + from.len()].copy_from_slice(from);
                }
            }
        }

        let size = DVec2::new(f64::from(width), f64::from(height));
        let settings = models.iter().zip(layings).map(|(model, (parts, laid))| {
            let meshes = laid.into_iter().map(|laying| {
                let surfaces = &model.meshes[laying.mesh].surfaces;
                let mut corners: Vec<Vec<Option<[Vec2; 3]>>> = surfaces
                    .iter()
                    .map(|surface| vec![None; surface.triangles.len()])
                    .collect();
                for (piece, content, occurrence) in &laying.pieces {
                    let surface = &surfaces[piece.surface];
                    let metres = model.metres(surface);
                    let [x, y] = at(*content, *occurrence).at.map(f64::from);
                    let moved = DVec2::new(x, y) - as_texels(piece.start);
                    for &t in &piece.triangles {
                        let triangle = surface.triangles[t as usize];
                        let spot = |corner: u32| {
                            let spot = metres[corner as usize].as_dvec2();
                            ((spot * by_metre + moved) / size).as_vec2()
                        };
                        corners[piece.surface][t as usize] = Some(triangle.map(spot));
                    }
                }
                Written {
                    mesh: laying.mesh,
                    corners,
                }
            });
            Setting {
                parts,
                meshes: meshes.collect(),
            }
        });
        Ok(Self {
            by_metre,
            reach,
            width,
            height,
            texels,
            settings: settings.collect(),
        })
    }
}

/// Paints the pieces of each part of a model, and gives each part its written mesh: parts of one
/// mesh whose pieces have the same texels share one.
fn paint_setting(
    model: &Model,
    pieces: &[Vec<Piece>],
    masks: &Masks,
    reach: f32,
    by_metre: f64,
    found: &mut Found,
) -> Result<(Vec<Option<usize>>, Vec<Laying>), NotPainted> {
    let mut written: BTreeMap<(usize, Painted), usize> = BTreeMap::new();
    let mut layings: Vec<Laying> = Vec::new();
    let mut parts = Vec::with_capacity(model.parts.len());
    for (p, part) in model.parts.iter().enumerate() {
        let Some(mesh) = part.mesh.filter(|&at| at < model.meshes.len()) else {
            parts.push(None);
            continue;
        };
        let mut painted = Vec::with_capacity(pieces[mesh].len());
        for piece in &pieces[mesh] {
            let surface = &model.meshes[mesh].surfaces[piece.surface];
            let first = masks.first_face(p, piece.surface);
            let ink = Ink {
                masks,
                first,
                world: part.world,
                reach,
            };
            let metres = model.metres(surface);
            let bytes = paint(surface, metres, piece, by_metre, &ink, &mut found.looks)?;
            let content = (Reverse(piece.size[1]), Reverse(piece.size[0]), bytes);
            let next = found.contents.len();
            let rank = *found.contents.entry(content).or_insert(next);
            if rank == next {
                found.firsts.push((piece.low, piece.high));
                found.needed.push(0);
            }
            painted.push(rank);
        }
        let next = layings.len();
        let index = *written.entry((mesh, painted.clone())).or_insert(next);
        if index == next {
            // The pieces of one mesh never share a place, even with the same texels.
            let mut seen = BTreeMap::new();
            let mut laid = Vec::with_capacity(painted.len());
            for (piece, &rank) in pieces[mesh].iter().zip(&painted) {
                let occurrence = seen.entry(rank).or_insert(0);
                if *occurrence == found.needed[rank] {
                    found.needed[rank] += 1;
                    let [width, height] = piece.size;
                    found.area += width * height;
                    if found.area > i64::from(LONGEST) * i64::from(LONGEST) {
                        return Err(NotLaid::TooLarge.into());
                    }
                }
                laid.push((piece.clone(), rank, *occurrence));
                *occurrence += 1;
            }
            layings.push(Laying { mesh, pieces: laid });
        }
        parts.push(Some(index));
    }
    Ok((parts, layings))
}

/// Lays each content as many times as a mesh needs it, in the order of the contents. The first place
/// of each content in the places that are given.
fn lay(found: &Found, by_metre: f64) -> Result<(layout::Layout, Vec<usize>), NotLaid> {
    let mut islands = Vec::new();
    let mut of_content = vec![0; found.firsts.len()];
    for (order, rank) in found.contents.values().enumerate() {
        of_content[*rank] = islands.len();
        let (low, high) = found.firsts[*rank];
        for occurrence in 0..found.needed[*rank] {
            islands.push(Island {
                mesh: 0,
                surface: 0,
                triangles: Vec::new(),
                // In the order of the contents, and never at the place of another.
                material: format!("{order:010} {occurrence:010}"),
                painted: 0,
                low,
                high,
                texels: Texels::ByMetre(by_metre),
                same: 0,
            });
        }
    }
    Ok((layout::lay(&islands)?, of_content))
}

/// Where a rectangle of these metres starts and its size, in texels, margin included: as
/// [`layout::lay`] lays it.
fn frame(low: Vec2, high: Vec2, by_metre: f64) -> Result<([i64; 2], [i64; 2]), NotLaid> {
    if !(by_metre > 0.0 && by_metre.is_finite()) {
        return Err(NotLaid::TooFar);
    }
    let low = layout::corner(low, by_metre, false)?;
    let high = layout::corner(high, by_metre, true)?;
    let start = low.map(|texel| texel - MARGIN);
    let size = [0, 1].map(|axis| layout::in_blocks(high[axis] + MARGIN - start[axis]));
    if size[0].max(size[1]) > i64::from(LONGEST) {
        return Err(NotLaid::TooLarge);
    }
    Ok((start, size))
}

fn as_texels(at: [i64; 2]) -> DVec2 {
    DVec2::new(at[0] as f64, at[1] as f64)
}

/// The corners of a triangle in texels of a rectangle that starts at `start`, from their `metres`.
fn local(corners: [u32; 3], metres: &[Vec2], start: [i64; 2], by_metre: f64) -> [DVec2; 3] {
    let start = as_texels(start);
    corners.map(|corner| metres[corner as usize].as_dvec2() * by_metre - start)
}

/// The texels of a rectangle of `size` whose middle is on a triangle, its sides included: each with
/// whether it is on a side, and the weights of the corners there. Nothing for a triangle without area.
fn middles(
    corners: [DVec2; 3],
    size: [i64; 2],
    looks: &mut u64,
) -> Result<Vec<(usize, bool, [f64; 3])>, NotPainted> {
    let [a, b, c] = corners;
    let twice = (b - a).perp_dot(c - a);
    if twice == 0.0 || !twice.is_finite() {
        return Ok(Vec::new());
    }
    let last = as_texels(size) - 1.0;
    let from = (a.min(b).min(c) - 0.5).ceil().max(DVec2::ZERO);
    let to = (a.max(b).max(c) - 0.5).floor().min(last);
    if from.x > to.x || from.y > to.y {
        return Ok(Vec::new());
    }
    *looks += (to.x - from.x + 1.0) as u64 * (to.y - from.y + 1.0) as u64;
    if *looks > MOST_LOOKS {
        return Err(NotPainted::TooLong);
    }
    let side = twice.signum();
    // Each side is against the corner it does not touch.
    let sides = [(b, c), (c, a), (a, b)];
    let lengths = sides.map(|(from, to)| from.distance(to));
    let mut found = Vec::new();
    for y in from.y as i64..=to.y as i64 {
        for x in from.x as i64..=to.x as i64 {
            let middle = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
            let areas = sides.map(|(from, to)| (to - from).perp_dot(middle - from) * side);
            let away = [0, 1, 2].map(|at| areas[at] / lengths[at]);
            let nearest = away[0].min(away[1]).min(away[2]);
            if nearest < -ON_SIDE {
                continue;
            }
            let weights = areas.map(|area| (area / twice.abs()).max(0.0));
            let at = y as usize * size[0] as usize + x as usize;
            found.push((at, nearest <= ON_SIDE, weights));
        }
    }
    Ok(found)
}

/// The pieces of an island in which no two faces share a texel: each triangle goes in the last one
/// it fits, of the [`TRIED`] last, or starts one. It ends, and each texel is looked at
/// [`TRIED`] times at most for each triangle on it.
fn cut(
    surface: &Surface,
    metres: &[Vec2],
    island: &Island,
    by_metre: f64,
    looks: &mut u64,
) -> Result<Vec<Piece>, NotPainted> {
    let (start, size) = frame(island.low, island.high, by_metre)?;
    let cells = (size[0] * size[1]) as usize;
    // For each texel of the last pieces: free, held on the side of its triangles only, or held.
    let (free, on_sides, held) = (0_u8, 1_u8, 2_u8);
    let mut owners: Vec<(Vec<u32>, Vec<u8>)> = Vec::new();
    let mut done: Vec<Vec<u32>> = Vec::new();
    for &t in &island.triangles {
        let corners = local(surface.triangles[t as usize], metres, start, by_metre);
        let texels = middles(corners, size, looks)?;
        let fits = |grid: &[u8]| {
            let is_free = |&(at, on, _): &(usize, bool, [f64; 3])| {
                grid[at] == free || (grid[at] == on_sides && on)
            };
            texels.iter().all(is_free)
        };
        let at = match owners.iter().rposition(|(_, grid)| fits(grid.as_slice())) {
            Some(at) => at,
            None => {
                if owners.len() == TRIED {
                    done.push(owners.remove(0).0);
                }
                owners.push((Vec::new(), vec![free; cells]));
                owners.len() - 1
            }
        };
        let (triangles, grid) = &mut owners[at];
        triangles.push(t);
        for &(at, on, _) in &texels {
            grid[at] = if on && grid[at] != held {
                on_sides
            } else {
                held
            };
        }
    }
    done.extend(owners.into_iter().map(|(triangles, _)| triangles));
    // In the order of their first triangles, which is that of the island.
    done.sort_by_key(|triangles| triangles.first().copied());
    let mut pieces = Vec::with_capacity(done.len());
    for triangles in done {
        let (mut low, mut high) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for &t in &triangles {
            for corner in surface.triangles[t as usize] {
                let spot = metres[corner as usize];
                (low, high) = (low.min(spot), high.max(spot));
            }
        }
        let (start, size) = frame(low, high, by_metre)?;
        pieces.push(Piece {
            surface: island.surface,
            triangles,
            start,
            size,
            low,
            high,
        });
    }
    Ok(pieces)
}

/// What paints the distances of a part.
struct Ink<'a> {
    masks: &'a Masks,
    /// The rank of the first triangle of the surface in the masks.
    first: Option<usize>,
    world: Mat4,
    reach: f32,
}

impl Ink<'_> {
    fn byte(&self, away: f32) -> u8 {
        if self.reach > 0.0 {
            (away / self.reach * 255.0).round().clamp(0.0, 255.0) as u8
        } else {
            255
        }
    }
}

/// The texels of a piece for a part, its margin included: each texel whose middle is on a triangle
/// has the distances there, the first triangle of the piece first.
fn paint(
    surface: &Surface,
    metres: &[Vec2],
    piece: &Piece,
    by_metre: f64,
    ink: &Ink,
    looks: &mut u64,
) -> Result<Vec<[u8; 2]>, NotPainted> {
    let [width, height] = piece.size.map(|it| it as usize);
    let mut bytes = vec![FAR; width * height];
    let mut known = vec![false; width * height];
    let Some(first) = ink.first else {
        return Ok(bytes);
    };
    for &t in &piece.triangles {
        let triangle = surface.triangles[t as usize];
        let corners = local(triangle, metres, piece.start, by_metre);
        let places = triangle.map(|corner| {
            ink.world
                .transform_point3(surface.positions[corner as usize])
        });
        for (at, _, weights) in middles(corners, piece.size, looks)? {
            if known[at] {
                continue;
            }
            let weights = weights.map(|weight| weight as f32);
            let place = places[0] * weights[0] + places[1] * weights[1] + places[2] * weights[2];
            let away = ink.masks.away(first + t as usize, place, weights);
            bytes[at] = away.map(|away| ink.byte(away));
            known[at] = true;
        }
    }
    margin(&mut bytes, &mut known, width, height);
    Ok(bytes)
}

/// Gives each texel within [`MARGIN`] of a known one the mean of the known ones around it, a ring
/// after the other.
fn margin(bytes: &mut [[u8; 2]], known: &mut [bool], width: usize, height: usize) {
    for _ in 0..MARGIN {
        let mut given = Vec::new();
        for y in 0..height {
            for x in 0..width {
                if known[y * width + x] {
                    continue;
                }
                let (mut sum, mut count) = ([0_u32; 2], 0_u32);
                for ny in y.saturating_sub(1)..(y + 2).min(height) {
                    for nx in x.saturating_sub(1)..(x + 2).min(width) {
                        let near = ny * width + nx;
                        if known[near] {
                            sum[0] += u32::from(bytes[near][0]);
                            sum[1] += u32::from(bytes[near][1]);
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    // Within a byte: a mean of bytes.
                    let mean = sum.map(|sum| ((sum + count / 2) / count) as u8);
                    given.push((y * width + x, mean));
                }
            }
        }
        for (at, mean) in given {
            bytes[at] = mean;
            known[at] = true;
        }
    }
}
