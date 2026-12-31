//! A shape as plain triangles: what is left of a cut. Each of its points is there once, so which ones
//! are one is known without looking at how near they are, and its faces keep the picture and the
//! normals of the shape they were cut from: two pieces of one cut are lit as the whole.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::f64::consts::PI;

use glam::{DVec2, DVec3, I64Vec3};

use super::caps::{at_most_with_holes, cut_holed};
use super::skin::{Face, Geometry, Plane, Source, Spot, Vertex, finish, split};
use super::{NEAR, Refusal, SMALLEST, grouped};

/// Nearer to the plane of a cut than this, a point is on it: nothing smaller is seen, and a cut so near
/// a point would leave a sliver.
pub(super) const ON: f64 = SMALLEST;
/// The points where a cut is closed, all together. Each outline with its holes is cut in a time that
/// grows with the cube of its points: this many are ten of the largest ones.
pub(super) const MOST_CUT: usize = 10_000;
/// Nearer to the line between its neighbours than this, a point of a cut is on it: a shape is kept to
/// the micrometre, and a triangle so thin would have no area there.
const STRAIGHT: f64 = NEAR;
/// In how many places a function is looked at, to know whether it mirrors an open shape.
const PLACES: usize = 8;

#[derive(Clone, Debug)]
pub(super) struct Mesh {
    pub points: Vec<DVec3>,
    /// What each corner of a face is drawn with, its point included: the spots of the faces name them.
    pub vertices: Vec<Vertex>,
    /// Turned out.
    pub faces: Vec<Face>,
    /// Whether it has a hole that nothing closes: then nothing closes a cut either.
    pub is_open: bool,
    /// How many cuts made it.
    pub cuts: u32,
}

/// What a cut does.
pub(super) enum Cut {
    Nothing,
    All,
    Made(Mesh),
}

impl Mesh {
    /// Keeps the points and the vertices that the faces use, in the order they are first met.
    pub fn new(points: &[DVec3], vertices: &[Vertex], mut faces: Vec<Face>, is_open: bool) -> Self {
        let mut point_at = vec![u32::MAX; points.len()];
        let mut spot_at = vec![u32::MAX; vertices.len()];
        let (mut kept, mut laid) = (Vec::new(), Vec::new());
        for face in &mut faces {
            for corner in 0..3 {
                let point = face.points[corner] as usize;
                if point_at[point] == u32::MAX {
                    point_at[point] = kept.len() as u32;
                    kept.push(points[point]);
                }
                face.points[corner] = point_at[point];
                let spot = face.spots[corner] as usize;
                if spot_at[spot] == u32::MAX {
                    spot_at[spot] = laid.len() as u32;
                    laid.push(vertices[spot]);
                }
                face.spots[corner] = spot_at[spot];
            }
        }
        let mut mesh = Self {
            points: kept,
            vertices: laid,
            faces,
            is_open,
            cuts: 0,
        };
        mesh.measure();
        mesh
    }

    /// Each face weighs its own area: the halves of a quad are no longer known.
    fn measure(&mut self) {
        for face in &mut self.faces {
            let [a, b, c] = face.points.map(|point| self.points[point as usize]);
            face.area = (b - a).cross(c - a);
            face.is_half = false;
        }
    }

    pub fn faces(&self) -> usize {
        self.faces.len()
    }

    pub fn dress(self) -> Geometry {
        let vertices = self.vertices.clone();
        let triangles = self.faces.iter().map(|face| face.spots).collect();
        let marks = if self.faces.iter().all(|face| face.mark == 0) {
            Vec::new()
        } else {
            self.faces.iter().map(|face| face.mark).collect()
        };
        Geometry {
            source: Source::Mesh(self),
            vertices,
            triangles,
            marks,
        }
    }

    /// Takes off what is on the side of `way`, of length 1, by the plane through `point`. The faces
    /// that close it are of `mark`.
    pub fn cut(&self, point: DVec3, way: DVec3, mark: u32) -> Result<Cut, Refusal> {
        // Once for each point: two faces that share it see it on the same side.
        let sides: Vec<f64> = self
            .points
            .iter()
            .map(|&at| {
                let side = (at - point).dot(way);
                if side.abs() < ON { 0.0 } else { side }
            })
            .collect();
        if sides.iter().all(|&side| side <= 0.0) {
            return Ok(Cut::Nothing);
        }
        if sides.iter().all(|&side| side > 0.0) {
            return Ok(Cut::All);
        }
        let mut cutter = Cutter {
            sides,
            points: self.points.clone(),
            vertices: self.vertices.clone(),
            faces: Vec::with_capacity(self.faces.len()),
            crossings: HashMap::new(),
            laid: HashMap::new(),
        };
        for face in &self.faces {
            cutter.clip(face, way);
        }
        if cutter.faces.is_empty() {
            return Ok(Cut::All);
        }
        let cut = self.cuts + 1;
        cutter.weld();
        if !self.is_open {
            cutter.close(way, cut, mark)?;
        }
        let mut mesh = Self::new(&cutter.points, &cutter.vertices, cutter.faces, self.is_open);
        mesh.cuts = cut;
        Ok(Cut::Made(mesh))
    }

