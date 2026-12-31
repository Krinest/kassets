//! Which faces of a model are in one plane, turned the same way, one over a part of the other. Both are
//! as near to the eye, so the one that is seen changes from a pixel to the next.
//!
//! The triangles are sorted by the way they look, then by their place, and boxes are put around those
//! that follow each other: each triangle is only compared with those whose boxes meet its own. Two that
//! are in one plane are cut by each other, and what is left is what both cover.
//!
//! What is not said is in `docs/cli.md`.

use std::collections::HashMap;

use glam::{DVec3, Mat4, Vec3};

use crate::checks::maps;
use crate::model::{Material, Model, Transparency};
use crate::report::Side;

/// Two planes nearer than this, in metres, are one.
///
/// What tells two depths apart, 10 m from the eye with the near plane at 0.1 m, is 10² / 0.1 / 2²⁴ =
/// 0.06 mm for a depth of 24 bits. A depth of 32 bits whose largest is the nearest, as the one of our
/// picture, tells 0.001 mm: there 0.05 mm is seen right, and an engine that has 24 bits shows it wrong.
/// A picture laid over a wall is 0.1 mm away from it at least, and stays out of this.
pub(crate) const SAME_PLANE: f64 = 5e-5;

/// The same as a share of how far from the origin the part goes: a place there has 24 bits, and is
/// rounded in the file, by the place of the part and once in the model. It is over [`SAME_PLANE`] past
/// 105 m.
pub(crate) const ROUNDED: f64 = 4.0 * f32::EPSILON as f64;

/// How far apart the ways of two faces of one plane may be, in radians. The way of a small triangle
/// far from the origin is not exact. Two that cross at a larger angle go into each other.
const SAME_WAY: f32 = 0.01;

/// Under this, in square metres, nothing is said: a square of 1 cm is a pixel of a usual screen at 10 m.
const SMALLEST: f64 = 1e-4;

/// Nor under this share of the smaller of the two: the crumbs of thousands of faces add up.
const FEW: f64 = 1e-3;

/// A model that shows more triangles is not judged: it takes some hundred and fifty bytes
/// for each.
pub(crate) const MOST_TRIANGLES: usize = 4_000_000;

/// The places covered twice that are kept, some two hundred bytes for each.
const MOST_PIECES: usize = 1_000_000;

/// The conflicts that are given. Many parts may show one mesh that has many.
const MOST_CONFLICTS: usize = 100_000;

/// The looks that a model may take, and so many more for each of its triangles. One is a box; a
/// triangle beside another one is [`BESIDE`], and one that is cut is [`CUT`].
const STEPS: usize = 50_000_000;
const STEPS_BY_TRIANGLE: usize = 400;
const BESIDE: usize = 8;
const CUT: usize = 24;

/// A side under this length, in metres, has no way.
const NO_SIDE: f64 = 1e-7;

/// Two materials, or two parts, that have faces in one plane.
pub(crate) struct Conflict {
    /// The first one of the model comes first.
    pub sides: [Side; 2],
    /// What both cover, in square metres.
    pub area: f64,
    /// A place that both cover.
    pub at: DVec3,
    /// Whether some of it was not looked at: the area is then larger.
    pub is_cut: bool,
}

