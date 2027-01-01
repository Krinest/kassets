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
//! smaller than that length.
//!
//! How deep it is is the shortest way that takes it out, along the axes of the two boxes and across the
//! corners: what it goes through may go around it, as the walls of a yard, whose box says nothing. For each
//! axis, each two triangles give the ways for which they cross; what is between them is free when nothing is
//! inside the other there. It has an end of its own: past it, no length is said.
//!
//! What a script does already is not said of the hand: what a piece meets is looked at a second time with
//! every piece where the script puts it, and only what is deeper or higher now is said. Of a piece whose depth
//! would take too long, the hulls of its skins stand for it.
//!
//! A window looks again after each gesture. It keeps the [trees](Looked) of what did not move, and asks all
//! the rest again: with the trees, that is quick. A tree that is kept counts for as many looks as when it
//! was made, for a model that takes too long to be so for the window as for the command.
//!
//! What a movement moves is then looked at on its way, against the pieces alone: see `on_the_way.rs`.

mod on_the_way;

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::iter;
use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DMat4, DVec3, Mat4, Vec3};

pub use self::on_the_way::{Moved, once_put};

use self::on_the_way::{Found, Hit, Ways, corners_of};

use crate::apart::{Cut, Node, RAYS, Work, between, build, crosses, gap, meets};
use crate::by_hand::carrying::{SIDE, upright};
use crate::by_hand::ground::Ground;
use crate::by_hand::standing::Puts;
use crate::by_hand::{AIR, MOST_SAID};
use crate::conflicts::{MOST_TRIANGLES, ROUNDED, SAME_PLANE};
use crate::declared::quoted;
use crate::engine::Moving;
use crate::facts::Facts;
use crate::masks::space::Triangle;
use crate::model::{Bounds, Mesh, Model, Part, Surface};
use crate::motions::Noted;
use crate::report::{Finding, FindingKind};
use crate::shape::{Groups, NONE, joined};
use crate::solids::grouped;
use crate::times;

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

/// Those that say how deep one piece is in one body, and all of them, at most.
const LOOKS_OF_A_MEASURE: usize = 5_000_000;
const LOOKS_TO_MEASURE: usize = 30_000_000;

/// How far a way out is looked for first, in metres: most are short, and few triangles are so near.
const NEAR: f64 = 0.1;

/// Two triangles that are so near are against each other, in metres: far under how exact places are.
const AGAINST: f64 = 1e-6;

/// How many bodies are passed by in the time of a look.
const PASSED: usize = 8;

/// The pieces of the script that one more of their model is compared with, at most: they mostly stand alike.
const MOST_TWINS: usize = 8;

/// A piece that a hand put, and that is there.
pub struct Put<'a> {
    /// The path of its part.
    pub key: &'a str,
    /// Its table in its text: `yard.placed.toml:3`.
    pub place: String,
    /// What it is right that it meets: see [`Piece::meant`](crate::by_hand::Piece::meant).
    pub meant: &'a [String],
    /// Whether it is one more, that the script does not place.
    pub is_added: bool,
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

/// How far apart the moments are at which a piece is looked for over what holds it up, in seconds: as they are said.
const MOMENT: f64 = 0.1;

/// The moments of one movement at which it is looked for, at most.
const MOST_MOMENTS: f64 = 100.0;

/// What the movements of the script itself need to say what they leave behind, made once for all the pieces that a
/// hand put, and kept no longer than the look.
struct Behind<'a> {
    /// The box of each part at rest, made once a piece asks for them.
    boxes: OnceCell<Vec<Option<Bounds>>>,
    movements: Vec<Along<'a>>,
}

/// A movement of the script itself, as a piece that it may leave behind is looked for over it.
struct Along<'a> {
    moving: &'a Moving,
    /// The parts that it has a track for.
    tracked: HashSet<usize>,
    /// The moments at which a piece is looked for, in seconds from its start, and how far apart they are.
    moments: Vec<f32>,
    apart: f64,
    /// Where each part is at each of them: see [`worlds_at`]. Made once a piece asks for it.
    worlds: Vec<OnceCell<Vec<Mat4>>>,
}

impl<'a> Behind<'a> {
    fn of(movements: &[&'a Moving]) -> Self {
        let movements = movements.iter().map(|&moving| {
            let length = moving.noted.seconds();
            let steps = (f64::from(length) / MOMENT).ceil().clamp(1.0, MOST_MOMENTS) as usize;
            let moments = (1..=steps).map(|step| length * step as f32 / steps as f32);
            Along {
                moving,
                tracked: moving.noted.tracks.iter().map(|it| it.part).collect(),
                moments: moments.collect(),
                apart: f64::from(length) / steps as f64,
                worlds: (0..steps).map(|_| OnceCell::new()).collect(),
            }
        });
        Self {
            boxes: OnceCell::new(),
            movements: movements.collect(),
        }
    }
}

/// What a movement leaves behind of a piece.
struct Left<'a> {
    movement: &'a str,
    /// The part that it stood on.
    under: usize,
    /// From when, as it is said.
    from: String,
    /// Whether that part is still under it, and goes by under its foot.
    goes_by: bool,
}

/// The movements of the script itself that leave behind a piece that a hand put, as it does not go along them. It
/// stands on what looks up within what is let through under the middle of its foot, at rest, by the box of each
/// part, and on the parts that it `rests_on`; what does not move with the movement holds it up all along. It is left
/// behind from the first moment when none of that is under its foot any more, or else when the point under its foot
/// goes by more than what is let through on all of that which still holds it up, as on a floor that turns. Cut as the
/// work is.
fn left_behind<'a>(
    model: &Model,
    behind: &Behind<'a>,
    piece: &Body,
    rests_on: &[usize],
    work: &mut Work,
) -> Result<Vec<Left<'a>>, Cut> {
    let bounds = piece.bounds(When::Now);
    let Some(bounds) = bounds.filter(|_| !behind.movements.is_empty()) else {
        return Ok(Vec::new());
    };
    let foot = ((bounds.min + bounds.max) / 2.0).with_y(bounds.min.y);
    let boxes = behind.boxes.get_or_init(|| {
        let parts = model.parts.iter();
        let around = |it: &Part| {
            it.mesh
                .and_then(|mesh| model.meshes[mesh].bounds_at(&it.world))
        };
        parts.map(around).collect()
    });
    let others = (0..model.parts.len()).filter(|part| !piece.parts.contains(part));
    let under = others.filter_map(|part| Some((part, boxes[part]?)));
    let under = under.filter(|(part, it)| {
        rests_on.contains(part) || (f64::from(it.max.y) - f64::from(foot.y)).abs() <= LET
    });
    let under: Vec<(usize, Bounds)> = under.filter(|(_, it)| is_under(it, foot)).collect();
    let mut left = Vec::new();
    for along in &behind.movements {
        let goes = |part: usize| is_carried(model, &along.tracked, part);
        if under.is_empty() || goes(piece.part) || !under.iter().all(|&(it, _)| goes(it)) {
            continue;
        }
        let mut goes_by = None;
        let mut gone = None;
        for (moment, &seconds) in along.moments.iter().enumerate() {
            work.look()?;
            let worlds = along.worlds[moment].get_or_init(|| {
                work.looks += model.parts.len() / PASSED;
                worlds_at(model, &along.moving.noted, seconds)
            });
            // From where each is at rest to where it is at that moment.
            let now = under.iter().map(|&(part, around)| {
                let by = worlds[part] * model.parts[part].world.inverse();
                (part, by, put_box(&around, &by))
            });
            // What rises holds it up still.
            let mut holding = now.filter(|(_, _, around)| {
                f64::from(around.max.y) >= f64::from(foot.y) - LET && is_under(around, foot)
            });
            let Some(first) = holding.next() else {
                gone = Some(seconds);
                break;
            };
            let slides = |by: &Mat4| {
                let there = by.transform_point3(foot);
                f64::from((there - foot).with_y(0.0).length()) > LET
            };
            if goes_by.is_none() && slides(&first.1) && holding.all(|(_, by, _)| slides(&by)) {
                goes_by = Some((first.0, seconds));
            }
        }
        let found = match (gone, goes_by) {
            (Some(from), _) => Some((under[0].0, from, false)),
            (None, Some((part, from))) => Some((part, from, true)),
            (None, None) => None,
        };
        if let Some((part, from, is_by)) = found {
            left.push(Left {
                movement: along.moving.name.as_str(),
                under: part,
                from: moment_said(f64::from(from), along.apart),
                goes_by: is_by,
            });
        }
    }
    Ok(left)
}

/// The parts that a piece rests on, or goes into from above, where the vertical under the middle of its foot meets
/// them: the box of a part says nothing of a deck under a high back, nor of a top that the piece is sunk in. Only
/// the trees that were made for what is near it are looked at: what is farther holds nothing up.
fn rests_on(
    model: &Model,
    bodies: &[Body],
    piece: usize,
    work: &mut Work,
) -> Result<Vec<usize>, Cut> {
    let body = &bodies[piece];
    let (Some(bounds), Some(own)) = (body.bounds(When::Now), body.shape(When::Now)) else {
        return Ok(Vec::new());
    };
    let own = own.clone();
    let foot = ((bounds.min + bounds.max) / 2.0).with_y(bounds.min.y);
    let (low, top) = (f64::from(foot.y), f64::from(bounds.max.y));
    work.looks += bodies.len() / PASSED;
    let heights = own.heights(foot.as_dvec3(), [low - LET, top], false, work)?;
    // Between its lowest face there and the next one over it is inside it; without any, its foot is all.
    let lowest = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let [from, to] = match lowest.is_finite() {
        true => {
            let over = heights.iter().copied().filter(|it| *it > lowest + LET);
            [lowest - LET, over.fold(top, f64::min)]
        }
        false => [low - LET, low + LET],
    };
    let mut parts = Vec::new();
    for (at, other) in bodies.iter().enumerate() {
        let around = other.bounds(When::Now).filter(|it| {
            is_under(it, foot) && f64::from(it.max.y) >= from && f64::from(it.min.y) <= to
        });
        let Some(shape) = other
            .shape(When::Now)
            .filter(|_| at != piece && around.is_some())
        else {
            continue;
        };
        // A face that looks down holds nothing up, as the foot of a post that it is against.
        for height in shape.heights(foot.as_dvec3(), [from, to], true, work)? {
            for &part in &other.parts {
                let Some(around) = model.part_bounds(part) else {
                    continue;
                };
                let is_there = f64::from(around.min.y) - LET <= height
                    && height <= f64::from(around.max.y) + LET;
                if is_there && is_under(&around, foot) && !parts.contains(&part) {
                    parts.push(part);
                }
            }
        }
    }
    Ok(parts)
}

