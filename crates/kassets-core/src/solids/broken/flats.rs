//! The outside of a shape by its flat pieces: the faces beside each other that lie in one plane, have one
//! mark, and whose picture and light go on from one to the next as if they were one face.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use glam::{DVec2, DVec3};

use super::cells::{Name, sorted};
use crate::solids::mesh::{Mesh, welded};
use crate::solids::skin::{Face, Vertex};

/// Nearer to the plane of a flat piece than this, in metres, a point is on it. Under what is kept of a
/// shape, and far under how much a round one is bent from a face to the next.
pub(super) const FLAT: f64 = 1e-7;
/// Two places on the picture, in metres, or two normals that differ by less are one.
const SAME: f64 = 1e-6;

pub(super) struct Flats<'a> {
    pub points: &'a [DVec3],
    vertices: &'a [Vertex],
    /// Between points that are one when they are in one place.
    pub faces: Vec<Face>,
    /// The flat piece of each face.
    pub of: Vec<u32>,
    /// The largest face of each flat piece: the others lie on it.
    largest: Vec<u32>,
    /// What the points of each flat piece are drawn with.
    spots: HashMap<(u32, u32), u32>,
    /// The sides of the faces of each flat piece that are known to be round.
    round: HashSet<(u32, [u32; 2])>,
}

impl<'a> Flats<'a> {
    /// None when the shape is not closed, and when `go_on`, asked all along, says false.
    pub fn new(mesh: &'a Mesh, go_on: &dyn Fn() -> bool) -> Option<Self> {
        // Once it is stopped, no point is looked at.
        let one = welded(&mesh.points, |_| go_on());
        if !go_on() {
            return None;
        }
        let mut faces = mesh.faces.clone();
        for face in &mut faces {
            face.points = face.points.map(|point| one[point as usize]);
        }
        faces.retain(|face| {
            let [a, b, c] = face.points;
            a != b && b != c && c != a
        });
        if mesh.is_open || faces.is_empty() {
            return None;
        }
        let mut flats = Self {
            points: &mesh.points,
            vertices: &mesh.vertices,
            of: vec![u32::MAX; faces.len()],
            faces,
            largest: Vec::new(),
            spots: HashMap::new(),
            round: HashSet::new(),
        };
        let beside = flats.beside()?;
        flats.join(&beside, go_on)?;
        for (face, &flat) in flats.faces.iter().zip(&flats.of) {
            if !go_on() {
                return None;
            }
            for corner in 0..3 {
                let point = face.points[corner];
                flats
                    .spots
                    .entry((flat, point))
                    .or_insert(face.spots[corner]);
                if face.round[corner] {
                    let edge = sorted([point, face.points[(corner + 1) % 3]]);
                    flats.round.insert((flat, edge));
                }
            }
        }
        Some(flats)
    }

