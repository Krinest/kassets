//! Which pieces of a model touch nothing: a handle that does not reach its drawer. `docs/kassets-toml.md`
//! says it for whoever uses it.
//!
//! A piece is what is joined by its points, whatever its part or its material, as in the
//! [masks](crate::masks) and the zones. How far two pieces are is between their triangles, never their
//! points: a rod over the middle of a wide plate is far from all the points of the plate. Each piece has
//! a tree of boxes around its triangles, and the pieces a tree of their own.
//!
//! What one part draws of a piece is a bit of it, by its own points. Which bits share a point, how far two of them
//! are, and whether one is inside another go by their two parts alone, so they are [kept](crate::known_parts) for
//! the next model, with the looks they took. What holds the pieces together is found from these each time.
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

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::mem;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DVec3, Mat4, Vec3};

use crate::checking::Checking;
use crate::conflicts::MOST_TRIANGLES;
use crate::facts::Facts;
use crate::known_parts::{OfParts, Pair, bits};
use crate::masks::space::Triangle;
use crate::model::{Model, Surface};
use crate::shape::{Groups, NONE, Points, TOLERANCE, ends, joined_within};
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

/// What is known of the parts of the model before.
#[derive(Default)]
pub(crate) struct Known {
    /// The ends of the box around each part that draws something: see [`ends`].
    ends: OfParts<Place, [Vec3; 2], ()>,
    parts: OfParts<Key, Drawn, OfTwo>,
}

/// The number of a mesh, and where it stands.
type Place = (String, [u32; 16]);

/// What the bits of a part go by: its place, and how near two points of the model are the same one, which is a
/// share of the size of the whole model.
#[derive(PartialEq, Eq, Hash)]
pub(crate) struct Key {
    place: Place,
    touch: u64,
}

/// The bits of pieces that a part draws, by their first face, and what it takes to put boxes around their faces.
struct Drawn {
    bits: Vec<Bit>,
    /// Those that have a surface.
    faces: usize,
    looks: usize,
}

struct Bit {
    /// In square metres.
    area: f64,
    /// The ends of the box around it.
    ends: [Vec3; 2],
    /// One of its corners, from where it is looked whether it is inside another one.
    from: Vec3,
}

/// What was found of a bit of a part and of one of another part, or of the two parts, each with the looks it took.
#[derive(Default)]
struct OfTwo {
    /// Of the two parts: the bits that share a point.
    joined: Option<(Arc<[[u32; 2]]>, usize)>,
    /// How far the two bits are.
    far: Option<(f64, usize)>,
    /// How many faces of the second one each of the [`RAYS`] from the first one goes through.
    crossed: Option<([usize; 3], usize)>,
}

impl Known {
    /// How many pairs were looked at.
    pub fn looked(&self) -> u64 {
        self.parts.pairs_looked()
    }

    pub fn count(&self) -> usize {
        self.ends.count() + self.parts.count()
    }

    /// About how many bytes it takes.
    pub fn held(&self) -> usize {
        let of_two = |found: &OfTwo| found.joined.as_ref().map_or(0, |it| size_of_val(&*it.0));
        let parts = self.parts.held(
            |key, drawn| key.place.0.len() + size_of_val(&*drawn.bits),
            of_two,
        );
        parts + self.ends.held(|place, _| place.0.len(), |_| 0)
    }
}

/// `facts` say what each part came from, and how far the pieces of a part may be from each other. None once it is
/// given up.
pub(crate) fn measure(
    model: &Model,
    facts: &Facts,
    checking: &Checking,
    known: &mut Known,
) -> Option<Apart> {
    known.ends.begin();
    known.parts.begin();
    let most = |faces: usize| LOOKS + LOOKS_BY_TRIANGLE * faces;
    let apart = look(model, facts, checking, known, most)?;
    match apart.unseen {
        // It was given up before all its parts were there, or it has too many pieces to keep them.
        Some(Unseen::Triangles | Unseen::Pieces) => *known = Known::default(),
        Some(Unseen::Work) | None => {
            known.ends.end();
            known.parts.end();
        }
    }
    Some(apart)
}

