//! What the points of a script hold together: how far each is from its parts, and which piece of a broken part
//! carries it. `docs/fixings.md` says it for whoever writes one.
//!
//! All is measured to the triangles, in the space of the part, in metres. Those of a part have a tree of boxes
//! around them, that of [`apart`](crate::apart): some hundred points may be on a part of some hundred thousand
//! triangles.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use glam::{DMat3, DVec3, Vec3};
use serde::Serialize;

use crate::Model;
use crate::apart::{Node, RAYS, Work, build, crosses, meets};
use crate::changes::{Changes, Looks, Piece, Places};
use crate::engine::breaks::is_gone;
use crate::made_of::{End, Fixing, MadeOf};
use crate::masks::space::{Triangle, to_segment};
use crate::project;
use crate::report::{Finding, FindingKind, quoted};
use crate::shape::Groups;
use crate::solids::{Broken, Budget, Refusal};

/// How far a point may be from the surface of a part that it holds, in metres.
pub const REACH: f64 = 0.01;
/// What the numbers of a mesh are worth, in metres: a point nearer than this to a surface is on it.
const ROUNDING: f64 = 1e-6;
/// Two pieces are as near when they are not farther apart than this: points of a shape nearer than that are made one.
const ALIKE: f64 = 1e-5;
/// Another piece that is nearer than this to be taken makes a point ambiguous.
const DOUBT: f64 = 1e-3;

/// The bytes that the identities of the parts may take: as many as in a build.
const MOST_NAMES: usize = 16 << 20;

/// A triangle, with the number of its piece.
pub(crate) type Face = (u32, [Vec3; 3]);

/// Triangles that points are measured to, each of a piece of its part.
pub struct Near {
    triangles: Vec<Face>,
    order: Vec<u32>,
    nodes: Vec<Node>,
    /// Whether each piece is closed, as it is known: else it is looked at once a point may be in it.
    is_closed: bool,
    closed: OnceCell<Vec<bool>>,
}

/// The piece that carries an end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carrier {
    /// Its number in its part.
    pub piece: u32,
    /// The nearest other one, when a hair decides between the two.
    pub beside: Option<u32>,
}

impl Near {
    fn new(triangles: Vec<Face>, is_closed: bool) -> Self {
        let is_there = |(_, corners): &Face| corners.iter().all(|it| it.is_finite());
        let triangles: Vec<_> = triangles.into_iter().filter(is_there).collect();
        let mut order: Vec<u32> = (0..triangles.len() as u32).collect();
        let mut nodes = Vec::new();
        if !triangles.is_empty() {
            let bounds = |at: u32| {
                let [a, b, c] = triangles[at as usize].1;
                [a.min(b).min(c), a.max(b).max(c)]
            };
            // Its work has no end: nothing stops it.
            let _ = build(&mut nodes, &mut order, 0, &bounds, &mut Work::endless());
        }
        Self {
            triangles,
            order,
            nodes,
            is_closed,
            closed: OnceCell::new(),
        }
    }

    /// The triangles of the pieces of a part, each with its number.
    pub(crate) fn of_pieces(triangles: Vec<Face>) -> Self {
        Self::new(triangles, true)
    }

    /// Those of a part that was just broken: the same ones as the file of a build has.
    pub fn of_broken(broken: &Broken) -> Result<Self, Refusal> {
        let mut triangles = Vec::new();
        for (number, piece) in (0..).zip(&broken.pieces) {
            // A piece is less than its shape, which was in such a budget.
            for (_, surface) in piece.shape.surfaces(|_| None, &mut Budget::default())? {
                let corners = surface.triangles.iter();
                let corners = corners.map(|it| it.map(|corner| surface.positions[corner as usize]));
                triangles.extend(corners.map(|corners| (number, corners)));
            }
        }
        Ok(Self::of_pieces(triangles))
    }

    fn triangle(&self, at: usize) -> Triangle {
        let corners = self.triangles[at].1.map(|corner| corner.as_dvec3());
        let [a, b, c] = corners;
        Triangle {
            corners,
            normal: (b - a).cross(c - a).normalize_or_zero(),
        }
    }

