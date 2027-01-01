//! A mesh seen as a skin: its corners joined by their places, and what it costs to go from a face
//! to the next. The zones and the masks both start from it.

use std::collections::HashMap;
use std::ops::ControlFlow;

use glam::{DVec3, Mat4, Vec3};

use crate::model::Surface;

/// Corners nearer than this are one, and a face thinner than this is none: a share of the diagonal
/// of the box around the shape.
pub(crate) const TOLERANCE: f64 = 1e-5;

/// To go over a bend that is round costs this share of its angle. In a hollow, all of it.
const ROUND: f64 = 0.05;
/// To go along the surface costs this for the side of a square as large as the loose piece, in
/// radians of hollow. It gives an order to the faces between two hollows.
const ALONG: f64 = 0.2;
/// Under this angle, in radians, a surface goes on smoothly from a face to the next.
const SMOOTH: f64 = 0.7;

/// Past this many faces around one edge or one corner, each is linked to the first one only: a file
/// made to harm would ask for the square of them.
pub(crate) const CROWD: usize = 8;

/// No point, or no joint.
pub(crate) const NONE: u32 = u32::MAX;

/// The skin of some surfaces of a model, in its space: see the [zones](crate::zones).
#[derive(Clone, Debug)]
pub struct Shape {
    pub(crate) points: Vec<Vec3>,
    pub(crate) faces: Vec<Face>,
    /// Nothing for a face that is not whole.
    pub(crate) areas: Vec<f64>,
    /// Those of the first face, then those of the second…
    links: Vec<Link>,
    /// Where those of each face begin, and the end.
    starts: Vec<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct Face {
    pub points: [u32; 3],
    /// Out of the solid, whatever the way the face is turned. Zero for a face that is not whole:
    /// one without area, or with a corner that is not a number.
    pub normal: Vec3,
    /// What each corner shares with those of the faces that go on smoothly around the same point.
    pub joints: [u32; 3],
}

impl Face {
    pub fn is_whole(&self) -> bool {
        self.normal != Vec3::ZERO
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub to: u32,
    pub cost: f32,
}

/// Two faces that touch.
struct Pair {
    faces: [u32; 2],
    /// Whether they are the only two along a whole edge.
    plain: bool,
}

impl Shape {
    /// `world` goes from the space of the surfaces to the one of the model:
    /// [`Part::world`](crate::model::Part::world). The surfaces are those a zone may cover, all the
    /// ones of a mesh or one of them.
    pub fn new<'a>(surfaces: impl IntoIterator<Item = &'a Surface>, world: Mat4) -> Self {
        let surfaces = surfaces.into_iter().map(|surface| (surface, world));
        Self::of(&surfaces.collect::<Vec<_>>())
    }

    /// The same for surfaces that are not all in the same place.
    pub(crate) fn of(surfaces: &[(&Surface, Mat4)]) -> Self {
        let (points, corners, tolerance) = joined(surfaces);
        let mirrored = surfaces.iter().flat_map(|(surface, world)| {
            std::iter::repeat_n(world.determinant() < 0.0, surface.triangles.len())
        });
        let mirrored: Vec<bool> = mirrored.collect();
        let mut areas = Vec::with_capacity(corners.len());
        let mut faces = Vec::with_capacity(corners.len());
        for corners in corners {
            let (normal, area) = plane(&points, corners, tolerance).unwrap_or_default();
            areas.push(area);
            faces.push(Face {
                points: corners,
                normal,
                joints: [NONE; 3],
            });
        }
        let mut shape = Self {
            points,
            faces,
            areas,
            links: Vec::new(),
            starts: Vec::new(),
        };
        shape.link(&mirrored);
        shape
    }

    /// The places of the corners of a whole face.
    pub(crate) fn corners(&self, face: usize) -> Option<[DVec3; 3]> {
        let face = &self.faces[face];
        let place = |point: u32| self.points[point as usize].as_dvec3();
        face.is_whole().then(|| face.points.map(place))
    }

    pub(crate) fn links_of(&self, face: usize) -> &[Link] {
        &self.links[self.starts[face] as usize..self.starts[face + 1] as usize]
    }

