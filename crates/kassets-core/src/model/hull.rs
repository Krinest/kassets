//! The convex form around a shape: the smallest that holds all its points.
//!
//! # The same bytes on every machine
//!
//! The points are put on a grid whose step is a power of two: the farthest coordinate is less than
//! 2^24 steps from 0, as the 24 bits of an `f32` hold it, so that a point moves by half a step of
//! the largest at most, which `f32` itself barely tells apart. On that grid, the side of a face that
//! a point is on is found with integers, exactly: the form is convex, closed, and each of its faces
//! looks out, whatever the shape is. Only the choice of the points that make it is in floating point,
//! with operations that every machine rounds alike, and no order comes from a hash.
//!
//! # What is near
//!
//! A point that is [`NEAR`] steps from the form or less is held by it, and makes no corner: the points
//! of a flat face that a turn moved by a rounding stay on it, and a box is 8 corners however it was
//! divided. A corner that is [`AS_FAR`] from the form of the others or nearer is taken away. A shape
//! that thin is flat.

use std::collections::HashMap;

use glam::Vec3;

use super::{Mesh, Surface};

/// The corners of a convex form, at most: the most that an engine usually takes.
pub const MOST_CORNERS: usize = 255;

/// In steps of the grid: what a few roundings of `f32` move a point by, with room.
const NEAR: f64 = 64.0;

/// In steps of the grid: two points this near as far are as far, as the roundings of a turn leave the
/// points of an edge. Less than [`NEAR`]: a face that is nearly along a long edge would else find a
/// point of its middle as far as its end.
const AS_FAR: f64 = 8.0;

/// What the work takes for each point of the shape, by excess, for a moment: its place on the grid,
/// and two faces of the form.
pub const BYTES_A_POINT: u64 = 200;

/// Why a shape has no convex form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotConvex {
    /// Its points are in one plane, or [`near`](tolerance) it, or there are fewer than four.
    Flat,
    /// Its convex form has this many, more than [`MOST_CORNERS`].
    TooManyCorners(usize),
    /// Whoever asked for it stopped.
    Stopped,
}

/// How far, in metres, a point of the shape whose farthest coordinate is `largest` may be outside its
/// convex form: `NEAR` steps, `AS_FAR` for a corner that is taken away, and the half of one that it
/// was moved by.
pub fn tolerance(largest: f32) -> f64 {
    (NEAR + AS_FAR + 1.0) * step_of(largest)
}

/// The convex form around the points of a mesh, as a mesh of one surface whose triangles look out.
/// The triangles of a face that is flat share their corners and its normal. `go_on` is asked between
/// two corners: false stops it.
pub fn convex(mesh: &Mesh, mut go_on: impl FnMut() -> bool) -> Result<Mesh, NotConvex> {
    let given = || {
        let all = mesh.surfaces.iter().flat_map(|it| &it.positions);
        all.filter(|it| it.is_finite())
    };
    let largest = given().map(|it| it.abs().max_element()).fold(0.0, f32::max);
    if largest == 0.0 {
        return Err(NotConvex::Flat);
    }
    let step = step_of(largest);
    let on_grid = |it: f32| (f64::from(it) / step).round() as i64;
    let mut points: Vec<Point> = given().map(|it| it.to_array().map(on_grid)).collect();
    // Sorted: the form is the same whatever order the shape gives its points in.
    points.sort_unstable();
    points.dedup();
    let mut corners = build(points, &mut go_on)?.corners();
    // A form of far more is refused whatever a corner more or less: it is not looked at again.
    if corners.len() <= 2 * MOST_CORNERS {
        corners = only_corners(corners, &mut go_on)?;
    }
    if corners.len() > MOST_CORNERS {
        return Err(NotConvex::TooManyCorners(corners.len()));
    }
    Ok(build(corners, &mut go_on)?.mesh(&mesh.name, step))
}

/// The form around the points, all of them looked at.
fn build(points: Vec<Point>, go_on: &mut impl FnMut() -> bool) -> Result<Hull, NotConvex> {
    let mut hull = Hull::new(points)?;
    while let Some(face) = hull.work.pop() {
        if !go_on() {
            return Err(NotConvex::Stopped);
        }
        hull.grow(face);
    }
    Ok(hull)
}

