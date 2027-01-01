//! The pieces of the shapes of one part, each broken alone, settled with each other: see `docs/broken.md`.
//!
//! An engine collides the envelopes, and two that begin in each other are pushed apart at once. So where
//! two of them go into each other, the shallowest cut that parts them is taken off one of the two. An
//! envelope that would lose more than a fifth is not cut: the two are one piece, with one envelope. What is
//! drawn is never cut.
//!
//! All goes by the ranks of the pieces, in 64 bits, so every machine finds the same.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use glam::{DMat4, DVec3, Vec3};

use super::cells::Plane;
use super::{Measure, last_of, measure, rounded};
use crate::model::{self, MOST_CORNERS, NotConvex, Surface, convex};
use crate::report::quoted;

/// The share of its envelope that a piece keeps at least, all its cuts counted.
const KEPT: f64 = 0.8;
/// A shape that stays whole, and that is under this share of the mean volume of itself and of the pieces that are
/// more than twice as large, goes with what it touches the most, as a bolt: see [`is_small`].
const SMALL: f64 = 0.05;
/// Two pieces that are this near, in metres, touch.
const TOUCH: f64 = 0.001;
/// In square metres: what two pieces share is under this where only their edges touch.
const LEAST_AREA: f64 = 1e-7;
/// How far an envelope may be in another one in the end, in metres.
const MOST: f64 = 1e-5;
/// The same while they are cut. It is less, as the corners of what is cut are then rounded to a
/// thousandth of a millimetre.
const PARTED: f64 = MOST / 2.0;
/// Nearer to a plane than this, in metres, a corner is on it.
const ON_PLANE: f64 = 1e-9;
/// Two ways across a face that differ by less are one.
const ONE_WAY: f64 = 1e-6;
/// The looks that an envelope takes for each two of its corners: it is made once without each of them. By estimate, and
/// not for more corners than are looked at so.
const BY_TWO_CORNERS: usize = 50;

/// What the pieces may take to be settled, and whether somebody still waits for them. A look is a corner of an envelope
/// against a plane, or two boxes: a count, the same on any machine.
pub(super) struct Asked<'a> {
    go_on: &'a dyn Fn() -> bool,
    /// None once more looks were asked for than there were.
    left: Cell<Option<u64>>,
}

impl<'a> Asked<'a> {
    pub fn new(looks: u64, go_on: &'a dyn Fn() -> bool) -> Self {
        let left = Cell::new(Some(looks));
        Self { go_on, left }
    }

    /// The looks that are left. None when there were too few.
    pub fn left(&self) -> Option<u64> {
        self.left.get()
    }

    fn goes_on(&self) -> Result<(), NotConvex> {
        match (self.go_on)() {
            true => Ok(()),
            false => Err(NotConvex::Stopped),
        }
    }

    /// Takes so many looks. It is stopped when there are too few.
    fn take(&self, looks: usize) -> Result<(), NotConvex> {
        let left = self.left.get();
        let left = left.and_then(|left| left.checked_sub(looks as u64));
        self.left.set(left);
        match left {
            Some(_) => Ok(()),
            None => Err(NotConvex::Stopped),
        }
    }
}

/// A piece that one shape of a part gave, before it is settled with those of the others.
pub(super) struct Loose<'a> {
    /// The rank of its shape in the part.
    pub shape: u32,
    /// Its shape stays whole: it is this piece alone.
    pub is_whole: bool,
    pub envelope: &'a Surface,
    pub volume: f64,
    pub centre: [f64; 3],
}

pub(super) struct Settled {
    /// The pieces in the end: each the ranks of what it holds, in their order, by the first of each.
    pub pieces: Vec<Vec<u32>>,
    /// The envelope of each, in the same order.
    pub envelopes: Vec<Surface>,
    /// What touches what across two shapes, once for two pieces, by their ranks in `pieces`.
    pub touches: Vec<Touch>,
}

pub struct Touch {
    pub pieces: [u32; 2],
    pub area: f64,
    pub centre: [f64; 3],
    /// From the first to the second.
    pub way: [f64; 3],
}

/// Why some pieces are not settled.
#[derive(Debug)]
pub(super) struct NoEnvelope {
    pub why: NotConvex,
    /// The ranks of what the piece that has none holds, in their order. Empty when it was stopped.
    pub holds: Vec<u32>,
}

impl From<NotConvex> for NoEnvelope {
    fn from(why: NotConvex) -> Self {
        let holds = Vec::new();
        Self { why, holds }
    }
}

/// None once it is stopped, by whoever asked for it or as it [takes too many looks](Asked::left). `loose` is in the
/// order of the shapes, then of their pieces.
///
/// Two pieces of one shape are compared too: that of a bent shape has an envelope that goes into those beside it.
pub(super) fn settled(loose: &[Loose], asked: &Asked) -> Option<Result<Settled, NoEnvelope>> {
    match settle(loose, asked) {
        Err(NoEnvelope {
            why: NotConvex::Stopped,
            ..
        }) => None,
        made => Some(made),
    }
}

/// Whether a shape that stays whole is too small to come off alone, by its volume and those of all the pieces. Those
/// that are about as large as it is are left out: many bolts would make a bolt as large as the mean.
pub(super) fn is_small(own: f64, all: &[f64]) -> bool {
    let larger = all.iter().filter(|&&it| it > 2.0 * own);
    let (count, whole) = larger.fold((1.0, own), |(count, whole), it| (count + 1.0, whole + it));
    own < SMALL * whole / count
}

fn settle(loose: &[Loose], asked: &Asked) -> Result<Settled, NoEnvelope> {
    let mut touches = touches_of(loose, asked)?;
    let carriers = carriers(loose, &touches, asked)?;
    let mut bodies = Vec::new();
    for (rank, one) in (0_u32..).zip(loose) {
        if carriers[rank as usize].is_some() {
            continue;
        }
        let ranks = (0_u32..).zip(&carriers);
        let holds = ranks.filter(|&(it, carrier)| it == rank || *carrier == Some(rank));
        bodies.push(Body {
            holds: holds.map(|(it, _)| it).collect(),
            envelope: one.envelope.clone(),
            hull: Hull::counted(one.envelope, asked)?,
            centre: DVec3::from_array(one.centre),
        });
    }
    // A bolt may be before what it goes with.
    bodies.sort_by_key(|body| body.holds[0]);
    // It ends: each time but the last, two bodies at least became one, and one alone is in no other.
    let envelopes = loop {
        let mut one: Vec<u32> = (0..bodies.len() as u32).collect();
        let cuts = cut_apart(&bodies, &mut one, asked)?;
        if are_apart(&one) {
            let envelopes = envelopes_of(&bodies, &cuts, asked)?;
            // The proof, on what is given and not on what it was made from.
            let hulls = envelopes.iter().map(|it| Hull::counted(it, asked));
            let mut hulls = hulls.collect::<Result<Vec<Hull>, NotConvex>>()?;
            // A thin triangle leans once its corners are rounded, and a long board seems to go through it: the ways
            // of the cuts are tried too.
            for (hull, cut) in hulls.iter_mut().zip(&cuts) {
                for &(way, _) in cut.iter().flat_map(|cut| &cut.planes) {
                    asked.take(hull.corners.len())?;
                    let far = farthest(&hull.corners, way);
                    hull.planes.push((way, far));
                }
            }
            for pair in near(hulls.iter().map(|hull| (hull, None)), 0.0, asked)? {
                asked.goes_on()?;
                if go_in(pair.map(|at| &hulls[at]), MOST, asked)? {
                    join(&mut one, pair);
                }
            }
            if are_apart(&one) {
                break envelopes;
            }
        }
        // All is cut again from what it was: a cut may have been for a body that is no longer there.
        bodies = joined(bodies, &one, loose, &carriers, asked)?;
    };

    let mut ranks = vec![0_u32; loose.len()];
    for (at, body) in (0_u32..).zip(&bodies) {
        for &it in &body.holds {
            ranks[it as usize] = at;
        }
    }
    for touch in &mut touches {
        touch.pieces = touch.pieces.map(|it| ranks[it as usize]);
        if touch.pieces[0] > touch.pieces[1] {
            touch.pieces.reverse();
            touch.way = touch.way.map(|it| -it);
        }
    }
    touches.retain(|touch| touch.pieces[0] != touch.pieces[1]);
    touches.sort_by_key(|touch| touch.pieces);
    let same = touches.chunk_by(|one, other| one.pieces == other.pieces);
    Ok(Settled {
        touches: same.map(as_one).collect(),
        pieces: bodies.into_iter().map(|body| body.holds).collect(),
        envelopes,
    })
}

/// What touches what across two shapes, by the ranks of the loose pieces, before anything is cut.
fn touches_of(loose: &[Loose], asked: &Asked) -> Result<Vec<Touch>, NotConvex> {
    let hulls = loose.iter().map(|it| Hull::counted(it.envelope, asked));
    let hulls = hulls.collect::<Result<Vec<Hull>, NotConvex>>()?;
    let shapes = loose.iter().map(|it| Some(it.shape));
    let mut touches = Vec::new();
    for pair in near(hulls.iter().zip(shapes), TOUCH, asked)? {
        asked.goes_on()?;
        let two = pair.map(|at| &hulls[at]);
        // However deep, as what goes into another shape is cut there.
        let ways = ways_out(two, asked)?;
        if let Some((_, way)) = shallowest(&ways).filter(|&(into, _)| into >= -TOUCH) {
            touches.extend(touch(pair, two, way, TOUCH, asked)?.map(|(it, _)| it));
        }
    }
    Ok(touches)
}

/// How far two pieces go into each other across each plane of the two, with the way from the first to the second
/// there. Below 0, they are apart by as much.
fn ways_out([one, other]: [&Hull; 2], asked: &Asked) -> Result<Vec<(f64, DVec3)>, NotConvex> {
    asked.take(one.planes.len() * other.corners.len())?;
    asked.take(other.planes.len() * one.corners.len())?;
    let of_one = one.planes.iter();
    let of_one = of_one.map(|&(way, far)| (far - other.least(way), way));
    let of_other = other.planes.iter();
    let of_other = of_other.map(|&(way, far)| (far - one.least(way), -way));
    Ok(of_one.chain(of_other).collect())
}

/// The way that parts them the best: the first of those that are as shallow.
fn shallowest(ways: &[(f64, DVec3)]) -> Option<(f64, DVec3)> {
    ways.iter().copied().min_by_key(|&(into, _)| in_steps(into))
}

