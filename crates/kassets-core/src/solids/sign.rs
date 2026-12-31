//! An image laid at one place of a shape: its outline is cut in the faces it covers, on the picture
//! of the shape, as a cut cuts them. See `docs/scripts.md`.
//!
//! The picture of a shape is in metres, round a turned shape as on a flat face: a rectangle there is
//! the image, whatever the faces are. The faces it covers are cut along it and nowhere else; those
//! beside it keep their points, and a point that is added takes its place, its normal, its picture
//! and what goes round there between those of the side or of the face it is on.
//!
//! Where the outline meets a side of a face is found once for that side, and both faces across it
//! take the same points there: a corner of the rectangle on a side is one point, known as such. What
//! is made is looked at where it was cut, and a doubt is a refusal, never a broken shape.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet, VecDeque};

use glam::{DVec2, DVec3};

use super::mesh::{Mesh, ON};
use super::skin::{Face, Vertex};
use super::{Budget, Refusal, Said};

/// Farther than this from the shape, along its way, the point of a sign is not on it, in metres: the
/// faces of a round shape are within a millimetre of its true curve.
const REACH: f64 = 0.01;
/// The cosine of 45 degrees: a face that looks along a way more than across it does not take it as
/// its top.
const ALONG: f64 = std::f64::consts::FRAC_1_SQRT_2;
/// The most triangles that one face crossed by the outline becomes, its outline and its holes cut.
const MOST_PIECES: usize = 18;
/// Nearer than this to a corner of the rectangle, a point of the shape is on it: it is then on both
/// its lines, each nearer than [`ON`].
const AT_CORNER: f64 = 2.0 * ON;
/// Under this, in metres, a triangle has no height, and a point is on a side.
const FLAT: f64 = 1e-9;
/// Under this, twice the area of a triangle in square metres, it has none.
const NO_AREA: f64 = 1e-12;
/// Thinner than this, in metres, a piece of a face may be flat once its places are rounded to the
/// micrometre, as a surface and the files have them.
const HOLD: f64 = 2e-6;
/// The lines that each corner of the rectangle is on, from its upper right one the other way to a
/// clock: 0 is its right, 1 its left, 2 its top and 3 its bottom.
const CORNERS: [u8; 4] = [0b0101, 0b0110, 0b1010, 0b1001];

/// What a sign asks, in the space of the points of the shape.
pub(super) struct Asked {
    pub point: DVec3,
    /// Where it is seen from, of length 1.
    pub way: DVec3,
    /// Its width and its height, in metres.
    pub size: DVec2,
    /// The sine and the cosine of its turn, the other way to a clock as it is seen.
    pub turn: (f64, f64),
    /// Where its top may go, the first first: the first that the face does not look along.
    pub ups: Vec<DVec3>,
    /// Whether the place of the shape is that of a mirror: its right is then the other way.
    pub mirrored: bool,
    /// Its number of sides, when the shape is a `turned`, round its own Y.
    pub turned: Option<usize>,
    /// That of its faces.
    pub mark: u32,
}

/// Where a sign lies on the picture of its shape: its image is the rectangle of `size` around
/// `middle`, `right` and `up` being what a metre of the surface is on the picture there, along its
/// right and its top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    middle: DVec2,
    right: DVec2,
    up: DVec2,
    size: DVec2,
    /// Whether the shape was placed as in a mirror when it was laid.
    mirrored: bool,
    /// The mark of the faces it was laid on.
    pub under: u32,
}

impl Frame {
    /// Where a place of the picture of the shape is on the sign, in metres from its middle: along its
    /// right, then along its top.
    fn local(&self, uv: DVec2) -> DVec2 {
        let at = uv - self.middle;
        let whole = self.right.perp_dot(self.up);
        DVec2::new(at.perp_dot(self.up), self.right.perp_dot(at)) / whole
    }

    /// Where a place of the picture of the shape is on the image: from 0 to 1, from its upper left
    /// corner, V going down. Read in a mirror, the image would be: it is turned back.
    pub fn image(&self, uv: DVec2, mirrored: bool) -> DVec2 {
        let at = self.local(uv);
        let across = 0.5 + at.x / self.size.x;
        let down = 0.5 - at.y / self.size.y;
        let across = if mirrored == self.mirrored {
            across
        } else {
            1.0 - across
        };
        DVec2::new(across, down)
    }

    /// The same, once the picture of the shape is laid again the other way along U, as a bend that
    /// mirrors does: it stays where it was on the shape, and is not read in a mirror.
    pub fn turned_back(self) -> Self {
        let back = DVec2::new(-1.0, 1.0);
        Self {
            middle: self.middle * back,
            right: self.right * back,
            up: self.up * back,
            mirrored: !self.mirrored,
            ..self
        }
    }
}

/// The rectangle of a sign in its own frame, from `-half` to `half`: its right along X, its top along
/// Y, in metres of the surface where it is laid.
struct Outline {
    frame: Frame,
    half: DVec2,
}

/// A place where the outline meets a side of a face, by its share of the side from its lower point.
#[derive(Clone, Copy, Debug)]
struct Met {
    share: f64,
    at: Where,
    lines: u8,
}

/// What of the outline meets a side there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Where {
    Corner(usize),
    Line(usize),
}

/// A point that laying a sign adds: a corner of the rectangle, or where a line of it meets the side
/// between two points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Node {
    Corner(usize),
    Line(u32, u32, usize),
}

