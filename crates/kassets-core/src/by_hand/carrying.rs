//! What stands on a piece, which goes with it: two crates on a third. It is found by contact when a
//! gesture starts, and each gets its own place in the text. No link is written.
//!
//! One thing stands on another when a face that looks down is over one that looks up, within the 5 mm
//! that are let through where two pieces meet, along the vertical. Its sides are drawn in by as much
//! first: a crate against another has an edge in common with it, and does not stand on it.
//!
//! What is sunk stands too, a plant in its pot: the point under its middle, at the height of its foot, is
//! inside what holds it. Nothing is inside a shape that is open.
//!
//! What also stands on something else stays, a plank on two crates: it would leave what holds its other
//! end. It goes when all that holds it goes. What is under a tile or a mat, which are not thicker than what
//! is let through, does not hold what stands on them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use glam::{DMat3, DMat4, DVec3, Mat4};

use super::sliding::{LOOKS_UP, Placed, Trees, box_in};
use super::standing::{Placer, Puts};
use super::writing::{Gesture, to_millimetre, to_tenth};
use super::{Does, Moved, Piece};
use crate::apart::{Cut, Work};

/// How far from each other, in metres, two things may be and touch.
pub(super) const LET: f64 = 0.005;

/// Two heights that differ by less than this, in metres, are one: they are counted from other places.
const SAME: f64 = 1e-5;

/// What is left of the size of a thing that is drawn in, at least: a narrow post stays one.
const LEAST_SIZE: f64 = 0.1;

/// Less than this, the cosine of its angle to the ground, a face is a side: it neither stands on
/// anything nor holds anything.
const SIDE: f64 = 0.01;

/// The boxes and the triangles that are looked at for one gesture, which waits for them.
pub(super) const LOOKS: usize = 5_000_000;

/// What is told apart in a model: a piece that a hand can move, with all that it holds, or a part that
/// the script draws.
pub(super) struct Thing {
    /// The part that names it.
    pub part: usize,
    pub is_piece: bool,
    /// Where that part is.
    pub world: Mat4,
    /// Those that it shows.
    pub shown: Vec<Placed>,
    /// Around them.
    pub bounds: [DVec3; 2],
}

impl Thing {
    /// Whether it is not thicker than what is let through.
    fn is_flat(&self) -> bool {
        self.bounds[1].y - self.bounds[0].y <= LET + SAME
    }
}

/// All that a model shows once `puts` are on it, in its order, and the height of the ground.
pub(super) fn things(trees: &Trees, placer: &Placer, puts: &Puts) -> Option<Things> {
    let (worlds, ground) = trees.standing(puts)?;
    let model = trees.model();
    let mut names: Vec<usize> = (0..worlds.len()).collect();
    for part in 0..worlds.len() {
        if placer.given(part).is_some() {
            placer.each(part, |inside| names[inside] = part);
        }
    }
    // A zone is a part over the triangles of another one.
    let zones = model.zones.iter().flatten().map(|zone| zone.part);
    let left_out: HashSet<usize> = zones.chain(puts.gone.iter().copied()).collect();
    let mut all: BTreeMap<usize, Vec<Placed>> = BTreeMap::new();
    for (part, world) in worlds.iter().enumerate() {
        if !left_out.contains(&part)
            && let Some(shown) = Placed::of(model, part, *world)
        {
            all.entry(names[part]).or_default().push(shown);
        }
    }
    let things = all.into_iter().filter_map(|(part, shown)| {
        Some(Thing {
            part,
            is_piece: placer.given(part).is_some(),
            world: worlds[part],
            bounds: trees.around(&shown)?,
            shown,
        })
    });
    Some((things.collect(), ground))
}

/// What [`things`] gives.
pub(super) type Things = (Vec<Thing>, f64);

/// A piece that a hand moves, and what goes with it.
pub struct Load {
    held: Held,
    riders: Vec<Rider>,
    is_cut: bool,
}

