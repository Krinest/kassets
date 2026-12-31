//! Which triangles of a mesh show their back where their front should be.
//!
//! A false alarm is worse than nothing said, so a piece is only judged by what leaves no doubt. Pieces
//! are the triangles that go on from one to the next, once the corners at one place are joined:
//!
//! - One that is **closed**, each of its edges between two triangles, has an inside. Its triangles are
//!   turned the same way in thought, the sign of the volume tells the outside, and those that look
//!   inward are the wrong ones. When it is drawn on both sides, they also have to look against their
//!   normals.
//! - The **others** have none: all of them together look against the normals of the file, or nothing is
//!   said.
//!
//! What is not judged is in `docs/cli.md`.
//!
//! The triangles that have the same three corners are counted here too: places are told alike.

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use glam::{DVec3, Vec3};

use crate::model::Mesh;

/// A mesh of more triangles is not judged: it takes about a hundred bytes for each.
const MOST_TRIANGLES: usize = 4_000_000;

/// A closed piece whose volume is a smaller share of the box around it has no side to speak of: a
/// sheet and its back.
const THIN: f64 = 1e-3;

/// The share of the area of a closed piece under which triangles that look inward are not said: those
/// without a width may look anywhere.
const FEW: f64 = 1e-3;

/// The share of an area that has to look against its normals. Leaves have the normals of their tree,
/// and some of them look away from it.
const MOST: f64 = 0.9;

/// The cosine under which a triangle looks against the normal of a corner: 120 degrees.
const AGAINST: f64 = -0.5;

/// The places of a piece that are looked for inside another one.
const PLACES: usize = 8;

/// The work that finding the pieces inside others may take for a model: a box is one, a triangle seen
/// from a place is [`SEEN`]. About a second.
pub(crate) const STEPS: usize = 100_000_000;
const SEEN: usize = 8;

/// What is left of that work.
pub(crate) struct Steps {
    left: usize,
    is_short: bool,
}

impl Steps {
    pub fn of(left: usize) -> Self {
        Self {
            left,
            is_short: false,
        }
    }

    pub fn left(&self) -> usize {
        self.left
    }

    /// Whether some work was not done, for want of steps.
    pub fn is_short(&self) -> bool {
        self.is_short
    }

    /// None when fewer are left.
    pub fn take(&mut self, count: usize) -> Option<()> {
        let left = self.left.checked_sub(count);
        self.is_short |= left.is_none();
        self.left = left?;
        Some(())
    }
}

/// How many triangles are turned over, among those that have a surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Turned {
    pub triangles: usize,
    pub of: usize,
}

/// None when nothing is wrong, or when nothing tells. `both_sides` says whether a material is drawn on
/// both sides, and `steps` starts from [`STEPS`] for a model. The mesh is judged as a part that is not
/// mirrored shows it.
pub(crate) fn turned(
    mesh: &Mesh,
    both_sides: impl Fn(Option<usize>) -> bool,
    steps: &mut Steps,
) -> Option<Turned> {
    if mesh.triangle_count() > MOST_TRIANGLES {
        return None;
    }
    let faces = Faces::of(mesh, both_sides);
    let mut sets = Sets::new(faces.all.len());
    let is_loose = faces.join(&mut sets);
    let pieces = Pieces::of(&faces, &mut sets, &is_loose);
    let triangles = pieces.turned_over(steps);
    (triangles > 0).then_some(Turned {
        triangles,
        of: faces.all.len(),
    })
}

/// How many triangles have the three corners of one that comes before them, whichever way they turn:
/// what a tool that keeps one triangle for three corners leaves out. None for a mesh of more than
/// [`MOST_TRIANGLES`].
pub(crate) fn same_corners(mesh: &Mesh) -> Option<usize> {
    if mesh.triangle_count() > MOST_TRIANGLES {
        return None;
    }
    let faces = Faces::of(mesh, |_| false);
    let mut seen = HashSet::with_capacity(faces.all.len());
    let again = faces.all.iter().filter(|face| {
        let mut corners = face.corners;
        corners.sort_unstable();
        !seen.insert(corners)
    });
    Some(again.count())
}