    fn link(&mut self, mirrored: &[bool]) {
        let count = self.faces.len();
        let edges = self.edges();
        let mut pairs = Vec::with_capacity(edges.len() / 2);
        let mut sides = Groups::new(count);
        // The corners around a point that edges join, smoothly or not.
        let mut fans = Groups::new(count * 3);
        for edge in edges.chunk_by(|a, b| a.points == b.points) {
            for_pairs(edge, |a, b| {
                let plain = edge.len() == 2;
                pairs.push(Pair {
                    faces: [a.face, b.face],
                    plain,
                });
                if plain {
                    // Two faces turned the same way go along their edge in opposite ways, unless one
                    // of them is seen in a mirror.
                    let other = mirrored[a.face as usize] != mirrored[b.face as usize];
                    sides.join(a.face, b.face, (a.forward == b.forward) != other);
                }
                fans.join(a.corners[0], b.corners[0], false);
                fans.join(a.corners[1], b.corners[1], false);
            });
        }
        self.turn_out(&mut sides, mirrored);
        self.join_smooth(&edges);
        self.link_by_corners(&mut fans, &mut pairs);

        let mut pieces = Groups::new(count);
        for pair in &pairs {
            pieces.join(pair.faces[0], pair.faces[1], false);
        }
        let mut piece_areas = vec![0.0_f64; count];
        for (face, area) in (0..).zip(&self.areas) {
            piece_areas[pieces.root(face).0 as usize] += *area;
        }
        let costs = pairs.iter().map(|pair| {
            let area = piece_areas[pieces.root(pair.faces[0]).0 as usize];
            self.cost(pair, area.sqrt()) as f32
        });
        let costs: Vec<f32> = costs.collect();
        self.keep(&pairs, &costs);
    }

    /// The three edges of each whole face, those of the same points together.
    pub(crate) fn edges(&self) -> Vec<Edge> {
        let mut edges = Vec::with_capacity(self.faces.len() * 3);
        for (index, face) in (0..).zip(&self.faces) {
            if !face.is_whole() {
                continue;
            }
            for (from, to) in [(0, 1), (1, 2), (2, 0)] {
                let points = [from, to].map(|corner: u32| face.points[corner as usize]);
                let corners = [index * 3 + from, index * 3 + to];
                let forward = points[0] < points[1];
                let flip = |[a, b]: [u32; 2]| if forward { [a, b] } else { [b, a] };
                edges.push(Edge {
                    points: flip(points),
                    face: index,
                    corners: flip(corners),
                    forward,
                });
            }
        }
        edges.sort_unstable_by_key(|edge| (edge.points, edge.face));
        edges
    }

    /// Turns the normals of the faces joined by their edges out of the solid. The ways the corners
    /// turn say where that is: most of the area wins, so a few faces turned over change nothing.
    fn turn_out(&mut self, sides: &mut Groups, mirrored: &[bool]) {
        let mut votes = vec![0.0_f64; self.faces.len()];
        for (face, area) in (0..).zip(&self.areas) {
            let (root, other) = sides.root(face);
            votes[root as usize] += if other { -*area } else { *area };
        }
        for (index, face) in (0..).zip(&mut self.faces) {
            let (root, other) = sides.root(index);
            if (votes[root as usize] < 0.0) != (other != mirrored[index as usize]) {
                face.normal = -face.normal;
            }
        }
    }

    /// Gives one joint to the corners around a point that go on smoothly from face to face.
    fn join_smooth(&mut self, edges: &[Edge]) {
        let mut joints = Groups::new(self.faces.len() * 3);
        for edge in edges.chunk_by(|a, b| a.points == b.points) {
            for_pairs(edge, |a, b| {
                let normals = [a.face, b.face].map(|face| self.faces[face as usize].normal);
                if angle(normals) < SMOOTH {
                    joints.join(a.corners[0], b.corners[0], false);
                    joints.join(a.corners[1], b.corners[1], false);
                }
            });
        }
        // A face that is not whole has no neighbour: its corners go with one at the same place.
        let mut at_point = vec![NONE; self.points.len()];
        for (index, face) in (0..).zip(&mut self.faces) {
            if face.is_whole() {
                face.joints = [0, 1, 2].map(|corner| joints.root(index * 3 + corner).0);
                for (point, joint) in face.points.into_iter().zip(face.joints) {
                    let known = &mut at_point[point as usize];
                    *known = joint.min(*known);
                }
            }
        }
        for face in self.faces.iter_mut().filter(|face| !face.is_whole()) {
            let joint = |point: u32| at_point.get(point as usize).copied().unwrap_or(NONE);
            face.joints = face.points.map(joint);
        }
    }

    /// Links the faces that share a point and that no edge joins around it: where a large face
    /// meets two small ones, the edges are not the same.
    fn link_by_corners(&self, fans: &mut Groups, pairs: &mut Vec<Pair>) {
        let whole = (0..).zip(&self.faces).filter(|(_, face)| face.is_whole());
        let corners = whole.flat_map(|(index, face)| {
            let corners = (0..).zip(face.points);
            corners.map(move |(corner, point)| (point, index * 3 + corner))
        });
        let mut corners: Vec<(u32, u32)> = corners.collect();
        corners.sort_unstable();
        for around in corners.chunk_by(|a, b| a.0 == b.0) {
            let first = fans.root(around[0].1).0;
            if around.iter().all(|corner| fans.root(corner.1).0 == first) {
                continue;
            }
            for_pairs(around, |a, b| {
                if fans.root(a.1).0 != fans.root(b.1).0 {
                    pairs.push(Pair {
                        faces: [a.1 / 3, b.1 / 3],
                        plain: false,
                    });
                }
            });
        }
    }

