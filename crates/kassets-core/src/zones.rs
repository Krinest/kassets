//! A zone of a model, chosen on its shape: what the file does not tell apart, a click does.
//!
//! [`Shape`] is a mesh seen as a skin: which face touches which, and how hard it is to go from one
//! to the other. A [`Region`] grows on it from a click, and a brush paints on it. Both give
//! [`Weights`], which add to each other and take away from each other. `docs/zones.md` says what
//! was measured, and where it fails.
//!
//! # A weight for each corner of a triangle
//!
//! Not for each vertex: where two faces meet at a hard edge and share their vertices, the zone has
//! to stop on the edge, and a vertex is on both sides. No face is ever cut.
//!
//! # A zone that is kept
//!
//! It is kept as what was done, in [`Steps`], and not as its weights: they are found again on any mesh
//! of the same shape. [`put()`] does it, and makes a part of the model of each zone of the changes.

mod nearest;
mod put;
mod steps;

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

use glam::{DVec3, Vec3};

pub use crate::shape::Shape;
pub use put::{Unfound, Worked, on, owners, put};
pub use steps::{MOST_PLACES, MOST_STEPS, Step, Steps};

/// The zones of a model.
pub const MOST_ZONES: usize = 64;

/// How far before the limit of a region its border begins, and how far after it ends: a share of
/// the limit.
const BORDER: f32 = 0.1;
/// The limit at the end of the reach, for the farthest face to be before the border.
const WHOLE: f32 = 1.12;

/// What the first reach looks at on each side of a limit, in radians of hollow, and the share of
/// the limit that adds to it.
const WINDOW: f32 = 0.05;
const WINDOW_SHARE: f32 = 0.1;
/// What the first region may take of the loose piece.
const LEAST: f64 = 0.01;
const MOST: f64 = 0.6;
/// A region that grows by more than this over the window is not held by a hollow.
const HELD: f64 = 0.6;
/// How much a large region has to be better held than a small one.
const LARGER: f64 = 0.3;

/// The brush is soft from this share of its radius to its edge.
const SOFT_FROM: f32 = 0.5;
/// The brush stops at a face turned away from the one under it: the cosine of the angle.
const TURNED: f32 = -0.2;

/// A point of a shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The rank of the triangle, counting through the surfaces in the order they were given.
    pub face: usize,
    /// In the space of the model.
    pub point: Vec3,
}

/// How much each corner of each triangle is in a zone, from 0 to 1. The triangles are in the order
/// of the surfaces the shape was made of, and the corners in the one of the triangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Weights(Vec<[f32; 3]>);

impl Weights {
    pub fn corners(&self) -> &[[f32; 3]] {
        &self.0
    }

    /// What is in either.
    pub fn add(&mut self, other: &Self) {
        self.mix(other, f32::max);
    }

    /// What is not in the other.
    pub fn take_away(&mut self, other: &Self) {
        self.mix(other, |own, other| own.min(1.0 - other));
    }

    fn mix(&mut self, other: &Self, by: impl Fn(f32, f32) -> f32) {
        for (own, other) in self.0.iter_mut().zip(&other.0) {
            for (own, other) in own.iter_mut().zip(other) {
                *own = by(*own, *other);
            }
        }
    }
}

/// What a click may take: how hard it is to reach each corner from it. It is found once, and the
/// reach only reads it.
#[derive(Clone, Debug)]
pub struct Region {
    /// Infinite where the surface does not lead.
    costs: Vec<[f32; 3]>,
    farthest: f32,
    first_reach: f32,
}

impl Region {
    /// The reach to begin with: where going further takes the least more. 1 when no hollow holds
    /// anything.
    pub fn first_reach(&self) -> f32 {
        self.first_reach
    }

    /// The region at a reach from 0, nothing, to 1, the whole loose piece. Each one holds those
    /// before it.
    pub fn weights(&self, reach: f32) -> Weights {
        // What is not a number is nothing.
        let reach = if reach > 0.0 { reach.min(1.0) } else { 0.0 };
        let limit = self.farthest * WHOLE * reach * reach;
        let (from, to) = (limit * (1.0 - BORDER), limit * (1.0 + BORDER));
        let weight = |cost: f32| {
            if reach > 0.0 && cost <= from {
                1.0
            } else if cost >= to {
                0.0
            } else {
                1.0 - smooth((cost - from) / (to - from))
            }
        };
        Weights(self.costs.iter().map(|face| face.map(weight)).collect())
    }
}

