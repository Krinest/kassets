//! Where the pattern of a material starts on a shape, and how it is turned: what `:lay` asks. See
//! `docs/scripts.md`.
//!
//! The shape stays as it was, its place on its own picture too: a sign is found there, and a pattern goes
//! round a whole number of times. What is asked is kept beside it, and put on the coordinates when they are
//! given.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::iter;
use std::sync::Arc;

use glam::{DVec2, DVec3};

use super::NEAR;
use super::skin::{Geometry, Vertex};

/// Two places that are as far but for this, in metres, are as near: the first one is taken, or the last bits
/// of a length would choose.
const AS_NEAR: f64 = 1e-9;
/// The least share of its piece of the picture that a flat face takes, when its edges are round: no side of
/// a drum, which has 8 at least unless it is asked for fewer, takes as much.
const WIDE: f64 = 0.15;
/// The triangles of one plane are told by its normal and its place, to this share of 1 and of a metre.
const ONE_PLANE: f64 = 1e-5;

/// The vertices of a shape and its triangles.
type Faces<'a> = (Cow<'a, [Vertex]>, Cow<'a, [[u32; 3]]>);

#[derive(Clone, Debug)]
pub(super) struct Laid {
    /// Where the pattern starts, in the space of the points of the shape. None where the shape starts it.
    pub at: Option<DVec3>,
    /// The sine and the cosine of its turn, the other way to a clock on the picture as the shape lays it.
    turn: (f64, f64),
    /// Where it starts on each piece of the picture, by its number.
    starts: Arc<BTreeMap<u32, Start>>,
}

/// Where the pattern starts on a piece of the picture.
#[derive(Clone, Copy, Debug)]
struct Start {
    at: DVec2,
    /// None on what does not go round.
    seam: Option<Seam>,
    /// Whether it has a flat face: then what goes round keeps its metres, for the pattern to go on from one
    /// shape to the next.
    is_flat: bool,
}

/// Where the two ends of what goes round meet, once the pattern starts elsewhere than the shape says.
#[derive(Clone, Copy, Debug)]
struct Seam {
    u: f64,
    /// Once round, towards the side of the seam where the pattern starts: what is on the other side is moved
    /// by it.
    step: f64,
}

/// The place of a triangle that was found for a point.
#[derive(Clone, Copy)]
struct Found {
    /// How far the point is from the plane of the triangle, when it goes on out of its sides. Else 0.
    off: f64,
    /// How far it is from the triangle.
    far: f64,
    /// The place of the triangle that is the nearest to it, on the picture.
    nearest: DVec2,
    /// Where the pattern starts for it.
    start: DVec2,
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
            let found = found(geometry, at, &starts);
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
        let starts = starts.map(|(&piece, start)| {
            let seam = start.seam.map(|seam| Seam {
                u: -seam.u,
                step: -seam.step,
            });
            let at = DVec2::new(-start.at.x, start.at.y);
            (piece, Start { at, seam, ..*start })
        });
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
        self.starts
            .get(&piece)
            .map_or(DVec2::ZERO, |start| start.at)
    }

    /// Whether a piece of the picture that goes round keeps its metres, and is not stretched to meet itself.
    pub fn keeps_metres(&self, piece: u32) -> bool {
        self.starts.get(&piece).is_some_and(|start| start.is_flat)
    }

    /// How far along U each vertex is moved, for what goes round to do so from where the pattern starts. One
    /// whose triangles are on both sides of a seam is there twice.
    pub fn unrolled<'a>(&self, (vertices, triangles): Faces<'a>) -> (Faces<'a>, Vec<f64>) {
        let count = vertices.len();
        if self.starts.values().all(|start| start.seam.is_none()) {
            return ((vertices, triangles), vec![0.0; count]);
        }
        let (mut vertices, mut triangles) = (vertices.into_owned(), triangles.into_owned());
        let mut steps: Vec<Option<f64>> = vec![None; count];
        let mut others: HashMap<u32, u32> = HashMap::new();
        for triangle in &mut triangles {
            let step = self.step(triangle.map(|corner| vertices[corner as usize]));
            for corner in triangle.iter_mut() {
                let at = *corner as usize;
                if *steps[at].get_or_insert(step) == step {
                    continue;
                }
                *corner = *others.entry(*corner).or_insert_with(|| {
                    let vertex = vertices[at];
                    vertices.push(vertex);
                    steps.push(Some(step));
                    vertices.len() as u32 - 1
                });
            }
        }
        let steps = steps.into_iter().map(Option::unwrap_or_default);
        let faces = (Cow::Owned(vertices), Cow::Owned(triangles));
        (faces, steps.collect())
    }

    /// How far a triangle is moved along U: once round when the seam is between it and the start.
    fn step(&self, corners: [Vertex; 3]) -> f64 {
        let start = self.starts.get(&corners[0].piece);
        let Some(seam) = start.and_then(|start| start.seam) else {
            return 0.0;
        };
        let middle = corners.iter().map(|corner| corner.uv.x).sum::<f64>() / 3.0;
        if (middle - seam.u) * seam.step < 0.0 {
            seam.step
        } else {
            0.0
        }
    }

    /// A place of the picture, from where the pattern starts, on the pattern once it is turned. V goes down.
    pub fn turned(&self, at: DVec2) -> DVec2 {
        let (sin, cos) = self.turn;
        DVec2::new(cos * at.x - sin * at.y, sin * at.x + cos * at.y)
    }
}

