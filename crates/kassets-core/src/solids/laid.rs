//! Where the pattern of a material starts on a shape, and how it is turned: what `:lay` asks. See
//! `docs/scripts.md`.
//!
//! The shape stays as it was, its place on its own picture too: a sign is found there, and a pattern goes
//! round a whole number of times. What is asked is kept beside it, and put on the coordinates when they are
//! given.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use glam::{DVec2, DVec3};

use super::skin::Geometry;

/// Two places that are as far but for this, in metres, are as near: the first one is taken, or the last bits
/// of a length would choose.
const AS_NEAR: f64 = 1e-9;

#[derive(Clone, Debug)]
pub(super) struct Laid {
    /// Where the pattern starts, in the space of the points of the shape. None where the shape starts it.
    pub at: Option<DVec3>,
    /// The sine and the cosine of its turn, the other way to a clock on the picture as the shape lays it.
    turn: (f64, f64),
    /// Where it starts on each piece of the picture, by its number.
    starts: Arc<BTreeMap<u32, DVec2>>,
}

impl Laid {
    pub fn new(at: Option<DVec3>, turn: (f64, f64), geometry: &Geometry) -> Self {
        Self {
            at,
            turn,
            starts: Arc::default(),
        }
        .completed(geometry)
    }

    /// With the pieces that a cut added. The others keep the start they have: the place it was found at may
    /// be cut off.
    pub fn completed(&self, geometry: &Geometry) -> Self {
        let mut starts = Arc::clone(&self.starts);
        if let Some(at) = self.at {
            let found = nearest(geometry, at, &starts);
            if !found.is_empty() {
                Arc::make_mut(&mut starts).extend(found);
            }
        }
        Self {
            starts,
            ..self.clone()
        }
    }

    /// The same once the points of the shape moved, `at` with them, each keeping its place on the picture.
    /// When that mirrors, U goes the other way there.
    pub fn moved(&self, at: Option<DVec3>, mirrors: bool) -> Self {
        if !mirrors {
            return Self { at, ..self.clone() };
        }
        let (sin, cos) = self.turn;
        let starts = self.starts.iter();
        let starts = starts.map(|(&piece, start)| (piece, DVec2::new(-start.x, start.y)));
        Self {
            at,
            turn: (-sin, cos),
            starts: Arc::new(starts.collect()),
        }
    }

    /// The same once the points moved and the picture was laid again: it has other pieces.
    pub fn again(&self, at: Option<DVec3>, mirrors: bool, geometry: &Geometry) -> Self {
        let (sin, cos) = self.turn;
        let sin = if mirrors { -sin } else { sin };
        Self::new(at, (sin, cos), geometry)
    }

    /// Where the pattern starts on a piece of the picture.
    pub fn start(&self, piece: u32) -> DVec2 {
        self.starts.get(&piece).copied().unwrap_or(DVec2::ZERO)
    }

    /// A place of the picture, from where the pattern starts, on the pattern once it is turned. V goes down.
    pub fn turned(&self, at: DVec2) -> DVec2 {
        let (sin, cos) = self.turn;
        DVec2::new(cos * at.x - sin * at.y, sin * at.x + cos * at.y)
    }
}

/// For each piece of the picture that is not in `known`, its place that is the nearest to `at` on the shape.
fn nearest(geometry: &Geometry, at: DVec3, known: &BTreeMap<u32, DVec2>) -> HashMap<u32, DVec2> {
    let mut found: HashMap<u32, (f64, DVec2)> = HashMap::new();
    for triangle in &geometry.triangles {
        let corners = triangle.map(|corner| geometry.vertices[corner as usize]);
        let piece = corners[0].piece;
        if known.contains_key(&piece) {
            continue;
        }
        let shares = nearest_on(corners.map(|corner| corner.place), at);
        let (mut place, mut uv) = (DVec3::ZERO, DVec2::ZERO);
        for (corner, share) in corners.iter().zip(shares) {
            place += corner.place * share;
            uv += corner.uv * share;
        }
        let far = place.distance(at);
        // No number, on a triangle of no area: those beside it tell.
        if !far.is_finite() {
            continue;
        }
        let best = found.entry(piece).or_insert((f64::INFINITY, uv));
        if far + AS_NEAR < best.0 {
            *best = (far, uv);
        }
    }
    let found = found.into_iter();
    found.map(|(piece, (_, uv))| (piece, uv)).collect()
}

/// The place of a triangle that is the nearest to a point, by the shares of its corners.
fn nearest_on([a, b, c]: [DVec3; 3], at: DVec3) -> [f64; 3] {
    let (ab, ac) = (b - a, c - a);
    let from = |corner: DVec3| (ab.dot(at - corner), ac.dot(at - corner));
    let (a1, a2) = from(a);
    if a1 <= 0.0 && a2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let (b1, b2) = from(b);
    if b1 >= 0.0 && b2 <= b1 {
        return [0.0, 1.0, 0.0];
    }
    let (c1, c2) = from(c);
    if c2 >= 0.0 && c1 <= c2 {
        return [0.0, 0.0, 1.0];
    }
    let across_c = a1 * b2 - b1 * a2;
    if across_c <= 0.0 && a1 >= 0.0 && b1 <= 0.0 {
        let share = a1 / (a1 - b1);
        return [1.0 - share, share, 0.0];
    }
    let across_b = c1 * a2 - a1 * c2;
    if across_b <= 0.0 && a2 >= 0.0 && c2 <= 0.0 {
        let share = a2 / (a2 - c2);
        return [1.0 - share, 0.0, share];
    }
    let across_a = b1 * c2 - c1 * b2;
    let (to_c, to_b) = (b2 - b1, c1 - c2);
    if across_a <= 0.0 && to_c >= 0.0 && to_b >= 0.0 {
        let share = to_c / (to_c + to_b);
        return [0.0, 1.0 - share, share];
    }
    let whole = across_a + across_b + across_c;
    let (b, c) = (across_b / whole, across_c / whole);
    [1.0 - b - c, b, c]
}