    fn items(&self, node: &Node) -> impl Iterator<Item = usize> + '_ {
        let [from, to] = node.items.map(|it| it as usize);
        self.order[from..to].iter().map(|&at| at as usize)
    }

    /// How far the pieces are, but for those that are farther than the nearest one by more than `farther`.
    fn around(&self, point: DVec3, farther: f64) -> BTreeMap<u32, f64> {
        let mut found: BTreeMap<u32, f64> = BTreeMap::new();
        let mut best = f64::INFINITY;
        let mut next: Vec<u32> = (!self.nodes.is_empty()).then_some(0).into_iter().collect();
        while let Some(node) = next.pop() {
            let node = &self.nodes[node as usize];
            if away(point, node.bounds()) > best + farther {
                continue;
            }
            if let Some([one, other]) = node.inside {
                let far = |node: u32| away(point, self.nodes[node as usize].bounds());
                // The nearer one last, to be looked at first.
                next.extend(match far(one) < far(other) {
                    true => [other, one],
                    false => [one, other],
                });
                continue;
            }
            for at in self.items(node) {
                let far = distance(point, &self.triangle(at));
                best = best.min(far);
                let known = found.entry(self.triangles[at].0).or_insert(far);
                *known = known.min(far);
            }
        }
        found.retain(|_, far| *far <= best + farther);
        found
    }

    /// The pieces that a point is inside of, by their numbers. An open shape has no inside.
    fn holders(&self, point: DVec3) -> Vec<u32> {
        let found = self.crossed(point, |_| true);
        if self.is_closed || found.is_empty() {
            return found;
        }
        let closed = self.closed.get_or_init(|| closed(&self.triangles));
        self.crossed(point, |at| closed[at])
    }

    /// Those that rays from a point leave more often than they enter, by two rays of three: one of them may go
    /// along a side. A part of two shapes, one in the other, is left twice.
    fn crossed(&self, point: DVec3, counts: impl Fn(usize) -> bool) -> Vec<u32> {
        let mut rays: BTreeMap<u32, usize> = BTreeMap::new();
        for along in RAYS {
            let mut left: BTreeMap<u32, i64> = BTreeMap::new();
            let mut next: Vec<u32> = (!self.nodes.is_empty()).then_some(0).into_iter().collect();
            while let Some(node) = next.pop() {
                let node = &self.nodes[node as usize];
                if !meets(node.bounds(), point, along) {
                    continue;
                }
                if let Some(inside) = node.inside {
                    next.extend(inside);
                    continue;
                }
                for at in self.items(node).filter(|&at| counts(at)) {
                    let triangle = self.triangle(at);
                    let is_left = triangle.normal.dot(along) > 0.0;
                    if crosses(triangle, point, along) {
                        let piece = left.entry(self.triangles[at].0).or_default();
                        *piece += if is_left { 1 } else { -1 };
                    }
                }
            }
            for (piece, _) in left.into_iter().filter(|(_, left)| *left != 0) {
                *rays.entry(piece).or_default() += 1;
            }
        }
        let held = rays.into_iter().filter(|(_, rays)| *rays > 1);
        held.map(|(piece, _)| piece).collect()
    }

    /// How far an end is from all of them: nothing inside.
    fn far(&self, point: DVec3) -> f64 {
        if !self.holders(point).is_empty() {
            return 0.0;
        }
        let near = self.around(point, 0.0);
        near.into_values().fold(f64::INFINITY, f64::min)
    }

    /// The piece that carries an end of this part. A piece that holds the point comes before any other one, however
    /// near, then the nearest. None when there is no piece.
    pub fn carrier(&self, end: &End) -> Option<Carrier> {
        self.carrier_at(DVec3::from_array(end.place.at()))
    }

    fn carrier_at(&self, point: DVec3) -> Option<Carrier> {
        let mut near = self.around(point, ALIKE + DOUBT);
        // On the surface of a piece, it is not in it.
        let is_in = |piece: &u32| near.get(piece).is_none_or(|far| *far > ROUNDING);
        let holders: Vec<u32> = self.holders(point).into_iter().filter(is_in).collect();
        let nearest = near.values().copied().fold(f64::INFINITY, f64::min);
        // They are in the order of their numbers.
        let piece = match holders.first() {
            Some(&piece) => piece,
            None => {
                let mut near = near.iter();
                *near.find(|(_, far)| **far <= nearest + ALIKE)?.0
            }
        };
        near.extend(holders.iter().map(|&piece| (piece, 0.0)));
        let far = near.remove(&piece)?;
        let others = near.into_iter().filter(|(_, other)| *other < far + DOUBT);
        let beside = others.min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        Some(Carrier {
            piece,
            beside: beside.map(|(piece, _)| piece),
        })
    }
}