/// `most` says how many looks a model of so many faces may take.
fn look(
    model: &Model,
    facts: &Facts,
    checking: &Checking,
    known: &mut Known,
    most: impl FnOnce(usize) -> usize,
) -> Option<Apart> {
    // A zone is a part over the triangles of another one.
    let zones: HashSet<usize> = model.zones.iter().flatten().map(|zone| zone.part).collect();
    let parts = model.parts.iter().enumerate();
    let parts = parts.filter_map(|(at, part)| Some((at, part.mesh?)));
    let parts: Vec<(usize, usize)> = parts.filter(|(at, _)| !zones.contains(at)).collect();
    let triangles = parts
        .iter()
        .flat_map(|(_, mesh)| &model.meshes[*mesh].surfaces);
    if triangles.map(|it| it.triangles.len()).sum::<usize>() > MOST_TRIANGLES {
        return Some(Apart::not_looked_at(Unseen::Triangles));
    }
    let place = |&(at, mesh): &(usize, usize)| {
        Some((checking.number_of(mesh)?, bits(&model.parts[at].world)))
    };
    let mut around = [Vec3::INFINITY, Vec3::NEG_INFINITY];
    for part in &parts {
        checking.go_on()?;
        let find = || ends(&surfaces(model, part.0));
        let own = known.ends.part(place(part), find).1;
        around = [around[0].min(own[0]), around[1].max(own[1])];
    }
    let touch = (around[1].as_dvec3() - around[0].as_dvec3()).length() * TOLERANCE;
    let mut spaces = Vec::with_capacity(parts.len());
    let mut drawn = Vec::with_capacity(parts.len());
    for part in &parts {
        checking.go_on()?;
        let key = place(part).map(|place| Key {
            place,
            touch: touch.to_bits(),
        });
        let mut space = None;
        drawn.push(known.parts.part(key, || {
            let (own, drawn) = Space::of(&surfaces(model, part.0), touch);
            space = Some(own);
            drawn
        }));
        spaces.push(space);
    }
    let faces = drawn.iter().map(|(_, drawn)| drawn.faces).sum::<usize>();
    let mut looking = Looking {
        model,
        checking,
        parts: parts.into_iter().map(|(at, _)| at).collect(),
        drawn,
        spaces,
        known: &mut known.parts,
        touch,
        work: Work::of(most(faces)),
        is_given_up: false,
    };
    let found = looking.all(&objects(model, facts), &allowed(model, facts));
    if looking.is_given_up {
        return None;
    }
    Some(found.unwrap_or_else(|Cut| Apart::not_looked_at(Unseen::Work)))
}

/// The surfaces of a part, where it stands.
fn surfaces(model: &Model, part: usize) -> Vec<(&Surface, Mat4)> {
    let part = &model.parts[part];
    let surfaces = part
        .mesh
        .iter()
        .flat_map(|mesh| &model.meshes[*mesh].surfaces);
    surfaces.map(|surface| (surface, part.world)).collect()
}

/// The work is over: the model is not looked at.
pub(crate) struct Cut;

pub(crate) struct Work {
    pub looks: usize,
    pub end: usize,
    /// It is over too once this says no. None when nobody stops it.
    pub wanted: Option<Arc<AtomicBool>>,
}

/// How many looks go by before it is asked again whether the work is wanted.
const ASKED: usize = 1024;

impl Work {
    /// Of so many looks at most.
    pub fn of(end: usize) -> Self {
        Self {
            looks: 0,
            end,
            wanted: None,
        }
    }

    /// Of what was bounded already.
    pub fn without_end() -> Self {
        Self::of(usize::MAX)
    }

    /// So many looks at once, of what was looked at before.
    fn take(&mut self, looks: usize) -> Result<(), Cut> {
        self.looks = self.looks.saturating_add(looks);
        if self.looks > self.end {
            Err(Cut)
        } else {
            Ok(())
        }
    }

    pub fn look(&mut self) -> Result<(), Cut> {
        self.looks += 1;
        if self.looks > self.end || (self.looks.is_multiple_of(ASKED) && !self.is_wanted()) {
            return Err(Cut);
        }
        Ok(())
    }