impl Shape {
    /// Where a line first meets the surface, seen from either side.
    pub fn hit(&self, from: Vec3, towards: Vec3) -> Option<Spot> {
        let (from, towards) = (from.as_dvec3(), towards.as_dvec3());
        let hits = (0..self.faces.len()).filter_map(|face| {
            let along = meets(self.corners(face)?, (from, towards), 0.0)?;
            Some((face, along))
        });
        let (face, along) = hits.min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(Spot {
            face,
            point: (from + towards * along).as_vec3(),
        })
    }

    /// The region that grows from a point of this shape.
    pub fn region(&self, spot: Spot) -> Region {
        let costs = self.costs(spot.face).0;
        // A corner has the mean of the faces that go on smoothly around it.
        let mut around = vec![(0.0_f32, 0.0_f32); self.faces.len() * 3];
        for (face, &cost) in self.faces.iter().zip(&costs) {
            if face.is_whole() && cost.is_finite() {
                for joint in face.joints {
                    let (sum, count) = &mut around[joint as usize];
                    *sum += cost;
                    *count += 1.0;
                }
            }
        }
        let of_corner = |joint: u32| match around.get(joint as usize) {
            Some(&(sum, count)) if count > 0.0 => sum / count,
            _ => f32::INFINITY,
        };
        let finite = costs.iter().copied().filter(|cost| cost.is_finite());
        let farthest = finite.fold(0.0, f32::max);
        let first_reach = match self.best_held(&costs) {
            Some(limit) => (limit / (farthest * WHOLE)).sqrt().min(1.0),
            None => 1.0,
        };
        Region {
            costs: self.faces.iter().map(|f| f.joints.map(of_corner)).collect(),
            farthest,
            first_reach,
        }
    }

    /// The least it costs to go from a face to each other one, and how many times a face was looked
    /// at: never more than there are links, and one.
    fn costs(&self, from: usize) -> (Vec<f32>, usize) {
        let mut costs = vec![f32::INFINITY; self.faces.len()];
        costs[from] = 0.0;
        // The bits of numbers that are not negative are in the order of the numbers.
        let mut next = BinaryHeap::from([Reverse((0.0_f32.to_bits(), from as u32))]);
        let mut looks = 0;
        while let Some(Reverse((bits, face))) = next.pop() {
            looks += 1;
            let cost = f32::from_bits(bits);
            if cost > costs[face as usize] {
                continue;
            }
            for link in self.links_of(face as usize) {
                let through = cost + link.cost;
                let known = &mut costs[link.to as usize];
                if through < *known {
                    *known = through;
                    next.push(Reverse((through.to_bits(), link.to)));
                }
            }
        }
        (costs, looks)
    }

    /// The limit around which the region grows the least, if one is held by a hollow.
    fn best_held(&self, costs: &[f32]) -> Option<f32> {
        let reached = costs.iter().copied().zip(self.areas.iter().copied());
        let mut reached: Vec<(f32, f64)> = reached.filter(|face| face.0.is_finite()).collect();
        reached.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        // The area of the faces before each one.
        let mut before = Vec::with_capacity(reached.len() + 1);
        let mut all = 0.0_f64;
        before.push(all);
        for (_, area) in &reached {
            all += *area;
            before.push(all);
        }
        let (mut low, mut high) = (0, 0);
        let mut best = None;
        let mut least = f64::INFINITY;
        for (rank, pair) in reached.windows(2).enumerate() {
            let limit = f32::midpoint(pair[0].0, pair[1].0);
            let window = WINDOW + WINDOW_SHARE * limit;
            while high < reached.len() && reached[high].0 <= limit + window {
                high += 1;
            }
            while low < reached.len() && reached[low].0 <= limit - window {
                low += 1;
            }
            let taken = before[rank + 1];
            let growth = (before[high] - before[low]) / taken;
            let share = taken / all;
            let score = growth + LARGER * share;
            let fits = (LEAST..=MOST).contains(&share) && growth <= HELD;
            if fits && score < least {
                least = score;
                best = Some(limit);
            }
        }
        best
    }

    /// Nothing of this shape: what a zone or a stroke begins with.
    pub fn nothing(&self) -> Weights {
        Weights(vec![[0.0; 3]; self.faces.len()])
    }