/// How far a point is from a box: nothing inside.
fn away(point: DVec3, [min, max]: [Vec3; 2]) -> f64 {
    let (low, high) = (min.as_dvec3() - point, point - max.as_dvec3());
    low.max(high).max(DVec3::ZERO).length()
}

fn distance(point: DVec3, triangle: &Triangle) -> f64 {
    if triangle.normal != DVec3::ZERO {
        return triangle.to_point(point);
    }
    // It is a line, or a point.
    let sides = [0, 1, 2].map(|side| to_segment(point, triangle.side(side)));
    sides.into_iter().fold(f64::INFINITY, f64::min)
}

/// For each triangle, whether what it is joined to is closed: another one goes along each side the other way.
fn closed(triangles: &[Face]) -> Vec<bool> {
    let mut places: HashMap<[u32; 3], u32> = HashMap::new();
    let mut place = |corner: Vec3| {
        let next = places.len() as u32;
        // -0 is 0.
        let bits = (corner + Vec3::ZERO).to_array().map(f32::to_bits);
        *places.entry(bits).or_insert(next)
    };
    let corners: Vec<[u32; 3]> = (triangles.iter())
        .map(|(_, corners)| corners.map(&mut place))
        .collect();
    let mut groups = Groups::new(places.len());
    let mut sides: HashMap<[u32; 2], i64> = HashMap::new();
    for &[a, b, c] in &corners {
        groups.join(a, b, false);
        groups.join(a, c, false);
        for [from, to] in [[a, b], [b, c], [c, a]] {
            if from != to {
                let way = if from < to { 1 } else { -1 };
                *sides.entry([from.min(to), from.max(to)]).or_default() += way;
            }
        }
    }
    let open = sides.iter().filter(|(_, ways)| **ways != 0);
    let open: HashSet<u32> = open.map(|(side, _)| groups.root(side[0]).0).collect();
    let is_closed = |corners: &[u32; 3]| !open.contains(&groups.root(corners[0]).0);
    corners.iter().map(is_closed).collect()
}

/// Why a fixing does not hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    TooFar,
    Hidden,
}

/// A fixing that does not hold, and what is said of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub reason: Reason,
    /// A sentence.
    pub what: String,
}

/// What is known of a fixing before anything is broken.
pub(crate) struct Judged {
    /// How far each part is. None for one that is hidden.
    pub far: Vec<Option<f64>>,
    pub left_out: Option<LeftOut>,
}

/// A mesh, the surfaces of it that are hidden, and the size of its part.
type Drawn = (usize, Vec<usize>, Option<[u64; 9]>);

/// Looks at the fixings of a model: the parts that share a mesh are measured to one tree.
pub(crate) struct Judge<'a> {
    model: &'a Model,
    made_of: &'a MadeOf,
    looks: Option<&'a Looks>,
    identities: &'a [String],
    known: HashMap<Drawn, Near>,
}

impl<'a> Judge<'a> {
    /// `looks` is what the parts of this very model look like, None when nothing changes them. `identities` are
    /// those of [`MadeOf::identities`].
    pub fn new(
        (model, made_of): (&'a Model, &'a MadeOf),
        looks: Option<&'a Looks>,
        identities: &'a [String],
    ) -> Self {
        Self {
            model,
            made_of,
            looks,
            identities,
            known: HashMap::new(),
        }
    }