    /// For each side of each face, the face across it when there is only one. None when a side has none.
    fn beside(&self) -> Option<Vec<[Option<u32>; 3]>> {
        let mut sides: Vec<(u32, u32, u32, i32)> = Vec::with_capacity(self.faces.len() * 3);
        for (index, face) in (0_u32..).zip(&self.faces) {
            for side in 0..3 {
                let (p, q) = (face.points[side], face.points[(side + 1) % 3]);
                let way = if p < q { 1 } else { -1 };
                sides.push((p.min(q), p.max(q), index * 3 + side as u32, way));
            }
        }
        sides.sort_unstable();
        let mut beside = vec![[None; 3]; self.faces.len()];
        for same in sides.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            if same.iter().map(|side| side.3).sum::<i32>() != 0 {
                return None;
            }
            if let &[(_, _, one, _), (_, _, other, _)] = same {
                beside[one as usize / 3][one as usize % 3] = Some(other / 3);
                beside[other as usize / 3][other as usize % 3] = Some(one / 3);
            }
        }
        Some(beside)
    }

    /// Finds the flat pieces, each from the largest face that is in none: what lies on it is told with
    /// the least error. None when it is stopped.
    fn join(&mut self, beside: &[[Option<u32>; 3]], go_on: &dyn Fn() -> bool) -> Option<()> {
        let mut order: Vec<u32> = (0..self.faces.len() as u32).collect();
        let area = |face: u32| self.faces[face as usize].area.length();
        let larger =
            |a: &u32, b: &u32| -> Ordering { area(*b).total_cmp(&area(*a)).then(a.cmp(b)) };
        order.sort_unstable_by(larger);
        let mut waiting = Vec::new();
        for first in order {
            if self.of[first as usize] != u32::MAX {
                continue;
            }
            if !go_on() {
                return None;
            }
            let flat = self.largest.len() as u32;
            self.largest.push(first);
            self.of[first as usize] = flat;
            waiting.push(first);
            while let Some(face) = waiting.pop() {
                for next in beside[face as usize].into_iter().flatten() {
                    if self.of[next as usize] == u32::MAX && self.goes_on(first, next) {
                        self.of[next as usize] = flat;
                        waiting.push(next);
                    }
                }
            }
        }
        Some(())
    }

    /// Whether a face lies on the plane of another one, is seen from the same side, and has the picture
    /// and the light that the other one would have there.
    fn goes_on(&self, first: u32, next: u32) -> bool {
        let [one, other] = [first, next].map(|face| &self.faces[face as usize]);
        let Some(normal) = one.area.try_normalize() else {
            return false;
        };
        let from = self.points[one.points[0] as usize];
        let start = self.vertices[one.spots[0] as usize];
        one.mark == other.mark
            && one.cut == other.cut
            && other.area.dot(normal) >= 0.0
            && (0..3).all(|corner| {
                let place = self.points[other.points[corner] as usize];
                let vertex = self.vertices[other.spots[corner] as usize];
                (place - from).dot(normal).abs() <= FLAT
                    && vertex.piece == start.piece
                    && vertex.around == start.around
                    && {
                        let (normal, uv) = self.on(first, place);
                        vertex.uv.distance(uv) <= SAME && vertex.normal.distance(normal) <= SAME
                    }
            })
    }

    /// The normal and the place on the picture that a face would have at a place of its plane.
    fn on(&self, face: u32, place: DVec3) -> (DVec3, DVec2) {
        let face = &self.faces[face as usize];
        let [a, b, c] = face.points.map(|point| self.points[point as usize]);
        let [s, t, u] = face.spots.map(|spot| self.vertices[spot as usize]);
        let across = (b - a).cross(c - a);
        let whole = across.length_squared();
        let share = |part: DVec3| {
            if whole > 0.0 {
                part.dot(across) / whole
            } else {
                0.0
            }
        };
        let to_b = share((place - a).cross(c - a));
        let to_c = share((b - a).cross(place - a));
        let normal = s.normal + (t.normal - s.normal) * to_b + (u.normal - s.normal) * to_c;
        let uv = s.uv + (t.uv - s.uv) * to_b + (u.uv - s.uv) * to_c;
        (normal.normalize_or(s.normal), uv)
    }

    /// Towards where a flat piece is seen from. Nothing for one without an area.
    pub fn normal(&self, flat: u32) -> DVec3 {
        let largest = self.largest[flat as usize];
        self.faces[largest as usize].area.normalize_or_zero()
    }

    /// What a point of a flat piece is drawn with: as the shape is there at one of its points, and in its
    /// share of an edge along it, so that the two flat pieces beside an edge that is smooth agree on it.
    pub fn vertex(&self, flat: u32, name: Name, place: DVec3) -> Vertex {
        let drawn = |point: u32| {
            let spot = self.spots.get(&(flat, point))?;
            Some(self.vertices[*spot as usize])
        };
        match name {
            Name::Corner(point) => {
                if let Some(vertex) = drawn(point) {
                    return Vertex { place, ..vertex };
                }
            }
            Name::Edge([p, q], _) => {
                if let (Some(s), Some(t)) = (drawn(p), drawn(q)) {
                    let [p, q] = [p, q].map(|point| self.points[point as usize]);
                    let way = q - p;
                    let share = ((place - p).dot(way) / way.length_squared()).clamp(0.0, 1.0);
                    return Vertex {
                        place,
                        normal: s.normal.lerp(t.normal, share).normalize_or(s.normal),
                        uv: s.uv.lerp(t.uv, share),
                        ..s
                    };
                }
            }
            Name::Face(..) | Name::Cells(_) => {}
        }
        let largest = self.largest[flat as usize];
        let (normal, uv) = self.on(largest, place);
        let first = self.faces[largest as usize].spots[0];
        Vertex {
            place,
            normal,
            uv,
            ..self.vertices[first as usize]
        }
    }

    /// Whether the side between two points of a flat piece is along an edge that is known to be round.
    pub fn is_round(&self, flat: u32, from: Name, to: Name) -> bool {
        let edge = match (from, to) {
            (Name::Corner(p), Name::Corner(q)) => sorted([p, q]),
            (Name::Edge(edge, _), Name::Corner(p)) | (Name::Corner(p), Name::Edge(edge, _))
                if edge.contains(&p) =>
            {
                edge
            }
            (Name::Edge(edge, _), Name::Edge(other, _)) if edge == other => edge,
            _ => return false,
        };
        self.round.contains(&(flat, edge))
    }

    /// The face that a flat piece takes its mark and its cut from.
    pub fn face(&self, flat: u32) -> &Face {
        &self.faces[self.largest[flat as usize] as usize]
    }
}