    /// The same with its points where the function says, each asked for once. Its normals are found
    /// again from its faces, as those of a skin. The faces are turned again when it mirrors, and their
    /// picture with them: it is never seen in a mirror. Each point keeps its place on the picture, but
    /// for U, which goes the other way when it mirrors: that is said beside it.
    pub fn warped<E: From<Refusal>>(
        &self,
        mut function: impl FnMut(DVec3) -> Result<DVec3, E>,
    ) -> Result<(Self, bool), E> {
        let mut points = Vec::with_capacity(self.points.len());
        for &point in &self.points {
            points.push(function(point)?);
        }
        let mut mesh = Self {
            points,
            vertices: Vec::new(),
            faces: self.faces.clone(),
            is_open: self.is_open,
            cuts: self.cuts,
        };
        mesh.measure();
        let mirrors = if self.is_open {
            self.mirrors(&mesh, &mut function)
        } else {
            mesh.is_inside_out()?
        };
        let mut spots: Vec<Spot> = self
            .vertices
            .iter()
            .map(|vertex| Spot {
                uv: vertex.uv,
                around: vertex.around,
                piece: vertex.piece,
            })
            .collect();
        if mirrors {
            for face in &mut mesh.faces {
                face.points.swap(1, 2);
                face.spots.swap(1, 2);
                face.round.swap(0, 2);
                face.area = -face.area;
            }
            for spot in &mut spots {
                spot.uv.x = -spot.uv.x;
            }
        }
        let (vertices, triangles) = finish(&mesh.points, &spots, &mesh.faces);
        for (face, spots) in mesh.faces.iter_mut().zip(triangles) {
            face.spots = spots;
        }
        mesh.vertices = vertices;
        Ok((mesh, mirrors))
    }

    /// How many triangles [`Mesh::divided`] makes at least, known at once: one for each row of each
    /// face.
    pub fn divided_least(&self, length: f64) -> u64 {
        self.faces.iter().fold(0_u64, |sum, face| {
            sum.saturating_add(Rows::new(&self.points, face.points, length).most())
        })
    }

    /// How many triangles [`Mesh::divided`] makes, each row of each face looked at once.
    pub fn divided_count(&self, length: f64) -> u64 {
        self.faces.iter().fold(0_u64, |sum, face| {
            let rows = Rows::new(&self.points, face.points, length);
            sum.saturating_add(rows.count(&self.points, face.points, length))
        })
    }

    /// The same, with points along its sides and inside its faces, so that no side of a triangle is
    /// longer than `length`. Each side is cut by what it is alone: the faces on both sides of it have the
    /// same points there, whatever their order. Inside a face, they are on rows of its own.
    pub fn divided(&self, length: f64) -> Self {
        let mut divider = Divider {
            length,
            points: self.points.clone(),
            vertices: self.vertices.clone(),
            faces: Vec::with_capacity(self.faces.len()),
            sides: HashMap::new(),
            laid: HashMap::new(),
        };
        for face in &self.faces {
            divider.divide(face);
        }
        let mut mesh = Self::new(
            &divider.points,
            &divider.vertices,
            divider.faces,
            self.is_open,
        );
        mesh.cuts = self.cuts;
        mesh
    }

    /// Whether a closed shape holds a volume of the wrong sign.
    fn is_inside_out(&self) -> Result<bool, Refusal> {
        let centre = self.points.iter().sum::<DVec3>() / self.points.len() as f64;
        let (mut volume, mut area) = (0.0, 0.0);
        for face in &self.faces {
            let [a, b, c] = face
                .points
                .map(|point| self.points[point as usize] - centre);
            volume += a.dot(b.cross(c));
            area += face.area.length();
        }
        let far = self.points.iter().map(|p| p.distance(centre));
        let far = far.fold(0.0, f64::max);
        if volume.abs() <= 1e-9 * area * far {
            return Err(Refusal::new(
                "it has no thickness, so nothing says which side is its outside",
            ));
        }
        Ok(volume < 0.0)
    }

    /// Whether the function that made `after` mirrors this open shape: it is asked for a point beside
    /// some of its faces, as for an open skin. No when nothing tells, or when it says both.
    fn mirrors<E>(
        &self,
        after: &Self,
        function: &mut impl FnMut(DVec3) -> Result<DVec3, E>,
    ) -> bool {
        let count = self.faces.len();
        let mut known = None;
        for place in 0..PLACES {
            let index = (2 * place + 1) * count / (2 * PLACES);
            let face = &self.faces[index];
            let before = face.area;
            if before.length() < NEAR * NEAR {
                continue;
            }
            let at = face.points[0] as usize;
            let out = before.normalize() * (before.length().sqrt() / 4.0);
            let asked = [(1.0, out), (-1.0, -out)]
                .into_iter()
                .find_map(|(way, step)| {
                    let to = function(self.points[at] + step).ok()?;
                    Some((to - after.points[at]) * way)
                });
            let Some(out) = asked else {
                continue;
            };
            let area = after.faces[index].area;
            let kept = area.dot(out);
            let size = out.length().max(area.length().sqrt());
            if kept.abs() <= 1e-6 * area.length() * size {
                continue;
            }
            let now = kept < 0.0;
            if *known.get_or_insert(now) != now {
                return false;
            }
        }
        known.unwrap_or(false)
    }
}