/// Where the pattern starts on each piece of the picture that is not in `known`.
fn found(geometry: &Geometry, at: DVec3, known: &BTreeMap<u32, Start>) -> BTreeMap<u32, Start> {
    let mut pieces: BTreeMap<u32, Vec<[u32; 3]>> = BTreeMap::new();
    for &triangle in &geometry.triangles {
        let piece = geometry.vertices[triangle[0] as usize].piece;
        if !known.contains_key(&piece) {
            pieces.entry(piece).or_default().push(triangle);
        }
    }
    let started = pieces.into_iter().filter_map(|(piece, triangles)| {
        let corners = |triangle: &[u32; 3]| triangle.map(|at| geometry.vertices[at as usize]);
        let all = || triangles.iter().map(corners);
        let flat = flat(all);
        let nearest = best(all(), at, false)?;
        // Out of the piece, a flat face goes on to that point: the one whose plane passes the nearest.
        let found = if nearest.far < NEAR {
            nearest
        } else {
            let faces = all().zip(&flat).filter(|(_, is_flat)| **is_flat);
            best(faces.map(|(corners, _)| corners), at, true).unwrap_or(nearest)
        };
        let around = geometry.vertices[triangles[0][0] as usize].around;
        let start = Start {
            at: found.start,
            seam: (around > 0.0).then(|| seam(all(), around, found.nearest.x)),
            is_flat: flat.contains(&true),
        };
        Some((piece, start))
    });
    started.collect()
}

/// The place for a point of the triangle that is the nearest to it, or, when they `go_on` out of their sides,
/// of the one whose plane is.
fn best(triangles: impl Iterator<Item = [Vertex; 3]>, at: DVec3, go_on: bool) -> Option<Found> {
    let mut best: Option<Found> = None;
    for corners in triangles {
        let places = corners.map(|corner| corner.place);
        let (place, nearest) = shared(&corners, nearest_on(places, at));
        let far = place.distance(at);
        let (off, start) = if go_on {
            let (place, start) = shared(&corners, across(places, at));
            (place.distance(at), start)
        } else {
            (0.0, nearest)
        };
        // No number, on a triangle of no area: those beside it tell.
        if !(far.is_finite() && off.is_finite()) {
            continue;
        }
        let is_better = best.is_none_or(|best| {
            off + AS_NEAR < best.off || (off < best.off + AS_NEAR && far + AS_NEAR < best.far)
        });
        if is_better {
            best = Some(Found {
                off,
                far,
                nearest,
                start,
            });
        }
    }
    best
}

/// A place of a triangle by the shares of its corners, on the shape and on its picture.
fn shared(corners: &[Vertex; 3], shares: [f64; 3]) -> (DVec3, DVec2) {
    let (mut place, mut uv) = (DVec3::ZERO, DVec2::ZERO);
    for (corner, share) in corners.iter().zip(shares) {
        place += corner.place * share;
        uv += corner.uv * share;
    }
    (place, uv)
}

/// Whether each triangle of a piece of the picture is of a flat face: lit as one, as where the edges are
/// sharp, or a wide part of the piece.
fn flat<I: Iterator<Item = [Vertex; 3]>>(all: impl Fn() -> I) -> Vec<bool> {
    let plane = |[a, b, c]: [Vertex; 3]| {
        let across = (b.place - a.place).cross(c.place - a.place);
        let normal = across.normalize_or_zero();
        let [x, y, z] = normal.to_array();
        let told = [x, y, z, normal.dot(a.place)].map(|v| (v / ONE_PLANE).round() as i64);
        (normal, told, across.length())
    };
    let mut areas: HashMap<[i64; 4], f64> = HashMap::new();
    let mut whole = 0.0;
    for corners in all() {
        let (_, told, area) = plane(corners);
        *areas.entry(told).or_default() += area;
        whole += area;
    }
    let is_flat = |corners: [Vertex; 3]| {
        let (normal, told, _) = plane(corners);
        let is_lit_as_one = |corner: &Vertex| corner.normal.dot(normal) > 1.0 - AS_NEAR;
        corners.iter().all(is_lit_as_one) || areas[&told] >= WIDE * whole
    };
    all().map(is_flat).collect()
}

/// Where the two ends of what goes round meet for the pattern to start at `from`: the farthest from it, on a
/// line that no triangle crosses.
fn seam(triangles: impl Iterator<Item = [Vertex; 3]>, around: f64, from: f64) -> Seam {
    let mut spans: Vec<(f64, f64)> = triangles
        .map(|corners| {
            let [a, b, c] = corners.map(|corner| corner.uv.x);
            (a.min(b).min(c), a.max(b).max(c))
        })
        .collect();
    spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let (mut u, mut farthest) = (from, f64::NEG_INFINITY);
    let mut look = |line: f64| {
        let far = (line - from).abs();
        let far = far.min(around - far);
        if far > farthest + AS_NEAR {
            (u, farthest) = (line, far);
        }
    };
    let mut reached = f64::NEG_INFINITY;
    for (low, high) in spans.into_iter().chain(iter::once((f64::INFINITY, 0.0))) {
        if low > reached - AS_NEAR {
            // What a cut took off leaves a gap, with a line on each side of it.
            for line in [reached, low] {
                if line.is_finite() {
                    look(line);
                }
            }
        }
        reached = reached.max(high);
    }
    Seam {
        u,
        step: if from < u { -around } else { around },
    }
}

/// The place of the plane of a triangle that is the nearest to a point, by the shares of its corners: under 0
/// or over 1 out of its sides.
fn across([a, b, c]: [DVec3; 3], at: DVec3) -> [f64; 3] {
    let (ab, ac, to) = (b - a, c - a, at - a);
    let normal = ab.cross(ac);
    let whole = normal.length_squared();
    let b = to.cross(ac).dot(normal) / whole;
    let c = ab.cross(to).dot(normal) / whole;
    [1.0 - b - c, b, c]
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
