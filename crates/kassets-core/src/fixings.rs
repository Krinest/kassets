//! What the points of a script hold together: how far each is from its parts, and which piece of a broken part
//! carries it. `docs/fixings.md` says it for whoever writes one.
//!
//! All is measured to the triangles, in the space of the part, in metres. Those of a part have a tree of boxes
//! around them, that of [`apart`](crate::apart): some hundred points may be on a part of some hundred thousand
//! triangles.

use std::cell::OnceCell;
use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::iter;
use std::mem;
use std::rc::Rc;

use glam::{DMat3, DVec3, Mat4, Vec3};
use serde::Serialize;

use crate::Model;
pub use crate::apart::{Cut, Work};
use crate::apart::{Node, RAYS, build, crosses, meets};
use crate::by_hand::standing::Puts;
use crate::changes::{Changes, Looks, Piece, Places};
use crate::engine::breaks::is_gone;
use crate::made_of::{End, Ends, Fixing, MadeOf, MovedByHand};
use crate::masks::space::{Triangle, to_segment};
use crate::project;
use crate::report::{Finding, FindingKind, LONGEST_NAME, quoted};
use crate::shape::Groups;
use crate::solids::{BrokenPart, Budget, Inside, Place, Refusal, grouped};

/// How far a point may be from the surface of a part that it holds, in metres.
pub const REACH: f64 = 0.01;
/// What the numbers of a mesh are worth, in metres: a point nearer than this to a surface is on it.
const ROUNDING: f64 = 1e-6;
/// Two pieces are as near when they are not farther apart than this: points of a shape nearer than that are made one.
const ALIKE: f64 = 1e-5;
/// Another piece that is nearer than this to be taken makes a point ambiguous.
const DOUBT: f64 = 1e-3;

/// The bytes that the identities of the parts may take: as many as in a build. What a command says of the fixings has
/// as many of its own.
const MOST_NAMES: usize = 16 << 20;

/// The most looks for all the models together. It is over what one alone may take, so it refuses nothing in a build,
/// which has them one by one: it is for a command, that a script could keep for hours with many models.
const MOST_LOOKS: usize = 2_000_000_000;

/// Why nothing is said of any model, whichever is met first.
const TOGETHER: &str = "the fixings are not looked at, as those of all that is placed take too long together, and a build may be refused: check the models one by one, or run ka export --all --plan in their project";

/// What mends fixings that take too long to look at.
const HOLD_LESS: &str = "hold parts of fewer triangles, or say fewer fixings on them";

/// Asked all along whether somebody still waits for what is found of the fixings: once it says no, it says no for good.
pub type GoOn = Rc<dyn Fn() -> bool>;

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
    /// The pieces that one shape was cut into there, two by two, the lower number first.
    cut: HashSet<[u32; 2]>,
}

/// The piece that carries an end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carrier {
    /// Its number in its part.
    pub piece: u32,
    /// The nearest other one, when a hair decides between the two.
    pub beside: Option<u32>,
    /// Whether one shape was cut between the two: the limit of two shapes is elsewhere with no seed.
    pub is_cut: bool,
}