    /// What it costs to go from one face of a pair to the other, on a loose piece of this size.
    fn cost(&self, pair: &Pair, size: f64) -> f64 {
        let faces = pair.faces.map(|face| &self.faces[face as usize]);
        let middle = |face: &Face| {
            let [a, b, c] = face.points.map(|p| self.points[p as usize].as_dvec3());
            (a + b + c) / 3.0
        };
        let way = middle(faces[1]) - middle(faces[0]);
        let normals = faces.map(|face| face.normal);
        // In a hollow, each face is in front of the other.
        let ahead = (normals[0].as_dvec3() - normals[1].as_dvec3()).dot(way);
        // Where more than two faces meet, nothing says which one goes on: a bend is dear.
        let dear = ahead > 0.0 || !pair.plain;
        let bend = angle(normals) * if dear { 1.0 } else { ROUND };
        bend + ALONG * way.length() / size
    }

    /// Puts the links of each face together.
    fn keep(&mut self, pairs: &[Pair], costs: &[f32]) {
        let mut starts = vec![0_u32; self.faces.len() + 1];
        for face in pairs.iter().flat_map(|pair| pair.faces) {
            starts[face as usize + 1] += 1;
        }
        let mut end = 0;
        for start in &mut starts {
            end += *start;
            *start = end;
        }
        let mut next = starts.clone();
        let mut links = vec![Link { to: 0, cost: 0.0 }; end as usize];
        for (pair, &cost) in pairs.iter().zip(costs) {
            let [a, b] = pair.faces;
            for (from, to) in [(a, b), (b, a)] {
                let place = &mut next[from as usize];
                links[*place as usize] = Link { to, cost };
                *place += 1;
            }
        }
        self.starts = starts;
        self.links = links;
    }
}

/// An edge of a face.
pub(crate) struct Edge {
    /// The lowest first.
    pub points: [u32; 2],
    pub face: u32,
    /// The corners of the face at these points: three for each face, one face after the other.
    pub corners: [u32; 2],
    /// Whether the face goes along it from the first point to the second.
    forward: bool,
}

/// Every two of a few, and each with the first one when they are many.
fn for_pairs<T>(all: &[T], mut each: impl FnMut(&T, &T)) {
    let firsts = if all.len() > CROWD { 1 } else { all.len() };
    for (rank, a) in all.iter().enumerate().take(firsts) {
        for b in &all[rank + 1..] {
            each(a, b);
        }
    }
}

/// The angle between two directions of length 1, exact when it is small.
fn angle([a, b]: [Vec3; 2]) -> f64 {
    let (a, b) = (a.as_dvec3(), b.as_dvec3());
    a.cross(b).length().atan2(a.dot(b))
}

/// The normal and the area of a face, unless it has none.
fn plane(points: &[Vec3], corners: [u32; 3], tolerance: f64) -> Option<(Vec3, f64)> {
    if corners.contains(&NONE) {
        return None;
    }
    let [a, b, c] = corners.map(|corner| points[corner as usize].as_dvec3());
    let across = (b - a).cross(c - a);
    let twice = across.length();
    let longest = (b - a).length().max((c - b).length()).max((a - c).length());
    let whole = twice > longest * tolerance && twice.is_normal();
    whole.then(|| ((across / twice).as_vec3(), twice / 2.0))
}

/// The points of some surfaces, each once whatever the number of vertices there, the corners of the
/// triangles among them, and how near two places are the same one.
pub(crate) fn joined(surfaces: &[(&Surface, Mat4)]) -> (Vec<Vec3>, Vec<[u32; 3]>, f64) {
    let [min, max] = ends(surfaces);
    let tolerance = (max.as_dvec3() - min.as_dvec3()).length() * TOLERANCE;
    let (points, corners) = joined_within(surfaces, tolerance);
    (points, corners, tolerance)
}

/// Where a vertex of a surface is in the model, when it is somewhere.
fn placed((surface, world): (&Surface, Mat4), vertex: u32) -> Option<Vec3> {
    let place = world.transform_point3(surface.positions[vertex as usize]);
    place.is_finite().then_some(place)
}

/// The two ends of the box around some surfaces: the first one is over the last one when they show nothing.
pub(crate) fn ends(surfaces: &[(&Surface, Mat4)]) -> [Vec3; 2] {
    // By the triangles: a file may keep the vertices of several meshes in one list.
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for &surface in surfaces {
        for &vertex in surface.0.triangles.iter().flatten() {
            if let Some(place) = placed(surface, vertex) {
                (min, max) = (min.min(place), max.max(place));
            }
        }
    }
    [min, max]
}

/// The points and the corners of [`joined`], when it is said how near two places are the same one.
pub(crate) fn joined_within(
    surfaces: &[(&Surface, Mat4)],
    tolerance: f64,
) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut places = Points::new(tolerance);
    let mut corners = Vec::new();
    for &surface in surfaces {
        let mut point = |vertex| placed(surface, vertex).map_or(NONE, |at| places.point_at(at));
        let Surface {
            positions,
            triangles,
            ..
        } = surface.0;
        // A few triangles of a long list, used many times, would ask for that list each time.
        if positions.len() > triangles.len() * 3 {
            corners.extend(triangles.iter().map(|triangle| triangle.map(&mut point)));
            continue;
        }
        let mut known = vec![None; positions.len()];
        for triangle in triangles {
            corners.push(
                triangle.map(|vertex| *known[vertex as usize].get_or_insert_with(|| point(vertex))),
            );
        }
    }
    (places.points, corners)
}

