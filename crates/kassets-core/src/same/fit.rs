//! Whether one object laid on another shows the same triangles.
//!
//! A turn around the centre is known by where two points go. So two points of the first object are
//! chosen among those that have the fewest like them, and each pair of the second one that is as far
//! from the centre and from each other gives a turn to try. An object that is the same after a part
//! of a turn, as a wheel, has several that are right: the first one is enough.

use std::collections::HashMap;

use glam::{DMat3, DVec3, Vec3};

use super::skin::{Skin, Vertex};
use super::{Steps, TOLERANCE};
use crate::shape::{Groups, NONE};

/// Corners nearer than this share of the reach are one: a file writes them several times.
const JOINED: f64 = TOLERANCE / 16.0;

/// How far the ends of two normals of the same corner may be: about thirty degrees. A tool computes
/// them from the triangles: with some squares cut along the other diagonal, those of the armrests of
/// the demo chair are up to 0.17 apart. What is left to tell is a sharp edge from a soft one.
const NORMALS: f64 = 0.5;

/// Under this angle, in radians, two faces are in one plane.
const FLAT: f64 = 0.01;

/// A turn is tried on so many points before all of them.
const FIRST: usize = 64;

/// An object made ready to have others laid on it.
pub struct Known {
    skin: Skin,
    points: Points,
    faces: Vec<Face>,
    /// The two points that say how another one is turned.
    marks: [Mark; 2],
}

/// A point, from the centre, and what the same one of another object has too.
#[derive(Clone, Copy)]
struct Mark {
    label: u64,
    at: DVec3,
}

/// A triangle by the points it joins.
#[derive(Clone, Copy)]
struct Face {
    /// The lowest first, then as they turn.
    points: [u32; 3],
    /// The vertices of its own object at these points.
    vertices: [u32; 3],
}

/// The faces of the object that is known, or of the one laid on it.
struct Side<'a> {
    vertices: &'a [Vertex],
    /// From the space of these vertices to the one of the known object.
    turn: DMat3,
    faces: Vec<Face>,
}

impl Known {
    pub fn new(skin: Skin, steps: &Steps) -> Option<Self> {
        let mut points = Points::new(skin.reach);
        for vertex in &skin.vertices {
            let at = vertex.at.as_dvec3();
            if points.nearest(vertex.label, at, JOINED, steps).is_none() {
                points.add(vertex.label, vertex.at);
            }
        }
        let marks = marks(&points)?;
        let mut known = Self {
            skin,
            points,
            faces: Vec::new(),
            marks,
        };
        known.faces = known.lay(&known.skin, DMat3::IDENTITY, false, steps)?;
        Some(known)
    }

    /// Whether another object is this one, and whether it is through a mirror. None when it is not.
    pub fn is_the_same(&self, other: &Skin, steps: &Steps) -> Option<bool> {
        let apart = (self.skin.reach - other.reach).abs();
        if apart > self.skin.reach * TOLERANCE * 2.0 {
            return None;
        }
        // A turn first: a mirror is only said when there is no other way.
        let fits = |mirrored: &bool| self.fits(other, *mirrored, steps).is_some();
        [false, true].into_iter().find(fits)
    }

    pub fn is_its_own_mirror(&self, steps: &Steps) -> Option<()> {
        self.fits(&self.skin, true, steps)
    }

    /// Tries each turn that takes the marks to two points of the other object.
    fn fits(&self, other: &Skin, mirrored: bool, steps: &Steps) -> Option<()> {
        let near = self.skin.reach * TOLERANCE;
        let [first, second] = self.marks;
        let own = frame(first.at, second.at, false)?;
        let between = first.at.distance(second.at);
        steps.take(other.vertices.len() * 2)?;
        let [firsts, seconds] = [first, second].map(|mark| like(&mark, other, near));
        for &first in &firsts {
            steps.take(seconds.len())?;
            for &second in &seconds {
                if (first.distance(second) - between).abs() > near * 2.0 {
                    continue;
                }
                let Some(theirs) = frame(first, second, mirrored) else {
                    continue;
                };
                let turn = own * theirs.transpose();
                if self.is_covered(other, turn, mirrored, steps) {
                    return Some(());
                }
            }
        }
        None
    }