impl Near {
    /// Its tree is in no count of looks: a part of its own asks for each, and the triangles of a model have a limit.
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
            let built = build(&mut nodes, &mut order, 0, &bounds, &mut Work::endless());
            built.unwrap_or_else(|Cut| unreachable!("its work has no end"));
        }
        Self {
            triangles,
            order,
            nodes,
            is_closed,
            closed: OnceCell::new(),
            cut: HashSet::new(),
        }
    }

    /// The triangles of the pieces of a part, each with its number, and the contacts that have some.
    pub(crate) fn of_pieces(triangles: Vec<Face>, cut: HashSet<[u32; 2]>) -> Self {
        Self {
            cut,
            ..Self::new(triangles, true)
        }
    }

    /// Those of a part that was just broken: the same ones as the file of a build has.
    pub fn of_broken(broken: &BrokenPart) -> Result<Self, Refusal> {
        let (mut triangles, mut cut) = (Vec::new(), HashSet::new());
        for (number, piece) in (0..).zip(&broken.pieces) {
            for bit in &piece.bits {
                cut.extend(bit.inside.iter().filter_map(|inside| match inside {
                    Inside::Contact(at) => Some(broken.contacts[*at as usize].pieces),
                    Inside::Joined | Inside::Other => None,
                }));
                // A bit is less than its shape, which was in such a budget.
                for (_, surface) in bit.shape.surfaces(|_| None, &mut Budget::default())? {
                    let place = |corner: u32| surface.positions[corner as usize];
                    let corners = surface.triangles.iter().map(|it| it.map(place));
                    triangles.extend(corners.map(|corners| (number, corners)));
                }
            }
        }
        Ok(Self::of_pieces(triangles, cut))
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
    fn around(
        &self,
        point: DVec3,
        farther: f64,
        work: &mut Work,
    ) -> Result<BTreeMap<u32, f64>, Cut> {
        let mut found: BTreeMap<u32, f64> = BTreeMap::new();
        let mut best = f64::INFINITY;
        let mut next: Vec<u32> = (!self.nodes.is_empty()).then_some(0).into_iter().collect();
        while let Some(node) = next.pop() {
            work.look()?;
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
                work.look()?;
                let far = distance(point, &self.triangle(at));
                best = best.min(far);
                let known = found.entry(self.triangles[at].0).or_insert(far);
                *known = known.min(far);
            }
        }
        found.retain(|_, far| *far <= best + farther);
        Ok(found)
    }

    /// The pieces that a point is inside of, by their numbers. An open shape has no inside.
    fn holders(&self, point: DVec3, work: &mut Work) -> Result<Vec<u32>, Cut> {
        let all = self.nodes.first();
        if all.is_none_or(|all| away(point, all.bounds()) > 0.0) {
            return Ok(Vec::new());
        }
        if self.is_closed {
            return self.crossed(point, |_| true, work);
        }
        // Before any ray: an open shape that a ray enters would undo a closed one that it leaves.
        let closed = self.closed.get_or_init(|| closed(&self.triangles));
        self.crossed(point, |at| closed[at], work)
    }

    /// Those that rays from a point leave more often than they enter, by two rays of three: one of them may go
    /// along a side. A part of two shapes, one in the other, is left twice.
    fn crossed(
        &self,
        point: DVec3,
        counts: impl Fn(usize) -> bool,
        work: &mut Work,
    ) -> Result<Vec<u32>, Cut> {
        let mut rays: BTreeMap<u32, usize> = BTreeMap::new();
        for along in RAYS {
            let mut left: BTreeMap<u32, i64> = BTreeMap::new();
            let mut next: Vec<u32> = (!self.nodes.is_empty()).then_some(0).into_iter().collect();
            while let Some(node) = next.pop() {
                work.look()?;
                let node = &self.nodes[node as usize];
                if meets(node.bounds(), point, along).is_none() {
                    continue;
                }
                if let Some(inside) = node.inside {
                    next.extend(inside);
                    continue;
                }
                for at in self.items(node) {
                    work.look()?;
                    if !counts(at) {
                        continue;
                    }
                    let triangle = self.triangle(at);
                    let is_left = triangle.normal.dot(along) > 0.0;
                    if crosses(triangle.corners, point, along) {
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
        Ok(held.map(|(piece, _)| piece).collect())
    }

    /// How far an end is from all of them: nothing inside.
    fn far(&self, point: DVec3, work: &mut Work) -> Result<f64, Cut> {
        if !self.holders(point, work)?.is_empty() {
            return Ok(0.0);
        }
        let near = self.around(point, 0.0, work)?;
        Ok(near.into_values().fold(f64::INFINITY, f64::min))
    }

    /// The piece that carries an end of this part. A piece that holds the point comes before any other one, however
    /// near, then the nearest. None when there is no piece. `work` is that of [`work_on`].
    pub fn carrier(&self, end: &End, work: &mut Work) -> Result<Option<Carrier>, Cut> {
        self.carrier_at(DVec3::from_array(end.place.at()), work)
    }

    fn carrier_at(&self, point: DVec3, work: &mut Work) -> Result<Option<Carrier>, Cut> {
        let mut near = self.around(point, ALIKE + DOUBT, work)?;
        // On the surface of a piece, it is not in it.
        let is_in = |piece: &u32| near.get(piece).is_none_or(|far| *far > ROUNDING);
        let holders = self.holders(point, work)?;
        let holders: Vec<u32> = holders.into_iter().filter(is_in).collect();
        let nearest = near.values().copied().fold(f64::INFINITY, f64::min);
        // They are in the order of their numbers.
        let piece = match holders.first() {
            Some(&piece) => piece,
            None => {
                let mut near = near.iter();
                match near.find(|(_, far)| **far <= nearest + ALIKE) {
                    Some((&piece, _)) => piece,
                    None => return Ok(None),
                }
            }
        };
        near.extend(holders.iter().map(|&piece| (piece, 0.0)));
        let far = near.remove(&piece).unwrap_or(nearest);
        let others = near.into_iter().filter(|(_, other)| *other < far + DOUBT);
        let beside = others.min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        let beside = beside.map(|(piece, _)| piece);
        let is_between = |other: u32| self.cut.contains(&[piece.min(other), piece.max(other)]);
        Ok(Some(Carrier {
            piece,
            beside,
            is_cut: beside.is_some_and(is_between),
        }))
    }
}

/// What it may take to find the pieces that carry the ends of some fixings: `all` has each part that they are on, so
/// that it does not go by which is looked at first.
pub fn work_on<'a>(all: impl Iterator<Item = &'a Near>) -> Work {
    Work::over(all.map(|near| near.triangles.len()).sum())
}

fn counted(count: usize) -> String {
    match count {
        1 => "1 fixing".to_owned(),
        count => format!("{} fixings", grouped(count as u64)),
    }
}

/// Why a build does not look at so many fixings.
pub fn too_long(count: usize) -> String {
    let takes = if count == 1 { "takes" } else { "take" };
    format!(
        "its {} {takes} too long to look at: {HOLD_LESS}",
        counted(count)
    )
}

/// That the pieces that carry so many fixings are not looked for, by who has one [`Work`] for a whole model: a build has
/// one for each output.
pub fn no_carriers(count: usize) -> String {
    format!(
        "the pieces that carry its {} are not looked for, as that takes too long, and a build may be refused: {HOLD_LESS}",
        counted(count)
    )
}

/// That the fixings of a model are not looked at: `what` is the sentence that [`facts`] gives. It has a place, as other
/// things are not looked at for reasons of their own.
pub fn not_looked_at(what: &str) -> Finding {
    Finding::new(FindingKind::NotRead, "fixings", what)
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

/// For each triangle, whether what it is joined to is closed: another one goes along each side the other way. By their
/// sides alone: a box that an open skin touches at a corner is still closed.
fn closed(triangles: &[Face]) -> Vec<bool> {
    let mut places: HashMap<[u32; 3], u32> = HashMap::new();
    let mut place = |corner: Vec3| {
        let next = places.len() as u32;
        // -0 is 0.
        let bits = (corner + Vec3::ZERO).to_array().map(f32::to_bits);
        *places.entry(bits).or_insert(next)
    };
    let mut groups = Groups::new(triangles.len());
    // The first triangle of each side, and how many more go one way than the other.
    let mut sides: HashMap<[u32; 2], (u32, i64)> = HashMap::new();
    for (at, (_, corners)) in (0..).zip(triangles) {
        let [a, b, c] = corners.map(&mut place);
        for [from, to] in [[a, b], [b, c], [c, a]] {
            if from != to {
                let side = sides.entry([from.min(to), from.max(to)]);
                let (first, ways) = side.or_insert((at, 0));
                groups.join(*first, at, false);
                *ways += if from < to { 1 } else { -1 };
            }
        }
    }
    let open = sides.values().filter(|(_, ways)| *ways != 0);
    let open: HashSet<u32> = open.map(|(first, _)| groups.root(*first).0).collect();
    let all = 0..triangles.len() as u32;
    all.map(|at| !open.contains(&groups.root(at).0)).collect()
}

/// Why a fixing is not said to hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    TooFar,
    Hidden,
    /// A hand took one of its parts away.
    TakenAway,
    /// It is too far, and would not be if no hand had moved a piece.
    MovedByHand,
    /// Those of its model take too long to look at. Never in a build, which is refused then.
    NotLookedAt,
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

/// What is seen of a mesh, with how far each point was from it, and the looks that it took.
type Measured = (Near, HashMap<[u64; 3], (f64, usize)>);

/// The fixings that one model says, among all that it places: a build has them in one output.
struct OfModel {
    count: usize,
    /// The part with the most triangles among those that they hold, and how many. The first one of those that have as
    /// many.
    heaviest: Option<(usize, usize)>,
    /// For all of them.
    work: Work,
}

impl OfModel {
    fn new(model: &Model, fixings: &[&Fixing]) -> Self {
        // A mesh counts once, by the first part that has it.
        let mut meshes: BTreeMap<usize, usize> = BTreeMap::new();
        for end in fixings.iter().flat_map(|fixing| fixing.ends.all()) {
            if let Some(mesh) = model.parts[end.part].mesh {
                let first = meshes.entry(mesh).or_insert(end.part);
                *first = end.part.min(*first);
            }
        }
        let weighed = meshes.into_iter().map(|(mesh, part)| {
            let surfaces = model.meshes[mesh].surfaces.iter();
            let triangles: usize = surfaces.map(|surface| surface.triangles.len()).sum();
            (part, triangles)
        });
        let weighed: Vec<(usize, usize)> = weighed.collect();
        Self {
            count: fixings.len(),
            work: Work::over(weighed.iter().map(|(_, triangles)| triangles).sum()),
            heaviest: weighed
                .into_iter()
                .max_by_key(|&(part, triangles)| (triangles, Reverse(part))),
        }
    }
}

/// Looks at the fixings of a model: the parts that share a mesh are measured to one tree, and what was measured once is
/// not measured again. Ten occurrences of one model are looked at once.
pub(crate) struct Judge<'a> {
    model: &'a Model,
    made_of: &'a MadeOf,
    looks: Option<&'a Looks>,
    identities: &'a [String],
    known: HashMap<Drawn, Measured>,
    /// By the root of the model that says them.
    models: HashMap<usize, OfModel>,
    /// For all that is really measured, whichever model says it.
    all: Work,
    /// The roots of the models whose fixings are not looked at, each with the sentence that says it.
    refused: Vec<(usize, String)>,
}

impl<'a> Judge<'a> {
    /// `looks` is what the parts of this very model look like, None when nothing changes them. `identities` are
    /// those of [`MadeOf::identities`], and `fixings` all those that it will be asked for: what those of one model may
    /// take goes by the triangles of what they hold, and not by which comes first.
    pub fn new<'f>(
        (model, made_of): (&'a Model, &'a MadeOf),
        looks: Option<&'a Looks>,
        identities: &'a [String],
        fixings: impl Iterator<Item = &'f Fixing>,
    ) -> Self {
        let mut said: HashMap<usize, Vec<&Fixing>> = HashMap::new();
        for fixing in fixings {
            let root = said_by(model, made_of, fixing);
            said.entry(root).or_default().push(fixing);
        }
        let models = said.into_iter();
        let models = models.map(|(root, fixings)| (root, OfModel::new(model, &fixings)));
        Self {
            model,
            made_of,
            looks,
            identities,
            known: HashMap::new(),
            models: models.collect(),
            all: Work::of(MOST_LOOKS),
            refused: Vec::new(),
        }
    }

    /// The same, for somebody who may not wait for it to the end.
    fn asking(mut self, go_on: &GoOn) -> Self {
        for of_model in self.models.values_mut() {
            let go_on = Rc::clone(go_on);
            let work = mem::replace(&mut of_model.work, Work::of(0));
            of_model.work = work.asking(move || go_on());
        }
        self
    }

    /// Why those of the model that says this one are not looked at, for a build of it.
    pub fn too_long(&self, fixing: &Fixing) -> String {
        let of_model = &self.models[&said_by(self.model, self.made_of, fixing)];
        too_long(of_model.count) + &self.heaviest(of_model, fixing)
    }

    /// The same for a command, which goes on with the other models. A build that leaves them out, without the module,
    /// is made.
    fn not_looked_at(&self, fixing: &Fixing) -> String {
        let root = said_by(self.model, self.made_of, fixing);
        let of_model = &self.models[&root];
        let what = counted(of_model.count);
        let (are, them) = match of_model.count {
            1 => ("is", "it"),
            _ => ("are", "them"),
        };
        let who = match self.model.parts[root].parent {
            None => format!("its {what}"),
            Some(_) => format!("the {what} of {}", quoted(&self.model.part_path(root))),
        };
        let heaviest = self.heaviest(of_model, fixing);
        format!(
            "{who} {are} not looked at, as that takes too long, and a build that has {them} is refused: {HOLD_LESS}{heaviest}"
        )
    }

    /// Which part to begin with.
    fn heaviest(&self, of_model: &OfModel, fixing: &Fixing) -> String {
        let Some((part, triangles)) = of_model.heaviest else {
            return String::new();
        };
        let of = (self.model, self.made_of);
        let root = root_of(self.model, self.made_of, fixing.point);
        let name = quoted(&called(of, self.identities, root, part));
        let triangles = grouped(triangles as u64);
        format!(". The heaviest is {name}, of {triangles} triangles")
    }

    /// Whether the fixings of the model that says this one take too long. What was found of the others before is then not
    /// to be said either: it goes by their order.
    fn is_refused(&self, fixing: &Fixing) -> bool {
        let root = said_by(self.model, self.made_of, fixing);
        self.models[&root].work.is_over()
    }

    /// The same as [`Judge::of`], for a command: of a model that is refused nothing is known, and the others are looked
    /// at. An error is the sentence that gives them all up, or nothing when nobody waits any more.
    fn known(&mut self, fixing: &Fixing) -> Result<Judged, String> {
        if !self.is_refused(fixing) {
            match self.of(fixing) {
                Ok(judged) => return Ok(judged),
                Err(Cut) if self.all.is_over() => return Err(TOGETHER.to_owned()),
                Err(Cut) if !self.is_refused(fixing) => return Err(String::new()),
                Err(Cut) => {
                    let root = said_by(self.model, self.made_of, fixing);
                    let what = self.not_looked_at(fixing);
                    self.refused.push((root, what));
                }
            }
        }
        Ok(Judged {
            far: vec![None; fixing.ends.all().len()],
            left_out: None,
        })
    }

    /// What is said of the models that are refused, once for each. The whole model is no object: it has no part around
    /// it to be told from.
    fn refusals(&self, left: &mut usize) -> Result<Vec<Finding>, String> {
        let said = self.refused.iter().map(|(root, what)| {
            let is_placed = self.model.parts[*root].parent.is_some();
            let path = is_placed.then(|| kept(self.model.part_path(*root), left));
            Ok(not_looked_at(what).about(path.transpose()?, None))
        });
        said.collect()
    }

    pub fn of(&mut self, fixing: &Fixing) -> Result<Judged, Cut> {
        let ends = fixing.ends.all();
        if let Ends::Undone { gone, .. } = &fixing.ends {
            // Nothing is measured: it does not hold, wherever its point is.
            return Ok(Judged {
                far: vec![None; ends.len()],
                left_out: Some(LeftOut {
                    reason: Reason::TakenAway,
                    what: self.taken_away(fixing, gone),
                }),
            });
        }
        let said_by = said_by(self.model, self.made_of, fixing);
        let far = ends.iter().map(|end| self.far(end, said_by));
        let far = far.collect::<Result<Vec<Option<f64>>, Cut>>()?;
        // Whether the script alone has it hold, where a hand put a part too far: at all its ends, as one that a hand
        // mended may be one that the script has wrong.
        let mut by_hand = fixing.by_hand.as_deref();
        if let Some(moved) = by_hand
            && far.iter().flatten().any(|far| is_far(*far))
        {
            for end in moved.ends.all() {
                if self.far(end, said_by)?.is_none_or(is_far) {
                    by_hand = None;
                }
            }
        }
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
                format!("{who} is left out: the part {part} is hidden"),
            ))
        } else if is_point_hidden {
            Some((
                Reason::Hidden,
                format!("{who} is left out: its point is hidden"),
            ))
        } else {
            let far = ends.iter().zip(far.iter().flatten());
            let far: Vec<(usize, f64)> = (far.map(|(end, far)| (end.part, *far)))
                .filter(|(_, far)| is_far(*far))
                .collect();
            // One without a triangle is farther than any.
            let bare = far.iter().find(|(_, far)| far.is_infinite()).copied();
            let far = bare.map_or(far, |bare| vec![bare]);
            let what = match far[..] {
                [] => None,
                _ if by_hand.is_some() => None,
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
            let moved = by_hand.filter(|_| !far.is_empty());
            let moved = moved.map(|moved| {
                let place = match far[..] {
                    [(one, first), (other, second), ..] => format!(
                        "on neither of its parts, {} m from {} and {} m from {}",
                        metres(first),
                        name(one),
                        metres(second),
                        name(other)
                    ),
                    _ => (far.iter())
                        .map(|(part, far)| format!("{} m from the part {}", metres(*far), name(*part)))
                        .collect(),
                };
                let parts: Vec<usize> = far.iter().map(|(part, _)| *part).collect();
                let pieces = causes(self.model, moved, fixing.point, &parts);
                let pieces: Vec<String> = pieces.into_iter().map(name).collect();
                let it = if pieces.len() == 1 { "it" } else { "them" };
                let what = format!(
                    "{who} is left out, as a hand moved {}: it is {place}, {REACH} m at most. Move {it} in the script, or put {it} back",
                    pieces.join(" and ")
                );
                (Reason::MovedByHand, what)
            });
            moved.or(what.map(|what| (Reason::TooFar, what)))
        };
        Ok(Judged {
            far,
            left_out: left_out.map(|(reason, what)| LeftOut { reason, what }),
        })
    }

    /// That a hand took away what is at the other end of a fixing, at this path from the part that the point is in.
    fn taken_away(&self, fixing: &Fixing, gone: &str) -> String {
        let of = (self.model, self.made_of);
        let root = root_of(self.model, self.made_of, fixing.point);
        let name = |part: usize| called(of, self.identities, root, part);
        let around = self.model.parts[fixing.point].parent;
        let gone = match around.filter(|around| *around != root) {
            Some(around) => format!("{}/{gone}", name(around)),
            None => gone.to_owned(),
        };
        format!(
            "the {} {} is left out: a hand took {} away",
            fixing.what(),
            quoted(&name(fixing.point)),
            quoted(&gone)
        )
    }

    /// How far a part is from its end, for the model of this root. None when nothing of it is seen.
    fn far(&mut self, end: &End, said_by: usize) -> Result<Option<f64>, Cut> {
        if self.looks.is_some_and(|looks| looks.hides(end.part)) {
            return Ok(None);
        }
        // A file may have a mesh of lines, or one that is not read.
        let Some(mesh) = self.model.parts[end.part].mesh else {
            return Ok(Some(f64::INFINITY));
        };
        let surfaces = &self.model.meshes[mesh].surfaces;
        let mut hidden: Vec<usize> = Vec::new();
        if let Some(looks) = self.looks {
            let part = end.part;
            let drawn = surfaces.iter().filter(|it| !it.triangles.is_empty());
            if is_gone(looks, part, drawn.map(|surface| surface.material)) {
                return Ok(None);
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
        let (near, measured) = match self.known.entry(key) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(place) => {
                let (_, hidden, _) = place.key();
                let seen = surfaces.iter().enumerate();
                let seen = seen.filter(|(at, _)| !hidden.contains(at));
                let triangles = seen.flat_map(|(_, surface)| {
                    let corner = move |corner: u32| {
                        let place = surface.positions[corner as usize];
                        sized(place.as_dvec3()).as_vec3()
                    };
                    surface.triangles.iter().map(move |it| (0, it.map(corner)))
                });
                let triangles: Vec<Face> = triangles.collect();
                place.insert((Near::new(triangles, false), HashMap::new()))
            }
        };
        let of_model = self.models.get_mut(&said_by);
        let work = &mut of_model.expect("it was given all of them").work;
        let point = sized(DVec3::from_array(end.place.at()));
        match measured.entry(point.to_array().map(f64::to_bits)) {
            Entry::Occupied(known) => {
                let (far, looks) = *known.get();
                // As many as the first time: a build makes each model alone.
                work.take(looks)?;
                Ok(Some(far))
            }
            Entry::Vacant(place) => {
                let before = work.taken();
                let far = near.far(point, work);
                let looks = work.taken() - before;
                // Those of one that is cut too, as the other models are still looked at.
                self.all.take(looks)?;
                let far = far?;
                place.insert((far, looks));
                Ok(Some(far))
            }
        }
    }
}