/// A triangle, by the places of its corners.
struct Face {
    corners: [u32; 3],
    /// Whether it looks against the normals of its three corners.
    is_against: bool,
    both_sides: bool,
}

/// Those that have three places.
struct Faces {
    places: Vec<Vec3>,
    all: Vec<Face>,
}

impl Faces {
    fn of(mesh: &Mesh, both_sides: impl Fn(Option<usize>) -> bool) -> Self {
        let mut places = Vec::new();
        let mut known: HashMap<[u32; 3], u32> = HashMap::new();
        let mut all = Vec::with_capacity(mesh.triangle_count());
        for surface in &mesh.surfaces {
            let both_sides = both_sides(surface.material);
            let mut names = vec![None; surface.positions.len()];
            for triangle in &surface.triangles {
                let corners = triangle.map(|index| {
                    let index = index as usize;
                    *names[index].get_or_insert_with(|| {
                        // Adding 0 makes -0 a 0.
                        let place = surface.positions[index] + Vec3::ZERO;
                        let key = place.to_array().map(f32::to_bits);
                        *known.entry(key).or_insert_with(|| {
                            places.push(place);
                            places.len() as u32 - 1
                        })
                    })
                });
                let [a, b, c] = corners;
                if a == b || b == c || c == a {
                    continue;
                }
                let front = front(corners.map(|at| places[at as usize].as_dvec3()));
                let front = front.normalize_or_zero();
                let is_against = |&index: &u32| {
                    let normal = surface.normals[index as usize].as_dvec3();
                    normal.dot(front) < AGAINST
                };
                all.push(Face {
                    corners,
                    is_against: triangle.iter().all(is_against),
                    both_sides,
                });
            }
        }
        Self { places, all }
    }

    fn corners(&self, face: &Face) -> [DVec3; 3] {
        face.corners.map(|at| self.places[at as usize].as_dvec3())
    }

    /// Joins the triangles that share an edge, and says those that have one that is not between two
    /// triangles, or that no way of turning them puts right.
    fn join(&self, sets: &mut Sets) -> Vec<bool> {
        // An edge by its two places, and the triangle that goes along it with the way it does.
        let mut edges: Vec<(u64, u32)> = Vec::with_capacity(self.all.len() * 3);
        for (index, face) in (0_u32..).zip(&self.all) {
            for side in 0..3 {
                let (p, q) = (face.corners[side], face.corners[(side + 1) % 3]);
                let edge = u64::from(p.min(q)) << 32 | u64::from(p.max(q));
                edges.push((edge, index << 1 | u32::from(p < q)));
            }
        }
        edges.sort_unstable();
        let mut is_loose = vec![false; self.all.len()];
        for edge in edges.chunk_by(|a, b| a.0 == b.0) {
            let (first, way) = (edge[0].1 >> 1, edge[0].1 & 1);
            let mut is_right = edge.len() == 2;
            for &(_, other) in &edge[1..] {
                // Two that are turned alike go along their edge in opposite ways.
                is_right &= sets.join(first, other >> 1, way == other & 1);
            }
            is_loose[first as usize] |= !is_right;
        }
        is_loose
    }
}

/// Out of the front of a triangle, as long as twice its area.
fn front([a, b, c]: [DVec3; 3]) -> DVec3 {
    (b - a).cross(c - a)
}

/// Triangles that go on from one to the next, each set named by the first of them.
struct Sets {
    /// For each, one of the same set that comes before it, or itself.
    above: Vec<u32>,
    /// Whether it is turned the other way than that one.
    is_turned: Vec<bool>,
}

impl Sets {
    fn new(count: usize) -> Self {
        Self {
            above: (0..count as u32).collect(),
            is_turned: vec![false; count],
        }
    }

