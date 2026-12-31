//! Which faces of a model are in one plane, turned the same way, one over a part of the other. Both are
//! as near to the eye, so the one that is seen changes from a pixel to the next.
//!
//! The triangles of a part are sorted by the way they look, then by their place, and boxes are put around those
//! that follow each other: each triangle is only compared with those whose boxes meet its own. Two that
//! are in one plane are cut by each other, and what is left is what both cover.
//!
//! A part is compared with itself, then with each one whose box meets its own. What is found of two parts, and the
//! work it takes, goes by these two and by nothing else of the model: it is [kept](crate::known_parts) for the next one.
//!
//! What is not said is in `docs/cli.md`.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{DVec3, Mat4, Vec3};

use crate::checking::Checking;
use crate::checks::maps;
use crate::known_parts::{Holds, ITSELF, OfParts, Pair, bits};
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

/// The places covered twice that a model may have, some two hundred bytes for each: those of two parts are there
/// together.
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

/// The model shows more than [`MOST_TRIANGLES`], and may have some.
pub(crate) struct TooMany;

/// What is known of the parts of the model before.
pub(crate) type Known = OfParts<Key, Around, OfTwo>;

/// What a part is compared by.
#[derive(PartialEq, Eq, Hash)]
pub(crate) struct Key {
    /// The number of its mesh, which has the material of each surface by its place in the model.
    mesh: String,
    world: [u32; 16],
    /// Whether the material of each surface [is plain](is_plain), and whether it [is clear](is_clear).
    looks: Vec<[bool; 2]>,
}

/// Where the faces of a part are, and the ways they look, with the plain material that all of them have, or
/// [`PICTURED`].
#[derive(Clone, Copy)]
pub(crate) struct Around {
    extent: Extent,
    plain: u32,
}

/// What two parts share, or a part with itself.
#[derive(Default)]
pub(crate) struct OfTwo {
    /// What it took of [what may be done](Left).
    took: [usize; 3],
    shared: Box<[Shared]>,
}

/// What a material of a part shares with one of another part.
#[derive(Clone, Copy)]
struct Shared {
    materials: [Option<usize>; 2],
    area: f64,
    at: DVec3,
    /// Whether all of it was counted.
    is_whole: bool,
}

impl Holds for Key {
    fn held(&self) -> usize {
        self.mesh.len() + size_of_val(&*self.looks)
    }
}

impl Holds for Around {
    fn held(&self) -> usize {
        0
    }
}

impl Holds for OfTwo {
    fn held(&self) -> usize {
        size_of_val(&*self.shared)
    }
}

/// By the order of the parts. None once it is given up.
pub(crate) fn of(
    model: &Model,
    checking: &Checking,
    known: &mut Known,
) -> Option<Result<Vec<Conflict>, TooMany>> {
    known.begin();
    let found = look(model, checking, known, Left::of)?;
    known.end();
    Some(found)
}

/// `left` says what a model of so many triangles may take.
fn look(
    model: &Model,
    checking: &Checking,
    known: &mut Known,
    left: impl FnOnce(usize) -> Left,
) -> Option<Result<Vec<Conflict>, TooMany>> {
    let shown = shown(model);
    if !may_be(model, &shown) {
        return Some(Ok(Vec::new()));
    }
    let triangles = shown
        .iter()
        .map(|it| model.meshes[it.mesh].triangle_count());
    let triangles = triangles.sum::<usize>();
    if triangles > MOST_TRIANGLES {
        return Some(Err(TooMany));
    }
    let mut placed = Vec::with_capacity(shown.len());
    let mut parts = Vec::with_capacity(shown.len());
    for it in &shown {
        checking.go_on()?;
        let key = checking.number_of(it.mesh).map(|mesh| Key {
            mesh,
            world: bits(&model.parts[it.part].world),
            looks: looks(model, it.mesh),
        });
        let mut faces = None;
        let (number, around) = known.part(key, || {
            let faces = faces.insert(Placed::of(model, it));
            let (extent, plain) = faces.tree.nodes[1];
            Around { extent, plain }
        });
        placed.push(faces);
        parts.push((number, around));
    }
    // Those that are near follow each other. One without a face is near nothing.
    let mut frame = Frame::NOTHING;
    let mut order = Vec::with_capacity(parts.len());
    for (at, (_, around)) in parts.iter().enumerate() {
        let ends = Frame {
            low: around.extent.low[0],
            high: around.extent.high[0],
        };
        if ends.low.cmple(ends.high).all() {
            frame = frame.and(&ends);
            order.push((at, (ends.low + ends.high) / 2.0));
        }
    }
    order.sort_by_cached_key(|(_, middle)| frame.place(*middle));
    let order: Vec<usize> = order.into_iter().map(|(at, _)| at).collect();

    let mut search = Search {
        model,
        shown: &shown,
        checking,
        known,
        parts,
        placed,
        left: left(triangles),
        found: Vec::new(),
    };
    let is_cut = match search.all(&order) {
        Ok(()) => false,
        Err(Stop::NoWorkLeft) => true,
        Err(Stop::NotWanted) => return None,
    };
    Some(Ok(by_part(model, &shown, search.found, is_cut)))
}