impl Outline {
    fn corner(&self, corner: usize) -> DVec2 {
        let [x, y] = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]][corner];
        self.half * DVec2::new(x, y)
    }

    /// How far out of a line a place is. Nearer than [`ON`], it is on it.
    fn out(&self, line: usize, at: DVec2) -> f64 {
        let along = line / 2;
        let at = if line.is_multiple_of(2) {
            at[along]
        } else {
            -at[along]
        };
        let out = at - self.half[along];
        if out.abs() < ON { 0.0 } else { out }
    }

    fn is_in(&self, at: DVec2) -> bool {
        (0..4).all(|line| self.out(line, at) <= 0.0)
    }

    /// A place of the picture in the frame of the sign: on a corner or on a line, when it is that
    /// near.
    fn snapped(&self, uv: DVec2) -> DVec2 {
        let mut at = self.frame.local(uv);
        if let Some(corner) = (0..4).find(|&corner| at.distance(self.corner(corner)) < AT_CORNER) {
            return self.corner(corner);
        }
        for along in 0..2 {
            if (at[along].abs() - self.half[along]).abs() < ON {
                at[along] = self.half[along].copysign(at[along]);
            }
        }
        at
    }

    /// The same place, set on the lines it was found on.
    fn onto(&self, mut at: DVec2, lines: u8) -> DVec2 {
        for line in (0..4).filter(|line| lines & 1 << line != 0) {
            let along = line / 2;
            let half = self.half[along];
            at[along] = if line % 2 == 0 { half } else { -half };
        }
        at
    }

    /// Where the outline meets the side from `from` to `to`, in the frame, by their shares from
    /// `from`, and whether some of the side is inside it. A corner nearer than [`ON`] to it is on it,
    /// and so where it meets both lines of that corner.
    fn met(&self, from: DVec2, to: DVec2) -> Result<(Vec<Met>, bool), Refusal> {
        let way = to - from;
        let long = way.length_squared();
        let mut found = Vec::new();
        if long == 0.0 {
            return Ok((found, false));
        }
        for (corner, &lines) in CORNERS.iter().enumerate() {
            let at = self.corner(corner);
            if at == from || at == to {
                continue;
            }
            let share = (at - from).dot(way) / long;
            let off = way.perp_dot(at - from).abs() / long.sqrt();
            if share > 0.0 && share < 1.0 && off < ON {
                let at = Where::Corner(corner);
                found.push(Met { share, at, lines });
            }
        }
        let near = found.iter().fold(0, |lines, met| lines | met.lines);
        for line in (0..4).filter(|line| near & 1 << line == 0) {
            let (along, other) = (line / 2, 1 - line / 2);
            let half = self.half[along];
            let value = if line % 2 == 0 { half } else { -half };
            let (a, b) = (from[along] - value, to[along] - value);
            if !((a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0)) {
                continue;
            }
            let share = a / (a - b);
            let across = from[other] + share * way[other];
            let half = self.half[other];
            if across.abs() < half - ON {
                let at = Where::Line(line);
                found.push(Met {
                    share,
                    at,
                    lines: 1 << line,
                });
            } else if across.abs() <= half + ON {
                // As near to a corner, it would be on the side.
                return Err(doubt());
            }
        }
        found.sort_by(|one, other| one.share.total_cmp(&other.share));
        let mut stops = vec![0.0];
        stops.extend(found.iter().map(|met| met.share));
        stops.push(1.0);
        let inside = stops.windows(2).any(|pair| {
            let at = from.lerp(to, (pair[0] + pair[1]) / 2.0);
            (0..4).all(|line| self.out(line, at) < 0.0)
        });
        Ok((found, inside))
    }
}

/// When what is made would be in doubt.
fn doubt() -> Refusal {
    Refusal::new("its outline cannot be cut in the faces there: move it by a millimetre")
}

/// A corner of a piece of a face: its point, its vertex, its place in the frame of the sign, or on
/// the face alone for one out of the piece of picture. `sides` are those of the face it is on, a bit
/// each.
#[derive(Clone, Copy, Debug)]
struct Piece {
    point: u32,
    spot: u32,
    at: DVec2,
    sides: u8,
    /// Where the outline meets a side of the face, found on the picture of this face.
    is_met: bool,
}

/// What laying a sign makes, as it goes.
struct Layer<'a> {
    mesh: &'a Mesh,
    outline: &'a Outline,
    region: &'a [bool],
    twins: &'a HashMap<(u32, u32), usize>,
    /// Where each vertex of the piece of picture is in the frame of the sign.
    local: HashMap<u32, DVec2>,
    /// Where the outline meets each side, by its two points, the lower first, with the vertices it
    /// was found on.
    sides: HashMap<(u32, u32), Side>,
    /// The face that each corner of the rectangle is in, when it is neither at a point of the shape
    /// nor on a side.
    corner_in: [Option<usize>; 4],
    points: Vec<DVec3>,
    vertices: Vec<Vertex>,
    nodes: HashMap<Node, u32>,
    /// The vertex of each node on a side, by the vertices of that side.
    laid: HashMap<(u32, u32, Node), u32>,
    corners: [Option<u32>; 4],
    /// The sides of faces that no face goes along the other way, from point to point.
    rims: HashSet<(u32, u32)>,
}

/// How a face is made again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Kept,
    /// All in the rectangle.
    Inside,
    /// Crossed by its outline, or with points on a side.
    Crossed,
    /// Out of the piece of picture, with points on a side that the face across has.
    Patched,
}

