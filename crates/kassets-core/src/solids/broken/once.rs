//! The matter that the bits of one piece share, where their shapes go into each other: it is counted once. See
//! `docs/broken.md`.
//!
//! It is found along columns parallel to Y, over the place where the boxes of two bits of two shapes go into each
//! other: each bit holds some lengths of each column, and what is held twice there is shared. The lines between the
//! columns are evenly spread, with the corners of the bits there: the matter of boxes along the axes is then measured
//! to the rounding of the sums. All goes in 64 bits, in an order that is fixed, so every machine finds the same.

use std::ops::Range;

use glam::DVec3;

use super::super::Solid;
use super::several::Bit;

/// So many columns at least along X, and along Z.
const ACROSS: usize = 256;
/// The corners of the bits are lines between the columns too, up to so many along each axis.
const MOST_CORNERS: usize = 256;
/// What the columns may take: a triangle over a column is a look. Past it, nothing is measured.
const MOST_LOOKS: u64 = 1 << 26;
/// In metres: what is held twice over less than this is two bits that touch. It is the thousandth of a millimetre
/// that a file keeps of a point.
const TOUCH: f64 = 1e-6;

/// What two bits of a piece or more hold at the same place: the volume, and the sum of the volume times the place.
pub(super) struct Shared {
    pub volume: f64,
    pub moment: DVec3,
}

/// The columns would take more than [`MOST_LOOKS`].
pub(super) struct TooMuch;

/// A bit where it is in its part.
struct Placed {
    /// Its box, low and high.
    ends: [DVec3; 2],
    triangles: Vec<[DVec3; 3]>,
}

/// The lines between the columns along one axis: the middle of each column and its width.
struct Columns {
    middles: Vec<f64>,
    widths: Vec<f64>,
}

/// What the bits of a piece share, in the order of the bits. None when their shapes only touch, or have nothing
/// that is there twice.
pub(super) fn shared(bits: &[Bit]) -> Result<Option<Shared>, TooMuch> {
    let all: Vec<(u32, Placed)> = bits
        .iter()
        .map(|bit| (bit.of, placed(&bit.shape)))
        .collect();
    // Two bits of one shape only touch.
    let mut within: Option<[DVec3; 2]> = None;
    for (at, (of, one)) in all.iter().enumerate() {
        for (_, other) in all[at + 1..].iter().filter(|(its, _)| its != of) {
            let Some([low, high]) = meet(one.ends, other.ends) else {
                continue;
            };
            within = Some(match within {
                Some([was_low, was_high]) => [was_low.min(low), was_high.max(high)],
                None => [low, high],
            });
        }
    }
    let Some([low, high]) = within else {
        return Ok(None);
    };
    let is_over = |it: &&Placed| {
        let [its_low, its_high] = it.ends;
        its_low.x < high.x && its_high.x > low.x && its_low.z < high.z && its_high.z > low.z
    };
    let there: Vec<&Placed> = all.iter().map(|(_, it)| it).filter(is_over).collect();
    let corners = || there.iter().flat_map(|it| it.triangles.iter().flatten());
    let xs = columns(low.x, high.x, corners().map(|it| it.x));
    let zs = columns(low.z, high.z, corners().map(|it| it.z));
    let triangles = there.iter().flat_map(|it| &it.triangles);
    let looks = triangles.map(|triangle| {
        let [along_x, along_z] = covered(triangle, [&xs, &zs]);
        (along_x.len() * along_z.len()) as u64
    });
    if looks.sum::<u64>() > MOST_LOOKS {
        return Err(TooMuch);
    }

    // What each bit holds of each column, by the rank of the column, from where it goes in to where it goes out.
    let count = zs.middles.len();
    let mut held: Vec<(usize, f64, f64)> = Vec::new();
    let mut crossed: Vec<(usize, f64)> = Vec::new();
    for bit in &there {
        crossed.clear();
        for triangle in &bit.triangles {
            let [along_x, along_z] = covered(triangle, [&xs, &zs]);
            for x in along_x {
                for z in along_z.clone() {
                    let column = [xs.middles[x], zs.middles[z]];
                    if let Some(y) = crossing(triangle, column) {
                        crossed.push((x * count + z, y));
                    }
                }
            }
        }
        crossed.sort_by(|one, other| one.0.cmp(&other.0).then(one.1.total_cmp(&other.1)));
        for column in crossed.chunk_by(|one, other| one.0 == other.0) {
            let (lengths, _) = column.as_chunks::<2>();
            held.extend(lengths.iter().map(|[into, out]| (into.0, into.1, out.1)));
        }
    }
    held.sort_by(|one, other| {
        let by_column = one.0.cmp(&other.0);
        by_column
            .then(one.1.total_cmp(&other.1))
            .then(one.2.total_cmp(&other.2))
    });

    let (mut volume, mut moment) = (0.0, DVec3::ZERO);
    for column in held.chunk_by(|one, other| one.0 == other.0) {
        let (x, z) = (column[0].0 / count, column[0].0 % count);
        let area = xs.widths[x] * zs.widths[z];
        let mut end = column[0].2;
        for &(_, from, to) in &column[1..] {
            let top = to.min(end);
            if top - from > TOUCH {
                let own = (top - from) * area;
                volume += own;
                moment += DVec3::new(xs.middles[x], (from + top) / 2.0, zs.middles[z]) * own;
            }
            end = end.max(to);
        }
    }
    Ok((volume > 0.0).then_some(Shared { volume, moment }))
}