/// What the parts share, by the order of the parts. `found` gives the two parts by their ranks among those
/// that are shown.
fn by_part(
    model: &Model,
    shown: &[Shown],
    found: Vec<([usize; 2], Shared)>,
    is_cut: bool,
) -> Vec<Conflict> {
    let mut conflicts = Vec::new();
    for (pair, shared) in found {
        let [one, other] = pair.map(|at| &shown[at]);
        let conflict = |parts: [usize; 2], at: DVec3| Conflict {
            sides: [
                (parts[0], shared.materials[0]),
                (parts[1], shared.materials[1]),
            ],
            area: shared.area,
            at,
            is_cut: is_cut || !shared.is_whole,
        };
        conflicts.push(conflict([one.part, other.part], shared.at));
        if one.part != other.part {
            continue;
        }
        // What a mesh does to itself, the others that show it do too.
        let back = model.parts[one.part].world.as_dmat4().inverse();
        for alike in shown {
            if conflicts.len() >= MOST_CONFLICTS {
                break;
            }
            if alike.first == one.part && alike.part != one.part {
                let world = model.parts[alike.part].world.as_dmat4();
                let at = world.transform_point3(back.transform_point3(shared.at));
                conflicts.push(conflict([alike.part; 2], at));
            }
        }
    }
    conflicts.sort_by_key(|conflict| conflict.sides);
    conflicts
}

/// What is left of what a model may take. What is known takes what it took when it was looked at, so that the
/// others are looked at as far as they would be with nothing known.
struct Left {
    steps: Steps,
    /// The places that are covered twice.
    pieces: Steps,
    /// The steps of putting these together.
    joins: Steps,
}

impl Left {
    fn of(triangles: usize) -> Self {
        let steps = STEPS + STEPS_BY_TRIANGLE * triangles;
        Self {
            steps: Steps(steps),
            pieces: Steps(MOST_PIECES),
            joins: Steps(steps),
        }
    }

    fn all(&self) -> [usize; 3] {
        [self.steps.0, self.pieces.0, self.joins.0]
    }

    /// Takes nothing, and says no, when there is less than that.
    fn take(&mut self, took: [usize; 3]) -> bool {
        let is_enough = self
            .all()
            .iter()
            .zip(took)
            .all(|(left, took)| *left >= took);
        if is_enough {
            self.steps.0 -= took[0];
            self.pieces.0 -= took[1];
            self.joins.0 -= took[2];
        }
        is_enough
    }
}

/// Why the parts are not all compared.
enum Stop {
    NoWorkLeft,
    NotWanted,
}

struct Search<'a> {
    model: &'a Model,
    shown: &'a [Shown],
    checking: &'a Checking<'a>,
    known: &'a mut Known,
    /// The number of each part that is shown, and where its faces are.
    parts: Vec<(u64, Arc<Around>)>,
    /// The faces of those that had to be looked at.
    placed: Vec<Option<Placed>>,
    left: Left,
    /// With the two parts, by their ranks among those that are shown.
    found: Vec<([usize; 2], Shared)>,
}