/// Lays a sign on a shape of plain triangles. Refused when it is not on one piece of its picture:
/// over an edge, over the seam where the picture starts, past its rim.
/// The faces it crosses are made again in [`MOST_PIECES`] each at most, taken from the budget before.
pub(super) fn lay(
    mesh: &Mesh,
    asked: &Asked,
    budget: &mut Budget,
) -> Result<(Mesh, Frame), Refusal> {
    let faces = &mesh.faces;
    let (on, shares) = hit(mesh, asked.point, asked.way)?;
    let face = &faces[on];
    if super::sign_of(face.mark).is_some() {
        return Err(Refusal::new("it is laid over another sign"));
    }
    let uv = |corner: usize| mesh.vertices[face.spots[corner] as usize].uv;
    let middle = uv(0) * shares[0] + uv(1) * shares[1] + uv(2) * shares[2];
    let (right, up) = axes(mesh, face, shares, asked)?;
    let frame = Frame {
        middle,
        right,
        up,
        size: asked.size,
        mirrored: asked.mirrored,
        under: face.mark,
    };
    let outline = Outline {
        frame,
        half: asked.size / 2.0,
    };

    let twins = twins(faces);
    let region = region(mesh, on, &twins);
    let mut local = HashMap::new();
    for (index, face) in faces.iter().enumerate() {
        if region[index] {
            for spot in face.spots {
                let uv = mesh.vertices[spot as usize].uv;
                local.entry(spot).or_insert_with(|| outline.snapped(uv));
            }
        }
    }
    let mut layer = Layer {
        mesh,
        outline: &outline,
        region: &region,
        twins: &twins,
        local,
        sides: HashMap::new(),
        corner_in: [None; 4],
        points: mesh.points.clone(),
        vertices: mesh.vertices.clone(),
        nodes: HashMap::new(),
        laid: HashMap::new(),
        corners: [None; 4],
        rims: HashSet::new(),
    };
    layer.meet()?;
    layer.place_corners()?;

    let kinds: Vec<Kind> = (0..faces.len()).map(|index| layer.kind(index)).collect();
    let changed = kinds
        .iter()
        .filter(|kind| matches!(kind, Kind::Crossed | Kind::Patched))
        .count();
    budget.take_faces(changed.saturating_mul(MOST_PIECES))?;
    let mut made: Vec<Face> = Vec::with_capacity(faces.len() + changed * MOST_PIECES);
    let mut new = Vec::new();
    let mut covered = 0.0;
    for (index, (face, kind)) in faces.iter().zip(&kinds).enumerate() {
        let before = made.len();
        match kind {
            Kind::Kept => made.push(face.clone()),
            Kind::Inside => {
                let at = face.spots.map(|spot| layer.local[&spot]);
                covered += area(&at).abs() / 2.0;
                made.push(Face {
                    mark: asked.mark,
                    ..face.clone()
                });
            }
            Kind::Crossed => covered += layer.cut(index, asked.mark, &mut made)?,
            Kind::Patched => layer.patch(index, &mut made)?,
        }
        if matches!(kind, Kind::Crossed | Kind::Patched) {
            new.extend(before..made.len());
        }
    }
    let whole = asked.size.x * asked.size.y;
    let slack = 4.0 * ON * (asked.size.x + asked.size.y);
    if covered < whole - slack {
        return Err(Refusal::new("it goes out of the shape"));
    }
    if covered > whole + slack {
        return Err(Refusal::new(
            "the picture of the shape goes over itself there",
        ));
    }
    layer.check(&made, &new)?;
    let Layer {
        points, vertices, ..
    } = layer;
    let mut laid = Mesh::new(&points, &vertices, made, mesh.is_open);
    laid.cuts = mesh.cuts;
    Ok((laid, frame))
}

/// The face that the point is on, seen from its way, and the shares of its corners there: the nearest
/// along the way of those that look towards it.
fn hit(mesh: &Mesh, point: DVec3, way: DVec3) -> Result<(usize, [f64; 3]), Refusal> {
    let mut found: Option<(f64, usize, [f64; 3])> = None;
    for (index, face) in mesh.faces.iter().enumerate() {
        if face.area.dot(way) <= 0.0 {
            continue;
        }
        let [a, b, c] = face.points.map(|at| mesh.points[at as usize]);
        let (one, other) = (b - a, c - a);
        let across = way.cross(other);
        let det = one.dot(across);
        if det.abs() < f64::MIN_POSITIVE {
            continue;
        }
        let from = point - a;
        let u = from.dot(across) / det;
        let turned = from.cross(one);
        let v = way.dot(turned) / det;
        let along = other.dot(turned) / det;
        let close = -1e-9;
        if u < close || v < close || u + v > 1.0 - close {
            continue;
        }
        let shares = [1.0 - u - v, u, v].map(|share| share.clamp(0.0, 1.0));
        let sum: f64 = shares.iter().sum();
        let shares = shares.map(|share| share / sum);
        if found.is_none_or(|(known, ..)| along.abs() < known) {
            found = Some((along.abs(), index, shares));
        }
    }
    match found {
        Some((along, index, shares)) if along <= REACH => Ok((index, shares)),
        Some((along, ..)) => Err(Refusal::new(format!(
            "its point is {} m from the shape along its way: it is laid on the surface",
            Said(along)
        ))),
        None => Err(Refusal::new(
            "its point is not on the shape, seen from its way",
        )),
    }
}