/// What two pieces share once one is brought `by` nearer along a way, across the plane of the other one: its area is
/// seen along that way. With what is shared.
fn touch(
    pair: [usize; 2],
    [one, other]: [&Hull; 2],
    way: DVec3,
    by: f64,
    asked: &Asked,
) -> Result<Option<(Touch, Hull)>, NotConvex> {
    let nearer = other.planes.iter();
    let nearer = nearer.map(|&(side, far)| (side, far - side.dot(way) * by));
    let Some(shared) = one.within(nearer, asked)? else {
        return Ok(None);
    };
    // Seen along the way, from both sides.
    let twice = shared.triangles().map(|[a, b, c]| {
        let across = (b - a).cross(c - a) / 2.0;
        across.dot(way).abs()
    });
    let area = twice.sum::<f64>() / 2.0;
    // Back by a half of what it was brought nearer: half way between the two faces.
    let centre = shared.measure().centre + way * (by / 2.0);
    let found = Touch {
        pieces: pair.map(|at| at as u32),
        area,
        centre: centre.to_array(),
        way: way.to_array(),
    };
    Ok((area > LEAST_AREA).then_some((found, shared)))
}

/// Two pieces of two parts that go deeper into each other than this, in metres, rest on nothing. A course laid in its
/// mortar, or a log on the floor it is sunk in, goes some millimetres in; what goes deeper is held there, as a beam in
/// a wall, and a fixing says it.
const SUNK: f64 = 0.025;
/// Deeper than a [`TOUCH`], they rest only where every way out that is more than [`ASIDE`] from the shallowest one is
/// as many times as deep: the shallowest is then no guess. A block sunk 20 mm in a course 250 mm wide has the next
/// way 12 times as deep; one sunk 5 mm over 8 mm of the edge of another has it less than twice as deep, and may be
/// beside it as well as on it.
const DEEPER: f64 = 3.0;
/// The cosine of 30 degrees: a way nearer to the shallowest one is the same way out, over a bevel or a slope.
const ASIDE: f64 = 0.866_025;
/// A rest narrower than this, in metres, is none where one of its two pieces rests by a wider one on the part of the
/// other, no further from it than this: it is then the strip that two pieces of that part go into each other by, which
/// the first of them keeps, so a lintel over such strips would stand on one at one end only. A thing as narrow that
/// rests by nothing else beside it keeps it.
const NARROW: f64 = 0.002;
/// Two pieces of two parts further apart than a [`TOUCH`] and up to this, in metres, nearly touch: a block laid a
/// millimetre or two too high, which rests on nothing.
const NEAR: f64 = 0.005;

/// Whether two pieces of two parts, whose shallowest way out of each other is `into` deep along `way`, one of
/// `ways`, rest on each other: see [`SUNK`].
fn rests_so(ways: &[(f64, DVec3)], (into, way): (f64, DVec3)) -> bool {
    if into <= TOUCH {
        return true;
    }
    let mut aside = ways.iter().filter(|(_, it)| it.dot(way) < ASIDE);
    // A course laid 25 mm in is not left out by a rounding.
    in_steps(into) <= in_steps(SUNK) && aside.all(|&(deeper, _)| deeper >= DEEPER * into)
}

/// A piece of a part, to find what it rests on in the other parts.
pub struct Resting<'a> {
    /// In the space of its part.
    pub envelope: &'a Surface,
    /// From the space of its part to the one that all of them share. In 64 bits: an envelope far from the origin of
    /// that space keeps its millimetre.
    pub into: DMat4,
    pub part: u32,
    /// Two pieces of one group are not looked at together: those of one part are in its contacts, and those of a
    /// model that is placed are in what it rests on itself.
    pub group: u32,
}

/// What the pieces of two groups share where they touch.
pub struct Rested {
    /// By their places in `pieces`, the lower first, in that order.
    pub touches: Vec<Touch>,
    /// For each two parts whose pieces go too deep into each other to rest, the lower first, how deep the deepest
    /// two of them go, in metres: see [`SUNK`].
    pub sunk: BTreeMap<[u32; 2], f64>,
    /// For each two parts whose pieces nearly touch, and that neither rest on each other nor are sunk, the lower first,
    /// how far apart the nearest two of them are, in metres: see [`NEAR`]. Empty unless it was asked for.
    pub nearly: BTreeMap<[u32; 2], f64>,
}

/// Why nothing is said of what rests on what.
#[derive(Debug, PartialEq)]
pub enum Unrested {
    Stopped,
    /// More looks than there were: the two parts whose pieces are the most often near each other, when some are.
    TooLong(Option<[u32; 2]>),
}

/// The looks that finding what rests on what may take, whatever the envelopes: a wall of courses takes far less.
const RESTING: u64 = 50_000_000;
/// And for each triangle of the envelopes: two pieces that touch are clipped by each other.
const RESTING_BY_TRIANGLE: u64 = 1_000;
/// At the most: as many as the pieces of several shapes of all the parts of an output may take.
const MOST_RESTING: u64 = 2_000_000_000;

/// What the pieces of two groups share where they touch, as across two shapes of one part. Two that go
/// into each other rest only as [`SUNK`] says: the shallowest way out of each other may be a guess, as along a beam
/// that is sunk in a wall. `nearly` asks for what [nearly touches](Rested::nearly) too: a build does not, and pays
/// nothing for it.
pub fn rests(
    pieces: &[Resting],
    nearly: bool,
    go_on: &dyn Fn() -> bool,
) -> Result<Rested, Unrested> {
    let triangles = pieces.iter().map(|it| it.envelope.triangles.len() as u64);
    let looks = triangles.sum::<u64>().saturating_mul(RESTING_BY_TRIANGLE);
    let asked = Asked::new(RESTING.saturating_add(looks).min(MOST_RESTING), go_on);
    let mut near: BTreeMap<[u32; 2], u64> = BTreeMap::new();
    let reach = if nearly { NEAR } else { TOUCH };
    let found = rests_of(pieces, reach, &asked, &mut near);
    found.map_err(|_| match asked.left() {
        Some(_) => Unrested::Stopped,
        // The first of those that are as often near, in the order of the parts.
        None => Unrested::TooLong(
            near.iter()
                .fold(
                    None,
                    |best: Option<(&[u32; 2], u64)>, (parts, &count)| match best {
                        Some((_, most)) if most >= count => best,
                        _ => Some((parts, count)),
                    },
                )
                .map(|(parts, _)| *parts),
        ),
    })
}

/// What stops a build, or what a command says, when the pieces of two parts take too long: [`Unrested::TooLong`],
/// with the names of those two parts when some are near.
pub fn too_many_at_one_place(names: Option<[&str; 2]>) -> String {
    let of = match names {
        Some([one, other]) => format!("of {} and {} ", quoted(one), quoted(other)),
        None => String::new(),
    };
    format!(
        "the pieces {of}are too many at one place to find what rests on what: put the parts apart, or give them \
         larger pieces"
    )
}

