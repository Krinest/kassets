//! An image laid at one place of a shape: its outline is cut in the faces it covers, on the picture
//! of the shape, as a cut cuts them. See `docs/scripts.md`.
//!
//! The picture of a shape is in metres, round a turned shape as on a flat face: a rectangle there is
//! the image, whatever the faces are. The faces it covers are cut along it and nowhere else; those
//! beside it keep their points, and a point that is added takes its place, its normal, its picture
//! and what goes round there between those of the side or of the face it is on.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, VecDeque};

use glam::{DVec2, DVec3, I64Vec3};

use super::caps::cut_holed;
use super::mesh::{Mesh, ON};
use super::skin::{Face, Vertex};
use super::{Budget, NEAR, Refusal, Said};

/// Farther than this from the shape, along its way, the point of a sign is not on it, in metres: the
/// faces of a round shape are within a millimetre of its true curve.
const REACH: f64 = 0.01;
/// The cosine of 45 degrees: a face that looks along a way more than across it does not take it as
/// its top.
const ALONG: f64 = std::f64::consts::FRAC_1_SQRT_2;
/// The most triangles that one face crossed by the outline becomes, its outline and its holes cut.
const MOST_PIECES: usize = 18;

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
    /// That of its faces.
    pub mark: u32,
}

/// Where a sign lies on the picture of its shape, in metres: its image is the rectangle of `size`
/// around `middle`, its right along `right` and its top along `up`.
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
    /// Where a place of the picture of the shape is on the image: from 0 to 1, from its upper left
    /// corner, V going down. Read in a mirror, the image would be: it is turned back.
    pub fn image(&self, uv: DVec2, mirrored: bool) -> DVec2 {
        let at = uv - self.middle;
        let across = 0.5 + at.dot(self.right) / self.size.x;
        let down = 0.5 - at.dot(self.up) / self.size.y;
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

/// The four sides of the rectangle, each one the line where a point is as far out as `half` along
/// `across`. Out of it is more than 0.
struct Outline {
    middle: DVec2,
    across: [DVec2; 4],
    half: [f64; 4],
}

impl Outline {
    /// How far out of the side `line` a place is. Nearer than [`ON`], it is on it.
    fn out(&self, line: usize, uv: DVec2) -> f64 {
        let out = (uv - self.middle).dot(self.across[line]) - self.half[line];
        if out.abs() < ON { 0.0 } else { out }
    }

    /// Where a side of a face goes through the rectangle, from its lower point `from` to its higher
    /// one: the shares of it where it comes in and goes out, and the lines there. None when it does
    /// not, or touches it at one place only.
    fn within(&self, from: DVec2, to: DVec2) -> Option<Span> {
        let mut span = Span {
            from: 0.0,
            to: 1.0,
            line_from: None,
            line_to: None,
            along: None,
        };
        for line in 0..4 {
            let (a, b) = (self.out(line, from), self.out(line, to));
            if a > 0.0 && b > 0.0 {
                return None;
            }
            if a == 0.0 && b == 0.0 {
                span.along = Some(line);
            } else if a > 0.0 {
                let share = a / (a - b);
                if share > span.from {
                    (span.from, span.line_from) = (share, Some(line));
                }
            } else if b > 0.0 {
                let share = a / (a - b);
                if share < span.to {
                    (span.to, span.line_to) = (share, Some(line));
                }
            }
        }
        (span.from < span.to).then_some(span)
    }
}

/// The piece of a side that is in the rectangle.
#[derive(Clone, Copy)]
struct Span {
    from: f64,
    to: f64,
    /// The lines it comes in and goes out by, when that is not at its ends.
    line_from: Option<usize>,
    line_to: Option<usize>,
    /// The line it lies along, all of it.
    along: Option<usize>,
}

impl Span {
    /// The points it adds to its side, each with its share and its line.
    fn added(&self) -> impl Iterator<Item = (f64, usize)> + use<> {
        let from = self.line_from.filter(|_| self.from > 0.0);
        let from = from.map(|line| (self.from, line));
        let to = self.line_to.filter(|_| self.to < 1.0);
        let to = to.map(|line| (self.to, line));
        from.into_iter().chain(to)
    }
}

/// A corner of a piece of a face: its point, its vertex and its place on the picture. `sides` are
/// those of the face it is on, a bit each, and `lines` those of the rectangle.
#[derive(Clone, Copy, Debug)]
struct Node {
    point: u32,
    spot: u32,
    uv: DVec2,
    sides: u8,
    lines: u8,
}

/// What laying a sign makes, as it goes.
struct Layer<'a> {
    mesh: &'a Mesh,
    outline: Outline,
    points: Vec<DVec3>,
    vertices: Vec<Vertex>,
    /// The point where a side meets a line, by the two points of the side and the line; its vertex by
    /// their vertices.
    crossings: HashMap<(u32, u32, usize), u32>,
    laid: HashMap<(u32, u32, usize), u32>,
    /// The corners of the rectangle, by the two lines they are on: one face makes each.
    corners: HashMap<(usize, usize), (u32, u32)>,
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
    let hit = hit(mesh, asked.point, asked.way)?;
    let (on, shares) = hit;
    let face = &faces[on];
    if super::sign_of(face.mark).is_some() {
        return Err(Refusal::new("it is laid over another sign"));
    }
    let uv = |corner: usize| mesh.vertices[face.spots[corner] as usize].uv;
    let middle = uv(0) * shares[0] + uv(1) * shares[1] + uv(2) * shares[2];
    let (right, up) = axes(mesh, face, asked)?;
    let half = asked.size / 2.0;
    let outline = Outline {
        middle,
        across: [right, -right, up, -up],
        half: [half.x, half.x, half.y, half.y],
    };
    let frame = Frame {
        middle,
        right,
        up,
        size: asked.size,
        mirrored: asked.mirrored,
        under: face.mark,
    };

    let twins = twins(faces);
    let region = region(mesh, on, &twins);
    let mut layer = Layer {
        mesh,
        outline,
        points: mesh.points.clone(),
        vertices: mesh.vertices.clone(),
        crossings: HashMap::new(),
        laid: HashMap::new(),
        corners: HashMap::new(),
    };
    layer.no_edge_under(&region, &twins)?;

    // How each face of it is made again: a face that the outline does not cross keeps itself.
    let mut crossed = 0_usize;
    let mut kinds = vec![Kind::Kept; faces.len()];
    let mut covered = 0.0;
    for (index, face) in faces.iter().enumerate() {
        if !region[index] {
            continue;
        }
        let kind = layer.kind(face);
        if let Kind::Inside(area) = kind {
            covered += area;
        }
        crossed += usize::from(matches!(kind, Kind::Crossed));
        kinds[index] = kind;
    }
    budget.take_faces(crossed.saturating_mul(MOST_PIECES))?;
    let made_most = faces.len() + crossed * MOST_PIECES;
    let first_new = layer.points.len();
    let mut made: Vec<Face> = Vec::with_capacity(made_most);
    for (face, kind) in faces.iter().zip(&kinds) {
        match kind {
            Kind::Kept => made.push(face.clone()),
            Kind::Inside(_) => made.push(Face {
                mark: asked.mark,
                ..face.clone()
            }),
            Kind::Crossed => covered += layer.cut(face, asked.mark, &mut made)?,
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
    let Layer {
        mut points,
        mut vertices,
        ..
    } = layer;
    weld(&mut points, &mut vertices, &mut made, first_new);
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

/// Its right and its top on the picture of the face it is laid on, of length 1 and square.
fn axes(mesh: &Mesh, face: &Face, asked: &Asked) -> Result<(DVec2, DVec2), Refusal> {
    let normal = face.area.normalize();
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
    let (sin, cos) = asked.turn;
    let (up, right) = (up * cos - right * sin, right * cos + up * sin);

    let [a, b, c] = face.points.map(|at| mesh.points[at as usize]);
    let [p, q, r] = face.spots.map(|at| mesh.vertices[at as usize].uv);
    let (one, other) = (b - a, c - a);
    let (oo, ot, tt) = (one.dot(one), one.dot(other), other.dot(other));
    let det = oo * tt - ot * ot;
    let on_picture = |way: DVec3| {
        let (x, y) = (way.dot(one), way.dot(other));
        let (k, l) = ((tt * x - ot * y) / det, (oo * y - ot * x) / det);
        (q - p) * k + (r - p) * l
    };
    let no_picture = || Refusal::new("the shape has no picture where it is laid");
    let right = on_picture(right).try_normalize().ok_or_else(no_picture)?;
    let up = on_picture(up);
    let up = (up - right * up.dot(right))
        .try_normalize()
        .ok_or_else(no_picture)?;
    Ok((right, up))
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
    let same = other.spots[at] == face.spots[(side + 1) % 3]
        && other.spots[(at + 1) % 3] == face.spots[side]
        && other.mark == face.mark;
    same.then_some(twin / 3)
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

/// How a face of the piece of picture is made again.
#[derive(Clone, Copy)]
enum Kind {
    Kept,
    /// All in the rectangle, of this area on the picture.
    Inside(f64),
    /// Crossed by its outline, or given a point on a side by the face across.
    Crossed,
}

impl Layer<'_> {
    fn uv(&self, spot: u32) -> DVec2 {
        self.vertices[spot as usize].uv
    }

    fn kind(&self, face: &Face) -> Kind {
        let uv = face.spots.map(|spot| self.uv(spot));
        let mut is_inside = true;
        for side in 0..3 {
            let (a, b) = (side, (side + 1) % 3);
            let (from, to) = if face.points[a] < face.points[b] {
                (uv[a], uv[b])
            } else {
                (uv[b], uv[a])
            };
            match self.outline.within(from, to) {
                Some(span) if span.added().next().is_some() => return Kind::Crossed,
                Some(span) => is_inside &= span.from == 0.0 && span.to == 1.0,
                None => is_inside = false,
            }
        }
        if is_inside {
            return Kind::Inside(area(&uv).abs() / 2.0);
        }
        // Its corners are out, and the rectangle may be inside it.
        let middle = self.outline.middle;
        if is_in_triangle(uv, middle) {
            Kind::Crossed
        } else {
            Kind::Kept
        }
    }

    /// The sides where the picture has a seam, or where the shape ends, are not crossed by the
    /// outline nor in it: there, the sign would not be one piece. It may lie along one.
    fn no_edge_under(
        &self,
        region: &[bool],
        twins: &HashMap<(u32, u32), usize>,
    ) -> Result<(), Refusal> {
        for (index, face) in self.mesh.faces.iter().enumerate() {
            if !region[index] {
                continue;
            }
            for side in 0..3 {
                if across(self.mesh, twins, face, side).is_some() {
                    continue;
                }
                let (a, b) = (side, (side + 1) % 3);
                let (low, high) = if face.points[a] < face.points[b] {
                    (a, b)
                } else {
                    (b, a)
                };
                let (from, to) = (self.uv(face.spots[low]), self.uv(face.spots[high]));
                let Some(span) = self.outline.within(from, to) else {
                    continue;
                };
                let is_along = span.along.is_some() && span.from == 0.0 && span.to == 1.0;
                if is_along {
                    continue;
                }
                let (p, q) = (face.points[a], face.points[b]);
                let Some(&twin) = twins.get(&(q, p)) else {
                    return Err(Refusal::new("it goes out of the shape"));
                };
                let other = &self.mesh.faces[twin / 3];
                let normal = |face: &Face, corner: usize| {
                    self.mesh.vertices[face.spots[corner] as usize].normal
                };
                let at = twin % 3;
                let is_smooth = other.mark == face.mark
                    && normal(other, at) == normal(face, b)
                    && normal(other, (at + 1) % 3) == normal(face, a);
                return Err(Refusal::new(if super::sign_of(other.mark).is_some() {
                    "it goes over another sign"
                } else if is_smooth {
                    "it goes over the seam where the picture of the shape starts"
                } else {
                    "it goes over an edge of the shape"
                }));
            }
        }
        Ok(())
    }

    /// A face crossed by the outline: what is in the rectangle is of `mark`, what is out keeps its
    /// own, and the points along its sides are those that the face across has. Gives the area of
    /// what is in, on the picture.
    fn cut(&mut self, face: &Face, mark: u32, made: &mut Vec<Face>) -> Result<f64, Refusal> {
        let uv = face.spots.map(|spot| self.uv(spot));
        let turns = area(&uv).signum();
        let turns = if turns == 0.0 { 1.0 } else { turns };

        // The points along each side, from its corner to the next, with their shares that way.
        let mut along: [Vec<(f64, Node)>; 3] = Default::default();
        let mut spans: [Option<Span>; 3] = [None; 3];
        for side in 0..3 {
            let (a, b) = (side, (side + 1) % 3);
            let is_up = face.points[a] < face.points[b];
            let (low, high) = if is_up {
                (uv[a], uv[b])
            } else {
                (uv[b], uv[a])
            };
            let Some(span) = self.outline.within(low, high) else {
                continue;
            };
            spans[side] = Some(span);
            for (share, line) in span.added() {
                let node = self.on_side(face, side, line);
                let share = if is_up { share } else { 1.0 - share };
                along[side].push((share, node));
            }
            along[side].sort_by(|x, y| x.0.total_cmp(&y.0));
        }

        // What is in: the face cut by each line in turn.
        let mut inside: Vec<Node> = (0..3)
            .map(|corner| Node {
                point: face.points[corner],
                spot: face.spots[corner],
                uv: uv[corner],
                sides: 1 << corner | 1 << ((corner + 2) % 3),
                lines: self.lines_at(uv[corner]),
            })
            .collect();
        for line in 0..4 {
            if inside.len() < 3 {
                break;
            }
            let mut kept = Vec::with_capacity(inside.len() + 1);
            for at in 0..inside.len() {
                let (here, next) = (inside[at], inside[(at + 1) % inside.len()]);
                let (a, b) = (self.out_of(line, &here), self.out_of(line, &next));
                if a <= 0.0 {
                    kept.push(here);
                }
                if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
                    kept.push(self.crossing(face, here, next, line));
                }
            }
            inside = kept;
        }
        let inside_uv: Vec<DVec2> = inside.iter().map(|node| node.uv).collect();
        let in_area = area_of(&inside_uv) * turns;
        if inside.len() < 3 || in_area <= ON * ON {
            inside.clear();
        }

        // What is out: the sides of the face out of the rectangle, and those of what is in that are
        // not on a side of the face, the other way.
        let corner = |at: usize| Node {
            point: face.points[at],
            spot: face.spots[at],
            uv: uv[at],
            sides: 1 << at | 1 << ((at + 2) % 3),
            lines: 0,
        };
        let mut edges: Vec<(Node, Node)> = Vec::new();
        for side in 0..3 {
            let mut nodes = vec![(0.0, corner(side))];
            nodes.extend(along[side].iter().copied());
            nodes.push((1.0, corner((side + 1) % 3)));
            let is_up = face.points[side] < face.points[(side + 1) % 3];
            for pair in nodes.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                let half = (from.0 + to.0) / 2.0;
                let half = if is_up { half } else { 1.0 - half };
                let is_in = !inside.is_empty()
                    && spans[side].is_some_and(|span| span.from < half && half < span.to);
                if !is_in {
                    edges.push((from.1, to.1));
                }
            }
        }
        for at in 0..inside.len() {
            let (here, next) = (inside[at], inside[(at + 1) % inside.len()]);
            if here.sides & next.sides == 0 {
                edges.push((next, here));
            }
        }

        // Its triangles, of its mark, then those of what is in.
        let before = made.len();
        for (outline, holes) in loops(&edges, turns) {
            let mut nodes = outline;
            let mut ends = vec![nodes.len()];
            for hole in holes {
                nodes.extend(hole);
                ends.push(nodes.len());
            }
            let flat: Vec<DVec2> = nodes.iter().map(|node| node.uv).collect();
            let triangles = cut_holed(&flat, &ends)
                .ok_or_else(|| Refusal::new("its outline cannot be cut in the faces there"))?;
            for triangle in triangles {
                self.add(face, triangle.map(|at| nodes[at]), face.mark, turns, made);
            }
        }
        for at in 1..inside.len().saturating_sub(1) {
            let triangle = [inside[0], inside[at], inside[at + 1]];
            self.add(face, triangle, mark, turns, made);
        }
        if made.len() - before > MOST_PIECES {
            return Err(Refusal::new("its outline cannot be cut in the faces there"));
        }
        Ok(if inside.is_empty() {
            0.0
        } else {
            in_area / 2.0
        })
    }

    /// A triangle of a piece of a face, turned as the face is. A side is round where it is on a side
    /// of the face that is round; inside the face, whether it is smooth is found again if it is moved.
    fn add(&self, face: &Face, nodes: [Node; 3], mark: u32, turns: f64, made: &mut Vec<Face>) {
        let [a, b, c] = nodes.map(|node| node.point);
        if a == b || b == c || c == a {
            return;
        }
        let uv = nodes.map(|node| node.uv);
        let nodes = if area(&uv) * turns < 0.0 {
            [nodes[0], nodes[2], nodes[1]]
        } else {
            nodes
        };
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
    }

    /// How far out of a line a corner of a piece is: 0 when it was made on it.
    fn out_of(&self, line: usize, node: &Node) -> f64 {
        if node.lines & 1 << line != 0 {
            0.0
        } else {
            self.outline.out(line, node.uv)
        }
    }

    /// The lines of the rectangle that a place is on.
    fn lines_at(&self, uv: DVec2) -> u8 {
        (0..4).fold(0, |lines, line| {
            if self.outline.out(line, uv) == 0.0 {
                lines | 1 << line
            } else {
                lines
            }
        })
    }

    /// Where a line cuts a piece of a face, from `here` to `next`: on a side of the face, where the
    /// face across finds it too; or a corner of the rectangle.
    fn crossing(&mut self, face: &Face, here: Node, next: Node, line: usize) -> Node {
        let sides = here.sides & next.sides;
        if sides != 0 {
            return self.on_side(face, sides.trailing_zeros() as usize, line);
        }
        let lines = here.lines & next.lines;
        let other = if lines != 0 {
            lines.trailing_zeros() as usize
        } else {
            // A piece of a face has no other side: this is never reached.
            line
        };
        self.corner(face, other, line)
    }

    /// The point where a line meets a side of a face, from its lower point: one for the faces on both
    /// sides of it, to the last bit.
    fn on_side(&mut self, face: &Face, side: usize, line: usize) -> Node {
        let (a, b) = (side, (side + 1) % 3);
        let (low, high) = if face.points[a] < face.points[b] {
            (a, b)
        } else {
            (b, a)
        };
        let (p, q) = (face.points[low], face.points[high]);
        let (s, t) = (face.spots[low], face.spots[high]);
        let (from, to) = (
            self.outline.out(line, self.uv(s)),
            self.outline.out(line, self.uv(t)),
        );
        let share = from / (from - to);
        let point = match self.crossings.entry((p, q, line)) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let place = self.points[p as usize].lerp(self.points[q as usize], share);
                self.points.push(place);
                *new.insert(self.points.len() as u32 - 1)
            }
        };
        let spot = match self.laid.entry((s, t, line)) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let (s, t) = (self.vertices[s as usize], self.vertices[t as usize]);
                self.vertices.push(Vertex {
                    place: self.points[point as usize],
                    normal: s.normal.lerp(t.normal, share).normalize_or(s.normal),
                    uv: s.uv.lerp(t.uv, share),
                    around: s.around + (t.around - s.around) * share,
                });
                *new.insert(self.vertices.len() as u32 - 1)
            }
        };
        Node {
            point,
            spot,
            uv: self.uv(spot),
            sides: 1 << side,
            lines: 1 << line,
        }
    }

    /// A corner of the rectangle, inside a face: what it has is that of the face there.
    fn corner(&mut self, face: &Face, one: usize, other: usize) -> Node {
        let key = (one.min(other), one.max(other));
        let lines = 1 << one | 1 << other;
        if let Some(&(point, spot)) = self.corners.get(&key) {
            return Node {
                point,
                spot,
                uv: self.uv(spot),
                sides: 0,
                lines,
            };
        }
        let outline = &self.outline;
        // Where both lines are: along the one, as far as the other says.
        let at = |line: usize| outline.across[line] * outline.half[line];
        let uv = outline.middle + at(one) + at(other);
        let corners = face.spots.map(|spot| self.vertices[spot as usize]);
        let shares = shares(corners.map(|corner| corner.uv), uv);
        let mix = |of: fn(&Vertex) -> DVec3| {
            corners
                .iter()
                .zip(shares)
                .map(|(corner, share)| of(corner) * share)
                .sum::<DVec3>()
        };
        let place = mix(|vertex| vertex.place);
        let normal = mix(|vertex| vertex.normal).normalize_or(corners[0].normal);
        let around = corners
            .iter()
            .zip(shares)
            .map(|(corner, share)| corner.around * share)
            .sum();
        self.points.push(place);
        self.vertices.push(Vertex {
            place,
            normal,
            uv,
            around,
        });
        let (point, spot) = (self.points.len() as u32 - 1, self.vertices.len() as u32 - 1);
        self.corners.insert(key, (point, spot));
        Node {
            point,
            spot,
            uv,
            sides: 0,
            lines,
        }
    }
}