/// Those of the corners of a form that the form of the others does not hold. A point of an edge or of
/// a face that a rounding put a step outside it is a corner when it was taken before the ends of the
/// edge: each point is looked at for one face only. [`AS_FAR`] from the form of the others or
/// nearer, it is taken away, unless the form of those that are left does not hold it.
fn only_corners(
    mut corners: Vec<Point>,
    go_on: &mut impl FnMut() -> bool,
) -> Result<Vec<Point>, NotConvex> {
    let all = corners.clone();
    let mut at = 0;
    while at < corners.len() {
        let mut others = corners.clone();
        let corner = others.remove(at);
        let is_held = match build(others, go_on) {
            Ok(without) => without.outside_by(corner) <= AS_FAR,
            Err(NotConvex::Flat) => false,
            Err(other) => return Err(other),
        };
        if is_held {
            corners.remove(at);
        } else {
            at += 1;
        }
    }
    let left = build(corners.clone(), go_on)?;
    let far = all.iter().filter(|it| left.outside_by(**it) > AS_FAR);
    let far: Vec<Point> = far.filter(|it| !corners.contains(it)).copied().collect();
    if !far.is_empty() {
        corners.extend(far);
        corners.sort_unstable();
    }
    Ok(corners)
}

/// The step of the grid, in metres: a power of two such that `largest` is less than 2^24 of them.
fn step_of(largest: f32) -> f64 {
    // A number below the smallest normal one is on the grid of the smallest.
    let biased = i64::from((largest.to_bits() >> 23) & 0xff).max(1);
    // `largest` is less than 2^(biased - 126), which is 2^24 steps of 2^(biased - 150).
    f64::from_bits(((biased - 150 + 1023) as u64) << 52)
}

/// On the grid: less than 2^24 from 0 each, by a step at most.
type Point = [i64; 3];

/// Less than 2^25 each.
fn minus(one: Point, other: Point) -> Point {
    [0, 1, 2].map(|at| one[at] - other[at])
}

/// Less than 2^51 each, of two that are less than 2^25.
fn cross(one: Point, other: Point) -> Point {
    [
        one[1] * other[2] - one[2] * other[1],
        one[2] * other[0] - one[0] * other[2],
        one[0] * other[1] - one[1] * other[0],
    ]
}

/// Less than 2^104, of two that are less than 2^51.
fn dot(one: Point, other: Point) -> i128 {
    (0..3)
        .map(|at| i128::from(one[at]) * i128::from(other[at]))
        .sum()
}

fn length(of: Point) -> f64 {
    let squared: f64 = of.iter().map(|&it| (it as f64) * (it as f64)).sum();
    squared.sqrt()
}

fn at(point: Point) -> [f64; 3] {
    point.map(|it| it as f64)
}

/// How far a point is from a place, in steps.
fn away(point: Point, from: [f64; 3]) -> f64 {
    let squared: f64 = (0..3)
        .map(|it| point[it] as f64 - from[it])
        .map(|it| it * it)
        .sum();
    squared.sqrt()
}

/// Of the points, the one that is farthest by `far`, in steps, with that distance. Of those that are
/// [`AS_FAR`], the one farthest from `from`: a point between others, as on the edge of a box that
/// is divided, is never as far from anywhere as one of them, and makes no corner. Then the first.
fn pick(
    points: &[Point],
    among: impl Iterator<Item = u32> + Clone,
    far: impl Fn(Point) -> f64,
    from: [f64; 3],
) -> (u32, f64) {
    let most = among
        .clone()
        .map(|it| far(points[it as usize]))
        .fold(f64::MIN, f64::max);
    let mut best = (NONE, f64::MIN);
    for point in among {
        let at = points[point as usize];
        if far(at) < most - AS_FAR {
            continue;
        }
        let off = away(at, from);
        if off > best.1 {
            best = (point, off);
        }
    }
    (best.0, most)
}

const NONE: u32 = u32::MAX;

struct Face {
    corners: [u32; 3],
    /// The face across the edge from each corner to the next.
    next_to: [u32; 3],
    /// `(b - a) × (c - a)`, which looks out.
    normal: Point,
    /// `normal · a`: a point is in front of the face when `normal · point` is more.
    offset: i128,
    length: f64,
    /// The first of the points that are more than [`NEAR`] in front of it, linked by
    /// [`Hull::next`]. Each point is in the list of one face at most.
    outside: u32,
    is_alive: bool,
    is_seen: bool,
}

