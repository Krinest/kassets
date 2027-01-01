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

// These decide the volumes that `ONCE` in `several.rs` follows: its word goes up with them.
/// So many columns at least along X, and along Z.
const ACROSS: usize = 256;
/// The looks of one slab of columns along Z, whose crossings are held together: some tens of megabytes. Past it,
/// nothing is measured.
const MOST_IN_SLAB: u64 = 1 << 20;
/// In metres: what is held twice over less than this is two bits that touch. It is the thousandth of a millimetre
/// that a file keeps of a point.
const TOUCH: f64 = 1e-6;

/// What two bits of a piece or more hold at the same place: the volume, and the sum of the volume times the place.
pub(super) struct Shared {
    pub volume: f64,
    pub moment: DVec3,
}

/// Why what is shared is not measured.
pub(super) enum NotMeasured {
    /// The columns would take more looks than are left, or more than [`MOST_IN_SLAB`] in one slab.
    TooMuch,
    Stopped,
}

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

/// A triangle over some columns: the rank of its bit among those that are there, its rank in that bit, and the
/// columns along X and Z.
struct Over {
    bit: u32,
    rank: u32,
    along_x: Range<usize>,
    along_z: Range<usize>,
}

/// What the bits of a piece share, in the order of the bits. None when their shapes only touch, or have nothing
/// that is there twice. What the columns take is taken from `looks`, and nothing when they would take more.
pub(super) fn shared(
    bits: &[Bit],
    looks: &mut u64,
    go_on: &dyn Fn() -> bool,
) -> Result<Option<Shared>, NotMeasured> {
    let mut all: Vec<(u32, Placed)> = Vec::with_capacity(bits.len());
    for bit in bits {
        if !go_on() {
            return Err(NotMeasured::Stopped);
        }
        all.push((bit.of, placed(&bit.shape)));
    }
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

    // The looks of each slab, from what comes in and goes out at each, before anything is held.
    let mut over: Vec<Over> = Vec::new();
    let mut comes = vec![0_u64; xs.middles.len()];
    let mut goes = vec![0_u64; xs.middles.len() + 1];
    let mut total = 0_u64;
    for (bit, it) in (0_u32..).zip(&there) {
        for (rank, triangle) in (0_u32..).zip(&it.triangles) {
            let [along_x, along_z] = covered(triangle, [&xs, &zs]);
            if along_x.is_empty() || along_z.is_empty() {
                continue;
            }
            let count = along_z.len() as u64;
            comes[along_x.start] += count;
            goes[along_x.end] += count;
            total = total.saturating_add(count.saturating_mul(along_x.len() as u64));
            over.push(Over {
                bit,
                rank,
                along_x,
                along_z,
            });
        }
    }
    let mut in_slab = 0_u64;
    let mut most = 0_u64;
    for (come, go) in comes.iter().zip(&goes) {
        in_slab += *come;
        in_slab -= *go;
        most = most.max(in_slab);
    }
    if total > *looks || most > MOST_IN_SLAB {
        return Err(NotMeasured::TooMuch);
    }
    *looks -= total;

    // One slab at a time: what each bit holds of each of its columns, by the rank of the column, from where it goes
    // in to where it goes out, then what is held twice there.
    over.sort_by_key(|it| it.along_x.start);
    let (mut next, mut slab) = (0, Vec::new());
    let mut crossed: Vec<(u32, u32, f64)> = Vec::new();
    let mut held: Vec<(u32, f64, f64)> = Vec::new();
    let (mut volume, mut moment) = (0.0, DVec3::ZERO);
    for x in 0..xs.middles.len() {
        if !go_on() {
            return Err(NotMeasured::Stopped);
        }
        slab.retain(|&at: &usize| over[at].along_x.end > x);
        while next < over.len() && over[next].along_x.start == x {
            slab.push(next);
            next += 1;
        }
        crossed.clear();
        for &at in &slab {
            let Over {
                bit, rank, along_z, ..
            } = &over[at];
            let triangle = &there[*bit as usize].triangles[*rank as usize];
            for z in along_z.clone() {
                if let Some(y) = crossing(triangle, [xs.middles[x], zs.middles[z]]) {
                    crossed.push((*bit, z as u32, y));
                }
            }
        }
        crossed.sort_by(|one, other| {
            let by_column = (one.0, one.1).cmp(&(other.0, other.1));
            by_column.then(one.2.total_cmp(&other.2))
        });
        held.clear();
        for column in crossed.chunk_by(|one, other| (one.0, one.1) == (other.0, other.1)) {
            // Gone in and not out: that bit is not closed there, or its skins cross, and holds nothing of it.
            let (lengths, rest) = column.as_chunks::<2>();
            if rest.is_empty() {
                held.extend(lengths.iter().map(|[into, out]| (into.1, into.2, out.2)));
            }
        }
        held.sort_by(|one, other| {
            let by_column = one.0.cmp(&other.0);
            by_column
                .then(one.1.total_cmp(&other.1))
                .then(one.2.total_cmp(&other.2))
        });
        for column in held.chunk_by(|one, other| one.0 == other.0) {
            let z = column[0].0 as usize;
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

/// The columns from `low` to `high`: evenly, with the `corners` that are between them.
fn columns(low: f64, high: f64, corners: impl Iterator<Item = f64>) -> Columns {
    let step = (high - low) / ACROSS as f64;
    let even = (0..ACROSS).map(|at| low + step * at as f64);
    let within = corners.filter(|it| *it > low && *it < high);
    let mut lines: Vec<f64> = even.chain([high]).chain(within).collect();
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::solids::{Budget, Detail, cuboid};

    fn cube() -> Solid {
        cuboid([1.0; 3], 0.0, Detail::Fine, &mut Budget::default()).unwrap()
    }

    #[test]
    fn a_column_crossed_an_odd_number_of_times_counts_nothing_of_that_bit() {
        // Half in the first, a box with a lone triangle inside it, a quarter of a metre up: its skin is not closed.
        let mut open = cube().moved([0.5, 0.0, 0.0]).unwrap();
        let geometry = Arc::get_mut(&mut open.geometry).expect("its own");
        let (first, count) = (geometry.vertices[0], geometry.vertices.len() as u32);
        for [x, z] in [[-0.4, -0.3], [-0.2, -0.3], [-0.4, -0.1]] {
            let mut corner = first;
            corner.place = DVec3::new(x, 0.25, z);
            geometry.vertices.push(corner);
        }
        geometry.triangles.push([count, count + 1, count + 2]);
        let bit = |of, shape| Bit {
            of,
            shape,
            volume: 1.0,
            inside: Vec::new(),
        };
        let bits = [bit(0, cube()), bit(1, open)];
        let mut looks = Budget::default().looks;
        let Ok(Some(found)) = shared(&bits, &mut looks, &|| true) else {
            panic!("nothing shared");
        };
        // Under the triangle, a fiftieth of a square metre, the open box holds nothing, not three quarters of a metre.
        let wanted = 0.5 - 0.02;
        assert!((found.volume - wanted).abs() < 2e-3, "{}", found.volume);
    }
}