    pub fn of(&mut self, fixing: &Fixing) -> Judged {
        let ends = fixing.ends.all();
        let far: Vec<Option<f64>> = ends.iter().map(|end| self.far(end)).collect();
        let root = root_of(self.model, self.made_of, fixing.point);
        let name = |part: usize| {
            quoted(&called(
                (self.model, self.made_of),
                self.identities,
                root,
                part,
            ))
        };
        let who = format!("the {} {}", fixing.what(), name(fixing.point));
        let hidden = ends.iter().zip(&far).find(|(_, far)| far.is_none());
        let is_point_hidden = self.looks.is_some_and(|looks| looks.hides(fixing.point));
        let left_out = if let Some((end, _)) = hidden {
            let part = name(end.part);
            Some((
                Reason::Hidden,
                format!("{who} is left out: a variant hides the part {part}"),
            ))
        } else if is_point_hidden {
            Some((
                Reason::Hidden,
                format!("{who} is left out: a variant hides its point"),
            ))
        } else {
            let far = ends.iter().zip(far.iter().flatten());
            let far: Vec<(usize, f64)> = (far.map(|(end, far)| (end.part, *far)))
                .filter(|(_, far)| *far > REACH + ROUNDING)
                .collect();
            // One without a triangle is farther than any.
            let bare = far.iter().find(|(_, far)| far.is_infinite()).copied();
            let far = bare.map_or(far, |bare| vec![bare]);
            let what = match far[..] {
                [] => None,
                [(part, far)] if far.is_infinite() => Some(format!(
                    "{who} holds the part {}, which has no triangle",
                    name(part)
                )),
                [(part, far)] => Some(format!(
                    "{who} is {} m from the part {}: {REACH} m at most. Move the point, or name the part that it is on",
                    metres(far),
                    name(part)
                )),
                [(one, first), (other, second), ..] => Some(format!(
                    "{who} is on neither of its parts: {} m from {} and {} m from {}, {REACH} m at most",
                    metres(first),
                    name(one),
                    metres(second),
                    name(other)
                )),
            };
            what.map(|what| (Reason::TooFar, what))
        };
        Judged {
            far,
            left_out: left_out.map(|(reason, what)| LeftOut { reason, what }),
        }
    }

    /// How far a part is from its end. None when nothing of it is seen.
    fn far(&mut self, end: &End) -> Option<f64> {
        let mesh = self.model.parts[end.part].mesh?;
        let surfaces = &self.model.meshes[mesh].surfaces;
        let mut hidden: Vec<usize> = Vec::new();
        if let Some(looks) = self.looks {
            let part = end.part;
            let drawn = surfaces.iter().filter(|it| !it.triangles.is_empty());
            if looks.hides(part) || is_gone(looks, part, drawn.map(|surface| surface.material)) {
                return None;
            }
            let is_hidden = |material| looks.of(Piece { part, material }).hidden;
            let all = surfaces.iter().enumerate();
            let all = all.filter(|(_, surface)| is_hidden(surface.material));
            hidden.extend(all.map(|(at, _)| at));
        }
        // Its lengths are those of the model, and not of its mesh.
        let bits = end.size.map(|size| size.to_cols_array().map(f64::to_bits));
        let sized = |place: DVec3| end.size.map_or(place, |size: DMat3| size * place);
        let key = (mesh, hidden, bits);
        let near = self.known.entry(key).or_insert_with_key(|(_, hidden, _)| {
            let seen = surfaces.iter().enumerate();
            let seen = seen.filter(|(at, _)| !hidden.contains(at));
            let triangles = seen.flat_map(|(_, surface)| {
                let corner = move |corner: u32| {
                    let place = surface.positions[corner as usize];
                    sized(place.as_dvec3()).as_vec3()
                };
                surface.triangles.iter().map(move |it| (0, it.map(corner)))
            });
            Near::new(triangles.collect(), false)
        });
        Some(near.far(sized(DVec3::from_array(end.place.at()))))
    }
}

/// The root of the model that has a part: the nearest occurrence around it, or itself.
pub(crate) fn root_of(model: &Model, made_of: &MadeOf, part: usize) -> usize {
    let mut at = part;
    loop {
        let is_given = made_of.parts.get(at).is_some_and(Option::is_some);
        match model.parts[at].parent {
            Some(parent) if !is_given => at = parent,
            _ => return at,
        }
    }
}

/// The way from the output of `root` to a part: the identity of a node of that output, then, when it is an occurrence,
/// that of a node of the output that it places, and so on. The last one is the part itself, the empty text for a
/// root.
pub(crate) fn path_to<'a>(
    (model, made_of): (&Model, &MadeOf),
    identities: &'a [String],
    root: usize,
    part: usize,
) -> Vec<&'a str> {
    let mut path: Vec<&str> = Vec::new();
    let mut at = part;
    loop {
        let is_given = made_of.parts.get(at).is_some_and(Option::is_some);
        if at == root || is_given {
            if path.is_empty() {
                path.push("");
            }
        } else if path.is_empty() {
            path.push(&identities[at]);
        }
        if at == root {
            break;
        }
        // What holds it has it under this name.
        if is_given {
            path.push(&identities[at]);
        }
        match model.parts[at].parent {
            Some(parent) => at = parent,
            None => break,
        }
    }
    path.reverse();
    path
}