/// Points told apart by their places, found again through a grid.
pub(crate) struct Points {
    points: Vec<Vec3>,
    tolerance: f64,
    /// The last point put in each cell.
    cells: HashMap<[i64; 3], u32>,
    /// The one put in the same cell before each point.
    before: Vec<u32>,
}

impl Points {
    pub fn new(tolerance: f64) -> Self {
        Self {
            points: Vec::new(),
            tolerance,
            cells: HashMap::new(),
            before: Vec::new(),
        }
    }

    fn point_at(&mut self, place: Vec3) -> u32 {
        let known = self.beside(place, |at, is_near| match is_near {
            true => ControlFlow::Break(at),
            false => ControlFlow::Continue(()),
        });
        match known {
            ControlFlow::Break(at) => at,
            ControlFlow::Continue(()) => self.put(place),
        }
    }

    /// Twice the tolerance: a cell never holds more than a few points of [`Self::point_at`], and a point is
    /// looked for in eight cells at most.
    fn cell(&self, place: DVec3) -> [i64; 3] {
        let at = (place / (self.tolerance * 2.0)).floor();
        at.to_array().map(|side| side as i64)
    }

    /// Gives to `found` the points around a place, and whether each is near enough to be the same one, until it
    /// breaks.
    pub fn beside<B>(
        &self,
        place: Vec3,
        mut found: impl FnMut(u32, bool) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        let exact = place.as_dvec3();
        let low = self.cell(exact - self.tolerance);
        let high = self.cell(exact + self.tolerance);
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    let mut at = self.cells.get(&[x, y, z]).copied().unwrap_or(NONE);
                    while at != NONE {
                        let known = self.points[at as usize].as_dvec3();
                        found(at, known.distance(exact) <= self.tolerance)?;
                        at = self.before[at as usize];
                    }
                }
            }
        }
        ControlFlow::Continue(())
    }

    /// One more, whatever is near it.
    pub fn put(&mut self, place: Vec3) -> u32 {
        let new = self.points.len() as u32;
        let cell = self.cell(place.as_dvec3());
        let before = self.cells.insert(cell, new);
        self.points.push(place);
        self.before.push(before.unwrap_or(NONE));
        new
    }
}

/// Things that are together, each turned the same way as the first of its group or the other way.
pub(crate) struct Groups {
    /// One nearer to the first of the group. The first is its own.
    up: Vec<u32>,
    /// Whether each is turned the other way than that one.
    other: Vec<bool>,
}

impl Groups {
    pub fn new(count: usize) -> Self {
        Self {
            up: (0..count as u32).collect(),
            other: vec![false; count],
        }
    }

    /// The first of a group, and whether this one is turned the other way.
    pub fn root(&mut self, of: u32) -> (u32, bool) {
        let mut at = of as usize;
        let mut other = false;
        while self.up[at] as usize != at {
            // Halves the way for the next time.
            let up = self.up[at] as usize;
            self.other[at] ^= self.other[up];
            self.up[at] = self.up[up];
            other ^= self.other[at];
            at = self.up[at] as usize;
        }
        (at as u32, other)
    }

    /// Does nothing when they already are together.
    pub fn join(&mut self, a: u32, b: u32, opposite: bool) {
        let ((a, a_other), (b, b_other)) = (self.root(a), self.root(b));
        if a != b {
            let (first, second) = (a.min(b) as usize, a.max(b) as usize);
            self.up[second] = first as u32;
            self.other[second] = a_other ^ b_other ^ opposite;
        }
    }
}