struct Hull {
    points: Vec<Point>,
    /// The point after each one in the list of its face.
    next: Vec<u32>,
    faces: Vec<Face>,
    /// Those that are no longer alive, to be used again.
    free: Vec<u32>,
    /// The faces that may have points in front of them.
    work: Vec<u32>,
}

impl Hull {
    /// Of four points far apart, as a quick look finds them, or [`NotConvex::Flat`].
    fn new(points: Vec<Point>) -> Result<Self, NotConvex> {
        let count = points.len() as u32;
        let all = move || 0..count;
        let count = f64::from(count);
        let sum = |at: usize| points.iter().map(|it| it[at] as f64).sum::<f64>();
        let middle = [0, 1, 2].map(|at| sum(at) / count);
        let a = pick(&points, all(), |point| away(point, middle), middle).0;
        let at_a = points[a as usize];
        let (b, apart) = pick(&points, all(), |point| away(point, at(at_a)), at(at_a));
        // Away from the first, from the line, then from the plane, by more than what is near.
        if apart <= NEAR {
            return Err(NotConvex::Flat);
        }
        let at_b = points[b as usize];
        let line = minus(at_b, at_a);
        let between = [0, 1, 2].map(|it| (at_a[it] as f64 + at_b[it] as f64) / 2.0);
        let off_line = |point| length(cross(minus(point, at_a), line)) / length(line);
        let (c, off_line) = pick(&points, all(), off_line, between);
        if off_line <= NEAR {
            return Err(NotConvex::Flat);
        }
        let at_c = points[c as usize];
        let normal = cross(line, minus(at_c, at_a));
        let off_plane = |point| (dot(normal, minus(point, at_a)) as f64 / length(normal)).abs();
        let middle = [0, 1, 2].map(|it| (at_a[it] + at_b[it] + at_c[it]) as f64 / 3.0);
        let (d, off_plane) = pick(&points, all(), off_plane, middle);
        if off_plane <= NEAR {
            return Err(NotConvex::Flat);
        }
        let mut hull = Self {
            next: vec![NONE; points.len()],
            points,
            faces: Vec::with_capacity(64),
            free: Vec::new(),
            work: Vec::new(),
        };
        for ([one, two, three], opposite) in [
            ([a, b, c], d),
            ([a, b, d], c),
            ([a, c, d], b),
            ([b, c, d], a),
        ] {
            let [p1, p2, p3, behind] =
                [one, two, three, opposite].map(|it| hull.points[it as usize]);
            let normal = cross(minus(p2, p1), minus(p3, p1));
            let corners = match dot(normal, minus(behind, p1)) > 0 {
                true => [one, three, two],
                false => [one, two, three],
            };
            hull.face(corners);
        }
        for face in 0..4 {
            for edge in 0..3 {
                let [from, to] = hull.edge(face, edge);
                let mut others =
                    (0..4).filter(|&it| (0..3).any(|edge| hull.edge(it, edge) == [to, from]));
                hull.faces[face as usize].next_to[edge] = others.next().unwrap_or(NONE);
            }
        }
        let all: Vec<u32> = all().collect();
        hull.share(&all, &[0, 1, 2, 3]);
        Ok(hull)
    }
}

impl Face {
    fn blank() -> Self {
        Self {
            corners: [0; 3],
            next_to: [NONE; 3],
            normal: [0; 3],
            offset: 0,
            length: 0.0,
            outside: NONE,
            is_alive: false,
            is_seen: false,
        }
    }
}

impl Hull {
    /// A new face, alive, linked to no other.
    fn face(&mut self, corners: [u32; 3]) -> u32 {
        let [a, b, c] = corners.map(|it| self.points[it as usize]);
        let normal = cross(minus(b, a), minus(c, a));
        let face = Face {
            corners,
            normal,
            offset: dot(normal, a),
            length: length(normal),
            is_alive: true,
            ..Face::blank()
        };
        match self.free.pop() {
            Some(at) => {
                self.faces[at as usize] = face;
                at
            }
            None => {
                self.faces.push(face);
                self.faces.len() as u32 - 1
            }
        }
    }