    pub fn is_wanted(&self) -> bool {
        let wanted = self.wanted.as_ref();
        wanted.is_none_or(|wanted| wanted.load(Ordering::Relaxed))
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

/// The faces of a part, and a tree of boxes around those of each bit.
struct Space {
    points: Vec<Vec3>,
    /// The bit of each point, or NONE.
    bits: Vec<u32>,
    corners: Vec<[u32; 3]>,
    /// The faces of a bit follow each other.
    order: Vec<u32>,
    nodes: Vec<Node>,
    /// The first box of each bit.
    roots: Vec<u32>,
}

impl Space {
    /// Two points nearer than `touch` are one.
    fn of(surfaces: &[(&Surface, Mat4)], touch: f64) -> (Self, Drawn) {
        let (points, corners) = joined_within(surfaces, touch);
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
        // Each whole face, with its bit.
        let mut of_root = vec![NONE; points.len()];
        let mut areas: Vec<f64> = Vec::new();
        let mut faces: Vec<(u32, u32)> = Vec::new();
        for face in 0..corners.len() as u32 {
            let area = area(face);
            if area <= 0.0 {
                continue;
            }
            let root = joints.root(corners[face as usize][0]).0 as usize;
            if of_root[root] == NONE {
                of_root[root] = areas.len() as u32;
                areas.push(0.0);
            }
            areas[of_root[root] as usize] += area;
            faces.push((of_root[root], face));
        }
        faces.sort_unstable();
        let of_face = |face: u32| {
            let [a, b, c] = corners[face as usize].map(|point| points[point as usize]);
            [a.min(b).min(c), a.max(b).max(c)]
        };
        let mut order: Vec<u32> = faces.iter().map(|(_, face)| *face).collect();
        let (mut nodes, mut roots) = (Vec::new(), Vec::with_capacity(areas.len()));
        let mut work = Work::without_end();
        let mut from = 0;
        for run in faces.chunk_by(|a, b| a.0 == b.0) {
            let own = &mut order[from..from + run.len()];
            // It has no end.
            if let Ok(root) = build(&mut nodes, own, from, &of_face, &mut work) {
                roots.push(root);
            }
            from += run.len();
        }
        let bits = areas.into_iter().zip(&roots).map(|(area, root)| {
            let node: &Node = &nodes[*root as usize];
            let first = order[node.items[0] as usize];
            Bit {
                area,
                ends: node.bounds(),
                from: points[corners[first as usize][0] as usize],
            }
        });
        let drawn = Drawn {
            bits: bits.collect(),
            faces: order.len(),
            looks: work.looks,
        };
        let of_point = (0..points.len() as u32).map(|point| of_root[joints.root(point).0 as usize]);
        let space = Self {
            bits: of_point.collect(),
            points,
            corners,
            order,
            nodes,
            roots,
        };
        (space, drawn)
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

    /// How many faces of a bit a ray goes through.
    fn crossings(
        &self,
        bit: u32,
        from: DVec3,
        along: DVec3,
        work: &mut Work,
    ) -> Result<usize, Cut> {
        let mut count = 0;
        let mut next = vec![self.roots[bit as usize]];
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

    /// How far a bit is from one of another part: nothing when they are nearer than `touch`. Whatever else is
    /// known: it is the same in any model that has the two.
    fn far(
        &self,
        other: &Self,
        [one, two]: [u32; 2],
        touch: f64,
        work: &mut Work,
    ) -> Result<f64, Cut> {
        let mut best = f64::INFINITY;
        let mut next = vec![[self.roots[one as usize], other.roots[two as usize]]];
        while let Some([one, two]) = next.pop() {
            work.look()?;
            let (a, b) = (&self.nodes[one as usize], &other.nodes[two as usize]);
            if gap(a.bounds(), b.bounds()) >= best {
                continue;
            }
            let pairs = match (a.inside, b.inside) {
                (None, None) => {
                    for &face in self.faces_of(a) {
                        let triangle = self.triangle(face);
                        for &across in other.faces_of(b) {
                            work.look()?;
                            best = best.min(between(&triangle, &other.triangle(across)));
                        }
                    }
                    if best <= touch {
                        return Ok(0.0);
                    }
                    continue;
                }
                // The larger box is opened, or the only one that can be.
                (Some([x, y]), None) => [[x, two], [y, two]],
                (Some([x, y]), Some(_)) if a.size() >= b.size() => [[x, two], [y, two]],
                (_, Some([x, y])) => [[one, x], [one, y]],
            };
            let far = |[one, two]: [u32; 2]| {
                let (a, b) = (&self.nodes[one as usize], &other.nodes[two as usize]);
                gap(a.bounds(), b.bounds())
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

/// A part that is drawn, by its rank among them, and one of its bits.
type OfPart = (u32, u32);

/// What is looked at of a model, from what is known of its parts.
struct Looking<'a> {
    model: &'a Model,
    checking: &'a Checking<'a>,
    /// Those that draw something, by their places in the model.
    parts: Vec<usize>,
    /// The number of each, and its bits.
    drawn: Vec<(u64, Arc<Drawn>)>,
    /// The faces of those that had to be looked at.
    spaces: Vec<Option<Space>>,
    known: &'a mut OfParts<Key, Drawn, OfTwo>,
    /// Nearer than this, in metres, two points are one, and two faces touch.
    touch: f64,
    work: Work,
    is_given_up: bool,
}

/// Two parts, by their ranks, the first one first, and their bits that share a point.
type Joined = ([usize; 2], Arc<[[u32; 2]]>);

/// Two parts that are not known, as they are looked at.
#[derive(Default)]
struct Unknown {
    joined: Vec<[u32; 2]>,
    looks: usize,
}

impl Looking<'_> {
    /// `objects` and `allowed` are those of all the parts of the model.
    fn all(&mut self, objects: &[u32], allowed: &[Option<Allows>]) -> Result<Apart, Cut> {
        let looks = self.drawn.iter().map(|(_, drawn)| drawn.looks);
        self.work.take(looks.sum())?;
        // All the bits, one part after the other.
        let mut starts = vec![0_u32];
        let mut bits: Vec<OfPart> = Vec::new();
        for (part, (_, drawn)) in (0..).zip(&self.drawn) {
            bits.extend((0..drawn.bits.len() as u32).map(|bit| (part, bit)));
            starts.push(bits.len() as u32);
        }
        let mut joints = Groups::new(bits.len());
        for ([one, other], joined) in self.joined()? {
            for [a, b] in joined.iter() {
                joints.join(starts[one] + a, starts[other] + b, false);
            }
        }
        // By their pieces, in the order of the first bit of each, those of a part together.
        let mut order: Vec<(u32, u32)> = (0..bits.len() as u32)
            .map(|bit| (joints.root(bit).0, bit))
            .collect();
        order.sort_unstable();
        let runs = || order.chunk_by(|a, b| a.0 == b.0);
        if runs().count() > MOST_PIECES {
            return Ok(Apart::not_looked_at(Unseen::Pieces));
        }
        let mut whole = Whole::default();
        let mut pieces = Vec::new();
        for run in runs() {
            let own: Vec<OfPart> = run.iter().map(|(_, bit)| bits[*bit as usize]).collect();
            pieces.push(self.piece(&own, objects, allowed));
            whole.add(own, &self.drawn, &mut self.work)?;
        }
        for (index, piece) in (0..).zip(&mut pieces) {
            let [low, high] = whole.bounds_of(index);
            piece.middle = (low + high) / 2.0;
        }
        let of_piece: Vec<u32> = pieces.iter().map(|piece| piece.object).collect();
        let (ways, own) = whole.join(&of_piece, self)?;
        Ok(Apart {
            pieces,
            ways,
            own,
            unseen: None,
        })
    }

    /// What is said of a piece, but its place. `bits` are its own, those of a part together.
    fn piece(&self, bits: &[OfPart], objects: &[u32], allowed: &[Option<Allows>]) -> Piece {
        let mut piece = Piece {
            part: NONE,
            area: 0.0,
            object: NONE,
            allows: None,
            middle: Vec3::ZERO,
        };
        let mut most = 0.0;
        for run in bits.chunk_by(|a, b| a.0 == b.0) {
            let part = self.parts[run[0].0 as usize];
            let surface: f64 = run.iter().map(|bit| self.bit(*bit).area).sum();
            piece.area += surface;
            if surface > most {
                most = surface;
                piece.part = part as u32;
            }
            if let Some(says) = allowed.get(part).copied().flatten() {
                // The longest wins, whichever part comes first; the part named is the first of two that say as much.
                let known = &mut piece.allows;
                if known.is_none_or(|it| (says.far, it.by) > (it.far, says.by)) {
                    *known = Some(says);
                }
            }
        }
        piece.object = objects.get(piece.part as usize).copied().unwrap_or(NONE);
        piece
    }

    fn bit(&self, (part, bit): OfPart) -> &Bit {
        &self.drawn[part as usize].1.bits[bit as usize]
    }

    /// The faces of a part, looked at when they were not.
    fn see(&mut self, part: usize) {
        if self.spaces[part].is_none() {
            let surfaces = surfaces(self.model, self.parts[part]);
            self.spaces[part] = Some(Space::of(&surfaces, self.touch).0);
        }
    }

    /// Asked before two parts are looked at, for want of being known.
    fn go_on(&mut self) -> Result<(), Cut> {
        self.is_given_up = self.checking.go_on().is_none();
        if self.is_given_up { Err(Cut) } else { Ok(()) }
    }

    /// The bits of two parts that share a point.
    fn joined(&mut self) -> Result<Vec<Joined>, Cut> {
        let mut found = Vec::new();
        let mut unknown: HashMap<[u32; 2], Unknown> = HashMap::new();
        for [one, other] in self.near()? {
            let pair = Pair {
                parts: [one, other].map(|part| self.drawn[part as usize].0),
                pieces: [0; 2],
            };
            let known = self.known.pair(&pair).and_then(|it| it.joined.as_ref());
            if let Some((joined, looks)) = known {
                self.work.take(*looks)?;
                if !joined.is_empty() {
                    found.push(([one, other].map(|part| part as usize), joined.clone()));
                }
            } else {
                unknown.insert([one, other], Unknown::default());
            }
        }
        self.join_points(&mut unknown)?;
        let mut unknown: Vec<_> = unknown.into_iter().collect();
        unknown.sort_unstable_by_key(|(pair, _)| *pair);
        for (pair, mut new) in unknown {
            self.known.looks_at_two();
            new.joined.sort_unstable();
            new.joined.dedup();
            let joined: Arc<[[u32; 2]]> = new.joined.into();
            let of_two = Pair {
                parts: pair.map(|part| self.drawn[part as usize].0),
                pieces: [0; 2],
            };
            if let Some(kept) = self.known.keep(of_two) {
                kept.joined = Some((joined.clone(), new.looks));
            }
            if !joined.is_empty() {
                found.push((pair.map(|part| part as usize), joined));
            }
        }
        Ok(found)
    }

    /// Finds the points that the pairs of `unknown` share, all of these pairs in one grid. A look is a point of the
    /// first part that is around one of the second: how many there are goes by the two parts alone.
    fn join_points(&mut self, unknown: &mut HashMap<[u32; 2], Unknown>) -> Result<(), Cut> {
        let mut parts: Vec<u32> = unknown.keys().copied().flatten().collect();
        parts.sort_unstable();
        parts.dedup();
        let mut grid = Points::new(self.touch);
        // The part of each point of the grid, and its bit.
        let mut of_point: Vec<OfPart> = Vec::new();
        for &part in &parts {
            self.go_on()?;
            self.see(part as usize);
            let Some(space) = &self.spaces[part as usize] else {
                continue;
            };
            let work = &mut self.work;
            for (place, &bit) in space.points.iter().zip(&space.bits) {
                let done = grid.beside(*place, |at, is_near| {
                    let (first, joined) = of_point[at as usize];
                    let Some(new) = unknown.get_mut(&[first, part]) else {
                        return ControlFlow::Continue(());
                    };
                    new.looks += 1;
                    if is_near && bit != NONE && joined != NONE {
                        new.joined.push([joined, bit]);
                    }
                    match work.look() {
                        Ok(()) => ControlFlow::Continue(()),
                        Err(cut) => ControlFlow::Break(cut),
                    }
                });
                if let ControlFlow::Break(cut) = done {
                    return Err(cut);
                }
                // Those of its own part are not looked for: it is put there after them all.
                of_point.push((part, bit));
                grid.put(*place);
            }
        }
        Ok(())
    }

    /// The pairs of parts whose boxes are near enough for them to share a point, by the ranks of the parts, the
    /// first one first.
    fn near(&mut self) -> Result<Vec<[u32; 2]>, Cut> {
        let around = |part: u32| {
            let bits = self.drawn[part as usize].1.bits.iter();
            let nothing = [Vec3::INFINITY, Vec3::NEG_INFINITY];
            bits.fold(nothing, |[low, high], bit| {
                [low.min(bit.ends[0]), high.max(bit.ends[1])]
            })
        };
        let around: Vec<[Vec3; 2]> = (0..self.drawn.len() as u32).map(around).collect();
        let is_there = |part: &u32| self.drawn[*part as usize].1.faces > 0;
        let mut order: Vec<u32> = (0..around.len() as u32).filter(is_there).collect();
        let mut pairs = Vec::new();
        if order.is_empty() {
            return Ok(pairs);
        }
        let work = &mut self.work;
        let mut nodes = Vec::new();
        let ends = |part: u32| around[part as usize];
        build(&mut nodes, &mut order, 0, &ends, work)?;
        for &part in &order {
            let own = ends(part);
            let mut next = vec![0_u32];
            while let Some(node) = next.pop() {
                work.look()?;
                let node = &nodes[node as usize];
                if gap(own, node.bounds()) > self.touch {
                    continue;
                }
                if let Some(inside) = node.inside {
                    next.extend(inside);
                    continue;
                }
                for &other in &order[node.items[0] as usize..node.items[1] as usize] {
                    if part < other && gap(own, ends(other)) <= self.touch {
                        work.look()?;
                        pairs.push([part, other]);
                    }
                }
            }
        }
        Ok(pairs)
    }

    /// How far two bits are, the first one of the model first.
    fn far(&mut self, bits: [OfPart; 2]) -> Result<f64, Cut> {
        let of_two = self.pair(bits);
        let known = self.known.pair(&of_two).and_then(|it| it.far);
        if let Some((far, looks)) = known {
            self.work.take(looks)?;
            return Ok(far);
        }
        self.go_on()?;
        let [one, other] = bits.map(|(part, _)| part as usize);
        self.see(one);
        self.see(other);
        let (Some(space), Some(across)) = (&self.spaces[one], &self.spaces[other]) else {
            return Ok(f64::INFINITY);
        };
        self.known.looks_at_two();
        let before = self.work.looks;
        let far = space.far(across, of_two.pieces, self.touch, &mut self.work)?;
        if let Some(kept) = self.known.keep(of_two) {
            kept.far = Some((far, self.work.looks - before));
        }
        Ok(far)
    }

    /// How many faces of the second bit each of the [`RAYS`] from the first one goes through.
    fn crossed(&mut self, bits: [OfPart; 2]) -> Result<[usize; 3], Cut> {
        let of_two = self.pair(bits);
        let known = self.known.pair(&of_two).and_then(|it| it.crossed);
        if let Some((crossed, looks)) = known {
            self.work.take(looks)?;
            return Ok(crossed);
        }
        self.go_on()?;
        let from = self.bit(bits[0]).from.as_dvec3();
        let part = bits[1].0 as usize;
        self.see(part);
        let Some(space) = &self.spaces[part] else {
            return Ok([0; 3]);
        };
        self.known.looks_at_two();
        let before = self.work.looks;
        let mut crossed = [0; 3];
        for (count, along) in crossed.iter_mut().zip(RAYS) {
            *count = space.crossings(bits[1].1, from, along, &mut self.work)?;
        }
        if let Some(kept) = self.known.keep(of_two) {
            kept.crossed = Some((crossed, self.work.looks - before));
        }
        Ok(crossed)
    }

    fn pair(&self, bits: [OfPart; 2]) -> Pair {
        Pair {
            parts: bits.map(|(part, _)| self.drawn[part as usize].0),
            pieces: bits.map(|(_, bit)| bit),
        }
    }
}

/// The pieces of a model, and a tree of boxes around the bits of each.
#[derive(Default)]
struct Whole {
    /// Those of a piece follow each other.
    bits: Vec<OfPart>,
    /// The first bit of each piece: the tree changes their order.
    firsts: Vec<OfPart>,
    nodes: Vec<Node>,
    /// The first box of each piece.
    roots: Vec<u32>,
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

/// What is to be looked at: how far it is at least, whether it is a thing and not a box, and which one it is. The
/// nearest goes first, and a box before a thing that is as near: things come in one order whatever the boxes, and what
/// is not near is not asked for because a tree is another one. A distance is never under 0, so its bits
/// have its order.
type Next<T> = BinaryHeap<Reverse<(u64, bool, T)>>;

impl Whole {
    /// One more piece, with its bits.
    fn add(
        &mut self,
        bits: Vec<OfPart>,
        drawn: &[(u64, Arc<Drawn>)],
        work: &mut Work,
    ) -> Result<(), Cut> {
        let from = self.bits.len();
        let ends = |at: u32| {
            let (part, bit) = bits[at as usize];
            drawn[part as usize].1.bits[bit as usize].ends
        };
        let mut order: Vec<u32> = (0..bits.len() as u32).collect();
        let root = build(&mut self.nodes, &mut order, from, &ends, work)?;
        self.roots.push(root);
        self.firsts.push(bits[0]);
        self.bits.extend(order.iter().map(|at| bits[*at as usize]));
        Ok(())
    }

    /// Finds the shortest ways between the pieces, then between those of each object, when they are of more than
    /// one.
    fn join(
        &self,
        objects: &[u32],
        looking: &mut Looking,
    ) -> Result<(Vec<Way>, Option<Vec<Way>>), Cut> {
        let count = self.roots.len();
        let mut ways = Vec::with_capacity(count.saturating_sub(1));
        let all: Vec<u32> = (0..count as u32).collect();
        // Where each piece is among those that are joined.
        let mut local = vec![NONE; count];
        self.join_some(
            &all,
            &mut local,
            &mut Groups::new(count),
            &mut ways,
            looking,
        )?;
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
            self.join_some(pieces, &mut local, &mut groups, &mut own, looking)?;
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
        looking: &mut Looking,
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
        let work = &mut looking.work;
        build(&mut pieces.nodes, &mut pieces.order, 0, &of_piece, work)?;
        self.inside(&pieces, groups, ways, looking)?;
        self.nearest(&pieces, groups, ways, looking)
    }

    fn bounds_of(&self, piece: u32) -> [Vec3; 2] {
        self.nodes[self.roots[piece as usize] as usize].bounds()
    }

    fn bits_of(&self, node: &Node) -> &[OfPart] {
        &self.bits[node.items[0] as usize..node.items[1] as usize]
    }

    /// Joins each piece to those it is inside.
    fn inside(
        &self,
        pieces: &Pieces<'_>,
        groups: &mut Groups,
        ways: &mut Vec<Way>,
        looking: &mut Looking,
    ) -> Result<(), Cut> {
        for &piece in pieces.some {
            let own = self.bounds_of(piece);
            let mut next = vec![0];
            while let Some(node) = next.pop() {
                looking.work.look()?;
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
                        && self.is_inside(piece, other, looking)?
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

    fn is_inside(&self, piece: u32, other: u32, looking: &mut Looking) -> Result<bool, Cut> {
        let first = self.firsts[piece as usize];
        let from = looking.bit(first).from.as_dvec3();
        let goes_by = |ends: [Vec3; 2]| RAYS.iter().any(|ray| meets(ends, from, *ray).is_some());
        let mut crossed = [0; 3];
        let mut next = vec![self.roots[other as usize]];
        while let Some(node) = next.pop() {
            looking.work.look()?;
            let node = &self.nodes[node as usize];
            if !goes_by(node.bounds()) {
                continue;
            }
            if let Some(inside) = node.inside {
                next.extend(inside);
                continue;
            }
            for &bit in self.bits_of(node) {
                if goes_by(looking.bit(bit).ends) {
                    let more = looking.crossed([first, bit])?;
                    crossed = [0, 1, 2].map(|ray| crossed[ray] + more[ray]);
                }
            }
        }
        Ok(crossed.iter().all(|count| !count.is_multiple_of(2)))
    }

    /// Each group takes the shortest way to another one, until there is one group.
    fn nearest(
        &self,
        pieces: &Pieces<'_>,
        groups: &mut Groups,
        ways: &mut Vec<Way>,
        looking: &mut Looking,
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
            let mut next: Next<u32> = BinaryHeap::new();
            for (&piece, &group) in pieces.some.iter().zip(&root) {
                let shortest = &mut best[place(group)];
                let own = self.bounds_of(piece);
                next.clear();
                next.push(Reverse((0, false, 0)));
                while let Some(Reverse((far, is_piece, at))) = next.pop() {
                    looking.work.look()?;
                    let nearest = shortest.map_or(f64::INFINITY, |way| way.far);
                    if f64::from_bits(far) >= nearest {
                        break;
                    }
                    if is_piece {
                        let far = self.between([piece, at], nearest, looking)?;
                        if far < nearest {
                            *shortest = Some(Way {
                                far,
                                pieces: [piece, at],
                            });
                        }
                        continue;
                    }
                    if of_box[at as usize] == group {
                        continue;
                    }
                    let node = &pieces.nodes[at as usize];
                    let far = |bounds: [Vec3; 2]| gap(own, bounds).to_bits();
                    if let Some(inside) = node.inside {
                        let inside = inside.map(|node| {
                            let far = far(pieces.nodes[node as usize].bounds());
                            Reverse((far, false, node))
                        });
                        next.extend(inside);
                        continue;
                    }
                    let items = &pieces.order[node.items[0] as usize..node.items[1] as usize];
                    let others = items.iter().filter(|&&other| root[place(other)] != group);
                    next.extend(
                        others.map(|&other| Reverse((far(self.bounds_of(other)), true, other))),
                    );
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
    fn between(&self, pieces: [u32; 2], bound: f64, looking: &mut Looking) -> Result<f64, Cut> {
        let mut best = bound;
        let roots = pieces.map(|piece| self.roots[piece as usize]);
        // Two boxes of the pieces, or two of their bits.
        let mut next: Next<[OfPart; 2]> = BinaryHeap::new();
        next.push(Reverse((0, false, roots.map(|root| (root, 0)))));
        while let Some(Reverse((far, are_bits, two))) = next.pop() {
            looking.work.look()?;
            if f64::from_bits(far) >= best {
                break;
            }
            if are_bits {
                best = best.min(looking.far(two)?);
                continue;
            }
            let [one, other] = two.map(|(node, _)| node);
            let (a, b) = (&self.nodes[one as usize], &self.nodes[other as usize]);
            let pairs = match (a.inside, b.inside) {
                (None, None) => {
                    for &bit in self.bits_of(a) {
                        for &across in self.bits_of(b) {
                            looking.work.look()?;
                            let far = gap(looking.bit(bit).ends, looking.bit(across).ends);
                            let two = [bit.min(across), bit.max(across)];
                            next.push(Reverse((far.to_bits(), true, two)));
                        }
                    }
                    continue;
                }
                // The larger box is opened, or the only one that can be.
                (Some([x, y]), None) => [[x, other], [y, other]],
                (Some([x, y]), Some(_)) if a.size() >= b.size() => [[x, other], [y, other]],
                (_, Some([x, y])) => [[one, x], [one, y]],
            };
            next.extend(pairs.map(|pair| {
                let [a, b] = pair.map(|node| self.nodes[node as usize].bounds());
                Reverse((gap(a, b).to_bits(), false, pair.map(|node| (node, 0))))
            }));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checking::KnownMeshes;
    use crate::known_parts::KnownParts;
    use crate::known_parts::yard::{numbers, row};

    /// What is known takes the looks it took: the bound is met by the same models, whatever is known.
    #[test]
    fn a_model_takes_as_many_looks_as_with_nothing_known() {
        let model = row(6);
        let (numbers, facts) = (numbers(&model), Facts::default());
        let checking = Checking {
            known: &KnownMeshes::default(),
            parts: &KnownParts::default(),
            numbers: &numbers,
            still_wanted: &|| true,
        };
        let within = |known: &mut Known, looks: usize| {
            known.ends.begin();
            known.parts.begin();
            let apart = look(&model, &facts, &checking, known, |_| looks);
            apart.expect("it is wanted")
        };
        let mut known = Known::default();
        let whole = within(&mut known, usize::MAX);
        assert_eq!((whole.unseen, whole.pieces.len()), (None, 6));
        // The least that is enough for it, with nothing known.
        let is_enough = |looks: usize| within(&mut Known::default(), looks).unseen.is_none();
        let (mut short, mut enough) = (0, 1_000_000);
        assert!(is_enough(enough) && !is_enough(short));
        while enough - short > 1 {
            let middle = (short + enough) / 2;
            match is_enough(middle) {
                true => enough = middle,
                false => short = middle,
            }
        }
        let looked = known.looked();
        assert_eq!(within(&mut known, enough), whole);
        assert_eq!(within(&mut known, short).unseen, Some(Unseen::Work));
        assert_eq!(known.looked(), looked);
    }
}