/// Where a piece is when the gesture starts.
struct Held {
    /// As the text says it.
    at: [f64; 3],
    turn: f64,
    /// Where its pivot is in the model.
    pivot: DVec3,
    /// From a way in the model to the same one in `at`, then the other way.
    back: DMat3,
    forth: DMat3,
}

struct Rider {
    part: usize,
    key: String,
    held: Held,
    /// Where the script puts it. None for one that a hand put down.
    was: Option<[f64; 3]>,
}

impl Held {
    fn of(placer: &Placer, pieces: &[Piece], key: &str) -> Option<(usize, Self)> {
        let (part, at) = placer.at(key, pieces)?;
        let does = pieces.iter().find(|it| it.key == key).map(|it| &it.does);
        let turn = match does {
            Some(Does::Moves(moved)) => moved.turn,
            Some(Does::Adds(added)) => added.turn,
            Some(Does::TakesAway) | None => 0.0,
        };
        let back = placer.way_back(part)?;
        let held = Self {
            at,
            turn,
            pivot: placer.pivot(part, at),
            back,
            forth: back.inverse(),
        };
        Some((part, held))
    }
}

impl Load {
    /// Finds what stands on the piece of this key, on what stands on it, and so on. `placer` is of the
    /// model of the trees, and `puts` are what it gives for `pieces`: all is where they put it. None for
    /// what is no piece that a hand can move. Nothing goes with it when the model takes too long, and
    /// [it is said](Self::is_cut).
    pub fn new(trees: &Trees, placer: &Placer, said: (&[Piece], &Puts), key: &str) -> Option<Self> {
        Self::within(LOOKS, trees, placer, said, key)
    }

    fn within(
        looks: usize,
        trees: &Trees,
        placer: &Placer,
        (pieces, puts): (&[Piece], &Puts),
        key: &str,
    ) -> Option<Self> {
        let things = things(trees, placer, puts)?;
        Self::among(&things, looks, trees, placer, pieces, key)
    }

    /// The same, in what was gathered already.
    pub(super) fn among(
        (things, ground): &Things,
        looks: usize,
        trees: &Trees,
        placer: &Placer,
        pieces: &[Piece],
        key: &str,
    ) -> Option<Self> {
        let (piece, held) = Held::of(placer, pieces, key)?;
        let mut contacts = Contacts {
            trees,
            things,
            known: HashMap::new(),
            work: Work::of(looks),
        };
        let riding = contacts.riding(piece, *ground);
        let is_cut = riding.is_err();
        let riders = riding.unwrap_or_default().into_iter().filter_map(|part| {
            let key = trees.model().part_path(part);
            let (_, held) = Held::of(placer, pieces, &key)?;
            let before = placer.given(part)?.before;
            Some(Rider {
                part,
                key,
                held,
                was: (!before.is_added).then(|| to_millimetre(before.place.at())),
            })
        });
        Some(Self {
            held,
            riders: riders.collect(),
            is_cut,
        })
    }

    /// Whether the work ended before all was looked at: something may stand on the piece, and does not
    /// go with it.
    pub fn is_cut(&self) -> bool {
        self.is_cut
    }