/// What a metre of the surface along its right and along its top is on the picture of the face it is
/// laid on, at its point.
fn axes(
    mesh: &Mesh,
    face: &Face,
    shares: [f64; 3],
    asked: &Asked,
) -> Result<(DVec2, DVec2), Refusal> {
    let normal = face.area.normalize();
    let [a, b, c] = face.points.map(|at| mesh.points[at as usize]);
    let corners = face.spots.map(|at| mesh.vertices[at as usize]);
    let [p, q, r] = corners.map(|vertex| vertex.uv);
    let (one, other) = (b - a, c - a);
    let (oo, ot, tt) = (one.dot(one), one.dot(other), other.dot(other));
    let det = oo * tt - ot * ot;
    let on_picture = |way: DVec3| {
        let (x, y) = (way.dot(one), way.dot(other));
        let (k, l) = ((tt * x - ot * y) / det, (oo * y - ot * x) / det);
        (q - p) * k + (r - p) * l
    };
    let (sin, cos) = asked.turn;
    let around: f64 = corners
        .iter()
        .zip(shares)
        .map(|(vertex, share)| vertex.around * share)
        .sum();
    let (right, up) = match asked.turned {
        Some(sides) if around > 0.0 => {
            // Round a turned shape, the picture is laid by its rings: V along the axis, and U as long
            // on each ring, from side to side. Its top is along V alone, and a metre across is what
            // the picture has for the ring through the point: a triangle of a face would lean, its
            // picture laid on one of its two rings.
            let up = (DVec3::Y - normal * normal.y).normalize();
            let mut right = up.cross(normal);
            if asked.mirrored {
                right = -right;
            }
            let at = a * shares[0] + b * shares[1] + c * shares[2];
            let out = DVec2::new(normal.x, normal.z);
            // From the axis to the plane of the face, at the height of the point.
            let near = DVec2::new(at.x, at.z).dot(out).abs() / out.length();
            let sides = sides as f64;
            let ring = 2.0 * sides * near * (std::f64::consts::PI / sides).tan();
            let across = around / ring;
            let right = DVec2::new(across.copysign(on_picture(right).x), 0.0);
            let up = DVec2::new(0.0, on_picture(up).y);
            (right * cos + up * sin, up * cos - right * sin)
        }
        _ => {
            let up = asked
                .ups
                .iter()
                .find(|way| normal.dot(way.normalize()).abs() <= ALONG)
                .copied()
                .unwrap_or(DVec3::Y);
            let up = (up - normal * normal.dot(up)).normalize();
            let mut right = up.cross(normal);
            if asked.mirrored {
                right = -right;
            }
            let (up, right) = (up * cos - right * sin, right * cos + up * sin);
            (on_picture(right), on_picture(up))
        }
    };
    let whole = right.perp_dot(up).abs();
    // Not a number either, on a face of no area.
    if !whole.is_finite() || whole <= FLAT * right.length() * up.length() {
        return Err(Refusal::new("the shape has no picture where it is laid"));
    }
    Ok((right, up))
}

/// Whether two vertices are one for the picture: the same place on it, what goes round there and the
/// same normal, to the last bit. A point on the axis of a turned shape has one for each side.
fn same(mesh: &Mesh, one: u32, other: u32) -> bool {
    let bits = |at: u32| {
        let vertex = &mesh.vertices[at as usize];
        let uv = vertex.uv.to_array().map(f64::to_bits);
        let normal = vertex.normal.to_array().map(f64::to_bits);
        (uv, normal, vertex.around.to_bits())
    };
    one == other || bits(one) == bits(other)
}

fn same_side(mesh: &Mesh, one: (u32, u32), other: (u32, u32)) -> bool {
    same(mesh, one.0, other.0) && same(mesh, one.1, other.1)
}

/// The face and the side that each side of a face meets going the other way, by its two points.
fn twins(faces: &[Face]) -> HashMap<(u32, u32), usize> {
    let mut twins = HashMap::with_capacity(faces.len() * 3);
    for (index, face) in faces.iter().enumerate() {
        for side in 0..3 {
            let (p, q) = (face.points[side], face.points[(side + 1) % 3]);
            twins.insert((p, q), index * 3 + side);
        }
    }
    twins
}

/// The face across a side, when the picture goes on there without a seam: the same vertices at both
/// points, and the same mark.
fn across(
    mesh: &Mesh,
    twins: &HashMap<(u32, u32), usize>,
    face: &Face,
    side: usize,
) -> Option<usize> {
    let (p, q) = (face.points[side], face.points[(side + 1) % 3]);
    let twin = *twins.get(&(q, p))?;
    let (other, at) = (&mesh.faces[twin / 3], twin % 3);
    let is_same = same(mesh, other.spots[at], face.spots[(side + 1) % 3])
        && same(mesh, other.spots[(at + 1) % 3], face.spots[side])
        && other.mark == face.mark;
    is_same.then_some(twin / 3)
}

/// The faces that the picture goes on to from the one a sign is laid on, without a seam.
fn region(mesh: &Mesh, from: usize, twins: &HashMap<(u32, u32), usize>) -> Vec<bool> {
    let mut region = vec![false; mesh.faces.len()];
    region[from] = true;
    let mut waiting = VecDeque::from([from]);
    while let Some(index) = waiting.pop_front() {
        let face = &mesh.faces[index];
        for side in 0..3 {
            if let Some(next) = across(mesh, twins, face, side)
                && !region[next]
            {
                region[next] = true;
                waiting.push_back(next);
            }
        }
    }
    region
}

/// The corners of a side of a face, the one of the lower point first.
fn ends(face: &Face, side: usize) -> (usize, usize) {
    let next = (side + 1) % 3;
    if face.points[side] < face.points[next] {
        (side, next)
    } else {
        (next, side)
    }
}

