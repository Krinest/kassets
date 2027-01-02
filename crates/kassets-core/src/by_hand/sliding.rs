//! Where a piece rests while a pointer drags it: on what looks up under its middle, a slab, the lid of
//! another one, or the ground.
//!
//! What was taken of the piece stays under the pointer. So the line of the pointer is moved by the way
//! from there to the middle of the foot of the piece where it rests: where that line lands is where
//! the foot goes, and the first pixel moves nothing aside.
//!
//! One that is sunk in something, a post in the ground, goes as deep in what it goes on: what rests is then
//! the middle of the piece where it comes out, and not its foot.
//!
//! A line that meets a side, or lands before one that is nearer than the piece reaches, puts the piece
//! against that side: its way is the same from the floor to the side, and none of it goes in.
//!
//! The meshes have [trees](Trees) of boxes, once for a model; a [gesture](Slide) has one of the parts
//! around its piece. A line then looks at some hundreds of boxes, however large the model is.

use std::cmp::Ordering;
use std::sync::Arc;

use glam::{DMat3, DMat4, DVec3, Mat4, Vec3};

use super::Piece;
use super::carrying::{LET, Load};
use super::ground::Ground;
use super::standing::{Placer, Puts};
use super::writing::to_millimetre;
use crate::Model;
use crate::apart::{Cut, Node, RAYS, Work, build, crosses, meets};
use crate::meets::{triangle, way_through};
use crate::zones;

/// The sine of 10 degrees: a line that is nearer to the ground than that goes too far for a pixel.
const LOW: f64 = 0.173_648_177_666_930_33;

/// The least that a face looks up to hold a piece: the cosine of 60 degrees.
pub(super) const LOOKS_UP: f64 = 0.5;

/// How far before a wall, in metres, a piece goes down along it when there is no room for it there.
const BEFORE: f64 = 1e-3;

/// How much nearer than the piece something is before it, in metres.
const NEARER: f64 = 1e-4;

/// How far under a steep side, in metres, a piece goes on down.
const UNDER: f64 = 1e-4;

/// What is added around the box of a part, a share of how far it reaches: it is rounded.
const ROUNDED: f32 = 1e-5;

/// See [`zones::meets`].
const SLACK: f64 = 1e-9;

/// The most that is looked at, boxes and triangles, to stand a piece against the shape of what is under the
/// pointer, for one move of it, whatever is tried in that move: past that, it stands against the face.
const TOUCHES: usize = 20_000;

/// Less than this, in metres, between the face and the shape is the rounding of what is flat: the piece
/// stays where the face puts it.
const FLAT: f64 = 1e-6;

/// A tree of boxes around the triangles of each mesh of a model, in the space of the mesh: the parts
/// that share one share its tree. And one of the parts, where the model has them.
pub struct Trees {
    model: Arc<Model>,
    meshes: Vec<Tree>,
    parts: Around,
}

/// Parts that show something, in a tree.
struct Around {
    parts: Vec<(usize, Placed)>,
    /// Around them, by their places in that list.
    boxes: Boxes,
}

struct Tree {
    /// The rank of the first triangle of each surface.
    firsts: Vec<usize>,
    boxes: Boxes,
}

/// Boxes inside each other, around things that are known by their numbers.
struct Boxes {
    order: Vec<u32>,
    nodes: Vec<Node>,
}

/// Where a line starts, and its way.
type Line = (DVec3, DVec3);

/// The nearest that a line meets, so far.
struct Nearest<T> {
    /// In lengths of the way of the line.
    far: f64,
    met: Option<T>,
    /// The boxes and the triangles that were looked at.
    looks: usize,
}

impl<T> Nearest<T> {
    fn within(far: f64) -> Self {
        Self {
            far,
            met: None,
            looks: 0,
        }
    }
}

impl Boxes {
    fn around(count: usize, bounds: &dyn Fn(u32) -> [Vec3; 2]) -> Self {
        let mut boxes = Self {
            order: (0..count as u32).collect(),
            nodes: Vec::new(),
        };
        if count > 0 {
            // It has no end: nothing cuts it.
            let mut work = Work::endless();
            let _ = build(&mut boxes.nodes, &mut boxes.order, 0, bounds, &mut work);
        }
        boxes
    }

    /// Shows to `see` the things whose boxes a line goes through before the nearest that it met, the
    /// nearer boxes first.
    fn walk<T>(
        &self,
        (from, along): Line,
        nearest: &mut Nearest<T>,
        see: &mut dyn FnMut(u32, &mut Nearest<T>),
    ) {
        let enters = |node: u32| {
            Some((
                meets(self.nodes[node as usize].bounds(), from, along)?,
                node,
            ))
        };
        if self.nodes.is_empty() {
            return;
        }
        let mut next: Vec<(f64, u32)> = enters(0).into_iter().collect();
        while let Some((far, node)) = next.pop() {
            nearest.looks += 1;
            if far > nearest.far {
                continue;
            }
            let node = &self.nodes[node as usize];
            if let Some(inside) = node.inside {
                let mut inside = inside.map(enters);
                // The nearer one last, to be looked at first.
                if inside[0].partial_cmp(&inside[1]) == Some(Ordering::Less) {
                    inside.reverse();
                }
                next.extend(inside.into_iter().flatten());
                continue;
            }
            for &item in &self.order[node.items[0] as usize..node.items[1] as usize] {
                nearest.looks += 1;
                see(item, nearest);
            }
        }
    }