/// The root of the model that says a fixing. Its point may be a whole model itself: what places it says what it holds.
fn said_by(model: &Model, made_of: &MadeOf, fixing: &Fixing) -> usize {
    let holder = model.parts[fixing.point].parent;
    root_of(model, made_of, holder.unwrap_or(fixing.point))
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

/// The same in a sentence, no longer than [`quoted`] needs to cut it: a file may have a name of some megabytes, and a
/// thousand fixings on a part under it. A root has the name that its model gives it, wherever it is placed.
fn called(
    (model, made_of): (&Model, &MadeOf),
    identities: &[String],
    root: usize,
    part: usize,
) -> String {
    let path = path_to((model, made_of), identities, root, part);
    let mut steps: Vec<&str> = path.into_iter().filter(|step| !step.is_empty()).collect();
    if steps.is_empty() {
        let made_as = made_of.made_as.get(part).and_then(Option::as_deref);
        steps.push(made_as.unwrap_or(&model.parts[part].name));
    }
    let letters = steps.iter().enumerate().flat_map(|(at, step)| {
        let between = (at > 0).then_some('/');
        between.into_iter().chain(step.chars())
    });
    letters.take(LONGEST_NAME + 1).collect()
}

/// A length that is too long, to the millimetre above it: it is never said to be the most that is allowed.
fn metres(far: f64) -> f64 {
    ((far - ROUNDING) * 1000.0).ceil() / 1000.0
}

/// That a hair decides which piece carries an end.
pub(crate) fn between(who: &str, part: &str, carrier: &Carrier) -> Option<String> {
    let Carrier {
        piece,
        beside,
        is_cut,
    } = carrier;
    let beside = beside.as_ref()?;
    let seed = match is_cut {
        true => ", or give the matter another seed",
        false => "",
    };
    Some(format!(
        "{who} is between the pieces {piece} and {beside} of the part {part}, and goes with {piece}: move the point{seed}"
    ))
}

/// What is said of so many fixings, the first of them with this identity, in a project that turns `destruction` off.
pub fn turned_off(first: &Fixing, id: &str, count: usize) -> String {
    let id = quoted(id);
    let who = match count {
        1 => format!("the {} {id} is", first.what()),
        many => format!("{} fixings, {id} first, are", grouped(many as u64)),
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

/// What `ka validate` says of the fixings of a script: those that hold nothing. In a project that does not turn
/// `destruction` on, only those of its ropes, which are kept all the same: not `all`. Nothing is broken for it.
pub fn findings(model: &Model, made_of: &MadeOf, all: bool) -> Vec<Finding> {
    let fixings = made_of.fixings.iter();
    let fixings: Vec<&Fixing> = fixings.filter(|it| all || made_of.is_on_rope(it)).collect();
    said_of((model, made_of), &fixings, &waited_for())
}

/// For a command, which waits to the end.
fn waited_for() -> GoOn {
    Rc::new(|| true)
}

/// What is said of these fixings of a script, with what the variants that it places hide. Nothing that is worth
/// anything once `go_on` says no.
fn said_of((model, made_of): (&Model, &MadeOf), fixings: &[&Fixing], go_on: &GoOn) -> Vec<Finding> {
    if fixings.is_empty() {
        return Vec::new();
    }
    let looks = dressed(model);
    let found = hold_nothing((model, made_of), looks.as_ref(), fixings, go_on);
    found.unwrap_or_else(|why| vec![not_looked_at(&why)])
}

/// What a variant that is placed hides.
fn dressed(model: &Model) -> Option<Looks> {
    let is_dressed = !model.dressed.is_empty();
    is_dressed.then(|| Places::of(model).looks(&Changes::default()))
}

/// The fixings that go from one of these pieces to something out of it, each with that piece: what a hand that moves
/// it may undo. What a piece holds inside goes with it.
fn across<'a>(
    (model, made_of): (&Model, &'a MadeOf),
    pieces: &[usize],
    all: bool,
) -> Vec<(&'a Fixing, usize)> {
    let pieces: HashSet<usize> = pieces.iter().copied().collect();
    let around = |part: usize| {
        let mut holders = iter::successors(Some(part), |&part| model.parts[part].parent);
        holders.find(|part| pieces.contains(part))
    };
    let fixings = made_of.fixings.iter();
    let fixings = fixings.filter(|it| all || made_of.is_on_rope(it));
    let of_piece = fixings.filter_map(|fixing| {
        let ends = fixing.ends.all().iter().map(|end| around(end.part));
        let sides: Vec<Option<usize>> = ends.chain([around(fixing.point)]).collect();
        let piece = sides.iter().copied().flatten().next()?;
        let is_across = sides.iter().any(|side| *side != Some(piece));
        is_across.then_some((fixing, piece))
    });
    of_piece.collect()
}

/// What a hand undid of what holds the pieces of these paths, which it moved or took away: the fixings that held in the
/// model that `was` there, and that, as it is `now`, are too far from a part or have lost one. What is not looked at
/// `now` is said too, as nobody knows then what was undone. In a project that does not turn `destruction` on, only those
/// of its ropes: not `all`.
pub fn undone(
    was: (&Model, &MadeOf),
    now: (&Model, &MadeOf),
    pieces: &[&str],
    all: bool,
) -> Vec<Finding> {
    let mut fixings = out_of(now, pieces, all);
    // What went is in the model that was there alone: its fixings are found by what they are now.
    fixings.extend(taken_since(was, now, all));
    fixings.sort_by_key(|fixing| fixing.point);
    let mut found = undone_of(said_of(now, &fixings, &waited_for()));
    let is_undone = |finding: &Finding| finding.kind != FindingKind::NotRead;
    if found.iter().any(is_undone) {
        let before = said_of(was, &out_of(was, pieces, all), &waited_for());
        let far = before.iter().filter(|&it| is_undone(it));
        let far: HashSet<Option<&str>> = far.map(|it| it.object.as_deref()).collect();
        found.retain(|finding| !is_undone(finding) || !far.contains(&finding.object.as_deref()));
    }
    found
}

/// The fixings that go out of the pieces of these paths, but for those that a hand took a part from.
fn out_of<'a>(
    (model, made_of): (&Model, &'a MadeOf),
    pieces: &[&str],
    all: bool,
) -> Vec<&'a Fixing> {
    let parts = pieces.iter().filter_map(|key| model.part_at(key));
    let parts: Vec<usize> = parts.collect();
    let fixings = across((model, made_of), &parts, all).into_iter();
    let fixings = fixings.map(|(fixing, _)| fixing);
    fixings.filter(|it| !it.ends.is_undone()).collect()
}

/// The fixings that have lost a part `now`, and that had both in the model that `was` there.
fn taken_since<'a>(
    was: (&Model, &MadeOf),
    (model, made_of): (&Model, &'a MadeOf),
    all: bool,
) -> Vec<&'a Fixing> {
    let taken = made_of.fixings.iter().filter(|it| it.ends.is_undone());
    let mut taken: Vec<&Fixing> = taken.filter(|it| all || made_of.is_on_rope(it)).collect();
    if !taken.is_empty() {
        let before = was.1.fixings.iter().filter(|it| it.ends.is_undone());
        let before: HashSet<String> = before.map(|it| was.0.part_path(it.point)).collect();
        taken.retain(|it| !before.contains(&model.part_path(it.point)));
    }
    taken
}

/// Those that are too far or have lost a part, and that some were not looked at: a hand that hears nothing would think
/// that all hold.
fn undone_of(mut found: Vec<Finding>) -> Vec<Finding> {
    let kinds = [
        FindingKind::HoldsNothing,
        FindingKind::FixingLeftOut,
        FindingKind::NotRead,
    ];
    found.retain(|finding| kinds.contains(&finding.kind));
    found
}

/// The path of the piece that a hand took from a fixing. None when it has all its parts.
fn taken_from(model: &Model, fixing: &Fixing) -> Option<String> {
    let Ends::Undone { gone, .. } = &fixing.ends else {
        return None;
    };
    let around = model.parts[fixing.point].parent;
    let around = around.map(|around| model.part_path(around) + "/");
    Some(format!("{}{gone}", around.unwrap_or_default()))
}

/// What `puts` change in a model, for its fixings.
struct OnModel<'a> {
    model: &'a Model,
    moved: HashMap<usize, Mat4>,
    gone: HashSet<usize>,
}

