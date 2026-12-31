//! What the pieces that a hand put meet: a crate that goes through a wall, a lamp that hangs over
//! nothing. `docs/assemblies.md` says it for whoever places them.
//!
//! Shapes that go into each other are how most models are made, so only the pieces of a text of
//! [places given by hand](crate::by_hand) are judged, each against all the rest. The rest is cut in
//! bodies, by what a hand would move or a script would draw: the outermost occurrence of a model, with
//! all it holds, or a part that is drawn. A body has a tree of boxes around its triangles, made when a
//! piece comes near it.
//!
//! A piece goes through a body when their triangles cross, or when a skin of one is inside the other,
//! and when nothing frees it that moves each of its points by 5 mm at most along each of its axes: it
//! is drawn in on all its sides, then made larger, as a lid that is drawn in closes on what it covers,
//! then shifted each way. The depth of two triangles would not say it, as those of a round piece are
//! smaller than that length. How deep is said of the two boxes.
//!
//! A window looks again after each gesture. It keeps the [trees](Looked) of what did not move, and asks all
//! the rest again: with the trees, that is quick. A tree that is kept counts for as many looks as when it
//! was made, for a model that takes too long to be so for the window as for the command.
//!
//! What a movement moves is then looked at on its way, against the pieces alone: see `on_the_way.rs`.

mod on_the_way;

use std::collections::{HashMap, HashSet};
use std::iter;
use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DMat4, DVec3, Mat4, Vec3};

pub use self::on_the_way::{Moved, once_put};

use self::on_the_way::{Found, Hit, Ways, corners_of};

use crate::apart::{Cut, Node, RAYS, Work, between, build, crosses, gap, meets};
use crate::by_hand::standing::Puts;
use crate::by_hand::{AIR, MOST_SAID};
use crate::conflicts::{MOST_TRIANGLES, ROUNDED, SAME_PLANE};
use crate::declared::quoted;
use crate::facts::Facts;
use crate::masks::space::Triangle;
use crate::model::{Bounds, Mesh, Model, Surface};
use crate::report::{Finding, FindingKind};
use crate::shape::{Groups, NONE, joined};
use crate::solids::grouped;

/// What is let through, in metres: less is a number that was rounded, or a piece put against another.
const LET: f64 = 0.005;

/// No point of a piece moves farther when it is freed: [`LET`] along three axes.
const FARTHEST_MOVE: f64 = 2.0 * LET;

/// What is left of the size of a piece that is drawn in, at least: one that is flat stays a shape.
const LEAST_SIZE: f64 = 0.1;

/// The looks that a model may take, and so many more for each triangle in a tree, as for the pieces that
/// are [apart](crate::apart).
const LOOKS: usize = 50_000_000;
const LOOKS_BY_TRIANGLE: usize = 400;

/// How many bodies are passed by in the time of a look.
const PASSED: usize = 8;

/// A piece that a hand put, and that is there.
pub struct Put<'a> {
    /// The path of its part.
    pub key: &'a str,
    /// Its table in its text: `yard.placed.toml:3`.
    pub place: String,
    /// What it is right that it meets: see [`Piece::meant`](crate::by_hand::Piece::meant).
    pub meant: &'a [String],
}

/// What a piece meets, as whoever shows it needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Meeting {
    /// The word of `meant` that says it is right: the path of a part, or [`AIR`].
    pub word: String,
    /// None for what it meets where it is.
    pub on_the_way: Option<OnTheWay>,
}

/// The moment of a movement when a piece is first in its way.
#[derive(Clone, Debug, PartialEq)]
pub struct OnTheWay {
    /// The part of the model that declares it: see [`Moved::part`].
    pub of: usize,
    pub movement: String,
    /// In seconds from its start.
    pub from: f64,
}

/// What the pieces that a hand put go through, those that touch nothing and those that are in the way of
/// what moves, in their order. A pair of them that goes through each other is said once. `facts` are those
/// of the model, and `moved` its own movements and those of the models that it places.
pub fn of(model: &Model, facts: &Facts, put: &[Put<'_>], moved: &[Moved<'_>]) -> Vec<Finding> {
    let work = Work::of(LOOKS);
    said(model, facts, (put, true), moved, work, &mut Trees::new())
}

/// The trees of the bodies that were looked at, by the parts of each: the one that names it, then those
/// that it draws.
type Trees = HashMap<Vec<usize>, Kept>;

struct Kept {
    /// Where these parts were.
    worlds: Vec<Mat4>,
    shape: Arc<Shape>,
    /// What it took to make it.
    looks: usize,
}

/// A model whose pieces a hand goes on moving, to be looked at again and again.
pub struct Looked {
    /// As it was made: only what the looks need of it.
    model: Model,
    trees: Trees,
}

impl Looked {
    pub fn new(model: &Model) -> Self {
        let bare = |surface: &Surface| Surface {
            positions: surface.positions.clone(),
            triangles: surface.triangles.clone(),
            ..Surface::default()
        };
        let meshes = model.meshes.iter().map(|mesh| Mesh {
            name: String::new(),
            surfaces: mesh.surfaces.iter().map(bare).collect(),
        });
        Self {
            model: Model {
                parts: model.parts.clone(),
                meshes: meshes.collect(),
                ..Model::default()
            },
            trees: Trees::new(),
        }
    }