    /// The keys of what goes with the piece, in the order of the model.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.riders.iter().map(|it| it.key.as_str())
    }

    /// The parts of what goes with the piece, in the same order.
    pub(super) fn parts(&self) -> impl Iterator<Item = usize> {
        self.riders.iter().map(|it| it.part)
    }

    /// Whether the thing that this part names goes with the piece.
    pub(super) fn holds(&self, part: usize) -> bool {
        self.parts().any(|it| it == part)
    }

    /// What the text is to say of each thing that goes with the piece, once the text says `at` and `turn`
    /// of the piece: each goes by the same way, and turns by as much around the same pivot. It is counted
    /// from the text that was there when the gesture started, and is written in that one. Nothing when the
    /// piece is back where it was.
    pub fn follow(&self, at: [f64; 3], turn: f64) -> Vec<(String, Gesture)> {
        let held = &self.held;
        let is_turned = turn != held.turn;
        if !is_turned && to_millimetre(at) == to_millimetre(held.at) {
            return Vec::new();
        }
        let pivot = held.pivot + held.forth * (DVec3::from_array(at) - DVec3::from_array(held.at));
        let by = DMat3::from_rotation_y((turn - held.turn).to_radians());
        let by = held.forth * by * held.back;
        let follow = |rider: &Rider| {
            let own = &rider.held;
            let way = pivot + by * (own.pivot - held.pivot) - own.pivot;
            let at = DVec3::from_array(own.at) + own.back * way;
            // Around the vertical of what holds it, the other way round in a mirror. In a group that
            // leans otherwise, it is the nearest turn that a text can say.
            let turned = own.back * by * own.forth;
            let (x, z) = (turned.x_axis, turned.z_axis);
            let degrees = (z.x - x.z).atan2(x.x + z.z).to_degrees();
            let gesture = Gesture::Moves {
                at: Some(to_millimetre(at.to_array())),
                turn: is_turned.then(|| around(own.turn + degrees)),
                was: rider.was,
            };
            (rider.key.clone(), gesture)
        };
        self.riders.iter().map(follow).collect()
    }

    /// All the pieces, with those that go with the held one where they then are: what a text would say after
    /// [`follow`](Self::follow), without one. `pieces` are those of when the gesture started. The held one is
    /// as it is there.
    pub fn pieces(&self, at: [f64; 3], turn: f64, pieces: &[Piece]) -> Vec<Piece> {
        let mut all = pieces.to_vec();
        let ranks = pieces.iter().enumerate();
        let ranks: HashMap<&str, usize> = ranks.map(|(rank, it)| (&*it.key, rank)).collect();
        for (key, gesture) in self.follow(at, turn) {
            // Nothing else follows.
            let Gesture::Moves { at, turn, was } = gesture else {
                continue;
            };
            let Some(rank) = ranks.get(&*key) else {
                let turn = turn.unwrap_or_default();
                let does = Does::Moves(Moved { at, turn, was });
                all.push(Piece {
                    line: 0,
                    key,
                    does,
                    meant: Arc::default(),
                });
                continue;
            };
            match &mut all[*rank].does {
                Does::Moves(moved) => {
                    moved.at = at;
                    moved.turn = turn.unwrap_or(moved.turn);
                    moved.was = was.or(moved.was);
                }
                Does::Adds(added) => {
                    added.at = at;
                    added.turn = turn.unwrap_or(added.turn);
                }
                // What is not there stands on nothing.
                Does::TakesAway => {}
            }
        }
        all
    }
}

/// A turn as it is written, the shorter way around: over -180 degrees, up to 180.
fn around(degrees: f64) -> f64 {
    let degrees = to_tenth(degrees);
    to_tenth(degrees - 360.0 * ((degrees - 180.0) / 360.0).ceil())
}

/// Which things stand on which.
struct Contacts<'a> {
    trees: &'a Trees,
    things: &'a [Thing],
    /// The pairs that were looked at, the one that may stand on the other first.
    known: HashMap<[usize; 2], bool>,
    work: Work,
}