/// By the order of the parts. None for a model that may have some and shows more than
/// [`MOST_TRIANGLES`].
pub(crate) fn of(model: &Model) -> Option<Vec<Conflict>> {
    let shown = shown(model);
    if !may_be(model, &shown) {
        return Some(Vec::new());
    }
    let triangles = shown
        .iter()
        .map(|it| model.meshes[it.mesh].triangle_count());
    if triangles.sum::<usize>() > MOST_TRIANGLES {
        return None;
    }
    let (faces, groups) = faces(model, &shown);
    let faces = sorted(&faces);
    let steps = STEPS + STEPS_BY_TRIANGLE * faces.len();
    let mut pieces = Vec::new();
    let is_cut = find(&faces, &groups, &mut Steps(steps), &mut pieces).is_none();
    pieces.sort_by_key(|piece| piece.groups);

    let mut steps = Steps(steps);
    let mut found = Vec::new();
    for pieces in pieces.chunk_by(|a, b| a.groups == b.groups) {
        let [one, other] = pieces[0].groups.map(|group| &groups[group as usize]);
        let (area, is_whole) = together(pieces, one.tolerance.max(other.tolerance), &mut steps);
        if area < SMALLEST || area < FEW * one.area.min(other.area) {
            continue;
        }
        let largest = pieces
            .iter()
            .reduce(|a, b| if b.area > a.area { b } else { a });
        let conflict = |parts: [usize; 2], at: DVec3| Conflict {
            sides: [(parts[0], one.material), (parts[1], other.material)],
            area,
            at,
            is_cut: is_cut || !is_whole,
        };
        let at = largest.map_or(DVec3::ZERO, |piece| middle(&piece.corners));
        found.push(conflict([one.part, other.part], at));
        if one.part != other.part {
            continue;
        }
        // What a mesh does to itself, the others that show it do too.
        let back = model.parts[one.part].world.as_dmat4().inverse();
        for alike in &shown {
            if found.len() >= MOST_CONFLICTS {
                break;
            }
            if alike.first == one.part && alike.part != one.part {
                let world = model.parts[alike.part].world.as_dmat4();
                let at = world.transform_point3(back.transform_point3(at));
                found.push(conflict([alike.part; 2], at));
            }
        }
    }
    found.sort_by_key(|conflict| conflict.sides);
    Some(found)
}

/// A part that shows something.
struct Shown {
    part: usize,
    mesh: usize,
    /// The first part that shows this mesh in this size, which may be itself.
    first: usize,
}

fn shown(model: &Model) -> Vec<Shown> {
    let mut known = HashMap::new();
    let mut shown = Vec::new();
    for (index, part) in model.parts.iter().enumerate() {
        // One that is made flat has its front and its back in one plane.
        let mesh = part.mesh.filter(|_| part.world.determinant() != 0.0);
        let Some(mesh) = mesh else { continue };
        let first = *known.entry((mesh, stretch(&part.world))).or_insert(index);
        shown.push(Shown {
            part: index,
            mesh,
            first,
        });
    }
    shown
}

/// What a place does to the lengths and to the angles, whatever way it turns: in ten thousandths.
fn stretch(world: &Mat4) -> [i32; 7] {
    let axes = [world.x_axis, world.y_axis, world.z_axis];
    let [x, y, z] = axes.map(|axis| axis.truncate().as_dvec3());
    let squares = [x.dot(x), y.dot(y), z.dot(z)];
    let largest = squares.into_iter().fold(0.0_f64, f64::max);
    let [a, b, c] = squares.map(|square| square / largest);
    let [d, e, f] = [x.dot(y), x.dot(z), y.dot(z)].map(|angle| angle / largest);
    [a, b, c, d, e, f, largest.ln()].map(|share| (share * 1e4).round() as i32)
}

/// Whether two different things may be seen in one place, before anything is looked at.
fn may_be(model: &Model, shown: &[Shown]) -> bool {
    let surfaces = shown.iter().flat_map(|it| &model.meshes[it.mesh].surfaces);
    let mut materials = surfaces.map(|surface| surface.material);
    let Some(first) = materials.next() else {
        return false;
    };
    let is_one = is_plain(model, first) && materials.all(|material| material == first);
    !is_one
}

/// Whether a material is the same all over: over itself, it shows nothing.
fn is_plain(model: &Model, material: Option<usize>) -> bool {
    material.is_none_or(|material| maps(&model.materials[material]).next().is_none())
}

/// Whether what is behind a material is seen: two of them are mixed, and neither hides the other. One
/// over a material that hides what is behind is there or not, as any other.
fn is_clear(material: &Material) -> bool {
    material.transparency == Transparency::Blend || material.transmission > 0.0
}