    /// The same as [`of`], once these places are put on the model: `put` are the pieces of the text that
    /// gave them. What is meant and changes nothing is left out: it is a finding of the text, and not of what
    /// is met. None as soon as `wanted` says no.
    pub fn look(
        &mut self,
        puts: &Puts,
        (facts, put): (&Facts, &[Put<'_>]),
        moved: &[Moved<'_>],
        wanted: &Arc<AtomicBool>,
    ) -> Option<Vec<Finding>> {
        let mut puts = puts.clone();
        puts.swap(&mut self.model);
        // What was taken away is still a part of it, that draws nothing.
        let away = |part: usize| (part, self.model.parts[part].mesh.take());
        let gone: Vec<(usize, Option<usize>)> = puts.gone.iter().copied().map(away).collect();
        let work = Work {
            wanted: Some(wanted.clone()),
            ..Work::of(LOOKS)
        };
        let found = said(
            &self.model,
            facts,
            (put, false),
            moved,
            work,
            &mut self.trees,
        );
        for (part, mesh) in gone {
            self.model.parts[part].mesh = mesh;
        }
        puts.swap(&mut self.model);
        wanted.load(Ordering::Relaxed).then_some(found)
    }
}

/// `tells_useless` is for what is meant and changes nothing. `trees` are those of the last look, and then
/// those of this one.
fn said(
    model: &Model,
    facts: &Facts,
    (put, tells_useless): (&[Put<'_>], bool),
    moved: &[Moved<'_>],
    work: Work,
    trees: &mut Trees,
) -> Vec<Finding> {
    if put.is_empty() {
        return Vec::new();
    }
    let mut space = Space::of(model, facts, put, work, mem::take(trees));
    let mut own = vec![None; put.len()];
    for (at, body) in space.bodies.iter().enumerate() {
        if let Some(rank) = body.rank {
            own[rank] = Some(at);
        }
    }
    let mut judged = Vec::with_capacity(put.len());
    for &body in &own {
        // One that is not there meets nothing.
        let met = body.map_or(Ok(Met::default()), |body| space.judge(body));
        match met {
            Ok(met) => judged.push(met),
            Err(Cut) => break,
        }
    }

    let path_of = |part: usize| facts.parts[part].path.as_str();
    let meant: Vec<HashSet<&str>> = put
        .iter()
        .map(|it| it.meant.iter().map(String::as_str).collect())
        .collect();
    let mut on_the_way: Vec<Found<'_>> = Vec::with_capacity(put.len());
    // Nothing more is looked at once the work is over.
    let ways = (judged.len() == put.len()).then(|| Ways::of(&mut space, moved));
    let ways = ways.and_then(Result::ok);
    if let Some(ways) = &ways {
        for (rank, body) in own.iter().enumerate() {
            let is_meant = |part: usize, other: Option<usize>| {
                meant[rank].contains(path_of(part))
                    || other.is_some_and(|other| meant[other].contains(put[rank].key))
            };
            let found = body.map_or(Ok(Found::default()), |body| {
                ways.judge(&mut space, body, &is_meant)
            });
            match found {
                Ok(found) => on_the_way.push(found),
                Err(Cut) => break,
            }
        }
    }
    let dropped = ways.map_or_else(Vec::new, |ways| ways.dropped);
    // What is meant and has its effect on the way.
    let mut of_use: Vec<HashSet<&str>> = vec![HashSet::new(); put.len()];
    for (rank, found) in on_the_way.iter().enumerate() {
        for &(part, other) in &found.meant {
            of_use[rank].insert(path_of(part));
            if let Some(other) = other {
                of_use[other].insert(put[rank].key);
            }
        }
    }
    // The movements of the script itself that would take each piece elsewhere.
    let own_moves = moved.iter().filter(|it| it.part == 0);
    let mut left: HashMap<&str, Vec<&str>> = HashMap::new();
    for moving in own_moves
        .flat_map(|it| it.moves)
        .flat_map(|it| &it.movements)
    {
        for part in &moving.noted.stays {
            left.entry(path_of(*part)).or_default().push(&moving.name);
        }
    }
    let is_own_unknown = moved.iter().any(|it| it.part == 0 && it.moves.is_none());
    let unknown = moved.iter().filter(|it| it.moves.is_none());
    let unknown = unknown.map(|it| it.part);
    let unknown = unknown.chain(dropped.iter().map(|it| it.1));
    let unknown: Vec<&str> = unknown.map(path_of).collect();

    let path = |body: usize| path_of(space.bodies[body].part);
    let mut findings = Vec::new();
    let mut without_effect = 0;
    for (rank, (piece, met)) in put.iter().zip(&judged).enumerate() {
        let name = piece.key.rsplit_once('/').map_or(piece.key, |it| it.1);
        let mut say = |kind, what: String, meeting: Option<Meeting>| {
            let finding = Finding::new(kind, piece.place.as_str(), what);
            findings.push(Finding {
                meeting: meeting.map(Box::new),
                ..finding.about(Some(piece.key.to_owned()), None)
            });
        };
        let at_rest = |word: &str| {
            Some(Meeting {
                word: word.to_owned(),
                on_the_way: None,
            })
        };
        for &(body, deep) in &met.through {
            let other = space.bodies[body].rank;
            let is_said = other.is_some_and(|other| other < rank);
            let is_meant = meant[rank].contains(path(body))
                || other.is_some_and(|other| meant[other].contains(piece.key));
            if !is_said && !is_meant {
                // Whole, as `meant` takes it.
                let what = format!(
                    "{name} goes through {:?} by {}",
                    path(body),
                    millimetres(deep)
                );
                say(FindingKind::GoesThrough, what, at_rest(path(body)));
            }
        }
        if let Some(nearest) = met.nearest.as_ref().filter(|_| !meant[rank].contains(AIR)) {
            let what = format!(
                "{name} touches nothing: {} {} {:?}",
                millimetres(nearest.far),
                nearest.way,
                path(nearest.body)
            );
            say(FindingKind::TouchesNothing, what, at_rest(AIR));
        }
        let found = on_the_way.get(rank);
        let first: Vec<&Hit<'_>> = found.into_iter().flat_map(|it| &it.first).collect();
        for hit in &first {
            let mut what = format!(
                "{name} is in the way of {:?}, from {} s of {}",
                path_of(hit.part),
                tenths(hit.from),
                hit.movement
            );
            // A model may move a part of one that it places, whose own movement has the same name.
            let is_same = |it: &&&Hit<'_>| (it.movement, it.part) == (hit.movement, hit.part);
            if first.iter().filter(is_same).count() > 1 {
                what.push_str(&format!(", a movement of {:?}", path_of(hit.of)));
            }
            let meeting = Meeting {
                word: path_of(hit.part).to_owned(),
                on_the_way: Some(OnTheWay {
                    of: hit.of,
                    movement: hit.movement.to_owned(),
                    from: hit.from,
                }),
            };
            say(FindingKind::InTheWay, what, Some(meeting));
        }
        let left = left.get(piece.key).map_or(&[][..], Vec::as_slice);
        for &movement in left.iter().filter(|it| !meant[rank].contains(**it)) {
            let what = stays_said(name, movement);
            say(FindingKind::OutOfMotion, what, at_rest(movement));
        }
        // A movement that was not looked at may be what a word is for.
        let is_unknown = rank >= on_the_way.len() && !moved.is_empty();
        let may_be_of_use = |word: &str| {
            let mut unknown = unknown.iter();
            is_unknown
                || is_own_unknown && !word.contains('/')
                || unknown.any(|it| is_in(word, it) || is_in(it, piece.key))
        };
        let through: HashSet<&str> = met.through.iter().map(|it| path(it.0)).collect();
        let on_its_way = first.iter().map(|hit| hit.part);
        let meant_there = found.into_iter().flat_map(|it| &it.meant).map(|it| it.0);
        let on_its_way = on_its_way.chain(meant_there).map(path_of);
        let paths = met.through.iter().map(|it| path(it.0)).chain(on_its_way);
        let paths: Vec<&str> = paths.collect();
        // What holds what is met, or is in it, is not what the warning says.
        let near = |word: &str| {
            let mut paths = paths.iter();
            paths.find(|it| is_in(it, word) || is_in(word, it))
        };
        for word in piece.meant.iter().filter(|_| tells_useless) {
            let what = match word.as_str() {
                word if left.contains(&word) => continue,
                AIR if met.touches => {
                    format!(
                        "`meant` says {AIR:?}, and {name} touches something: it changes nothing"
                    )
                }
                AIR => continue,
                word if through.contains(word) || of_use[rank].contains(word) => continue,
                word if may_be_of_use(word) => continue,
                word => match near(word) {
                    Some(path) => format!(
                        "`meant` names {}, and {name} meets {path:?}: it changes nothing, as only the path that is met does",
                        quoted(word)
                    ),
                    None => format!(
                        "`meant` names {}, which {name} neither goes through nor is in the way of: it changes nothing",
                        quoted(word)
                    ),
                },
            };
            without_effect += 1;
            if without_effect <= MOST_SAID {
                say(FindingKind::NotRead, what, None);
            }
        }
    }
    if without_effect > MOST_SAID {
        let more = without_effect - MOST_SAID;
        let what = format!(
            "and {} more of what is `meant` changes nothing",
            grouped(more as u64)
        );
        findings.push(Finding::new(FindingKind::NotRead, "", what));
    }
    if let Some(&(movement, part)) = dropped.first() {
        let of = path_of(part);
        let which = match dropped.len() {
            1 => format!("the movement {movement} of {of:?} is"),
            count => format!(
                "{} movements, the first {movement} of {of:?}, are",
                grouped(count as u64)
            ),
        };
        let what = format!(
            "{which} not looked at: a place on the way has numbers that are too large, or is flat"
        );
        findings.push(Finding::new(FindingKind::NotTried, "", what));
    }
    if on_the_way.len() < put.len() {
        let at_rest = grouped(judged.len() as u64);
        let looked_at = match moved.iter().any(|it| it.moves.is_some()) {
            true => format!(
                "the first {at_rest} were looked at where they are, and the first {} on the way of what moves",
                grouped(on_the_way.len() as u64)
            ),
            false => format!("the first {at_rest} were looked at for what they meet"),
        };
        let what = format!(
            "of the {} pieces put by hand, {looked_at}: the model takes too long",
            grouped(put.len() as u64)
        );
        findings.push(Finding::new(FindingKind::NotRead, "", what));
    }
    let is_whole = space.work.is_wanted();
    *trees = space.kept;
    if !is_whole {
        // What it did not come to may be of use to the next look.
        for (parts, kept) in space.before {
            trees.entry(parts).or_insert(kept);
        }
    }
    findings
}

/// What is said of a piece, by its name, that a movement of its script does not move any more.
pub fn stays_said(name: &str, movement: &str) -> String {
    format!(
        "{name} is placed by hand and does not follow the movement {} any more: the script moves it",
        quoted(movement)
    )
}

/// A length that is over [`LET`], for whoever reads: `240 mm`, `5.4 mm`.
fn millimetres(metres: f64) -> String {
    let long = metres * 1e3;
    if long >= 10.0 {
        return format!("{} mm", grouped(long.round() as u64));
    }
    let said = format!("{long:.1}");
    format!("{} mm", said.trim_end_matches(".0"))
}

/// A time in seconds, for whoever reads: `0.6`, `2`.
fn tenths(seconds: f64) -> String {
    let said = format!("{seconds:.1}");
    said.trim_end_matches(".0").to_owned()
}

/// Whether a path is that of a part, or of something in it.
fn is_in(path: &str, holder: &str) -> bool {
    let rest = path.strip_prefix(holder);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What a piece meets.
#[derive(Default)]
struct Met {
    /// The bodies that it goes through, and how deep, in metres.
    through: Vec<(usize, f64)>,
    touches: bool,
    /// When it touches nothing. None too when there is nothing else in the model.
    nearest: Option<Nearest>,
}

struct Nearest {
    body: usize,
    /// In metres.
    far: f64,
    /// `over`, `under` or `beside` it.
    way: &'static str,
}

/// One of the things that are told apart.
struct Body {
    /// The part that names it.
    part: usize,
    /// Those that it draws.
    parts: Vec<usize>,
    /// None when it draws nothing.
    bounds: Option<Bounds>,
    /// Its place among the pieces that a hand put, when it is one.
    rank: Option<usize>,
    /// Made when it is asked for.
    shape: Option<Arc<Shape>>,
}

impl Body {
    fn of(part: usize, rank: Option<usize>) -> Self {
        Self {
            part,
            parts: Vec::new(),
            bounds: None,
            rank,
            shape: None,
        }
    }
}

struct Space<'a> {
    model: &'a Model,
    bodies: Vec<Body>,
    /// How deep each pair that was looked at goes, the first body first: two pieces of a hand meet once.
    known: HashMap<[usize; 2], Option<f64>>,
    /// The triangles that are in a tree.
    triangles: usize,
    work: Work,
    /// The trees of the look before that were not asked for yet, and those of this one.
    before: Trees,
    kept: Trees,
}

impl<'a> Space<'a> {
    fn of(model: &'a Model, facts: &Facts, put: &[Put<'_>], work: Work, before: Trees) -> Self {
        let ranks: HashMap<&str, usize> = put.iter().map(|it| it.key).zip(0..).collect();
        let mut bodies: Vec<Body> = Vec::new();
        // The body that each part is in with all it holds. The parents come before their parts.
        let mut held: Vec<Option<usize>> = Vec::with_capacity(model.parts.len());
        for (index, part) in model.parts.iter().enumerate() {
            let said = facts.parts.get(index);
            let rank = said.and_then(|it| ranks.get(it.path.as_str()).copied());
            // The model itself is an occurrence too, and holds all the others.
            let is_placed = part.parent.is_some() && said.is_some_and(|it| it.source.is_some());
            let around = part.parent.and_then(|parent| held[parent]);
            let mut body = around.filter(|_| rank.is_none());
            if body.is_none() && (rank.is_some() || is_placed) {
                bodies.push(Body::of(index, rank));
                body = Some(bodies.len() - 1);
            }
            held.push(body);
            let Some(bounds) = model.part_bounds(index) else {
                continue;
            };
            let at = body.unwrap_or_else(|| {
                bodies.push(Body::of(index, None));
                bodies.len() - 1
            });
            let body = &mut bodies[at];
            body.parts.push(index);
            body.bounds = Some(body.bounds.map_or(bounds, |known| known.and(bounds)));
        }
        Self {
            model,
            bodies,
            known: HashMap::new(),
            triangles: 0,
            work,
            before,
            kept: Trees::new(),
        }
    }

    fn judge(&mut self, body: usize) -> Result<Met, Cut> {
        let mut met = Met::default();
        self.work.looks += self.bodies.len() / PASSED;
        self.work.look()?;
        let Some(own) = self.bodies[body].bounds else {
            return Ok(met);
        };
        let others = self.bodies.iter().enumerate().filter(|it| it.0 != body);
        let mut others: Vec<(f64, usize)> = others
            .filter_map(|(at, other)| {
                let bounds = other.bounds?;
                Some((gap([own.min, own.max], [bounds.min, bounds.max]), at))
            })
            .collect();
        for &(_, other) in others.iter().filter(|(far, _)| *far <= LET) {
            if let Some(deep) = self.through(body, other)? {
                met.through.push((other, deep));
                met.touches = true;
            }
            if !met.touches {
                let nearest = self.nearest(body, other, 2.0 * LET)?;
                met.touches = nearest.is_some_and(|it| it.far <= LET);
            }
        }
        if met.touches {
            return Ok(met);
        }
        others.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (least, other) in others {
            let far = met.nearest.as_ref().map_or(f64::INFINITY, |it| it.far);
            if least >= far {
                break;
            }
            if let Some(nearer) = self.nearest(body, other, far)? {
                met.nearest = Some(nearer);
            }
        }
        Ok(met)
    }

    /// Makes the shape of a body, the first time.
    fn look_at(&mut self, body: usize) -> Result<(), Cut> {
        let body = &mut self.bodies[body];
        if body.shape.is_some() {
            return Ok(());
        }
        let mesh = |part: &usize| self.model.parts[*part].mesh;
        let meshes = body.parts.iter().filter_map(mesh);
        let count: usize = meshes
            .map(|mesh| self.model.meshes[mesh].triangle_count())
            .sum();
        self.triangles += count;
        if self.triangles > MOST_TRIANGLES {
            return Err(Cut);
        }
        self.work.end += LOOKS_BY_TRIANGLE * count;
        let parts: Vec<usize> = iter::once(body.part).chain(body.parts.clone()).collect();
        let world = |part: &usize| self.model.parts[*part].world;
        let worlds: Vec<Mat4> = parts.iter().map(world).collect();
        let known = self.before.remove(&parts);
        let kept = match known.filter(|kept| kept.worlds == worlds) {
            Some(kept) => {
                self.work.looks += kept.looks;
                kept
            }
            None => {
                let before = self.work.looks;
                let shape = Shape::of(self.model, body, &mut self.work)?;
                Kept {
                    worlds,
                    shape: Arc::new(shape),
                    looks: self.work.looks - before,
                }
            }
        };
        body.shape = Some(kept.shape.clone());
        self.kept.insert(parts, kept);
        if self.work.looks > self.work.end {
            return Err(Cut);
        }
        Ok(())
    }

    /// How deep a piece goes through a body, in metres. None when it does not.
    fn through(&mut self, piece: usize, other: usize) -> Result<Option<f64>, Cut> {
        let pair = [piece.min(other), piece.max(other)];
        if let Some(known) = self.known.get(&pair) {
            return Ok(*known);
        }
        self.look_at(piece)?;
        self.look_at(other)?;
        let shapes = [piece, other].map(|at| self.bodies[at].shape.as_ref());
        let [Some(one), Some(two)] = shapes else {
            return Ok(None);
        };
        let deep = one.through(two, &mut self.work)?;
        self.known.insert(pair, deep);
        Ok(deep)
    }

    /// The way from a body to a piece, when it is shorter than this.
    fn nearest(&mut self, piece: usize, other: usize, bound: f64) -> Result<Option<Nearest>, Cut> {
        self.look_at(piece)?;
        self.look_at(other)?;
        let shapes = [piece, other].map(|at| self.bodies[at].shape.as_ref());
        let [Some(one), Some(two)] = shapes else {
            return Ok(None);
        };
        let nearest = one.nearest(two, bound, &mut self.work)?;
        Ok(nearest.map(|(far, faces)| Nearest {
            body: other,
            far,
            way: one.way(two, far, faces),
        }))
    }
}

/// A box that is turned with what it is around.
struct Frame {
    /// Of length 1, each at a right angle to the others.
    axes: [DVec3; 3],
    /// Along those axes.
    middle: DVec3,
    half: DVec3,
}

impl Frame {
    /// Along two axes, the second one only as far as it is across the first.
    fn of([x, y]: [DVec3; 2], points: &[Vec3]) -> Self {
        let x = x.normalize_or(DVec3::X);
        let aside = if x.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        let aside = x.cross(aside).normalize_or_zero();
        let y = (y - x * y.dot(x)).normalize_or(aside);
        let mut frame = Self {
            axes: [x, y, x.cross(y)],
            middle: DVec3::ZERO,
            half: DVec3::ZERO,
        };
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for point in points {
            let place = frame.inside(point.as_dvec3());
            (low, high) = (low.min(place), high.max(place));
        }
        frame.middle = (low + high) / 2.0;
        frame.half = (high - low) / 2.0;
        frame
    }

    /// A box around this one once it is put elsewhere.
    fn put(&self, by: &DMat4) -> Self {
        let [x, y, _] = self.axes;
        let corners = corners_of([self.middle - self.half, self.middle + self.half]);
        let corners = corners.map(|it| by.transform_point3(self.outside(it)).as_vec3());
        Self::of([x, y].map(|axis| by.transform_vector3(axis)), &corners)
    }

    /// A place of the model, along the axes.
    fn inside(&self, point: DVec3) -> DVec3 {
        DVec3::from_array(self.axes.map(|axis| point.dot(axis)))
    }

    /// The same the other way.
    fn outside(&self, place: DVec3) -> DVec3 {
        let [x, y, z] = self.axes;
        x * place.x + y * place.y + z * place.z
    }

    /// How far the box goes along an axis of the model, on each side of its middle.
    fn reach(&self, axis: DVec3) -> f64 {
        let shares = self.axes.map(|own| own.dot(axis).abs());
        DVec3::from_array(shares).dot(self.half)
    }

    /// The shortest way that takes one box out of the other. Nothing, or less, when they do not meet.
    fn way_out(&self, other: &Self) -> f64 {
        let across = self.axes.iter().flat_map(|one| {
            let axes = other.axes.iter().map(move |two| one.cross(*two));
            axes.filter(|axis| axis.length_squared() > 1e-6)
        });
        let axes = self.axes.iter().chain(&other.axes).copied();
        let axes = axes.chain(across.map(DVec3::normalize_or_zero));
        let apart = self.outside(self.middle) - other.outside(other.middle);
        axes.map(|axis| self.reach(axis) + other.reach(axis) - apart.dot(axis).abs())
            .fold(f64::INFINITY, f64::min)
    }
}

/// A small change of a piece, along the axes of its box: its size around the middle, then its place.
struct Nudge {
    size: DVec3,
    shift: DVec3,
}

impl Nudge {
    /// Those that may free a piece from what it is only against. `slack` is how exact its places are:
    /// one that is shifted is drawn in by a little more, as two shapes whose faces are in the same planes
    /// have no triangles that cross. One that is drawn in has its hollows closed around what is in them,
    /// so it is made larger too, by as little, then by all that is let through.
    fn all(half: DVec3, slack: f64) -> impl Iterator<Item = Self> {
        let less = move |by: f64| {
            let size = |half: f64| (1.0 - by / half).max(LEAST_SIZE);
            DVec3::from_array(half.to_array().map(size))
        };
        let more = move |by: f64| {
            // One that is flat has no size there to be made larger.
            let size = |half: f64| if half > 0.0 { 1.0 + by / half } else { 1.0 };
            DVec3::from_array(half.to_array().map(size))
        };
        let ways = [0.0, LET, -LET];
        let shifts = ways.into_iter().flat_map(move |y| {
            let rest = ways.into_iter().flat_map(move |x| ways.map(|z| (x, z)));
            rest.map(move |(x, z)| DVec3::new(x, y, z))
        });
        let shifts = shifts.filter(|shift| *shift != DVec3::ZERO);
        let sizes = [less(LET), more(3.0 * slack), more(LET)];
        let sized = sizes.into_iter().map(|size| Self {
            size,
            shift: DVec3::ZERO,
        });
        sized.chain(shifts.map(move |shift| Self {
            size: less(3.0 * slack),
            shift,
        }))
    }

    fn put(&self, frame: &Frame, point: DVec3) -> DVec3 {
        let from = frame.inside(point) - frame.middle;
        frame.outside(frame.middle + from * self.size + self.shift)
    }

    /// Where a place was before.
    fn back(&self, frame: &Frame, point: DVec3) -> DVec3 {
        let from = frame.inside(point) - frame.middle - self.shift;
        frame.outside(frame.middle + from / self.size)
    }
}

/// The triangles of a body, in the model, with a tree of boxes around them.
struct Shape {
    points: Vec<Vec3>,
    /// They turn anticlockwise seen from the front, also in a mirror.
    faces: Vec<[u32; 3]>,
    /// Whether the skin of each face is closed: only such a one has an inside.
    closed: Vec<bool>,
    /// A point of each skin, whatever it is.
    skins: Vec<u32>,
    order: Vec<u32>,
    /// The first one is around all.
    nodes: Vec<Node>,
    frame: Frame,
}

impl Shape {
    fn of(model: &Model, body: &Body, work: &mut Work) -> Result<Self, Cut> {
        let mut surfaces = Vec::new();
        let mut mirrored = Vec::new();
        for &part in &body.parts {
            let part = &model.parts[part];
            let Some(mesh) = part.mesh else { continue };
            for surface in &model.meshes[mesh].surfaces {
                surfaces.push((surface, part.world));
                mirrored.extend(iter::repeat_n(part.is_mirrored(), surface.triangles.len()));
            }
        }
        let (points, corners, _) = joined(&surfaces);
        let whole =
            |[a, b, c]: &[u32; 3]| ![a, b, c].contains(&&NONE) && a != b && b != c && c != a;
        let faces = corners.into_iter().zip(mirrored);
        let faces = faces.filter(|(face, _)| whole(face));
        let faces = faces.map(|([a, b, c], is_mirrored)| match is_mirrored {
            true => [a, c, b],
            false => [a, b, c],
        });
        let faces: Vec<[u32; 3]> = faces.collect();
        let skins = skins(points.len(), &faces);
        let world = &model.parts[body.part].world;
        let axes = [world.x_axis, world.y_axis].map(|axis| axis.truncate().as_dvec3());
        Self::around(points, faces, skins, axes, work)
    }

    /// The same, put elsewhere.
    fn put(&self, by: &DMat4, work: &mut Work) -> Result<Self, Cut> {
        let points = self.points.iter();
        let points = points.map(|point| by.transform_point3(point.as_dvec3()).as_vec3());
        let [x, y, _] = self.frame.axes;
        let axes = [x, y].map(|axis| by.transform_vector3(axis));
        let skins = (self.closed.clone(), self.skins.clone());
        Self::around(points.collect(), self.faces.clone(), skins, axes, work)
    }

    /// With the tree and the box, which is along these axes.
    fn around(
        points: Vec<Vec3>,
        faces: Vec<[u32; 3]>,
        (closed, skins): (Vec<bool>, Vec<u32>),
        axes: [DVec3; 2],
        work: &mut Work,
    ) -> Result<Self, Cut> {
        let of_face = |face: u32| {
            let [a, b, c] = faces[face as usize].map(|point| points[point as usize]);
            [a.min(b).min(c), a.max(b).max(c)]
        };
        let mut order: Vec<u32> = (0..faces.len() as u32).collect();
        let mut nodes = Vec::new();
        build(&mut nodes, &mut order, 0, &of_face, work)?;
        let frame = Frame::of(axes, &points);
        Ok(Self {
            points,
            faces,
            closed,
            skins,
            order,
            nodes,
            frame,
        })
    }

    fn point(&self, point: u32) -> DVec3 {
        self.points[point as usize].as_dvec3()
    }

    fn triangle(&self, face: u32) -> Triangle {
        triangle(self.faces[face as usize].map(|point| self.point(point)))
    }

    fn faces_of(&self, node: &Node) -> &[u32] {
        &self.order[node.items[0] as usize..node.items[1] as usize]
    }

    /// How far from the origin it goes along an axis.
    fn farthest(&self) -> f64 {
        let [low, high] = self.nodes[0].bounds();
        f64::from(low.abs().max(high.abs()).max_element())
    }

    /// How deep this piece goes through another body. None when it is only against it.
    fn through(&self, other: &Self, work: &mut Work) -> Result<Option<f64>, Cut> {
        if self.faces.is_empty() || other.faces.is_empty() {
            return Ok(None);
        }
        let deep = self.frame.way_out(&other.frame);
        if deep <= LET {
            return Ok(None);
        }
        let slack = SAME_PLANE.max(ROUNDED * self.farthest().max(other.farthest()));
        for nudge in Nudge::all(self.frame.half, slack) {
            if !self.meets(&nudge, other, slack, work)? {
                return Ok(None);
            }
        }
        Ok(Some(deep))
    }

    /// Whether this piece, once it is changed so, crosses another body, or one is inside the other.
    fn meets(&self, nudge: &Nudge, other: &Self, slack: f64, work: &mut Work) -> Result<bool, Cut> {
        let mut next = vec![[0_u32, 0]];
        while let Some([one, two]) = next.pop() {
            work.look()?;
            let (a, b) = (&self.nodes[one as usize], &other.nodes[two as usize]);
            if gap(a.bounds(), b.bounds()) > FARTHEST_MOVE {
                continue;
            }
            if let Some(pairs) = opened([one, two], [a, b]) {
                next.extend(pairs);
                continue;
            }
            for &face in self.faces_of(a) {
                let corners = self.triangle(face).corners;
                let moved = triangle(corners.map(|corner| nudge.put(&self.frame, corner)));
                for &across in other.faces_of(b) {
                    work.look()?;
                    if go_through(&moved, &other.triangle(across), slack) {
                        return Ok(true);
                    }
                }
            }
        }
        for &skin in &self.skins {
            let place = nudge.put(&self.frame, self.point(skin));
            if other.holds(place, work)? {
                return Ok(true);
            }
        }
        for &skin in &other.skins {
            let place = nudge.back(&self.frame, other.point(skin));
            if self.holds(place, work)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a place is inside, by the skins that are closed.
    fn holds(&self, place: DVec3, work: &mut Work) -> Result<bool, Cut> {
        work.look()?;
        let [low, high] = self.nodes[0].bounds().map(|corner| corner.as_dvec3());
        if place.cmplt(low).any() || place.cmpgt(high).any() {
            return Ok(false);
        }
        for along in RAYS {
            if self.turns(place, along, work)? == 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// How many more closed skins a ray goes out of than into. A hollow has a skin of its own, that looks
    /// into it, and two shapes may cover each other: whether the count is even says neither.
    fn turns(&self, from: DVec3, along: DVec3, work: &mut Work) -> Result<i32, Cut> {
        let mut turns = 0;
        let mut next = vec![0_u32];
        while let Some(node) = next.pop() {
            work.look()?;
            let node = &self.nodes[node as usize];
            if meets(node.bounds(), from, along).is_none() {
                continue;
            }
            if let Some(inside) = node.inside {
                next.extend(inside);
                continue;
            }
            for &face in self.faces_of(node) {
                if !self.closed[face as usize] {
                    continue;
                }
                let triangle = self.triangle(face);
                let way = if triangle.normal.dot(along) > 0.0 {
                    1
                } else {
                    -1
                };
                if crosses(triangle.corners, from, along) {
                    turns += way;
                }
            }
        }
        Ok(turns)
    }

    /// How far another body is, when it is nearer than `bound`, and the two faces that are so near.
    /// Under [`LET`], any that is.
    fn nearest(
        &self,
        other: &Self,
        bound: f64,
        work: &mut Work,
    ) -> Result<Option<(f64, [u32; 2])>, Cut> {
        let mut nearest = None;
        let mut best = bound;
        let mut next = vec![[0_u32, 0]];
        while let Some([one, two]) = next.pop() {
            work.look()?;
            let (a, b) = (&self.nodes[one as usize], &other.nodes[two as usize]);
            if gap(a.bounds(), b.bounds()) >= best {
                continue;
            }
            if let Some([first, second]) = opened([one, two], [a, b]) {
                let far = |[one, two]: [u32; 2]| {
                    let (a, b) = (&self.nodes[one as usize], &other.nodes[two as usize]);
                    gap(a.bounds(), b.bounds())
                };
                // The nearer one last, to be looked at first.
                next.extend(match far(first) < far(second) {
                    true => [second, first],
                    false => [first, second],
                });
                continue;
            }
            for &face in self.faces_of(a) {
                let triangle = self.triangle(face);
                for &across in other.faces_of(b) {
                    work.look()?;
                    let far = between(&triangle, &other.triangle(across));
                    if far < best {
                        best = far;
                        nearest = Some((far, [face, across]));
                    }
                }
            }
            if best <= LET {
                break;
            }
        }
        Ok(nearest)
    }

    /// The way from the face of another body to the one of this piece that is so far from it: a piece that
    /// is over something comes nearer to it by all that it is lowered.
    fn way(&self, other: &Self, far: f64, [face, across]: [u32; 2]) -> &'static str {
        let step = far * 1e-3;
        let corners = self.triangle(face).corners;
        let lowered = triangle(corners.map(|corner| corner - DVec3::Y * step));
        let nearer = far - between(&lowered, &other.triangle(across));
        // Half of a right angle.
        let most = step * std::f64::consts::FRAC_1_SQRT_2;
        if nearer > most {
            "over"
        } else if nearer < -most {
            "under"
        } else {
            "beside"
        }
    }
}

fn triangle(corners: [DVec3; 3]) -> Triangle {
    let [a, b, c] = corners;
    Triangle {
        corners,
        normal: (b - a).cross(c - a).normalize_or_zero(),
    }
}

/// Whether the skin of each face is closed, and a point of each skin. It is when each of its edges is
/// gone along as many times each way.
fn skins(points: usize, faces: &[[u32; 3]]) -> (Vec<bool>, Vec<u32>) {
    let mut groups = Groups::new(points);
    for face in faces {
        groups.join(face[0], face[1], false);
        groups.join(face[0], face[2], false);
    }
    let edges = faces.iter().flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]]);
    let edges = edges.map(|[from, to]| ([from.min(to), from.max(to)], from < to));
    let mut edges: Vec<([u32; 2], bool)> = edges.collect();
    edges.sort_unstable();
    let mut is_open = vec![false; points];
    for edge in edges.chunk_by(|a, b| a.0 == b.0) {
        let there = edge.iter().filter(|(_, is_there)| *is_there).count();
        if 2 * there != edge.len() {
            is_open[groups.root(edge[0].0[0]).0 as usize] = true;
        }
    }
    let of_face = faces.iter().map(|face| groups.root(face[0]).0);
    let mut skins: Vec<u32> = of_face.collect();
    let closed = skins.iter().map(|&skin| !is_open[skin as usize]).collect();
    skins.sort_unstable();
    skins.dedup();
    (closed, skins)
}

/// The two pairs of boxes in place of one: the larger box is opened, or the only one that can be. None
/// when neither can.
fn opened([one, two]: [u32; 2], [a, b]: [&Node; 2]) -> Option<[[u32; 2]; 2]> {
    match (a.inside, b.inside) {
        (None, None) => None,
        (Some([x, y]), None) => Some([[x, two], [y, two]]),
        (Some([x, y]), Some(_)) if a.size() >= b.size() => Some([[x, two], [y, two]]),
        (_, Some([x, y])) => Some([[one, x], [one, y]]),
    }
}

/// Whether two triangles go through each other: no axis tells them apart, but for `slack`. Two of one
/// plane never do.
fn go_through(one: &Triangle, two: &Triangle, slack: f64) -> bool {
    let along = |triangle: &Triangle, axis: DVec3| {
        let places = triangle.corners.map(|corner| corner.dot(axis));
        let low = places.into_iter().fold(f64::INFINITY, f64::min);
        let high = places.into_iter().fold(f64::NEG_INFINITY, f64::max);
        [low, high]
    };
    let is_between = |axis: DVec3| {
        let ([low, high], [other_low, other_high]) = (along(one, axis), along(two, axis));
        axis != DVec3::ZERO && (high - other_low).min(other_high - low) <= slack
    };
    if is_between(one.normal) || is_between(two.normal) {
        return false;
    }
    let sides = [one, two].map(|triangle| {
        let sides = [0, 1, 2].map(|side| triangle.side(side));
        sides.map(|[from, to]| (to - from).normalize_or_zero())
    });
    let [sides, others] = sides;
    !sides.iter().any(|side| {
        others.iter().any(|other| {
            let axis = side.cross(*other);
            // Two sides that go the same way have none.
            axis.length_squared() > 1e-12 && is_between(axis.normalize_or_zero())
        })
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use glam::{Mat4, Quat};

    use super::*;
    use crate::engine::{Moves, Moving};
    use crate::model::Part;
    use crate::motions::{Noted, Track};
    use crate::{Folder, Reading};

    fn said_within(
        looks: usize,
        model: &Model,
        facts: &Facts,
        put: &[Put<'_>],
        moved: &[Moved<'_>],
    ) -> Vec<Finding> {
        let work = Work::of(looks);
        said(model, facts, (put, true), moved, work, &mut Trees::new())
    }

    #[test]
    fn what_is_too_long_to_look_at_is_said() {
        let surface = Surface {
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Z],
            normals: vec![Vec3::Y; 3],
            triangles: vec![[0, 2, 1]],
            ..Surface::default()
        };
        let part = |name: &str| Part {
            name: name.to_owned(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        };
        let model = Model {
            parts: vec![part("slab"), part("lamp"), part("crate")],
            meshes: vec![Mesh {
                name: String::new(),
                surfaces: vec![surface],
            }],
            ..Model::default()
        };
        let reading = Reading {
            model,
            findings: Vec::new(),
        };
        let folder = tempfile::tempdir().unwrap();
        let folder = Folder::open(folder.path()).unwrap();
        let facts = Facts::of(Path::new("yard.glb"), &reading, &folder).unwrap();
        let put = ["lamp", "crate"].map(|key| Put {
            key,
            place: "yard.placed.toml:3".to_owned(),
            meant: &[],
        });
        assert_eq!(of(&reading.model, &facts, &put, &[]), []);
        let findings = said_within(0, &reading.model, &facts, &put, &[]);
        let [finding] = &findings[..] else {
            panic!("{findings:?}");
        };
        assert_eq!(finding.kind, FindingKind::NotRead);
        let what = "of the 2 pieces put by hand, the first 0 were looked at for what they meet: \
                    the model takes too long";
        assert_eq!(finding.what, what);

        // The two are looked at where they are, and the moments of what moves are more than what is left.
        let count = 5000;
        let moves = Moves {
            rest: reading.model.parts.clone(),
            movements: vec![Moving {
                name: "slide".to_owned(),
                seconds: 1.0,
                noted: Noted {
                    times: (0..count).map(|at| at as f32).collect(),
                    values: vec![0.0; count],
                    tracks: vec![Track {
                        part: 0,
                        translations: vec![Vec3::ZERO; count],
                        rotations: vec![Quat::IDENTITY; count],
                        scales: vec![Vec3::ONE],
                    }],
                    stays: Vec::new(),
                },
            }],
        };
        let moved = Moved {
            part: 0,
            is_mirrored: false,
            moves: Some(&moves),
        };
        let findings = said_within(1, &reading.model, &facts, &put, &[moved]);
        let [finding] = &findings[..] else {
            panic!("{findings:?}");
        };
        let what = "of the 2 pieces put by hand, the first 2 were looked at where they are, and the \
                    first 0 on the way of what moves: the model takes too long";
        assert_eq!(finding.what, what);
    }
}
