//! What closes the end of a skin.

use glam::{DVec2, DVec3};

use super::{NEAR, Refusal, grouped};

/// An outline that turns in on itself is cut in a time that grows with the cube of its points,
/// and nobody can stop it: the worst one of this size takes 0.14 s on CI. An outline with holes
/// counts the points of all of them: the worst one found takes 0.09 s, the shape made.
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
            "an outline that turns in on itself has {} points at most, and here are {}",
            grouped(MOST as u64),
            grouped(flat.len() as u64)
        )));
    }
    let Some(triangles) = cut(&flat, (0..flat.len()).collect()) else {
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

/// Cuts a flat outline that turns anticlockwise into triangles, one corner after another: `left` is
/// its points, by their place in `ring`. None when no corner can be cut: it crosses itself.
fn cut(ring: &[DVec2], mut left: Vec<usize>) -> Option<Vec<[usize; 3]>> {
    let mut triangles = Vec::with_capacity(left.len().saturating_sub(2));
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

/// Whether an outline with holes may be cut at once.
pub(super) fn at_most_with_holes(count: usize) -> Result<(), Refusal> {
    if count > MOST {
        let (most, count) = (grouped(MOST as u64), grouped(count as u64));
        return Err(Refusal::new(format!(
            "an outline with its holes has {most} points at most, all together, and here are {count}"
        )));
    }
    Ok(())
}

/// Closes a ring that is an outline then its holes, all flat, each ending where `loops` says, and
/// turning the other way from the outline.
pub(super) fn close_holed(ring: &[DVec3], loops: &[usize]) -> Result<End, Refusal> {
    let mut apart: Vec<u32> = Vec::with_capacity(ring.len());
    let mut ends = Vec::with_capacity(loops.len());
    let mut area = DVec3::ZERO;
    let mut start = 0;
    for (index, &end) in loops.iter().enumerate() {
        let Some(rim) = rim(&ring[start..end]) else {
            let what = match index {
                0 => "the outline".to_owned(),
                _ => format!("hole {index}"),
            };
            return Err(Refusal::new(format!("{what} has no area at its ends")));
        };
        apart.extend(rim.apart.iter().map(|&at| start as u32 + at));
        // Those of the holes are against that of the outline.
        area += rim.area;
        ends.push(apart.len());
        start = end;
    }
    at_most_with_holes(apart.len())?;
    let Some(normal) = area.try_normalize() else {
        return Err(Refusal::new("the outline has no area at its ends"));
    };
    let centre = middle(apart[..ends[0]].iter().map(|&at| ring[at as usize]));
    let across = normal.any_orthonormal_vector();
    let up = normal.cross(across);
    let flat = |&at: &u32| {
        let p = ring[at as usize] - centre;
        DVec2::new(p.dot(across), p.dot(up))
    };
    let flat: Vec<DVec2> = apart.iter().map(flat).collect();
    let Some(triangles) = cut_holed(&flat, &ends) else {
        return Err(Refusal::new(
            "the outline or one of its holes crosses itself",
        ));
    };
    let named = |triangle: [usize; 3]| triangle.map(|index| apart[index]);
    Ok(End::Cut(triangles.into_iter().map(named).collect()))
}

/// Cuts a flat outline with holes into triangles, `loops` saying where the outline and each hole end
/// among `points`, whichever way they turn. Each hole is joined to what is around it by a way there
/// and back, from its leftmost point to a point it sees: all is then one outline, that has some
/// points twice and is cut as one. So the triangles only have the points that are there. None when
/// no corner can be cut.
///
/// The holes are apart from each other and from the outline, and in it: nothing here looks.
pub(super) fn cut_holed(points: &[DVec2], loops: &[usize]) -> Option<Vec<[usize; 3]>> {
    let area = |ring: &[usize]| -> f64 {
        let next = ring.iter().cycle().skip(1);
        let pairs = ring.iter().zip(next);
        pairs.map(|(&p, &q)| points[p].perp_dot(points[q])).sum()
    };
    let mut rings: Vec<Vec<usize>> = Vec::with_capacity(loops.len());
    let mut start = 0;
    for &end in loops {
        let mut ring: Vec<usize> = (start..end).collect();
        // The outline turns anticlockwise, and its holes the other way.
        if (area(&ring) > 0.0) != rings.is_empty() {
            ring.reverse();
        }
        rings.push(ring);
        start = end;
    }
    let left_of = |a: usize, b: usize| {
        let (p, q) = (points[a], points[b]);
        p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y))
    };
    let mut holes: Vec<(usize, Vec<usize>)> = rings
        .split_off(1.min(rings.len()))
        .into_iter()
        .filter_map(|ring| {
            let first = (0..ring.len()).min_by(|&a, &b| left_of(ring[a], ring[b]))?;
            Some((first, ring))
        })
        .collect();
    // From the left: those that are not joined yet are never in the way.
    holes.sort_by(|(a, one), (b, other)| left_of(one[*a], other[*b]));
    let mut outline = rings.pop()?;
    for (first, hole) in holes {
        let bridge = bridge(points, &outline, points[hole[first]])?;
        let mut joined = Vec::with_capacity(outline.len() + hole.len() + 2);
        joined.extend_from_slice(&outline[..=bridge]);
        joined.extend_from_slice(&hole[first..]);
        joined.extend_from_slice(&hole[..=first]);
        joined.extend_from_slice(&outline[bridge..]);
        outline = joined;
    }
    cut(points, outline)
}