/// In how many equal pieces a side or a row is cut: as few as leave none longer than half the length.
/// Two rows that follow each other are as near: a triangle between them is not longer than the length.
fn pieces(from: DVec3, to: DVec3, length: f64) -> u64 {
    // A number too large for it is over any budget.
    ((from.distance(to) * 2.0 / length).ceil() as u64).max(1)
}

/// Where the point is that is `step` pieces from `from` on a side cut in `count`: found from the lower
/// of its two points, as both faces of the side find it.
fn on_side(points: &[DVec3], from: u32, to: u32, count: u64, step: u64) -> DVec3 {
    let (low, high, step) = if from < to {
        (from, to, step)
    } else {
        (to, from, count - step)
    };
    let (low, high) = (points[low as usize], points[high as usize]);
    match step {
        0 => low,
        _ if step == count => high,
        _ => low.lerp(high, step as f64 / count as f64),
    }
}

/// How a face is cut: in rows across it, from the corner in front of its shortest side to that side,
/// each in as many pieces as its length asks. A thin face makes few triangles, as thin as it is.
struct Rows {
    /// The corner they start from, then the two others, in the order of the face.
    corners: [usize; 3],
    /// The pieces of the sides from the first corner to the second and to the third, then of the side
    /// across.
    pieces: [u64; 3],
}

impl Rows {
    fn new(points: &[DVec3], face: [u32; 3], length: f64) -> Self {
        let place = |corner: usize| points[face[corner % 3] as usize];
        let long = |side: usize| place(side).distance(place(side + 1));
        let shortest = (0..3).min_by(|&a, &b| long(a).total_cmp(&long(b)));
        let first = (shortest.unwrap_or(0) + 2) % 3;
        let corners = [first, (first + 1) % 3, (first + 2) % 3];
        let [a, b, c] = corners.map(place);
        Self {
            corners,
            pieces: [
                pieces(a, b, length),
                pieces(a, c, length),
                pieces(b, c, length),
            ],
        }
    }

    /// How many rows follow the first corner: as many as the pieces of the side from it that has most.
    /// Each makes one triangle at least.
    fn most(&self) -> u64 {
        self.pieces[0].max(self.pieces[1])
    }

    /// The steps from the first corner of the two ends of a row, along both sides: never 0, so that no
    /// row but the last lies along a side.
    fn ends(&self, row: u64) -> (u64, u64) {
        let most = self.most();
        let step = |count: u64| (row * count).div_ceil(most);
        (step(self.pieces[0]), step(self.pieces[1]))
    }

    /// How many triangles join the rows: one for each piece of two rows that follow each other, less
    /// one at each end that they share.
    fn count(&self, points: &[DVec3], face: [u32; 3], length: f64) -> u64 {
        let [a, b, c] = self.corners.map(|corner| face[corner]);
        let most = self.most();
        let mut count = 0_u64;
        let mut before = (0, 0, 0);
        for row in 1..=most {
            let (i, j) = self.ends(row);
            let made = if row == most {
                self.pieces[2]
            } else {
                let from = on_side(points, a, b, self.pieces[0], i);
                let to = on_side(points, a, c, self.pieces[1], j);
                pieces(from, to, length)
            };
            let shared = u64::from(before.0 == i) + u64::from(before.1 == j);
            count = count.saturating_add((before.2 + made).saturating_sub(shared));
            before = (i, j, made);
        }
        count
    }
}

/// What dividing makes, as it goes.
struct Divider {
    length: f64,
    points: Vec<DVec3>,
    vertices: Vec<Vertex>,
    faces: Vec<Face>,
    /// The first of the points that cut a side, by its two points, the lower first. The others follow,
    /// from the lower one.
    sides: HashMap<(u32, u32), u32>,
    /// The first of their vertices, by the vertices of the side in the same order.
    laid: HashMap<(u32, u32), u32>,
}

/// A point and its vertex.
type Drawn = (u32, u32);

/// A point of a row, and the sides of its face that it is on, one bit each.
type Node = (Drawn, u8);

impl Divider {
    /// A face cut in its rows, the triangles between them going from one side to the other.
    fn divide(&mut self, face: &Face) {
        let rows = Rows::new(&self.points, face.points, self.length);
        let most = rows.most();
        if most == 1 && rows.pieces[2] == 1 {
            self.faces.push(face.clone());
            return;
        }
        let [first, second, third] = rows.corners;
        // The side from the first corner to the second is that of the first, and so on.
        let to_second = self.side(face, first, rows.pieces[0] as usize);
        let mut to_third = self.side(face, third, rows.pieces[1] as usize);
        to_third.reverse();
        let across = self.side(face, second, rows.pieces[2] as usize);
        let bit = |side: usize| 1_u8 << side;
        let is = |yes: bool, side: usize| if yes { bit(side) } else { 0 };
        let mut upper: Vec<Node> = vec![(to_second[0], bit(first) | bit(third))];
        for row in 1..=most {
            let lower: Vec<Node> = if row == most {
                let last = across.len() - 1;
                let on = |step: usize| bit(second) | is(step == 0, first) | is(step == last, third);
                across
                    .iter()
                    .enumerate()
                    .map(|(step, &drawn)| (drawn, on(step)))
                    .collect()
            } else {
                let (i, j) = rows.ends(row);
                let (one, other) = (to_second[i as usize], to_third[j as usize]);
                let [p, q] = [one, other].map(|(point, _)| self.points[point as usize]);
                let count = pieces(p, q, self.length);
                let mut lower = Vec::with_capacity(count as usize + 1);
                lower.push((one, bit(first) | is(i == rows.pieces[0], second)));
                for step in 1..count {
                    let drawn = self.between(one, other, step as f64 / count as f64);
                    lower.push((drawn, 0));
                }
                lower.push((other, bit(third) | is(j == rows.pieces[1], second)));
                lower
            };
            self.join(face, &upper, &lower);
            upper = lower;
        }
    }