impl Layer<'_> {
    /// Where the outline meets each side of the piece of picture. A side where the picture has a
    /// seam, or where the shape ends, is not crossed: there, the sign would not be one piece. It may
    /// go along one, or touch it, and the face across then has the same points.
    fn meet(&mut self) -> Result<(), Refusal> {
        let mesh = self.mesh;
        for (index, face) in mesh.faces.iter().enumerate() {
            if !self.region[index] {
                continue;
            }
            for side in 0..3 {
                let (low, high) = ends(face, side);
                let spots = (face.spots[low], face.spots[high]);
                let (from, to) = (self.local[&spots.0], self.local[&spots.1]);
                let (mets, inside) = self.outline.met(from, to)?;
                if inside && across(mesh, self.twins, face, side).is_none() {
                    return Err(self.over(face, side));
                }
                if mets.is_empty() {
                    continue;
                }
                match self.sides.entry((face.points[low], face.points[high])) {
                    Entry::Vacant(new) => {
                        new.insert((spots, mets));
                    }
                    // Both sides of the seam are under the sign: it goes all round.
                    Entry::Occupied(known) if !same_side(mesh, known.get().0, spots) => {
                        return Err(Refusal::new(
                            "it goes all round the shape and meets itself: make it a little narrower",
                        ));
                    }
                    Entry::Occupied(_) => {}
                }
            }
        }
        Ok(())
    }

    /// Why a side that the outline crosses cannot be.
    fn over(&self, face: &Face, side: usize) -> Refusal {
        let (p, q) = (face.points[side], face.points[(side + 1) % 3]);
        let Some(&twin) = self.twins.get(&(q, p)) else {
            return Refusal::new("it goes out of the shape");
        };
        let other = &self.mesh.faces[twin / 3];
        let normal =
            |face: &Face, corner: usize| self.mesh.vertices[face.spots[corner] as usize].normal;
        let at = twin % 3;
        let is_smooth = other.mark == face.mark
            && normal(other, at) == normal(face, (side + 1) % 3)
            && normal(other, (at + 1) % 3) == normal(face, side);
        Refusal::new(if super::sign_of(other.mark).is_some() {
            "it goes over another sign"
        } else if is_smooth {
            "it goes over the seam where the picture of the shape starts"
        } else {
            "it goes over an edge of the shape"
        })
    }

    /// Where each corner of the rectangle is: at a point of the shape, on a side, or in a face. In
    /// one place only.
    fn place_corners(&mut self) -> Result<(), Refusal> {
        let mesh = self.mesh;
        let faces = &mesh.faces;
        let mut corner_in = [None; 4];
        for (corner, found) in corner_in.iter_mut().enumerate() {
            let at = self.outline.corner(corner);
            let mets = self.sides.values().flat_map(|(_, mets)| mets);
            let on_sides = mets.filter(|met| met.at == Where::Corner(corner)).count();
            let mut points = HashSet::new();
            for (index, face) in faces.iter().enumerate() {
                for (point, spot) in face.points.iter().zip(face.spots) {
                    if self.region[index] && self.local[&spot] == at {
                        points.insert(*point);
                    }
                }
            }
            match on_sides + points.len() {
                0 => {}
                1 => continue,
                _ => return Err(doubt()),
            }
            let mut inside = (0..faces.len()).filter(|&index| {
                let corners = faces[index]
                    .spots
                    .map(|spot| self.local.get(&spot).copied());
                self.region[index] && is_strictly_in(corners.map(Option::unwrap_or_default), at)
            });
            let Some(face) = inside.next() else {
                return Err(Refusal::new("it goes out of the shape"));
            };
            if inside.next().is_some() {
                return Err(doubt());
            }
            *found = Some(face);
        }
        self.corner_in = corner_in;
        Ok(())
    }

    fn met_at(&self, face: &Face, side: usize) -> bool {
        let (low, high) = ends(face, side);
        let key = (face.points[low], face.points[high]);
        self.sides.contains_key(&key)
    }

    fn kind(&self, index: usize) -> Kind {
        let face = &self.mesh.faces[index];
        let is_met = (0..3).any(|side| self.met_at(face, side));
        if !self.region[index] {
            return if is_met { Kind::Patched } else { Kind::Kept };
        }
        if is_met || self.corner_in.contains(&Some(index)) {
            return Kind::Crossed;
        }
        // Nothing crosses its sides: it is all in or all out.
        let is_in = face.spots.iter().all(|spot| {
            let at = self.local[spot];
            self.outline.is_in(at)
        });
        if is_in { Kind::Inside } else { Kind::Kept }
    }

    /// The point of a node on a side, made once.
    fn node_point(&mut self, key: (u32, u32), met: Met) -> u32 {
        let node = match met.at {
            Where::Corner(corner) => Node::Corner(corner),
            Where::Line(line) => Node::Line(key.0, key.1, line),
        };
        match self.nodes.entry(node) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let [p, q] = [key.0, key.1].map(|point| self.points[point as usize]);
                self.points.push(p.lerp(q, met.share));
                *new.insert(self.points.len() as u32 - 1)
            }
        }
    }

    /// Its vertex on the side between two vertices: what it has is between theirs.
    fn node_spot(&mut self, spots: (u32, u32), key: (u32, u32), met: Met, point: u32) -> u32 {
        let node = match met.at {
            Where::Corner(corner) => Node::Corner(corner),
            Where::Line(line) => Node::Line(key.0, key.1, line),
        };
        match self.laid.entry((spots.0, spots.1, node)) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let [s, t] = [spots.0, spots.1].map(|spot| self.vertices[spot as usize]);
                let share = met.share;
                self.vertices.push(Vertex {
                    place: self.points[point as usize],
                    normal: s.normal.lerp(t.normal, share).normalize_or(s.normal),
                    uv: s.uv.lerp(t.uv, share),
                    around: s.around + (t.around - s.around) * share,
                    piece: s.piece,
                });
                *new.insert(self.vertices.len() as u32 - 1)
            }
        }
    }

    /// A face with the points of its sides, in its order: in the frame of the sign when it is in
    /// the piece of picture, or on a triangle of its own.
    fn ring(&mut self, face: &Face, is_own: bool) -> Vec<Piece> {
        let at: [DVec2; 3] = if is_own {
            face.spots.map(|spot| self.local[&spot])
        } else {
            [DVec2::ZERO, DVec2::X, DVec2::Y]
        };
        let mut ring = Vec::with_capacity(9);
        for corner in 0..3 {
            let next = (corner + 1) % 3;
            ring.push(Piece {
                point: face.points[corner],
                spot: face.spots[corner],
                at: at[corner],
                sides: 1 << corner | 1 << ((corner + 2) % 3),
                is_met: false,
            });
            let (low, high) = ends(face, corner);
            let key = (face.points[low], face.points[high]);
            let Some((spots, mets)) = self.sides.get(&key).cloned() else {
                continue;
            };
            let mine = (face.spots[low], face.spots[high]);
            let is_met = is_own && same_side(self.mesh, mine, spots);
            let start = ring.len();
            for met in mets {
                let point = self.node_point(key, met);
                let spot = self.node_spot(mine, key, met, point);
                let share = if low == corner {
                    met.share
                } else {
                    1.0 - met.share
                };
                let mut place = at[corner].lerp(at[next], share);
                // A corner of the rectangle found on a side is on it, as its point is.
                if is_met && matches!(met.at, Where::Line(_)) {
                    place = self.outline.onto(place, met.lines);
                }
                ring.push(Piece {
                    point,
                    spot,
                    at: place,
                    sides: 1 << corner,
                    is_met,
                });
            }
            if low != corner {
                ring[start..].reverse();
            }
        }
        // What is made along a side with no face across is not met from the other side.
        for at in 0..ring.len() {
            let (here, next) = (ring[at], ring[(at + 1) % ring.len()]);
            let common = here.sides & next.sides;
            if common == 0 {
                continue;
            }
            let side = common.trailing_zeros() as usize;
            let (p, q) = (face.points[side], face.points[(side + 1) % 3]);
            if !self.twins.contains_key(&(q, p)) {
                self.rims.insert((here.point, next.point));
            }
        }
        ring
    }

    /// A corner of the rectangle inside a face: what it has is that of the face there.
    fn corner_piece(&mut self, face: &Face, corner: usize) -> Piece {
        let at = self.outline.corner(corner);
        let (point, spot) = match self.corners[corner] {
            Some(spot) => (self.nodes[&Node::Corner(corner)], spot),
            None => {
                let corners = face.spots.map(|spot| self.vertices[spot as usize]);
                let shares = shares(face.spots.map(|spot| self.local[&spot]), at);
                let mix = |of: fn(&Vertex) -> DVec3| {
                    corners
                        .iter()
                        .zip(shares)
                        .map(|(corner, share)| of(corner) * share)
                        .sum::<DVec3>()
                };
                let place = mix(|vertex| vertex.place);
                let normal = mix(|vertex| vertex.normal).normalize_or(corners[0].normal);
                let uv = corners
                    .iter()
                    .zip(shares)
                    .map(|(corner, share)| corner.uv * share)
                    .sum();
                self.points.push(place);
                self.vertices.push(Vertex {
                    place,
                    normal,
                    uv,
                    // One length for the whole face. The sum of its shares is not it to the last bit, and
                    // the pattern would then go round another number of times at this corner alone.
                    around: corners[0].around,
                    piece: corners[0].piece,
                });
                let (point, spot) = (self.points.len() as u32 - 1, self.vertices.len() as u32 - 1);
                self.nodes.insert(Node::Corner(corner), point);
                self.corners[corner] = Some(spot);
                (point, spot)
            }
        };
        Piece {
            point,
            spot,
            at,
            sides: 0,
            is_met: true,
        }
    }

    /// A face crossed by the outline: what is in the rectangle is of `mark`, what is out keeps its
    /// own, and the points along its sides are those that the faces across have. Gives the area of
    /// what is in.
    fn cut(&mut self, index: usize, mark: u32, made: &mut Vec<Face>) -> Result<f64, Refusal> {
        let mesh = self.mesh;
        let face = &mesh.faces[index];
        let ring = self.ring(face, true);
        let all: Vec<DVec2> = ring.iter().map(|piece| piece.at).collect();
        let whole = area_of(&all);
        let turns = if whole < 0.0 { -1.0 } else { 1.0 };

        // What is in is the hull of the corners of the face in the rectangle, of where its outline
        // meets the sides, and of its corners inside the face.
        let mut inside: Vec<Piece> = ring
            .iter()
            .copied()
            .filter(|piece| {
                let is_corner = piece.sides.count_ones() == 2;
                piece.is_met || (is_corner && self.outline.is_in(piece.at))
            })
            .collect();
        let corners = (0..4).filter(|&corner| self.corner_in[corner] == Some(index));
        for corner in corners.collect::<Vec<_>>() {
            inside.push(self.corner_piece(face, corner));
        }
        let mut in_area = 0.0;
        if inside.len() >= 3 {
            let count = inside.len() as f64;
            let middle = inside.iter().map(|piece| piece.at).sum::<DVec2>() / count;
            let angle = |piece: &Piece| {
                let at = piece.at - middle;
                at.y.atan2(at.x) * turns
            };
            inside.sort_by(|one, other| angle(one).total_cmp(&angle(other)));
            let at: Vec<DVec2> = inside.iter().map(|piece| piece.at).collect();
            in_area = area_of(&at) * turns;
        }
        if in_area <= NO_AREA {
            (inside, in_area) = (Vec::new(), 0.0);
        }

        let before = made.len();
        let mut pieces = 0.0;
        if !inside.is_empty() {
            let triangles = ear(&inside, turns).ok_or_else(doubt)?;
            for triangle in triangles {
                pieces += add(face, triangle.map(|at| inside[at]), mark, made);
            }
        }
        // What is out: the sides of the face that are not those of what is in, and those of what is
        // in that are not on a side of the face, the other way.
        let pairs = |ring: &[Piece]| -> Vec<(Piece, Piece)> {
            let count = ring.len();
            (0..count)
                .map(|at| (ring[at], ring[(at + 1) % count]))
                .collect()
        };
        let named = |(here, next): &(Piece, Piece)| (here.point, next.point);
        let of_face = pairs(&ring);
        let of_inside = pairs(&inside);
        let face_sides: HashSet<(u32, u32)> = of_face.iter().map(named).collect();
        let inside_sides: HashSet<(u32, u32)> = of_inside.iter().map(named).collect();
        let mut edges: Vec<(Piece, Piece)> = of_face
            .into_iter()
            .filter(|edge| !inside_sides.contains(&named(edge)))
            .collect();
        let back = of_inside
            .into_iter()
            .filter(|edge| !face_sides.contains(&named(edge)));
        edges.extend(back.map(|(here, next)| (next, here)));
        for (outline, holes) in walk(&edges, turns)? {
            let joined = bridged(outline, holes)?;
            let triangles = ear(&joined, turns).ok_or_else(doubt)?;
            for triangle in triangles {
                pieces += add(face, triangle.map(|at| joined[at]), face.mark, made);
            }
        }
        // The pieces cover the face, once.
        if made.len() - before > MOST_PIECES || (pieces - whole.abs()).abs() > 1e-9 * whole.abs() {
            return Err(doubt());
        }
        Ok(in_area / 2.0)
    }

    /// A face out of the piece of picture, with the points of a side that the face across has.
    fn patch(&mut self, index: usize, made: &mut Vec<Face>) -> Result<(), Refusal> {
        let mesh = self.mesh;
        let face = &mesh.faces[index];
        let ring = self.ring(face, false);
        let triangles = ear(&ring, 1.0).ok_or_else(doubt)?;
        let mut pieces = 0.0;
        for triangle in triangles {
            pieces += add(face, triangle.map(|at| ring[at]), face.mark, made);
        }
        if (pieces - 1.0).abs() > 1e-9 {
            return Err(doubt());
        }
        Ok(())
    }

    /// Each side of what was made has the same side the other way, or is where the shape ends, and
    /// each piece is thick enough for a file.
    fn check(&self, made: &[Face], new: &[usize]) -> Result<(), Refusal> {
        let mut sides: HashMap<(u32, u32), u32> = HashMap::with_capacity(made.len() * 3);
        for face in made {
            for side in 0..3 {
                let (p, q) = (face.points[side], face.points[(side + 1) % 3]);
                *sides.entry((p, q)).or_default() += 1;
            }
        }
        for &index in new {
            let face = &made[index];
            let corners = face.points.map(|point| self.points[point as usize]);
            let [a, b, c] = corners;
            let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
            if (b - a).cross(c - a).length() < HOLD * longest {
                return Err(too_thin(corners));
            }
            for side in 0..3 {
                let (p, q) = (face.points[side], face.points[(side + 1) % 3]);
                let is_met = sides.contains_key(&(q, p)) || self.rims.contains(&(p, q));
                if sides.get(&(p, q)) != Some(&1) || !is_met {
                    return Err(doubt());
                }
            }
        }
        Ok(())
    }
}