impl Search<'_> {
    /// Compares each part with itself, and with those near it. `order` has their ranks.
    fn all(&mut self, order: &[usize]) -> Result<(), Stop> {
        let around: Vec<Around> = order.iter().map(|&at| *self.parts[at].1).collect();
        let tree = Tree::of(order.len(), |at| (around[at].extent, around[at].plain));
        let mut near = Vec::new();
        for (index, &one) in order.iter().enumerate() {
            // Another part is measured for itself in place of one that is as it.
            if self.shown[one].first == self.shown[one].part {
                self.compare([one; 2])?;
            }
            let Around { extent, plain } = around[index];
            let extent = extent.and_near_ways();
            let steps = &mut self.left.steps;
            let found = tree.near((extent, plain), index, steps, &mut near);
            found.ok_or(Stop::NoWorkLeft)?;
            for &first in &near {
                self.left.steps.take(LEAF).ok_or(Stop::NoWorkLeft)?;
                for at in after(index, first, order.len()) {
                    let is_same = around[at].plain == plain && plain != PICTURED;
                    if !is_same && around[at].extent.meets(&extent) {
                        let other = order[at];
                        self.compare([one.min(other), one.max(other)])?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Two parts, the first one of the model first, or a part twice.
    fn compare(&mut self, pair: [usize; 2]) -> Result<(), Stop> {
        let mut parts = pair.map(|at| self.parts[at].0);
        if pair[0] == pair[1] {
            parts[1] = ITSELF;
        }
        let of_two = Pair {
            parts,
            pieces: [0; 2],
        };
        if let Some(known) = self.known.pair(&of_two)
            && self.left.take(known.took)
        {
            let shared = known.shared.iter().map(|shared| (pair, *shared));
            self.found.extend(shared);
            return Ok(());
        }
        self.checking.go_on().ok_or(Stop::NotWanted)?;
        for at in pair {
            if self.placed[at].is_none() {
                self.placed[at] = Some(Placed::of(self.model, &self.shown[at]));
            }
        }
        let [Some(one), Some(other)] = pair.map(|at| self.placed[at].as_ref()) else {
            return Ok(());
        };
        self.known.looks_at_two();
        let before = self.left.all();
        let mut pieces = Vec::new();
        let compared = match pair[0] == pair[1] {
            true => one.with_itself(&mut self.left, &mut pieces),
            false => one.with(other, &mut self.left, &mut pieces),
        };
        let groups = [&*one.groups, &*other.groups];
        let (shared, is_whole) = shared(pieces, groups, &mut self.left.joins);
        self.found
            .extend(shared.iter().map(|shared| (pair, *shared)));
        compared.ok_or(Stop::NoWorkLeft)?;
        let after = self.left.all();
        // What was not counted to its end may be, in another model. Without one after this, nobody asks for it again.
        if is_whole && self.checking.keeps() {
            let found = OfTwo {
                took: [0, 1, 2].map(|at| before[at] - after[at]),
                shared: shared.into(),
            };
            self.known.keep(of_two, |kept| *kept = found);
        }
        Ok(())
    }
}

/// What the groups of two parts share, from the places that both cover, and whether all of it was counted.
fn shared(mut pieces: Vec<Piece>, groups: [&[Group]; 2], joins: &mut Steps) -> (Vec<Shared>, bool) {
    pieces.sort_unstable_by_key(|piece| (piece.groups, piece.ranks));
    let mut all_whole = true;
    let mut found = Vec::new();
    for pieces in pieces.chunk_by(|a, b| a.groups == b.groups) {
        let [one, other] = [0, 1].map(|side| &groups[side][pieces[0].groups[side] as usize]);
        let (area, is_whole) = together(pieces, one.tolerance.max(other.tolerance), joins);
        all_whole &= is_whole;
        if area < SMALLEST || area < FEW * one.area.min(other.area) {
            continue;
        }
        let largest = pieces
            .iter()
            .reduce(|a, b| if b.area > a.area { b } else { a });
        found.push(Shared {
            materials: [one.material, other.material],
            area,
            at: largest.map_or(DVec3::ZERO, |piece| middle(&piece.corners)),
            is_whole,
        });
    }
    (found, all_whole)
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

/// What the comparing of a mesh reads of the materials of its surfaces, beside which ones they are.
fn looks(model: &Model, mesh: usize) -> Vec<[bool; 2]> {
    let materials = model.meshes[mesh].surfaces.iter().map(|it| it.material);
    let looks =
        materials.map(|material| [is_plain(model, material), is_seen_through(model, material)]);
    looks.collect()
}

fn is_seen_through(model: &Model, material: Option<usize>) -> bool {
    material.is_some_and(|material| is_clear(&model.materials[material]))
}

/// The faces of one material in one part.
struct Group {
    material: Option<usize>,
    /// The one of its material when that one is plain, or [`PICTURED`].
    plain: u32,
    is_clear: bool,
    area: f64,
    /// How near a plane has to be to be the same.
    tolerance: f64,
}

impl Group {
    /// Whether one is seen to be over the other.
    fn shows_with(&self, other: &Self) -> bool {
        let is_same = self.plain == other.plain && self.plain != PICTURED;
        !is_same && !(self.is_clear && other.is_clear)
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

/// The box that faces are put in order by.
#[derive(Clone, Copy)]
struct Frame {
    low: Vec3,
    high: Vec3,
}

impl Frame {
    const NOTHING: Self = Self {
        low: Vec3::INFINITY,
        high: Vec3::NEG_INFINITY,
    };

    fn and(&self, other: &Self) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    /// Of a place, in 48 bits: those that are near have near ones.
    fn place(&self, at: Vec3) -> u64 {
        self.scaled(at - self.low)
    }

    fn scaled(&self, from_low: Vec3) -> u64 {
        let scale = 65_535.0 / (self.high - self.low).max_element().max(f32::MIN_POSITIVE);
        let place = (from_low * scale).to_array().map(|v| v as u64);
        let mut key = 0;
        for bit in (0..16).rev() {
            for v in place {
                key = key << 1 | (v >> bit & 1);
            }
        }
        key
    }

    /// Those that look the same way follow each other, and among them those that are near.
    fn of_face(&self, face: &Face) -> u64 {
        // 0 is in the middle of a step: most faces look along an axis.
        let front = (face.front + Vec3::ONE) * 15.0;
        let front = front.to_array().map(|v| v.round() as u64);
        let front = front.into_iter().fold(0_u64, |key, v| key << 5 | v);
        let [a, b, c] = face.corners.map(|corner| corner - self.low);
        front << 48 | self.scaled((a + b + c) / 3.0)
    }
}

/// The faces of a part where it stands, in order, with boxes around them.
struct Placed {
    faces: Vec<Face>,
    /// The place of each in the part.
    ranks: Vec<u32>,
    groups: Vec<Group>,
    frame: Frame,
    tree: Tree,
}

/// The order of two faces: by the frame, then the first part first, then as they are in the part.
type Rank = (u64, u32, u32);

/// A face to be compared.
struct One<'a> {
    face: &'a Face,
    group: &'a Group,
    extent: Extent,
    rank: Rank,
}

impl Placed {
    fn of(model: &Model, shown: &Shown) -> Self {
        let (faces, groups) = faces(model, shown);
        let corners = || faces.iter().flat_map(|face| face.corners);
        let frame = Frame {
            low: corners().fold(Vec3::INFINITY, Vec3::min),
            high: corners().fold(Vec3::NEG_INFINITY, Vec3::max),
        };
        let keys = (0..)
            .zip(&faces)
            .map(|(at, face)| (frame.of_face(face), at));
        let mut order: Vec<(u64, u32)> = keys.collect();
        order.sort_unstable();
        let faces: Vec<Face> = order.iter().map(|&(_, at)| faces[at as usize]).collect();
        let thing = |index: usize| {
            let face: &Face = &faces[index];
            let group: &Group = &groups[face.group as usize];
            (face.extent(group.tolerance), group.plain)
        };
        let tree = Tree::of(faces.len(), thing);
        Self {
            faces,
            ranks: order.into_iter().map(|(_, at)| at).collect(),
            groups,
            frame,
            tree,
        }
    }

    fn one(&self, index: usize, rank: impl Fn(&Face) -> Rank) -> One<'_> {
        let face = &self.faces[index];
        let group = &self.groups[face.group as usize];
        One {
            face,
            group,
            extent: face.extent(group.tolerance),
            rank: rank(face),
        }
    }

    /// What each two of its faces cover together. None when not all of them were looked at.
    fn with_itself(&self, left: &mut Left, pieces: &mut Vec<Piece>) -> Option<()> {
        // They are in their order.
        let one = |index: usize| self.one(index, |_| (0, 0, index as u32));
        let mut near = Vec::new();
        for index in 0..self.faces.len() {
            let here = one(index);
            let thing = (here.extent.and_near_ways(), here.group.plain);
            self.tree.near(thing, index, &mut left.steps, &mut near)?;
            for &first in &near {
                left.steps.take(LEAF)?;
                for at in after(index, first, self.faces.len()) {
                    if let Some(mut piece) = both(&here, &one(at), left)? {
                        piece.groups.sort_unstable();
                        pieces.push(piece);
                    }
                }
            }
        }
        Some(())
    }

    /// What each face covers with one of another part. None when not all of them were looked at.
    fn with(&self, other: &Self, left: &mut Left, pieces: &mut Vec<Piece>) -> Option<()> {
        let mut next = vec![[1_usize; 2]];
        while let Some([one, two]) = next.pop() {
            left.steps.take(1)?;
            let (here, there) = (&self.tree.nodes[one], &other.tree.nodes[two]);
            let is_same = here.1 == there.1 && here.1 != PICTURED;
            if is_same || !here.0.and_near_ways().meets(&there.0) {
                continue;
            }
            match [one >= self.tree.leaves, two >= other.tree.leaves] {
                [true, true] => {
                    let nodes = [one - self.tree.leaves, two - other.tree.leaves];
                    self.with_few(other, nodes.map(|node| node * LEAF), left, pieces)?;
                }
                // The larger box is opened, or the only one that can be.
                [false, is_last] if is_last || here.0.size() >= there.0.size() => {
                    next.extend([[2 * one + 1, two], [2 * one, two]]);
                }
                _ => next.extend([[one, 2 * two + 1], [one, 2 * two]]),
            }
        }
        Some(())
    }

    /// The same for the faces of two small boxes, that begin at `firsts`.
    fn with_few(
        &self,
        other: &Self,
        firsts: [usize; 2],
        left: &mut Left,
        pieces: &mut Vec<Piece>,
    ) -> Option<()> {
        let frame = self.frame.and(&other.frame);
        let few = |first: usize, of: &Self| first..(first + LEAF).min(of.faces.len());
        let around = &other.tree.nodes[other.tree.leaves + firsts[1] / LEAF].0;
        for index in few(firsts[0], self) {
            left.steps.take(1)?;
            let here = self.one(index, |face| (frame.of_face(face), 0, self.ranks[index]));
            if !here.extent.and_near_ways().meets(around) {
                continue;
            }
            left.steps.take(LEAF)?;
            for at in few(firsts[1], other) {
                let there = other.one(at, |face| (frame.of_face(face), 1, other.ranks[at]));
                let is_first = here.rank <= there.rank;
                let found = match is_first {
                    true => both(&here, &there, left)?,
                    false => both(&there, &here, left)?,
                };
                if let Some(mut piece) = found {
                    if !is_first {
                        piece.groups.swap(0, 1);
                    }
                    pieces.push(piece);
                }
            }
        }
        Some(())
    }
}

/// The faces of a part where it stands, in its order, and what they are of.
fn faces(model: &Model, shown: &Shown) -> (Vec<Face>, Vec<Group>) {
    let mut faces = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    let mut known: HashMap<Option<usize>, u32> = HashMap::new();
    let Some(bounds) = model.part_bounds(shown.part) else {
        return (faces, groups);
    };
    let part = &model.parts[shown.part];
    let reach = bounds
        .min
        .abs()
        .max(bounds.max.abs())
        .max(part.pivot().abs());
    let tolerance = SAME_PLANE.max(ROUNDED * f64::from(reach.max_element()));
    let is_mirrored = part.is_mirrored();
    for surface in &model.meshes[shown.mesh].surfaces {
        let material = surface.material;
        let group = *known.entry(material).or_insert_with(|| {
            groups.push(Group {
                material,
                plain: match is_plain(model, material) {
                    true => material.map_or(0, |material| material as u32 + 1),
                    false => PICTURED,
                },
                is_clear: is_seen_through(model, material),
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
    (faces, groups)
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

    /// The square of the way across the place, whatever the ways.
    fn size(&self) -> f32 {
        (self.high[0] - self.low[0]).length_squared()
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
    /// Those of the faces in their parts, the first one of the model first.
    groups: [u32; 2],
    /// Of the two faces, the first one first.
    ranks: [Rank; 2],
    corners: Vec<DVec3>,
    front: DVec3,
    area: f64,
}

/// What two faces cover together, `one` being before `other` in the order. None when there is no work left.
fn both(one: &One, other: &One, left: &mut Left) -> Option<Option<Piece>> {
    if !one.group.shows_with(other.group)
        || !other.extent.meets(&one.extent.and_near_ways())
        || one.face.front.distance(other.face.front) > SAME_WAY
    {
        return Some(None);
    }
    left.steps.take(BESIDE)?;
    let tolerance = one.group.tolerance.max(other.group.tolerance);
    let faces = [one, other].map(|it| it.face.corners.map(|at| at.as_dvec3()));
    let front = other.face.front.as_dvec3();
    if are_beside(&faces[0], &faces[1], front, tolerance) {
        return Some(None);
    }
    left.steps.take(CUT)?;
    let corners = covered(&faces[0], &faces[1], front);
    let area = area(&corners);
    // Whole: two planes that only cross are near each other somewhere.
    if area <= 0.0 || !are_in_plane(&corners, faces[1][0], front, tolerance) {
        return Some(None);
    }
    left.pieces.take(1)?;
    Some(Some(Piece {
        groups: [one.face.group, other.face.group],
        ranks: [one.rank, other.rank],
        corners,
        front,
        area,
    }))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checking::KnownMeshes;
    use crate::known_parts::KnownParts;
    use crate::known_parts::yard::{numbers, row};

    /// What is known takes what it took: the bound is met at the same place, whatever is known.
    #[test]
    fn a_model_is_compared_as_far_as_it_would_be_with_nothing_known() {
        let model = row(6);
        let numbers = numbers(&model);
        let checking = Checking {
            known: &KnownMeshes::default(),
            parts: &KnownParts::default(),
            numbers: &numbers,
            still_wanted: &|| true,
        };
        let within = |known: &mut Known, steps: usize, pieces: usize| {
            known.begin();
            let left = |_| Left {
                steps: Steps(steps),
                pieces: Steps(pieces),
                joins: Steps(steps),
            };
            let found = look(&model, &checking, known, left).and_then(Result::ok);
            let found = found.expect("it is looked at").into_iter();
            let said = |it: Conflict| {
                let at = it.at.to_array().map(f64::to_bits);
                (it.sides, it.area.to_bits(), at, it.is_cut)
            };
            found.map(said).collect::<Vec<_>>()
        };
        let whole = within(&mut Known::default(), usize::MAX, usize::MAX);
        assert_eq!(whole.len(), 5, "{whole:?}");
        let mut cut = 0;
        for steps in (0..6_000).step_by(37) {
            let mut known = Known::default();
            assert_eq!(within(&mut known, usize::MAX, usize::MAX), whole);
            let nothing_known = within(&mut Known::default(), steps, usize::MAX);
            assert_eq!(
                within(&mut known, steps, usize::MAX),
                nothing_known,
                "{steps}"
            );
            cut += usize::from(nothing_known != whole);
        }
        assert!(cut > 0, "it was never short");
        for pieces in 0..12 {
            let mut known = Known::default();
            within(&mut known, usize::MAX, usize::MAX);
            let nothing_known = within(&mut Known::default(), usize::MAX, pieces);
            assert_eq!(
                within(&mut known, usize::MAX, pieces),
                nothing_known,
                "{pieces}"
            );
        }
    }
}