    fn edge(&self, face: u32, edge: usize) -> [u32; 2] {
        let corners = self.faces[face as usize].corners;
        [corners[edge], corners[(edge + 1) % 3]]
    }

    /// Above 0 in front of the face, exactly.
    fn side(&self, face: u32, point: Point) -> i128 {
        let face = &self.faces[face as usize];
        dot(face.normal, point) - face.offset
    }

    /// In front of the face, in steps of the grid.
    fn distance(&self, face: u32, point: u32) -> f64 {
        let side = self.side(face, self.points[point as usize]);
        side as f64 / self.faces[face as usize].length
    }

    /// Each of the points goes to the first of the faces that it is more than near in front of, or
    /// to none: it is held.
    fn share(&mut self, points: &[u32], faces: &[u32]) {
        for &point in points {
            let Some(&face) = faces.iter().find(|&&it| self.distance(it, point) > NEAR) else {
                continue;
            };
            let face = &mut self.faces[face as usize];
            self.next[point as usize] = face.outside;
            face.outside = point;
        }
        let some = faces
            .iter()
            .filter(|&&it| self.faces[it as usize].outside != NONE);
        self.work.extend(some);
    }

    fn outside(&self, face: u32) -> Vec<u32> {
        let mut points = Vec::new();
        let mut point = self.faces[face as usize].outside;
        while point != NONE {
            points.push(point);
            point = self.next[point as usize];
        }
        points
    }

    /// Takes in the farthest point in front of the face.
    fn grow(&mut self, face: u32) {
        let start = &self.faces[face as usize];
        if !start.is_alive || start.outside == NONE {
            return;
        }
        let corners = start.corners.map(|it| self.points[it as usize]);
        let middle = [0, 1, 2].map(|at| corners.iter().map(|it| it[at] as f64).sum::<f64>() / 3.0);
        let points = self.outside(face);
        let distance = |point: Point| {
            let face = &self.faces[face as usize];
            (dot(face.normal, point) - face.offset) as f64 / face.length
        };
        let (eye, _) = pick(&self.points, points.iter().copied(), distance, middle);
        let at = self.points[eye as usize];
        // The faces that it is in front of, exactly: they are next to each other.
        let mut seen = vec![face];
        self.faces[face as usize].is_seen = true;
        let mut look = 0;
        while look < seen.len() {
            let next_to = self.faces[seen[look] as usize].next_to;
            for other in next_to {
                let face = &self.faces[other as usize];
                if !face.is_seen && self.side(other, at) > 0 {
                    self.faces[other as usize].is_seen = true;
                    seen.push(other);
                }
            }
            look += 1;
        }
        // The edges between those and the others go round once.
        let mut horizon = Vec::new();
        let mut points = Vec::new();
        for &face in &seen {
            for edge in 0..3 {
                let other = self.faces[face as usize].next_to[edge];
                if !self.faces[other as usize].is_seen {
                    horizon.push((self.edge(face, edge), other));
                }
            }
            points.extend(self.outside(face));
        }
        for &face in &seen {
            let face_of = &mut self.faces[face as usize];
            face_of.is_alive = false;
            face_of.is_seen = false;
            face_of.outside = NONE;
            self.free.push(face);
        }
        let mut made = Vec::with_capacity(horizon.len());
        let mut starting: HashMap<u32, u32> = HashMap::with_capacity(horizon.len());
        for ([from, to], other) in horizon {
            let new = self.face([from, to, eye]);
            self.faces[new as usize].next_to[0] = other;
            let back = (0..3).find(|&it| self.edge(other, it) == [to, from]);
            if let Some(back) = back {
                self.faces[other as usize].next_to[back] = new;
            }
            starting.insert(from, new);
            made.push(new);
        }
        // Around the point: from `to` to it, then from it to `from`.
        for &new in &made {
            let [_, to] = self.edge(new, 0);
            let after = starting.get(&to).copied().unwrap_or(NONE);
            self.faces[new as usize].next_to[1] = after;
            if after != NONE {
                self.faces[after as usize].next_to[2] = new;
            }
        }
        points.retain(|&it| it != eye);
        self.share(&points, &made);
    }