/// Why a piece of a face that a file would hold flat is refused: how far from the point of its
/// narrowest corner the outline has to pass to leave one thick enough, or it passes on it.
fn too_thin(corners: [DVec3; 3]) -> Refusal {
    let angle = |at: usize| {
        let [here, one, other] = [0, 1, 2].map(|step| corners[(at + step) % 3]);
        (one - here).angle_between(other - here)
    };
    let narrowest = angle(0).min(angle(1)).min(angle(2));
    let far = HOLD / narrowest.sin();
    if !far.is_finite() {
        return doubt();
    }
    // To a tenth of a millimetre above.
    let far = Said((far * 1e4).ceil() / 1e4);
    Refusal::new(format!(
        "it leaves a piece of a face too thin for a file near a point of the shape: its outline \
         should pass {far} m or more from that point, or on it"
    ))
}

/// A triangle of a piece of a face, turned as the face is. A side is round where it is on a side of
/// the face that is round. Gives twice its area in the frame it was cut in.
fn add(face: &Face, nodes: [Piece; 3], mark: u32, made: &mut Vec<Face>) -> f64 {
    let round = [0, 1, 2].map(|at| {
        let common = nodes[at].sides & nodes[(at + 1) % 3].sides;
        common != 0 && face.round[common.trailing_zeros() as usize]
    });
    made.push(Face {
        points: nodes.map(|node| node.point),
        spots: nodes.map(|node| node.spot),
        round,
        area: DVec3::ZERO,
        is_half: false,
        cut: face.cut,
        mark,
    });
    area(&nodes.map(|node| node.at)).abs()
}