/// The faces of one material in one part.
struct Group {
    part: usize,
    material: Option<usize>,
    /// The one of its material when that one is plain, or [`PICTURED`].
    plain: u32,
    is_clear: bool,
    /// Whether another part is measured for itself in place of this one.
    is_again: bool,
    area: f64,
    /// How near a plane has to be to be the same.
    tolerance: f64,
}

impl Group {
    /// Whether one is seen to be over the other.
    fn shows_with(&self, other: &Self) -> bool {
        let is_same = self.plain == other.plain && self.plain != PICTURED;
        let is_again = self.part == other.part && self.is_again;
        !is_same && !is_again && !(self.is_clear && other.is_clear)
    }
}

/// In place of the number of a plain material.
const PICTURED: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Face {
    /// In the model. They turn anticlockwise seen from the front.
    corners: [Vec3; 3],
    front: Vec3,
    group: u32,
}

impl Face {
    fn extent(&self, tolerance: f64) -> Extent {
        let [a, b, c] = self.corners;
        let around = Vec3::splat(tolerance as f32);
        Extent {
            low: [a.min(b).min(c) - around, self.front],
            high: [a.max(b).max(c) + around, self.front],
        }
    }
}

fn faces(model: &Model, shown: &[Shown]) -> (Vec<Face>, Vec<Group>) {
    let mut faces = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    let mut known: HashMap<(usize, Option<usize>), u32> = HashMap::new();
    for &Shown { part, mesh, first } in shown {
        let Some(bounds) = model.part_bounds(part) else {
            continue;
        };
        let index = part;
        let part = &model.parts[index];
        let reach = bounds
            .min
            .abs()
            .max(bounds.max.abs())
            .max(part.pivot().abs());
        let tolerance = SAME_PLANE.max(ROUNDED * f64::from(reach.max_element()));
        let is_mirrored = part.is_mirrored();
        for surface in &model.meshes[mesh].surfaces {
            let material = surface.material;
            let group = *known.entry((index, material)).or_insert_with(|| {
                groups.push(Group {
                    part: index,
                    material,
                    plain: match is_plain(model, material) {
                        true => material.map_or(0, |material| material as u32 + 1),
                        false => PICTURED,
                    },
                    is_clear: material.is_some_and(|it| is_clear(&model.materials[it])),
                    is_again: first != index,
                    area: 0.0,
                    tolerance,
                });
                groups.len() as u32 - 1
            });
            for triangle in &surface.triangles {
                let place = |index: u32| surface.positions[index as usize];
                let corners = triangle.map(|index| part.world.transform_point3(place(index)));
                let [a, b, c] = corners;
                let corners = if is_mirrored { [a, c, b] } else { corners };
                let [a, b, c] = corners.map(|corner| corner.as_dvec3());
                let across = (b - a).cross(c - a);
                let twice = across.length();
                let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
                // Nobody sees one so thin, and it looks anywhere.
                if twice <= tolerance * longest {
                    continue;
                }
                groups[group as usize].area += twice / 2.0;
                faces.push(Face {
                    corners,
                    front: (across / twice).as_vec3(),
                    group,
                });
            }
        }
    }
    (faces, groups)
}

/// Those that look the same way follow each other, and among them those that are near.
fn sorted(faces: &[Face]) -> Vec<Face> {
    let corners = || faces.iter().flat_map(|face| face.corners);
    let low = corners().fold(Vec3::INFINITY, Vec3::min);
    let high = corners().fold(Vec3::NEG_INFINITY, Vec3::max);
    let scale = 65_535.0 / (high - low).max_element().max(f32::MIN_POSITIVE);
    let key = |face: &Face| {
        // 0 is in the middle of a step: most faces look along an axis.
        let front = (face.front + Vec3::ONE) * 15.0;
        let front = front.to_array().map(|v| v.round() as u64);
        let mut key = front.into_iter().fold(0_u64, |key, v| key << 5 | v);
        let [a, b, c] = face.corners;
        let place = ((a - low) + (b - low) + (c - low)) / 3.0 * scale;
        let place = place.to_array().map(|v| v as u64);
        for bit in (0..16).rev() {
            for v in place {
                key = key << 1 | (v >> bit & 1);
            }
        }
        key
    };
    let mut order: Vec<(u64, u32)> = (0..).zip(faces).map(|(at, face)| (key(face), at)).collect();
    order.sort_unstable();
    order.iter().map(|&(_, at)| faces[at as usize]).collect()
}