    fn is_covered(&self, other: &Skin, turn: DMat3, mirrored: bool, steps: &Steps) -> bool {
        let count = other.vertices.len();
        let mut few = (0..FIRST.min(count)).map(|step| step * count / FIRST.min(count));
        let is_there = |index: usize| self.point_of(&other.vertices[index], turn, steps).is_some();
        if !few.all(is_there) {
            return false;
        }
        let Some(faces) = self.lay(other, turn, mirrored, steps) else {
            return false;
        };
        let own = Side {
            vertices: &self.skin.vertices,
            turn: DMat3::IDENTITY,
            faces: Vec::new(),
        };
        let theirs = Side {
            vertices: &other.vertices,
            turn,
            faces: Vec::new(),
        };
        self.match_faces(own, theirs, &faces, steps).is_some()
    }

    fn point_of(&self, vertex: &Vertex, turn: DMat3, steps: &Steps) -> Option<u32> {
        let at = turn * vertex.at.as_dvec3();
        self.points.nearest(vertex.label, at, TOLERANCE, steps)
    }

    /// The faces of an object by the points of this one, sorted. None when a vertex has no point.
    fn lay(&self, skin: &Skin, turn: DMat3, mirrored: bool, steps: &Steps) -> Option<Vec<Face>> {
        let points = skin.vertices.iter();
        let points = points.map(|vertex| self.point_of(vertex, turn, steps));
        let points: Vec<u32> = points.collect::<Option<_>>()?;
        steps.take(skin.triangles.len())?;
        let faces = skin.triangles.iter().filter_map(|&[a, b, c]| {
            // Seen in a mirror, a triangle turns the other way.
            let mut vertices = if mirrored { [a, c, b] } else { [a, b, c] };
            let point = |vertex: u32| points[vertex as usize];
            let [a, b, c] = vertices.map(point);
            // One that is thinner than a point is not seen.
            if a == b || b == c || c == a {
                return None;
            }
            vertices.rotate_left(lowest(&[a, b, c]));
            Some(Face {
                points: vertices.map(point),
                vertices,
            })
        });
        let mut faces: Vec<Face> = faces.collect();
        faces.sort_unstable_by_key(|face| (face.points, face.vertices));
        Some(faces)
    }

    /// Whether the faces show the same: the same triangles, or the same flat parts cut otherwise.
    fn match_faces(
        &self,
        mut own: Side,
        mut theirs: Side,
        their_faces: &[Face],
        steps: &Steps,
    ) -> Option<()> {
        let mut left = their_faces;
        for own_run in self.faces.chunk_by(|a, b| a.points == b.points) {
            let points = own_run[0].points;
            let before = left.partition_point(|face| face.points < points);
            theirs.faces.extend_from_slice(&left[..before]);
            left = &left[before..];
            let run = left.partition_point(|face| face.points == points);
            // One face, but for a sheet that is there twice.
            let mut same: Vec<Face> = left[..run].to_vec();
            left = &left[run..];
            for face in own_run {
                if same.is_empty() {
                    own.faces.push(*face);
                    continue;
                }
                steps.take(same.len())?;
                let is_it = |other: &Face| {
                    let mut corners = face.vertices.into_iter().zip(other.vertices);
                    corners.all(|(a, b)| own.normal(a).distance(theirs.normal(b)) <= NORMALS)
                };
                let found = same.iter().position(is_it)?;
                same.swap_remove(found);
            }
            theirs.faces.append(&mut same);
        }
        theirs.faces.extend_from_slice(left);

        self.match_squares(&mut own, &mut theirs, steps)?;
        self.match_planes(&own, &theirs, steps)
    }