/// The vertices a side of the shape was found on, and where the outline meets it.
type Side = ((u32, u32), Vec<Met>);

/// Outlines, each with the holes in it.
type Rings = Vec<(Vec<Piece>, Vec<Vec<Piece>>)>;

/// The rings that the edges make, each traced keeping what it holds on its left, at each point
/// turning the most to the left: outlines that turn as the face, each with the holes in it.
fn walk(edges: &[(Piece, Piece)], turns: f64) -> Result<Rings, Refusal> {
    let mut from: HashMap<u32, Vec<usize>> = HashMap::new();
    for (index, (here, _)) in edges.iter().enumerate() {
        from.entry(here.point).or_default().push(index);
    }
    let mut used = vec![false; edges.len()];
    let mut rings: Vec<Vec<Piece>> = Vec::new();
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        let mut ring = Vec::new();
        let mut edge = start;
        loop {
            // An unfinished ring is a doubt.
            if used[edge] {
                return Err(doubt());
            }
            used[edge] = true;
            let (here, next) = edges[edge];
            ring.push(here);
            let way = next.at - here.at;
            let turn = |&other: &usize| {
                let (one, two) = edges[other];
                let out = two.at - one.at;
                (way.perp_dot(out) * turns).atan2(way.dot(out))
            };
            let out = from.get(&next.point).map(Vec::as_slice).unwrap_or_default();
            let Some(&chosen) = out.iter().max_by(|a, b| turn(a).total_cmp(&turn(b))) else {
                return Err(doubt());
            };
            if chosen == start {
                break;
            }
            edge = chosen;
        }
        rings.push(ring);
    }
    let area = |ring: &[Piece]| {
        let at: Vec<DVec2> = ring.iter().map(|piece| piece.at).collect();
        area_of(&at) * turns
    };
    let (outlines, holes): (Vec<_>, Vec<_>) = rings.into_iter().partition(|ring| area(ring) > 0.0);
    let mut found: Rings = outlines
        .into_iter()
        .map(|ring| (ring, Vec::new()))
        .collect();
    for hole in holes {
        let point = hole[0].at;
        let around = found.iter().position(|(outline, _)| {
            let ring: Vec<DVec2> = outline.iter().map(|piece| piece.at).collect();
            is_inside(point, &ring)
        });
        let Some(around) = around else {
            return Err(doubt());
        };
        found[around].1.push(hole);
    }
    Ok(found)
}