    /// The first one of the set, and whether this one is turned the other way than it.
    fn find(&mut self, of: u32) -> (u32, bool) {
        let (mut first, mut is_turned) = (of, false);
        while self.above[first as usize] != first {
            is_turned ^= self.is_turned[first as usize];
            first = self.above[first as usize];
        }
        // The next time it is one step away, and so are those on the way.
        let (mut at, mut left) = (of, is_turned);
        while self.above[at as usize] != first {
            let above = std::mem::replace(&mut self.above[at as usize], first);
            left ^= std::mem::replace(&mut self.is_turned[at as usize], left);
            at = above;
        }
        (first, is_turned)
    }

    /// False when they are known to be turned otherwise.
    fn join(&mut self, a: u32, b: u32, are_opposite: bool) -> bool {
        let ((a, a_turned), (b, b_turned)) = (self.find(a), self.find(b));
        let is_turned = a_turned ^ b_turned ^ are_opposite;
        if a == b {
            return !is_turned;
        }
        self.above[a.max(b) as usize] = a.min(b);
        self.is_turned[a.max(b) as usize] = is_turned;
        true
    }
}

/// Those that are turned as the first one of their piece, then those that are turned the other way.
type ByWay<T> = [T; 2];

struct Piece {
    /// What the volume is counted from, so that a piece far from the origin loses nothing.
    from: DVec3,
    low: Vec3,
    high: Vec3,
    is_closed: bool,
    both_sides: bool,
    /// Once all are turned as the first one.
    volume: f64,
    area: ByWay<f64>,
    area_against: ByWay<f64>,
    count: ByWay<usize>,
    count_against: usize,
}

impl Piece {
    fn new(at: Vec3) -> Self {
        Self {
            from: at.as_dvec3(),
            low: at,
            high: at,
            is_closed: true,
            both_sides: false,
            volume: 0.0,
            area: [0.0; 2],
            area_against: [0.0; 2],
            count: [0; 2],
            count_against: 0,
        }
    }

    /// Of a closed one, the way of the triangles that look inward.
    fn inward(&self) -> Option<usize> {
        let size = (self.high - self.low).as_dvec3();
        if !self.is_closed || self.volume.abs() <= THIN * size.x * size.y * size.z {
            return None;
        }
        let way = usize::from(self.volume > 0.0);
        let area = self.area[way];
        let is_seen = area > FEW * (self.area[0] + self.area[1]);
        let is_sure = !self.both_sides || self.area_against[way] >= MOST * area;
        (is_seen && is_sure).then_some(way)
    }

    fn is_around(&self, other: &Self) -> bool {
        self.low.cmple(other.low).all() && self.high.cmpge(other.high).all()
    }
}

struct Pieces<'a> {
    faces: &'a Faces,
    all: Vec<Piece>,
    /// The piece of each triangle, and whether it is turned the other way than the first one.
    of: Vec<(u32, bool)>,
}

impl<'a> Pieces<'a> {
    fn of(faces: &'a Faces, sets: &mut Sets, is_loose: &[bool]) -> Self {
        let mut all: Vec<Piece> = Vec::new();
        let mut of: Vec<(u32, bool)> = Vec::with_capacity(faces.all.len());
        for (index, face) in faces.all.iter().enumerate() {
            let (first, is_turned) = sets.find(index as u32);
            if first as usize == index {
                of.push((all.len() as u32, false));
                all.push(Piece::new(faces.places[face.corners[0] as usize]));
            } else {
                // The first one came before.
                of.push((of[first as usize].0, is_turned));
            }
            let piece = &mut all[of[index].0 as usize];
            for corner in face.corners {
                let place = faces.places[corner as usize];
                piece.low = piece.low.min(place);
                piece.high = piece.high.max(place);
            }
            let corners = faces.corners(face);
            let [a, b, c] = corners.map(|corner| corner - piece.from);
            let volume = a.dot(b.cross(c)) / 6.0;
            let area = front(corners).length() / 2.0;
            let way = usize::from(is_turned);
            piece.volume += if is_turned { -volume } else { volume };
            piece.area[way] += area;
            piece.count[way] += 1;
            if face.is_against {
                piece.area_against[way] += area;
                piece.count_against += 1;
            }
            piece.is_closed &= !is_loose[index];
            piece.both_sides |= face.both_sides;
        }
        Self { faces, all, of }
    }