    /// Takes away the pairs of triangles that are one square, cut along the other diagonal. A tool
    /// cuts it along the shorter one: when both are as long, a rounding chooses.
    fn match_squares(&self, own: &mut Side, theirs: &mut Side, steps: &Steps) -> Option<()> {
        steps.take(own.faces.len() + theirs.faces.len())?;
        let (own_squares, their_squares) = (squares(&own.faces), squares(&theirs.faces));
        let mut own_used = vec![false; own.faces.len()];
        let mut their_used = vec![false; theirs.faces.len()];
        let mut left = their_squares.iter().peekable();
        for square in &own_squares {
            while left.next_if(|other| other.points < square.points).is_some() {}
            let Some(other) = left.next_if(|other| other.points == square.points) else {
                continue;
            };
            let is_used = square.faces.iter().any(|&face| own_used[face as usize])
                || other.faces.iter().any(|&face| their_used[face as usize]);
            if is_used || !self.is_nearly_flat(square.points) {
                continue;
            }
            let own_faces = square.faces.map(|face| own.faces[face as usize]);
            let their_faces = other.faces.map(|face| theirs.faces[face as usize]);
            if agree(own, &own_faces, theirs, &their_faces, steps)? {
                for (own, other) in square.faces.into_iter().zip(other.faces) {
                    own_used[own as usize] = true;
                    their_used[other as usize] = true;
                }
            }
        }
        for (faces, used) in [(&mut own.faces, own_used), (&mut theirs.faces, their_used)] {
            let mut used = used.into_iter();
            faces.retain(|_| used.next() == Some(false));
        }
        Some(())
    }

    /// Whether the two diagonals of a square pass so near each other that it does not matter along
    /// which one it is cut.
    fn is_nearly_flat(&self, points: [u32; 4]) -> bool {
        let [a, b, c, d] = points.map(|point| self.points.at(point));
        let across = (c - a).cross(d - b);
        let gap = (b - a).dot(across).abs();
        gap <= self.skin.reach * TOLERANCE * across.length() && across != DVec3::ZERO
    }

    /// Whether what is left are flat parts with the same outlines. In a plane, the outline says all
    /// of a part, however it is cut.
    fn match_planes(&self, own: &Side, theirs: &Side, steps: &Steps) -> Option<()> {
        if own.faces.is_empty() && theirs.faces.is_empty() {
            return Some(());
        }
        steps.take(own.faces.len() + theirs.faces.len())?;
        let (own_parts, their_parts) = (self.planes(&own.faces)?, self.planes(&theirs.faces)?);
        if own_parts.len() != their_parts.len() {
            return None;
        }
        for (part, other) in own_parts.iter().zip(&their_parts) {
            let is_it = part.outline == other.outline
                && agree(own, &part.faces, theirs, &other.faces, steps)?;
            if !is_it {
                return None;
            }
        }
        Some(())
    }

    /// The faces put together by planes, sorted. None when some go on smoothly out of theirs.
    fn planes(&self, faces: &[Face]) -> Option<Vec<Plane>> {
        let normals = faces.iter().map(|face| {
            let [a, b, c] = face.points.map(|point| self.points.at(point));
            (b - a).cross(c - a)
        });
        let normals: Vec<DVec3> = normals.collect();
        let is_flat = |a: u32, b: u32| {
            let (a, b) = (normals[a as usize], normals[b as usize]);
            a.cross(b).length().atan2(a.dot(b)) < FLAT
        };

        let edges = edges(faces);
        let mut groups = Groups::new(faces.len());
        let mut outlines = Vec::new();
        for edge in edges.chunk_by(|a, b| a.points == b.points) {
            match edge {
                [a, b] if a.forward != b.forward && is_flat(a.face, b.face) => {
                    groups.join(a.face, b.face, false);
                }
                _ => outlines.extend_from_slice(edge),
            }
        }
        let mut place = vec![NONE; faces.len()];
        let mut planes: Vec<Plane> = Vec::new();
        for (index, face) in (0..).zip(faces) {
            let known = &mut place[groups.root(index).0 as usize];
            if *known == NONE {
                *known = planes.len() as u32;
                planes.push(Plane::default());
            }
            let plane = &mut planes[*known as usize];
            plane.faces.push(*face);
            plane.normal += normals[index as usize];
        }
        for edge in outlines {
            let plane = place[groups.root(edge.face).0 as usize];
            let [a, b] = edge.points;
            let way = if edge.forward { [a, b] } else { [b, a] };
            planes[plane as usize].outline.push(way);
        }
        for plane in &mut planes {
            plane.outline.sort_unstable();
            let normal = plane.normal.normalize_or_zero();
            let on = self.points.at(plane.faces[0].points[0]);
            let mut corners = plane.faces.iter().flat_map(|face| face.points);
            let most = self.skin.reach * TOLERANCE / 2.0;
            let is_out = |point: u32| (self.points.at(point) - on).dot(normal).abs() > most;
            if corners.any(is_out) {
                return None;
            }
        }
        planes.sort_by(|a, b| a.outline.cmp(&b.outline));
        Some(planes)
    }
}

