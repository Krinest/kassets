//! Which pieces of a model touch nothing: a handle that does not reach its drawer. `docs/kassets-toml.md`
//! says it for whoever uses it.
//!
//! A piece is what is joined by its points, whatever its part or its material, as in the
//! [masks](crate::masks) and the zones. How far two pieces are is between their triangles, never their
//! points: a rod over the middle of a wide plate is far from all the points of the plate. Each piece has
//! a tree of boxes around its triangles, and the pieces a tree of their own.
//!
//! What is measured holds for any distance: the shortest ways that join all the pieces, found as Borůvka
//! does, each group taking the shortest way to another one until there is one group. Under a distance,
//! what holds together is what the ways that are not longer join, and the shortest way out of a group is
//! one of them. So the window judges again, with another limit, without the shape.
//!
//! A piece inside another one, whose surfaces do not cross it, holds as if it touched it: the head of a
//! screw sunk in a wall. It is inside when three rays from one of its corners each cross the other piece
//! an odd number of times. An open piece, a plate or a bowl, lets one of them out.
//!
//! In a model that places others, each object is looked at in itself: what one occurrence draws, without
//! what it places. The nearest piece of the same object is asked for, and the shortest way out of a
//! group may go through another object: the shortest ways that join the pieces of each object are kept
//! too, found the same way, among them alone.
//!
//! A part of a script may say how far its pieces may be from the nearest one. A piece is judged by what
//! the parts that draw it say, each by the nearest part around it that says a length: the longest of them,
//! or else the project. A way holds when either of its two pieces allows it, and only the shortest ways are
//! looked at: the nearest piece is what a part speaks of.

use std::collections::{HashMap, HashSet};
use std::iter;
use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DVec3, Vec3};

use crate::conflicts::MOST_TRIANGLES;
use crate::facts::Facts;
use crate::masks::space::Triangle;
use crate::model::Model;
use crate::shape::{Groups, NONE, joined};
use crate::solids::grouped;

/// More pieces, and nothing is looked at.
const MOST_PIECES: usize = 50_000;
/// The looks that a model may take, and so many more for each of its triangles. One is a box, or two
/// triangles.
const LOOKS: usize = 20_000_000;
const LOOKS_BY_TRIANGLE: usize = 400;
/// What a last box of a tree holds.
const FEW: usize = 4;
/// Three ways out of a point, along no axis and not in one plane: the side of a box is not in them.
pub(crate) const RAYS: [DVec3; 3] = [
    DVec3::new(1.0, 0.1234, 0.0567),
    DVec3::new(-0.0789, 1.0, 0.1357),
    DVec3::new(0.0913, -0.1111, -1.0),
];

/// What holds the pieces of a model together, whatever the distance.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Apart {
    pieces: Vec<Piece>,
    /// The shortest ways that join all the pieces: one fewer than them.
    ways: Vec<Way>,
    /// Those that join the pieces of each object, for a model of more than one. None when the ways
    /// above are its own.
    own: Option<Vec<Way>>,
    /// Why it was not looked at. None when it was.
    unseen: Option<Unseen>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    /// The one that holds the most of its surface.
    part: u32,
    /// In square metres.
    area: f64,
    /// The occurrence whose part it is, by the first part of it, or NONE for a model of no script.
    object: u32,
    /// How far it may be from the nearest piece, when a part that draws it says so, or one around it:
    /// the longest of them.
    allows: Option<Allows>,
    /// Of the box around it, in the model.
    middle: Vec3,
}

/// A length that a part says, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Allows {
    far: f64,
    /// The part that says it: the one that draws, or the nearest one around it. The first one when two
    /// say the same.
    by: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    /// In metres: nothing for pieces that touch, or that are inside each other.
    far: f64,
    pieces: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Unseen {
    Triangles,
    Pieces,
    Work,
}

/// Pieces that hold together, apart from the model.
pub(crate) struct Floating {
    /// The part of the largest of them.
    pub part: usize,
    /// The middle of the box around that one, in the model.
    pub middle: Vec3,
    /// How far they are from the nearest other piece, in metres.
    pub far: f64,
    /// The part of that piece.
    pub nearest: usize,
    /// The first part of the occurrence they are of. None for a model of no script.
    pub object: Option<usize>,
    /// The longest gap that holds, in metres: the limit of the project, or what a part says.
    pub allowed: f64,
    /// The part that says it. None when it is the project.
    pub by: Option<usize>,
}