    fn turned_over(&self, steps: &mut Steps) -> usize {
        let mut count = self.inward(steps);
        let loose = || self.all.iter().filter(|piece| !piece.is_closed);
        let area: f64 = loose().flat_map(|piece| piece.area).sum();
        let against: f64 = loose().flat_map(|piece| piece.area_against).sum();
        if against > 0.0 && against >= MOST * area {
            count += loose().map(|piece| piece.count_against).sum::<usize>();
        }
        count
    }

    /// The triangles of the closed pieces that look inward. A piece inside another one may be the wall
    /// of a hollow: it is not judged.
    fn inward(&self, steps: &mut Steps) -> usize {
        let wrong = self.all.iter().enumerate();
        let wrong: Vec<_> = wrong
            .filter_map(|(index, piece)| Some((index, piece.inward()?)))
            .collect();
        if wrong.is_empty() {
            return 0;
        }
        // The triangles of each piece, one piece after the other.
        let mut sorted: Vec<u32> = (0..self.of.len() as u32).collect();
        sorted.sort_unstable_by_key(|&face| (self.of[face as usize].0, face));
        let mut count = 0;
        for (piece, way) in wrong {
            match self.is_inside(piece, &sorted, steps) {
                Some(true) => {}
                Some(false) => count += self.all[piece].count[way],
                // What was not looked at is not judged.
                None => break,
            }
        }
        count
    }

    /// Whether a piece is wholly inside another one, or may be. None without any step left.
    fn is_inside(&self, piece: usize, sorted: &[u32], steps: &mut Steps) -> Option<bool> {
        let own = triangles(sorted, &self.of, piece);
        let every = own.len().div_ceil(PLACES);
        let places = own.iter().step_by(every);
        let places = places.map(|&face| self.faces.all[face as usize].corners[0]);
        let places: Vec<DVec3> = places
            .map(|at| self.faces.places[at as usize].as_dvec3())
            .collect();
        steps.take(self.all.len())?;
        for (index, other) in self.all.iter().enumerate() {
            if index == piece || !other.is_around(&self.all[piece]) {
                continue;
            }
            // Nothing tells what is inside one that is open.
            if !other.is_closed {
                return Some(true);
            }
            let around = triangles(sorted, &self.of, index);
            steps.take(around.len() * places.len() * SEEN)?;
            if places.iter().all(|&place| self.holds(around, place)) {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Whether a place is inside these triangles, or on them: they are then seen all around it, or on
    /// one half of what is around it.
    fn holds(&self, around: &[u32], place: DVec3) -> bool {
        let seen = around.iter().map(|&face| {
            let corners = self.faces.corners(&self.faces.all[face as usize]);
            let angle = angle(corners.map(|corner| corner - place));
            let (_, is_turned) = self.of[face as usize];
            if is_turned { -angle } else { angle }
        });
        let seen: f64 = seen.sum();
        seen.abs() > PI
    }
}

/// The triangles of a piece, among those of all the pieces.
fn triangles<'a>(sorted: &'a [u32], of: &[(u32, bool)], piece: usize) -> &'a [u32] {
    let piece_of = |face: &u32| of[*face as usize].0 as usize;
    let start = sorted.partition_point(|face| piece_of(face) < piece);
    let end = sorted.partition_point(|face| piece_of(face) <= piece);
    &sorted[start..end]
}

/// The solid angle of a triangle seen from the origin: 4 π for all that is around.
fn angle([a, b, c]: [DVec3; 3]) -> f64 {
    let [x, y, z] = [a, b, c].map(DVec3::length);
    let above = a.dot(b.cross(c));
    let below = x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y;
    2.0 * above.atan2(below)
}