/// What is left of the looks a model may take.
struct Steps(usize);

impl Steps {
    fn take(&mut self, count: usize) -> Option<()> {
        self.0 = self.0.checked_sub(count)?;
        Some(())
    }
}

/// Where something is, and the ways it looks.
#[derive(Clone, Copy)]
struct Extent {
    low: [Vec3; 2],
    high: [Vec3; 2],
}

impl Extent {
    const NOTHING: Self = Self {
        low: [Vec3::INFINITY; 2],
        high: [Vec3::NEG_INFINITY; 2],
    };

    /// With the ways that are nearly the same.
    fn and_near_ways(self) -> Self {
        let [low, low_way] = self.low;
        let [high, high_way] = self.high;
        let around = Vec3::splat(SAME_WAY);
        Self {
            low: [low, low_way - around],
            high: [high, high_way + around],
        }
    }

    fn and(&self, other: &Self) -> Self {
        Self {
            low: [0_usize, 1].map(|at| self.low[at].min(other.low[at])),
            high: [0_usize, 1].map(|at| self.high[at].max(other.high[at])),
        }
    }

    fn meets(&self, other: &Self) -> bool {
        let meets = |at: usize| {
            self.low[at].cmple(other.high[at]).all() && other.low[at].cmple(self.high[at]).all()
        };
        meets(0) && meets(1)
    }
}

/// Boxes around the things of a list, those that follow each other together.
struct Tree {
    /// The first one, at 1, is around all. Those inside the one at `n` are at `2 n` and `2 n + 1`. With
    /// the plain material that all it holds has, or [`PICTURED`].
    nodes: Vec<(Extent, u32)>,
    /// How many are around things, and not around others.
    leaves: usize,
}

/// The things in the smallest boxes.
const LEAF: usize = 8;

impl Tree {
    fn of(count: usize, thing: impl Fn(usize) -> (Extent, u32)) -> Self {
        let leaves = count.div_ceil(LEAF).next_power_of_two();
        let both = |a: (Extent, u32), b: (Extent, u32)| {
            let plain = if a.1 == b.1 { a.1 } else { PICTURED };
            (a.0.and(&b.0), plain)
        };
        let mut nodes = vec![(Extent::NOTHING, PICTURED); 2 * leaves];
        for index in 0..count {
            let node = &mut nodes[leaves + index / LEAF];
            let thing = thing(index);
            *node = if index % LEAF == 0 {
                thing
            } else {
                both(*node, thing)
            };
        }
        for index in (1..leaves).rev() {
            nodes[index] = both(nodes[2 * index], nodes[2 * index + 1]);
        }
        Self { nodes, leaves }
    }

    /// The first thing of each small box that a thing meets, for those that hold one that comes after
    /// it. None without any step left.
    fn near(
        &self,
        (extent, plain): (Extent, u32),
        index: usize,
        steps: &mut Steps,
        found: &mut Vec<usize>,
    ) -> Option<()> {
        found.clear();
        // Two at most for each time the list is halved.
        let mut next = [1_usize; 2 * usize::BITS as usize];
        let mut left = 1;
        while left > 0 {
            steps.take(1)?;
            left -= 1;
            let node = next[left];
            let below = self.leaves.ilog2() - node.ilog2();
            let end = (((node + 1) << below) - self.leaves) * LEAF;
            let (around, all) = &self.nodes[node];
            let is_same = *all == plain && plain != PICTURED;
            if end <= index + 1 || is_same || !around.meets(&extent) {
                continue;
            }
            if node >= self.leaves {
                found.push(end - LEAF);
            } else {
                next[left] = 2 * node + 1;
                next[left + 1] = 2 * node;
                left += 2;
            }
        }
        Some(())
    }
}