    /// How far the points of all the things go along a way: `reach` says it of one of them.
    fn reach(&self, way: DVec3, reach: impl Fn(u32) -> f64) -> f64 {
        let of_box = |node: u32| {
            let [min, max] = self.nodes[node as usize].bounds().map(|it| it.as_dvec3());
            (way * min).max(way * max).element_sum()
        };
        let mut farthest = f64::NEG_INFINITY;
        let mut next: Vec<u32> = if self.nodes.is_empty() {
            vec![]
        } else {
            vec![0]
        };
        while let Some(at) = next.pop() {
            if of_box(at) <= farthest {
                continue;
            }
            let node = &self.nodes[at as usize];
            if let Some([one, other]) = node.inside {
                next.extend(match of_box(one) < of_box(other) {
                    true => [one, other],
                    false => [other, one],
                });
                continue;
            }
            let items = &self.order[node.items[0] as usize..node.items[1] as usize];
            farthest = items
                .iter()
                .map(|&item| reach(item))
                .fold(farthest, f64::max);
        }
        farthest
    }
}

impl Trees {
    /// It takes a second for two million triangles that are all different: away from the window.
    pub fn new(model: Arc<Model>) -> Self {
        let mut meshes = Vec::with_capacity(model.meshes.len());
        for (mesh, of) in model.meshes.iter().enumerate() {
            let mut firsts = Vec::with_capacity(of.surfaces.len());
            let mut count = 0;
            for surface in &of.surfaces {
                firsts.push(count);
                count += surface.triangles.len();
            }
            let bounds = |face: u32| {
                let [a, b, c] = corners(&model, mesh, &firsts, face);
                [a.min(b).min(c), a.max(b).max(c)]
            };
            let boxes = Boxes::around(count, &bounds);
            meshes.push(Tree { firsts, boxes });
        }
        let parts = model.parts.iter().enumerate();
        let parts = parts.map(|(part, it)| (part, it.world));
        let parts = Around::new(&model, &meshes, parts);
        Self {
            model,
            meshes,
            parts,
        }
    }

    pub(super) fn model(&self) -> &Arc<Model> {
        &self.model
    }

    /// The boxes around the triangles of a mesh, the one around them all first. None without a triangle.
    pub(super) fn nodes(&self, mesh: usize) -> &[Node] {
        &self.meshes[mesh].boxes.nodes
    }

    /// The triangles of a mesh that are in one of its boxes, by their ranks.
    pub(super) fn faces(&self, mesh: usize, node: &Node) -> &[u32] {
        &self.meshes[mesh].boxes.order[node.items[0] as usize..node.items[1] as usize]
    }

    /// Where all is once `puts` are on the model. It goes through every part: once for a gesture, for all
    /// that starts with it.
    pub fn worlds(&self, puts: &Puts) -> Option<Worlds> {
        let model = &self.model;
        let mut worlds: Vec<Mat4> = model.parts.iter().map(|part| part.world).collect();
        let made = worlds.iter().enumerate();
        let made = made.filter_map(|(part, world)| Placed::of(model, part, *world));
        let down = |lowest: f64, part: Placed| lowest.max(self.reach(&part, DVec3::NEG_Y));
        let mut lowest = made.fold(f64::NEG_INFINITY, down);
        for put in &puts.moved {
            *worlds.get_mut(put.part)? = put.world;
            let now = Placed::of(model, put.part, put.world);
            lowest = now.into_iter().fold(lowest, down);
        }
        Some(Worlds {
            all: worlds,
            ground: -lowest,
            gone: puts.gone.clone(),
        })
    }

    /// The ground of the model where `worlds` have all with these pieces.
    pub(super) fn ground(&self, placer: &Placer, pieces: &[Piece], worlds: &Worlds) -> Ground {
        let foot = |part: usize, world: Mat4| {
            let placed = Placed::of(&self.model, part, world)?;
            Some(-self.reach(&placed, DVec3::NEG_Y))
        };
        let there = (&worlds.all[..], &worlds.gone[..]);
        Ground::under(&self.model, placer, pieces, there, &foot)
    }

    /// The corners of a triangle of a mesh, by its rank.
    pub(super) fn corners(&self, mesh: usize, face: u32) -> [DVec3; 3] {
        let firsts = &self.meshes[mesh].firsts;
        corners(&self.model, mesh, firsts, face).map(|it| it.as_dvec3())
    }

    /// Finds the first triangle of a part that a line meets, when it is before what was met already.
    fn look(&self, part: &Placed, (from, along): Line, nearest: &mut Nearest<u32>) {
        let line = (
            part.back.transform_point3(from),
            part.back.transform_vector3(along),
        );
        let boxes = &self.meshes[part.mesh].boxes;
        boxes.walk(line, nearest, &mut |face, nearest| {
            let far = zones::meets(self.corners(part.mesh, face), line, SLACK);
            if let Some(far) = far.filter(|far| *far < nearest.far) {
                (nearest.far, nearest.met) = (far, Some(face));
            }
        });
    }

