//! Where the surface bends: outwards, an edge, or inwards, a hollow.

use std::f64::consts::{PI, TAU};

use glam::DVec3;

use super::{Kind, Line, Stopped, Work, strength};
use crate::shape::{CROWD, Edge, Groups, NONE, Shape};

/// How far on each side of a bend the next ones count with it: a share of the diagonal of the model.
/// So an edge made of a few narrow faces is one. More for a hollow: a wide one is still one, when an
/// edge as wide would make one of a whole round leg.
const WIDTH: f64 = 0.007;
const WIDTH_OF_HOLLOW: f64 = 0.014;
/// The faces crossed at most on each side of a bend.
const STEPS: usize = 64;
/// A bend under this, in radians, begins nothing: `STEPS` of them on each side are no edge.
const LEAST: f64 = 0.003;
/// Two faces nearer than this, in radians, are one on the other.
const CLOSED: f64 = 1e-3;
/// Where more than two faces meet, those that bend less than this are the same piece.
const SAME: f64 = 0.5;

/// What is on the other side of each side of each face, three for each face.
pub struct Sides {
    /// The side of the face where the surface goes on, or none.
    pub next: Vec<u32>,
    /// By how much it turns there, in radians: outwards when positive.
    bends: Vec<f32>,
    /// The piece of each face: those that the surface leads to.
    pub pieces: Vec<u32>,
}

/// The side of a face that is between two of its corners, given as in [`Edge`].
fn side_of(edge: &Edge) -> u32 {
    let [a, b] = edge.corners.map(|corner| corner % 3);
    edge.face * 3 + (3 - a - b + 1) % 3
}

impl Sides {
    pub fn new(shape: &Shape, work: &mut Work) -> Result<Self, Stopped> {
        let count = shape.faces.len();
        let mut groups = Groups::new(count);
        let mut sides = Self {
            next: vec![NONE; count * 3],
            bends: vec![0.0; count * 3],
            pieces: Vec::new(),
        };
        let edges = shape.edges();
        for edge in edges.chunk_by(|a, b| a.points == b.points) {
            work.look()?;
            if edge.len() < 2 || edge.len() > CROWD {
                continue;
            }
            let around: Vec<u32> = edge.iter().map(side_of).collect();
            let nearest: Vec<_> = around
                .iter()
                .map(|&side| first_around(shape, side, &around))
                .collect();
            for (&side, &(next, angle)) in around.iter().zip(&nearest) {
                let back = around.iter().position(|&other| other == next);
                // What is between two faces is empty for both, or for neither.
                if back.is_none_or(|back| nearest[back].0 != side) {
                    continue;
                }
                let bend = angle - PI;
                sides.next[side as usize] = next;
                sides.bends[side as usize] = bend as f32;
                if edge.len() == 2 || bend.abs() < SAME {
                    groups.join(side / 3, next / 3, false);
                }
            }
        }
        sides.pieces = (0..count as u32).map(|face| groups.root(face).0).collect();
        Ok(sides)
    }

    /// The edges and the hollows where faces meet, on a model of this diagonal.
    pub fn lines(
        &self,
        shape: &Shape,
        diagonal: f64,
        work: &mut Work,
    ) -> Result<Vec<Line>, Stopped> {
        let mut lines = Vec::new();
        for (side, &next) in (0..).zip(&self.next) {
            work.look()?;
            let bend = f64::from(self.bends[side as usize]);
            // Each is seen from both faces.
            if next == NONE || next < side || bend.abs() < LEAST {
                continue;
            }
            let kind = if bend > 0.0 { Kind::Edge } else { Kind::Hollow };
            let width = match kind {
                Kind::Edge => diagonal * WIDTH,
                Kind::Hollow => diagonal * WIDTH_OF_HOLLOW,
            };
            let more = self.walk(shape, side, bend.signum(), width, work)?
                + self.walk(shape, next, bend.signum(), width, work)?;
            let strength = strength(bend.abs() + more);
            let Some(triangle) = shape.triangle(side as usize / 3) else {
                continue;
            };
            if strength > 0.0 {
                lines.push(Line {
                    ends: triangle.side(side as usize % 3),
                    kind,
                    strength,
                    faces: [side / 3, next / 3],
                    side,
                });
            }
        }
        Ok(lines)
    }

    /// Goes straight away from the middle of a side, into its face and those after it, and gives the
    /// most the surface turns the same way.
    fn walk(
        &self,
        shape: &Shape,
        side: u32,
        way: f64,
        width: f64,
        work: &mut Work,
    ) -> Result<f64, Stopped> {
        let (mut face, mut from) = (side as usize / 3, side as usize % 3);
        let Some(mut triangle) = shape.triangle(face) else {
            return Ok(0.0);
        };
        let [a, b] = triangle.side(from);
        let mut at = a.midpoint(b);
        let mut towards = triangle.inward(from);
        let mut left = width;
        let (mut turned, mut most) = (0.0_f64, 0.0_f64);
        for _ in 0..STEPS {
            work.look()?;
            // The first of the two other sides on the way.
            let mut out: Option<(usize, f64)> = None;
            for side in (0..3).filter(|&side| side != from) {
                let inward = triangle.inward(side);
                let slope = -towards.dot(inward);
                if slope > 1e-12 {
                    let far = ((at - triangle.corners[side]).dot(inward) / slope).max(0.0);
                    if out.is_none_or(|(_, nearest)| far < nearest) {
                        out = Some((side, far));
                    }
                }
            }
            let Some((side, far)) = out.filter(|(_, far)| *far < left) else {
                break;
            };
            left -= far;
            at += towards * far;
            let next = self.next[face * 3 + side];
            if next == NONE {
                break;
            }
            let Some(beyond) = shape.triangle(next as usize / 3) else {
                break;
            };
            // Only the turn along the way counts.
            let across = -towards.dot(triangle.inward(side));
            turned += way * f64::from(self.bends[face * 3 + side]) * across;
            most = most.max(turned);
            let [a, b] = triangle.side(side);
            let along = (b - a).normalize_or_zero();
            (face, from) = (next as usize / 3, next as usize % 3);
            towards = along * towards.dot(along) + beyond.inward(from) * across;
            triangle = beyond;
        }
        Ok(most)
    }
}

/// Around an edge, the first face met from another one through what is in front of it, and the angle
/// between them.
fn first_around(shape: &Shape, side: u32, around: &[u32]) -> (u32, f64) {
    let of = |side: u32| {
        let triangle = shape.triangle(side as usize / 3)?;
        Some((triangle.inward(side as usize % 3), triangle.normal))
    };
    let mut first = (NONE, f64::INFINITY);
    let Some((inward, normal)) = of(side) else {
        return first;
    };
    for &other in around.iter().filter(|&&other| other != side) {
        let Some((other_inward, other_normal)) = of(other) else {
            continue;
        };
        let (up, ahead) = (other_inward.dot(normal), other_inward.dot(inward));
        let mut angle = up.atan2(ahead);
        if angle < CLOSED {
            angle += TAU;
        }
        // Of many faces, only one that looks at this one closes what is in front of it.
        let towards: DVec3 = normal * angle.cos() - inward * angle.sin();
        let looks = around.len() == 2 || other_normal.dot(towards) < 0.0;
        if looks && angle < first.1 {
            first = (other, angle);
        }
    }
    first
}