/// The same in a sentence. A root has the name that its model gives it, wherever it is placed.
fn called(
    (model, made_of): (&Model, &MadeOf),
    identities: &[String],
    root: usize,
    part: usize,
) -> String {
    let path = path_to((model, made_of), identities, root, part);
    let steps: Vec<&str> = path.into_iter().filter(|step| !step.is_empty()).collect();
    if !steps.is_empty() {
        return steps.join("/");
    }
    let made_as = made_of.made_as.get(part).and_then(Option::as_deref);
    made_as.unwrap_or(&model.parts[part].name).to_owned()
}

/// A length that is too long, to the millimetre above it: it is never said to be the most that is allowed.
fn metres(far: f64) -> f64 {
    ((far - ROUNDING) * 1000.0).ceil() / 1000.0
}

/// That a hair decides which piece carries an end.
pub(crate) fn between(who: &str, part: &str, carrier: &Carrier) -> Option<String> {
    let Carrier { piece, beside } = carrier;
    let beside = beside.as_ref()?;
    Some(format!(
        "{who} is between the pieces {piece} and {beside} of the part {part}, and goes with {piece}: move the point, or give the matter another seed"
    ))
}

/// What is said of so many fixings, the first of them with this identity, in a project that turns `destruction` off.
pub fn turned_off(first: &Fixing, id: &str, count: usize) -> String {
    let id = quoted(id);
    let who = match count {
        1 => format!("the {} {id} is", first.what()),
        many => format!("{many} fixings, {id} first, are"),
    };
    let file = project::FILE;
    format!("{who} left out, as {file} says destruction = false")
}

/// What a fixing and the part of one of its ends are called, for [`between`].
pub(crate) fn names(
    (model, made_of): (&Model, &MadeOf),
    identities: &[String],
    fixing: &Fixing,
    end: &End,
) -> (String, String) {
    let root = root_of(model, made_of, fixing.point);
    let name = |part| quoted(&called((model, made_of), identities, root, part));
    let who = format!("the {} {}", fixing.what(), name(fixing.point));
    (who, name(end.part))
}

/// What an engine holds each part by, or their names when that takes too many bytes: a build is refused then.
fn identities_of(model: &Model, made_of: &MadeOf) -> Vec<String> {
    let mut left = MOST_NAMES;
    let identities = made_of.identities(model, &mut left);
    let names = || model.parts.iter().map(|part| part.name.clone()).collect();
    identities.unwrap_or_else(names)
}

/// What `ka validate` says of the fixings of a script, in a project that turns `destruction` on: those that hold
/// nothing. Nothing is broken for it.
pub fn findings(model: &Model, made_of: &MadeOf) -> Vec<Finding> {
    if made_of.fixings.is_empty() {
        return Vec::new();
    }
    // What a variant that is placed hides.
    let is_dressed = !model.dressed.is_empty();
    let looks = is_dressed.then(|| Places::of(model).looks(&Changes::default()));
    let identities = identities_of(model, made_of);
    let mut judge = Judge::new((model, made_of), looks.as_ref(), &identities);
    let found = made_of.fixings.iter().filter_map(|fixing| {
        let left_out = judge.of(fixing).left_out?;
        finding_of(&left_out, model.part_path(fixing.point), false)
    });
    found.collect()
}

/// What is said of one that is left out. Only of one that is too far, unless `all`: a variant that hides a part is
/// right.
fn finding_of(left_out: &LeftOut, path: String, all: bool) -> Option<Finding> {
    let kind = match left_out.reason {
        Reason::TooFar => FindingKind::HoldsNothing,
        Reason::Hidden if all => FindingKind::FixingLeftOut,
        Reason::Hidden => return None,
    };
    let finding = Finding::new(kind, path.clone(), left_out.what.clone());
    Some(finding.about(Some(path), None))
}