    /// The triangles between two rows that follow each other: each goes on along the row whose next
    /// point is the nearer to its start, in shares of the row. Where both rows end at one point, one
    /// triangle joins it to the next point of each: no triangle has three points of one row. A side of
    /// the face is round if it was, and one inside it is: there was no edge there.
    fn join(&mut self, face: &Face, upper: &[Node], lower: &[Node]) {
        let (ups, downs) = (upper.len() - 1, lower.len() - 1);
        let point = |node: Node| node.0.0;
        let mut made: Vec<[Node; 3]> = Vec::with_capacity(ups + downs);
        let (mut a, mut b) = (0, 0);
        if point(upper[0]) == point(lower[0]) {
            made.push([upper[0], lower[1], upper[1]]);
            (a, b) = (1, 1);
        }
        let is_shut = point(upper[ups]) == point(lower[downs]);
        let (last_up, last_down) = if is_shut {
            (ups - 1, downs - 1)
        } else {
            (ups, downs)
        };
        while a < last_up || b < last_down {
            let is_upper = b == last_down || (a < last_up && (a + 1) * downs <= (b + 1) * ups);
            if is_upper {
                made.push([upper[a], lower[b], upper[a + 1]]);
                a += 1;
            } else {
                made.push([upper[a], lower[b], lower[b + 1]]);
                b += 1;
            }
        }
        if is_shut {
            made.push([upper[a], lower[b], upper[ups]]);
        }
        for nodes in made {
            let [x, y, z] = nodes.map(point);
            if x == y || y == z || z == x {
                continue;
            }
            let round = [0, 1, 2].map(|corner| {
                let common = nodes[corner].1 & nodes[(corner + 1) % 3].1;
                common == 0 || face.round[common.trailing_zeros() as usize]
            });
            self.faces.push(Face {
                points: nodes.map(point),
                spots: nodes.map(|((_, spot), _)| spot),
                round,
                area: DVec3::ZERO,
                is_half: false,
                cut: face.cut,
                mark: face.mark,
            });
        }
    }

    /// The points of a side of a face cut in `count` pieces, from its corner to the next one, both
    /// included. Those between are made once, from the lower of its points, as where a cut crosses a
    /// side: both faces have them to the last bit.
    fn side(&mut self, face: &Face, side: usize, count: usize) -> Vec<Drawn> {
        let (one, other) = (side, (side + 1) % 3);
        let is_up = face.points[one] < face.points[other];
        let (low, high) = if is_up { (one, other) } else { (other, one) };
        let (p, q) = (face.points[low], face.points[high]);
        let (s, t) = (face.spots[low], face.spots[high]);
        let share = |step: usize| step as f64 / count as f64;
        let first = match self.sides.entry((p, q)) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let first = self.points.len() as u32;
                for step in 1..count {
                    let place = on_side(&self.points, p, q, count as u64, step as u64);
                    self.points.push(place);
                }
                *new.insert(first)
            }
        };
        let laid = match self.laid.entry((s, t)) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let laid = self.vertices.len() as u32;
                let (s, t) = (self.vertices[s as usize], self.vertices[t as usize]);
                for step in 1..count {
                    let share = share(step);
                    self.vertices.push(Vertex {
                        place: self.points[first as usize + step - 1],
                        // That of the side: a point on a round face makes it no rounder.
                        normal: s.normal.lerp(t.normal, share).normalize_or(s.normal),
                        uv: s.uv.lerp(t.uv, share),
                        around: s.around + (t.around - s.around) * share,
                        piece: s.piece,
                    });
                }
                *new.insert(laid)
            }
        };
        let drawn = |step: usize| -> Drawn {
            match step {
                0 => (p, s),
                _ if step == count => (q, t),
                _ => (first + step as u32 - 1, laid + step as u32 - 1),
            }
        };
        let steps: Vec<Drawn> = (0..=count).map(drawn).collect();
        if is_up {
            steps
        } else {
            steps.into_iter().rev().collect()
        }
    }

    /// A point of a row, at a share of it from one end, and its vertex: the face is flat between them.
    fn between(&mut self, one: Drawn, other: Drawn, share: f64) -> Drawn {
        let place = self.points[one.0 as usize].lerp(self.points[other.0 as usize], share);
        self.points.push(place);
        let (s, t) = (
            self.vertices[one.1 as usize],
            self.vertices[other.1 as usize],
        );
        self.vertices.push(Vertex {
            place,
            normal: s.normal.lerp(t.normal, share).normalize_or(s.normal),
            uv: s.uv.lerp(t.uv, share),
            around: s.around + (t.around - s.around) * share,
            piece: s.piece,
        });
        (self.points.len() as u32 - 1, self.vertices.len() as u32 - 1)
    }
}