impl Contacts<'_> {
    /// The parts of the pieces that go with this one, in order.
    fn riding(&mut self, piece: usize, ground: f64) -> Result<Vec<usize>, Cut> {
        let count = self.things.len();
        let Some(first) = self.things.iter().position(|it| it.part == piece) else {
            return Ok(Vec::new());
        };
        // All that is over it, whatever else holds it.
        let mut goes = vec![false; count];
        goes[first] = true;
        let mut found = vec![first];
        let mut next = 0;
        while let Some(&under) = found.get(next) {
            next += 1;
            let others = (0..count).filter(|on| self.things[*on].is_piece && !goes[*on]);
            for on in others.collect::<Vec<_>>() {
                if self.stands(on, under)? {
                    goes[on] = true;
                    found.push(on);
                }
            }
        }
        // Then what something else holds stays, and so does what stands on that.
        let mut held_by = vec![Vec::new(); count];
        for &on in &found[1..] {
            let mut holders = Vec::new();
            for under in 0..count {
                if under != on && self.stands(on, under)? {
                    holders.push(under);
                }
            }
            let flat = holders.iter().copied();
            let flat: Vec<usize> = flat.filter(|it| self.things[*it].is_flat()).collect();
            // It is as near to what is under a flat one, which does not hold it.
            for under in holders {
                let mut is_through = false;
                for &flat in flat.iter().filter(|it| **it != under) {
                    is_through |= self.stands(flat, under)?;
                }
                if !is_through {
                    held_by[on].push(under);
                }
            }
            if flat.is_empty() && self.things[on].bounds[0].y <= ground + LET {
                goes[on] = false;
            }
        }
        let stays =
            |on: &usize, goes: &[bool]| goes[*on] && held_by[*on].iter().any(|it| !goes[*it]);
        while let Some(&on) = found[1..].iter().find(|on| stays(on, &goes)) {
            goes[on] = false;
        }
        let riding = found[1..].iter().filter(|on| goes[**on]);
        let mut riding: Vec<usize> = riding.map(|on| self.things[*on].part).collect();
        riding.sort_unstable();
        Ok(riding)
    }

    fn stands(&mut self, on: usize, under: usize) -> Result<bool, Cut> {
        if let Some(known) = self.known.get(&[on, under]) {
            return Ok(*known);
        }
        self.work.look()?;
        let (one, other) = (&self.things[on], &self.things[under]);
        let mut stands = false;
        if is_near(one.bounds, other.bounds) {
            // What is flat has no face for each side.
            let is_flat = [one, other].map(Thing::is_flat);
            // Of two flat ones, each is as near to the other: the higher one stands.
            let [low, high] = other.bounds.map(|it| it.y);
            let least = match is_flat[1] {
                true => (low + high) / 2.0 - SAME,
                false => f64::NEG_INFINITY,
            };
            let drawn_in = drawn_in(one.bounds);
            'pairs: for part in &one.shown {
                let part = (part.mesh, drawn_in * part.world);
                for holder in &other.shown {
                    let holder = (holder.mesh, holder.world);
                    if touch(self.trees, [part, holder], (is_flat, least), &mut self.work)? {
                        stands = true;
                        break 'pairs;
                    }
                }
            }
            let [low, high] = one.bounds;
            let foot = ((low + high) / 2.0).with_y(low.y);
            let [low, high] = other.bounds;
            if !stands && low.cmple(foot).all() && high.cmpge(foot).all() {
                for holder in &other.shown {
                    if self.trees.is_inside(holder, foot, &mut self.work)? {
                        stands = true;
                        break;
                    }
                }
            }
            self.known.insert([on, under], stands);
        }
        Ok(stands)
    }
}

/// Whether one box is over or in another, or could touch it from above.
fn is_near(one: [DVec3; 2], other: [DVec3; 2]) -> bool {
    let slack = DVec3::Y * LET;
    (one[0] - slack).cmple(other[1]).all() && (one[1] + slack).cmpge(other[0]).all()
}

/// What draws in the sides of a box by [`LET`].
fn drawn_in([min, max]: [DVec3; 2]) -> DMat4 {
    let (middle, size) = ((min + max) / 2.0, max - min);
    let share = |size: f64| (1.0 - 2.0 * LET / size).max(LEAST_SIZE);
    let scale = DVec3::new(share(size.x), 1.0, share(size.z));
    DMat4::from_translation(middle) * DMat4::from_scale(scale) * DMat4::from_translation(-middle)
}