impl Side<'_> {
    fn normal(&self, vertex: u32) -> DVec3 {
        self.turn * self.vertices[vertex as usize].normal.as_dvec3()
    }
}

/// Whether each corner of these faces has, at the same point of the others, one of the same normal.
fn agree(
    own: &Side,
    own_faces: &[Face],
    theirs: &Side,
    their_faces: &[Face],
    steps: &Steps,
) -> Option<bool> {
    let corners = |side: &Side, faces: &[Face]| {
        let corners = faces.iter().flat_map(move |face| {
            let corners = face.points.into_iter().zip(face.vertices);
            corners.map(move |(point, vertex)| (point, side.normal(vertex)))
        });
        let mut corners: Vec<(u32, DVec3)> = corners.collect();
        corners.sort_by_key(|corner| corner.0);
        corners
    };
    let (own, theirs) = (corners(own, own_faces), corners(theirs, their_faces));
    for (from, to) in [(&own, &theirs), (&theirs, &own)] {
        for (point, normal) in from {
            let first = to.partition_point(|other| other.0 < *point);
            let mut there = to[first..].iter().take_while(|other| other.0 == *point);
            let found = there.position(|other| other.1.distance(*normal) <= NORMALS);
            let Some(looked) = found else {
                return Some(false);
            };
            steps.take(looked + 1)?;
        }
    }
    Some(true)
}

// ---------------------------------------------------------------- faces side by side

/// Two triangles that share a side, by the points around them.
struct Square {
    /// The lowest first, then as they turn.
    points: [u32; 4],
    faces: [u32; 2],
}

#[derive(Default)]
struct Plane {
    /// The sides that no other face of the plane shares, each as its face goes along it.
    outline: Vec<[u32; 2]>,
    faces: Vec<Face>,
    /// As long as twice the area.
    normal: DVec3,
}

#[derive(Clone, Copy)]
struct Edge {
    /// The lowest first.
    points: [u32; 2],
    /// Whether the face goes along it from the first point to the second.
    forward: bool,
    face: u32,
    /// The corner of the face that is not on it.
    opposite: u32,
}

/// The sides of the faces, those of the same points together.
fn edges(faces: &[Face]) -> Vec<Edge> {
    let mut edges = Vec::with_capacity(faces.len() * 3);
    for (index, face) in (0..).zip(faces) {
        let [a, b, c] = face.points;
        for [from, to, opposite] in [[a, b, c], [b, c, a], [c, a, b]] {
            edges.push(Edge {
                points: [from.min(to), from.max(to)],
                forward: from < to,
                face: index,
                opposite,
            });
        }
    }
    edges.sort_unstable_by_key(|edge| (edge.points, edge.face));
    edges
}

fn squares(faces: &[Face]) -> Vec<Square> {
    let edges = edges(faces);
    let edges = edges.chunk_by(|a, b| a.points == b.points);
    let squares = edges.filter_map(|edge| {
        let [a, b] = edge else { return None };
        if a.forward == b.forward || a.opposite == b.opposite {
            return None;
        }
        let (there, back) = if a.forward { (a, b) } else { (b, a) };
        // The first triangle goes from, to, its own corner; the other one goes back.
        let [from, to] = there.points;
        let mut points = [from, back.opposite, to, there.opposite];
        let first = lowest(&points);
        points.rotate_left(first);
        Some(Square {
            points,
            faces: [a.face, b.face],
        })
    });
    let mut squares: Vec<Square> = squares.collect();
    squares.sort_unstable_by_key(|square| (square.points, square.faces));
    squares
}

/// Where the lowest one is.
fn lowest(points: &[u32]) -> usize {
    let least = (0..points.len()).min_by_key(|&index| points[index]);
    least.unwrap_or_default()
}

// ---------------------------------------------------------------- how it is turned