/// What a cut makes, as it goes.
struct Cutter {
    /// For each point, how far it is on the side that is taken off. 0 on the plane.
    sides: Vec<f64>,
    points: Vec<DVec3>,
    vertices: Vec<Vertex>,
    faces: Vec<Face>,
    /// The point where a side of the shape meets the plane, by its two points.
    crossings: HashMap<(u32, u32), u32>,
    /// Its vertex, by the vertices of the side.
    laid: HashMap<(u32, u32), u32>,
}

/// A corner of what is left of a face: its point, its vertex, and the side of the face that goes from
/// it to the next corner, if any.
type Corner = (u32, u32, Option<usize>);

impl Cutter {
    fn clip(&mut self, face: &Face, way: DVec3) {
        let sides = face.points.map(|point| self.sides[point as usize]);
        if sides.iter().all(|&side| side <= 0.0) {
            // One that lies on the plane is kept when it looks towards what is taken off.
            let is_on = sides.iter().all(|&side| side == 0.0);
            if !is_on || face.area.dot(way) > 0.0 {
                self.faces.push(face.clone());
            }
            return;
        }
        if sides.iter().all(|&side| side >= 0.0) {
            return;
        }
        let mut corners: Vec<Corner> = Vec::with_capacity(4);
        for corner in 0..3 {
            let next = (corner + 1) % 3;
            let (here, there) = (sides[corner], sides[next]);
            if here <= 0.0 {
                let along = (here < 0.0 || there <= 0.0).then_some(corner);
                corners.push((face.points[corner], face.spots[corner], along));
            }
            if here * there < 0.0 {
                let (point, spot) = self.crossing(face, corner, next);
                corners.push((point, spot, (here > 0.0).then_some(corner)));
            }
        }
        // What goes along the plane is a new side, and sharp.
        let round = |along: Option<usize>| along.is_some_and(|side| face.round[side]);
        let add = |faces: &mut Vec<Face>, triangle: [usize; 3], round: [bool; 3]| {
            faces.push(Face {
                points: triangle.map(|corner| corners[corner].0),
                spots: triangle.map(|corner| corners[corner].1),
                round,
                area: DVec3::ZERO,
                is_half: false,
                cut: face.cut,
                mark: face.mark,
            });
        };
        match corners.len() {
            3 => {
                let along = [0, 1, 2].map(|corner| round(corners[corner].2));
                add(&mut self.faces, [0, 1, 2], along);
            }
            4 => {
                let places = [0, 1, 2, 3].map(|corner| self.points[corners[corner].0 as usize]);
                for triangle in split(places) {
                    // The side across is new: whether it is smooth is found again if the face is moved.
                    let along = [0, 1, 2].map(|side| {
                        let (from, to) = (triangle[side], triangle[(side + 1) % 3]);
                        to == (from + 1) % 4 && round(corners[from].2)
                    });
                    add(&mut self.faces, triangle, along);
                }
            }
            // Only a point or a side of it is left.
            _ => {}
        }
    }