impl Apart {
    fn not_looked_at(unseen: Unseen) -> Self {
        Self {
            unseen: Some(unseen),
            ..Self::default()
        }
    }

    /// The least limit of the project under which each object holds in one: the model, when it places
    /// nothing. What a part allows is not asked of the project. None for one that shows nothing, or that
    /// was not looked at.
    pub fn farthest(&self) -> Option<f64> {
        if self.unseen.is_some() || self.pieces.is_empty() {
            return None;
        }
        // Those of an object that the first ones do not hold count too: a part may allow one of them.
        let ways = self.ways.iter().chain(self.own.iter().flatten());
        let mut ways: Vec<(f64, Way)> = ways.map(|way| (self.cost(way), *way)).collect();
        let longest = ways.iter().map(|(cost, _)| *cost).fold(0.0, f64::max);
        if self.own.is_none() {
            return Some(longest);
        }
        // The shortest ways are taken one after the other, until each object is in one group.
        let mut split: HashMap<u32, usize> = HashMap::new();
        for piece in &self.pieces {
            *split.entry(piece.object).or_default() += 1;
        }
        split.retain(|_, count| *count > 1);
        if split.is_empty() {
            return Some(0.0);
        }
        let mut objects: Vec<HashSet<u32>> =
            self.pieces.iter().map(|it| [it.object].into()).collect();
        let mut groups = Groups::new(self.pieces.len());
        ways.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (cost, way) in ways {
            let [one, other] = way.pieces.map(|piece| groups.root(piece).0);
            if one == other {
                continue;
            }
            groups.join(one, other, false);
            let (first, second) = (one.min(other) as usize, one.max(other) as usize);
            let [a, b] = [first, second].map(|at| mem::take(&mut objects[at]));
            let (mut kept, joined) = if a.len() >= b.len() { (a, b) } else { (b, a) };
            for object in joined {
                if !kept.insert(object) {
                    let left = split.get_mut(&object).map(|count| {
                        *count -= 1;
                        *count
                    });
                    if left == Some(1) {
                        split.remove(&object);
                    }
                }
            }
            objects[first] = kept;
            if split.is_empty() {
                return Some(cost);
            }
        }
        Some(longest)
    }

    /// What a way takes of the limit of the project, to be held: its length, unless a part allows it,
    /// which takes nothing.
    fn cost(&self, way: &Way) -> f64 {
        let allows = way.pieces.map(|piece| self.pieces[piece as usize].allows);
        let longest = allows.into_iter().flatten().map(|allows| allows.far);
        match way.far <= longest.fold(0.0, f64::max) {
            true => 0.0,
            false => way.far,
        }
    }

    /// The longest gap that holds between two pieces, with the part that says it, when it is not the
    /// project, whose limit is `most`: either piece may allow it, and what the longer of them says holds.
    fn reach(&self, pieces: [u32; 2], most: f64) -> (f64, Option<usize>) {
        let reach = |piece: u32| match self.pieces[piece as usize].allows {
            Some(allows) => (allows.far, Some(allows.by as usize)),
            None => (most, None),
        };
        let [first, second] = pieces.map(reach);
        if second.0 > first.0 { second } else { first }
    }

    /// Why it was not looked at.
    pub(crate) fn unseen(&self) -> Option<String> {
        self.unseen.map(|unseen| match unseen {
            Unseen::Triangles => {
                let most = grouped(MOST_TRIANGLES as u64);
                format!("the model shows more than {most} triangles")
            }
            Unseen::Pieces => {
                let most = grouped(MOST_PIECES as u64);
                format!("the model has more than {most} pieces")
            }
            Unseen::Work => "the model takes too long to look at".to_owned(),
        })
    }