/// Whether a box is under a foot, along the vertical.
fn is_under(around: &Bounds, foot: Vec3) -> bool {
    let is_within = |low: f32, high: f32, at: f32| (low..=high).contains(&at);
    is_within(around.min.x, around.max.x, foot.x) && is_within(around.min.z, around.max.z, foot.z)
}

/// The box around a box put so, by its eight corners.
fn put_box(around: &Bounds, by: &Mat4) -> Bounds {
    let corners = corners_of([around.min, around.max].map(|it| it.as_dvec3()));
    let corners = corners.map(|it| by.transform_point3(it.as_vec3()));
    let [min, max] = corners
        .iter()
        .fold([Vec3::INFINITY, Vec3::NEG_INFINITY], |[low, high], &it| {
            [low.min(it), high.max(it)]
        });
    Bounds { min, max }
}

/// A moment found among moments `apart` seconds apart, said no finer than they are: to a tenth of a second, or
/// else to a second, or to ten…
fn moment_said(seconds: f64, apart: f64) -> String {
    // A movement of 10 s has them 0.1 s apart, but for a rounding.
    if apart <= MOMENT * 1.001 {
        return tenths(seconds);
    }
    let mut unit = 1.0;
    while unit < apart * 0.999 {
        unit *= 10.0;
    }
    // The first moment is after the start: never 0.
    grouped(((seconds / unit).round().max(1.0) * unit) as u64)
}

/// Where each part is at a moment of a movement of the script itself.
fn worlds_at(model: &Model, noted: &Noted, seconds: f32) -> Vec<Mat4> {
    let places: HashMap<usize, Mat4> = noted.at(seconds).collect();
    let mut worlds: Vec<Mat4> = Vec::with_capacity(model.parts.len());
    for (part, it) in model.parts.iter().enumerate() {
        let local = places.get(&part).copied().unwrap_or(it.local);
        let above = it.parent.map_or(Mat4::IDENTITY, |parent| worlds[parent]);
        worlds.push(above * local);
    }
    worlds
}

/// Whether a movement moves this part, or what holds it: a piece that it carries goes along it.
pub fn goes_along(model: &Model, moving: &Moving, part: usize) -> bool {
    let tracked: HashSet<usize> = moving.noted.tracks.iter().map(|it| it.part).collect();
    is_carried(model, &tracked, part)
}

/// The same, with the parts that the movement has a track for.
fn is_carried(model: &Model, tracked: &HashSet<usize>, part: usize) -> bool {
    let mut holders = iter::successors(Some(part), |it| model.parts.get(*it)?.parent);
    holders.any(|it| tracked.contains(&it))
}

/// What the pieces that a hand put go through, those that touch nothing and those that are in the way of
/// what moves, in their order. A pair of them that goes through each other is said once. `facts` are those
/// of the model, and `moved` its own movements and those of the models that it places. What the script does
/// already is left out: `by_script` is where it [puts these pieces](crate::by_hand::standing::Placer::by_script).
/// Without it, all that they meet is said. What stands on the `ground` touches something.
pub fn of(
    model: &Model,
    facts: &Facts,
    put: &[Put<'_>],
    by_script: Option<&Puts>,
    ground: Ground,
    moved: &[Moved<'_>],
) -> Vec<Finding> {
    times::spent(times::MEETS, || {
        let work = Work::of(LOOKS);
        let homes = by_script.map(|puts| worlds_of(puts).collect());
        let mut trees = Trees::new();
        let from = (homes, ground);
        said(model, facts, (put, true), from, moved, work, &mut trees)
    })
}

/// Which places are looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum When {
    Now,
    /// With every piece where its script puts it.
    ByScript,
}

/// Where the script puts the parts of the pieces that a hand moved.
type Homes = HashMap<usize, Mat4>;

fn worlds_of(puts: &Puts) -> impl Iterator<Item = (usize, Mat4)> + '_ {
    puts.moved.iter().map(|put| (put.part, put.world))
}