/// Two points that are not in line with the centre, each among those that have the fewest others of
/// their material as far from the centre. None when everything is in one line.
fn marks(points: &Points) -> Option<[Mark; 2]> {
    let near = points.reach * TOLERANCE;
    let marks = points.places.iter().map(|&(label, at)| Mark {
        label,
        at: at.as_dvec3(),
    });
    let marks: Vec<Mark> = marks.collect();
    let mut far: Vec<(u64, f64)> = marks.iter().map(|m| (m.label, m.at.length())).collect();
    far.sort_unstable_by(|a, b| (a.0.cmp(&b.0)).then(a.1.total_cmp(&b.1)));
    let like = |mark: &Mark| {
        let length = mark.at.length();
        let up_to =
            |most: f64| far.partition_point(|&(label, far)| (label, far) < (mark.label, most));
        up_to(length + near) - up_to(length - near)
    };
    // Near the centre, or near the line, a small error would turn the rest by a lot.
    let rarest = |away: &dyn Fn(&Mark) -> f64| {
        let most = marks.iter().map(away).fold(0.0, f64::max);
        let far = marks.iter().filter(|mark| away(mark) >= most / 2.0);
        let far = far.map(|mark| (like(mark), away(mark), mark));
        let best = far.min_by(|a, b| (a.0.cmp(&b.0)).then(b.1.total_cmp(&a.1)))?;
        (most > points.reach * JOINED).then_some(*best.2)
    };
    let first = rarest(&|mark| mark.at.length())?;
    let line = first.at.normalize();
    let second = rarest(&|mark| (mark.at - line * mark.at.dot(line)).length())?;
    Some([first, second])
}

/// The places of an object where a mark may be, each once.
fn like(mark: &Mark, skin: &Skin, near: f64) -> Vec<DVec3> {
    let length = mark.at.length();
    let vertices = skin.vertices.iter().filter(|vertex| {
        let far = vertex.at.as_dvec3().length();
        vertex.label == mark.label && (far - length).abs() <= near
    });
    let mut places: Vec<Vec3> = vertices.map(|vertex| vertex.at).collect();
    places.sort_unstable_by_key(|at| at.to_array().map(f32::to_bits));
    places.dedup();
    places.into_iter().map(Vec3::as_dvec3).collect()
}

/// Three directions that two points give, the last one on the other side for a mirror. None when the
/// points are in line with the centre.
fn frame(first: DVec3, second: DVec3, mirrored: bool) -> Option<DMat3> {
    let x = first.try_normalize()?;
    let y = (second - x * second.dot(x)).try_normalize()?;
    let z = x.cross(y);
    Some(DMat3::from_cols(x, y, if mirrored { -z } else { z }))
}

// ---------------------------------------------------------------- points

/// The points of an object, found by their places through a grid.
struct Points {
    reach: f64,
    /// Each with what tells its material and its piece.
    places: Vec<(u64, Vec3)>,
    /// The last point put in each cell.
    cells: HashMap<(u64, [i32; 3]), u32>,
    /// The one put in the same cell before each point.
    before: Vec<u32>,
}

impl Points {
    /// Larger than what is looked for around a place, which is then in one cell most of the time.
    const CELL: f64 = TOLERANCE * 8.0;

    fn new(reach: f64) -> Self {
        Self {
            reach,
            places: Vec::new(),
            cells: HashMap::new(),
            before: Vec::new(),
        }
    }

    fn at(&self, point: u32) -> DVec3 {
        self.places[point as usize].1.as_dvec3()
    }

    fn cell(&self, at: DVec3) -> [i32; 3] {
        let cell = (at / (self.reach * Self::CELL)).floor();
        cell.to_array().map(|side| side as i32)
    }

    fn add(&mut self, label: u64, at: Vec3) {
        let new = self.places.len() as u32;
        let cell = self.cell(at.as_dvec3());
        let before = self.cells.insert((label, cell), new);
        self.places.push((label, at));
        self.before.push(before.unwrap_or(NONE));
    }

    /// The nearest point of this label, within a share of the reach. None too when there are no
    /// steps left.
    fn nearest(&self, label: u64, at: DVec3, within: f64, steps: &Steps) -> Option<u32> {
        let within = self.reach * within;
        let (low, high) = (self.cell(at - within), self.cell(at + within));
        let mut nearest = None;
        let mut least = within;
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    steps.take(1)?;
                    let mut point = self.cells.get(&(label, [x, y, z])).copied().unwrap_or(NONE);
                    while point != NONE {
                        steps.take(1)?;
                        let far = self.at(point).distance(at);
                        if far <= least {
                            least = far;
                            nearest = Some(point);
                        }
                        point = self.before[point as usize];
                    }
                }
            }
        }
        nearest
    }
}