    /// What holds apart from its object when the pieces that are not farther than they are allowed from
    /// each other hold together, whatever their objects, `most` being what the project allows: what does
    /// so with the most surface of an object is the object, the first one when two have as much. By their
    /// first piece.
    pub(crate) fn floating(&self, most: f64) -> Vec<Floating> {
        let mut groups = Groups::new(self.pieces.len());
        // A way of an object that the first ones do not hold may be allowed by a part: the pieces it
        // joins are not apart from each other.
        let own = self.own.as_deref().unwrap_or_default();
        for way in self.ways.iter().chain(own) {
            if way.far <= self.reach(way.pieces, most).0 {
                groups.join(way.pieces[0], way.pieces[1], false);
            }
        }
        let mut root = |piece: u32| groups.root(piece).0;
        // The pieces of one object in one group, in the order of their first piece.
        let mut held: Vec<Held> = Vec::new();
        let mut of_group: HashMap<(u32, u32), usize> = HashMap::new();
        for (index, piece) in (0..).zip(&self.pieces) {
            let key = (piece.object, root(index));
            let at = *of_group.entry(key).or_insert_with(|| {
                held.push(Held {
                    area: 0.0,
                    largest: index,
                    out: None,
                });
                held.len() - 1
            });
            let one = &mut held[at];
            one.area += piece.area;
            if piece.area > self.pieces[one.largest as usize].area {
                one.largest = index;
            }
        }
        let mut whole: HashMap<u32, usize> = HashMap::new();
        for (at, one) in held.iter().enumerate() {
            let object = self.pieces[one.largest as usize].object;
            let first = whole.entry(object).or_insert(at);
            if one.area > held[*first].area {
                *first = at;
            }
        }
        // The shortest way out of each, to a piece of the same object.
        for way in self.own.as_deref().unwrap_or(&self.ways) {
            let [one, other] = way.pieces;
            let ends = [root(one), root(other)];
            if ends[0] == ends[1] {
                continue;
            }
            let object = self.pieces[one as usize].object;
            let from_each = [way.pieces, [other, one]];
            for (group, pieces) in ends.into_iter().zip(from_each) {
                let Some(&at) = of_group.get(&(object, group)) else {
                    continue;
                };
                let out = &mut held[at].out;
                if out.is_none_or(|known| way.far < known.far) {
                    *out = Some(Way {
                        far: way.far,
                        pieces,
                    });
                }
            }
        }
        let part = |piece: u32| self.pieces[piece as usize].part as usize;
        let floating = held.iter().enumerate().filter_map(|(at, one)| {
            let object = self.pieces[one.largest as usize].object;
            let way = one.out.filter(|_| whole[&object] != at)?;
            let (allowed, by) = self.reach(way.pieces, most);
            Some(Floating {
                part: part(one.largest),
                middle: self.pieces[one.largest as usize].middle,
                far: way.far,
                nearest: part(way.pieces[1]),
                object: (object != NONE).then_some(object as usize),
                allowed,
                by,
            })
        });
        floating.collect()
    }
}

/// The pieces of one object that hold together.
struct Held {
    /// In square metres.
    area: f64,
    largest: u32,
    /// The shortest way to another piece of the object.
    out: Option<Way>,
}

/// The object of each part: the first part of the occurrence that draws it itself, or NONE for a model of
/// no script. The parents come before their parts.
fn objects(model: &Model, facts: &Facts) -> Vec<u32> {
    let mut objects: Vec<u32> = Vec::with_capacity(model.parts.len());
    for (index, part) in model.parts.iter().enumerate() {
        let is_occurrence = facts.parts.get(index).is_some_and(|it| it.source.is_some());
        let around = part.parent.and_then(|parent| objects.get(parent).copied());
        objects.push(match is_occurrence {
            true => index as u32,
            false => around.unwrap_or(NONE),
        });
    }
    objects
}

/// The length that each part allows: what it says, or else what the nearest part around it says. The
/// parents come before their parts.
fn allowed(model: &Model, facts: &Facts) -> Vec<Option<Allows>> {
    let mut allowed: Vec<Option<Allows>> = Vec::with_capacity(model.parts.len());
    for (index, part) in model.parts.iter().enumerate() {
        let own = facts.parts.get(index).and_then(|it| it.apart);
        let own = own.map(|far| Allows {
            far,
            by: index as u32,
        });
        let around = part
            .parent
            .and_then(|parent| allowed.get(parent).copied().flatten());
        allowed.push(own.or(around));
    }
    allowed
}