    /// Whether a point is inside a part: each of three ways from there leaves its shape more times than it
    /// enters it. A shape that is open lets one of them out.
    pub(super) fn is_inside(
        &self,
        part: &Placed,
        point: DVec3,
        work: &mut Work,
    ) -> Result<bool, Cut> {
        let from = part.back.transform_point3(point);
        for along in RAYS {
            if self.leaves(part.mesh, (from, along), work)? == 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// How many times more a line leaves a mesh than it enters it. Both are told apart, as two shapes of one
    /// mesh may go into each other: a way out of what is in both crosses two sides.
    fn leaves(&self, mesh: usize, (from, along): Line, work: &mut Work) -> Result<i32, Cut> {
        let nodes = self.nodes(mesh);
        let mut times = 0;
        let mut next: Vec<u32> = if nodes.is_empty() { vec![] } else { vec![0] };
        while let Some(node) = next.pop() {
            work.look()?;
            let node = &nodes[node as usize];
            if meets(node.bounds(), from, along).is_none() {
                continue;
            }
            if let Some(inside) = node.inside {
                next.extend(inside);
                continue;
            }
            for &face in self.faces(mesh, node) {
                work.look()?;
                let [a, b, c] = self.corners(mesh, face);
                if crosses([a, b, c], from, along) {
                    let is_out = (b - a).cross(c - a).dot(along) > 0.0;
                    times += if is_out { 1 } else { -1 };
                }
            }
        }
        Ok(times)
    }

    /// How far a part goes along a way.
    pub(super) fn reach(&self, part: &Placed, way: DVec3) -> f64 {
        let own = part.world.transpose().transform_vector3(way);
        let of_face = |face: u32| {
            let corners = self.corners(part.mesh, face);
            corners
                .map(|it| it.dot(own))
                .into_iter()
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let reach = self.meshes[part.mesh].boxes.reach(own, of_face);
        reach + part.world.w_axis.truncate().dot(way)
    }

    /// The box around some parts. None when they show nothing.
    pub(super) fn around(&self, parts: &[Placed]) -> Option<[DVec3; 2]> {
        let reach = |way: DVec3| {
            let all = parts.iter().map(|part| self.reach(part, way));
            all.fold(f64::NEG_INFINITY, f64::max)
        };
        let max = DVec3::new(reach(DVec3::X), reach(DVec3::Y), reach(DVec3::Z));
        let min = -DVec3::new(reach(-DVec3::X), reach(-DVec3::Y), reach(-DVec3::Z));
        (min.is_finite() && max.is_finite()).then_some([min, max])
    }
}

/// Where all the parts of a model are once some places are on it: see [`Trees::worlds`].
pub struct Worlds {
    pub(super) all: Vec<Mat4>,
    /// The height where the ground is drawn: the lowest point of the model as it was made and as it is now.
    /// A piece rests on [another one](Ground).
    pub(super) ground: f64,
    /// The parts that are not there any more, in their order.
    pub(super) gone: Vec<usize>,
}

impl Around {
    fn new(model: &Model, meshes: &[Tree], parts: impl Iterator<Item = (usize, Mat4)>) -> Self {
        let parts = parts.filter_map(|(part, world)| Some((part, Placed::of(model, part, world)?)));
        let parts: Vec<(usize, Placed)> = parts.collect();
        let boxes = Boxes::around(parts.len(), &|at: u32| parts[at as usize].1.bounds(meshes));
        Self { parts, boxes }
    }

    /// Finds the first of them that a line meets, among those that `is_there`, when it is before what was
    /// met already.
    fn look(
        &self,
        trees: &Trees,
        line: Line,
        nearest: &mut Nearest<usize>,
        is_there: &dyn Fn(usize) -> bool,
    ) {
        self.boxes.walk(line, nearest, &mut |at, nearest| {
            let (part, placed) = &self.parts[at as usize];
            if !is_there(*part) {
                return;
            }
            // As near as what was met too: a zone is over the part that it is of, which comes first.
            let mut own = Nearest::within(nearest.far.next_up());
            trees.look(placed, line, &mut own);
            nearest.looks += own.looks;
            let is_first = own.far < nearest.far || nearest.met.is_none_or(|met| *part < met);
            if own.met.is_some() && is_first {
                (nearest.far, nearest.met) = (own.far, Some(*part));
            }
        });
    }
}

/// What a pointer may be on: the parts of a model where some places have them. Those that no place moves
/// are found by the tree of the model, which is there already. It is made again when the others go
/// elsewhere, and only goes through these.
pub struct Under {
    trees: Arc<Trees>,
    puts: Arc<Puts>,
    moved: Around,
}

impl Under {
    pub fn new(trees: Arc<Trees>, puts: Arc<Puts>) -> Self {
        let moved = puts.moved.iter().map(|put| (put.part, put.world));
        let moved = moved.filter(|(part, _)| puts.gone.binary_search(part).is_err());
        let moved = Around::new(&trees.model, &trees.meshes, moved);
        Self { trees, puts, moved }
    }

    /// Whether it is of these trees, with these places.
    pub fn is_of(&self, trees: &Arc<Trees>, puts: &Puts) -> bool {
        Arc::ptr_eq(&self.trees, trees) && *self.puts == *puts
    }

    /// The first part that a line meets, among those that `is_seen` says are seen.
    pub fn first(&self, line: (Vec3, Vec3), is_seen: impl Fn(usize) -> bool) -> Option<usize> {
        self.nearest(line, is_seen).met
    }

    /// The same, with how far along the line it is, in lengths of its way.
    pub fn met(&self, line: (Vec3, Vec3), is_seen: impl Fn(usize) -> bool) -> Option<(usize, f64)> {
        let nearest = self.nearest(line, is_seen);
        nearest.met.map(|part| (part, nearest.far))
    }

    fn nearest(&self, line: (Vec3, Vec3), is_seen: impl Fn(usize) -> bool) -> Nearest<usize> {
        let line = (line.0.as_dvec3(), line.1.as_dvec3());
        let Puts { moved, gone } = &*self.puts;
        let is_moved = |part: usize| moved.binary_search_by_key(&part, |put| put.part).is_ok();
        let stays = |part: usize| !is_moved(part) && gone.binary_search(&part).is_err();
        let mut nearest = Nearest::within(f64::INFINITY);
        let is_there = |part: usize| stays(part) && is_seen(part);
        (self.trees.parts).look(&self.trees, line, &mut nearest, &is_there);
        (self.moved).look(&self.trees, line, &mut nearest, &is_seen);
        nearest
    }
}

fn corners(model: &Model, mesh: usize, firsts: &[usize], face: u32) -> [Vec3; 3] {
    let face = face as usize;
    let surface = firsts.partition_point(|first| *first <= face) - 1;
    let of = &model.meshes[mesh].surfaces[surface];
    of.triangles[face - firsts[surface]].map(|at| of.positions[at as usize])
}

/// A part that shows something, where it is.
pub(super) struct Placed {
    pub mesh: usize,
    pub world: DMat4,
    /// From the model to the space of the part.
    back: DMat4,
}

impl Placed {
    /// None for one that shows nothing, or that is flat.
    pub fn of(model: &Model, part: usize, world: Mat4) -> Option<Self> {
        let mesh = model.parts.get(part)?.mesh?;
        let world = world.as_dmat4();
        let back = world.inverse();
        back.is_finite().then_some(Self { mesh, world, back })
    }

    /// The box around it, which holds that of its mesh.
    fn bounds(&self, meshes: &[Tree]) -> [Vec3; 2] {
        let Some(root) = meshes[self.mesh].boxes.nodes.first() else {
            let at = self.world.w_axis.truncate().as_vec3();
            return [at, at];
        };
        box_in(&self.world, root.bounds())
    }
}

/// The box in the model around one of the space of a part.
pub(super) fn box_in(world: &DMat4, bounds: [Vec3; 2]) -> [Vec3; 2] {
    let [low, high] = bounds.map(|it| it.as_dvec3());
    let (middle, half) = ((low + high) / 2.0, (high - low) / 2.0);
    let middle = world.transform_point3(middle).as_vec3();
    let across = [world.x_axis, world.y_axis, world.z_axis];
    let [x, y, z] = across.map(|axis| axis.truncate().abs());
    let half = (x * half.x + y * half.y + z * half.z).as_vec3();
    let half = half + Vec3::splat((middle.abs() + half).max_element() * ROUNDED);
    [middle - half, middle + half]
}

/// From how far to how far one box goes along a way while it meets another one. None when it never does.
fn meets_along(one: [Vec3; 2], other: [Vec3; 2], way: DVec3) -> Option<[f64; 2]> {
    let [low, high] = one.map(|it| it.as_dvec3());
    let [other_low, other_high] = other.map(|it| it.as_dvec3());
    let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
    for axis in 0..3 {
        let (least, most) = (other_low[axis] - high[axis], other_high[axis] - low[axis]);
        if way[axis] == 0.0 {
            if least > 0.0 || most < 0.0 {
                return None;
            }
            continue;
        }
        let (a, b) = (least / way[axis], most / way[axis]);
        (from, to) = (from.max(a.min(b)), to.min(a.max(b)));
    }
    (from <= to).then_some([from, to])
}

/// A piece that a hand drags.
pub struct Slide {
    trees: Arc<Trees>,
    /// The parts that are there, without the piece and what goes with it.
    others: Vec<Placed>,
    /// Around them, by their places in that list.
    boxes: Boxes,
    /// Those that the line crossed before the piece when it was taken, and has not left since.
    before: Vec<usize>,
    /// The height of the ground.
    ground: f64,
    /// From what was taken of the piece to its foot, where it rests.
    shift: DVec3,
    /// The middle of the foot of its box when it was taken, and half the height of that box. When it stands on
    /// what goes with it, that box goes down to the foot of all that. When it is sunk, only what comes out counts.
    foot: DVec3,
    half: f64,
    /// How far under that foot the piece goes.
    depth: f64,
    /// The parts of the piece as it was taken: it is not turned meanwhile. What goes with it is not there.
    shape: Vec<Placed>,
    /// How far it goes on the ground from the middle of its foot, at most.
    round: f64,
    /// Where that foot is now.
    now: DVec3,
    /// The way on the ground out of the side that it was put against, when it was.
    against: Option<DVec3>,
    /// The others whose shape took more than [`TOUCHES`] to stand the piece against, or to stop it on its way:
    /// it stands against their faces, or stays, until it is let go, for its place not to flip between two from
    /// one move to the next.
    cut: Vec<usize>,
    /// What the text said, and from a way in the model to the same one there.
    at: [f64; 3],
    back: DMat3,
    /// What the last line looked at.
    #[cfg(test)]
    looks: std::cell::Cell<usize>,
}

/// What one move of the pointer may still look at, to stand the piece against a shape, and
/// [those that took more](Slide::cut).
struct Touches {
    work: Work,
    cut: Vec<usize>,
}

/// What a line meets of the others.
struct Met {
    /// Its place among them.
    other: usize,
    point: DVec3,
    /// The way that what is met there looks, seen from the side that the line comes from.
    normal: DVec3,
    /// How much it looks up, from 0 to 1: under 0, it looks down.
    up: f64,
}

impl Slide {
    /// Takes the piece of this key by the point where a line meets it: see `Request::ray` of the renderer.
    /// `placer` is of the model of the trees, and `worlds` are where all is with `pieces`: the piece is taken
    /// where they put it. `load` is what goes with it, when something does: it holds nothing up either. None
    /// for what is no piece that a hand can move, or shows nothing.
    pub fn new(
        trees: Arc<Trees>,
        placer: &Placer,
        (pieces, worlds): (&[Piece], &Worlds),
        key: &str,
        line: (Vec3, Vec3),
        load: Option<&Load>,
    ) -> Option<Self> {
        let (piece, at) = placer.at(key, pieces)?;
        let back = placer.way_back(piece)?;
        let model = trees.model.clone();
        let ground = trees.ground(placer, pieces, worlds).lowest;
        let Worlds { all, gone, .. } = worlds;

        // Neither the piece nor what it holds or carries, nor what is gone, holds anything up.
        let mut is_other = vec![true; all.len()];
        gone.iter().for_each(|&part| is_other[part] = false);
        let mut own = Vec::new();
        placer.each(piece, |part| {
            is_other[part] = false;
            own.extend(Placed::of(&model, part, all[part]));
        });
        for rider in load.into_iter().flat_map(Load::parts) {
            placer.each(rider, |part| is_other[part] = false);
        }
        let [min, max] = trees.around(&own)?;
        // What it stands on may go with it: the foot that rests is then that of the pile.
        let foot = load.and_then(Load::foot);
        let min = min.with_y(foot.map_or(min.y, |foot| foot.min(min.y)));
        let others = (0..all.len()).filter(|part| is_other[*part]);
        let others = others.filter_map(|part| Placed::of(&model, part, all[part]));
        let others: Vec<Placed> = others.collect();
        let bounds = |other: u32| others[other as usize].bounds(&trees.meshes);
        let boxes = Boxes::around(others.len(), &bounds);

        let middle = (min + max) / 2.0;
        let line = (line.0.as_dvec3(), line.1.as_dvec3().normalize_or_zero());
        let mut slide = Self {
            trees,
            others,
            boxes,
            before: Vec::new(),
            ground,
            shift: DVec3::ZERO,
            foot: middle.with_y(min.y),
            half: middle.y - min.y,
            depth: 0.0,
            shape: own,
            round: (max - min).with_y(0.0).length() / 2.0,
            now: middle,
            against: None,
            cut: Vec::new(),
            at,
            back,
            #[cfg(test)]
            looks: std::cell::Cell::default(),
        };
        // What it stands over, as a table over a stool, is no floor for it before it moves.
        let low = slide.foot + DVec3::Y * LET;
        slide.before = slide.around(low);
        let (mut rest, mut under) = slide.fall(low);
        let is_in = !std::mem::take(&mut slide.before).is_empty();
        let is_there = (rest.y - slide.foot.y).abs() <= LET;
        // The ground is as low as the lowest piece: one may be there and hold on to what is over its foot.
        if !is_there || under.is_none() {
            let sunk = match is_in && !is_there {
                true => slide.top_over(low, max.y),
                false => slide.slab_around([min, max]),
            };
            if let Some((top, other)) = sunk {
                (rest, under) = (top, Some(other));
                slide.depth = top.y - slide.foot.y;
                slide.half = ((max.y - top.y) / 2.0).max(LET);
                slide.foot = top;
            } else if !is_there {
                (rest, under) = slide.fall(middle);
            }
        }
        slide.now = rest;
        let far = slide.taken(&slide.shape, line);
        slide.shift = rest - (line.0 + line.1 * far);
        // Seen over what is before it, a piece is not put on that at once.
        let line = (line.0 + slide.shift, line.1);
        while let Some(met) = slide.meet(line, far - NEARER) {
            slide.before.push(met.other);
        }
        // But what it rests on holds it still.
        slide.before.retain(|other| Some(*other) != under);
        Some(slide)
    }

    /// How deep the piece is in what it was taken from, in metres: nothing when it stands on it.
    pub fn depth(&self) -> f64 {
        self.depth
    }

    /// Those of the others that a point is inside of.
    fn around(&self, point: DVec3) -> Vec<usize> {
        let mut work = Work::endless();
        let around = self.others.iter().enumerate();
        let around = around.filter(|(_, other)| {
            let is_in = self.trees.is_inside(other, point, &mut work);
            is_in.unwrap_or(false)
        });
        around.map(|(other, _)| other).collect()
    }

    /// The top of what a point is inside of, over it, and which of the others that is. A paving on the earth
    /// goes on from it. A wall does not, whose top is over `highest`.
    fn top_over(&self, mut from: DVec3, highest: f64) -> Option<(DVec3, usize)> {
        let mut top = None;
        while !self.around(from).is_empty() {
            let Some(met) = self.meet((from, DVec3::Y), f64::INFINITY) else {
                break;
            };
            if top.is_some() && met.point.y > highest {
                break;
            }
            from = met.point + DVec3::Y * UNDER;
            top = Some((met.point, met.other));
        }
        top
    }

    /// The top of what the box of the piece goes through, as a post does that is longer than its slab is thick,
    /// and which of the others that is. It is around the whole piece: a stool under a table, or a beam in
    /// a lamp, is not.
    fn slab_around(&self, [min, max]: [DVec3; 2]) -> Option<(DVec3, usize)> {
        let (top, other) = self.fall(self.foot.with_y(max.y));
        let other = other?;
        let around = self.others[other].bounds(&self.trees.meshes);
        let [low, high] = around.map(|it| it.as_dvec3());
        let is_around = |axis: usize| low[axis] <= min[axis] && high[axis] >= max[axis];
        let is_sunk = top.y > self.foot.y + LET && is_around(0) && is_around(2);
        is_sunk.then_some((top, other))
    }

    /// How far along a line the piece was taken: where they meet, or else where they are the nearest.
    fn taken(&self, own: &[Placed], line: Line) -> f64 {
        let mut nearest = Nearest::within(f64::INFINITY);
        for part in own {
            self.trees.look(part, line, &mut nearest);
        }
        match nearest.met {
            Some(_) => nearest.far,
            None => (self.foot - line.0).dot(line.1).max(0.0),
        }
    }

    /// Where the pivot of the piece is once the pointer is on this line, as `at` says it in the text: to
    /// the millimetre.
    pub fn follow(&mut self, (from, along): (Vec3, Vec3)) -> [f64; 3] {
        #[cfg(test)]
        {
            self.looks.set(0);
        }
        let along = along.as_dvec3().normalize_or_zero();
        let line = (from.as_dvec3() + self.shift, along);
        let mut before = std::mem::take(&mut self.before);
        before.retain(|other| {
            let mut nearest = Nearest::within(f64::INFINITY);
            self.trees.look(&self.others[*other], line, &mut nearest);
            nearest.met.is_some()
        });
        self.before = before;
        let mut touches = Touches {
            work: Work::of(TOUCHES),
            cut: std::mem::take(&mut self.cut),
        };
        let was = self.now;
        (self.now, self.against) = match along.y > -LOW {
            true => (self.aside(line), None),
            false => self.land(line, &mut touches),
        };
        if let Some((at, out)) = self.short_of_before(was, &mut touches) {
            (self.now, self.against) = (at, Some(out));
        }
        self.cut = touches.cut;
        let by = self.back * (self.now - self.foot);
        to_millimetre((DVec3::from_array(self.at) + by).to_array())
    }

    /// Whether the piece would go into the side that the last line put it against, once at `at`: a place that
    /// lines it up with something else.
    pub fn goes_into(&self, at: [f64; 3]) -> bool {
        let Some(out) = self.against else {
            return false;
        };
        let by = self.back.inverse() * (DVec3::from_array(at) - DVec3::from_array(self.at));
        // The place that the text says is rounded to the millimetre.
        (self.foot + by - self.now).dot(out) < -LET
    }

    /// The same place, at the height where the piece rests there: once it is lined up, its middle may be past
    /// the edge of what held it.
    pub fn settle(&self, at: [f64; 3]) -> [f64; 3] {
        let at = DVec3::from_array(at);
        let foot = self.foot + self.back.inverse() * (at - DVec3::from_array(self.at));
        let (rest, _) = self.fall(foot + DVec3::Y * self.half);
        to_millimetre((at + self.back * (rest - foot)).to_array())
    }

    /// Where a line that goes down lands, and the way out of the side that the piece is then against.
    fn land(&self, line: Line, touches: &mut Touches) -> (DVec3, Option<DVec3>) {
        let (from, along) = line;
        let to_ground = ((self.ground - from.y) / along.y).max(0.0);
        let rest = match self.meet(line, to_ground) {
            None => (from + along * to_ground).with_y(self.ground),
            Some(met) if met.up >= LOOKS_UP => met.point,
            Some(met) => {
                // A side that looks away is seen over what it is of: the piece would go behind that. It comes
                // along the way out of that side mirrored in the plane of the view instead, which is that way
                // where the side is seen edge on: nothing jumps where a side turns away.
                let ahead = along.with_y(0.0).normalize_or_zero();
                let out = met.normal.with_y(0.0).normalize_or_zero();
                if out.dot(ahead) > 0.0 {
                    let way = out - ahead * (2.0 * out.dot(ahead));
                    if let Some(at) = self.over(&met, way, touches) {
                        return (self.beside(at, way), Some(way));
                    }
                }
                return match self.against(met.point, &met) {
                    Some((at, out)) => {
                        let at = self.stand(self.fall(at).0, out, met.other, touches);
                        (self.beside(at, out), Some(out))
                    }
                    None => (self.fall(met.point - along * BEFORE).0, None),
                };
            }
        };
        self.before_side(rest, along, touches)
    }

    /// Where a piece that rests at `rest` goes when a side ahead of it, along the line, is nearer than it
    /// reaches: against that side, as when the line meets it, for its way not to jump there.
    fn before_side(
        &self,
        rest: DVec3,
        along: DVec3,
        touches: &mut Touches,
    ) -> (DVec3, Option<DVec3>) {
        let ahead = along.with_y(0.0).normalize_or_zero();
        if ahead == DVec3::ZERO {
            return (rest, None);
        }
        // Over what it rests on: the floor is no side.
        let side = self.meet((rest + DVec3::Y * LET, ahead), self.round);
        let side = side.filter(|side| side.up < LOOKS_UP);
        match side.and_then(|side| Some((self.against(rest, &side)?, side.other))) {
            Some(((at, out), other)) if at != rest => {
                let at = self.fall(at + DVec3::Y * self.half).0;
                let at = self.stand(at, out, other, touches);
                (self.beside(at, out), Some(out))
            }
            _ => (rest, None),
        }
    }

    /// Where the foot goes from `at` to stand against the side that is met, along the ground: it is kept
    /// where it is when it does not reach that side. And the way out of that side. None when the side looks
    /// straight up or down, or when something else is behind the piece nearer than it is wide.
    fn against(&self, at: DVec3, side: &Met) -> Option<(DVec3, DVec3)> {
        let out = side.normal.with_y(0.0).normalize_or_zero();
        if out == DVec3::ZERO {
            return None;
        }
        let reach = self.reach(-out);
        let off = reach - (at - side.point).dot(out);
        if off <= 0.0 {
            return Some((at, out));
        }
        // Over the floor at the foot of the side, which a line along it would meet.
        let from = side.point + out * BEFORE + DVec3::Y * LET;
        let is_room = self.meet((from, out), reach + self.reach(out)).is_none();
        is_room.then_some((at + out * off, out))
    }

    /// Where a piece that rests at `at` against the face of another part that is under the pointer stands
    /// against the shape of that part: on what is round, that face is a few centimetres wide, and the piece
    /// touches it by a corner where the shape is already far, or goes into a shape that comes out under it.
    /// It comes along `out`, as far as it is deep either way. It stays when it is not found.
    fn stand(&self, at: DVec3, out: DVec3, other: usize, touches: &mut Touches) -> DVec3 {
        let deep = self.reach(out) + self.reach(-out);
        match self.touch(at, out, other, [-deep, deep], touches) {
            Some(far) if far.abs() >= FLAT => self.fall(at + out * far + DVec3::Y * self.half).0,
            _ => at,
        }
    }

    /// Where a piece goes that is brought to a side that looks away from the eye: it comes from the side of
    /// the eye, along `out`, from out of the box of what is met, against the first of it that it touches.
    /// None when that is not found.
    fn over(&self, met: &Met, out: DVec3, touches: &mut Touches) -> Option<DVec3> {
        let other = &self.others[met.other];
        let (front, back) = (self.trees.reach(other, out), self.trees.reach(other, -out));
        let off = front - met.point.dot(out) + self.reach(-out);
        let from = self.fall(met.point + out * off).0;
        let deep = front + back + self.reach(out) + self.reach(-out);
        let far = self.touch(from, out, met.other, [-deep, 0.0], touches)?;
        Some(self.fall(from + out * far + DVec3::Y * self.half).0)
    }

    /// How far along `out`, within `[low, high]`, the piece that rests at `at` goes for the last time that it
    /// touches another part: as it comes back from `high`. None when it touches nothing, when it is in that
    /// part at `high` already, or when that part took more than [`TOUCHES`], in this move or before.
    fn touch(
        &self,
        at: DVec3,
        out: DVec3,
        other: usize,
        window: [f64; 2],
        touches: &mut Touches,
    ) -> Option<f64> {
        if touches.cut.contains(&other) {
            return None;
        }
        #[cfg(test)]
        let before = touches.work.looks;
        let far = self.last_touch(at, out, &self.others[other], window, &mut touches.work);
        #[cfg(test)]
        {
            self.looks
                .set(self.looks.get() + touches.work.looks - before);
        }
        let Ok(far) = far else {
            touches.cut.push(other);
            return None;
        };
        far
    }

    /// See [`Self::touch`]. The pairs of boxes whose meeting goes the farthest are looked at first, and
    /// none that goes less far than what was found already.
    fn last_touch(
        &self,
        at: DVec3,
        out: DVec3,
        other: &Placed,
        [low, high]: [f64; 2],
        work: &mut Work,
    ) -> Result<Option<f64>, Cut> {
        let by = DMat4::from_translation(at - self.foot);
        let theirs = self.trees.nodes(other.mesh);
        let mut last: Option<f64> = None;
        for part in &self.shape {
            let world = by * part.world;
            let mine = self.trees.nodes(part.mesh);
            if mine.is_empty() || theirs.is_empty() {
                continue;
            }
            let boxes = |[one, two]: [u32; 2]| {
                let one = box_in(&world, mine[one as usize].bounds());
                [one, box_in(&other.world, theirs[two as usize].bounds())]
            };
            let reach = |pair: [u32; 2]| {
                let [one, two] = boxes(pair);
                let [from, to] = meets_along(one, two, out)?;
                (from < high && to > low).then_some((to, pair))
            };
            let mut next: Vec<(f64, [u32; 2])> = reach([0, 0]).into_iter().collect();
            while let Some((to, [one, two])) = next.pop() {
                work.look()?;
                if last.is_some_and(|last| to <= last) {
                    continue;
                }
                let (a, b) = (&mine[one as usize], &theirs[two as usize]);
                let [size, other_size] =
                    boxes([one, two]).map(|[min, max]| (max - min).length_squared());
                let inside = match (a.inside, b.inside) {
                    (None, None) => None,
                    (Some([x, y]), None) => Some([[x, two], [y, two]]),
                    (Some([x, y]), Some(_)) if size >= other_size => Some([[x, two], [y, two]]),
                    (_, Some([x, y])) => Some([[one, x], [one, y]]),
                };
                if let Some(inside) = inside {
                    let mut inside = inside.map(&reach);
                    // The one that goes farther last, to be looked at first.
                    if inside[0].partial_cmp(&inside[1]) == Some(Ordering::Greater) {
                        inside.reverse();
                    }
                    next.extend(inside.into_iter().flatten());
                    continue;
                }
                for &face in self.trees.faces(part.mesh, a) {
                    let corners = self.trees.corners(part.mesh, face);
                    let own = triangle(corners.map(|it| world.transform_point3(it)));
                    for &across in self.trees.faces(other.mesh, b) {
                        work.look()?;
                        let corners = self.trees.corners(other.mesh, across);
                        let met = triangle(corners.map(|it| other.world.transform_point3(it)));
                        let Some([from, to]) = way_through(&own, &met, out, SLACK) else {
                            continue;
                        };
                        if from >= high || to <= low {
                            continue;
                        }
                        if to >= high {
                            return Ok(None);
                        }
                        last = Some(last.map_or(to, |last| last.max(to)));
                    }
                }
            }
        }
        Ok(last)
    }

    /// Where the piece stops on its way from `was` to where it is now, against the first of those that it is
    /// [seen through](Self::before) that it would go into: no line sees them, and a part of many drums is never
    /// left by the line. And the way back. None when it touches none of them on its way. One that takes more than
    /// [`TOUCHES`] to look at leaves it at `was`, which is free. One that is within its box there, as a stool under
    /// a table, is left on any way.
    fn short_of_before(&self, was: DVec3, touches: &mut Touches) -> Option<(DVec3, DVec3)> {
        let way = (self.now - was).with_y(0.0);
        let long = way.length();
        if long < FLAT || self.before.is_empty() {
            return None;
        }
        let back = -way / long;
        let [min, max] = self.trees.around(&self.shape)?;
        let by = was - self.foot;
        let [min, max] = [min + by - DVec3::splat(LET), max + by + DVec3::splat(LET)];
        let mut far: Option<f64> = None;
        for &other in &self.before {
            let [low, high] = self.others[other].bounds(&self.trees.meshes);
            if low.as_dvec3().cmpge(min).all() && high.as_dvec3().cmple(max).all() {
                continue;
            }
            if touches.cut.contains(&other) {
                return Some((was, back));
            }
            let placed = &self.others[other];
            match self.last_touch(self.now, back, placed, [0.0, long], &mut touches.work) {
                Ok(Some(touch)) => far = Some(far.map_or(touch, |far| far.max(touch))),
                Ok(None) => {}
                Err(Cut) => {
                    touches.cut.push(other);
                    return Some((was, back));
                }
            }
        }
        // A little before it: from a place that touches it, the next move would go through.
        let far = (far? + BEFORE).min(long);
        Some((
            self.fall(self.now + back * far + DVec3::Y * self.half).0,
            back,
        ))
    }

    /// Where a piece that rests at `at` against a side, whose way out is `out`, goes out of another side
    /// that it goes into, along the first one: in a corner, which is where things are put. Only by less than
    /// half its width, and when nothing is where it goes: else it stays.
    fn beside(&self, at: DVec3, out: DVec3) -> DVec3 {
        let along = out.cross(DVec3::Y);
        for way in [along, -along] {
            let Some(side) = self.meet((at + DVec3::Y * LET, way), self.reach(way)) else {
                continue;
            };
            let other = side.normal.with_y(0.0).normalize_or_zero();
            // How much nearer to that side the piece comes for each metre along the first one.
            let slant = -way.dot(other);
            if side.up >= LOOKS_UP || slant <= 0.0 {
                continue;
            }
            let off = (self.reach(-other) - (at - side.point).dot(other)) / slant;
            if off <= 0.0 {
                continue;
            }
            if off >= (self.reach(way) + self.reach(-way)) / 2.0 {
                return at;
            }
            let there = at - way * off;
            let back = (there + DVec3::Y * LET, -way);
            return match self.meet(back, self.reach(-way)) {
                None => self.fall(there + DVec3::Y * self.half).0,
                Some(_) => at,
            };
        }
        at
    }

    /// How far the piece goes from the middle of its foot along a way on the ground, by its points.
    fn reach(&self, way: DVec3) -> f64 {
        let all = self.shape.iter().map(|part| self.trees.reach(part, way));
        all.fold(f64::NEG_INFINITY, f64::max) - self.foot.dot(way)
    }

    /// Where a line that is low leads: across what is looked at, as far from the eye as before.
    fn aside(&self, (from, along): Line) -> DVec3 {
        let ahead = along.with_y(0.0).normalize_or_zero();
        let slope = along.dot(ahead);
        if slope <= 0.0 {
            return self.now;
        }
        let there = from + along * ((self.now - from).dot(ahead) / slope);
        let side = ahead.cross(DVec3::Y);
        let there = self.now + side * (there - self.now).dot(side);
        self.fall(there + DVec3::Y * self.half).0
    }

    /// What looks up under a point, and which of the others it is of. The ground is under all.
    fn fall(&self, mut from: DVec3) -> (DVec3, Option<usize>) {
        loop {
            let to_ground = (from.y - self.ground).max(0.0);
            match self.meet((from, DVec3::NEG_Y), to_ground) {
                None => return (from.with_y(self.ground), None),
                Some(met) if met.up >= LOOKS_UP => return (met.point, Some(met.other)),
                // A steep side holds nothing: the piece goes down to what is under it.
                Some(met) => from = met.point - DVec3::Y * UNDER,
            }
        }
    }

    /// The first thing that a line meets before `far`, without those that are [before](Self::before) the
    /// piece.
    fn meet(&self, line: Line, far: f64) -> Option<Met> {
        let mut nearest: Nearest<(usize, u32)> = Nearest::within(far);
        let (trees, others, before) = (&self.trees, &self.others, &self.before);
        self.boxes.walk(line, &mut nearest, &mut |other, nearest| {
            let other = other as usize;
            if before.contains(&other) {
                return;
            }
            let mut own = Nearest::within(nearest.far);
            trees.look(&others[other], line, &mut own);
            nearest.looks += own.looks;
            if let Some(face) = own.met {
                (nearest.far, nearest.met) = (own.far, Some((other, face)));
            }
        });
        #[cfg(test)]
        {
            self.looks.set(self.looks.get() + nearest.looks);
        }
        let (other, face) = nearest.met?;
        let part = &self.others[other];
        let corners = self.trees.corners(part.mesh, face);
        let [a, b, c] = corners.map(|it| part.world.transform_point3(it));
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let (from, along) = line;
        let normal = if normal.dot(along) > 0.0 {
            -normal
        } else {
            normal
        };
        Some(Met {
            other,
            point: from + along * nearest.far,
            normal,
            up: normal.y,
        })
    }
}

#[cfg(test)]
pub(super) mod tests;