/// Whether two shapes of a part go into each other, by their boxes: only then may their pieces share something.
pub(super) fn go_into_each_other(shapes: &[Solid]) -> bool {
    let all: Vec<[DVec3; 2]> = shapes
        .iter()
        .map(|shape| box_of(&points_of(shape)))
        .collect();
    let mut pairs = all.iter().enumerate();
    pairs.any(|(at, one)| {
        all[at + 1..]
            .iter()
            .any(|other| meet(*one, *other).is_some())
    })
}

/// Where two boxes go into each other by more than [`TOUCH`] along each axis.
fn meet(
    [one_low, one_high]: [DVec3; 2],
    [other_low, other_high]: [DVec3; 2],
) -> Option<[DVec3; 2]> {
    let (low, high) = (one_low.max(other_low), one_high.min(other_high));
    ((high - low).min_element() > TOUCH).then_some([low, high])
}

fn placed(shape: &Solid) -> Placed {
    let points = points_of(shape);
    let triangles = shape.geometry.triangles.iter();
    let triangles = triangles.map(|triangle| triangle.map(|at| points[at as usize]));
    Placed {
        ends: box_of(&points),
        triangles: triangles.collect(),
    }
}

/// Its corners, where it is in its part.
fn points_of(shape: &Solid) -> Vec<DVec3> {
    let vertices = shape.geometry.vertices.iter();
    vertices.map(|it| shape.place.point(it.place)).collect()
}

/// Low and high.
fn box_of(points: &[DVec3]) -> [DVec3; 2] {
    let far = [DVec3::INFINITY, DVec3::NEG_INFINITY];
    points
        .iter()
        .fold(far, |[low, high], it| [low.min(*it), high.max(*it)])
}

/// The columns from `low` to `high`: evenly, with the `corners` that are between them when they are not too many.
fn columns(low: f64, high: f64, corners: impl Iterator<Item = f64>) -> Columns {
    let mut corners: Vec<f64> = corners.filter(|it| *it > low && *it < high).collect();
    corners.sort_by(f64::total_cmp);
    corners.dedup();
    let step = (high - low) / ACROSS as f64;
    let even = (0..ACROSS).map(|at| low + step * at as f64);
    let mut lines: Vec<f64> = even.chain([high]).collect();
    if corners.len() <= MOST_CORNERS {
        lines.extend(corners);
    }
    lines.sort_by(f64::total_cmp);
    lines.dedup();
    let pairs = lines.windows(2);
    Columns {
        middles: pairs.clone().map(|it| (it[0] + it[1]) / 2.0).collect(),
        widths: pairs.map(|it| it[1] - it[0]).collect(),
    }
}

/// The columns whose middles are under a triangle, along X and along Z.
fn covered(triangle: &[DVec3; 3], [xs, zs]: [&Columns; 2]) -> [Range<usize>; 2] {
    let within = |columns: &Columns, axis: usize| {
        let ends = triangle.map(|it| it[axis]);
        let low = ends.into_iter().fold(f64::INFINITY, f64::min);
        let high = ends.into_iter().fold(f64::NEG_INFINITY, f64::max);
        let from = columns.middles.partition_point(|it| *it < low);
        from..columns.middles.partition_point(|it| *it <= high)
    };
    [within(xs, 0), within(zs, 2)]
}

/// Where the column at this place along X and Z goes through a triangle, along Y. One that is on an edge or a corner is
/// as if it were a little beside it, the same way for every triangle: it goes through one of the two triangles of an
/// edge, and through both or none where the surface turns back, so each bit is gone in and out of in turn.
fn crossing([a, b, c]: &[DVec3; 3], column: [f64; 2]) -> Option<f64> {
    let sides = [side(b, c, column), side(c, a, column), side(a, b, column)];
    let is_left = sides.map(|(_, is_left)| is_left);
    if is_left != [true; 3] && is_left != [false; 3] {
        return None;
    }
    let [wa, wb, wc] = sides.map(|(weight, _)| weight);
    let sum = wa + wb + wc;
    (sum != 0.0).then(|| (wa * a.y + wb * b.y + wc * c.y) / sum)
}

/// How far the column is on the left of the edge from `from` to `to`, seen along Y, as twice an area, and whether it
/// is. The number is found from the lower end of the edge, so the two triangles of an edge find the same one, of
/// both signs. On the edge, the column is moved by a very little along X, and much less along Z.
fn side(from: &DVec3, to: &DVec3, [x, z]: [f64; 2]) -> (f64, bool) {
    let is_back = (to.x, to.z) < (from.x, from.z);
    let (from, to) = if is_back { (to, from) } else { (from, to) };
    let value = (to.x - from.x) * (z - from.z) - (to.z - from.z) * (x - from.x);
    let is_left = match value != 0.0 {
        true => value > 0.0,
        false if to.z != from.z => to.z < from.z,
        false => to.x > from.x,
    };
    match is_back {
        true => (-value, !is_left),
        false => (value, is_left),
    }
}