    /// The point where a side of a face meets the plane, and its vertex: one for the faces on both
    /// sides of it, and one for each face that has the same vertices there. Each is found from its
    /// lower point, whatever face asks and whichever side is kept: two pieces of one cut have the same
    /// points, to the last bit.
    fn crossing(&mut self, face: &Face, one: usize, other: usize) -> (u32, u32) {
        let (low, high) = if face.points[one] < face.points[other] {
            (one, other)
        } else {
            (other, one)
        };
        let (p, q) = (face.points[low], face.points[high]);
        let (from, to) = (self.sides[p as usize], self.sides[q as usize]);
        let share = from / (from - to);
        let point = match self.crossings.entry((p, q)) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let place = self.points[p as usize].lerp(self.points[q as usize], share);
                self.points.push(place);
                self.sides.push(0.0);
                *new.insert(self.points.len() as u32 - 1)
            }
        };
        let (s, t) = (face.spots[low], face.spots[high]);
        let vertex = match self.laid.entry((s, t)) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let (s, t) = (self.vertices[s as usize], self.vertices[t as usize]);
                self.vertices.push(Vertex {
                    place: self.points[point as usize],
                    normal: s.normal.lerp(t.normal, share).normalize_or(s.normal),
                    uv: s.uv.lerp(t.uv, share),
                    around: s.around + (t.around - s.around) * share,
                    piece: s.piece,
                });
                *new.insert(self.vertices.len() as u32 - 1)
            }
        };
        (point, vertex)
    }

    /// Points of the plane nearer to each other than [`NEAR`] are one, the first of them by its number:
    /// two sides of the shape that are almost one meet the plane almost at one point, and a triangle
    /// between those would have no area. Both pieces of one cut have the same points there.
    fn weld(&mut self) {
        let one = welded(&self.points, |point| self.sides[point] == 0.0);
        if (0_u32..).zip(&one).all(|(point, &one)| point == one) {
            return;
        }
        for face in &mut self.faces {
            face.points = face.points.map(|point| one[point as usize]);
            for (&spot, &point) in face.spots.iter().zip(&face.points) {
                self.vertices[spot as usize].place = self.points[point as usize];
            }
        }
        self.faces.retain(|face| {
            let [a, b, c] = face.points;
            a != b && b != c && c != a
        });
    }

    /// Closes what a cut opened with flat faces: the sides of the faces that are kept that no other one
    /// goes along the other way, joined by their points, are outlines and holes.
    fn close(&mut self, way: DVec3, cut: u32, mark: u32) -> Result<(), Refusal> {
        let crossed = || Refusal::new("where it is cut, the shape crosses itself");
        let mut all: Vec<(u32, u32, i32)> = Vec::with_capacity(self.faces.len() * 3);
        for face in &self.faces {
            for side in 0..3 {
                let (p, q) = (face.points[side], face.points[(side + 1) % 3]);
                all.push(if p < q { (p, q, 1) } else { (q, p, -1) });
            }
        }
        all.sort_unstable();
        // Those of the faces that close it go the other way.
        let mut edges: Vec<(u32, u32)> = Vec::new();
        for same in all.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            let (p, q) = (same[0].0, same[0].1);
            let more: i32 = same.iter().map(|side| side.2).sum();
            let is_on = self.sides[p as usize] == 0.0 && self.sides[q as usize] == 0.0;
            if more == 0 || !is_on {
                continue;
            }
            let edge = if more > 0 { (q, p) } else { (p, q) };
            edges.extend(std::iter::repeat_n(edge, more.unsigned_abs() as usize));
        }
        if edges.is_empty() {
            return Ok(());
        }
        if edges.len() > MOST_CUT {
            let (most, count) = (grouped(MOST_CUT as u64), grouped(edges.len() as u64));
            return Err(Refusal::new(format!(
                "where it is cut, all the outlines have {most} points at most, and here are {count}"
            )));
        }
        let rings = rings(&mut edges).ok_or_else(crossed)?;

        // Both pieces of one cut are closed by the same triangles, turned the other way: they are
        // found seen from the same side of the plane, whichever is kept, and turning anticlockwise
        // there.
        let is_seen = way.to_array() > [0.0; 3];
        let seen = if is_seen { way } else { -way };
        let across = seen.any_orthonormal_vector();
        let up = seen.cross(across);
        let flat = |point: u32| {
            let p = self.points[point as usize];
            DVec2::new(p.dot(across), p.dot(up))
        };
        let mut loops: Vec<Loop> = Vec::with_capacity(rings.len());
        for mut ring in rings {
            if !is_seen {
                ring.reverse();
            }
            if let Some(found) = Loop::new(&ring, flat) {
                loops.push(found);
            }
        }
        let closing = filled(&loops, flat).map_err(|why| match why {
            Unfilled::Crossed => crossed(),
            Unfilled::TooMany(what) => Refusal::new(format!("where it is cut, {what}")),
        })?;
        let plane = Plane::facing(way);
        for [a, b, c] in closing.into_iter().flatten() {
            let points = if is_seen { [a, b, c] } else { [a, c, b] };
            let spots = points.map(|point| self.closing_vertex(point, &plane, cut));
            self.faces.push(Face {
                points,
                spots,
                round: [false; 3],
                area: DVec3::ZERO,
                is_half: false,
                cut,
                mark,
            });
        }
        Ok(())
    }

    /// Flat, its picture in metres on the plane of the cut, one piece of it. Those of a skin are numbered from
    /// 0: those of the cuts are numbered from the other end.
    fn closing_vertex(&mut self, point: u32, plane: &Plane, cut: u32) -> u32 {
        // Not one of a side: those are named by two vertices, and no vertex is numbered so far.
        let key = (u32::MAX, point);
        match self.laid.entry(key) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let place = self.points[point as usize];
                self.vertices.push(Vertex {
                    place,
                    normal: plane.normal(),
                    uv: plane.lay(place),
                    around: 0.0,
                    piece: u32::MAX - cut,
                });
                *new.insert(self.vertices.len() as u32 - 1)
            }
        }
    }
}

/// For each point that is looked at, the first of those that are nearer to it than [`NEAR`], and itself
/// when there is none.
pub(super) fn welded(points: &[DVec3], is_looked_at: impl Fn(usize) -> bool) -> Vec<u32> {
    let cell = |at: DVec3| (at / NEAR).floor().as_i64vec3();
    let mut grid: HashMap<I64Vec3, Vec<u32>> = HashMap::new();
    let mut one: Vec<u32> = (0..points.len() as u32).collect();
    for (point, &at) in points.iter().enumerate() {
        if !is_looked_at(point) {
            continue;
        }
        let near = cell(at);
        let found = (0..27_i64).find_map(|step| {
            let by = I64Vec3::new(step % 3 - 1, step / 3 % 3 - 1, step / 9 - 1);
            let mut known = grid.get(&(near + by))?.iter().copied();
            known.find(|&other| points[other as usize].distance(at) < NEAR)
        });
        match found {
            Some(other) => one[point] = other,
            None => grid.entry(near).or_default().push(point as u32),
        }
    }
    one
}