impl<'a> OnModel<'a> {
    fn of(model: &'a Model, puts: &Puts) -> Self {
        Self {
            model,
            moved: puts.moved.iter().map(|put| (put.part, put.world)).collect(),
            gone: puts.gone.iter().copied().collect(),
        }
    }

    fn is_gone(&self, part: usize) -> bool {
        self.gone.contains(&part)
    }

    /// Whether its point is gone, or all that it held: a run gives none then.
    fn is_none_left(&self, fixing: &Fixing) -> bool {
        let mut ends = fixing.ends.all().iter();
        self.is_gone(fixing.point) || ends.all(|end| self.is_gone(end.part))
    }

    /// As the last run has it when nothing of it moved, to the last bit. None when something of it is gone.
    fn put(&self, fixing: &Fixing) -> Option<Fixing> {
        let world = |part: usize| self.moved.get(&part).copied();
        let ends = fixing.ends.all();
        if self.is_gone(fixing.point) || ends.iter().any(|end| self.is_gone(end.part)) {
            return None;
        }
        let mut parts = ends.iter().map(|end| end.part).chain([fixing.point]);
        if parts.all(|part| world(part).is_none()) {
            return Some(fixing.clone());
        }
        let place =
            |part: usize| Place::of_matrix(world(part).unwrap_or(self.model.parts[part].world));
        let point = place(fixing.point)?;
        let ends = fixing.ends.put(|end| {
            let place = point.within(&place(end.part)?)?.as_point()?;
            Some(End {
                place,
                ..end.clone()
            })
        });
        let mut by_hand = match &fixing.by_hand {
            Some(by_hand) => by_hand.clone(),
            // The last run had it as its script does.
            None => Box::new(MovedByHand {
                pieces: Vec::new(),
                ends: fixing.ends.clone(),
            }),
        };
        let parts = fixing.ends.all().iter().map(|end| end.part);
        for piece in parts
            .chain([fixing.point])
            .filter_map(|part| self.piece(part))
        {
            if !by_hand.pieces.contains(&piece) {
                by_hand.pieces.push(piece);
            }
        }
        Some(Fixing {
            ends: ends?,
            by_hand: Some(by_hand),
            ..fixing.clone()
        })
    }

    /// The piece that moved with a part: the last one around it that did, or itself. None when it did not.
    fn piece(&self, part: usize) -> Option<usize> {
        let holders = iter::successors(Some(part), |&part| self.model.parts[part].parent);
        holders
            .take_while(|part| self.moved.contains_key(part))
            .last()
    }

    /// One whose part is gone, as a run gives it: with the path of the piece that went, from the part that the point is
    /// in. None when both are there.
    fn undone(&self, made_of: &MadeOf, fixing: &Fixing) -> Option<Fixing> {
        let Ends::Between([one, other]) = &fixing.ends else {
            return None;
        };
        let (left, gone) = match (self.is_gone(one.part), self.is_gone(other.part)) {
            (true, _) => (other, one),
            (false, true) => (one, other),
            (false, false) => return None,
        };
        let mut taken = gone.part;
        while let Some(holder) = self.model.parts[taken].parent
            && self.is_gone(holder)
        {
            taken = holder;
        }
        let path = self.model.part_path(taken);
        let around = self.model.parts[fixing.point].parent;
        let around = around.map(|around| self.model.part_path(around) + "/");
        let under = around.and_then(|around| path.strip_prefix(around.as_str()));
        Some(Fixing {
            ends: Ends::Undone {
                end: left.clone(),
                gone: under.unwrap_or(&path).into(),
                was_rope: made_of.is_rope(gone.part),
            },
            ..fixing.clone()
        })
    }
}

/// What a hand makes of a fixing before a run says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OncePut {
    Holds,
    /// With the pieces that a hand moved and that leave it out, when it is of them.
    LeftOut(LeftOut, Vec<usize>),
    /// Its point is gone, or all that it held: the next run gives none.
    Gone,
}

/// What the next run says of the fixings that go out of these pieces, and of those that are gone, by their points: the
/// model has `puts` since the last one. Nothing is said of those that take too long to look at. None once `go_on` says
/// no.
pub fn held_once_put(
    model: &Model,
    made_of: &MadeOf,
    puts: &Puts,
    pieces: &[usize],
    go_on: &GoOn,
) -> Option<HashMap<usize, OncePut>> {
    let on_model = OnModel::of(model, puts);
    let mut known = HashMap::new();
    for fixing in &made_of.fixings {
        if on_model.is_none_left(fixing) {
            known.insert(fixing.point, OncePut::Gone);
        }
    }
    let there = across((model, made_of), pieces, true).into_iter();
    let there = there.map(|(fixing, _)| fixing);
    let there = there.filter(|fixing| !known.contains_key(&fixing.point));
    let there = there.filter_map(|it| on_model.undone(made_of, it).or_else(|| on_model.put(it)));
    let there: Vec<Fixing> = there.collect();
    if there.is_empty() {
        return Some(known);
    }
    let (looks, identities) = (dressed(model), identities_of(model, made_of));
    let of = (model, made_of);
    let mut judge = Judge::new(of, looks.as_ref(), &identities, there.iter()).asking(go_on);
    let judged = there.iter().map(|fixing| match go_on() {
        true => judge.known(fixing),
        // Each model may have too few looks to ask.
        false => Err(String::new()),
    });
    let Ok(judged) = judged.collect::<Result<Vec<Judged>, String>>() else {
        return go_on().then_some(known);
    };
    let judged = there.iter().zip(judged);
    for (fixing, judged) in judged.filter(|(fixing, _)| !judge.is_refused(fixing)) {
        let now = judged.left_out.map_or(OncePut::Holds, |left_out| {
            let far = too_far(fixing, &judged.far);
            let by_hand = fixing.by_hand.iter();
            let moved = by_hand.flat_map(|it| causes(model, it, fixing.point, &far));
            OncePut::LeftOut(left_out, moved.collect())
        });
        known.insert(fixing.point, now);
    }
    Some(known)
}

/// What a hand undoes of the fixings, with `puts` on the model, which no run knows of yet: those of these pieces that are
/// too far from a part, each said of its piece, and those that have lost one, by this hand or before the last run, each
/// said of the piece that went. What is not looked at is said too. None once `go_on` says no.
pub fn undone_once_put(
    (model, made_of): (&Model, &MadeOf),
    puts: &Puts,
    pieces: &[usize],
    all: bool,
    go_on: &GoOn,
) -> Option<Vec<Finding>> {
    let on_model = OnModel::of(model, puts);
    let moved = across((model, made_of), pieces, all).into_iter();
    let moved = moved.filter(|(fixing, _)| !fixing.ends.is_undone());
    let moved =
        moved.filter_map(|(fixing, piece)| Some((on_model.put(fixing)?, model.part_path(piece))));
    let left = made_of.fixings.iter();
    let left = left.filter(|it| (all || made_of.is_on_rope(it)) && !on_model.is_none_left(it));
    let taken = left.filter_map(|fixing| {
        let undone = match fixing.ends.is_undone() {
            true => fixing.clone(),
            false => on_model.undone(made_of, fixing)?,
        };
        let piece = taken_from(model, &undone)?;
        Some((undone, piece))
    });
    let there: Vec<(Fixing, String)> = moved.chain(taken).collect();
    let now: Vec<&Fixing> = there.iter().map(|(fixing, _)| fixing).collect();
    let mut found = undone_of(said_of((model, made_of), &now, go_on));
    if !go_on() {
        return None;
    }
    let pieces = there
        .iter()
        .map(|(fixing, piece)| (model.part_path(fixing.point), piece));
    let pieces: HashMap<String, &String> = pieces.collect();
    let undone = found.iter_mut();
    for finding in undone.filter(|it| it.kind != FindingKind::NotRead) {
        let piece = finding.object.as_ref().and_then(|path| pieces.get(path));
        finding.object = piece.map(|piece| (*piece).clone());
    }
    Some(found)
}