/// The things of a small box that come after one.
fn after(index: usize, first: usize, count: usize) -> std::ops::Range<usize> {
    first.max(index + 1)..(first + LEAF).min(count)
}

/// A place that two faces cover.
struct Piece {
    /// Those of the faces, the first one of the model first.
    groups: [u32; 2],
    corners: Vec<DVec3>,
    front: DVec3,
    area: f64,
}

/// What each two faces cover together. None when not all of them were looked at.
fn find(
    faces: &[Face],
    groups: &[Group],
    steps: &mut Steps,
    pieces: &mut Vec<Piece>,
) -> Option<()> {
    let thing = |index: usize| {
        let face = &faces[index];
        let group = &groups[face.group as usize];
        (face.extent(group.tolerance), group.plain)
    };
    let tree = Tree::of(faces.len(), thing);
    let mut near = Vec::new();
    for (index, face) in faces.iter().enumerate() {
        let group = &groups[face.group as usize];
        let (extent, plain) = thing(index);
        let extent = extent.and_near_ways();
        tree.near((extent, plain), index, steps, &mut near)?;
        for &first in &near {
            steps.take(LEAF)?;
            for at in after(index, first, faces.len()) {
                let other = &faces[at];
                let other_group = &groups[other.group as usize];
                if !group.shows_with(other_group)
                    || !thing(at).0.meets(&extent)
                    || face.front.distance(other.front) > SAME_WAY
                {
                    continue;
                }
                steps.take(BESIDE)?;
                let tolerance = group.tolerance.max(other_group.tolerance);
                let [one, two] = [face, other].map(|it| it.corners.map(|at| at.as_dvec3()));
                let front = other.front.as_dvec3();
                if are_beside(&one, &two, front, tolerance) {
                    continue;
                }
                steps.take(CUT)?;
                let corners = covered(&one, &two, front);
                let area = area(&corners);
                // Whole: two planes that only cross are near each other somewhere.
                if area <= 0.0 || !are_in_plane(&corners, two[0], front, tolerance) {
                    continue;
                }
                if pieces.len() == MOST_PIECES {
                    return None;
                }
                pieces.push(Piece {
                    groups: [face.group.min(other.group), face.group.max(other.group)],
                    corners,
                    front,
                    area,
                });
            }
        }
    }
    Some(())
}

/// The area that pieces cover, once where several do, and whether all were counted: two shapes of one
/// material may be in the place of a third one.
fn together(pieces: &[Piece], tolerance: f64, steps: &mut Steps) -> (f64, bool) {
    let thing = |index: usize| {
        let piece = &pieces[index];
        let corners = || piece.corners.iter().map(|corner| corner.as_vec3());
        let around = Vec3::splat(tolerance as f32);
        let front = piece.front.as_vec3();
        let extent = Extent {
            low: [corners().fold(Vec3::INFINITY, Vec3::min) - around, front],
            high: [
                corners().fold(Vec3::NEG_INFINITY, Vec3::max) + around,
                front,
            ],
        };
        (extent, PICTURED)
    };
    let tree = Tree::of(pieces.len(), thing);
    let mut near = Vec::new();
    // Each without what those after it cover too.
    let mut alone = |index: usize| {
        let piece = &pieces[index];
        let extent = thing(index).0.and_near_ways();
        tree.near((extent, PICTURED), index, steps, &mut near)?;
        let mut left = vec![piece.corners.clone()];
        for &first in &near {
            steps.take(LEAF)?;
            for at in after(index, first, pieces.len()) {
                let other = &pieces[at];
                if !thing(at).0.meets(&extent) {
                    continue;
                }
                steps.take(BESIDE)?;
                let corners = &other.corners;
                if are_beside(&piece.corners, corners, other.front, tolerance)
                    || !are_in_plane(&piece.corners, corners[0], other.front, 2.0 * tolerance)
                {
                    continue;
                }
                steps.take(CUT * left.len())?;
                left = left
                    .iter()
                    .flat_map(|it| without(it, corners, other.front))
                    .collect();
                if left.is_empty() {
                    return Some(0.0);
                }
            }
        }
        Some(left.iter().map(|it| area(it)).sum::<f64>())
    };
    let mut whole = 0.0;
    for index in 0..pieces.len() {
        match alone(index) {
            Some(area) => whole += area,
            None => return (whole, false),
        }
    }
    (whole, true)
}