/// The rings that sides make, each from a point to the next. None when one of them is not closed.
pub(super) fn rings(edges: &mut [(u32, u32)]) -> Option<Vec<Vec<u32>>> {
    edges.sort_unstable();
    let mut used = vec![false; edges.len()];
    let mut rings: Vec<Vec<u32>> = Vec::new();
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let (first, mut at) = edges[start];
        let mut ring = vec![first];
        while at != first {
            ring.push(at);
            let from = edges.partition_point(|edge| edge.0 < at);
            let next = (from..edges.len())
                .take_while(|&edge| edges[edge].0 == at)
                .find(|&edge| !used[edge])?;
            used[next] = true;
            at = edges[next].1;
        }
        rings.push(ring);
    }
    Some(rings)
}

/// Why outlines are not filled.
pub(super) enum Unfilled {
    /// They cross themselves, or one another.
    Crossed,
    /// One has too many points with its holes: a sentence without its beginning.
    TooMany(String),
}

/// The triangles that fill flat outlines with their holes, those of each outline together, from the
/// leftmost one. They have all the points of the rings, those on a side too.
pub(super) fn filled(
    loops: &[Loop],
    flat: impl Fn(u32) -> DVec2 + Copy,
) -> Result<Vec<Vec<[u32; 3]>>, Unfilled> {
    // Each hole is in the smallest outline around it.
    let mut holes_of: Vec<Vec<usize>> = vec![Vec::new(); loops.len()];
    for (index, hole) in loops.iter().enumerate() {
        if hole.area > 0.0 {
            continue;
        }
        let around = loops
            .iter()
            .enumerate()
            .filter(|(_, outline)| outline.area > 0.0 && is_inside(hole.flat[0], &outline.flat));
        let smallest = around.min_by(|(_, a), (_, b)| a.area.total_cmp(&b.area));
        let (outline, _) = smallest.ok_or(Unfilled::Crossed)?;
        holes_of[outline].push(index);
    }
    let first = |one: &usize, other: &usize| leftmost(loops[*one].flat[0], loops[*other].flat[0]);
    for holes in &mut holes_of {
        holes.sort_by(first);
    }
    let mut outlines: Vec<usize> = (0..loops.len())
        .filter(|&index| loops[index].area > 0.0)
        .collect();
    outlines.sort_by(first);
    let mut closing = Vec::with_capacity(outlines.len());
    for index in outlines {
        let group = || iter_group(loops, index, &holes_of[index]);
        let size: usize = group().map(|one| one.kept.len()).sum();
        at_most_with_holes(size).map_err(|refusal| Unfilled::TooMany(refusal.what))?;
        let mut points = Vec::with_capacity(size);
        let mut named = Vec::with_capacity(size);
        let mut ends = Vec::new();
        for one in group() {
            points.extend_from_slice(&one.flat);
            named.extend_from_slice(&one.kept);
            ends.push(points.len());
        }
        let triangles = cut_holed(&points, &ends).ok_or(Unfilled::Crossed)?;
        let mut made: Vec<[u32; 3]> = triangles
            .into_iter()
            .map(|triangle| triangle.map(|corner| named[corner]))
            .filter(|&[a, b, c]| a != b && b != c && c != a)
            .collect();
        // The points left out go back on the side they are on, fanned from the corner across it.
        for one in group() {
            for ((from, to), chain) in &one.between {
                let (from, to) = (*from, *to);
                let side = made.iter().enumerate().find_map(|(index, triangle)| {
                    let corner =
                        (0..3).find(|&at| triangle[at] == from && triangle[(at + 1) % 3] == to);
                    corner.map(|corner| (index, corner))
                });
                let (index, corner) = side.ok_or(Unfilled::Crossed)?;
                let apex = made[index][(corner + 2) % 3];
                let mut fan = Vec::with_capacity(chain.len() + 1);
                let mut previous = from;
                for &point in chain.iter().chain(std::iter::once(&to)) {
                    fan.push([previous, point, apex]);
                    previous = point;
                }
                made[index] = fan[0];
                made.extend_from_slice(&fan[1..]);
            }
        }
        delaunay(&mut made, flat);
        closing.push(made);
    }
    Ok(closing)
}

/// The outline or the hole of a cut, without the points that are on the line between the corners
/// around them.
pub(super) struct Loop {
    kept: Vec<u32>,
    flat: Vec<DVec2>,
    /// Twice its area: more than 0 for an outline, less for a hole.
    area: f64,
    /// The points left out between two that are kept, in the order of the loop.
    between: Vec<((u32, u32), Vec<u32>)>,
}