/// The trees of the bodies that were looked at, by the parts of each: the one that names it, then those
/// that it draws. One that a hand moved has a second one, where its script puts it.
type Trees = HashMap<(Vec<usize>, When), Kept>;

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
    /// gave them, and `by_script` where the script puts them, on the model as it was made too, whose
    /// `ground` is the one that it has with them. What is meant and changes nothing is left out: it is a
    /// finding of the text, and not of what is met. None as soon as `wanted` says no.
    pub fn look(
        &mut self,
        (puts, by_script, ground): (&Puts, Option<&Puts>, Ground),
        (facts, put): (&Facts, &[Put<'_>]),
        moved: &[Moved<'_>],
        wanted: &Arc<AtomicBool>,
    ) -> Option<Vec<Finding>> {
        let homes = by_script.map(|by_script| {
            // One that moved since the model was made is there where its script puts it, or as the text had it.
            let made = puts.moved.iter();
            let made = made.filter_map(|put| {
                let part = self.model.parts.get(put.part)?;
                Some((put.part, part.world))
            });
            made.chain(worlds_of(by_script)).collect()
        });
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
            (homes, ground),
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

/// `tells_useless` is for what is meant and changes nothing. Without `homes`, all that is met is said.
/// `trees` are those of the last look, and then those of this one.
fn said(
    model: &Model,
    facts: &Facts,
    (put, tells_useless): (&[Put<'_>], bool),
    (mut homes, ground): (Option<Homes>, Ground),
    moved: &[Moved<'_>],
    work: Work,
    trees: &mut Trees,
) -> Vec<Finding> {
    if put.is_empty() {
        return Vec::new();
    }
    if let Some(homes) = &mut homes {
        let is_elsewhere = |part: usize, home: &Mat4| {
            let part = model.parts.get(part);
            part.is_some_and(|part| part.world != *home)
        };
        homes.retain(|part, home| is_elsewhere(*part, home));
    }
    let elsewhere = homes.as_ref();
    let elsewhere: Option<HashSet<usize>> = elsewhere.map(|it| it.keys().copied().collect());
    let from = (homes, ground);
    let mut space = Space::of(model, facts, put, from, (work, mem::take(trees)));
    let mut own = vec![None; put.len()];
    for (at, body) in space.bodies.iter().enumerate() {
        if let Some(rank) = body.rank {
            own[rank] = Some(at);
        }
    }
    let mut judged = Vec::with_capacity(put.len());
    for &body in &own {
        // One that is not there meets nothing.
        let met = body.map_or(Ok(Met::default()), |body| space.judge_by_hand(body));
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
            let piece = body.map(|body| space.bodies[body].part);
            // Neither of the two was moved: the script has the one in the way of the other.
            let is_by_script = |part: usize, other: Option<usize>| {
                let is_added = put[rank].is_added || other.is_some_and(|other| put[other].is_added);
                let mut both = piece.into_iter().chain([part]);
                let is_left = |elsewhere: &HashSet<usize>| !both.any(|it| elsewhere.contains(&it));
                !is_added && elsewhere.as_ref().is_some_and(is_left)
            };
            let is_meant = |part: usize, other: Option<usize>| {
                meant[rank].contains(path_of(part))
                    || other.is_some_and(|other| meant[other].contains(put[rank].key))
                    || is_by_script(part, other)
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
    // What is meant and is met on the way.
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
    let own_moves: Vec<&Moving> = own_moves
        .flat_map(|it| it.moves)
        .flat_map(|it| &it.movements)
        .collect();
    let behind = Behind::of(&own_moves);
    let mut left: HashMap<&str, Vec<&str>> = HashMap::new();
    for moving in own_moves.iter().copied() {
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
        for &Through { body, deep, is_new } in &met.through {
            let other = space.bodies[body].rank;
            let is_said = other.is_some_and(|other| other < rank);
            let is_meant = meant[rank].contains(path(body))
                || other.is_some_and(|other| meant[other].contains(piece.key));
            if is_new && !is_said && !is_meant {
                let what = goes_through(name, path(body), deep);
                say(FindingKind::GoesThrough, what, at_rest(path(body)));
            }
        }
        if let Some((body, way)) = met.hangs.filter(|_| !meant[rank].contains(AIR)) {
            let what = format!("{name} touches nothing: {}", way.said(path(body)));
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
        // What the script itself puts so is its own doing.
        let by_hand = own[rank].filter(|body| {
            let body = &space.bodies[*body];
            body.is_moved || body.is_added || space.homes.is_none()
        });
        // Once the work is over, nothing more is looked at.
        let by_hand = by_hand.map(|body| {
            let rests_on = match behind.movements.is_empty() {
                true => Vec::new(),
                false => rests_on(model, &space.bodies, body, &mut space.work)?,
            };
            left_behind(
                model,
                &behind,
                &space.bodies[body],
                &rests_on,
                &mut space.work,
            )
        });
        let gone = by_hand.and_then(Result::ok).unwrap_or_default();
        for Left {
            movement,
            under,
            from,
            goes_by,
        } in &gone
        {
            if meant[rank].contains(movement) || left.contains(movement) {
                continue;
            }
            let how = match goes_by {
                true => "moves under it",
                false => "takes away from under it",
            };
            let what = format!(
                "{name} stands on {:?}, which the movement {movement:?} {how} from {from} s: put it in the model \
                 of what carries it",
                path_of(*under),
            );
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
        let through: HashSet<&str> = met.through.iter().map(|it| path(it.body)).collect();
        let on_its_way = first.iter().map(|hit| hit.part);
        let meant_there = found.into_iter().flat_map(|it| &it.meant).map(|it| it.0);
        let on_its_way = on_its_way.chain(meant_there).map(path_of);
        let paths = met.through.iter().map(|it| path(it.body)).chain(on_its_way);
        let paths: Vec<&str> = paths.collect();
        // What holds what is met, or is in it, is not what the warning says.
        let near = |word: &str| {
            let mut paths = paths.iter();
            paths.find(|it| is_in(it, word) || is_in(word, it))
        };
        let part = own[rank].map(|body| space.bodies[body].part);
        let is_along = |word: &str| {
            let mut of_word = own_moves.iter().filter(|it| it.name == word);
            part.is_some_and(|part| of_word.any(|it| goes_along(model, it, part)))
        };
        for word in piece.meant.iter().filter(|_| tells_useless) {
            let what = match word.as_str() {
                word if left.contains(&word) => continue,
                word if gone.iter().any(|it| it.movement == word) => continue,
                AIR if met.touches => {
                    format!(
                        "`meant` says {AIR:?}, and {name} touches something: it changes nothing"
                    )
                }
                AIR => continue,
                word if through.contains(word) || of_use[rank].contains(word) => continue,
                word if is_along(word) => format!(
                    "`meant` names the movement {}, which {name} goes along: it changes nothing",
                    quoted(word)
                ),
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
        let is_moving = moved.iter().any(|it| it.moves.is_some());
        let ways = is_moving.then_some(on_the_way.len());
        let what = too_long(put.len(), judged.len(), ways);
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

/// What is said when the model takes too long: of `count` pieces put by hand, the first `at_rest` were looked at
/// where they are, and the first `on_the_way` on the way of what moves, when something does.
fn too_long(count: usize, at_rest: usize, on_the_way: Option<usize>) -> String {
    let first = |looked: usize| match looked {
        0 => "none".to_owned(),
        looked => format!("the first {}", grouped(looked as u64)),
    };
    let of = format!("of the {} pieces put by hand", grouped(count as u64));
    let looked_at = match (count, at_rest, on_the_way) {
        (1, 0, _) => "the piece put by hand was not looked at".to_owned(),
        (1, _, Some(_)) => {
            "the piece put by hand was looked at where it is, and not on the way of what moves"
                .to_owned()
        }
        (1, _, None) => "the piece put by hand was looked at for what it meets".to_owned(),
        (_, 0, _) => format!("{of}, none were looked at"),
        (_, _, Some(ways)) => format!(
            "{of}, {} were looked at where they are, and {} on the way of what moves",
            first(at_rest),
            first(ways)
        ),
        (_, _, None) => format!("{of}, {} were looked at for what they meet", first(at_rest)),
    };
    format!("{looked_at}: the model takes too long")
}

/// What is said of a piece, by its name, that a movement of its script does not move any more.
pub fn stays_said(name: &str, movement: &str) -> String {
    format!(
        "{name} is placed by hand and does not go along the movement {} any more: the script moves it",
        quoted(movement)
    )
}

/// `path` is whole, as `meant` takes it.
fn goes_through(name: &str, path: &str, deep: Option<f64>) -> String {
    let by = deep.map(|deep| format!(" by {}", millimetres(deep)));
    format!("{name} goes through {path:?}{}", by.unwrap_or_default())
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
    through: Vec<Through>,
    touches: bool,
    /// When it touches nothing. None too when there is nothing else in the model, and when its script leaves
    /// it as far from all.
    nearest: Option<Nearest>,
    /// The way from there, once a piece is known to hang.
    hangs: Option<(usize, Way)>,
}

/// A body that a piece goes through.
struct Through {
    body: usize,
    /// The shortest way out, in metres. None when it is not known.
    deep: Option<f64>,
    /// Whether the script does not have it as deep already.
    is_new: bool,
}

struct Nearest {
    body: usize,
    /// In metres.
    far: f64,
    /// The one of the piece, and the one of the body.
    faces: [u32; 2],
}

/// Where a piece that touches nothing is, in metres.
#[derive(Clone, Copy)]
enum Way {
    /// Over the ground, which nothing else is as near as.
    Ground(f64),
    /// Over some of a body, or under it when that is less than nothing.
    Upright(f64),
    /// How far aside of a body, then how high over it, in the same way.
    Beside([f64; 2]),
}

impl Way {
    /// Whoever reads it moves the piece by these lengths: one that is slanted would lead nowhere.
    fn said(self, path: &str) -> String {
        let upright = |high: f64| {
            let way = if high > 0.0 { "over" } else { "under" };
            format!("{} {way}", millimetres(high.abs()))
        };
        match self {
            Self::Ground(high) => format!("{} the ground", upright(high)),
            Self::Upright(high) => format!("{} {path:?}", upright(high)),
            Self::Beside([aside, high]) => {
                let beside = format!("{} beside {path:?}", millimetres(aside));
                match high.abs() > LET {
                    true => format!("{beside} and {} it", upright(high)),
                    false => beside,
                }
            }
        }
    }
}

/// One of the things that are told apart.
struct Body {
    /// The part that names it.
    part: usize,
    /// Those that it draws.
    parts: Vec<usize>,
    /// For each [`When`]. None when it draws nothing.
    bounds: [Option<Bounds>; 2],
    /// Its place among the pieces that a hand put, when it is one.
    rank: Option<usize>,
    /// Whether the script does not place it.
    is_added: bool,
    /// Whether it is elsewhere than where its script puts it.
    is_moved: bool,
    /// How far from there the point of it that went the farthest is, in metres.
    shift: f64,
    /// Which model it is, among those that are placed. The same number is the same one.
    model: Option<usize>,
    /// For each [`When`]. Made when it is asked for, and only the first one when it was not moved.
    shapes: [Option<Arc<Shape>>; 2],
}

impl Body {
    fn of(part: usize, rank: Option<usize>) -> Self {
        Self {
            part,
            parts: Vec::new(),
            bounds: [None; 2],
            rank,
            is_added: false,
            is_moved: false,
            shift: 0.0,
            model: None,
            shapes: [None, None],
        }
    }

    /// None too for one that is not there: the script does not place it.
    fn bounds(&self, when: When) -> Option<Bounds> {
        let is_there = when == When::Now || !self.is_added;
        self.bounds[when as usize].filter(|_| is_there)
    }

    fn shape(&self, when: When) -> Option<&Arc<Shape>> {
        let when = if self.is_moved { when } else { When::Now };
        self.shapes[when as usize].as_ref()
    }
}

struct Space<'a> {
    model: &'a Model,
    bodies: Vec<Body>,
    /// Only of what is elsewhere now. None when nobody asks for what is new.
    homes: Option<Homes>,
    ground: Ground,
    /// What [`Self::through`] found of each pair, the first body first: two pieces of a hand meet once.
    known: HashMap<([usize; 2], When), Option<f64>>,
    /// The same of [`Self::deep`].
    measured: HashMap<([usize; 2], When), Option<f64>>,
    /// The looks that it took.
    measuring: usize,
    /// The triangles that are in a tree.
    triangles: usize,
    work: Work,
    /// The trees of the look before that were not asked for yet, and those of this one.
    before: Trees,
    kept: Trees,
}

impl<'a> Space<'a> {
    fn of(
        model: &'a Model,
        facts: &Facts,
        put: &[Put<'_>],
        (homes, ground): (Option<Homes>, Ground),
        (work, before): (Work, Trees),
    ) -> Self {
        let ranks: HashMap<&str, usize> = put.iter().map(|it| it.key).zip(0..).collect();
        // Two sources of one key are one model with the same settings.
        let mut models: HashMap<&str, usize> = HashMap::new();
        let sources = facts.sources.as_deref().unwrap_or_default();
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
                let source = said.and_then(|it| sources.get(it.source?));
                bodies.push(Body {
                    is_added: rank.is_some_and(|rank| put[rank].is_added),
                    model: source.map(|it| *models.entry(it.key.as_str()).or_insert(index)),
                    ..Body::of(index, rank)
                });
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
            let home = homes.as_ref().and_then(|homes| homes.get(&index));
            body.is_moved |= home.is_some();
            let mesh = part.mesh.map(|mesh| &model.meshes[mesh]);
            let there = home.and_then(|home| mesh?.bounds_at(home));
            if let Some((home, mesh)) = home.zip(mesh) {
                body.shift = body.shift.max(shift_of(mesh, [home, &part.world]));
            }
            let both = [bounds, there.unwrap_or(bounds)];
            for (known, own) in body.bounds.iter_mut().zip(both) {
                *known = Some(known.map_or(own, |known| known.and(own)));
            }
        }
        Self {
            model,
            bodies,
            homes,
            ground,
            known: HashMap::new(),
            measured: HashMap::new(),
            measuring: 0,
            triangles: 0,
            work,
            before,
            kept: Trees::new(),
        }
    }

    /// What a piece meets where it is, with how deep, and with what its script does already told apart.
    fn judge_by_hand(&mut self, piece: usize) -> Result<Met, Cut> {
        let mut met = self.judge(piece, When::Now)?;
        let tells_new = self.homes.is_some();
        for it in &mut met.through {
            let pair = [piece, it.body];
            let is_left = |at: &usize| !self.bodies[*at].is_moved && !self.bodies[*at].is_added;
            // It is not measured: the script has both there.
            if tells_new && pair.iter().all(is_left) {
                it.is_new = false;
                continue;
            }
            // Nor is it when neither went farther than what is let through: it cannot be deeper by more. The depth
            // of a piece of many triangles may be too long to look at.
            if tells_new && self.is_barely_moved(pair)? {
                it.is_new = false;
                continue;
            }
            it.deep = self.deep(pair, When::Now)?;
            it.is_new = !(tells_new && self.is_by_script(pair, it.deep)?);
        }
        if tells_new
            && let Some(nearest) = &met.nearest
            && !self.bodies[piece].is_added
        {
            let now = nearest.far.min(self.height(piece, When::Now));
            let before = self.judge(piece, When::ByScript)?;
            let height = self.height(piece, When::ByScript);
            // Nothing else is there without the pieces that a hand put down.
            let far = before.nearest;
            let far = far.map_or(f64::INFINITY, |it| it.far.min(height));
            if !before.touches && now <= far + LET {
                met.nearest = None;
            }
        }
        if let Some(nearest) = &met.nearest {
            met.hangs = Some((nearest.body, self.way(piece, nearest)?));
        }
        Ok(met)
    }

    /// How high the foot of a piece is over the ground, without an end when that is not under it.
    fn height(&self, piece: usize, when: When) -> f64 {
        let bounds = self.bodies[piece].bounds(when);
        let height = bounds.and_then(|it| self.ground.height(f64::from(it.min.y)));
        height.unwrap_or(f64::INFINITY)
    }

    /// Where a piece that touches nothing is. The ground is said when it is nearer than what is said of the
    /// nearest body, unless the piece is over that one.
    fn way(&mut self, piece: usize, nearest: &Nearest) -> Result<Way, Cut> {
        let height = self.height(piece, When::Now);
        let shapes = [piece, nearest.body].map(|at| self.bodies[at].shape(When::Now));
        let [Some(one), Some(two)] = shapes else {
            return Ok(Way::Ground(height));
        };
        let looks = self.measuring;
        let mut work = Work {
            looks,
            end: LOOKS_TO_MEASURE.min(looks + LOOKS_OF_A_MEASURE),
            wanted: self.work.wanted.clone(),
            go_on: None,
        };
        let upright = one.upright(two, &mut work);
        let [aside, high] = one.way(two, nearest);
        self.measuring = work.looks;
        if upright.is_err() && !self.work.is_wanted() {
            return Err(Cut);
        }
        // A piece that comes along a side is as good as over it.
        let upright = upright.ok().flatten();
        let way = match upright.or((aside <= LET).then_some(high)) {
            Some(high) => Way::Upright(high),
            None => Way::Beside([aside, high]),
        };
        let far = match way {
            Way::Upright(high) if high > 0.0 => 0.0,
            Way::Upright(high) => -high,
            _ => nearest.far,
        };
        Ok(if height < far {
            Way::Ground(height)
        } else {
            way
        })
    }

    /// Whether two that go through each other did so where their script puts them, and are nearly there.
    fn is_barely_moved(&mut self, [piece, other]: [usize; 2]) -> Result<bool, Cut> {
        let both = [piece, other].map(|at| &self.bodies[at]);
        if both.iter().any(|it| it.is_added) || both.iter().map(|it| it.shift).sum::<f64>() > LET {
            return Ok(false);
        }
        Ok(self.through(piece, other, When::ByScript)?.is_some())
    }

    /// Whether the script has a piece as deep in a body, by their hulls when a depth is not known. Of one more
    /// piece, whether it has so another one of the same model.
    fn is_by_script(&mut self, [piece, other]: [usize; 2], deep: Option<f64>) -> Result<bool, Cut> {
        let pairs = match [piece, other].map(|it| self.bodies[it].is_added) {
            [false, false] => vec![[piece, other]],
            [true, false] => self.twins(piece, other),
            [false, true] => self.twins(other, piece),
            [true, true] => Vec::new(),
        };
        for pair in pairs {
            // The depth of a piece of many triangles may be given up: the hulls stand for it.
            let is_as_deep = match deep {
                Some(deep) => match self.deep(pair, When::ByScript)? {
                    Some(before) => deep <= before + LET,
                    None => self.is_as_deep_by_hull([piece, other], pair)?,
                },
                None => self.is_as_deep_by_hull([piece, other], pair)?,
            };
            if is_as_deep {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the script has the hulls of a pair as deep, skin by skin, as those of two now: of a heavy piece,
    /// whose depth is not known. Only when the script has that pair go through each other: what a hand put in
    /// a hollow fills its hull already.
    fn is_as_deep_by_hull(
        &mut self,
        [piece, other]: [usize; 2],
        home: [usize; 2],
    ) -> Result<bool, Cut> {
        if self.through(home[0], home[1], When::ByScript)?.is_none() {
            return Ok(false);
        }
        // Those of one more piece and of a twin are in the same order.
        let now = match home[1] == piece {
            true => [other, piece],
            false => [piece, other],
        };
        let mut depths = Vec::with_capacity(2);
        for (pair, when) in [(now, When::Now), (home, When::ByScript)] {
            let shapes = pair.map(|at| self.bodies[at].shape(when).cloned());
            let [Some(one), Some(two)] = shapes else {
                return Ok(false);
            };
            let deep = one.hull_depths(&two, &mut self.work)?;
            // What is apart is no deeper than what is against.
            depths.push(deep.into_iter().map(|it| it.max(0.0)).collect::<Vec<f64>>());
        }
        let [now, before] = &depths[..] else {
            return Ok(false);
        };
        let mut both = now.iter().zip(before);
        Ok(now.len() == before.len() && both.all(|(now, before)| *now <= before + LET))
    }

    /// How far one of the two goes to come out of the other, in metres. None when it is not in it, and when
    /// that is too long to look at.
    fn deep(&mut self, [piece, other]: [usize; 2], when: When) -> Result<Option<f64>, Cut> {
        let Some(most) = self.through(piece, other, when)? else {
            return Ok(None);
        };
        let pair = ([piece.min(other), piece.max(other)], when);
        if let Some(known) = self.measured.get(&pair) {
            return Ok(*known);
        }
        let shapes = [piece, other].map(|at| self.bodies[at].shape(when));
        let [Some(one), Some(two)] = shapes else {
            return Ok(None);
        };
        let looks = self.measuring;
        let mut work = Work {
            looks,
            end: LOOKS_TO_MEASURE.min(looks + LOOKS_OF_A_MEASURE),
            wanted: self.work.wanted.clone(),
            go_on: None,
        };
        let deep = one.way_free(two, most, &mut work).ok();
        self.measuring = work.looks;
        if deep.is_none() && !self.work.is_wanted() {
            return Err(Cut);
        }
        self.measured.insert(pair, deep);
        Ok(deep)
    }

    /// The pieces of the script that are of the model of one more piece, and near this body: each with it.
    fn twins(&self, added: usize, other: usize) -> Vec<[usize; 2]> {
        let around = self.bodies[other].bounds(When::ByScript);
        let model = self.bodies[added].model;
        let (Some(around), Some(_)) = (around, model) else {
            return Vec::new();
        };
        let is_near = |body: &Body| {
            let bounds = body.bounds(When::ByScript);
            bounds.is_some_and(|it| gap([around.min, around.max], [it.min, it.max]) <= LET)
        };
        let bodies = self.bodies.iter().enumerate();
        let same = bodies.filter(|(at, it)| *at != other && it.model == model && is_near(it));
        same.take(MOST_TWINS).map(|(at, _)| [at, other]).collect()
    }

    fn judge(&mut self, body: usize, when: When) -> Result<Met, Cut> {
        let mut met = Met::default();
        self.work.looks += self.bodies.len() / PASSED;
        self.work.look()?;
        let Some(own) = self.bodies[body].bounds(when) else {
            return Ok(met);
        };
        met.touches = self.ground.holds(f64::from(own.min.y));
        let others = self.bodies.iter().enumerate().filter(|it| it.0 != body);
        let mut others: Vec<(f64, usize)> = others
            .filter_map(|(at, other)| {
                let bounds = other.bounds(when)?;
                Some((gap([own.min, own.max], [bounds.min, bounds.max]), at))
            })
            .collect();
        for &(_, other) in others.iter().filter(|(far, _)| *far <= LET) {
            if self.through(body, other, when)?.is_some() {
                met.through.push(Through {
                    body: other,
                    deep: None,
                    is_new: true,
                });
                met.touches = true;
            }
            if !met.touches {
                let nearest = self.nearest([body, other], 2.0 * LET, when)?;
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
            if let Some(nearer) = self.nearest([body, other], far, when)? {
                met.nearest = Some(nearer);
            }
        }
        Ok(met)
    }

    /// Makes the shape of a body, the first time.
    fn look_at(&mut self, body: usize, when: When) -> Result<(), Cut> {
        let body = &mut self.bodies[body];
        if body.shape(when).is_some() {
            return Ok(());
        }
        let when = if body.is_moved { when } else { When::Now };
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
        let homes = self.homes.as_ref().filter(|_| when == When::ByScript);
        let world = |part: &usize| {
            let home = homes.and_then(|homes| homes.get(part));
            home.copied().unwrap_or(self.model.parts[*part].world)
        };
        let worlds: Vec<Mat4> = parts.iter().map(world).collect();
        let key = (parts, when);
        let known = self.before.remove(&key);
        let kept = match known.filter(|kept| kept.worlds == worlds) {
            Some(kept) => {
                self.work.looks += kept.looks;
                kept
            }
            None => {
                let before = self.work.looks;
                let shape = Shape::of(self.model, (&key.0[..], &worlds[..]), &mut self.work)?;
                Kept {
                    worlds,
                    shape: Arc::new(shape),
                    looks: self.work.looks - before,
                }
            }
        };
        body.shapes[when as usize] = Some(kept.shape.clone());
        self.kept.insert(key, kept);
        if self.work.looks > self.work.end {
            return Err(Cut);
        }
        Ok(())
    }

    /// What takes the box of a piece out of that of a body that it goes through, in metres. None when it does
    /// not go through it.
    fn through(&mut self, piece: usize, other: usize, when: When) -> Result<Option<f64>, Cut> {
        let is_moved = [piece, other].iter().any(|at| self.bodies[*at].is_moved);
        let when = if is_moved { when } else { When::Now };
        let pair = ([piece.min(other), piece.max(other)], when);
        if let Some(known) = self.known.get(&pair) {
            return Ok(*known);
        }
        self.look_at(piece, when)?;
        self.look_at(other, when)?;
        let shapes = [piece, other].map(|at| self.bodies[at].shape(when));
        let [Some(one), Some(two)] = shapes else {
            return Ok(None);
        };
        let deep = one.through(two, &mut self.work)?;
        self.known.insert(pair, deep);
        Ok(deep)
    }

    /// The way from a body to a piece, when it is shorter than this.
    fn nearest(
        &mut self,
        [piece, other]: [usize; 2],
        bound: f64,
        when: When,
    ) -> Result<Option<Nearest>, Cut> {
        self.look_at(piece, when)?;
        self.look_at(other, when)?;
        let shapes = [piece, other].map(|at| self.bodies[at].shape(when));
        let [Some(one), Some(two)] = shapes else {
            return Ok(None);
        };
        let nearest = one.nearest(two, bound, &mut self.work)?;
        Ok(nearest.map(|(far, faces)| Nearest {
            body: other,
            far,
            faces,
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
        let ways = [0.0, LET, -LET];
        let shifts = ways.into_iter().flat_map(move |y| {
            let rest = ways.into_iter().flat_map(move |x| ways.map(|z| (x, z)));
            rest.map(move |(x, z)| DVec3::new(x, y, z))
        });
        let shifts = shifts.filter(|shift| *shift != DVec3::ZERO);
        let sizes = [
            Self::less(half, LET),
            Self::more(half, 3.0 * slack),
            Self::more(half, LET),
        ];
        let sized = sizes.into_iter().map(|size| Self {
            size,
            shift: DVec3::ZERO,
        });
        sized.chain(shifts.map(move |shift| Self {
            size: Self::less(half, 3.0 * slack),
            shift,
        }))
    }

    /// The size of a piece that is drawn in by this on all its sides.
    fn less(half: DVec3, by: f64) -> DVec3 {
        let size = |half: f64| (1.0 - by / half).max(LEAST_SIZE);
        DVec3::from_array(half.to_array().map(size))
    }

    /// The same, made larger.
    fn more(half: DVec3, by: f64) -> DVec3 {
        // One that is flat has no size there to be made larger.
        let size = |half: f64| if half > 0.0 { 1.0 + by / half } else { 1.0 };
        DVec3::from_array(half.to_array().map(size))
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
    /// The skin of each face, among those.
    skin_of: Vec<u32>,
    order: Vec<u32>,
    /// The first one is around all.
    nodes: Vec<Node>,
    frame: Frame,
}

impl Shape {
    /// `parts` are the one that names a body, then those that it draws, each at its place of `worlds`.
    fn of(
        model: &Model,
        (parts, worlds): (&[usize], &[Mat4]),
        work: &mut Work,
    ) -> Result<Self, Cut> {
        let mut surfaces = Vec::new();
        let mut mirrored = Vec::new();
        for (&part, world) in parts.iter().zip(worlds).skip(1) {
            let part = &model.parts[part];
            let Some(mesh) = part.mesh else { continue };
            for surface in &model.meshes[mesh].surfaces {
                surfaces.push((surface, *world));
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
        let axes = [worlds[0].x_axis, worlds[0].y_axis].map(|axis| axis.truncate().as_dvec3());
        Self::around(points, faces, skins, axes, work)
    }

    /// The same, put elsewhere.
    fn put(&self, by: &DMat4, work: &mut Work) -> Result<Self, Cut> {
        let points = self.points.iter();
        let points = points.map(|point| by.transform_point3(point.as_dvec3()).as_vec3());
        let [x, y, _] = self.frame.axes;
        let axes = [x, y].map(|axis| by.transform_vector3(axis));
        let skins = (
            self.closed.clone(),
            self.skins.clone(),
            self.skin_of.clone(),
        );
        Self::around(points.collect(), self.faces.clone(), skins, axes, work)
    }

    /// With the tree and the box, which is along these axes.
    fn around(
        points: Vec<Vec3>,
        faces: Vec<[u32; 3]>,
        (closed, skins, skin_of): Skins,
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
            skin_of,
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

    /// What takes the box of this piece out of that of another body that it goes through. None when it is only
    /// against it.
    fn through(&self, other: &Self, work: &mut Work) -> Result<Option<f64>, Cut> {
        if self.faces.is_empty() || other.faces.is_empty() {
            return Ok(None);
        }
        let deep = self.frame.way_out(&other.frame);
        if deep <= LET {
            return Ok(None);
        }
        let slack = self.slack(other);
        for nudge in Nudge::all(self.frame.half, slack) {
            if !self.meets(&nudge, other, slack, work)? {
                return Ok(None);
            }
        }
        Ok(Some(deep))
    }

    /// How deep the hull of each skin of this piece is in that of another body, then that of this piece in the
    /// hull of each skin of the other, along the axes of both boxes: less than nothing when they are apart. It
    /// is quick whatever the triangles, and stands for the depth of what has too many: a skin around a hollow
    /// fills it, but a hollow between skins stays one.
    fn hull_depths(&self, other: &Self, work: &mut Work) -> Result<Vec<f64>, Cut> {
        let axes = other.frame.axes.into_iter().chain(self.frame.axes);
        let axes: Vec<DVec3> = axes.collect();
        let (own, others) = (self.reaches(&axes, work)?, other.reaches(&axes, work)?);
        let deep = |one: &Vec<[f64; 2]>, two: &Vec<[f64; 2]>| {
            let each = one.iter().zip(two);
            let each = each.map(|([low, high], [other_low, other_high])| {
                (high - other_low).min(other_high - low)
            });
            each.fold(f64::INFINITY, f64::min)
        };
        let (Some((own_whole, own_skins)), Some((other_whole, other_skins))) =
            (own.split_last(), others.split_last())
        else {
            return Ok(Vec::new());
        };
        let one = own_skins.iter().map(|skin| deep(skin, other_whole));
        let two = other_skins.iter().map(|skin| deep(own_whole, skin));
        Ok(one.chain(two).collect())
    }

    /// From where to where each skin goes along each axis, then all of them.
    fn reaches(&self, axes: &[DVec3], work: &mut Work) -> Result<Vec<Vec<[f64; 2]>>, Cut> {
        let none = vec![[f64::INFINITY, f64::NEG_INFINITY]; axes.len()];
        let whole = self.skins.len();
        let mut reaches = vec![none; whole + 1];
        for (face, &skin) in self.faces.iter().zip(&self.skin_of) {
            work.look()?;
            for &point in face {
                let point = self.point(point);
                for skin in [skin as usize, whole] {
                    for (reach, axis) in reaches[skin].iter_mut().zip(axes) {
                        let along = point.dot(*axis);
                        *reach = [reach[0].min(along), reach[1].max(along)];
                    }
                }
            }
        }
        Ok(reaches)
    }

    /// Whether some triangles of another body, once it is put so, may be near enough some of these to go
    /// through them: their boxes are. It copies nothing.
    fn is_near(&self, other: &Self, by: &DMat4, work: &mut Work) -> Result<bool, Cut> {
        let put = |node: &Node| {
            let corners = corners_of(node.bounds().map(|corner| corner.as_dvec3()));
            let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
            for corner in corners.map(|corner| by.transform_point3(corner)) {
                (low, high) = (low.min(corner), high.max(corner));
            }
            [low.as_vec3(), high.as_vec3()]
        };
        let mut next = vec![[0_u32, 0]];
        while let Some([one, two]) = next.pop() {
            work.look()?;
            let (a, b) = (&self.nodes[one as usize], &other.nodes[two as usize]);
            if gap(a.bounds(), put(b)) > FARTHEST_MOVE {
                continue;
            }
            match opened([one, two], [a, b]) {
                Some(pairs) => next.extend(pairs),
                None => return Ok(true),
            }
        }
        Ok(false)
    }

    /// How exact the places of the two are.
    fn slack(&self, other: &Self) -> f64 {
        SAME_PLANE.max(ROUNDED * self.farthest().max(other.farthest()))
    }

    /// How far this piece goes to come out of another body, in metres. `most` is what takes one box out of the
    /// other.
    fn way_free(&self, other: &Self, most: f64, work: &mut Work) -> Result<f64, Cut> {
        let slack = self.slack(other);
        let [x, y, z] = other.frame.axes;
        // What is in a wall and in the floor comes out of both across the corner.
        let across = [
            [1.0, 1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 0.0, 1.0],
            [1.0, 0.0, -1.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, -1.0],
            [1.0, -1.0, 1.0],
            [1.0, -1.0, -1.0],
        ];
        let across = across.map(|[a, b, c]| (x * a + y * b + z * c).normalize_or_zero());
        let mut way = None;
        for range in [NEAR.min(most), most] {
            let mut least = range;
            for along in [x, y, z].into_iter().chain(self.frame.axes).chain(across) {
                if let Some(far) = self.free_along(other, DVec3::ZERO, (along, least), work)? {
                    least = far.abs();
                    way = Some(along * far);
                }
            }
            if way.is_some() {
                break;
            }
        }
        let Some(mut way) = way else {
            return Ok(most);
        };
        // Then as little as it can along each axis.
        for along in [x, y, z] {
            let far = way.dot(along);
            let rest = way - along * far;
            if let Some(less) = self.free_along(other, rest, (along, far.abs()), work)? {
                way = rest + along * less;
            }
        }
        // What the size and the triangles let through.
        Ok((way.length() + 3.0 * slack).max(LET).min(most))
    }

    /// How far this piece goes along an axis, one way or the other, to be out of another body, once it went
    /// `from` where it is. None when that is not less than `most`.
    fn free_along(
        &self,
        other: &Self,
        from: DVec3,
        (along, most): (DVec3, f64),
        work: &mut Work,
    ) -> Result<Option<f64>, Cut> {
        let slack = self.slack(other);
        let (half, by) = (self.frame.half, 3.0 * slack);
        let (mut most, mut found) = (most, None);
        // As to be freed: one that is drawn in closes on what it is around. The second of each is changed a
        // little more.
        let farther = by + slack;
        for [size, looser] in [
            [Nudge::less(half, by), Nudge::less(half, farther)],
            [Nudge::more(half, by), Nudge::more(half, farther)],
        ] {
            let changed = |far: f64| Nudge {
                size,
                shift: self.frame.inside(from + along * far),
            };
            let mut ways = self.ways_through(&changed(0.0), other, (along, most, slack), work)?;
            ways.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
            // What is between them. Two shapes that cross right at the corners of their triangles have a way of
            // two slacks where none is told to.
            let mut free: Vec<[f64; 2]> = Vec::new();
            let mut last = -most;
            for [start, end] in ways.into_iter().chain([[most, most]]) {
                if start - last > 3.0 * slack {
                    free.push([last, start]);
                }
                last = last.max(end);
            }
            // The nearest place of each, a little inside.
            let nearest = |[low, high]: [f64; 2]| 0.0_f64.clamp(low + slack, high - slack);
            free.sort_unstable_by(|a, b| nearest(*a).abs().total_cmp(&nearest(*b).abs()));
            for way in free {
                // Nothing crosses from one end to the other: all of it is inside, or none. The looser one, as
                // `from` may leave it right against another face, or a hair in it.
                let middle = Nudge {
                    size: looser,
                    ..changed((way[0] + way[1]) / 2.0)
                };
                // But for what is told to cross only a little farther: a round piece that has a ring of its
                // corners right in a face.
                let against = (along, AGAINST, -AGAINST);
                let is_across = !self.ways_through(&middle, other, against, work)?.is_empty();
                if !is_across && !self.is_inside(&middle, other, work)? {
                    let far = nearest(way);
                    most = far.abs();
                    found = Some(far);
                    break;
                }
            }
        }
        Ok(found)
    }

    /// The ways along an axis for which a triangle of this piece, once it is changed so, goes through one of
    /// another body: each from a length to another, none of them farther than `most`. `slack` is as for
    /// [`go_through`].
    fn ways_through(
        &self,
        nudge: &Nudge,
        other: &Self,
        (along, most, slack): (DVec3, f64, f64),
        work: &mut Work,
    ) -> Result<Vec<[f64; 2]>, Cut> {
        let (from, reach) = (
            self.frame.outside(nudge.shift).as_vec3(),
            (along.abs() * most).as_vec3(),
        );
        let mut ways = Vec::new();
        let mut next = vec![[0_u32, 0]];
        while let Some([one, two]) = next.pop() {
            work.look()?;
            let (a, b) = (&self.nodes[one as usize], &other.nodes[two as usize]);
            let [low, high] = a.bounds().map(|corner| corner + from);
            if gap([low - reach, high + reach], b.bounds()) > LET {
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
                    let way = way_through(&moved, &other.triangle(across), along, slack);
                    ways.extend(way.filter(|[from, to]| *from < most && *to > -most));
                }
            }
        }
        Ok(ways)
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
        self.is_inside(nudge, other, work)
    }

    /// Whether a skin of this piece, once it is changed so, is inside another body, or one of that body in it.
    fn is_inside(&self, nudge: &Nudge, other: &Self, work: &mut Work) -> Result<bool, Cut> {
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

    /// The heights at which the vertical through a point crosses its faces, between two heights: only those that look
    /// up when it is `up`.
    fn heights(
        &self,
        at: DVec3,
        [low, high]: [f64; 2],
        up: bool,
        work: &mut Work,
    ) -> Result<Vec<f64>, Cut> {
        let from = at.with_y(high);
        let mut heights = Vec::new();
        let mut next = vec![0_u32];
        while let Some(node) = next.pop() {
            work.look()?;
            let Some(node) = self.nodes.get(node as usize) else {
                continue;
            };
            let [min, max] = node.bounds().map(|corner| corner.as_dvec3());
            let is_aside = at.x < min.x || at.x > max.x || at.z < min.z || at.z > max.z;
            if is_aside || max.y < low || min.y > high {
                continue;
            }
            if let Some(inside) = node.inside {
                next.extend(inside);
                continue;
            }
            for &face in self.faces_of(node) {
                let Triangle { corners, normal } = self.triangle(face);
                let is_out = normal.y == 0.0 || (up && normal.y < 0.0);
                if is_out || !crosses(corners, from, DVec3::NEG_Y) {
                    continue;
                }
                let aside = (at - corners[0]).with_y(0.0);
                let height = corners[0].y - aside.dot(normal) / normal.y;
                if height >= low {
                    heights.push(height);
                }
            }
        }
        Ok(heights)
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

    /// How far this piece is aside of the nearest face of another body, and how high over it: a piece that is over
    /// something goes away from it by all that it is raised.
    fn way(&self, other: &Self, nearest: &Nearest) -> [f64; 2] {
        let (far, [face, across]) = (nearest.far, nearest.faces);
        let step = far * 1e-3;
        let (corners, across) = (self.triangle(face).corners, other.triangle(across));
        let raised = |by: f64| {
            let raised = triangle(corners.map(|corner| corner + DVec3::Y * by));
            between(&raised, &across)
        };
        let share = (raised(step) - raised(-step)) / (2.0 * step);
        let high = far * share.clamp(-1.0, 1.0);
        [(far * far - high * high).max(0.0).sqrt(), high]
    }

    /// How high this piece is over another body along the vertical, where that is the least: less than nothing
    /// under it. None when none of it is over nor under any of the other.
    fn upright(&self, other: &Self, work: &mut Work) -> Result<Option<f64>, Cut> {
        let far = |[one, two]: [u32; 2]| {
            let (a, b) = (&self.nodes[one as usize], &other.nodes[two as usize]);
            let ([low, high], [under, top]) = (a.bounds(), b.bounds());
            let is_aside = low.x > top.x || under.x > high.x || low.z > top.z || under.z > high.z;
            match is_aside {
                true => f32::INFINITY,
                false => (low.y - top.y).max(under.y - high.y).max(0.0),
            }
        };
        let mut nearest: Option<f64> = None;
        let mut next = vec![[0_u32, 0]];
        while let Some([one, two]) = next.pop() {
            work.look()?;
            let most = nearest.map_or(f64::INFINITY, f64::abs);
            if f64::from(far([one, two])) >= most {
                continue;
            }
            let (a, b) = (&self.nodes[one as usize], &other.nodes[two as usize]);
            if let Some([first, second]) = opened([one, two], [a, b]) {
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
                    let high = height_over(&triangle, &other.triangle(across));
                    let most = nearest.map_or(f64::INFINITY, f64::abs);
                    nearest = high.filter(|high| high.abs() < most).or(nearest);
                }
            }
        }
        Ok(nearest)
    }
}

/// How high a triangle is over another one along the vertical, where that is the least: less than nothing under it.
/// None when none of it is over nor under the other, and of two that are sides.
fn height_over(one: &Triangle, other: &Triangle) -> Option<f64> {
    // A side is over what is flat: it is cut to that one.
    let is_flatter = one.normal.y.abs() > other.normal.y.abs();
    let (cut, flat, way) = match is_flatter {
        true => (other, one, -1.0),
        false => (one, other, 1.0),
    };
    let up = flat.normal;
    if up.y.abs() < SIDE {
        return None;
    }
    let from = flat.corners[0];
    let left = upright(cut.corners, flat.corners, up).into_iter();
    let heights = left.map(|point| way * (point - from).dot(up) / up.y);
    heights.min_by(|one, other| one.abs().total_cmp(&other.abs()))
}

pub(crate) fn triangle(corners: [DVec3; 3]) -> Triangle {
    let [a, b, c] = corners;
    Triangle {
        corners,
        normal: (b - a).cross(c - a).normalize_or_zero(),
    }
}

/// How far the corners of the box of a mesh are from one place to another, at most: none of its points goes farther.
fn shift_of(mesh: &Mesh, [from, to]: [&Mat4; 2]) -> f64 {
    let Some(own) = mesh.bounds_at(&Mat4::IDENTITY) else {
        return 0.0;
    };
    let corners = (0..8).map(|corner| {
        let of = |axis: usize| [own.min, own.max][(corner >> axis) & 1][axis];
        Vec3::new(of(0), of(1), of(2))
    });
    let far = corners.map(|corner| {
        let [from, to] =
            [from, to].map(|world| world.as_dmat4().transform_point3(corner.as_dvec3()));
        from.distance(to)
    });
    far.fold(0.0, f64::max)
}

/// Whether the skin of each face is closed, a point of each skin, and the skin of each face among them.
type Skins = (Vec<bool>, Vec<u32>, Vec<u32>);

/// The [`Skins`] of these faces. A skin is closed when each of its edges is gone along as many times each way.
fn skins(points: usize, faces: &[[u32; 3]]) -> Skins {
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
    let of_face: Vec<u32> = of_face.collect();
    let closed = of_face.iter().map(|&it| !is_open[it as usize]).collect();
    let mut skins = of_face.clone();
    skins.sort_unstable();
    skins.dedup();
    let rank = |root: &u32| skins.partition_point(|it| it < root) as u32;
    let skin_of = of_face.iter().map(rank).collect();
    (closed, skins, skin_of)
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
    way_through(one, two, DVec3::ZERO, slack).is_some()
}

/// How far the first of two triangles goes `along` a way for them to go through each other, as
/// [`go_through`] says it: from a length to another one. None when they never do.
pub(crate) fn way_through(
    one: &Triangle,
    two: &Triangle,
    along: DVec3,
    slack: f64,
) -> Option<[f64; 2]> {
    let reach = |triangle: &Triangle, axis: DVec3| {
        let places = triangle.corners.map(|corner| corner.dot(axis));
        let low = places.into_iter().fold(f64::INFINITY, f64::min);
        let high = places.into_iter().fold(f64::NEG_INFINITY, f64::max);
        [low, high]
    };
    let mut way = [f64::NEG_INFINITY, f64::INFINITY];
    // Whether this axis tells them apart, however far the first one goes in what is left of the way.
    let mut is_between = |axis: DVec3| {
        if axis == DVec3::ZERO {
            return false;
        }
        let ([low, high], [other_low, other_high]) = (reach(one, axis), reach(two, axis));
        let (from, to) = (other_low - high + slack, other_high - low - slack);
        let step = along.dot(axis);
        if step.abs() < 1e-9 {
            return from >= 0.0 || to <= 0.0;
        }
        let [from, to] = match step > 0.0 {
            true => [from / step, to / step],
            false => [to / step, from / step],
        };
        way = [way[0].max(from), way[1].min(to)];
        way[0] >= way[1]
    };
    if is_between(one.normal) || is_between(two.normal) {
        return None;
    }
    let sides = [one, two].map(|triangle| {
        let sides = [0, 1, 2].map(|side| triangle.side(side));
        sides.map(|[from, to]| (to - from).normalize_or_zero())
    });
    let [sides, others] = sides;
    let is_apart = sides.iter().any(|side| {
        others.iter().any(|other| {
            let axis = side.cross(*other);
            // Two sides that go the same way have none.
            axis.length_squared() > 1e-12 && is_between(axis.normalize_or_zero())
        })
    });
    (!is_apart).then_some(way)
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
        let (work, mut trees) = (Work::of(looks), Trees::new());
        let from = (None, Ground::default());
        said(model, facts, (put, true), from, moved, work, &mut trees)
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
            is_added: false,
        });
        assert_eq!(
            of(&reading.model, &facts, &put, None, Ground::default(), &[]),
            []
        );
        let findings = said_within(0, &reading.model, &facts, &put, &[]);
        let [finding] = &findings[..] else {
            panic!("{findings:?}");
        };
        assert_eq!(finding.kind, FindingKind::NotRead);
        let what = "of the 2 pieces put by hand, none were looked at: the model takes too long";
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
                is_kept: false,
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
        let what = "of the 2 pieces put by hand, the first 2 were looked at where they are, and none \
                    on the way of what moves: the model takes too long";
        assert_eq!(finding.what, what);
        // Of one alone.
        let moved = Moved {
            part: 0,
            is_mirrored: false,
            moves: Some(&moves),
        };
        let findings = said_within(1, &reading.model, &facts, &put[..1], &[moved]);
        let [finding] = &findings[..] else {
            panic!("{findings:?}");
        };
        let what = "the piece put by hand was looked at where it is, and not on the way of what moves: \
                    the model takes too long";
        assert_eq!(finding.what, what);
        assert_eq!(
            too_long(1, 0, None),
            "the piece put by hand was not looked at: the model takes too long"
        );
    }
    #[test]
    fn a_depth_that_is_too_long_to_look_at_is_not_said() {
        // Two sheets that cross in their middles.
        let sheet = |corners: [[f32; 3]; 3]| Mesh {
            name: String::new(),
            surfaces: vec![Surface {
                positions: corners.map(Vec3::from).to_vec(),
                normals: vec![Vec3::Y; 3],
                triangles: vec![[0, 1, 2]],
                ..Surface::default()
            }],
        };
        let part = |name: &str, mesh: usize| Part {
            name: name.to_owned(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(mesh),
            volume: None,
        };
        let model = Model {
            parts: vec![part("slab", 0), part("lamp", 1)],
            meshes: vec![
                sheet([[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 0.0, 1.0]]),
                sheet([[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.0]]),
            ],
            ..Model::default()
        };
        let reading = Reading {
            model,
            findings: Vec::new(),
        };
        let folder = tempfile::tempdir().unwrap();
        let folder = Folder::open(folder.path()).unwrap();
        let facts = Facts::of(Path::new("yard.glb"), &reading, &folder).unwrap();
        let deep = |looks: usize| {
            let kept = (Work::of(LOOKS), Trees::new());
            let from = (None, Ground::default());
            let mut space = Space::of(&reading.model, &facts, &[], from, kept);
            space.measuring = looks;
            let through = space.through(1, 0, When::Now).ok().flatten();
            assert!(through.is_some());
            space.deep([1, 0], When::Now).ok().flatten()
        };
        assert!(deep(0).is_some());
        assert_eq!(deep(LOOKS_TO_MEASURE), None);

        // What its script has in the slab already is not said of a lamp that a hand moved a little, and is once it
        // went farther: nobody knows then how much deeper it is.
        let is_said = |by: f32| {
            let home = Mat4::from_translation(Vec3::new(0.0, -by, 0.0));
            let from = (Some(Homes::from([(1, home)])), Ground::default());
            let kept = (Work::of(LOOKS), Trees::new());
            let mut space = Space::of(&reading.model, &facts, &[], from, kept);
            space.measuring = LOOKS_TO_MEASURE;
            let Ok(met) = space.judge_by_hand(1) else {
                panic!("little to look at");
            };
            assert_eq!(met.through.len(), 1);
            met.through[0].is_new
        };
        assert!(!is_said(0.002));
        assert!(is_said(0.02));
        assert_eq!(
            goes_through("lamp", "yard/slab", None),
            "lamp goes through \"yard/slab\""
        );
    }
    /// A box between two corners, its eight corners shared by its twelve triangles.
    fn block(min: [f32; 3], max: [f32; 3]) -> Surface {
        let corner = |at: usize| {
            let side = |axis: usize| [min, max][(at >> axis) & 1][axis];
            Vec3::new(side(0), side(1), side(2))
        };
        let positions: Vec<Vec3> = (0..8).map(corner).collect();
        Surface {
            normals: vec![Vec3::Y; 8],
            positions,
            triangles: vec![
                [0, 4, 6],
                [0, 6, 2],
                [1, 3, 7],
                [1, 7, 5],
                [0, 1, 5],
                [0, 5, 4],
                [2, 6, 7],
                [2, 7, 3],
                [0, 2, 3],
                [0, 3, 1],
                [4, 5, 7],
                [4, 7, 6],
            ],
            ..Surface::default()
        }
    }

    /// A drum of 300 mm around its vertical axis and of 1 m from its foot, closed.
    fn drum() -> Surface {
        let sides = 64;
        let ring = |high: f32| {
            (0..sides).map(move |side| {
                let round = std::f32::consts::TAU * side as f32 / sides as f32;
                Vec3::new(0.3 * round.cos(), high, 0.3 * round.sin())
            })
        };
        let mut positions: Vec<Vec3> = ring(0.0).chain(ring(1.0)).collect();
        positions.extend([Vec3::ZERO, Vec3::Y]);
        let (foot, top) = (2 * sides, 2 * sides + 1);
        let triangles = (0..sides).flat_map(|side| {
            let next = (side + 1) % sides;
            let [low, high] = [[side, next], [side + sides, next + sides]];
            [
                [low[0], high[0], low[1]],
                [low[1], high[0], high[1]],
                [foot, low[0], low[1]],
                [top, high[1], high[0]],
            ]
        });
        Surface {
            normals: vec![Vec3::Y; positions.len()],
            positions,
            triangles: triangles.collect(),
            ..Surface::default()
        }
    }

    /// Whether what a heavy piece goes through is said, once a hand put it there from where its script does:
    /// its depth is given up, as that of a piece of very many triangles.
    fn is_heavy_said(other: Surface, piece: Surface, [home, now]: [Mat4; 2]) -> bool {
        let part = |name: &str, mesh: usize, world: Mat4| Part {
            name: name.to_owned(),
            rank: 1,
            parent: None,
            local: world,
            world,
            mesh: Some(mesh),
            volume: None,
        };
        let mesh = |surface: Surface| Mesh {
            name: String::new(),
            surfaces: vec![surface],
        };
        let model = Model {
            parts: vec![part("wall", 0, Mat4::IDENTITY), part("piece", 1, now)],
            meshes: vec![mesh(other), mesh(piece)],
            ..Model::default()
        };
        let reading = Reading {
            model,
            findings: Vec::new(),
        };
        let folder = tempfile::tempdir().unwrap();
        let folder = Folder::open(folder.path()).unwrap();
        let facts = Facts::of(Path::new("yard.glb"), &reading, &folder).unwrap();
        let from = (Some(Homes::from([(1, home)])), Ground::default());
        let kept = (Work::of(LOOKS), Trees::new());
        let mut space = Space::of(&reading.model, &facts, &[], from, kept);
        space.measuring = LOOKS_TO_MEASURE;
        let Ok(met) = space.judge_by_hand(1) else {
            panic!("little to look at");
        };
        assert_eq!(met.through.len(), 1);
        assert_eq!(met.through[0].deep, None);
        met.through[0].is_new
    }

    /// Its front at 4.9 m along -Z, 200 mm thick.
    fn long_wall() -> Surface {
        block([-5.0, 0.0, -5.1], [5.0, 2.0, -4.9])
    }

    /// Where the script puts the drum: 10 mm in the wall.
    fn drum_home() -> Mat4 {
        Mat4::from_translation(Vec3::new(0.0, 0.0, -4.9 + 0.3 - 0.01))
    }

    #[test]
    fn a_heavy_drum_pushed_along_the_wall_is_told_of_nothing() {
        let now = Mat4::from_translation(Vec3::X * 0.2) * drum_home();
        assert!(!is_heavy_said(long_wall(), drum(), [drum_home(), now]));
    }

    #[test]
    fn a_heavy_drum_pushed_deeper_in_the_wall_is_said() {
        let now = Mat4::from_translation(Vec3::Z * -0.05) * drum_home();
        assert!(is_heavy_said(long_wall(), drum(), [drum_home(), now]));
        // Less than what is let through is not.
        let now = Mat4::from_translation(Vec3::Z * -0.003) * drum_home();
        assert!(!is_heavy_said(long_wall(), drum(), [drum_home(), now]));
    }

    #[test]
    fn a_heavy_drum_turned_in_its_place_is_told_of_nothing() {
        // Its box goes 120 mm deeper, its sides do not.
        let now = drum_home() * Mat4::from_rotation_y(0.7);
        assert!(!is_heavy_said(long_wall(), drum(), [drum_home(), now]));
    }

    #[test]
    fn a_heavy_shelf_pushed_onto_its_wall_is_said() {
        // A board on each side of a wall and one over it, apart: the front one is 10 mm in the wall.
        let wall = block([-5.0, 0.0, -0.1], [5.0, 2.0, 0.1]);
        let boards = [
            block([-0.5, 1.0, 0.09], [0.5, 1.8, 0.15]),
            block([-0.5, 1.0, -0.3], [0.5, 1.8, -0.2]),
            block([-0.5, 2.05, -0.3], [0.5, 2.1, 0.15]),
        ];
        let mut shelf = Surface::default();
        for board in boards {
            let first = shelf.positions.len() as u32;
            let triangles = board.triangles.iter().map(|it| it.map(|at| at + first));
            shelf.triangles.extend(triangles);
            shelf.positions.extend(board.positions);
            shelf.normals.extend(board.normals);
        }
        let home = Mat4::IDENTITY;
        let along = Mat4::from_translation(Vec3::X * 0.2);
        assert!(!is_heavy_said(wall.clone(), shelf.clone(), [home, along]));
        // The back board is 50 mm in the wall, and the hull of the shelf is not deeper.
        let onto = Mat4::from_translation(Vec3::Z * 0.15);
        assert!(is_heavy_said(wall, shelf, [home, onto]));
    }
    #[test]
    fn four_quays_of_two_gates_make_one_shape_of_a_leaf() {
        // Eight gates, the same model at eight places, of a leaf of 2 m that opens towards +Z, and a bench in
        // front of all of them.
        let mesh = |surface: Surface| Mesh {
            name: String::new(),
            surfaces: vec![surface],
        };
        let mut model = Model {
            meshes: vec![
                mesh(block([0.0, 0.0, -0.05], [2.0, 1.0, 0.05])),
                mesh(block([-1.0, 0.0, 1.0], [25.0, 0.5, 1.2])),
            ],
            ..Model::default()
        };
        let gate = |world: Mat4| Part {
            name: "gate".to_owned(),
            rank: 1,
            parent: None,
            local: world,
            world,
            mesh: None,
            volume: None,
        };
        let leaf = |parent: usize, world: Mat4| Part {
            name: "leaf".to_owned(),
            parent: Some(parent),
            local: Mat4::IDENTITY,
            mesh: Some(0),
            ..gate(world)
        };
        for at in 0..8 {
            let world = Mat4::from_translation(Vec3::X * 3.0 * at as f32);
            let holder = model.parts.len();
            model.parts.push(Part {
                name: format!("gate_{at}"),
                ..gate(world)
            });
            model.parts.push(leaf(holder, world));
        }
        model.parts.push(Part {
            name: "bench".to_owned(),
            mesh: Some(1),
            ..gate(Mat4::IDENTITY)
        });
        let shares = [0.0_f32, 0.25, 0.5, 0.75, 1.0];
        let turned =
            shares.map(|share| Quat::from_rotation_y(-share * std::f32::consts::FRAC_PI_2));
        let moves = Moves {
            rest: vec![gate(Mat4::IDENTITY), leaf(0, Mat4::IDENTITY)],
            movements: vec![Moving {
                name: "open".to_owned(),
                seconds: 1.0,
                noted: Noted {
                    times: shares.to_vec(),
                    values: shares.map(|share| f64::from(share) * 90.0).to_vec(),
                    tracks: vec![Track {
                        part: 1,
                        translations: vec![Vec3::ZERO; 5],
                        rotations: turned.to_vec(),
                        scales: vec![Vec3::ONE],
                    }],
                    stays: Vec::new(),
                },
                is_kept: false,
            }],
        };
        let moved = (0..8).map(|at| Moved {
            part: 2 * at,
            is_mirrored: false,
            moves: Some(&moves),
        });
        let moved: Vec<Moved<'_>> = moved.collect();
        let reading = Reading {
            model,
            findings: Vec::new(),
        };
        let folder = tempfile::tempdir().unwrap();
        let folder = Folder::open(folder.path()).unwrap();
        let facts = Facts::of(Path::new("yard.glb"), &reading, &folder).unwrap();
        let put = [Put {
            key: "bench",
            place: "yard.placed.toml:3".to_owned(),
            meant: &[],
            is_added: false,
        }];
        let from = (None, Ground::default());
        let kept = (Work::of(LOOKS), Trees::new());
        let mut space = Space::of(&reading.model, &facts, &put, from, kept);
        let bench = space.bodies.iter().position(|it| it.rank == Some(0));
        let bench = bench.expect("the bench is a body");
        let Ok(ways) = Ways::of(&mut space, &moved) else {
            panic!("little to follow");
        };
        let found = ways.judge(&mut space, bench, &|_, _| false);
        let Ok(found) = found else {
            panic!("little to follow");
        };
        // Each leaf comes to the bench at once: 30 degrees of 90.
        let froms: Vec<f64> = found.first.iter().map(|hit| hit.from).collect();
        assert_eq!(froms.len(), 8);
        assert!(
            froms.iter().all(|from| (from - froms[0]).abs() < 0.02),
            "{froms:?}"
        );
        assert!((0.3..0.4).contains(&froms[0]), "{froms:?}");
        // The trees of the bench and of one leaf.
        assert_eq!(space.triangles, 24);
    }

    /// A floor 2 m wide whose top is at 0, then `count` parts that draw nothing, one for each piece on it.
    fn floor_and_pieces(count: usize) -> Model {
        let part = |name: String, mesh: Option<usize>| Part {
            name,
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh,
            volume: None,
        };
        let pieces = (0..count).map(|at| part(format!("crate_{at}"), None));
        Model {
            parts: iter::once(part("floor".to_owned(), Some(0)))
                .chain(pieces)
                .collect(),
            meshes: vec![Mesh {
                name: String::new(),
                surfaces: vec![block([-1.0, -0.1, -1.0], [1.0, 0.0, 1.0])],
            }],
            ..Model::default()
        }
    }

    /// A movement of the floor, in so many seconds, from where it is at rest to `to`.
    fn floor_moved(seconds: f32, to: Mat4) -> Moving {
        let (scale, turn, at) = to.to_scale_rotation_translation();
        Moving {
            name: "lift".to_owned(),
            seconds: f64::from(seconds),
            noted: Noted {
                times: vec![0.0, seconds],
                values: vec![0.0, 1.0],
                tracks: vec![Track {
                    part: 0,
                    translations: vec![Vec3::ZERO, at],
                    rotations: vec![Quat::IDENTITY, turn],
                    scales: vec![scale],
                }],
                stays: Vec::new(),
            },
            is_kept: false,
        }
    }

    /// A piece 0.4 m wide, the part after the floor of this rank, that stands on the floor with the middle of its
    /// foot at `x`, `z`.
    fn standing(rank: usize, x: f32, z: f32) -> Body {
        let mut body = Body::of(rank + 1, Some(rank));
        body.parts = vec![rank + 1];
        let min = Vec3::new(x - 0.2, 0.0, z - 0.2);
        let max = min + Vec3::splat(0.4);
        body.bounds[When::Now as usize] = Some(Bounds { min, max });
        body
    }

    /// What the movement leaves behind of each piece: whether the floor goes by under it, and from when. With the
    /// worlds that were made.
    fn left_of(
        model: &Model,
        moving: &Moving,
        pieces: &[Body],
    ) -> (Vec<Vec<(bool, String)>>, usize) {
        let behind = Behind::of(&[moving]);
        let mut work = Work::endless();
        let left = pieces.iter().map(|piece| {
            let left = left_behind(model, &behind, piece, &[], &mut work).expect("endless");
            left.into_iter().map(|it| (it.goes_by, it.from)).collect()
        });
        let left = left.collect();
        let worlds = behind.movements[0].worlds.iter();
        (left, worlds.filter(|it| it.get().is_some()).count())
    }

    #[test]
    fn a_hundred_pieces_make_as_many_worlds_as_one() {
        // A lift that rises by a metre in 10 s under all of them: each is looked for at every moment.
        let lift = floor_moved(10.0, Mat4::from_translation(Vec3::Y));
        let made = [1, 100].map(|count| {
            let model = floor_and_pieces(count);
            let pieces = (0..count).map(|rank| standing(rank, 0.5 - rank as f32 / 100.0, 0.0));
            let pieces: Vec<Body> = pieces.collect();
            let (left, worlds) = left_of(&model, &lift, &pieces);
            assert!(left.iter().all(Vec::is_empty), "{left:?}");
            worlds
        });
        assert_eq!(made, [100, 100]);
    }

    #[test]
    fn what_rises_under_a_piece_still_holds_it_up() {
        let model = floor_and_pieces(1);
        let piece = [standing(0, 0.0, 0.0)];
        let lift = floor_moved(2.0, Mat4::from_translation(Vec3::Y));
        let (left, _) = left_of(&model, &lift, &piece);
        assert!(left[0].is_empty(), "{left:?}");
        // What sinks takes it away from under it, from the first moment.
        let sink = floor_moved(2.0, Mat4::from_translation(-Vec3::Y));
        let (left, _) = left_of(&model, &sink, &piece);
        assert_eq!(left, [vec![(false, "0.1".to_owned())]]);
    }

    #[test]
    fn a_long_movement_says_its_moment_no_finer_than_it_looks() {
        let model = floor_and_pieces(1);
        let piece = [standing(0, 0.05, 0.0)];
        // A metre in a second, along X: its edge goes by the foot at 1.05 s.
        for (seconds, said) in [(10.0, "1.1"), (20.0, "1")] {
            let slide = floor_moved(seconds, Mat4::from_translation(Vec3::X * seconds));
            let (left, _) = left_of(&model, &slide, &piece);
            assert_eq!(left, [vec![(false, said.to_owned())]], "{seconds}");
        }
        let ten = floor_moved(10.0, Mat4::IDENTITY);
        assert!(Behind::of(&[&ten]).movements[0].apart <= MOMENT);
        assert_eq!(moment_said(37.0, 8.0), "40");
        assert_eq!(moment_said(2.0, 2.0), "10");
    }
}