/// A fixing for whoever reads.
#[derive(Clone, Debug, Serialize)]
pub struct FixingFacts {
    /// Of its point.
    pub path: String,
    /// What an engine holds it by.
    pub id: String,
    pub role: Option<String>,
    /// Its parts, in the order of the script: one for an anchor.
    pub ends: Vec<EndFacts>,
    /// Whether what is at the other end is not in the model.
    pub outside: bool,
    /// Why it does not hold. None when it does.
    pub left_out: Option<Reason>,
    #[serde(skip)]
    pub what: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct EndFacts {
    pub path: String,
    /// In metres, to the micrometre: nothing inside. None for a part that is hidden, or that has no triangle.
    pub distance: Option<f64>,
    /// The number, in its part, of the piece that carries it. None when it was not asked, and when the part is not
    /// broken.
    pub piece: Option<u32>,
    /// The other piece, when a hair decides between the two.
    pub beside: Option<u32>,
}

/// The fixings of a model that `looks` dresses, without their pieces, in the order of [`MadeOf::fixings`].
pub fn facts(model: &Model, made_of: &MadeOf, looks: &Looks) -> Vec<FixingFacts> {
    if made_of.fixings.is_empty() {
        return Vec::new();
    }
    let identities = identities_of(model, made_of);
    let mut judge = Judge::new((model, made_of), Some(looks), &identities);
    let facts = made_of.fixings.iter().map(|fixing| {
        let Judged { far, left_out } = judge.of(fixing);
        let ends = fixing.ends.all().iter().zip(far);
        let ends = ends.map(|(end, far)| EndFacts {
            path: model.part_path(end.part),
            distance: far
                .filter(|far| far.is_finite())
                .map(|far| (far * 1e6).round() / 1e6),
            piece: None,
            beside: None,
        });
        FixingFacts {
            path: model.part_path(fixing.point),
            id: identities[fixing.point].clone(),
            role: made_of.roles[fixing.point].as_deref().map(str::to_owned),
            ends: ends.collect(),
            outside: fixing.ends.all().len() == 1,
            left_out: left_out.as_ref().map(|it| it.reason),
            what: left_out.map(|it| it.what),
        }
    });
    facts.collect()
}

impl FixingFacts {
    /// What is to be said of it once the parts are broken.
    pub fn findings(&self) -> Vec<Finding> {
        let (Some(reason), Some(what)) = (self.left_out, self.what.clone()) else {
            let who = format!(
                "the {} {}",
                if self.outside { "anchor" } else { "fixing" },
                quoted(&self.path)
            );
            let said = self.ends.iter().filter_map(|end| {
                let (piece, beside) = (end.piece?, end.beside);
                between(&who, &quoted(&end.path), &Carrier { piece, beside })
            });
            let finding = |what: String| {
                let path = self.path.clone();
                let finding = Finding::new(FindingKind::BetweenPieces, path.clone(), what);
                finding.about(Some(path), None)
            };
            return said.map(finding).collect();
        };
        let left_out = LeftOut { reason, what };
        let found = finding_of(&left_out, self.path.clone(), true);
        found.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solids::{Detail, cuboid};

    /// A box, of so many metres and around this place, whose triangles are of this piece.
    fn block(piece: u32, sides: [f64; 3], at: [f64; 3]) -> Vec<Face> {
        let budget = &mut Budget::default();
        let shape = cuboid(sides, 0.0, Detail::Fine, budget).unwrap();
        let surface = shape.moved(at).unwrap().surface(None, budget).unwrap();
        let corners = surface.triangles.iter();
        let corners = corners.map(|it| it.map(|corner| surface.positions[corner as usize]));
        corners.map(|corners| (piece, corners)).collect()
    }

    /// Of a metre, from `x` on.
    fn cube(piece: u32, x: f64) -> Vec<Face> {
        block(piece, [1.0; 3], [x + 0.5, 0.0, 0.0])
    }

    fn whole(triangles: Vec<Face>) -> Near {
        Near::new(triangles, false)
    }

    fn at(x: f64) -> DVec3 {
        // Along no side of a triangle.
        DVec3::new(x, 0.13, 0.21)
    }

    #[track_caller]
    fn carried(near: &Near, x: f64, piece: u32, beside: Option<u32>) {
        let found = near.carrier_at(at(x));
        assert_eq!(found, Some(Carrier { piece, beside }), "{x}");
    }

    #[test]
    fn a_point_is_on_a_part_up_to_the_tolerance() {
        let near = whole(cube(0, 0.0));
        let is_on = |x: f64| near.far(at(x)) <= REACH + ROUNDING;
        assert_eq!(near.far(at(0.5)), 0.0);
        assert!(is_on(1.0) && is_on(1.0 + REACH) && is_on(-REACH));
        assert!(!is_on(1.0 + REACH + 1e-5) && !is_on(-REACH - 1e-5));
        assert!((near.far(at(1.25)) - 0.25).abs() < 1e-9);
        // What is said of one that is too far is never the most that is allowed.
        assert_eq!(
            [metres(0.010_01), metres(0.034), metres(0.41)],
            [0.011, 0.034, 0.41]
        );
    }

    #[test]
    fn a_piece_that_holds_the_point_comes_before_any_other() {
        // The lowest number is that of the other one.
        let near = Near::of_pieces([cube(4, 0.0), cube(1, 1.0)].concat());
        carried(&near, 0.5, 4, None);
        carried(&near, 1.0 - 5e-6, 4, Some(1));
        carried(&near, 1.0 + 5e-6, 1, Some(4));
        // On the face that they share, neither holds it.
        carried(&near, 1.0, 1, Some(4));
        carried(&near, 1.0 - 5e-7, 1, Some(4));
        // Two that hold it are of one rank.
        let near = Near::of_pieces([cube(4, 0.0), cube(1, 0.25)].concat());
        carried(&near, 0.5, 1, Some(4));
    }

    #[test]
    fn pieces_that_are_as_near_are_told_by_the_lowest_number() {
        // 7.8125 mm apart, which 32 bits say to the last digit.
        let near = Near::of_pieces([cube(4, 0.0), cube(1, 1.007_812_5)].concat());
        let middle = 1.003_906_25;
        carried(&near, middle, 1, Some(4));
        // 0.008 mm nearer to the other one, then 0.012 mm.
        carried(&near, middle - 4e-6, 1, Some(4));
        carried(&near, middle - 6e-6, 4, Some(1));
        carried(&near, middle + 6e-6, 1, Some(4));
        // 0.98 mm nearer, then 1.02 mm: nothing is to be said any more.
        carried(&near, middle - 4.9e-4, 4, Some(1));
        carried(&near, middle - 5.1e-4, 4, None);
        assert_eq!(Near::of_pieces(Vec::new()).carrier_at(DVec3::ZERO), None);
    }

    #[test]
    fn a_long_piece_carries_its_end() {
        let long = block(0, [4.0, 1.0, 1.0], [2.0, 0.0, 0.0]);
        let short = block(1, [0.1, 1.0, 1.0], [4.05, 0.0, 0.0]);
        let near = Near::of_pieces([long, short].concat());
        // The middle of the small one is at 7 cm, and that of the long one at 2 m.
        carried(&near, 3.98, 0, None);
    }

    #[test]
    fn only_a_closed_shape_has_an_inside() {
        let is_in = |triangles: Vec<Face>| whole(triangles).far(at(0.5)) == 0.0;
        assert!(is_in(cube(0, 0.0)));
        // Without one of its faces, whichever way the rays go.
        for (axis, side) in [(0, 0.0), (0, 1.0), (1, -0.5), (1, 0.5), (2, -0.5), (2, 0.5)] {
            let mut open = cube(0, 0.0);
            open.retain(|(_, corners)| corners.iter().any(|it| it[axis] != side));
            assert_eq!(open.len(), 10, "{axis} {side}");
            assert!(!is_in(open), "{axis} {side}");
        }
        // One shape in another, as a beam in its wall.
        assert!(is_in([cube(0, 0.0), cube(0, 0.25)].concat()));
        // A hollow is not in what is around it.
        let mut hollow = block(0, [0.8; 3], [0.5, 0.0, 0.0]);
        hollow
            .iter_mut()
            .for_each(|(_, corners)| corners.swap(0, 1));
        assert!(!is_in([cube(0, 0.0), hollow].concat()));
    }

    #[test]
    fn a_triangle_that_is_a_point_is_only_there() {
        let point = Vec3::new(9.0, 0.0, 0.0);
        let near = whole([cube(0, 0.0), vec![(0, [point; 3])]].concat());
        assert!((near.far(at(1.25)) - 0.25).abs() < 1e-9);
    }
}