impl Loop {
    /// From its leftmost point, which is a corner, each side goes on as long as the points it passes
    /// stay on it: a point is left out only when it is near the side that is kept. None when nothing
    /// of it is left.
    pub fn new(ring: &[u32], flat: impl Fn(u32) -> DVec2) -> Option<Self> {
        let count = ring.len();
        let places: Vec<DVec2> = ring.iter().map(|&point| flat(point)).collect();
        let first = (0..count).min_by(|&a, &b| leftmost(places[a], places[b]))?;
        let at = |step: usize| (first + step) % count;
        let goes_through = |from: usize, to: usize| {
            let start = places[at(from)];
            let line = places[at(to)] - start;
            let length = line.length();
            let mut along = 0.0;
            length > 0.0
                && (from + 1..to).all(|step| {
                    let p = places[at(step)] - start;
                    let now = p.dot(line);
                    let is_on = p.perp_dot(line).abs() <= STRAIGHT * length
                        && now > along
                        && now < length * length;
                    along = now;
                    is_on
                })
        };
        let mut corners = vec![0];
        let mut from = 0;
        for step in 2..=count {
            if !goes_through(from, step) {
                corners.push(step - 1);
                from = step - 1;
            }
        }
        if corners.len() < 3 {
            return None;
        }
        let mut loop_ = Self {
            kept: Vec::with_capacity(corners.len()),
            flat: Vec::with_capacity(corners.len()),
            area: 0.0,
            between: Vec::new(),
        };
        for (index, &corner) in corners.iter().enumerate() {
            let next = corners.get(index + 1).copied().unwrap_or(count);
            loop_.kept.push(ring[at(corner)]);
            loop_.flat.push(places[at(corner)]);
            if next > corner + 1 {
                let left_out = (corner + 1..next).map(|step| ring[at(step)]).collect();
                loop_
                    .between
                    .push(((ring[at(corner)], ring[at(next)]), left_out));
            }
        }
        let next = loop_.flat.iter().cycle().skip(1);
        loop_.area = loop_
            .flat
            .iter()
            .zip(next)
            .map(|(p, q)| p.perp_dot(*q))
            .sum();
        (loop_.area.abs() >= NEAR * NEAR).then_some(loop_)
    }
}

/// Turns the side between two triangles while the two angles across it are more than a half turn
/// together: the triangles are then as little thin as their points allow. The sides that only one
/// triangle has, those of the outlines, stay.
fn delaunay(triangles: &mut [[u32; 3]], place: impl Fn(u32) -> DVec2) {
    let mut of: HashMap<(u32, u32), usize> = HashMap::with_capacity(triangles.len() * 3);
    for (index, triangle) in triangles.iter().enumerate() {
        for at in 0..3 {
            of.insert((triangle[at], triangle[(at + 1) % 3]), index);
        }
    }
    let mut waiting: Vec<(u32, u32)> = of.keys().copied().filter(|&(a, b)| a < b).collect();
    waiting.sort_unstable();
    let angle = |at: u32, a: u32, b: u32| {
        let (p, q) = (place(a) - place(at), place(b) - place(at));
        libm::atan2(p.perp_dot(q).abs(), p.dot(q))
    };
    // Each turn makes them better, so they end: this is only a bound.
    let mut most = triangles.len().saturating_mul(triangles.len()) + 16;
    while let Some((a, b)) = waiting.pop() {
        let (Some(&one), Some(&other)) = (of.get(&(a, b)), of.get(&(b, a))) else {
            continue;
        };
        let (Some(c), Some(d)) = (third(triangles[one], a, b), third(triangles[other], a, b))
        else {
            continue;
        };
        if c == d || most == 0 || angle(c, a, b) + angle(d, a, b) <= PI + 1e-9 {
            continue;
        }
        let [pa, pb, pc, pd] = [a, b, c, d].map(&place);
        if (pd - pa).perp_dot(pc - pa) <= 0.0 || (pb - pd).perp_dot(pc - pd) <= 0.0 {
            continue;
        }
        most -= 1;
        of.remove(&(a, b));
        of.remove(&(b, a));
        for (index, triangle) in [(one, [a, d, c]), (other, [d, b, c])] {
            triangles[index] = triangle;
            for at in 0..3 {
                of.insert((triangle[at], triangle[(at + 1) % 3]), index);
            }
        }
        waiting.extend([(a, d), (d, b), (b, c), (c, a)].map(|(p, q)| (p.min(q), p.max(q))));
    }
}

/// The corner of a triangle that is neither of two.
fn third(triangle: [u32; 3], a: u32, b: u32) -> Option<u32> {
    triangle
        .into_iter()
        .find(|&corner| corner != a && corner != b)
}

/// Which of two points is farther to the left, then lower.
fn leftmost(one: DVec2, other: DVec2) -> Ordering {
    one.x.total_cmp(&other.x).then(one.y.total_cmp(&other.y))
}

/// An outline, then its holes.
fn iter_group<'a>(
    loops: &'a [Loop],
    outline: usize,
    holes: &'a [usize],
) -> impl Iterator<Item = &'a Loop> {
    std::iter::once(&loops[outline]).chain(holes.iter().map(|&hole| &loops[hole]))
}

/// Whether a point is inside a ring, by the number of its sides that a line to its right goes through.
fn is_inside(point: DVec2, ring: &[DVec2]) -> bool {
    let mut inside = false;
    let next = ring.iter().cycle().skip(1);
    for (a, b) in ring.iter().zip(next) {
        if (a.y > point.y) != (b.y > point.y) {
            let x = a.x + (point.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if point.x < x {
                inside = !inside;
            }
        }
    }
    inside
}