/// Takes out of what is found that a piece touches nothing, when a fixing that holds has it: a leaf is a little farther
/// from its frame, on its hinge, than what touches. One that a hand moved off a fixing is said by the sentence of that
/// fixing, when `found` has it: where it is ends it. Not one that stayed while a hand moved what it was fixed to, nor
/// the piece that the point is in. `held` is what [`held_once_put`] gives.
pub fn without_held(
    found: &mut Vec<Finding>,
    (model, made_of): (&Model, &MadeOf),
    held: &HashMap<usize, OncePut>,
) {
    let part_of = |finding: &Finding| {
        let key = finding.object.as_deref();
        let key = key.filter(|_| finding.kind == FindingKind::TouchesNothing);
        model.part_at(key?)
    };
    let pieces: HashSet<usize> = found.iter().filter_map(part_of).collect();
    if pieces.is_empty() {
        return;
    }
    let around = |part: usize| {
        let mut holders = iter::successors(Some(part), |&part| model.parts[part].parent);
        holders.find(|part| pieces.contains(part))
    };
    let mut left: Vec<Vec<Option<usize>>> = Vec::new();
    let fixings = made_of.fixings.iter();
    for fixing in fixings.filter(|it| held.get(&it.point) == Some(&OncePut::Holds)) {
        let mut sides: Vec<Option<usize>> = Vec::new();
        sides.extend(fixing.ends.all().iter().map(|end| around(end.part)));
        // What a model anchors itself says nothing of where a hand put it.
        if sides.len() == 1 {
            sides.push(around(fixing.point));
        }
        left.push(sides);
    }
    // Those that hold each other in the air still hang: a side has to be on what is not said to, by one fixing or
    // several.
    let mut held_up: HashSet<usize> = HashSet::new();
    loop {
        let is_firm = |side: &Option<usize>| side.is_none_or(|part| held_up.contains(&part));
        let (firm, rest): (Vec<_>, Vec<_>) = left
            .into_iter()
            .partition(|sides| sides.iter().any(is_firm));
        left = rest;
        if firm.is_empty() {
            break;
        }
        held_up.extend(firm.into_iter().flatten().flatten());
    }
    for fixing in &made_of.fixings {
        let Some(OncePut::LeftOut(left_out, moved)) = held.get(&fixing.point) else {
            continue;
        };
        if left_out.reason != Reason::MovedByHand {
            continue;
        }
        let ends = fixing.ends.all().iter().filter_map(|end| around(end.part));
        for piece in ends.filter(|piece| moved.contains(piece)) {
            let hangs = found.iter().find(|&it| part_of(it) == Some(piece));
            let Some(hangs) = hangs.and_then(where_it_hangs) else {
                continue;
            };
            let sentence = format!("{HANGS}{hangs}");
            let place = model.part_path(fixing.point);
            let is_its =
                |it: &&mut Finding| it.kind == FindingKind::FixingLeftOut && it.place == place;
            if let Some(said) = found.iter_mut().find(is_its) {
                said.what.push_str(&sentence);
                held_up.insert(piece);
            }
        }
    }
    found.retain(|finding| part_of(finding).is_none_or(|part| !held_up.contains(&part)));
}

/// What comes before where a piece that a hand moved off a fixing hangs, at the end of what is said of the fixing.
pub const HANGS: &str = ". It touches nothing there: ";

/// Where a piece that touches nothing is, in the words of what is found: `2 m over "yard/slab"`.
fn where_it_hangs(finding: &Finding) -> Option<String> {
    let name = finding.object.as_deref()?.rsplit('/').next()?;
    let hangs = finding
        .what
        .strip_prefix(name)?
        .strip_prefix(" touches nothing: ")?;
    Some(hangs.to_owned())
}

/// With what is said of the models that are refused, first. An error is the sentence that says that none is looked at.
fn hold_nothing(
    (model, made_of): (&Model, &MadeOf),
    looks: Option<&Looks>,
    all: &[&Fixing],
    go_on: &GoOn,
) -> Result<Vec<Finding>, String> {
    let identities = identities_of(model, made_of);
    let judge = Judge::new((model, made_of), looks, &identities, all.iter().copied());
    let mut judge = judge.asking(go_on);
    let (mut left, mut found) = (MOST_NAMES, Vec::new());
    for &fixing in all {
        // Each model may have too few looks to ask.
        if !go_on() {
            return Err(String::new());
        }
        let judged = judge.known(fixing)?;
        if let Some(mut left_out) = judged.left_out {
            left_out.what = kept(left_out.what, &mut left)?;
            let path = kept(model.part_path(fixing.point), &mut left)?;
            let Some(mut finding) = finding_of(&left_out, path, false) else {
                continue;
            };
            if left_out.reason == Reason::MovedByHand {
                let far = too_far(fixing, &judged.far);
                let keys = given_back((model, made_of), fixing, &far);
                let keys = keys.into_iter().map(|key| kept(key, &mut left));
                finding.gives_back = keys.collect::<Result<_, _>>()?;
            }
            found.push((fixing, finding));
        }
    }
    let mut findings = judge.refusals(&mut left)?;
    let known = found.into_iter();
    let known = known.filter(|(fixing, _)| !judge.is_refused(fixing));
    findings.extend(known.map(|(_, finding)| finding));
    Ok(findings)
}

/// Whether a part is too far from its end for a fixing to hold.
fn is_far(far: f64) -> bool {
    far > REACH + ROUNDING
}

/// The parts of the ends of a fixing that are too far, by how far each is.
fn too_far(fixing: &Fixing, far: &[Option<f64>]) -> Vec<usize> {
    let far = fixing.ends.all().iter().zip(far);
    let far = far.filter(|(_, far)| far.is_some_and(is_far));
    far.map(|(end, _)| end.part).collect()
}

/// The pieces that a hand moved and that leave a fixing out: those around its point, or around one of the parts that
/// are too far from it. One that was pushed and still holds is no cause.
fn causes(model: &Model, moved: &MovedByHand, point: usize, far: &[usize]) -> Vec<usize> {
    let is_around = |piece: usize, part: usize| {
        let mut holders = iter::successors(Some(part), |&part| model.parts[part].parent);
        holders.any(|it| it == piece)
    };
    let pieces = moved.pieces.iter().copied();
    let pieces = pieces.filter(|&piece| {
        iter::once(&point)
            .chain(far)
            .any(|&part| is_around(piece, part))
    });
    pieces.collect()
}

/// The pieces that a hand moved from a fixing and that leave it out, by their paths: `far` has the parts that are too
/// far. None when one is in a model that is placed: it is moved there.
fn given_back((model, made_of): (&Model, &MadeOf), fixing: &Fixing, far: &[usize]) -> Vec<String> {
    let by_hand = fixing.by_hand.iter();
    let pieces: Vec<usize> = by_hand
        .flat_map(|it| causes(model, it, fixing.point, far))
        .collect();
    let is_own = |piece: &usize| {
        let holder = model.parts[*piece].parent;
        holder.is_some_and(|holder| {
            model.parts[root_of(model, made_of, holder)]
                .parent
                .is_none()
        })
    };
    if !pieces.iter().all(is_own) {
        return Vec::new();
    }
    pieces
        .into_iter()
        .map(|piece| model.part_path(piece))
        .collect()
}

/// A text that is said of the fixings, taken from the bytes that are left for all of them: a file may have a name of
/// some megabytes, and a thousand fixings on a part under it.
fn kept(text: String, left: &mut usize) -> Result<String, String> {
    let after = left.checked_sub(text.len());
    *left = after.ok_or_else(|| {
        let most = grouped(MOST_NAMES as u64);
        format!(
            "the fixings are not looked at, as the names of what they hold take more than {most} bytes in all: give shorter names to the parts"
        )
    })?;
    Ok(text)
}