/// `facts` say what each part came from, and how far the pieces of a part may be from each other.
pub(crate) fn measure(model: &Model, facts: &Facts) -> Apart {
    let objects = objects(model, facts);
    let allowed = allowed(model, facts);
    // A zone is a part over the triangles of another one.
    let zones: HashSet<usize> = model.zones.iter().flatten().map(|zone| zone.part).collect();
    let mut surfaces = Vec::new();
    let mut parts = Vec::new();
    for (index, part) in model.parts.iter().enumerate() {
        let Some(mesh) = part.mesh.filter(|_| !zones.contains(&index)) else {
            continue;
        };
        for surface in &model.meshes[mesh].surfaces {
            surfaces.push((surface, part.world));
            parts.extend(iter::repeat_n(index as u32, surface.triangles.len()));
        }
    }
    if parts.len() > MOST_TRIANGLES {
        return Apart::not_looked_at(Unseen::Triangles);
    }
    let (points, corners, touch) = joined(&surfaces);
    let mut joints = Groups::new(points.len());
    for face in corners.iter().filter(|face| !face.contains(&NONE)) {
        joints.join(face[0], face[1], false);
        joints.join(face[0], face[2], false);
    }
    let area = |face: u32| {
        let face = corners[face as usize];
        if face.contains(&NONE) {
            return 0.0;
        }
        let [a, b, c] = face.map(|point| points[point as usize].as_dvec3());
        (b - a).cross(c - a).length() / 2.0
    };
    // Each whole face, with its piece.
    let mut of_root = vec![NONE; points.len()];
    let mut faces: Vec<(u32, u32)> = Vec::new();
    let mut count = 0;
    for face in 0..corners.len() as u32 {
        if area(face) <= 0.0 {
            continue;
        }
        let root = joints.root(corners[face as usize][0]).0 as usize;
        if of_root[root] == NONE {
            if count == MOST_PIECES {
                return Apart::not_looked_at(Unseen::Pieces);
            }
            of_root[root] = count as u32;
            count += 1;
        }
        faces.push((of_root[root], face));
    }
    // The faces of a piece follow each other, and those of a part in it too.
    faces.sort_unstable();
    let mut pieces = vec![
        Piece {
            part: NONE,
            area: 0.0,
            object: NONE,
            allows: None,
            middle: Vec3::ZERO,
        };
        count
    ];
    let mut most = vec![0.0; count];
    let same_part =
        |a: &(u32, u32), b: &(u32, u32)| a.0 == b.0 && parts[a.1 as usize] == parts[b.1 as usize];
    for run in faces.chunk_by(same_part) {
        let (piece, face) = run[0];
        let surface: f64 = run.iter().map(|(_, face)| area(*face)).sum();
        let piece = piece as usize;
        pieces[piece].area += surface;
        if surface > most[piece] {
            most[piece] = surface;
            pieces[piece].part = parts[face as usize];
        }
        if let Some(says) = allowed
            .get(parts[face as usize] as usize)
            .copied()
            .flatten()
        {
            let known = &mut pieces[piece].allows;
            // The longest wins, whichever part comes first; the part named is the first of two that say as much.
            if known.is_none_or(|it| (says.far, it.by) > (it.far, says.by)) {
                *known = Some(says);
            }
        }
    }
    for piece in &mut pieces {
        piece.object = objects.get(piece.part as usize).copied().unwrap_or(NONE);
    }
    let mut starts = vec![0];
    for run in faces.chunk_by(|a, b| a.0 == b.0) {
        starts.push(starts[starts.len() - 1] + run.len());
    }
    let mut space = Space {
        points: &points,
        corners: &corners,
        order: faces.into_iter().map(|(_, face)| face).collect(),
        nodes: Vec::new(),
        roots: Vec::with_capacity(count),
        touch,
    };
    let mut work = Work::over(space.order.len());
    let of_piece: Vec<u32> = pieces.iter().map(|piece| piece.object).collect();
    match space.join(&starts, &of_piece, &mut work) {
        Ok((ways, own)) => {
            for (index, piece) in (0..).zip(&mut pieces) {
                let [low, high] = space.bounds_of(index);
                piece.middle = (low + high) / 2.0;
            }
            Apart {
                pieces,
                ways,
                own,
                unseen: None,
            }
        }
        Err(Cut) => Apart::not_looked_at(Unseen::Work),
    }
}

/// The work is over: the model is not looked at.
#[derive(Debug)]
pub struct Cut;

/// The looks that were taken, and how many may be: a count, the same on any machine.
pub struct Work {
    pub(crate) looks: usize,
    pub(crate) end: usize,
    /// It is over too once this says no. None when nobody stops it.
    pub(crate) wanted: Option<Arc<AtomicBool>>,
    /// Asked in the same way, of somebody who has no flag to give.
    pub(crate) go_on: Option<Box<dyn Fn() -> bool>>,
}

