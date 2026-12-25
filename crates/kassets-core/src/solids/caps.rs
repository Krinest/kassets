//! What closes the end of a skin.

use glam::{DVec2, DVec3};

use super::{NEAR, Refusal};

/// An outline that turns in on itself is cut in a time that grows with the cube of its points,
/// and nobody can stop it: the worst one of this size takes 0.14 s on CI.
const MOST: usize = 1_000;

#[derive(Clone, Debug)]
pub(super) enum End {
    /// Left open, or already closed by itself: a point, or an edge.
    Open,
    /// Each side of the ring joined to this point.
    Fan(DVec3),
    /// Triangles between the points of the ring, turned as the ring is.
    Cut(Vec<[u32; 3]>),
}

/// The point in the middle of a ring.
pub(super) fn middle(ring: impl ExactSizeIterator<Item = DVec3>) -> DVec3 {
    let count = ring.len() as f64;
    ring.sum::<DVec3>() / count
}

/// Twice the area of a ring, along the direction from where it turns anticlockwise.
pub(super) fn area(ring: &[DVec3], middle: DVec3) -> DVec3 {
    let next = ring.iter().cycle().skip(1);
    let pairs = ring.iter().zip(next);
    pairs.map(|(&p, &q)| (p - middle).cross(q - middle)).sum()
}

/// What is around the hole that a ring leaves.
pub(super) struct Rim {
    /// The points that are apart, by their place in the ring.
    apart: Vec<u32>,
    points: Vec<DVec3>,
    centre: DVec3,
    /// As [`area`] gives it.
    area: DVec3,
}

/// None when a ring is closed by itself: a point, or an edge.
pub(super) fn rim(ring: &[DVec3]) -> Option<Rim> {
    let mut apart: Vec<u32> = Vec::with_capacity(ring.len());
    for (index, &at) in ring.iter().enumerate() {
        let is_new = |&last: &u32| ring[last as usize].distance(at) >= NEAR;
        if apart.last().is_none_or(is_new) {
            apart.push(index as u32);
        }
    }
    while apart.len() > 1 && ring[apart[apart.len() - 1] as usize].distance(ring[0]) < NEAR {
        apart.pop();
    }
    if apart.len() < 3 {
        return None;
    }
    let points: Vec<DVec3> = apart.iter().map(|&index| ring[index as usize]).collect();
    let centre = middle(points.iter().copied());
    let area = area(&points, centre);
    (area.length() >= NEAR * NEAR).then_some(Rim {
        apart,
        points,
        centre,
        area,
    })
}

pub(super) fn close(ring: &[DVec3]) -> Result<End, Refusal> {
    let Some(rim) = rim(ring) else {
        return Ok(End::Open);
    };
    let Rim {
        apart,
        points,
        centre,
        area,
    } = rim;
    let normal = area.normalize();
    let across = normal.any_orthonormal_vector();
    let up = normal.cross(across);
    let flat = |p: &DVec3| DVec2::new((*p - centre).dot(across), (*p - centre).dot(up));
    let flat: Vec<DVec2> = points.iter().map(flat).collect();
    if flat.len() > 4 && is_seen_from_its_middle(&flat) {
        return Ok(End::Fan(centre));
    }
    if flat.len() > MOST {
        return Err(Refusal::new(format!(
            "an outline that turns in on itself has {MOST} points at most, and here are {}",
            flat.len()
        )));
    }
    let Some(triangles) = cut(&flat) else {
        return Err(Refusal::new("the outline crosses itself"));
    };
    let named = |triangle: [usize; 3]| triangle.map(|index| apart[index]);
    Ok(End::Cut(triangles.into_iter().map(named).collect()))
}

/// Whether every side turns the same way around the origin, and all of them once.
fn is_seen_from_its_middle(ring: &[DVec2]) -> bool {
    let mut turns = 0;
    for (p, q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if p.perp_dot(*q) <= 0.0 {
            return false;
        }
        turns += usize::from(p.y < 0.0 && q.y >= 0.0);
    }
    turns == 1
}

/// Cuts a flat outline that turns anticlockwise into triangles, one corner after another. None when
/// no corner can be cut: it crosses itself.
fn cut(ring: &[DVec2]) -> Option<Vec<[usize; 3]>> {
    let count = ring.len();
    let mut left: Vec<usize> = (0..count).collect();
    let mut triangles = Vec::with_capacity(count - 2);
    let mut at = 0;
    while left.len() > 3 {
        let size = left.len();
        let found = (0..size).map(|step| (at + step) % size).find(|&corner| {
            let [a, b, c] = around(&left, corner);
            is_cut(ring, &left, [a, b, c])
        })?;
        triangles.push(around(&left, found));
        left.remove(found);
        // Not the next one, so that the triangles do not all start from one point.
        at = found + 1;
    }
    let last = [left[0], left[1], left[2]];
    let [a, b, c] = last.map(|index| ring[index]);
    if (b - a).perp_dot(c - a) < -1e-15 {
        return None;
    }
    triangles.push(last);
    Some(triangles)
}

fn around(left: &[usize], corner: usize) -> [usize; 3] {
    let size = left.len();
    [
        left[(corner + size - 1) % size],
        left[corner],
        left[(corner + 1) % size],
    ]
}

/// Whether a corner goes out, with no other point in it nor on its sides.
fn is_cut(ring: &[DVec2], left: &[usize], corner: [usize; 3]) -> bool {
    let [a, b, c] = corner.map(|index| ring[index]);
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    if side(a, b, c) <= 1e-15 {
        return false;
    }
    let is_in = |&index: &usize| {
        let p = ring[index];
        let inside = side(a, b, p) >= 0.0 && side(b, c, p) >= 0.0 && side(c, a, p) >= 0.0;
        inside && !corner.contains(&index)
    };
    !left.iter().any(is_in)
}