/// Where in an outline that turns anticlockwise a hole is joined, from its leftmost point `from`: a
/// point of the outline that it sees, to its left.
fn bridge(points: &[DVec2], outline: &[usize], from: DVec2) -> Option<usize> {
    let count = outline.len();
    let at = |index: usize| points[outline[index % count]];
    // The nearest side that the line to the left goes through. From inside, it goes down.
    let mut nearest = f64::NEG_INFINITY;
    let mut found = None;
    for index in 0..count {
        let (p, q) = (at(index), at(index + 1));
        if from.y <= p.y && from.y >= q.y && q.y != p.y {
            let x = p.x + (from.y - p.y) * (q.x - p.x) / (q.y - p.y);
            if x <= from.x && x > nearest {
                nearest = x;
                found = Some(if p.x < q.x {
                    index
                } else {
                    (index + 1) % count
                });
            }
        }
    }
    let mut best = found?;
    // Its end that is farther to the left may be hidden by points in the triangle between them: the
    // one that is nearest to the line, and that the hole is in front of, is seen.
    let corners = [from, DVec2::new(nearest, from.y), at(best)];
    let left = at(best).x;
    let mut least = f64::INFINITY;
    for index in 0..count {
        let p = at(index);
        if p.x >= from.x || p.x < left || !is_in_triangle(corners, p) {
            continue;
        }
        let tan = (from.y - p.y).abs() / (from.x - p.x);
        let is_better = tan < least || (tan == least && p.x > at(best).x);
        if is_better && sees(points, outline, index, from) {
            (best, least) = (index, tan);
        }
    }
    Some(best)
}

/// Whether a triangle holds a point, on its sides too, whichever way it turns.
fn is_in_triangle([a, b, c]: [DVec2; 3], p: DVec2) -> bool {
    let sides = [
        (b - a).perp_dot(p - a),
        (c - b).perp_dot(p - b),
        (a - c).perp_dot(p - c),
    ];
    sides.iter().all(|&side| side >= 0.0) || sides.iter().all(|&side| side <= 0.0)
}

/// Whether the way from a point of an outline that turns anticlockwise to `to` starts inside it.
fn sees(points: &[DVec2], outline: &[usize], index: usize, to: DVec2) -> bool {
    let count = outline.len();
    let around = [index + count - 1, index, index + 1];
    let [before, at, after] = around.map(|index| points[outline[index % count]]);
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    if side(before, at, after) > 0.0 {
        side(at, after, to) >= 0.0 && side(at, before, to) <= 0.0
    } else {
        side(at, before, to) <= 0.0 || side(at, after, to) >= 0.0
    }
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