/// How many looks go by before it is asked again whether the work is wanted.
const ASKED: usize = 1024;

impl Work {
    /// For what has so many triangles.
    pub(crate) fn over(triangles: usize) -> Self {
        Self::of(LOOKS + LOOKS_BY_TRIANGLE * triangles)
    }

    /// Of so many looks at most.
    pub(crate) fn of(end: usize) -> Self {
        Self {
            looks: 0,
            end,
            wanted: None,
            go_on: None,
        }
    }

    /// The same, for somebody who may not wait for it to the end.
    pub fn asking(self, go_on: impl Fn() -> bool + 'static) -> Self {
        Self {
            go_on: Some(Box::new(go_on)),
            ..self
        }
    }

    /// For what is looked at whatever it takes, or was bounded already.
    pub(crate) fn endless() -> Self {
        Self::of(usize::MAX)
    }

    pub(crate) fn look(&mut self) -> Result<(), Cut> {
        self.looks += 1;
        if self.is_over() || (self.looks.is_multiple_of(ASKED) && !self.is_wanted()) {
            return Err(Cut);
        }
        Ok(())
    }

    /// Those that were taken.
    pub(crate) fn taken(&self) -> usize {
        self.looks
    }

    /// Whether more were asked for than it gives.
    pub(crate) fn is_over(&self) -> bool {
        self.looks > self.end
    }

    /// Takes so many at once: those of what was looked at already.
    pub(crate) fn take(&mut self, looks: usize) -> Result<(), Cut> {
        self.looks += looks;
        if self.is_over() {
            return Err(Cut);
        }
        Ok(())
    }

    pub(crate) fn is_wanted(&self) -> bool {
        let wanted = self.wanted.as_ref();
        wanted.is_none_or(|wanted| wanted.load(Ordering::Relaxed))
            && self.go_on.as_ref().is_none_or(|go_on| go_on())
    }
}

/// A box around some faces, or some pieces, in a tree.
pub(crate) struct Node {
    pub min: Vec3,
    pub max: Vec3,
    /// Where they are in the order.
    pub items: [u32; 2],
    /// The two boxes inside, unless it is one of the last.
    pub inside: Option<[u32; 2]>,
}

impl Node {
    pub fn bounds(&self) -> [Vec3; 2] {
        [self.min, self.max]
    }

    pub fn size(&self) -> f32 {
        (self.max - self.min).length_squared()
    }
}

/// Puts a box around the items of `order`, which begin at `from` in the whole order, and boxes inside it.
pub(crate) fn build(
    nodes: &mut Vec<Node>,
    order: &mut [u32],
    from: usize,
    bounds: &dyn Fn(u32) -> [Vec3; 2],
    work: &mut Work,
) -> Result<u32, Cut> {
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for &item in order.iter() {
        work.look()?;
        let [low, high] = bounds(item);
        (min, max) = (min.min(low), max.max(high));
    }
    let index = nodes.len();
    nodes.push(Node {
        min,
        max,
        items: [from as u32, (from + order.len()) as u32],
        inside: None,
    });
    if order.len() > FEW {
        let axis = (max - min).max_position();
        let middle = |item: u32| {
            let [low, high] = bounds(item);
            low[axis] + high[axis]
        };
        let half = order.len() / 2;
        order.select_nth_unstable_by(half, |&a, &b| {
            middle(a).total_cmp(&middle(b)).then(a.cmp(&b))
        });
        let (first, second) = order.split_at_mut(half);
        let first = build(nodes, first, from, bounds, work)?;
        let second = build(nodes, second, from + half, bounds, work)?;
        nodes[index].inside = Some([first, second]);
    }
    Ok(index as u32)
}

/// How far two boxes are from each other: nothing when they meet.
pub(crate) fn gap(one: [Vec3; 2], other: [Vec3; 2]) -> f64 {
    let low = one[0].as_dvec3().max(other[0].as_dvec3());
    let high = one[1].as_dvec3().min(other[1].as_dvec3());
    (low - high).max(DVec3::ZERO).length()
}