/// Out of each side of a flat outline that has no hollow, with how far along it the side is.
fn sides(outline: &[DVec3], front: DVec3) -> impl Iterator<Item = (DVec3, f64)> {
    let count = outline.len();
    let sides = (0..count).map(move |at| (outline[at], outline[(at + 1) % count]));
    let sides = sides.filter(|(from, to)| from.distance(*to) > NO_SIDE);
    sides.map(move |(from, to)| {
        let out = (to - from).cross(front).normalize_or_zero();
        (out, out.dot(from))
    })
}

/// Whether a side of one of them has the other one beyond it. What they share is then thinner than the
/// tolerance: an edge.
fn are_beside(one: &[DVec3], other: &[DVec3], front: DVec3, tolerance: f64) -> bool {
    let is_beyond = |outline: &[DVec3], other: &[DVec3]| {
        sides(outline, front).any(|(out, limit)| {
            let mut corners = other.iter();
            corners.all(|corner| out.dot(*corner) >= limit - tolerance)
        })
    };
    is_beyond(one, other) || is_beyond(other, one)
}

/// Whether all the corners are in the plane that goes by a place.
fn are_in_plane(corners: &[DVec3], place: DVec3, front: DVec3, tolerance: f64) -> bool {
    let mut corners = corners.iter();
    corners.all(|corner| front.dot(*corner - place).abs() <= tolerance)
}

/// What is left of an outline up to a limit along a way.
fn cut(outline: &[DVec3], out: DVec3, limit: f64) -> Vec<DVec3> {
    let mut left = Vec::with_capacity(outline.len() + 1);
    for (index, &at) in outline.iter().enumerate() {
        let next = outline[(index + 1) % outline.len()];
        let (here, there) = (out.dot(at) - limit, out.dot(next) - limit);
        if here <= 0.0 {
            left.push(at);
        }
        if here * there < 0.0 {
            left.push(at.lerp(next, here / (here - there)));
        }
    }
    left
}

/// What another outline covers of this one.
fn covered(outline: &[DVec3], other: &[DVec3], front: DVec3) -> Vec<DVec3> {
    let whole = outline.to_vec();
    sides(other, front).fold(whole, |left, (out, limit)| cut(&left, out, limit))
}

/// What another outline does not cover of this one, in pieces without a hollow.
fn without(outline: &[DVec3], other: &[DVec3], front: DVec3) -> Vec<Vec<DVec3>> {
    let mut inside = outline.to_vec();
    let mut left = Vec::new();
    for (out, limit) in sides(other, front) {
        let beyond = cut(&inside, -out, -limit);
        // Less than a square of a hundredth of a millimetre is nothing.
        if area(&beyond) > 1e-10 {
            left.push(beyond);
        }
        inside = cut(&inside, out, limit);
    }
    left
}

fn area(outline: &[DVec3]) -> f64 {
    let Some((&first, others)) = outline.split_first() else {
        return 0.0;
    };
    let triangles = others.windows(2);
    let across = triangles.map(|pair| (pair[0] - first).cross(pair[1] - first));
    across.sum::<DVec3>().length() / 2.0
}

fn middle(outline: &[DVec3]) -> DVec3 {
    outline.iter().sum::<DVec3>() / outline.len() as f64
}