/// What is said of one that is left out. Unless `all`, not of one that is hidden: a variant that hides a part is
/// right.
fn finding_of(left_out: &LeftOut, path: String, all: bool) -> Option<Finding> {
    let kind = match left_out.reason {
        Reason::TooFar => FindingKind::HoldsNothing,
        Reason::TakenAway | Reason::MovedByHand => FindingKind::FixingLeftOut,
        Reason::Hidden if all => FindingKind::FixingLeftOut,
        // Its model says it, once for all of them.
        Reason::Hidden | Reason::NotLookedAt => return None,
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
    /// What it is called in a sentence, as a build does.
    #[serde(skip)]
    pub(crate) who: String,
    /// Its parts, in the order of the script: one for an anchor.
    pub ends: Vec<EndFacts>,
    /// The path of the part that a hand took away, which is not among them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taken_away: Option<String>,
    /// Whether what is at the other end is not in the model.
    pub outside: bool,
    /// Why it is not said to hold. None when it does.
    pub left_out: Option<Reason>,
    #[serde(skip)]
    pub what: Option<String>,
    /// Whether one of its ends is on a rope: it does not wait for the module `destruction`.
    #[serde(skip)]
    pub on_rope: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct EndFacts {
    pub path: String,
    /// What the part is called in a sentence, as a build does.
    #[serde(skip)]
    pub(crate) name: String,
    /// In metres, to the micrometre: nothing inside. None for a part that is hidden, that has no triangle, or that is
    /// not looked at, as when a hand took the other one away.
    pub distance: Option<f64>,
    /// The number, in its part, of the piece that carries it. None when it was not asked, and when the part is not
    /// broken.
    pub piece: Option<u32>,
    /// The other piece, when a hair decides between the two.
    pub beside: Option<u32>,
    /// See [`Carrier::is_cut`].
    #[serde(skip)]
    pub is_cut: bool,
}

/// The fixings of a model that `looks` dresses, without their pieces, in the order of [`MadeOf::fixings`], and what is
/// said of the models among them whose fixings are not looked at. An error is the sentence that says that none is, for
/// [`not_looked_at`]. Once `go_on` says no, there is one too, for nobody.
pub fn facts(
    model: &Model,
    made_of: &MadeOf,
    looks: &Looks,
    go_on: impl Fn() -> bool + 'static,
) -> Result<(Vec<FixingFacts>, Vec<Finding>), String> {
    let all = &made_of.fixings;
    if all.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let of = (model, made_of);
    let identities = identities_of(model, made_of);
    let go_on: GoOn = Rc::new(go_on);
    let mut judge = Judge::new(of, Some(looks), &identities, all.iter()).asking(&go_on);
    let left = &mut { MOST_NAMES };
    let mut facts = Vec::with_capacity(all.len());
    for fixing in all {
        // Each model counts its own looks, and may have too few of them to ask.
        if !go_on() {
            return Err(String::new());
        }
        let Judged { far, left_out } = judge.known(fixing)?;
        let (mut who, mut ends) = (String::new(), Vec::with_capacity(far.len()));
        for (end, far) in fixing.ends.all().iter().zip(far) {
            let (its, name) = names(of, &identities, fixing, end);
            who = its;
            ends.push(EndFacts {
                path: kept(model.part_path(end.part), left)?,
                name: kept(name, left)?,
                distance: far
                    .filter(|far| far.is_finite())
                    .map(|far| (far * 1e6).round() / 1e6),
                piece: None,
                beside: None,
                is_cut: false,
            });
        }
        let taken_away = taken_from(model, fixing);
        let reason = left_out.as_ref().map(|it| it.reason);
        let what = left_out.map(|it| kept(it.what, left)).transpose()?;
        facts.push(FixingFacts {
            path: kept(model.part_path(fixing.point), left)?,
            id: identities[fixing.point].clone(),
            role: made_of.roles[fixing.point].as_deref().map(str::to_owned),
            who: kept(who, left)?,
            ends,
            taken_away: taken_away.map(|path| kept(path, left)).transpose()?,
            outside: matches!(fixing.ends, Ends::Anchored(_)),
            left_out: reason,
            what,
            on_rope: made_of.is_on_rope(fixing),
        });
    }
    let refused = all.iter().zip(&mut facts);
    for (_, facts) in refused.filter(|(fixing, _)| judge.is_refused(fixing)) {
        facts.left_out = Some(Reason::NotLookedAt);
        facts.what = None;
        facts.ends.iter_mut().for_each(|end| end.distance = None);
    }
    Ok((facts, judge.refusals(left)?))
}

impl FixingFacts {
    /// What is to be said of it once the parts are broken.
    pub fn findings(&self) -> Vec<Finding> {
        let (Some(reason), Some(what)) = (self.left_out, self.what.clone()) else {
            let said = self.ends.iter().filter_map(|end| {
                let carrier = Carrier {
                    piece: end.piece?,
                    beside: end.beside,
                    is_cut: end.is_cut,
                };
                between(&self.who, &end.name, &carrier)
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
    use std::cell::Cell;
    use std::sync::Arc;
    use std::time::Instant;

    use super::*;
    use crate::by_hand::standing::Put;
    use crate::model::{Mesh, Part, Surface};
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

    /// Shapes that nothing cut.
    fn of_pieces(triangles: Vec<Face>) -> Near {
        Near::of_pieces(triangles, HashSet::new())
    }

    fn far(near: &Near, point: DVec3) -> f64 {
        near.far(point, &mut Work::endless()).unwrap()
    }

    fn at(x: f64) -> DVec3 {
        // Along no side of a triangle.
        DVec3::new(x, 0.13, 0.21)
    }

    #[track_caller]
    fn carried(near: &Near, x: f64, piece: u32, beside: Option<u32>) {
        let found = near.carrier_at(at(x), &mut Work::endless()).unwrap();
        let found = found.map(|it| (it.piece, it.beside));
        assert_eq!(found, Some((piece, beside)), "{x}");
    }

    #[test]
    fn a_point_is_on_a_part_up_to_the_tolerance() {
        let near = whole(cube(0, 0.0));
        let is_on = |x: f64| far(&near, at(x)) <= REACH + ROUNDING;
        assert_eq!(far(&near, at(0.5)), 0.0);
        assert!(is_on(1.0) && is_on(1.0 + REACH) && is_on(-REACH));
        assert!(!is_on(1.0 + REACH + 1e-5) && !is_on(-REACH - 1e-5));
        assert!((far(&near, at(1.25)) - 0.25).abs() < 1e-9);
        // What is said of one that is too far is never the most that is allowed.
        assert_eq!(
            [metres(0.010_01), metres(0.034), metres(0.41)],
            [0.011, 0.034, 0.41]
        );
    }

    #[test]
    fn a_piece_that_holds_the_point_comes_before_any_other() {
        // The lowest number is that of the other one.
        let near = of_pieces([cube(4, 0.0), cube(1, 1.0)].concat());
        carried(&near, 0.5, 4, None);
        carried(&near, 1.0 - 5e-6, 4, Some(1));
        carried(&near, 1.0 + 5e-6, 1, Some(4));
        // On the face that they share, neither holds it.
        carried(&near, 1.0, 1, Some(4));
        carried(&near, 1.0 - 5e-7, 1, Some(4));
        // Two that hold it are of one rank.
        let near = of_pieces([cube(4, 0.0), cube(1, 0.25)].concat());
        carried(&near, 0.5, 1, Some(4));
    }

    #[test]
    fn pieces_that_are_as_near_are_told_by_the_lowest_number() {
        // 7.8125 mm apart, which 32 bits say to the last digit.
        let near = of_pieces([cube(4, 0.0), cube(1, 1.007_812_5)].concat());
        let middle = 1.003_906_25;
        carried(&near, middle, 1, Some(4));
        // 0.008 mm nearer to the other one, then 0.012 mm.
        carried(&near, middle - 4e-6, 1, Some(4));
        carried(&near, middle - 6e-6, 4, Some(1));
        carried(&near, middle + 6e-6, 1, Some(4));
        // 0.98 mm nearer, then 1.02 mm: nothing is to be said any more.
        carried(&near, middle - 4.9e-4, 4, Some(1));
        carried(&near, middle - 5.1e-4, 4, None);
        let none = of_pieces(Vec::new()).carrier_at(DVec3::ZERO, &mut Work::endless());
        assert_eq!(none.unwrap(), None);
    }

    #[test]
    fn a_seed_mends_only_what_is_between_two_pieces_of_one_shape() {
        let said = |cut: &[[u32; 2]]| {
            let two = [cube(4, 0.0), cube(1, 1.0)].concat();
            let near = Near::of_pieces(two, cut.iter().copied().collect());
            let carrier = near.carrier_at(at(1.0), &mut Work::endless()).unwrap();
            between("the fixing \"pin\"", "\"wall\"", &carrier.unwrap()).unwrap()
        };
        let what = "the fixing \"pin\" is between the pieces 1 and 4 of the part \"wall\", and goes with 1: move the point";
        assert_eq!(
            said(&[[1, 4]]),
            format!("{what}, or give the matter another seed")
        );
        // The limit of two shapes, or a crack that is elsewhere.
        assert_eq!(said(&[]), what);
        assert_eq!(said(&[[1, 2]]), what);
    }

    #[test]
    fn a_long_piece_carries_its_end() {
        let long = block(0, [4.0, 1.0, 1.0], [2.0, 0.0, 0.0]);
        let short = block(1, [0.1, 1.0, 1.0], [4.05, 0.0, 0.0]);
        let near = of_pieces([long, short].concat());
        // The middle of the small one is at 7 cm, and that of the long one at 2 m.
        carried(&near, 3.98, 0, None);
    }

    #[test]
    fn only_a_closed_shape_has_an_inside() {
        let is_in = |triangles: Vec<Face>| far(&whole(triangles), at(0.5)) == 0.0;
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
        assert!((far(&near, at(1.25)) - 0.25).abs() < 1e-9);
    }

    #[test]
    fn a_side_of_four_triangles_is_closed_when_each_shape_is() {
        // They touch along a side.
        let beside = block(0, [1.0; 3], [1.5, 1.0, 0.0]);
        let near = whole([cube(0, 0.0), beside.clone()].concat());
        assert_eq!(far(&near, at(0.5)), 0.0);
        // Without its top, the other one opens what it is joined to.
        let mut open = beside;
        open.retain(|(_, corners)| corners.iter().any(|it| it.y != 1.5));
        assert_eq!(open.len(), 10);
        assert!(far(&whole([cube(0, 0.0), open].concat()), at(0.5)) > 0.0);
    }

    #[test]
    fn a_triangle_with_two_corners_at_one_place_opens_nothing() {
        let [one, other] = [Vec3::new(1.0, 0.5, 0.5), Vec3::new(1.0, 0.5, -0.5)];
        let near = whole([cube(0, 0.0), vec![(0, [one, other, other])]].concat());
        assert_eq!(far(&near, at(0.5)), 0.0);
    }

    /// The same, seen from inside.
    fn inward(mut triangles: Vec<Face>) -> Vec<Face> {
        let all = triangles.iter_mut();
        all.for_each(|(_, corners)| corners.swap(0, 1));
        triangles
    }

    #[test]
    fn a_closed_shape_holds_its_point_in_the_walls_of_a_room() {
        // The walls and the floor look inward, and there is no ceiling.
        let mut room = inward(block(0, [5.0, 4.0, 4.0], [0.5, 0.0, 0.0]));
        room.retain(|(_, corners)| corners.iter().any(|it| it.y != 2.0));
        assert_eq!(room.len(), 10);
        assert!(far(&whole(room.clone()), at(0.5)) > 1.0);
        let near = whole([cube(0, 0.0), room].concat());
        assert_eq!(far(&near, at(0.5)), 0.0);
        // Beside it, in the air of the room.
        assert!((far(&near, at(1.25)) - 0.25).abs() < 1e-9);
    }

    #[test]
    fn a_box_that_an_open_skin_touches_at_a_corner_is_still_closed() {
        let corner = Vec3::new(1.0, 0.5, 0.5);
        let skin = [corner, corner + Vec3::X, corner + Vec3::ONE];
        let near = whole([cube(0, 0.0), vec![(0, skin)]].concat());
        assert_eq!(far(&near, at(0.5)), 0.0);
    }

    /// A yard with a cube of a metre around its middle, or a part that draws nothing in its place, and so many
    /// anchors on it at `x`.
    fn yard(name: &str, is_drawn: bool, count: usize, x: f64) -> (Model, MadeOf) {
        let budget = &mut Budget::default();
        let shape = cuboid([1.0; 3], 0.0, Detail::Fine, budget).unwrap();
        let mesh = Mesh {
            name: String::new(),
            surfaces: vec![shape.surface(None, budget).unwrap()],
        };
        let part = |name: String, parent: Option<usize>, mesh: Option<usize>| Part {
            name,
            rank: 1,
            parent,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh,
            volume: None,
        };
        let mut parts = vec![
            part("yard".to_owned(), None, None),
            part(name.to_owned(), Some(0), is_drawn.then_some(0)),
        ];
        parts.extend((0..count).map(|at| part(format!("pin_{at}"), Some(0), None)));
        let place = Place::HERE.moved([x, 0.13, 0.21]).unwrap();
        let fixings = (0..count).map(|at| Fixing {
            point: at + 2,
            ends: Ends::Anchored(End::of(1, &place, &Place::HERE).unwrap()),
            line: None,
            by_hand: None,
        });
        let made_of = MadeOf {
            roles: vec![None; parts.len()],
            fixings: fixings.collect(),
            ..MadeOf::default()
        };
        let model = Model {
            parts,
            meshes: vec![mesh],
            ..Model::default()
        };
        (model, made_of)
    }

    fn facts_of((model, made_of): &(Model, MadeOf)) -> Result<Vec<FixingFacts>, String> {
        let looks = Places::of(model).looks(&Changes::default());
        let (facts, refused) = facts(model, made_of, &looks, || true)?;
        assert!(refused.is_empty(), "{refused:?}");
        Ok(facts)
    }

    /// By going through all of them once: for each of them, it would be some hundred million paths.
    #[test]
    fn many_pieces_put_too_far_are_each_said_at_once() {
        const COUNT: usize = 20_000;
        let (mut model, _) = yard("post", true, 0, 0.0);
        let mut made_of = MadeOf::default();
        let mut puts = Puts::default();
        let mut pieces = Vec::new();
        for at in 0..COUNT {
            let part = |name: String, mesh: Option<usize>| Part {
                name,
                mesh,
                ..model.parts[1].clone()
            };
            let (piece, pin) = (
                part(format!("crate_{at}"), Some(0)),
                part(format!("pin_{at}"), None),
            );
            let index = model.parts.len();
            model.parts.extend([piece, pin]);
            let away = Mat4::from_translation(Vec3::X * 3.0);
            pieces.push(index);
            puts.moved.push(Put {
                part: index,
                local: away,
                world: away,
            });
            made_of.fixings.push(Fixing {
                point: index + 1,
                ends: Ends::Anchored(End::of(index, &Place::HERE, &Place::HERE).unwrap()),
                line: None,
                by_hand: None,
            });
        }
        let start = Instant::now();
        let found = undone_once_put((&model, &made_of), &puts, &pieces, true, &waited_for());
        let took = start.elapsed();
        let found = found.expect("nobody stopped it");
        assert_eq!(found.len(), COUNT);
        for (at, finding) in found.iter().enumerate() {
            assert_eq!(finding.kind, FindingKind::FixingLeftOut);
            assert_eq!(finding.object, Some(format!("yard/crate_{at}")));
        }
        assert!(took.as_secs() < 10, "{took:?}");
    }

    #[test]
    fn a_part_without_a_triangle_is_not_hidden() {
        let yard = yard("wire", false, 1, 0.0);
        let what = "the anchor \"pin_0\" holds the part \"wire\", which has no triangle";
        let found = facts_of(&yard).unwrap();
        assert_eq!(found[0].left_out, Some(Reason::TooFar));
        assert_eq!(found[0].what.as_deref(), Some(what));
        assert_eq!(found[0].ends[0].distance, None);
        let found = findings(&yard.0, &yard.1, true);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, FindingKind::HoldsNothing);
        assert_eq!(found[0].what, what);
    }

    #[test]
    fn the_looks_have_an_end_that_no_order_changes() {
        let near = of_pieces([cube(4, 0.0), cube(1, 1.0), cube(2, 0.25)].concat());
        let points = [0.5, 1.0, 1.5, 3.0].map(at);
        let is_cut = |points: &[DVec3], most: usize| {
            let work = &mut Work::of(most);
            let mut all = points.iter();
            all.any(|&point| near.carrier_at(point, work).is_err())
        };
        let mut other_way = points;
        other_way.reverse();
        for most in 0..2_000 {
            assert_eq!(is_cut(&points, most), is_cut(&other_way, most), "{most}");
        }
        assert!(is_cut(&points, 10) && !is_cut(&points, 1_999));
        // The rays count too.
        let whole = whole(cube(0, 0.0));
        assert!(whole.far(at(0.5), &mut Work::of(3)).is_err());
    }

    #[test]
    fn looks_that_nobody_waits_for_are_given_up() {
        let near = whole(cube(0, 0.0));
        let is_ended = |goes_on: bool| {
            let work = &mut Work::endless().asking(move || goes_on);
            (0..10_000).all(|_| near.far(at(0.5), work).is_ok())
        };
        assert!(is_ended(true) && !is_ended(false));
    }

    #[test]
    fn what_was_not_looked_at_is_never_too_far() {
        let (model, made_of) = yard("post", true, 2, 3.0);
        let identities = identities_of(&model, &made_of);
        let all = &made_of.fixings;
        let mut judge = Judge::new((&model, &made_of), None, &identities, all.iter());
        let left_out = judge.of(&all[0]).unwrap().left_out;
        assert_eq!(left_out.map(|it| it.reason), Some(Reason::TooFar));
        judge.models.get_mut(&0).unwrap().work = Work::of(1);
        // Neither the one that was, nor the other.
        assert!(all.iter().all(|fixing| judge.of(fixing).is_err()));
        let mends = "hold parts of fewer triangles, or say fewer fixings on them";
        let heaviest = "The heaviest is \"post\", of 12 triangles";
        assert_eq!(
            judge.too_long(&all[0]),
            format!("its 2 fixings take too long to look at: {mends}. {heaviest}")
        );
        assert_eq!(
            judge.not_looked_at(&all[0]),
            format!(
                "its 2 fixings are not looked at, as that takes too long, and a build that has them is refused: {mends}. {heaviest}"
            )
        );
        assert_eq!(
            too_long(1),
            format!("its 1 fixing takes too long to look at: {mends}")
        );
        assert_eq!(
            no_carriers(5_000),
            format!(
                "the pieces that carry its 5,000 fixings are not looked for, as that takes too long, and a build may be refused: {mends}"
            )
        );
    }

    /// An anchor with this end.
    fn anchored(point: usize, end: End) -> Fixing {
        Fixing {
            point,
            ends: Ends::Anchored(end),
            line: None,
            by_hand: None,
        }
    }

    #[test]
    fn copies_of_one_mesh_with_a_size_and_a_turn_are_all_looked_at() {
        // Five thousand triangles, flat.
        let line = 0..=50_u32;
        let positions = line.clone().flat_map(|y| {
            let across = line.clone();
            across.map(move |x| Vec3::new(x as f32, y as f32, 0.0) / 50.0)
        });
        let triangles = (0..2_500_u32).flat_map(|at| {
            let one = at / 50 * 51 + at % 50;
            [[one, one + 1, one + 52], [one, one + 52, one + 51]]
        });
        let surface = Surface {
            positions: positions.collect(),
            triangles: triangles.collect(),
            ..Surface::default()
        };
        assert_eq!(surface.triangles.len(), 5_000);
        let (mut model, mut made_of) = yard("stone", true, 400, 0.0);
        model.meshes[0].surfaces = vec![surface];
        // Each stone is a part of its own, after the points.
        made_of.fixings.clear();
        for at in 0..400 {
            let place = Place::HERE.moved([0.31, 0.47, 0.0]).unwrap();
            let turn = DMat3::from_rotation_y(at as f64 / 100.0);
            let end = End {
                part: model.parts.len(),
                place,
                size: Some(turn * 1.5),
            };
            made_of.fixings.push(anchored(at + 2, end));
            let stone = model.parts[1].clone();
            model.parts.push(stone);
        }
        let found = facts_of(&(model, made_of)).unwrap();
        assert_eq!(found.len(), 400);
        assert!(found.iter().all(|fixing| fixing.left_out.is_none()));
    }

    /// A street with a yard in it, twice: each has a post with an anchor, and the street has one on a wall of its own.
    fn street() -> (Model, MadeOf) {
        let (mut model, mut made_of) = yard("post", true, 1, 0.0);
        let (yard, part) = (model.parts.clone(), model.parts[1].clone());
        let post = made_of.fixings[0].ends.all()[0].clone();
        let named = |name: &str, parent: Option<usize>, mesh: Option<usize>| Part {
            name: name.to_owned(),
            parent,
            mesh,
            ..part.clone()
        };
        // A wall is two boxes.
        let of_box = model.meshes[0].surfaces[0].clone();
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces: vec![of_box.clone(), of_box],
        });
        model.parts = vec![
            named("street", None, None),
            named("wall", Some(0), Some(1)),
            named("pin", Some(0), None),
        ];
        let anchor = |point: usize, part: usize| {
            let post = post.clone();
            anchored(point, End { part, ..post })
        };
        made_of.fixings = vec![anchor(2, 1)];
        let given = |rank: usize| -> Option<Arc<[usize]>> { Some(Arc::from([rank])) };
        made_of.parts = vec![given(0), None, None];
        for name in ["west", "east"] {
            let root = model.parts.len();
            model.parts.push(named(name, Some(0), None));
            let own = yard[1..].iter().cloned();
            model.parts.extend(own.map(|it| Part {
                parent: Some(root),
                ..it
            }));
            made_of.parts.extend([given(1), None, None]);
            made_of.fixings.push(anchor(root + 2, root + 1));
        }
        made_of.roles = vec![None; model.parts.len()];
        (model, made_of)
    }

    #[test]
    fn each_model_that_is_placed_has_its_own_limit() {
        let (model, made_of) = street();
        let identities = identities_of(&model, &made_of);
        let [wall, west, east] = &made_of.fixings[..] else {
            panic!("{:?}", made_of.fixings)
        };
        let judge = || {
            Judge::new(
                (&model, &made_of),
                None,
                &identities,
                made_of.fixings.iter(),
            )
        };
        // As a build, which has an output for each: a heavy wall of the street allows nothing more to a yard.
        let mut fresh = judge();
        assert_eq!(fresh.models.len(), 3);
        for (root, triangles) in [(0_usize, 24), (3, 12), (6, 12)] {
            let work = &mut fresh.models.get_mut(&root).unwrap().work;
            assert!(work.take(20_000_000 + 400 * triangles).is_ok(), "{root}");
            assert!(work.take(1).is_err(), "{root}");
        }
        let mut judge = judge();
        judge.models.get_mut(&3).unwrap().work = Work::of(1);
        assert!(judge.of(wall).is_ok() && judge.of(west).is_err() && judge.of(east).is_ok());
        let what = judge.not_looked_at(west);
        let wanted = "the 1 fixing of \"street/west\" is not looked at, as that takes too long, and a build that has it is refused: ";
        assert!(what.starts_with(wanted), "{what}");
        assert!(what.ends_with("The heaviest is \"post\", of 12 triangles"));
    }

    #[test]
    fn many_models_have_a_limit_together() {
        let (model, made_of) = street();
        let identities = identities_of(&model, &made_of);
        let all = &made_of.fixings;
        let mut judge = Judge::new((&model, &made_of), None, &identities, all.iter());
        judge.all = Work::of(1);
        let what = judge.known(&all[0]).err();
        assert_eq!(what.as_deref(), Some(TOGETHER));
        // Nor is another one looked at, and none of them is refused for itself.
        assert!(all.iter().all(|fixing| judge.known(fixing).is_err()));
        assert!(judge.refused.is_empty());
        // One alone never reaches it, with all the triangles of a run.
        let most = Budget::default().triangles as usize;
        assert!(20_000_000 + 400 * most < MOST_LOOKS);
    }

    /// The street, whose pin is too far from its wall, and whose yards have so many anchors more: on four thousand boxes
    /// at one place, which a ray meets all. A place is measured once, and counts for each of them. The first one of each
    /// yard is too far too.
    fn crowded(west: usize, east: usize) -> (Model, MadeOf) {
        let (mut model, mut made_of) = street();
        let boxes = &mut model.meshes[0].surfaces[0].triangles;
        *boxes = boxes.repeat(4_000);
        let [wall, posts @ ..] = &made_of.fixings[..] else {
            panic!("{:?}", made_of.fixings)
        };
        let away = |fixing: &Fixing| {
            let end = fixing.ends.all()[0].clone();
            let place = Place::HERE.moved([3.0, 0.13, 0.21]).unwrap();
            anchored(fixing.point, End { place, ..end })
        };
        let mut fixings = vec![away(wall)];
        for (post, more) in posts.iter().zip([west, east]) {
            fixings.push(away(post));
            fixings.extend(vec![post.clone(); more]);
        }
        made_of.fixings = fixings;
        (model, made_of)
    }

    #[test]
    fn a_model_that_is_refused_silences_no_other() {
        let (model, made_of) = crowded(4_000, 1);
        let found = findings(&model, &made_of, true);
        let said = |found: &[Finding]| -> Vec<(FindingKind, Option<String>)> {
            let all = found.iter();
            all.map(|it| (it.kind, it.object.clone())).collect()
        };
        let about = |kind: FindingKind, path: &str| (kind, Some(path.to_owned()));
        // What was found in it before its end is not said.
        let wanted = [
            about(FindingKind::NotRead, "street/west"),
            about(FindingKind::HoldsNothing, "street/pin"),
            about(FindingKind::HoldsNothing, "street/east/pin_0"),
        ];
        assert_eq!(said(&found), wanted);
        let what = "the 4,001 fixings of \"street/west\" are not looked at, as that takes too long, and a build that has them is refused: ";
        assert!(found[0].what.starts_with(what), "{}", found[0].what);
        let heaviest = "The heaviest is \"post\", of 48,000 triangles";
        assert!(found[0].what.ends_with(heaviest), "{}", found[0].what);

        // Each has its line, with the mark of those that are not looked at.
        let looks = Places::of(&model).looks(&Changes::default());
        let (all, refused) = facts(&model, &made_of, &looks, || true).unwrap();
        assert_eq!(refused, found[..1]);
        assert_eq!(all.len(), made_of.fixings.len());
        assert_eq!(all[0].left_out, Some(Reason::TooFar));
        let (west, east) = all[1..].split_at(4_001);
        assert!(west.iter().all(|fixing| {
            let is_marked = fixing.left_out == Some(Reason::NotLookedAt);
            is_marked && fixing.what.is_none() && fixing.ends[0].distance.is_none()
        }));
        assert_eq!(west[0].ends[0].path, "street/west/post");
        assert!(west[0].findings().is_empty());
        assert_eq!(east[0].left_out, Some(Reason::TooFar));
        assert_eq!(
            (east[1].left_out, east[1].ends[0].distance),
            (None, Some(0.0))
        );

        // Two of them are said, each once.
        let (model, made_of) = crowded(4_000, 4_000);
        let wanted = [
            about(FindingKind::NotRead, "street/west"),
            about(FindingKind::NotRead, "street/east"),
            about(FindingKind::HoldsNothing, "street/pin"),
        ];
        assert_eq!(said(&findings(&model, &made_of, true)), wanted);
    }

    #[test]
    fn a_search_that_nobody_waits_for_stops() {
        let (model, made_of) = street();
        let looks = Places::of(&model).looks(&Changes::default());
        // Between two fixings: none of these has enough looks to ask.
        let given_up = facts(&model, &made_of, &looks, || false);
        assert_eq!(given_up.err().as_deref(), Some(""));
        // In one that is long, which was asked once before it.
        let (model, mut made_of) = crowded(1, 1);
        let looks = Places::of(&model).looks(&Changes::default());
        made_of.fixings = vec![made_of.fixings[2].clone()];
        let asked = Cell::new(0);
        let given_up = facts(&model, &made_of, &looks, move || {
            asked.replace(asked.get() + 1) == 0
        });
        assert_eq!(given_up.err().as_deref(), Some(""));
    }

    #[test]
    fn what_a_hand_undid_is_given_up_when_nobody_waits_for_it() {
        let (model, made_of) = crowded(1, 1);
        // The post of the yard in the west.
        let post = 4;
        let away = Mat4::from_translation(Vec3::Z);
        let mut puts = Puts::default();
        puts.moved.push(Put {
            part: post,
            local: away,
            world: away,
        });
        let is_found = |go_on: &GoOn| {
            let of = (&model, &made_of);
            let undone = undone_once_put(of, &puts, &[post], true, go_on);
            [
                undone.is_some(),
                held_once_put(&model, &made_of, &puts, &[post], go_on).is_some(),
            ]
        };
        assert_eq!(is_found(&waited_for()), [true, true]);
        // Before any is measured, then in the first of them: each is asked from the start.
        let never: GoOn = Rc::new(|| false);
        assert_eq!(is_found(&never), [false, false]);
        let once = || -> GoOn {
            let asked = Cell::new(0);
            Rc::new(move || asked.replace(asked.get() + 1) == 0)
        };
        let of = (&model, &made_of);
        assert!(undone_once_put(of, &puts, &[post], true, &once()).is_none());
        assert!(held_once_put(&model, &made_of, &puts, &[post], &once()).is_none());
    }

    #[test]
    fn a_model_that_is_there_twice_is_looked_at_once() {
        let (model, made_of) = street();
        let identities = identities_of(&model, &made_of);
        let all = &made_of.fixings;
        let mut judge = Judge::new((&model, &made_of), None, &identities, all.iter());
        for fixing in all {
            assert!(judge.of(fixing).unwrap().left_out.is_none());
        }
        // The wall, then the post of both.
        let measured = judge.known.values().map(|(_, measured)| measured.len());
        assert_eq!(measured.collect::<Vec<_>>(), [1, 1]);
        // It counts for each, as it would in a build of it alone.
        let taken = [3_usize, 6].map(|root| judge.models[&root].work.taken());
        assert!(taken[0] > 0 && taken[0] == taken[1], "{taken:?}");
        // And once in what all of them take, whichever comes first.
        let once = judge.all.taken();
        assert_eq!(once, judge.models[&0].work.taken() + taken[0]);
        let mut other_way = Judge::new((&model, &made_of), None, &identities, all.iter());
        for fixing in all.iter().rev() {
            assert!(other_way.of(fixing).is_ok());
        }
        assert_eq!(other_way.all.taken(), once);
    }

    #[test]
    fn a_long_name_is_not_joined_to_its_end() {
        let (mut model, made_of) = yard("post", true, 1, 0.0);
        model.parts[1].name = "é".repeat(1 << 20);
        let identities = identities_of(&model, &made_of);
        let of = (&model, &made_of);
        let name = called(of, &identities, 0, 1);
        assert_eq!(name.chars().count(), LONGEST_NAME + 1);
        assert_eq!(quoted(&name), quoted(&model.parts[1].name));
        assert_eq!(called(of, &identities, 0, 2), "pin_0");
        assert_eq!(called(of, &identities, 0, 0), "yard");
    }

    #[test]
    fn long_names_are_counted_before_they_are_kept() {
        // Those of a file have no end: more than 16 MiB once seventeen fixings say a name of one.
        let long = "a".repeat(1 << 20);
        assert_eq!(facts_of(&yard(&long, true, 2, 3.0)).unwrap().len(), 2);
        let yard = yard(&long, true, 17, 3.0);
        let what = "the fixings are not looked at, as the names of what they hold take more than 16,777,216 bytes in all: give shorter names to the parts";
        assert_eq!(facts_of(&yard).err().as_deref(), Some(what));
        // A sentence cuts the name of a part: only that of a point is whole.
        let (mut model, made_of) = self::yard("post", true, 17, 3.0);
        model.parts[0].name = long;
        let found = findings(&model, &made_of, true);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, FindingKind::NotRead);
        assert_eq!((&*found[0].place, &*found[0].what), ("fixings", what));
    }
}