/// The same, with what nearly touches when `reach` is more than a [`TOUCH`]. `near` counts the pieces of each two
/// parts whose boxes are looked at and near.
fn rests_of(
    pieces: &[Resting],
    reach: f64,
    asked: &Asked,
    near: &mut BTreeMap<[u32; 2], u64>,
) -> Result<Rested, NotConvex> {
    let boxes = pieces.iter().map(|it| box_of(it.envelope, it.into));
    let boxes: Vec<[DVec3; 2]> = boxes.collect();
    // A street of houses, or a fence, is long one way: along any other, all its pieces would be near each other.
    let along = most_spread(&boxes);
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&one, &other| boxes[one][0][along].total_cmp(&boxes[other][0][along]));
    // Made once a piece is near another one: most of them are far from all the others.
    let mut hulls: Vec<Option<Hull>> = Vec::new();
    hulls.resize_with(pieces.len(), || None);
    let (mut touches, mut sunk, mut nearly) = (Vec::new(), BTreeMap::new(), BTreeMap::new());
    // Each two are touched as soon as they are found: a list of them could take more than the looks.
    for (at, &one) in order.iter().enumerate() {
        asked.goes_on()?;
        let [low, high] = boxes[one];
        for &other in &order[at + 1..] {
            asked.take(1)?;
            let [from, to] = boxes[other];
            if from[along] > high[along] + reach {
                break;
            }
            let gap = (from - high).max(low - to).max_element();
            if gap > reach || pieces[one].group == pieces[other].group {
                continue;
            }
            let pair = [one.min(other), one.max(other)];
            let mut parts = pair.map(|it| pieces[it].part);
            parts.sort_unstable();
            *near.entry(parts).or_default() += 1;
            for it in pair {
                if hulls[it].is_none() {
                    let piece = &pieces[it];
                    hulls[it] = Some(Hull::placed(piece.envelope, piece.into, asked)?);
                }
            }
            let [Some(first), Some(second)] = pair.map(|it| hulls[it].as_ref()) else {
                continue;
            };
            let ways = ways_out([first, second], asked)?;
            let Some((into, way)) = shallowest(&ways).filter(|&(into, _)| into >= -reach) else {
                continue;
            };
            if into < -TOUCH {
                // Brought together, they would share what a rest does: not two corners that pass each other.
                if touch(pair, [first, second], way, TOUCH - into, asked)?.is_some() {
                    let nearest = nearly.entry(parts).or_insert(-into);
                    *nearest = f64::min(*nearest, -into);
                }
                continue;
            }
            if !rests_so(&ways, (into, way)) {
                let deepest = sunk.entry(parts).or_insert(into);
                *deepest = f64::max(*deepest, into);
                continue;
            }
            if let Some((found, shared)) = touch(pair, [first, second], way, TOUCH, asked)? {
                let is_narrow = found.area < NARROW * shared.length(way, asked)?;
                touches.push((found, is_narrow, shared.ends()));
            }
        }
        // Those after it begin beyond where it does: it is never looked at again.
        hulls[one] = None;
    }
    let part_of = |piece: u32| pieces[piece as usize].part;
    // Each piece with a part that it rests on by more than a strip: the box of what each such rest shares.
    let mut wide: BTreeMap<(u32, u32), Vec<[DVec3; 2]>> = BTreeMap::new();
    for (it, _, ends) in touches.iter().filter(|(_, is_narrow, _)| !is_narrow) {
        let [one, other] = it.pieces;
        wide.entry((one, part_of(other))).or_default().push(*ends);
        wide.entry((other, part_of(one))).or_default().push(*ends);
    }
    // The strip lies along the wide rest that makes it one: a plate on its edge far from a crate of its part, on
    // the slab that carries both, is no strip.
    let is_beside = |[one, other]: [u32; 2], [low, high]: [DVec3; 2]| -> Result<bool, NotConvex> {
        for wider in [(one, part_of(other)), (other, part_of(one))] {
            for &[from, to] in wide.get(&wider).into_iter().flatten() {
                asked.take(1)?;
                if (from - high).max(low - to).max_element() <= NARROW {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    };
    let mut kept = Vec::new();
    for (it, is_narrow, ends) in touches {
        if !(is_narrow && is_beside(it.pieces, ends)?) {
            kept.push(it);
        }
    }
    let mut touches: Vec<Touch> = kept;
    touches.sort_by_key(|it| it.pieces);
    let rest_or_sink: BTreeSet<[u32; 2]> = touches
        .iter()
        .map(|it| {
            let mut parts = it.pieces.map(part_of);
            parts.sort_unstable();
            parts
        })
        .chain(sunk.keys().copied())
        .collect();
    nearly.retain(|parts, _| !rest_or_sink.contains(parts));
    Ok(Rested {
        touches,
        sunk,
        nearly,
    })
}

/// The lowest and the highest corner of the box around an envelope, once it is placed.
fn box_of(envelope: &Surface, into: DMat4) -> [DVec3; 2] {
    let around = [DVec3::INFINITY, DVec3::NEG_INFINITY];
    let corners = envelope.positions.iter();
    let corners = corners.map(|it| into.transform_point3(it.as_dvec3()));
    corners.fold(around, |[low, high], it| [low.min(it), high.max(it)])
}

/// The axis along which the middles of some boxes are the most spread, the first of those that are as spread.
fn most_spread(boxes: &[[DVec3; 2]]) -> usize {
    let middles = boxes.iter().map(|&[low, high]| (low + high) / 2.0);
    let mean = middles.clone().sum::<DVec3>() / boxes.len().max(1) as f64;
    let spread = middles.map(|it| (it - mean) * (it - mean)).sum::<DVec3>();
    let wider = |best: usize, axis: usize| match spread[axis] > spread[best] {
        true => axis,
        false => best,
    };
    (1..3).fold(0, wider)
}

/// The touches between the same two pieces, as one. Its way is that of the largest: those of a piece that is
/// around another one would sum up to nothing.
fn as_one(same: &[Touch]) -> Touch {
    let area: f64 = same.iter().map(|it| it.area).sum();
    let centres = same.iter().map(|it| DVec3::from_array(it.centre) * it.area);
    let largest = same.iter().fold(
        &same[0],
        |best, it| {
            if it.area > best.area { it } else { best }
        },
    );
    Touch {
        pieces: largest.pieces,
        area,
        centre: (centres.sum::<DVec3>() / area).to_array(),
        way: largest.way,
    }
}

/// The piece that each one goes with: a small shape with what it touches the most. None for the others.
fn carriers(
    loose: &[Loose],
    touches: &[Touch],
    asked: &Asked,
) -> Result<Vec<Option<u32>>, NotConvex> {
    let volumes: Vec<f64> = loose.iter().map(|it| it.volume).collect();
    let are_small = loose.iter();
    let are_small = are_small.map(|it| it.is_whole && is_small(it.volume, &volumes));
    let are_small: Vec<bool> = are_small.collect();
    let mut carriers = vec![None; loose.len()];
    for (rank, carrier) in (0_u32..).zip(&mut carriers) {
        if !are_small[rank as usize] {
            continue;
        }
        asked.take(touches.len())?;
        let mut most = 0.0;
        for touch in touches {
            let to = match touch.pieces {
                [one, other] if one == rank => other,
                [one, other] if other == rank => one,
                _ => continue,
            };
            if touch.area > most && !are_small[to as usize] {
                most = touch.area;
                *carrier = Some(to);
            }
        }
    }
    Ok(carriers)
}

/// What is one piece so far.
struct Body {
    /// The ranks of what it holds, in their order.
    holds: Vec<u32>,
    /// Before it is cut.
    envelope: Surface,
    hull: Hull,
    centre: DVec3,
}

/// Cuts the bodies that go into each other. Gives what is left of those that are cut. Two that no cut parts
/// are joined in `one`.
fn cut_apart(
    bodies: &[Body],
    one: &mut [u32],
    asked: &Asked,
) -> Result<Vec<Option<Hull>>, NotConvex> {
    let mut cuts: Vec<Option<Hull>> = vec![None; bodies.len()];
    let all = bodies.iter().map(|body| (&body.hull, None));
    // A cut only takes away: two that are parted stay so, and each pair is looked at once.
    for pair in near(all, 0.0, asked)? {
        asked.goes_on()?;
        let [first, second] = pair.map(|at| last_of(one, at as u32));
        let now = pair.map(|at| cuts[at].as_ref().unwrap_or(&bodies[at].hull));
        if first == second || !go_in(now, PARTED, asked)? {
            continue;
        }
        match least_cut(now, pair.map(|at| &bodies[at]), asked)? {
            Some((which, left)) => cuts[pair[which]] = Some(left),
            None => join(one, pair),
        }
    }
    Ok(cuts)
}

/// The shallowest cut that parts two hulls, by a face of one of them, and that leaves enough of the other one, in no
/// more corners than an engine takes: which of the two it cuts, and what is left of it. `hulls` are what is left so
/// far of `bodies`.
fn least_cut(
    hulls: [&Hull; 2],
    bodies: [&Body; 2],
    asked: &Asked,
) -> Result<Option<(usize, Hull)>, NotConvex> {
    let wholes = bodies.map(|body| body.hull.measure().volume);
    let mut found = Vec::new();
    for (own, cut) in [(0, 1), (1, 0)] {
        asked.take(hulls[own].planes.len() * hulls[cut].corners.len())?;
        for &(way, far) in &hulls[own].planes {
            let into = far - hulls[cut].least(way);
            found.push((in_steps(into), cut, way, far));
        }
    }
    // Those that are as deep stay in their order.
    found.sort_by_key(|&(into, ..)| into);
    for (_, cut, way, far) in found {
        // To copy it, then to measure what is left.
        asked.take(2 * hulls[cut].weight())?;
        let Some(left) = hulls[cut].clone().behind(-way, -far, asked)? else {
            continue;
        };
        if left.measure().volume < KEPT * wholes[cut] {
            continue;
        }
        // Many of them may be on the sides of its faces: its envelope tells.
        if left.corners.len() > MOST_CORNERS {
            match around(left.corners.iter().copied(), bodies[cut].centre, asked) {
                Ok(_) => {}
                Err(NotConvex::Stopped) => return Err(NotConvex::Stopped),
                Err(_) => continue,
            }
        }
        return Ok(Some((cut, left)));
    }
    Ok(None)
}

/// A depth in tenths of a thousandth of a millimetre, so that two that differ by a rounding are as deep.
fn in_steps(into: f64) -> i64 {
    (into * 1e7).round() as i64
}

/// Whether two hulls are in each other by more than `most`. It misses none: two are told to be apart where they
/// share nothing, or where one has no more than that to go to be out of a face of the other one. Two that
/// cross by their edges alone, by less than that, are told to be in each other.
fn go_in([one, other]: [&Hull; 2], most: f64, asked: &Asked) -> Result<bool, NotConvex> {
    for (own, beyond) in [(one, other), (other, one)] {
        for &(way, far) in &own.planes {
            asked.take(beyond.corners.len())?;
            if far - beyond.least(way) <= most {
                return Ok(false);
            }
        }
    }
    let shared = one.within(other.planes.iter().copied(), asked)?;
    Ok(shared.is_some())
}

fn join(one: &mut [u32], pair: [usize; 2]) {
    let [first, second] = pair.map(|at| last_of(one, at as u32));
    one[first.max(second) as usize] = first.min(second);
}

/// Whether nothing was joined.
fn are_apart(one: &[u32]) -> bool {
    (0_u32..).zip(one).all(|(at, &it)| at == it)
}

/// The envelopes of the bodies, once they are cut. That of one that is not is as it was given, to the last bit.
fn envelopes_of(
    bodies: &[Body],
    cuts: &[Option<Hull>],
    asked: &Asked,
) -> Result<Vec<Surface>, NoEnvelope> {
    let envelopes = bodies.iter().zip(cuts).map(|(body, cut)| match cut {
        Some(left) => {
            let made = around(left.corners.iter().copied(), body.centre, asked);
            made.map_err(|why| NoEnvelope {
                why,
                holds: body.holds.clone(),
            })
        }
        None => Ok(body.envelope.clone()),
    });
    envelopes.collect()
}

/// The bodies, with those that are one in `one` made one.
fn joined(
    bodies: Vec<Body>,
    one: &[u32],
    loose: &[Loose],
    carriers: &[Option<u32>],
    asked: &Asked,
) -> Result<Vec<Body>, NoEnvelope> {
    let mut groups: BTreeMap<u32, Vec<Body>> = BTreeMap::new();
    for (at, body) in (0_u32..).zip(bodies) {
        groups.entry(last_of(one, at)).or_default().push(body);
    }
    let groups = groups.into_values();
    groups
        .map(|group| one_body(group, loose, carriers, asked))
        .collect()
}

/// Some bodies as one. What they were cut to is not looked at.
fn one_body(
    group: Vec<Body>,
    loose: &[Loose],
    carriers: &[Option<u32>],
    asked: &Asked,
) -> Result<Body, NoEnvelope> {
    let group = match <[Body; 1]>::try_from(group) {
        Ok([alone]) => return Ok(alone),
        Err(group) => group,
    };
    let mut holds: Vec<u32> = group.into_iter().flat_map(|body| body.holds).collect();
    holds.sort_unstable();
    // What is carried adds nothing.
    let own = holds.iter().map(|&it| it as usize);
    let own = own.filter(|&it| carriers[it].is_none());
    let own: Vec<&Loose> = own.map(|it| &loose[it]).collect();
    let volume: f64 = own.iter().map(|it| it.volume).sum();
    let centres = own
        .iter()
        .map(|it| DVec3::from_array(it.centre) * it.volume);
    let centre = centres.sum::<DVec3>() / volume;
    let places = own.iter().flat_map(|it| &it.envelope.positions);
    let envelope = match around(places.map(|it| it.as_dvec3()), centre, asked) {
        Ok(envelope) => envelope,
        Err(why) => return Err(NoEnvelope { why, holds }),
    };
    Ok(Body {
        holds,
        hull: Hull::counted(&envelope, asked)?,
        envelope,
        centre,
    })
}

/// The envelope around some places. It is found from the centre of what it holds, as that of a piece.
fn around(
    places: impl Iterator<Item = DVec3>,
    centre: DVec3,
    asked: &Asked,
) -> Result<Surface, NotConvex> {
    let positions: Vec<Vec3> = places.map(|it| (it - centre).as_vec3()).collect();
    // Its corners are looked at two by two unless there are far too many.
    let corners = positions.len().min(2 * MOST_CORNERS);
    asked.take(positions.len() * corners)?;
    asked.take(BY_TWO_CORNERS * corners * corners)?;
    let points = model::Mesh {
        name: String::new(),
        surfaces: vec![Surface {
            positions,
            ..Surface::default()
        }],
    };
    let form = convex(&points, asked.go_on)?;
    let mut envelope = form.surfaces.into_iter().next().unwrap_or_default();
    for position in &mut envelope.positions {
        *position = rounded(centre + position.as_dvec3());
    }
    Ok(envelope)
}

/// The pairs whose boxes are `by` from each other or nearer, but those of one shape where it is said, in the order of
/// their ranks. The boxes are sorted along X: most of those that are far are never looked at.
fn near<'a>(
    hulls: impl Iterator<Item = (&'a Hull, Option<u32>)>,
    by: f64,
    asked: &Asked,
) -> Result<Vec<[usize; 2]>, NotConvex> {
    let boxes: Vec<([DVec3; 2], Option<u32>)> =
        hulls.map(|(hull, shape)| (hull.ends(), shape)).collect();
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    let start = |at: usize| boxes[at].0[0].x;
    order.sort_by(|&one, &other| start(one).total_cmp(&start(other)));
    let mut pairs = Vec::new();
    for (at, &one) in order.iter().enumerate() {
        asked.goes_on()?;
        let ([low, high], shape) = boxes[one];
        for &other in &order[at + 1..] {
            asked.take(1)?;
            let ([from, to], its_shape) = boxes[other];
            if from.x > high.x + by {
                break;
            }
            let gap = (from - high).max(low - to).max_element();
            let is_one_shape = shape.is_some() && shape == its_shape;
            if gap <= by && !is_one_shape {
                pairs.push([one.min(other), one.max(other)]);
            }
        }
    }
    pairs.sort_unstable();
    Ok(pairs)
}

/// A convex form that can be cut.
#[derive(Clone)]
struct Hull {
    corners: Vec<DVec3>,
    /// Flat and convex, anticlockwise from outside. Two may be in one plane.
    faces: Vec<Vec<DVec3>>,
    /// Those of its faces, looking out. One that a cut left nothing of stays: all is behind it still.
    planes: Vec<Plane>,
}

impl Hull {
    /// Its planes have the ways of its triangles, and are as far as its farthest corner that way. A triangle
    /// that is thin has another way than its face, and a plane through it may cut the others.
    fn new(envelope: &Surface) -> Self {
        let places = envelope.positions.iter().map(|it| it.as_dvec3());
        Self::of(places.collect(), &envelope.triangles)
    }

    /// The same, with its corners at these places.
    fn of(places: Vec<DVec3>, triangles: &[[u32; 3]]) -> Self {
        let place = |at: u32| places[at as usize];
        let faces: Vec<Vec<DVec3>> = triangles.iter().map(|it| it.map(place).to_vec()).collect();
        // A corner is there once for each of its faces.
        let mut corners = places;
        corners.sort_by(|a, b| {
            let along = |axis: usize| a[axis].total_cmp(&b[axis]);
            along(0).then(along(1)).then(along(2))
        });
        corners.dedup();
        let mut planes: Vec<Plane> = Vec::new();
        for face in &faces {
            let across = (face[1] - face[0]).cross(face[2] - face[0]);
            let Some(way) = across.try_normalize() else {
                continue;
            };
            if planes.iter().all(|(it, _)| it.distance(way) > ONE_WAY) {
                planes.push((way, farthest(&corners, way)));
            }
        }
        Self {
            corners,
            faces,
            planes,
        }
    }

    /// The same, with the looks that it takes: each triangle against the planes that are known.
    fn counted(envelope: &Surface, asked: &Asked) -> Result<Self, NotConvex> {
        let made = Self::new(envelope);
        asked.take(made.planes.len() * (made.faces.len() + made.corners.len()))?;
        Ok(made)
    }

    /// The same, placed: see [`Resting::into`].
    fn placed(envelope: &Surface, into: DMat4, asked: &Asked) -> Result<Self, NotConvex> {
        let places = envelope.positions.iter();
        let places = places.map(|it| into.transform_point3(it.as_dvec3()));
        let made = Self::of(places.collect(), &envelope.triangles);
        asked.take(made.planes.len() * (made.faces.len() + made.corners.len()))?;
        Ok(made)
    }

    /// The corners of all that it has, those of its faces each time.
    fn weight(&self) -> usize {
        self.corners.len() + self.faces.iter().map(Vec::len).sum::<usize>()
    }

    /// The lowest and the highest corner of its box.
    fn ends(&self) -> [DVec3; 2] {
        let around = [DVec3::INFINITY, DVec3::NEG_INFINITY];
        let corners = self.corners.iter();
        corners.fold(around, |[low, high], &it| [low.min(it), high.max(it)])
    }

    /// The farthest two of its corners are apart, seen along a way of length 1.
    fn length(&self, way: DVec3, asked: &Asked) -> Result<f64, NotConvex> {
        asked.take(self.corners.len() * self.corners.len())?;
        let seen = self.corners.iter().map(|&it| it - way * it.dot(way));
        let seen: Vec<DVec3> = seen.collect();
        let apart = seen
            .iter()
            .flat_map(|&one| seen.iter().map(move |&it| one.distance(it)));
        Ok(apart.fold(0.0, f64::max))
    }

    /// How far its nearest corner is along a way.
    fn least(&self, way: DVec3) -> f64 {
        let far = self.corners.iter().map(|it| it.dot(way));
        far.fold(f64::INFINITY, f64::min)
    }

    fn triangles(&self) -> impl Iterator<Item = [DVec3; 3]> + '_ {
        self.faces
            .iter()
            .flat_map(|face| (2..face.len()).map(move |at| [face[0], face[at - 1], face[at]]))
    }

    fn measure(&self) -> Measure {
        measure(self.triangles())
    }

    /// What is behind all these planes. None when nothing is.
    fn within(
        &self,
        planes: impl IntoIterator<Item = Plane>,
        asked: &Asked,
    ) -> Result<Option<Self>, NotConvex> {
        asked.take(self.weight())?;
        let mut left = self.clone();
        for (way, far) in planes {
            match left.behind(way, far, asked)? {
                Some(behind) => left = behind,
                None => return Ok(None),
            }
        }
        Ok(Some(left))
    }

    /// What is behind a plane, closed there. None when nothing is.
    fn behind(mut self, way: DVec3, far: f64, asked: &Asked) -> Result<Option<Self>, NotConvex> {
        asked.take(2 * self.corners.len())?;
        let off = |place: DVec3| place.dot(way) - far;
        if self.corners.iter().all(|&it| off(it) <= ON_PLANE) {
            return Ok(Some(self));
        }
        if self.corners.iter().all(|&it| off(it) >= -ON_PLANE) {
            return Ok(None);
        }
        asked.take(self.weight())?;
        // The corners of the new face, each found by all the faces that meet there.
        let mut rim: Vec<DVec3> = Vec::new();
        let mut faces = Vec::with_capacity(self.faces.len() + 1);
        for face in &self.faces {
            let mut left = Vec::with_capacity(face.len() + 1);
            for (at, &from) in face.iter().enumerate() {
                let to = face[(at + 1) % face.len()];
                let (here, there) = (off(from), off(to));
                if here <= ON_PLANE {
                    left.push(from);
                }
                if here.min(there) < -ON_PLANE && here.max(there) > ON_PLANE {
                    left.push(from.lerp(to, here / (here - there)));
                }
            }
            if left.len() > 2 {
                let on = left.iter().copied();
                rim.extend(on.filter(|&it| off(it).abs() <= 2.0 * ON_PLANE));
                faces.push(left);
            }
        }
        let middle = rim.iter().copied().sum::<DVec3>() / rim.len() as f64;
        let right = way.any_orthonormal_vector();
        let up = way.cross(right);
        let turn = |place: DVec3| {
            let out = place - middle;
            libm::atan2(out.dot(up), out.dot(right))
        };
        rim.sort_by(|&one, &other| turn(one).total_cmp(&turn(other)));
        rim.dedup_by(|one, other| one.distance(*other) <= 10.0 * ON_PLANE);
        self.corners.retain(|&it| off(it) < -ON_PLANE);
        self.corners.extend(&rim);
        if rim.len() > 2 {
            faces.push(rim);
        }
        self.faces = faces;
        self.planes.push((way, far));
        Ok(Some(self))
    }
}

/// How far the farthest of some corners is along a way.
fn farthest(corners: &[DVec3], way: DVec3) -> f64 {
    let far = corners.iter().map(|it| it.dot(way));
    far.fold(f64::NEG_INFINITY, f64::max)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use sha2::{Digest, Sha256};

    use super::super::several::BrokenPart;
    use super::super::{Form, Piece, Pieces, seed_of};
    use super::*;
    use crate::solids::{Axis, Budget, Detail, Solid, cuboid, extruded, turned};

    /// More than any shape of these tests: each stays whole.
    const WHOLE: f64 = 10.0;

    /// Whatever it takes.
    fn endless(go_on: &dyn Fn() -> bool) -> Asked<'_> {
        Asked::new(u64::MAX, go_on)
    }

    /// The shapes of a part, each broken alone.
    struct Alone(Vec<(u32, bool, Piece)>);

    impl Alone {
        fn new(shapes: &[Solid], pieces: impl Into<Pieces>, seed: u64) -> Self {
            let pieces = pieces.into();
            let mut all = Vec::new();
            for (rank, shape) in (0_u32..).zip(shapes) {
                let seed = seed + u64::from(rank);
                let broken = shape.broken(pieces, seed, 1, &mut Budget::default());
                let its = broken.expect("a closed shape").pieces;
                let is_whole = its.len() == 1;
                all.extend(its.into_iter().map(|piece| (rank, is_whole, piece)));
            }
            Self(all)
        }

        fn loose(&self) -> Vec<Loose<'_>> {
            let all = self.0.iter();
            all.map(|(shape, is_whole, piece)| Loose {
                shape: *shape,
                is_whole: *is_whole,
                envelope: &piece.envelope,
                volume: piece.volume,
                centre: piece.centre,
            })
            .collect()
        }

        /// Settles them, looks at what is asked of any part, and prints what is compared with the prototype.
        #[track_caller]
        fn settled(&self, what: &str) -> Settled {
            let loose = self.loose();
            let made = settle(&loose, &endless(&|| true)).expect("envelopes that an engine takes");
            assert_is_settled(&loose, &made, what);
            let area: f64 = made.touches.iter().map(|touch| touch.area).sum();
            eprintln!(
                "{what}: {} pieces, then {}, {} touches of {area:.5} m2",
                loose.len(),
                made.pieces.len(),
                made.touches.len()
            );
            made
        }
    }

    fn volume(envelope: &Surface) -> f64 {
        Hull::new(envelope).measure().volume
    }

    fn ends(envelope: &Surface) -> [DVec3; 2] {
        Hull::new(envelope).ends()
    }

    /// How far one has to go to be out of the other: over the faces of both, and each edge of one by each of the
    /// other. It shares nothing with [`go_in`], which a thin triangle that leans deceives.
    fn depth(one: &Hull, other: &Hull) -> f64 {
        let edges = |hull: &Hull| -> Vec<DVec3> {
            let triangles = hull.triangles();
            triangles
                .flat_map(|[a, b, c]| [b - a, c - b, a - c])
                .collect()
        };
        let (own, its) = (edges(one), edges(other));
        let crossed = own
            .iter()
            .flat_map(|a| its.iter().map(move |b| a.cross(*b)));
        let faces = [one, other].into_iter().flat_map(Hull::triangles);
        let faces = faces.map(|[a, b, c]| (b - a).cross(c - a));
        let ways = faces.chain(crossed).filter_map(DVec3::try_normalize);
        let into =
            |one: &Hull, other: &Hull, way: DVec3| farthest(&one.corners, way) - other.least(way);
        let depths = ways.map(|way| into(one, other, way).min(into(other, one, way)));
        depths.fold(f64::INFINITY, f64::min)
    }

    /// Each loose piece is in one piece, in order, and no envelope is in another one. All the pairs are looked
    /// at, and not only those that are near.
    #[track_caller]
    fn assert_is_settled(loose: &[Loose], made: &Settled, what: &str) {
        let mut all: Vec<u32> = made.pieces.concat();
        all.sort_unstable();
        assert!(all.into_iter().eq(0..loose.len() as u32), "{what}");
        assert!(made.pieces.iter().all(|it| it.is_sorted()), "{what}");
        assert!(made.pieces.is_sorted_by_key(|it| it[0]), "{what}");
        assert_eq!(made.envelopes.len(), made.pieces.len(), "{what}");
        let hulls: Vec<Hull> = made.envelopes.iter().map(Hull::new).collect();
        for (at, one) in hulls.iter().enumerate() {
            for (other, beyond) in hulls.iter().enumerate().skip(at + 1) {
                let is_in = go_in([one, beyond], MOST, &endless(&|| true));
                let is_in = is_in.expect("nobody stopped it") && depth(one, beyond) > MOST;
                assert!(!is_in, "{what}: {at} and {other}");
            }
        }
        for touch in &made.touches {
            let [one, other] = touch.pieces;
            assert!(one < other && other < made.pieces.len() as u32, "{what}");
            let way = DVec3::from_array(touch.way);
            assert!((way.length() - 1.0).abs() < 1e-9, "{what}: {way}");
            assert!(touch.area > 0.0, "{what}");
        }
        let pairs = made.touches.iter().map(|touch| touch.pieces);
        assert!(pairs.is_sorted_by(|one, other| one < other), "{what}");
    }

    /// What each piece has kept of its envelope. None of `loose` may be carried.
    fn kept(loose: &[Loose], made: &Settled) -> Vec<f64> {
        let pieces = made.pieces.iter().zip(&made.envelopes);
        let kept = pieces.map(|(piece, envelope)| {
            let own = piece.iter().map(|&it| loose[it as usize].envelope);
            let places = own.flat_map(|it| &it.positions).map(|it| it.as_dvec3());
            let centre = DVec3::from_array(loose[piece[0] as usize].centre);
            let whole = around(places, centre, &endless(&|| true)).expect("an envelope");
            volume(envelope) / volume(&whole)
        });
        kept.collect()
    }

    fn block(size: [f64; 3], at: [f64; 3]) -> Solid {
        let made = cuboid(size, 0.0, Detail::Light, &mut Budget::default());
        made.and_then(|it| it.moved(at)).expect("a box")
    }

    /// Around Y, by its middle.
    fn rod(radius: f64, height: f64, sides: u32, at: [f64; 3]) -> Solid {
        let line = [-0.5, 0.5].map(|end| [radius, end * height, 0.0]);
        let sides = Some(f64::from(sides));
        let made = turned(&line, sides, Detail::Light, &mut Budget::default());
        made.and_then(|it| it.moved(at)).expect("a rod")
    }

    /// Boxes of 0.1 to 0.5 m a side, by chance, in a room of so many metres that begins so far along each axis.
    fn boxes(seed: u64, count: usize, room: f64, from: f64) -> Vec<Solid> {
        let one = |rank: usize| {
            let share = |what: &str| {
                let whole = seed_of(seed, &format!("{rank} {what}"));
                whole as f64 / (1_u64 << 53) as f64
            };
            let size = ["width", "height", "depth"].map(|it| 0.1 + 0.4 * share(it));
            let at = ["x", "y", "z"].map(|it| from + room * share(it));
            let axis = [Axis::X, Axis::Y, Axis::Z][rank % 3];
            let turned = block(size, [0.0; 3]).turned(axis, 180.0 * share("turn"));
            turned.and_then(|it| it.moved(at)).expect("a box")
        };
        (0..count).map(one).collect()
    }

    fn splinters(size: f64) -> Pieces {
        let into = Some(Form::Splinters);
        Pieces { size, into }
    }

    /// Four posts, twelve planks around them and three below, each sunk by 2 mm in the posts.
    fn crate_of_boards() -> Vec<Solid> {
        let mut boards = Vec::new();
        for x in [-0.28, 0.28] {
            for z in [-0.18, 0.18] {
                boards.push(block([0.04, 0.4, 0.04], [x, 0.2, z]));
            }
        }
        for y in [0.06, 0.2, 0.34] {
            for z in [-0.207, 0.207] {
                boards.push(block([0.6, 0.1, 0.018], [0.0, y, z]));
            }
            for x in [-0.307, 0.307] {
                boards.push(block([0.018, 0.1, 0.396], [x, y, 0.0]));
            }
        }
        for z in [-0.1, 0.0, 0.1] {
            boards.push(block([0.6, 0.018, 0.095], [0.0, 0.029, z]));
        }
        boards
    }

    /// A ring, a hub, and eight spokes that go 10 mm in both.
    fn wheel() -> Vec<Solid> {
        let circle = |radius: f64| -> Vec<[f64; 3]> {
            let angles = (0..32).map(|side| f64::from(side) * std::f64::consts::TAU / 32.0);
            angles
                .map(|it| [radius * libm::cos(it), -0.03, radius * libm::sin(it)])
                .collect()
        };
        let budget = &mut Budget::default();
        let rim = extruded(
            &circle(0.4),
            &[circle(0.34)],
            0.06,
            0.0,
            Detail::Light,
            budget,
        );
        let mut shapes = vec![rim.expect("a ring"), rod(0.06, 0.1, 16, [0.0; 3])];
        for spoke in 0..8 {
            let turn = 45.0 * (f64::from(spoke) + 0.5);
            let spoke = block([0.3, 0.024, 0.024], [0.2, 0.0, 0.0]).turned(Axis::Y, turn);
            shapes.push(spoke.expect("a spoke"));
        }
        shapes
    }

    /// A beam, two plates that it goes through, and a foot of 5 mm.
    fn beam() -> Vec<Solid> {
        vec![
            block([0.1, 1.5, 0.1], [0.0, 0.75, 0.0]),
            block([0.3, 0.012, 0.3], [0.0, 0.45, 0.0]),
            block([0.3, 0.012, 0.3], [0.0, 1.1, 0.0]),
            block([0.3, 0.005, 0.3], [0.0, -0.0025, 0.0]),
        ]
    }

    #[test]
    fn a_crate_breaks_board_by_board() {
        for seed in 1..4 {
            let alone = Alone::new(&crate_of_boards(), splinters(0.05), seed);
            let made = alone.settled("a crate");
            assert!(made.pieces.iter().all(|piece| piece.len() == 1));
            // More than the boards, and each board is held by others.
            assert!(made.pieces.len() > 19, "{}", made.pieces.len());
            let mut held: Vec<u32> = made.touches.iter().flat_map(|it| it.pieces).collect();
            held.sort_unstable();
            held.dedup();
            assert!(held.len() >= 19, "{}", held.len());
        }
    }

    #[test]
    fn no_envelope_is_in_another_one() {
        for seed in 1..4 {
            for (what, shapes, size) in [
                ("a crate in lumps", crate_of_boards(), 0.15),
                ("a wheel", wheel(), 0.12),
                ("a wheel in small pieces", wheel(), 0.06),
                ("a beam", beam(), 0.3),
                ("a beam in small pieces", beam(), 0.1),
            ] {
                Alone::new(&shapes, size, seed).settled(what);
            }
        }
    }

    #[test]
    fn boards_across_each_other_stay_apart_when_they_are_turned() {
        for [x, y, z] in [
            [40.0, 40.0, 40.0],
            [30.0, 40.0, 15.0],
            [20.0, 30.0, 40.0],
            [15.0, 65.0, 0.0],
        ] {
            for (long, wide) in [(2.0, 0.04), (2.4, 0.02)] {
                let place = |rank: u32| (f64::from(rank) - 2.5) * long / 6.0;
                let along = (0..6).map(|rank| block([long, 0.05, wide], [0.0, 0.0, place(rank)]));
                let across =
                    (0..6).map(|rank| block([wide, 0.03, long], [place(rank), 0.038, 0.0]));
                let boards = along.chain(across).map(|board| {
                    let turned = board.turned(Axis::X, x);
                    let turned = turned.and_then(|it| it.turned(Axis::Y, y));
                    let turned = turned.and_then(|it| it.turned(Axis::Z, z));
                    let moved = turned.and_then(|it| it.moved([1.0, 2.0, -1.5]));
                    moved.expect("a board")
                });
                let boards: Vec<Solid> = boards.collect();
                let made = Alone::new(&boards, WHOLE, 1).settled("boards across each other");
                assert_eq!(made.pieces.len(), 12, "{x} {y} {z}, {long}");
            }
        }
    }

    /// There, the places that are written are 0.015 mm apart, and what was parted before may not be.
    #[test]
    fn what_is_far_from_the_origin_is_parted_as_it_is_written() {
        for seed in 0..8 {
            let shapes = boxes(seed, 40, 1.5, 200.0);
            Alone::new(&shapes, WHOLE, seed).settled("boxes 200 m away");
        }
    }

    #[test]
    fn a_hundred_boxes_are_settled_in_any_order() {
        for seed in 0..10 {
            let mut alone = Alone::new(&boxes(seed, 100, 3.0, 0.0), WHOLE, seed);
            for what in ["boxes", "the same boxes, the last first"] {
                let made = alone.settled(what);
                assert!(made.pieces.len() < 100, "none goes far into another one");
                let kept = kept(&alone.loose(), &made);
                assert!(kept.iter().all(|&it| it > KEPT - 0.001), "{kept:?}");
                assert!(kept.iter().any(|&it| it < 0.99), "none is cut");
                alone.0.reverse();
            }
        }
    }

    #[test]
    fn the_shallowest_cut_is_taken() {
        // Sunk by 2 mm: the second one gives way, as the cuts of both are as deep.
        let shapes = [
            block([1.0; 3], [0.5; 3]),
            block([1.0; 3], [1.498, 0.5, 0.5]),
        ];
        let alone = Alone::new(&shapes, WHOLE, 1);
        let made = alone.settled("two boxes, 2 mm in each other");
        assert_eq!(made.pieces, [[0], [1]]);
        assert_eq!(made.envelopes[0], alone.0[0].2.envelope);
        let [low, high] = ends(&made.envelopes[1]);
        assert!(low.distance(DVec3::new(1.0, 0.0, 0.0)) < MOST, "{low}");
        assert!(high.distance(DVec3::new(1.998, 1.0, 1.0)) < MOST, "{high}");
        // They touch over the whole of it, half way in.
        let [touch] = &made.touches[..] else {
            panic!("{} touches", made.touches.len());
        };
        assert!((touch.area - 1.0).abs() < 0.01, "{}", touch.area);
        let centre = DVec3::from_array(touch.centre);
        assert!(centre.distance(DVec3::new(0.999, 0.5, 0.5)) < 1e-4);
        assert!(DVec3::from_array(touch.way).distance(DVec3::X) < 1e-4);
    }

    #[test]
    fn a_corner_in_a_corner_is_cut_the_shallowest_way() {
        // 10 mm along one axis, 2 along another one, and half of it along the last.
        for deep in 0..3 {
            for shallow in (0..3).filter(|&it| it != deep) {
                let mut at = [0.05; 3];
                (at[deep], at[shallow]) = (0.09, 0.098);
                let shapes = [block([0.1; 3], [0.0; 3]), block([0.1; 3], at)];
                let alone = Alone::new(&shapes, WHOLE, 1);
                let made = alone.settled("a corner in a corner");
                let kept = kept(&alone.loose(), &made);
                assert_eq!(kept.len(), 2);
                assert!(kept.iter().all(|&it| it > 0.97), "{at:?}: {kept:?}");
            }
        }
    }

    /// 5 mm thick, 10 of its 100 mm in a wall.
    #[test]
    fn a_thin_plate_in_a_wall_is_shorter() {
        let shapes = [
            block([1.0, 1.0, 0.1], [0.0; 3]),
            block([0.005, 0.5, 0.1], [0.0, 0.0, 0.09]),
        ];
        let alone = Alone::new(&shapes, 0.1, 1);
        let made = alone.settled("a plate of 5 mm in a wall");
        assert_eq!(made.pieces.len(), alone.0.len());
        // Those of the plate end where the wall begins, and none is thinner.
        for ((shape, ..), envelope) in alone.0.iter().zip(&made.envelopes) {
            let [low, high] = ends(envelope);
            if *shape == 1 {
                assert!(low.z > 0.05 - MOST, "{low}");
                assert!((high.x - low.x - 0.005).abs() < MOST, "{low} {high}");
            }
        }
        let kept = kept(&alone.loose(), &made);
        assert!(kept.iter().all(|&it| it > KEPT), "{kept:?}");
    }

    #[test]
    fn what_goes_through_another_shape_is_one_piece_with_it() {
        let shapes = &beam()[..2];
        let made = Alone::new(shapes, WHOLE, 1).settled("a beam through a plate");
        assert_eq!(made.pieces, [[0, 1]]);
        assert!(made.touches.is_empty());
        let [low, high] = ends(&made.envelopes[0]);
        assert!(low.distance(DVec3::new(-0.15, 0.0, -0.15)) < MOST, "{low}");
        assert!(high.distance(DVec3::new(0.15, 1.5, 0.15)) < MOST, "{high}");
    }

    #[test]
    fn what_a_piece_carries_does_not_widen_it() {
        // A pin that stands 4 mm out of the side of the plate.
        let mut shapes = beam()[..2].to_vec();
        shapes.push(block([0.04, 0.005, 0.005], [0.134, 0.45, 0.0]));
        let made = Alone::new(&shapes, WHOLE, 1).settled("a beam through a plate, and a pin");
        assert_eq!(made.pieces, [[0, 1, 2]]);
        let [_, high] = ends(&made.envelopes[0]);
        assert!(high.x < 0.15 + MOST, "{high}");
    }

    #[test]
    fn a_piece_keeps_four_fifths_of_its_envelope() {
        for seed in 1..4 {
            let alone = Alone::new(&wheel(), 0.12, seed);
            let made = alone.settled("a wheel");
            let kept = kept(&alone.loose(), &made);
            // The envelope is found to a few micrometres.
            assert!(kept.iter().all(|&it| it > KEPT - 0.001), "{kept:?}");
            assert!(kept.iter().any(|&it| it < 0.99), "none is cut: {kept:?}");
        }
    }

    #[test]
    fn a_bolt_goes_with_what_it_touches_the_most() {
        // Through the plate, and half of its end on the block, which is 14 mm below.
        let shapes = [
            rod(0.008, 0.04, 16, [0.0; 3]),
            block([0.3; 3], [0.15, -0.17, 0.0]),
            block([0.3, 0.012, 0.3], [0.0; 3]),
        ];
        let alone = Alone::new(&shapes, WHOLE, 1);
        let made = alone.settled("a bolt, a block and a plate");
        assert_eq!(made.pieces, [vec![0, 2], vec![1]]);
        // The bolt adds nothing.
        assert_eq!(made.envelopes[0], alone.0[2].2.envelope);
        // What it touches is touched by its piece.
        let [touch] = &made.touches[..] else {
            panic!("{} touches", made.touches.len());
        };
        assert_eq!(touch.pieces, [0, 1]);
        let half = 4.0 * 0.008 * 0.008 * libm::sin(std::f64::consts::TAU / 16.0);
        assert!((touch.area / half - 1.0).abs() < 0.02, "{}", touch.area);
        let way = DVec3::from_array(touch.way);
        assert!(way.distance(DVec3::NEG_Y) < 1e-4, "{way}");

        // The bolt after the block: the touch is given from the plate all the same.
        let [bolt, block, plate] = shapes;
        let made =
            Alone::new(&[plate, block, bolt], WHOLE, 1).settled("a plate, a block and a bolt");
        assert_eq!(made.pieces, [vec![0, 2], vec![1]]);
        assert_eq!(made.touches.len(), 1);
        let way = DVec3::from_array(made.touches[0].way);
        assert!(way.distance(DVec3::NEG_Y) < 1e-4, "{way}");
    }

    #[test]
    fn what_two_pieces_share_in_two_places_is_one_touch() {
        // The bolt is through the plate, and half a millimetre from the side of the block that the plate lies on.
        let plate = block([0.3, 0.012, 0.3], [0.0; 3]);
        let under = block([0.3; 3], [0.1585, -0.156, 0.0]);
        let bolt = rod(0.008, 0.04, 16, [0.0; 3]);
        let last = [plate.clone(), under.clone(), bolt.clone()];
        for (shapes, under, pieces) in [
            (last, 1, [vec![0, 2], vec![1]]),
            ([bolt, plate, under], 2, [vec![0, 1], vec![2]]),
        ] {
            let alone = Alone::new(&shapes, WHOLE, 1);
            let made = alone.settled("a plate on a block, and its bolt");
            assert_eq!(made.pieces, pieces);
            let [touch] = &made.touches[..] else {
                panic!("{} touches", made.touches.len());
            };
            let both = touches_of(&alone.loose(), &endless(&|| true)).expect("nobody stopped it");
            let both = both.iter().filter(|it| it.pieces.contains(&under));
            let both: Vec<(f64, DVec3)> = both
                .map(|it| (it.area, DVec3::from_array(it.centre)))
                .collect();
            assert_eq!(both.len(), 2);
            let area: f64 = both.iter().map(|(area, _)| area).sum();
            assert!((touch.area - area).abs() < 1e-9, "{}", touch.area);
            let sum: DVec3 = both.iter().map(|&(area, centre)| centre * area).sum();
            let centre = DVec3::from_array(touch.centre);
            assert!(centre.distance(sum / area) < 1e-9, "{centre}");
            assert!(both.iter().all(|(_, own)| own.distance(centre) > 1e-5));
            // That of the plate, which is the largest.
            let way = DVec3::from_array(touch.way);
            assert!(way.distance(DVec3::NEG_Y) < 1e-4, "{way}");
        }
    }

    #[test]
    fn bolts_that_touch_only_each_other_stay_two() {
        let shapes = [
            rod(0.008, 0.04, 16, [0.0; 3]),
            rod(0.008, 0.04, 16, [0.0, 0.04, 0.0]),
            block([0.3; 3], [1.0, 0.0, 0.0]),
        ];
        let made = Alone::new(&shapes, WHOLE, 1).settled("two bolts away from a block");
        assert_eq!(made.pieces, [[0], [1], [2]]);
    }

    /// Two plates, one on the other, and rows of eight bolts through both.
    fn bolted(count: u32) -> Vec<Solid> {
        let plate = |y: f64| block([0.3, 0.012, 0.3], [0.0, y, 0.0]);
        let bolt = |rank: u32| {
            let (x, z) = (f64::from(rank % 8), f64::from(rank / 8));
            rod(0.008, 0.05, 16, [0.034 * x - 0.119, 0.006, 0.06 * z - 0.12])
        };
        let plates = [plate(0.0), plate(0.012)];
        plates.into_iter().chain((0..count).map(bolt)).collect()
    }

    #[test]
    fn many_bolts_are_as_small_as_a_few() {
        for count in [4, 16, 40] {
            let made = Alone::new(&bolted(count), WHOLE, 1).settled("two plates and their bolts");
            assert_eq!(made.pieces.len(), 2, "{count}");
        }
    }

    #[test]
    fn what_touches_across_two_shapes_has_its_area() {
        let shapes = [
            block([0.8, 0.5, 0.5], [0.4, 0.25, 0.25]),
            block([0.8, 0.5, 0.5], [1.2, 0.25, 0.5]),
        ];
        let half = 0.125;
        let made = Alone::new(&shapes, WHOLE, 1).settled("two boxes, half a face");
        let [touch] = &made.touches[..] else {
            panic!("{} touches", made.touches.len());
        };
        assert!((touch.area / half - 1.0).abs() < 0.01, "{}", touch.area);
        let centre = DVec3::from_array(touch.centre);
        assert!(centre.distance(DVec3::new(0.8, 0.25, 0.375)) < 1e-4);
        assert!(DVec3::from_array(touch.way).distance(DVec3::X) < 1e-4);
        // The same in pieces, whose sides are aslant.
        for seed in 1..4 {
            let alone = Alone::new(&shapes, 0.25, seed);
            let made = alone.settled("two boxes in pieces");
            assert_eq!(made.pieces.len(), alone.0.len());
            let area: f64 = made.touches.iter().map(|touch| touch.area).sum();
            assert!((area / half - 1.0).abs() < 0.01, "{area}");
        }
    }

    #[test]
    fn shapes_that_do_not_touch_have_no_contact() {
        let slat = |rank: u32| block([1.4, 0.022, 0.06], [0.0, 0.0, 0.072 * f64::from(rank)]);
        let slats: Vec<Solid> = (0..6).map(slat).collect();
        let alone = Alone::new(&slats, splinters(0.05), 1);
        let made = alone.settled("slats 12 mm apart");
        assert!(made.touches.is_empty());
        let given = alone.0.iter().map(|(.., piece)| &piece.envelope);
        assert!(made.envelopes.iter().eq(given));
        // Up to a millimetre, they touch.
        for (gap, count) in [(0.0005, 1), (0.002, 0)] {
            let shapes = [
                block([1.0; 3], [0.0; 3]),
                block([1.0; 3], [0.0, 1.0 + gap, 0.0]),
            ];
            let made = Alone::new(&shapes, WHOLE, 1).settled("two boxes, one over the other");
            assert_eq!(made.touches.len(), count, "{gap}");
        }
    }

    #[test]
    fn an_envelope_of_too_many_corners_is_refused_once_it_is_joined() {
        // Each has 240, and no face of the one that is held is in the other.
        let shapes = [rod(0.1, 1.0, 120, [0.0; 3]), rod(0.09, 2.0, 120, [0.0; 3])];
        let alone = Alone::new(&shapes, WHOLE, 1);
        let made = settled(&alone.loose(), &endless(&|| true)).expect("nobody stopped it");
        let Err(NoEnvelope { why, holds }) = made else {
            panic!("it is settled");
        };
        assert!(matches!(why, NotConvex::TooManyCorners(_)), "{why:?}");
        assert_eq!(holds, [0, 1]);
    }

    #[test]
    fn a_cut_that_leaves_too_many_corners_is_not_taken() {
        // A plate takes the edge off a rod, which has two corners more for it: 242, or 256.
        let plate = block([0.15, 0.02, 0.15], [0.0; 3]).turned(Axis::Z, -45.0);
        let plate = plate.and_then(|it| it.moved([0.09, 0.193, 0.0]));
        let plate = plate.expect("a plate");
        for (sides, pieces) in [(120, vec![vec![0], vec![1]]), (127, vec![vec![0, 1]])] {
            let shapes = [rod(0.1, 0.4, sides, [0.0; 3]), plate.clone()];
            let made = Alone::new(&shapes, WHOLE, 1).settled("a plate across the edge of a rod");
            assert_eq!(made.pieces, pieces, "{sides}");
        }
    }

    /// A game notes the numbers of the pieces, with what they are made from: that one has to change when they do.
    #[test]
    fn other_pieces_of_several_shapes_have_another_number() {
        let beside = |x: f64| vec![block([1.0; 3], [0.0; 3]), block([1.0; 3], [x, 0.0, 0.0])];
        let under = |height: f64| {
            vec![
                block([1.0; 3], [0.0; 3]),
                block([0.3, height, 0.3], [0.0, 0.5 + height / 2.0, 0.0]),
            ]
        };
        let mut hash = Sha256::new();
        let mut add = |shapes: &[Solid], size: f64| {
            let budget = &mut Budget::default();
            let made = BrokenPart::of(shapes, size.into(), 1, 1, budget, &|| true);
            let made = made.expect("pieces");
            for piece in &made.pieces {
                hash.update((piece.bits.len() as u32).to_le_bytes());
                for bit in &piece.bits {
                    hash.update(bit.of.to_le_bytes());
                    let surface = bit.shape.surface(None, &mut Budget::default());
                    let surface = surface.expect("a surface");
                    // Rounded, as a file has them.
                    for &corner in surface.triangles.iter().flatten() {
                        for number in surface.positions[corner as usize].to_array() {
                            hash.update(number.to_bits().to_le_bytes());
                        }
                    }
                }
            }
            for contact in &made.contacts {
                hash.update(contact.pieces.map(u32::to_le_bytes).as_flattened());
            }
            [made.pieces.len(), made.contacts.len()]
        };
        // On each side of what is left of an envelope, of how near two pieces touch, and of how small a bolt is.
        for (shapes, counts) in [
            (beside(0.81), [2, 1]),
            (beside(0.79), [1, 0]),
            (beside(1.0009), [2, 1]),
            (beside(1.0011), [2, 0]),
            (under(0.267), [1, 0]),
            (under(0.326), [2, 1]),
        ] {
            assert_eq!(add(&shapes, WHOLE), counts);
        }
        for (shapes, size) in [
            (crate_of_boards(), 0.15),
            (wheel(), 0.12),
            (beam(), 0.3),
            (bolted(16), WHOLE),
        ] {
            add(&shapes, size);
        }
        // What changes the number and no piece is seen too. The numbers of a box are the same on every machine.
        for (shapes, size) in [(crate_of_boards(), 0.15), (beam(), 0.3)] {
            hash.update(BrokenPart::made_from(&shapes, size.into(), 1));
        }
        let now = hash.finalize();
        let now: String = now.iter().map(|it| format!("{it:02x}")).collect();
        assert_eq!(
            now, "b7dfb5c344eb7ccc0fa075413d1534486cfa2922e95f7d782048e9d683f8582b",
            "the pieces are others: SETTLED goes up in solids/broken/several.rs, then this number is written"
        );
    }

    #[test]
    fn it_stops_when_it_is_told_to() {
        let alone = Alone::new(&wheel(), 0.12, 1);
        let loose = alone.loose();
        let asked = Cell::new(0);
        let count = || {
            asked.set(asked.get() + 1);
            true
        };
        assert!(settled(&loose, &endless(&count)).is_some());
        let all = asked.get();
        for most in [0, 1, all / 2, all - 1] {
            let left = Cell::new(most);
            let go_on = || {
                let is_left = left.get() > 0;
                left.set(left.get().max(1) - 1);
                is_left
            };
            assert!(
                settled(&loose, &endless(&go_on)).is_none(),
                "{most} of {all}"
            );
        }
    }

    /// A convex prism along X, `long` metres, around its middle, with this outline across it in Y and Z. Its
    /// triangles look out.
    fn prism(outline: &[[f64; 2]], long: f64) -> Surface {
        let count = outline.len() as u32;
        let ends = [-long / 2.0, long / 2.0].into_iter();
        let positions =
            ends.flat_map(move |x| outline.iter().map(move |&[y, z]| DVec3::new(x, y, z)));
        let positions: Vec<Vec3> = positions.map(|it| it.as_vec3()).collect();
        let mut triangles = Vec::new();
        for at in 0..count {
            let next = (at + 1) % count;
            triangles.extend([[at, next, count + next], [at, count + next, count + at]]);
        }
        for at in 1..count - 1 {
            triangles.extend([[0, at, at + 1], [count, count + at, count + at + 1]]);
        }
        let middle = positions.iter().sum::<Vec3>() / positions.len() as f32;
        for triangle in &mut triangles {
            let [a, b, c] = triangle.map(|at| positions[at as usize]);
            if (b - a).cross(c - a).dot(a - middle) < 0.0 {
                triangle.swap(1, 2);
            }
        }
        Surface {
            positions,
            triangles,
            ..Surface::default()
        }
    }

    /// A box of these sides, around its middle.
    fn brick([x, y, z]: [f64; 3]) -> Surface {
        let [y, z] = [y / 2.0, z / 2.0];
        prism(&[[-y, -z], [y, -z], [y, z], [-y, z]], x)
    }

    fn at(x: f64, y: f64, z: f64) -> DMat4 {
        DMat4::from_translation(DVec3::new(x, y, z))
    }

    /// What pieces rest on, and what nearly touches, each placed so, with the part that it is of.
    fn rested(pieces: &[(&Surface, DMat4, u32)]) -> Rested {
        let pieces = pieces.iter().map(|&(envelope, into, part)| Resting {
            envelope,
            into,
            part,
            group: part,
        });
        let pieces: Vec<Resting> = pieces.collect();
        rests(&pieces, true, &|| true).expect("few pieces")
    }

    /// The one touch of two pieces: its way and its area.
    #[track_caller]
    fn one_touch(rested: &Rested) -> (DVec3, f64) {
        assert_eq!(rested.touches.len(), 1);
        assert!(rested.sunk.is_empty(), "{:?}", rested.sunk);
        let touch = &rested.touches[0];
        (DVec3::from_array(touch.way), touch.area)
    }

    #[test]
    fn a_course_sunk_up_to_25_mm_rests_on_the_one_below() {
        let course = brick([1.0, 0.25, 0.25]);
        let low = at(0.0, 0.125, 0.0);
        for sunk in [0.0, 0.0009, 0.002, 0.005, 0.02, 0.025] {
            let high = at(0.0, 0.375 - sunk, 0.0);
            let (way, area) = one_touch(&rested(&[(&course, low, 0), (&course, high, 1)]));
            assert!(
                way.y > 0.999 && (area - 0.25).abs() < 0.001,
                "{sunk}: {way}, {area}"
            );
        }
        for sunk in [0.03, 0.1] {
            let high = at(0.0, 0.375 - sunk, 0.0);
            let rested = rested(&[(&course, low, 0), (&course, high, 1)]);
            assert!(rested.touches.is_empty(), "{sunk}");
            let deepest = rested.sunk.get(&[0_u32, 1]).copied().unwrap_or_default();
            assert!((deepest - sunk).abs() < 1e-6, "{sunk}: {:?}", rested.sunk);
        }
    }

    #[test]
    fn what_is_sunk_deeper_than_a_third_of_what_it_is_across_rests_on_nothing() {
        let block = brick([0.2, 0.25, 0.25]);
        let low = at(0.0, 0.125, 0.0);
        // Sunk, and over so much of the edge of the one below.
        for (sunk, across, is_resting) in [
            (0.005, 0.1, true),
            (0.005, 0.03, true),
            (0.005, 0.008, false),
            (0.02, 0.1, true),
            (0.02, 0.03, false),
            (0.02, 0.008, false),
        ] {
            let high = at(0.2 - across, 0.375 - sunk, 0.0);
            let rested = rested(&[(&block, low, 0), (&block, high, 1)]);
            assert_eq!(
                rested.touches.len(),
                usize::from(is_resting),
                "{sunk}, {across}"
            );
            assert_eq!(
                rested.sunk.len(),
                usize::from(!is_resting),
                "{sunk}, {across}"
            );
            for touch in &rested.touches {
                let area = 0.25 * across;
                assert!(touch.way[1] > 0.999, "{sunk}, {across}");
                assert!(
                    (touch.area - area).abs() < 0.0005,
                    "{sunk}, {across}: {}",
                    touch.area
                );
            }
        }
    }

    #[test]
    fn a_block_sunk_3_mm_in_two_side_by_side_rests_on_both() {
        let block = brick([0.2, 0.25, 0.25]);
        let (left, right) = (at(-0.1, 0.125, 0.0), at(0.1, 0.125, 0.0));
        let high = at(0.0, 0.375 - 0.003, 0.0);
        let rested = rested(&[(&block, left, 0), (&block, right, 0), (&block, high, 1)]);
        assert!(rested.sunk.is_empty());
        let pieces: Vec<[u32; 2]> = rested.touches.iter().map(|it| it.pieces).collect();
        assert_eq!(pieces, [[0, 2], [1, 2]]);
        for touch in &rested.touches {
            assert!(touch.way[1] > 0.999 && (touch.area - 0.025).abs() < 0.0005);
        }
    }

    #[test]
    fn a_log_of_16_sides_sunk_10_mm_rests_on_the_floor() {
        let step = std::f64::consts::TAU / 16.0;
        // A face down.
        let turns = (0..16).map(|at| (f64::from(at) + 0.5) * step);
        let outline: Vec<[f64; 2]> = turns.map(|it| [0.15 * it.cos(), 0.15 * it.sin()]).collect();
        let log = prism(&outline, 1.0);
        let floor = brick([2.0, 0.25, 2.0]);
        let over = 0.15 * (step / 2.0).cos() - 0.01;
        let rested = rested(&[
            (&floor, at(0.0, -0.125, 0.0), 0),
            (&log, at(0.0, over, 0.0), 1),
        ]);
        let (way, area) = one_touch(&rested);
        assert!(
            way.y > 0.999 && (area - 0.1116).abs() < 0.001,
            "{way}, {area}"
        );
    }

    #[test]
    fn a_roof_sunk_10_mm_on_the_top_of_a_flat_wall_rests_on_its_edge() {
        let wall = brick([0.2, 1.0, 1.0]);
        let roof = brick([2.0, 0.1, 1.0]);
        let slope = 30_f64.to_radians();
        let (under, up) = (
            DVec3::new(slope.sin(), -slope.cos(), 0.0),
            DVec3::new(slope.cos(), slope.sin(), 0.0),
        );
        // Its underside goes 10 mm in, along the top edge of the wall, the highest half of it over the wall.
        let middle = DVec3::new(-0.1, 0.0, 0.0) - under * (0.05 - 0.01) + up * 0.5;
        let placed = DMat4::from_translation(middle) * DMat4::from_rotation_z(slope);
        let rested = rested(&[(&wall, at(0.0, -0.5, 0.0), 0), (&roof, placed, 1)]);
        let (way, area) = one_touch(&rested);
        assert!(way.distance(-under) < 1e-6, "{way}");
        assert!((area - 0.0254).abs() < 0.001, "{area}");
    }

    #[test]
    fn a_beam_deep_in_a_wall_rests_on_nothing() {
        let wall = brick([0.5, 2.0, 2.0]);
        let beam = brick([0.25, 0.2, 0.2]);
        let wall_at = at(-0.25, 0.0, 0.0);
        let deep = rested(&[(&wall, wall_at, 0), (&beam, at(0.025, 0.0, 0.0), 1)]);
        assert!(deep.touches.is_empty());
        let deepest = deep.sunk.get(&[0_u32, 1]).copied().unwrap_or_default();
        assert!((deepest - 0.1).abs() < 1e-6, "{deepest}");
        // Sunk 20 mm, it is as a block in a slab: it rests along its length, which no game takes as up.
        let (way, area) = one_touch(&rested(&[
            (&wall, wall_at, 0),
            (&beam, at(0.105, 0.0, 0.0), 1),
        ]));
        assert!(
            way.x > 0.999 && (area - 0.04).abs() < 0.0005,
            "{way}, {area}"
        );
    }

    #[test]
    fn a_long_line_takes_as_few_looks_along_any_axis() {
        let block = brick([0.5, 0.5, 0.5]);
        let looks = [DVec3::X, DVec3::Y, DVec3::Z].map(|axis| {
            let places = (0..300).map(|at| DMat4::from_translation(axis * f64::from(at)));
            let pieces = (0_u32..).zip(places).map(|(part, into)| Resting {
                envelope: &block,
                into,
                part,
                group: part,
            });
            let pieces: Vec<Resting> = pieces.collect();
            let go_on = || true;
            let asked = endless(&go_on);
            let rested =
                rests_of(&pieces, TOUCH, &asked, &mut BTreeMap::new()).expect("a few looks");
            assert!(rested.touches.is_empty() && rested.sunk.is_empty());
            u64::MAX - asked.left().expect("a few looks")
        });
        assert_eq!(looks, [looks[0]; 3]);
        assert!(looks[0] < 2 * 300, "{looks:?}");
    }

    #[test]
    fn pieces_apart_by_1_to_5_mm_nearly_touch() {
        let course = brick([1.0, 0.25, 0.25]);
        let low = at(0.0, 0.125, 0.0);
        for (gap, is_near) in [
            (0.0009, false),
            (0.0011, true),
            (0.002, true),
            (0.0049, true),
            (0.0055, false),
        ] {
            let rested = rested(&[(&course, low, 0), (&course, at(0.0, 0.375 + gap, 0.0), 1)]);
            assert_eq!(rested.touches.len(), usize::from(gap < 0.001), "{gap}");
            let nearest = rested.nearly.get(&[0_u32, 1]).copied();
            assert_eq!(nearest.is_some(), is_near, "{gap}: {:?}", rested.nearly);
            if let Some(nearest) = nearest {
                assert!((nearest - gap).abs() < 1e-6, "{gap}: {nearest}");
            }
        }
        // Two edges that pass each other 2 mm apart would share nothing.
        let block = brick([0.2, 0.25, 0.25]);
        let rested = rested(&[(&block, low, 0), (&block, at(0.202, 0.377, 0.0), 1)]);
        assert!(rested.nearly.is_empty() && rested.touches.is_empty());
    }

    #[test]
    fn parts_that_rest_or_are_sunk_elsewhere_are_not_near() {
        let block = brick([0.2, 0.25, 0.25]);
        let (left, right) = (at(-0.3, 0.125, 0.0), at(0.3, 0.125, 0.0));
        // The left block of the upper part is laid 2 mm too high; the right one far over, on, or sunk 30 mm.
        let high = at(-0.3, 0.377, 0.0);
        for (right_over, touches, sunk, nearly) in
            [(0.402, 0, 0, 1), (0.375, 1, 0, 0), (0.345, 0, 1, 0)]
        {
            let rested = rested(&[
                (&block, left, 0),
                (&block, right, 0),
                (&block, high, 1),
                (&block, at(0.3, right_over, 0.0), 1),
            ]);
            let said = [rested.touches.len(), rested.sunk.len(), rested.nearly.len()];
            assert_eq!(said, [touches, sunk, nearly], "{right_over}");
        }
    }

    /// The blocks of a course, each 0.5 mm into the next one, as a part of several shapes gives them: the first of two
    /// keeps what they share. `mirrored` has them as a mirror across X gives them.
    fn course_under_a_lintel(mirrored: bool) -> Vec<(Surface, DMat4)> {
        let ends = [
            [-1.0005, -0.5995],
            [-0.5995, -0.3995],
            [0.3995, 0.6005],
            [0.6005, 1.0005],
        ];
        let ends = ends.map(|[from, to]| match mirrored {
            true => [-to, -from],
            false => [from, to],
        });
        let blocks = ends.map(|[from, to]| {
            (
                brick([to - from, 0.25, 0.2]),
                at((from + to) / 2.0, 0.125, 0.0),
            )
        });
        blocks.into_iter().collect()
    }

    #[test]
    fn a_strip_beside_a_wider_rest_is_no_rest() {
        let lintel = brick([1.2, 0.25, 0.2]);
        let placed =
            DMat4::from_translation(DVec3::new(12.3, 0.0, 7.7)) * DMat4::from_rotation_y(0.5);
        for (mirrored, into) in [
            (false, DMat4::IDENTITY),
            (true, DMat4::IDENTITY),
            (false, placed),
        ] {
            let course = course_under_a_lintel(mirrored);
            let mut pieces: Vec<(&Surface, DMat4, u32)> = course
                .iter()
                .map(|(block, place)| (block, into * *place, 0))
                .collect();
            pieces.push((&lintel, into * at(0.0, 0.375, 0.0), 1));
            let rested = rested(&pieces);
            let said: Vec<([u32; 2], f64)> = rested
                .touches
                .iter()
                .map(|it| (it.pieces, (it.area * 1e4).round() / 1e4))
                .collect();
            // The two inner blocks, by as much as is under the lintel: the strip of an outer one is left out, at
            // whichever end it is.
            let wanted: [([u32; 2], f64); 2] = [([1, 4], 0.04), ([2, 4], 0.0401)];
            assert_eq!(said, wanted, "{mirrored}, {into}");
        }
    }

    /// What a plate 1 mm thick on its edge, and a crate 35 cm aside, of this part, rest on: one slab.
    fn plate_and_crate(crate_part: u32) -> Vec<([u32; 2], f64)> {
        let slab = brick([2.0, 0.25, 2.0]);
        let plate = brick([0.001, 0.25, 0.2]);
        let crate_of = brick([0.5, 0.5, 0.5]);
        let rested = rested(&[
            (&slab, at(0.0, -0.125, 0.0), 0),
            (&plate, at(0.0, 0.125, 0.0), 1),
            (&crate_of, at(0.6, 0.25, 0.0), crate_part),
        ]);
        let said = rested.touches.iter();
        let said = said.map(|it| (it.pieces, (it.area * 1e5).round() / 1e5));
        said.collect()
    }

    #[test]
    fn a_narrow_thing_that_rests_by_nothing_else_keeps_it() {
        let wanted: [([u32; 2], f64); 2] = [([0, 1], 0.0002), ([0, 2], 0.25)];
        assert_eq!(plate_and_crate(2), wanted);
    }

    #[test]
    fn a_thin_piece_keeps_its_rest_beside_a_wide_one_of_its_part() {
        // The slab carries the crate widely, of the plate's part, but far from where the plate stands.
        let wanted: [([u32; 2], f64); 2] = [([0, 1], 0.0002), ([0, 2], 0.25)];
        assert_eq!(plate_and_crate(1), wanted);
    }
}