    fn alive(&self) -> impl Iterator<Item = u32> + '_ {
        let all = 0..self.faces.len() as u32;
        all.filter(|&it| self.faces[it as usize].is_alive)
    }

    /// Those of its points that are corners of its faces, sorted.
    fn corners(&self) -> Vec<Point> {
        let mut used = vec![false; self.points.len()];
        for face in self.alive() {
            for corner in self.faces[face as usize].corners {
                used[corner as usize] = true;
            }
        }
        let corners = self.points.iter().zip(used).filter(|(_, is_used)| *is_used);
        corners.map(|(point, _)| *point).collect()
    }

    /// How far a point is in front of the face that it is most in front of, in steps.
    fn outside_by(&self, point: Point) -> f64 {
        let sides = self.alive().map(|face| {
            let of = &self.faces[face as usize];
            (dot(of.normal, point) - of.offset) as f64 / of.length
        });
        sides.fold(f64::MIN, f64::max)
    }

    /// Faces that are next to each other and near one plane are one, with one normal.
    fn mesh(&self, name: &str, step: f64) -> Mesh {
        let alive: Vec<u32> = self.alive().collect();
        // The first face of each flat one, the least.
        let mut first: Vec<u32> = (0..self.faces.len() as u32).collect();
        let root = |first: &[u32], mut face: u32| {
            while first[face as usize] != face {
                face = first[face as usize];
            }
            face
        };
        for &face in &alive {
            for other in self.faces[face as usize].next_to {
                let beyond = |of: u32, by: u32| {
                    let corners = self.faces[by as usize].corners;
                    let far = corners
                        .into_iter()
                        .find(|it| !self.faces[of as usize].corners.contains(it));
                    far.map_or(0.0, |it| self.distance(of, it).abs())
                };
                if other < face || beyond(face, other) > NEAR || beyond(other, face) > NEAR {
                    continue;
                }
                let (one, two) = (root(&first, face), root(&first, other));
                let (least, most) = (one.min(two), one.max(two));
                first[most as usize] = least;
            }
        }
        let mut faces: Vec<(u32, u32)> = alive.iter().map(|&it| (root(&first, it), it)).collect();
        faces.sort_unstable();
        let mut normals: HashMap<u32, [f64; 3]> = HashMap::new();
        for &(flat, face) in &faces {
            let normal = normals.entry(flat).or_insert([0.0; 3]);
            let of = self.faces[face as usize].normal;
            for (sum, of) in normal.iter_mut().zip(of) {
                *sum += of as f64;
            }
        }
        let mut surface = Surface::default();
        let mut vertices: HashMap<(u32, u32), u32> = HashMap::new();
        for &(flat, face) in &faces {
            let corners = self.faces[face as usize].corners.map(|corner| {
                *vertices.entry((flat, corner)).or_insert_with(|| {
                    let at = self.points[corner as usize].map(|it| (it as f64 * step) as f32);
                    let normal = normals[&flat];
                    let length = normal.iter().map(|it| it * it).sum::<f64>().sqrt();
                    let normal = normal.map(|it| (it / length) as f32);
                    surface.positions.push(Vec3::from_array(at));
                    surface.normals.push(Vec3::from_array(normal));
                    surface.positions.len() as u32 - 1
                })
            });
            surface.triangles.push(corners);
        }
        Mesh {
            name: name.to_owned(),
            surfaces: vec![surface],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::f32::consts::TAU;
    use std::time::Instant;

    use glam::{DVec3, Quat};

    use super::*;
    use crate::model::Surface;

    /// Numbers from 0 to 1, the same on every machine for one seed.
    struct Seeded(u64);

    impl Seeded {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1 << 24) as f32
        }

        fn point(&mut self, size: Vec3) -> Vec3 {
            Vec3::new(self.next(), self.next(), self.next()) * size
        }
    }

    fn shape(positions: Vec<Vec3>, triangles: Vec<[u32; 3]>) -> Mesh {
        let normals = vec![Vec3::Y; positions.len()];
        let surface = Surface {
            positions,
            normals,
            triangles,
            ..Surface::default()
        };
        Mesh {
            name: "shape".to_owned(),
            surfaces: vec![surface],
        }
    }

    fn of_points(points: &[Vec3]) -> Result<Mesh, NotConvex> {
        convex(&shape(points.to_vec(), Vec::new()), || true)
    }

    /// The volume that the sign of its triangles says.
    fn volume(mesh: &Mesh) -> f64 {
        let surface = &mesh.surfaces[0];
        let triangles = surface.triangles.iter();
        let corners = triangles.map(|it| it.map(|at| surface.positions[at as usize].as_dvec3()));
        corners.map(|[a, b, c]| a.dot(b.cross(c)) / 6.0).sum()
    }

    fn corners(mesh: &Mesh) -> usize {
        let bits = |it: &Vec3| it.to_array().map(f32::to_bits);
        let all: std::collections::BTreeSet<_> =
            mesh.surfaces[0].positions.iter().map(bits).collect();
        all.len()
    }

    /// What a convex form must be, whatever the shape: closed, each face turned out and its normal
    /// that of the face, every point of the shape inside or on it within the tolerance, and more volume
    /// than none, and than the shape when it is closed.
    #[track_caller]
    fn assert_is_the_form(shape: &Mesh, form: &Mesh, what: &str) {
        let points: Vec<Vec3> = shape
            .surfaces
            .iter()
            .flat_map(|it| it.positions.clone())
            .collect();
        let largest = points
            .iter()
            .map(|it| it.abs().max_element())
            .fold(0.0, f32::max);
        let near = tolerance(largest);
        let surface = &form.surfaces[0];
        assert_eq!(form.surfaces.len(), 1, "{what}");
        assert!(corners(form) <= MOST_CORNERS, "{what}");
        let at = |index: u32| surface.positions[index as usize].as_dvec3();
        // Each edge once each way: two faces, turned alike.
        let mut edges: BTreeMap<([u32; 3], [u32; 3]), usize> = BTreeMap::new();
        let bits = |it: DVec3| it.as_vec3().to_array().map(f32::to_bits);
        for triangle in &surface.triangles {
            for edge in 0..3 {
                let (from, to) = (at(triangle[edge]), at(triangle[(edge + 1) % 3]));
                *edges.entry((bits(from), bits(to))).or_default() += 1;
            }
        }
        for (&(from, to), &count) in &edges {
            assert_eq!(count, 1, "{what}: {from:?} to {to:?}");
            assert_eq!(
                edges.get(&(to, from)),
                Some(&1),
                "{what}: {from:?} to {to:?} is open"
            );
        }
        let mut area = 0.0;
        for triangle in &surface.triangles {
            let [a, b, c] = triangle.map(at);
            let normal = (b - a).cross(c - a);
            area += normal.length() / 2.0;
            let normal = normal.normalize();
            for &corner in triangle {
                let given = surface.normals[corner as usize].as_dvec3();
                assert!(given.dot(normal) > 0.999, "{what}: {given} and {normal}");
            }
            // Out: its own corners and the points of the shape are behind each face, or on it.
            for point in surface.positions.iter().chain(&points) {
                let side = (point.as_dvec3() - a).dot(normal);
                assert!(
                    side <= near,
                    "{what}: {point} is {side} in front of {triangle:?}"
                );
            }
        }
        let held = volume(form);
        assert!(held > 0.0, "{what}: {held}");
        let closed = shape.surfaces[0].triangles.len();
        if closed > 0 {
            let given = volume(shape);
            assert!(held >= given - near * area, "{what}: {held} and {given}");
        }
    }

    /// A box of so many squares a side, its triangles looking out.
    fn divided_box(size: Vec3, squares: u32) -> Mesh {
        let mut positions = Vec::new();
        let mut triangles = Vec::new();
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        for axis in 0..3 {
            for sign in [-1.0, 1.0] {
                let normal = axes[axis] * sign;
                let (across, up) = (axes[(axis + 1) % 3] * sign, axes[(axis + 2) % 3]);
                let first = positions.len() as u32;
                let row = squares + 1;
                for v in 0..row {
                    for u in 0..row {
                        let [u, v] = [u, v].map(|it| it as f32 / squares as f32 * 2.0 - 1.0);
                        positions.push(size / 2.0 * (normal + across * u + up * v));
                    }
                }
                for v in 0..squares {
                    for u in 0..squares {
                        let at = first + v * row + u;
                        triangles.push([at, at + 1, at + row + 1]);
                        triangles.push([at, at + row + 1, at + row]);
                    }
                }
            }
        }
        shape(positions, triangles)
    }

    /// A sphere of so many sides and rings, closed at its poles.
    fn sphere(radius: f32, sides: u32, rings: u32) -> Mesh {
        let mut positions = vec![Vec3::Y * radius, -Vec3::Y * radius];
        for ring in 1..rings {
            let (y, across) = (ring as f32 / rings as f32 * TAU / 2.0).sin_cos();
            for side in 0..sides {
                let (z, x) = (side as f32 / sides as f32 * TAU).sin_cos();
                positions.push(Vec3::new(x * y, across, z * y) * radius);
            }
        }
        let at = |ring: u32, side: u32| 2 + (ring - 1) * sides + side % sides;
        let mut triangles = Vec::new();
        for side in 0..sides {
            triangles.push([0, at(1, side + 1), at(1, side)]);
            triangles.push([1, at(rings - 1, side), at(rings - 1, side + 1)]);
            for ring in 1..rings - 1 {
                let (one, two) = (at(ring, side), at(ring, side + 1));
                let (three, four) = (at(ring + 1, side + 1), at(ring + 1, side));
                triangles.push([one, two, three]);
                triangles.push([one, three, four]);
            }
        }
        shape(positions, triangles)
    }

    fn moved(mut mesh: Mesh, turn: Quat, by: Vec3) -> Mesh {
        for point in &mut mesh.surfaces[0].positions {
            *point = turn * *point + by;
        }
        mesh
    }

    fn tilted() -> Quat {
        Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalize(), 0.7)
    }

    #[test]
    fn the_convex_form_holds_every_point_of_the_shape() {
        for seed in 1..60_u64 {
            let mut numbers = Seeded(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let size = numbers.point(Vec3::splat(3.0)) + Vec3::splat(0.01);
            let away = numbers.point(Vec3::splat(20.0)) - Vec3::splat(10.0);
            let count = 4 + (seed as usize * 37) % 2_000;
            let points: Vec<Vec3> = (0..count).map(|_| numbers.point(size) + away).collect();
            let what = format!("seed {seed}, {count} points");
            let form = of_points(&points).unwrap_or_else(|why| panic!("{what}: {why:?}"));
            assert_is_the_form(&shape(points, Vec::new()), &form, &what);
        }
        // On a sphere: each point is a corner.
        let mut numbers = Seeded(7);
        let points: Vec<Vec3> = (0..200)
            .map(|_| (numbers.point(Vec3::splat(2.0)) - Vec3::ONE).normalize() * 0.3)
            .collect();
        let form = of_points(&points).expect("on a sphere");
        assert_is_the_form(&shape(points, Vec::new()), &form, "on a sphere");
        assert_eq!(corners(&form), 200);
        for (what, shape, count) in [
            ("a sphere", sphere(0.5, 12, 6), 62),
            (
                "a sphere turned, far from its pivot",
                moved(sphere(2.0, 16, 8), tilted(), Vec3::new(900.0, -40.0, 3.0)),
                114,
            ),
            (
                "a box divided",
                divided_box(Vec3::new(1.0, 2.0, 3.0), 20),
                8,
            ),
            (
                "a box divided and turned",
                moved(
                    divided_box(Vec3::new(1.0, 0.5, 0.2), 40),
                    tilted(),
                    Vec3::ZERO,
                ),
                8,
            ),
            (
                "a box far from its pivot",
                moved(
                    divided_box(Vec3::ONE, 10),
                    tilted(),
                    Vec3::new(-1000.0, 500.0, 30.0),
                ),
                8,
            ),
            (
                "a very small box",
                moved(
                    divided_box(Vec3::splat(1e-5), 5),
                    tilted(),
                    Vec3::splat(1e-5),
                ),
                8,
            ),
        ] {
            let form = convex(&shape, || true).unwrap_or_else(|why| panic!("{what}: {why:?}"));
            assert_is_the_form(&shape, &form, what);
            assert_eq!(corners(&form), count, "{what}");
        }
        // Long and thin, turned.
        let mut needle = Vec::new();
        for side in 0..8 {
            let (z, x) = (side as f32 / 8.0 * TAU).sin_cos();
            for y in [-5.0, -1.0, 2.0, 5.0] {
                needle.push(tilted() * Vec3::new(x * 0.0005, y, z * 0.0005));
            }
        }
        let form = of_points(&needle).expect("a needle");
        assert_is_the_form(&shape(needle, Vec::new()), &form, "a needle");
        assert_eq!(corners(&form), 16);
        // A box is its own form: eight corners, twelve triangles, six normals.
        let form = convex(&divided_box(Vec3::ONE, 7), || true).expect("a box");
        assert_eq!(form.triangle_count(), 12);
        assert_eq!(form.surfaces[0].positions.len(), 24);
    }

    #[test]
    fn a_shape_of_too_many_corners_is_refused_and_says_what_to_do() {
        let many = sphere(1.0, 64, 32);
        assert_eq!(
            convex(&many, || true),
            Err(NotConvex::TooManyCorners(64 * 31 + 2))
        );
        // Just enough: 255 of them.
        let enough = sphere(1.0, 23, 12);
        let form = convex(&enough, || true).expect("23 sides");
        assert_eq!(corners(&form), 23 * 11 + 2);
    }

    #[test]
    fn a_flat_shape_has_no_convex_form_and_is_refused() {
        let disc = |turn: Quat| {
            let mut points = vec![Vec3::ZERO];
            for side in 0..32 {
                let (z, x) = (side as f32 / 32.0 * TAU).sin_cos();
                points.push(turn * Vec3::new(x, 0.0, z) + Vec3::new(3.0, 1.0, -2.0));
            }
            points[0] = turn * Vec3::ZERO + Vec3::new(3.0, 1.0, -2.0);
            points
        };
        let flat = [
            ("nothing", Vec::new()),
            ("a point", vec![Vec3::ONE; 5]),
            ("the pivot", vec![Vec3::ZERO; 5]),
            (
                "a line",
                (0..10).map(|it| tilted() * Vec3::X * it as f32).collect(),
            ),
            ("a disc", disc(Quat::IDENTITY)),
            ("a disc that is turned", disc(tilted())),
            ("three points", vec![Vec3::X, Vec3::Y, Vec3::Z]),
        ];
        for (what, points) in flat {
            assert_eq!(of_points(&points), Err(NotConvex::Flat), "{what}");
        }
        // As thin as a sheet of paper is not flat.
        let mut sheet = disc(tilted());
        sheet.push(tilted() * Vec3::new(0.0, 0.0001, 0.0) + Vec3::new(3.0, 1.0, -2.0));
        assert!(of_points(&sheet).is_ok());
    }

    #[test]
    fn the_same_shape_gives_the_same_bytes() {
        let bytes = |mesh: &Mesh| {
            let surface = &mesh.surfaces[0];
            let floats = surface.positions.iter().chain(&surface.normals);
            let floats: Vec<u32> = floats
                .flat_map(|it| it.to_array().map(f32::to_bits))
                .collect();
            (floats, surface.triangles.clone())
        };
        let mut numbers = Seeded(42);
        let points: Vec<Vec3> = (0..3_000)
            .map(|_| numbers.point(Vec3::new(1.0, 2.0, 0.5)))
            .collect();
        let first = of_points(&points).expect("a cloud");
        assert_eq!(bytes(&first), bytes(&of_points(&points).expect("again")));
        // Whatever order its points are given in.
        let mut shuffled = points.clone();
        shuffled.reverse();
        shuffled.rotate_left(1_234);
        assert_eq!(
            bytes(&first),
            bytes(&of_points(&shuffled).expect("shuffled"))
        );
    }

    #[test]
    fn a_shape_of_a_million_points_takes_seconds() {
        let mut numbers = Seeded(3);
        let cloud: Vec<Vec3> = (0..1_000_000).map(|_| numbers.point(Vec3::ONE)).collect();
        // Every one a corner: the worst there is.
        let round = sphere(1.0, 1_000, 1_000);
        for (what, shape) in [
            ("in a box", shape(cloud, Vec::new())),
            ("on a sphere", round),
        ] {
            let clock = Instant::now();
            let made = convex(&shape, || true);
            let took = clock.elapsed();
            eprintln!(
                "a million points {what}: {took:?}, {:?}",
                made.as_ref().map(corners)
            );
            assert!(took.as_secs() < 30, "{what}: {took:?}");
        }
    }
}