/// Whether a part stands on another one: each is a mesh, and where it is. The first contact that is not
/// under `least` is enough.
fn touch(
    trees: &Trees,
    parts: [(usize, DMat4); 2],
    (is_flat, least): ([bool; 2], f64),
    work: &mut Work,
) -> Result<bool, Cut> {
    let [(one, world), (other, holder)] = parts;
    let (above, below) = (trees.nodes(one), trees.nodes(other));
    if above.is_empty() || below.is_empty() {
        return Ok(false);
    }
    let mut next = vec![[0_u32; 2]];
    while let Some([on, under]) = next.pop() {
        work.look()?;
        let (a, b) = (&above[on as usize], &below[under as usize]);
        let bounds = [box_in(&world, a.bounds()), box_in(&holder, b.bounds())];
        let [first, second] = bounds.map(|both| both.map(|it| it.as_dvec3()));
        if !is_near(first, second) {
            continue;
        }
        match (a.inside, b.inside) {
            (None, None) => {
                for &face in trees.faces(one, a) {
                    let corners = trees.corners(one, face);
                    let face = corners.map(|it| world.transform_point3(it));
                    for &across in trees.faces(other, b) {
                        work.look()?;
                        let corners = trees.corners(other, across);
                        let across = corners.map(|it| holder.transform_point3(it));
                        if rests(face, across, (is_flat, least)) {
                            return Ok(true);
                        }
                    }
                }
            }
            // The larger box is opened, or the only one that can be.
            (Some([x, y]), None) => next.extend([[x, under], [y, under]]),
            (Some([x, y]), Some(_)) if a.size() >= b.size() => {
                next.extend([[x, under], [y, under]]);
            }
            (_, Some([x, y])) => next.extend([[on, x], [on, y]]),
        }
    }
    Ok(false)
}

/// Whether a triangle that looks down is on one that looks up, within [`LET`] along the vertical
/// somewhere that is not under `least`. One of them at least is no slope: two of these are the sides of
/// things that lean.
fn rests(one: [DVec3; 3], other: [DVec3; 3], (is_flat, least): ([bool; 2], f64)) -> bool {
    let normal = |[a, b, c]: [DVec3; 3]| (b - a).cross(c - a).normalize_or_zero();
    let up = normal(other);
    let looks = [-normal(one).y, up.y];
    let looks = [0, 1].map(|it| match is_flat[it] {
        true => looks[it].abs(),
        false => looks[it],
    });
    if looks[0].min(looks[1]) < SIDE || looks[0].max(looks[1]) < LOOKS_UP {
        return false;
    }
    // What is over the other triangle.
    let mut over = one.to_vec();
    let [a, b, c] = other;
    for (from, to) in [(a, b), (b, c), (c, a)] {
        let inside = |point: DVec3| (to - from).cross(point - from).y * up.y.signum();
        over = cut(&over, inside);
    }
    // How high each corner of it is: what is between two of them is there too.
    let height = |point: &DVec3| (*point - a).dot(up) / up.y;
    let lowest = over.iter().map(height).fold(f64::INFINITY, f64::min);
    let highest = over.iter().map(height).fold(f64::NEG_INFINITY, f64::max);
    let top = over.iter().map(|it| it.y).fold(f64::NEG_INFINITY, f64::max);
    lowest <= LET && highest >= -LET && top >= least
}

/// What of an outline is where `inside` is not negative.
fn cut(outline: &[DVec3], inside: impl Fn(DVec3) -> f64) -> Vec<DVec3> {
    let mut left = Vec::with_capacity(outline.len() + 1);
    for (at, &from) in outline.iter().enumerate() {
        let to = outline[(at + 1) % outline.len()];
        let (here, there) = (inside(from), inside(to));
        if here >= 0.0 {
            left.push(from);
        }
        if (here < 0.0) != (there < 0.0) {
            left.push(from + (to - from) * (here / (here - there)));
        }
    }
    left
}

#[cfg(test)]
mod tests;