/// An outline with its holes as one ring: each hole joined to it by a way there and back, from one of
/// its points to one of the outline that it sees.
fn bridged(outline: Vec<Piece>, holes: Vec<Vec<Piece>>) -> Result<Vec<Piece>, Refusal> {
    let mut ring = outline;
    for hole in holes {
        let joined = (0..hole.len()).find_map(|at| {
            let to = hole[at].at;
            let rings = [ring.as_slice(), hole.as_slice()];
            let seen = (0..ring.len()).find(|&on| is_clear(ring[on].at, to, rings));
            seen.map(|on| (at, on))
        });
        let Some((at, on)) = joined else {
            return Err(doubt());
        };
        let mut next = Vec::with_capacity(ring.len() + hole.len() + 2);
        next.extend_from_slice(&ring[..=on]);
        next.extend_from_slice(&hole[at..]);
        next.extend_from_slice(&hole[..=at]);
        next.extend_from_slice(&ring[on..]);
        ring = next;
    }
    Ok(ring)
}

/// Whether the way from `a` to `b` goes through no side of the rings, but where they end.
fn is_clear(a: DVec2, b: DVec2, rings: [&[Piece]; 2]) -> bool {
    if a == b {
        return false;
    }
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    rings.iter().all(|ring| {
        (0..ring.len()).all(|at| {
            let (c, d) = (ring[at].at, ring[(at + 1) % ring.len()].at);
            if c == a || c == b || d == a || d == b {
                return true;
            }
            let (one, two) = (side(a, b, c), side(a, b, d));
            let (three, four) = (side(c, d, a), side(c, d, b));
            let meets = one * two <= 0.0 && three * four <= 0.0;
            !meets || (one == 0.0 && two == 0.0)
        })
    })
}

/// The triangles of a ring that turns as `turns` says, by their places in it: a corner that goes out
/// and that has no other point in it nor on its sides is cut off, until three are left. A point that
/// is twice in the ring is not in the way of itself. None when no corner can be cut.
fn ear(ring: &[Piece], turns: f64) -> Option<Vec<[usize; 3]>> {
    if ring.len() < 3 {
        return None;
    }
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p) * turns;
    let is_corner = |[a, b, c]: [DVec2; 3]| {
        let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
        side(a, b, c) > NO_AREA.max(FLAT * longest)
    };
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut made = Vec::with_capacity(ring.len() - 2);
    while left.len() > 3 {
        let count = left.len();
        let around = |at: usize| {
            [
                left[(at + count - 1) % count],
                left[at],
                left[(at + 1) % count],
            ]
        };
        let found = (0..count).find(|&at| {
            let corner = around(at);
            let [a, b, c] = corner.map(|index| ring[index].at);
            if !is_corner([a, b, c]) {
                return false;
            }
            let names = corner.map(|index| ring[index].point);
            !left.iter().any(|&other| {
                let piece = &ring[other];
                let sides = [(a, b), (b, c), (c, a)];
                !names.contains(&piece.point)
                    && sides
                        .iter()
                        .all(|&(p, q)| side(p, q, piece.at) >= -FLAT * p.distance(q))
            })
        })?;
        made.push(around(found));
        left.remove(found);
    }
    let corner = [left[0], left[1], left[2]];
    is_corner(corner.map(|index| ring[index].at)).then(|| {
        made.push(corner);
        made
    })
}

/// Twice the area of a triangle, more than 0 when it turns anticlockwise.
fn area([a, b, c]: &[DVec2; 3]) -> f64 {
    (*b - *a).perp_dot(*c - *a)
}

/// Twice the area of a ring, the same way.
fn area_of(ring: &[DVec2]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(p, q)| p.perp_dot(*q)).sum()
}

/// What each corner of a triangle gives to a place, all three together 1.
fn shares([a, b, c]: [DVec2; 3], at: DVec2) -> [f64; 3] {
    let whole = (b - a).perp_dot(c - a);
    if whole == 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let u = (at - a).perp_dot(c - a) / whole;
    let v = (b - a).perp_dot(at - a) / whole;
    [1.0 - u - v, u, v]
}

/// Whether a triangle holds a place inside it, not on its sides, whichever way it turns.
fn is_strictly_in([a, b, c]: [DVec2; 3], at: DVec2) -> bool {
    let sides = [(a, b), (b, c), (c, a)].map(|(p, q)| (q - p).perp_dot(at - p));
    sides.iter().all(|&side| side > 0.0) || sides.iter().all(|&side| side < 0.0)
}

/// Whether a place is inside a ring, by the number of its sides that a line to its right goes through.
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
