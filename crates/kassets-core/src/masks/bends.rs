//! Where the surface bends: outwards, an edge, or inwards, a hollow.

use std::f64::consts::{PI, TAU};

use glam::DVec3;

use super::space::Triangle;
use super::{FULL, GENTLE, Kind, Line, Stopped, Work, strength};
use crate::shape::{CROWD, Edge, Groups, NONE, Shape};

/// How far on each side of a bend the next ones count with it, shares of the diagonal of the model:
/// in full up to the first, and less and less up to the second, where they count for nothing. So an
/// edge made of a few narrow faces is one, and no bend comes in or goes out at once when the faces
/// get a little wider. More for a hollow: a wide one is still one, when an edge as wide would make
/// one of a whole round leg.
const WIDTHS: [f64; 2] = [0.0052, 0.0088];
const WIDTHS_OF_HOLLOW: [f64; 2] = [0.0126, 0.0189];
/// A bend is worth at most this many times what a round would turn over the widths, if it bent
/// everywhere as here. Without it, the side between the two triangles of a square, which hardly
/// bends, would be all that is beside it.
const SHARE: f64 = 2.0;
/// The faces crossed at most on each side of a bend.
const STEPS: usize = 128;
/// A bend under this, in radians, begins nothing: `STEPS` of them on each side are no edge.
const LEAST: f64 = 0.0015;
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
            let widths = match kind {
                Kind::Edge => WIDTHS,
                Kind::Hollow => WIDTHS_OF_HOLLOW,
            };
            let widths = widths.map(|width| width * diagonal);
            let strength = strength(self.turn(shape, [side, next], bend, widths, work)?);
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

    /// How much the surface turns around a bend, given by its two sides, the same way as the bend.
    fn turn(
        &self,
        shape: &Shape,
        sides: [u32; 2],
        bend: f64,
        widths: [f64; 2],
        work: &mut Work,
    ) -> Result<f64, Stopped> {
        let own = bend.abs();
        let narrow = sides.map(|side| first_width(shape, side));
        let most = SHARE * (widths[0] + widths[1]) * own / narrow[0].min(narrow[1]);
        // Neither gives a line, and nothing is more than one in full.
        if own >= FULL || most <= GENTLE {
            return Ok(own);
        }
        let most = most.min(FULL);
        let mut turn = own;
        for side in sides {
            if turn < most {
                turn += self.walk(shape, side, bend.signum(), widths, most - turn, work)?;
            }
        }
        Ok(turn.min(most).max(own))
    }

    /// Goes straight away from the middle of a side, into its face and those after it, and gives the
    /// most the surface turns the same way. It stops once it has found `enough`.
    fn walk(
        &self,
        shape: &Shape,
        side: u32,
        way: f64,
        [near, far]: [f64; 2],
        enough: f64,
        work: &mut Work,
    ) -> Result<f64, Stopped> {
        let (mut face, mut from) = (side as usize / 3, side as usize % 3);
        let Some(mut triangle) = shape.triangle(face) else {
            return Ok(0.0);
        };
        let (mut at, mut towards) = start(&triangle, from);
        let mut gone = 0.0;
        let (mut turned, mut most) = (0.0_f64, 0.0_f64);
        for _ in 0..STEPS {
            work.look()?;
            let Some((side, long)) = way_out(&triangle, from, at, towards) else {
                break;
            };
            gone += long;
            if gone >= far || most >= enough {
                break;
            }
            at += towards * long;
            let next = self.next[face * 3 + side];
            if next == NONE {
                break;
            }
            let Some(beyond) = shape.triangle(next as usize / 3) else {
                break;
            };
            // Only the turn along the way counts.
            let across = -towards.dot(triangle.inward(side));
            let counts = ((far - gone) / (far - near)).min(1.0);
            turned += way * f64::from(self.bends[face * 3 + side]) * across * counts;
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

/// The middle of a side, and the way straight into the face from there.
fn start(triangle: &Triangle, side: usize) -> (DVec3, DVec3) {
    let [a, b] = triangle.side(side);
    (a.midpoint(b), triangle.inward(side))
}

/// The first of the two other sides on a way through a face, and how far it is.
fn way_out(triangle: &Triangle, from: usize, at: DVec3, towards: DVec3) -> Option<(usize, f64)> {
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
    out
}

/// How far the surface goes on without a side, straight away from the middle of this one.
fn first_width(shape: &Shape, side: u32) -> f64 {
    let from = side as usize % 3;
    let out = shape.triangle(side as usize / 3).and_then(|triangle| {
        let (at, towards) = start(&triangle, from);
        way_out(&triangle, from, at, towards)
    });
    out.map_or(f64::INFINITY, |(_, far)| far)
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