    /// Adds to a stroke what a ball around a point touches, going along the surface: neither what is
    /// behind, nor what is only near. A face too large for the ball to hold a corner of it is taken
    /// whole when it is the one under the brush. Gives how many faces were looked at.
    pub fn brush(&self, spot: Spot, radius: f32, stroke: &mut Weights) -> usize {
        if radius.is_nan() || radius <= 0.0 {
            return 0;
        }
        let centre = spot.point.as_dvec3();
        let under = &self.faces[spot.face];
        let mut seen = HashSet::from([spot.face]);
        let mut next = vec![spot.face];
        while let Some(face) = next.pop() {
            let Some(corners) = self.corners(face) else {
                continue;
            };
            let mut weights = corners.map(|corner| {
                let far = (corner.distance(centre) / f64::from(radius)) as f32;
                1.0 - smooth((far - SOFT_FROM) / (1.0 - SOFT_FROM))
            });
            if face == spot.face && weights.iter().all(|&weight| weight < 0.5) {
                weights = [1.0; 3];
            }
            for (own, weight) in stroke.0[face].iter_mut().zip(weights) {
                *own = own.max(weight);
            }
            for link in self.links_of(face) {
                let to = link.to as usize;
                let turned = self.faces[to].normal.dot(under.normal) < TURNED;
                if !turned && self.touches(to, centre, radius) && seen.insert(to) {
                    next.push(to);
                }
            }
        }
        seen.len()
    }

    /// Whether a ball touches an edge of a face: it is by an edge that one goes to it.
    fn touches(&self, face: usize, centre: DVec3, radius: f32) -> bool {
        self.corners(face).is_some_and(|[a, b, c]| {
            [(a, b), (b, c), (c, a)].into_iter().any(|(from, to)| {
                let along = to - from;
                let share = (centre - from).dot(along) / along.length_squared();
                let nearest = from + along * share.clamp(0.0, 1.0);
                nearest.distance(centre) <= f64::from(radius)
            })
        })
    }
}

/// How far along a line it meets a triangle, or passes beside it by no more than `slack`, a share of its
/// sides: a line on the edge of two triangles may miss both by what is rounded.
pub(crate) fn meets(
    [a, b, c]: [DVec3; 3],
    (from, towards): (DVec3, DVec3),
    slack: f64,
) -> Option<f64> {
    let (ab, ac) = (b - a, c - a);
    let across = towards.cross(ac);
    let slope = ab.dot(across);
    if slope == 0.0 {
        return None;
    }
    let to_corner = from - a;
    let u = to_corner.dot(across) / slope;
    let turned = to_corner.cross(ab);
    let v = towards.dot(turned) / slope;
    let along = ac.dot(turned) / slope;
    let inside = u >= -slack && v >= -slack && u + v <= 1.0 + slack;
    (inside && along >= 0.0 && along.is_finite()).then_some(along)
}

/// From 0 to 1, without a corner at either end.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[cfg(test)]
mod tests {
    use glam::Mat4;

    use super::*;
    use crate::model::Surface;

    /// The work is counted, not timed: the machine of the tests is slow and shared.
    #[test]
    fn a_mesh_of_a_million_faces_answers_in_time() {
        const SIDE: u32 = 708;
        let count = (SIDE * SIDE * 2) as usize;
        let mut surface = Surface::default();
        for z in 0..=SIDE {
            for x in 0..=SIDE {
                let (x, z) = (x as f32 / 100.0, z as f32 / 100.0);
                let height = 0.1 * (x * 3.0).sin() * (z * 3.0).cos();
                surface.positions.push(Vec3::new(x, height, z));
            }
        }
        for z in 0..SIDE {
            for x in 0..SIDE {
                let a = z * (SIDE + 1) + x;
                let [b, c, d] = [a + SIDE + 1, a + SIDE + 2, a + 1];
                surface.triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
        let shape = Shape::new([&surface], Mat4::IDENTITY);
        // Three neighbours at most for each face: the memory follows the number of faces.
        let links: usize = (0..count).map(|face| shape.links_of(face).len()).sum();
        assert!(count > 1_000_000 && links <= count * 3, "{links} links");

        let from = Vec3::new(3.5, 5.0, 3.5);
        let spot = shape.hit(from, Vec3::NEG_Y).unwrap();
        let (costs, looks) = shape.costs(spot.face);
        assert!(costs.iter().all(|cost| cost.is_finite()));
        // In practice a face is looked at little more than once.
        assert!(looks < count * 2, "{looks} looks");

        let region = shape.region(spot);
        let end = region.weights(1.0);
        assert!(end.corners().iter().all(|face| *face == [1.0; 3]));

        // The brush only looks at what it touches, so a stroke does not pay for the model.
        let mut stroke = shape.nothing();
        shape.brush(spot, 0.1, &mut stroke);
        let painted = stroke.corners().iter().filter(|face| **face != [0.0; 3]);
        assert!((100..2_000).contains(&painted.count()));
    }
}