/// The outlines that the sides out of the rectangle make, each with its holes: those that turn as
/// the face, and those that turn the other way inside them.
fn loops(edges: &[(Node, Node)], turns: f64) -> Vec<(Vec<Node>, Vec<Vec<Node>>)> {
    let mut used = vec![false; edges.len()];
    let mut rings: Vec<Vec<Node>> = Vec::new();
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let first = edges[start].0.point;
        let mut ring = vec![edges[start].0];
        let mut at = edges[start].1;
        while at.point != first {
            ring.push(at);
            let next =
                (0..edges.len()).find(|&edge| !used[edge] && edges[edge].0.point == at.point);
            let Some(next) = next else {
                break;
            };
            used[next] = true;
            at = edges[next].1;
        }
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    let area = |ring: &[Node]| {
        let uv: Vec<DVec2> = ring.iter().map(|node| node.uv).collect();
        area_of(&uv) * turns
    };
    let (outlines, holes): (Vec<_>, Vec<_>) = rings.into_iter().partition(|ring| area(ring) > 0.0);
    let mut found: Vec<(Vec<Node>, Vec<Vec<Node>>)> = outlines
        .into_iter()
        .map(|ring| (ring, Vec::new()))
        .collect();
    for hole in holes {
        let point = hole[0].uv;
        let around = found.iter().position(|(outline, _)| {
            let ring: Vec<DVec2> = outline.iter().map(|node| node.uv).collect();
            is_inside(point, &ring)
        });
        if let Some(around) = around {
            found[around].1.push(hole);
        }
    }
    found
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

/// Whether a triangle holds a place, on its sides too, whichever way it turns.
fn is_in_triangle([a, b, c]: [DVec2; 3], at: DVec2) -> bool {
    let sides = [(a, b), (b, c), (c, a)].map(|(p, q)| (q - p).perp_dot(at - p));
    sides.iter().all(|&side| side >= 0.0) || sides.iter().all(|&side| side <= 0.0)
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

/// New points nearer to each other than [`NEAR`] are one, the first of them by its number: a corner of
/// the rectangle on a side of a face is found twice. The faces left with no area go.
fn weld(points: &mut [DVec3], vertices: &mut [Vertex], faces: &mut Vec<Face>, first_new: usize) {
    let cell = |at: DVec3| (at / NEAR).floor().as_i64vec3();
    let mut grid: HashMap<I64Vec3, Vec<u32>> = HashMap::new();
    let mut one: Vec<u32> = (0..points.len() as u32).collect();
    let mut is_welded = false;
    for (point, &at) in points.iter().enumerate().skip(first_new) {
        let near = cell(at);
        let mut found = None;
        for step in 0..27_i64 {
            let by = I64Vec3::new(step % 3 - 1, step / 3 % 3 - 1, step / 9 - 1);
            let Some(known) = grid.get(&(near + by)) else {
                continue;
            };
            found = known
                .iter()
                .copied()
                .find(|&other| points[other as usize].distance(at) < NEAR);
            if found.is_some() {
                break;
            }
        }
        match found {
            Some(other) => {
                one[point] = other;
                is_welded = true;
            }
            None => grid.entry(near).or_default().push(point as u32),
        }
    }
    if !is_welded {
        return;
    }
    for face in faces.iter_mut() {
        face.points = face.points.map(|point| one[point as usize]);
        for (&spot, &point) in face.spots.iter().zip(&face.points) {
            vertices[spot as usize].place = points[point as usize];
        }
    }
    faces.retain(|face| {
        let [a, b, c] = face.points;
        a != b && b != c && c != a
    });
}