/// Whether one box holds all of the other.
fn holds(one: [Vec3; 2], other: [Vec3; 2]) -> bool {
    one[0].cmple(other[0]).all() && one[1].cmpge(other[1]).all()
}

/// The faces of all the pieces, and a tree of boxes around those of each.
struct Space<'a> {
    points: &'a [Vec3],
    corners: &'a [[u32; 3]],
    /// The faces of a piece follow each other.
    order: Vec<u32>,
    nodes: Vec<Node>,
    /// The first box of each piece.
    roots: Vec<u32>,
    /// Nearer than this, in metres, two faces touch.
    touch: f64,
}

/// A tree of boxes around some pieces.
struct Pieces<'a> {
    /// In order.
    some: &'a [u32],
    /// Where each of them is in `some`.
    local: &'a [u32],
    order: Vec<u32>,
    nodes: Vec<Node>,
}

impl Space<'_> {
    /// Finds the shortest ways between the pieces whose faces begin at `starts` in the order, then
    /// between those of each object, when they are of more than one.
    fn join(
        &mut self,
        starts: &[usize],
        objects: &[u32],
        work: &mut Work,
    ) -> Result<(Vec<Way>, Option<Vec<Way>>), Cut> {
        let (points, corners) = (self.points, self.corners);
        let of_face = |face: u32| {
            let [a, b, c] = corners[face as usize].map(|point| points[point as usize]);
            [a.min(b).min(c), a.max(b).max(c)]
        };
        let mut order = std::mem::take(&mut self.order);
        for range in starts.windows(2) {
            let (from, to) = (range[0], range[1]);
            let root = build(&mut self.nodes, &mut order[from..to], from, &of_face, work)?;
            self.roots.push(root);
        }
        self.order = order;
        let count = self.roots.len();
        let mut ways = Vec::with_capacity(count.saturating_sub(1));
        let all: Vec<u32> = (0..count as u32).collect();
        // Where each piece is among those that are joined.
        let mut local = vec![NONE; count];
        self.join_some(&all, &mut local, &mut Groups::new(count), &mut ways, work)?;
        if objects.iter().all(|&object| object == objects[0]) {
            return Ok((ways, None));
        }
        let mut by_object = all;
        by_object.sort_by_key(|&piece| (objects[piece as usize], piece));
        // No piece is joined to one of another object: one group of each is enough for all.
        let mut groups = Groups::new(count);
        let mut own = Vec::new();
        let same = |a: &u32, b: &u32| objects[*a as usize] == objects[*b as usize];
        for pieces in by_object.chunk_by(same) {
            self.join_some(pieces, &mut local, &mut groups, &mut own, work)?;
        }
        Ok((ways, Some(own)))
    }

    /// Finds the shortest ways between some pieces, in order.
    fn join_some(
        &self,
        some: &[u32],
        local: &mut [u32],
        groups: &mut Groups,
        ways: &mut Vec<Way>,
        work: &mut Work,
    ) -> Result<(), Cut> {
        if some.len() < 2 {
            return Ok(());
        }
        for (at, &piece) in (0..).zip(some) {
            local[piece as usize] = at;
        }
        let mut pieces = Pieces {
            some,
            local: &*local,
            order: some.to_vec(),
            nodes: Vec::new(),
        };
        let of_piece = |piece: u32| self.bounds_of(piece);
        build(&mut pieces.nodes, &mut pieces.order, 0, &of_piece, work)?;
        self.inside(&pieces, groups, ways, work)?;
        self.nearest(&pieces, groups, ways, work)
    }

    fn bounds_of(&self, piece: u32) -> [Vec3; 2] {
        self.nodes[self.roots[piece as usize] as usize].bounds()
    }

    fn faces_of(&self, node: &Node) -> &[u32] {
        &self.order[node.items[0] as usize..node.items[1] as usize]
    }

    fn triangle(&self, face: u32) -> Triangle {
        let place = |point: u32| self.points[point as usize].as_dvec3();
        let corners = self.corners[face as usize].map(place);
        let [a, b, c] = corners;
        Triangle {
            corners,
            normal: (b - a).cross(c - a).normalize_or_zero(),
        }
    }

    /// Joins each piece to those it is inside.
    fn inside(
        &self,
        pieces: &Pieces<'_>,
        groups: &mut Groups,
        ways: &mut Vec<Way>,
        work: &mut Work,
    ) -> Result<(), Cut> {
        for &piece in pieces.some {
            let own = self.bounds_of(piece);
            let mut next = vec![0];
            while let Some(node) = next.pop() {
                work.look()?;
                let node: &Node = &pieces.nodes[node as usize];
                if !holds(node.bounds(), own) {
                    continue;
                }
                if let Some(inside) = node.inside {
                    next.extend(inside);
                    continue;
                }
                let items = &pieces.order[node.items[0] as usize..node.items[1] as usize];
                for &other in items {
                    let is_other = other != piece && groups.root(other).0 != groups.root(piece).0;
                    if is_other
                        && holds(self.bounds_of(other), own)
                        && self.is_inside(piece, other, work)?
                    {
                        groups.join(piece, other, false);
                        ways.push(Way {
                            far: 0.0,
                            pieces: [piece, other],
                        });
                    }
                }
            }
        }
        Ok(())
    }

    fn is_inside(&self, piece: u32, other: u32, work: &mut Work) -> Result<bool, Cut> {
        let root = &self.nodes[self.roots[piece as usize] as usize];
        let face = self.order[root.items[0] as usize];
        let from = self.points[self.corners[face as usize][0] as usize].as_dvec3();
        for along in RAYS {
            if self.crossings(other, from, along, work)?.is_multiple_of(2) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// How many faces of a piece a ray goes through.
    fn crossings(
        &self,
        piece: u32,
        from: DVec3,
        along: DVec3,
        work: &mut Work,
    ) -> Result<usize, Cut> {
        let mut count = 0;
        let mut next = vec![self.roots[piece as usize]];
        while let Some(node) = next.pop() {
            work.look()?;
            let node = &self.nodes[node as usize];
            if meets(node.bounds(), from, along).is_none() {
                continue;
            }
            match node.inside {
                Some(inside) => next.extend(inside),
                None => {
                    let faces = self.faces_of(node).iter();
                    let through =
                        faces.filter(|&&face| crosses(self.triangle(face).corners, from, along));
                    count += through.count();
                }
            }
        }
        Ok(count)
    }

    /// Each group takes the shortest way to another one, until there is one group.
    fn nearest(
        &self,
        pieces: &Pieces<'_>,
        groups: &mut Groups,
        ways: &mut Vec<Way>,
        work: &mut Work,
    ) -> Result<(), Cut> {
        let count = pieces.some.len();
        // The group of a piece, by its place in `some`.
        let place = |piece: u32| pieces.local[piece as usize] as usize;
        loop {
            let root: Vec<u32> = pieces
                .some
                .iter()
                .map(|&piece| groups.root(piece).0)
                .collect();
            if root.iter().all(|&group| group == root[0]) {
                return Ok(());
            }
            // The group of all the pieces in each box, if they have one. Those inside come after.
            let mut of_box = vec![NONE; pieces.nodes.len()];
            for (index, node) in pieces.nodes.iter().enumerate().rev() {
                of_box[index] = match node.inside {
                    Some([one, other]) if of_box[one as usize] == of_box[other as usize] => {
                        of_box[one as usize]
                    }
                    Some(_) => NONE,
                    None => {
                        let items = &pieces.order[node.items[0] as usize..node.items[1] as usize];
                        let mut of_items = items.iter().map(|&piece| root[place(piece)]);
                        let first = of_items.next().unwrap_or(NONE);
                        match of_items.all(|group| group == first) {
                            true => first,
                            false => NONE,
                        }
                    }
                };
            }
            let mut best: Vec<Option<Way>> = vec![None; count];
            for (&piece, &group) in pieces.some.iter().zip(&root) {
                let shortest = &mut best[place(group)];
                let own = self.bounds_of(piece);
                let mut next = vec![0];
                while let Some(node) = next.pop() {
                    work.look()?;
                    let nearest = shortest.map_or(f64::INFINITY, |way| way.far);
                    let at = node as usize;
                    let node: &Node = &pieces.nodes[at];
                    if of_box[at] == group || gap(own, node.bounds()) >= nearest {
                        continue;
                    }
                    if let Some([one, other]) = node.inside {
                        let far = |node: u32| gap(own, pieces.nodes[node as usize].bounds());
                        // The nearer one last, to be looked at first.
                        next.extend(match far(one) < far(other) {
                            true => [other, one],
                            false => [one, other],
                        });
                        continue;
                    }
                    let items = &pieces.order[node.items[0] as usize..node.items[1] as usize];
                    for &other in items {
                        let nearest = shortest.map_or(f64::INFINITY, |way| way.far);
                        let is_near = gap(own, self.bounds_of(other)) < nearest;
                        if root[place(other)] == group || !is_near {
                            continue;
                        }
                        let far = self.between([piece, other], nearest, work)?;
                        if far < nearest {
                            *shortest = Some(Way {
                                far,
                                pieces: [piece, other],
                            });
                        }
                    }
                }
            }
            let mut found: Vec<Way> = best.into_iter().flatten().collect();
            found.sort_by(|a, b| a.far.total_cmp(&b.far).then(a.pieces.cmp(&b.pieces)));
            let before = ways.len();
            for way in found {
                let [one, other] = way.pieces;
                if groups.root(one).0 != groups.root(other).0 {
                    groups.join(one, other, false);
                    ways.push(way);
                }
            }
            if ways.len() == before {
                return Ok(());
            }
        }
    }

    /// How far two pieces are from each other, or `bound` when they are not nearer.
    fn between(&self, pieces: [u32; 2], bound: f64, work: &mut Work) -> Result<f64, Cut> {
        let mut best = bound;
        let roots = pieces.map(|piece| self.roots[piece as usize]);
        let mut next = vec![roots];
        while let Some([one, other]) = next.pop() {
            work.look()?;
            let (a, b) = (&self.nodes[one as usize], &self.nodes[other as usize]);
            if gap(a.bounds(), b.bounds()) >= best {
                continue;
            }
            let pairs = match (a.inside, b.inside) {
                (None, None) => {
                    for &face in self.faces_of(a) {
                        let triangle = self.triangle(face);
                        for &across in self.faces_of(b) {
                            work.look()?;
                            best = best.min(between(&triangle, &self.triangle(across)));
                        }
                    }
                    if best <= self.touch {
                        return Ok(0.0);
                    }
                    continue;
                }
                // The larger box is opened, or the only one that can be.
                (Some([x, y]), None) => [[x, other], [y, other]],
                (Some([x, y]), Some(_)) if a.size() >= b.size() => [[x, other], [y, other]],
                (_, Some([x, y])) => [[one, x], [one, y]],
            };
            let far = |[one, other]: [u32; 2]| {
                let bounds = [one, other].map(|node| self.nodes[node as usize].bounds());
                gap(bounds[0], bounds[1])
            };
            let [first, second] = pairs;
            next.extend(match far(first) < far(second) {
                true => [second, first],
                false => [first, second],
            });
        }
        Ok(best)
    }
}

/// How far two triangles are: the nearest place is on a side of one of them, which may go through the
/// other.
pub(crate) fn between(one: &Triangle, other: &Triangle) -> f64 {
    let sides = (0..3).map(|side| other.to_segment(one.side(side)));
    let other_sides = (0..3).map(|side| one.to_segment(other.side(side)));
    sides.chain(other_sides).fold(f64::INFINITY, f64::min)
}

/// How far along a ray it enters a box. None when it does not go through it.
pub(crate) fn meets([min, max]: [Vec3; 2], from: DVec3, along: DVec3) -> Option<f64> {
    let (min, max) = (min.as_dvec3(), max.as_dvec3());
    let (mut enters, mut leaves) = (0.0_f64, f64::INFINITY);
    for axis in 0..3 {
        let (low, high, at, way) = (min[axis], max[axis], from[axis], along[axis]);
        if way == 0.0 {
            if at < low || at > high {
                return None;
            }
            continue;
        }
        let (one, other) = ((low - at) / way, (high - at) / way);
        enters = enters.max(one.min(other));
        leaves = leaves.min(one.max(other));
    }
    (enters <= leaves).then_some(enters)
}

/// Whether a ray goes through a triangle, past its start.
pub(crate) fn crosses([a, b, c]: [DVec3; 3], from: DVec3, along: DVec3) -> bool {
    let (one, two) = (b - a, c - a);
    let across = along.cross(two);
    let turn = one.dot(across);
    if turn == 0.0 {
        return false;
    }
    let to = from - a;
    let u = to.dot(across) / turn;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let up = to.cross(one);
    let v = along.dot(up) / turn;
    v >= 0.0 && u + v <= 1.0 && two.dot(up) / turn > 0.0
}
