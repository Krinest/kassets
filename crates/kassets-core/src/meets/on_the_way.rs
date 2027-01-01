//! What the pieces that a hand put are in the way of: the parts that a movement moves, from its start to
//! its end.
//!
//! What moves is a part of a [track](Track) with all it holds, but for what another track moves in it: it
//! keeps its shape. Between two moments that were noted, a box is put around both, larger by half of the
//! longest way that a point of the part may go there. When it meets the box of a piece, the time is cut in
//! two, until no point goes farther than [`STEP`]; the triangles are looked at there, as at rest. The
//! piece is put where the part at rest would see it, so the tree of the part is made once, for all the places
//! of its model. When the part is the lighter of the two, it is put where it is then, and the tree of the piece
//! is made once. Neither is copied while no triangles of the one are near those of the other.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::iter;

use glam::{DMat3, DMat4, DVec3, Mat3, Mat4, Quat, Vec3};

use super::{Body, LET, PASSED, Space, When};
use crate::apart::{Cut, gap};
use crate::by_hand::standing::{Put, Puts};
use crate::engine::{Moves, Moving, end_of, flipped};
use crate::model::{Bounds, Model};
use crate::motions::{Noted, ONE_PLACE, Place, Track};

/// No point goes farther between two moments whose triangles are looked at, in metres. What goes through a
/// piece by [`LET`] and half of it, at any moment, is seen.
const STEP: f64 = 2.0 * LET;

/// How much sooner a part may come to a piece that a hand moved than to where its script puts it, along the
/// way of the point of the part that goes the farthest, in metres: less is not clearly worse.
const SOONER: f64 = 0.1;

/// The movements that a script gives to its own pieces, once a hand put some elsewhere, as a run would note
/// them: it puts a piece at every value of a setting, over what the script does with it. `fixed` are the
/// parts of those that have an `at`: they stay there, and only their turn and their size are left. One that
/// is only turned goes the way that it went, and not the one that it is turned to. One that has an `at` and that
/// the script takes elsewhere [stays](Noted::stays), and one of the last run that a hand gave back since does not.
pub fn once_put(moves: &mut Moves, by_hand: &Puts, fixed: &HashSet<usize>) {
    for moving in &mut moves.movements {
        moving.noted.stays.retain(|part| fixed.contains(part));
    }
    for put in &by_hand.moved {
        let Some(rest) = moves.rest.get(put.part).map(|part| part.local) else {
            continue;
        };
        // From where the hand turned it to what its script says.
        let back = Mat3::from_mat4(rest) * Mat3::from_mat4(put.local).inverse();
        // What it holds is where it was in it. What is flat is not followed.
        if put.local == rest || !back.is_finite() {
            continue;
        }
        let from = rest.w_axis.truncate();
        for moving in &mut moves.movements {
            let tracks = &mut moving.noted.tracks;
            let Ok(at) = tracks.binary_search_by_key(&put.part, |track| track.part) else {
                continue;
            };
            let is_fixed = fixed.contains(&put.part);
            let mut places = tracks[at].translations.iter();
            let stays = &mut moving.noted.stays;
            if is_fixed
                && places.any(|place| !place.abs_diff_eq(from, ONE_PLACE))
                && let Err(at) = stays.binary_search(&put.part)
            {
                stays.insert(at, put.part);
            }
            for place in &mut tracks[at].translations {
                *place = match is_fixed {
                    true => from,
                    false => from + back * (*place - from),
                };
            }
            let rest = Place::of(&rest);
            // Nothing moves it any more.
            if rest.is_some_and(|rest| tracks[at].changes(&rest) == [false; 3]) {
                tracks.remove(at);
            }
        }
    }
}

/// The movements of a model, where it is in the whole one.
pub struct Moved<'a> {
    /// The part that it is there: 0 for the whole model.
    pub part: usize,
    /// Whether it is in another mirror than alone: see
    /// [`MadeOf::is_in_a_mirror`](crate::made_of::MadeOf::is_in_a_mirror).
    pub is_mirrored: bool,
    /// None when they are not known: nothing is then said to be out of their way.
    pub moves: Option<&'a Moves>,
}

impl Moved<'_> {
    /// Where the parts are at a moment of one of its movements, in seconds from its start, once `by_hand` is
    /// put on the model, which is as it was made: for a picture, in 32 bits. None when it has no movement of
    /// that name.
    pub fn puts(
        &self,
        model: &Model,
        by_hand: &Puts,
        movement: &str,
        seconds: f32,
    ) -> Option<Puts> {
        let all = self.part..end_of(model, self.part);
        let places = self.places(model, by_hand, (movement, seconds), all)?;
        Some(Puts {
            moved: places.into_values().collect(),
            gone: by_hand.gone.clone(),
        })
    }

    /// Where these parts are at that moment, each after the one that holds it, with all that a hand put
    /// elsewhere.
    fn places(
        &self,
        model: &Model,
        by_hand: &Puts,
        (movement, seconds): (&str, f32),
        parts: impl IntoIterator<Item = usize>,
    ) -> Option<BTreeMap<usize, Put>> {
        let moves = self.moves?;
        let mut movements = moves.movements.iter();
        let noted = &movements.find(|it| it.name == movement)?.noted;
        let flip = |local: Mat4| match self.is_mirrored {
            true => flipped(local),
            false => local,
        };
        // The root of a model that is placed is where it is placed.
        let tracks = noted.at(seconds).filter(|it| it.0 > 0 || self.part == 0);
        let tracks: HashMap<usize, Mat4> = tracks.collect();
        let moved = by_hand.moved.iter().map(|put| (put.part, *put));
        let mut places: BTreeMap<usize, Put> = moved.collect();
        // The parts that the movement has elsewhere. A part comes after the one that holds it.
        let mut follow = HashSet::new();
        for part in parts {
            let own = &model.parts[part];
            let track = tracks.get(&(part - self.part));
            let is_held = own.parent.is_some_and(|parent| follow.contains(&parent));
            if track.is_none() && !is_held {
                continue;
            }
            let mut local = places.get(&part).map_or(own.local, |put| put.local);
            if let Some(track) = track {
                let rest = flip(moves.rest.get(part - self.part)?.local);
                // A piece that a hand moved goes on from there.
                local = match local == rest {
                    true => flip(*track),
                    false => local * rest.inverse() * flip(*track),
                };
            }
            let world = own.parent.map_or(Mat4::IDENTITY, |parent| {
                let put = places.get(&parent);
                put.map_or(model.parts[parent].world, |put| put.world)
            });
            let world = world * local;
            places.insert(part, Put { part, local, world });
            follow.insert(part);
        }
        Some(places)
    }

    /// The way of a part along one of its movements: the corners of a box around it with all it holds, at
    /// its start, at its end and at moments between them, `steps` in all after the first. In the order of
    /// their bits: along X, along Y, then along Z. What a hand took away is not in it. None when it draws
    /// nothing, or is not moved.
    pub fn sweeps(
        &self,
        model: &Model,
        by_hand: &Puts,
        (movement, part): (&str, usize),
        steps: usize,
    ) -> Option<Vec<[Vec3; 8]>> {
        model.parts.get(part)?;
        let put = by_hand.moved.iter().map(|put| (put.part, put.world));
        let put: HashMap<usize, Mat4> = put.collect();
        let world = |part: usize| {
            let world = put.get(&part).unwrap_or(&model.parts[part].world);
            world.as_dmat4()
        };
        let back = world(part).inverse();
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for inside in part..end_of(model, part) {
            if by_hand.gone.binary_search(&inside).is_ok() {
                continue;
            }
            let own = &model.parts[inside];
            let bounds = own.mesh.and_then(|mesh| model.meshes[mesh].bounds());
            let Some(Bounds { min, max }) = bounds else {
                continue;
            };
            let to_own = back * world(inside);
            for corner in corners_of([min.as_dvec3(), max.as_dvec3()]) {
                let place = to_own.transform_point3(corner);
                (low, high) = (low.min(place), high.max(place));
            }
        }
        if !back.is_finite() || low.cmpgt(high).any() {
            return None;
        }
        let corners = corners_of([low, high]).map(|corner| corner.as_vec3());
        let mut movements = self.moves?.movements.iter();
        let length = movements.find(|it| it.name == movement)?.noted.seconds();
        // Where it is, only what holds it says.
        let holding = holders(model, part).take_while(|it| *it >= self.part);
        let mut holding: Vec<usize> = holding.collect();
        holding.reverse();
        let at = |step: usize| {
            let seconds = length * step as f32 / steps as f32;
            let parts = holding.iter().copied();
            let places = self.places(model, by_hand, (movement, seconds), parts)?;
            let put = places.get(&part)?;
            Some(corners.map(|corner| put.world.transform_point3(corner)))
        };
        (0..=steps).map(at).collect()
    }
}

/// All the movements that are known.
pub(super) struct Ways<'a> {
    ways: Vec<Way<'a>>,
    /// Those that cannot be followed: their names, and the part of the model that declares each.
    pub dropped: Vec<(&'a str, usize)>,
}

/// Where a part that moves first goes through a piece.
pub(super) struct Hit<'a> {
    pub movement: &'a str,
    /// The part of the model that declares it.
    pub of: usize,
    pub part: usize,
    /// In seconds from the start.
    pub from: f64,
}

/// What a piece is in the way of.
#[derive(Default)]
pub(super) struct Found<'a> {
    /// For each movement, the part that comes first.
    pub first: Vec<Hit<'a>>,
    /// The parts that it is right to be in the way of, with the piece of a hand that each is in.
    pub meant: Vec<(usize, Option<usize>)>,
}

/// One movement of one occurrence.
struct Way<'a> {
    name: &'a str,
    /// The part of the model that declares it.
    of: usize,
    noted: &'a Noted,
    /// Those that hold others come first.
    movers: Vec<Mover<'a>>,
    /// The parts that have a track.
    moving: HashSet<usize>,
    /// Those that hold one.
    holding: HashSet<usize>,
}

/// A part that moves.
struct Mover<'a> {
    part: usize,
    track: &'a Track,
    is_mirrored: bool,
    /// The nearest one that holds it.
    above: Option<usize>,
    /// From what the place of the track is in to the model at rest.
    before: DMat4,
    /// From the model at rest to its own space.
    back: DMat4,
    /// From its shape to its own space: the shape of the same part at another place of its model is made once.
    shape_back: DMat4,
    /// The corners of a box around what it draws, in its own space. None when it draws nothing.
    corners: Option<[DVec3; 8]>,
    /// Its shape at rest, among the bodies.
    body: usize,
    /// The rank of the piece of a hand that it is in, or is.
    piece: Option<usize>,
    /// For each way between two moments, a box around it, and the most that a point of it goes, in metres.
    boxes: Vec<([Vec3; 2], f64)>,
}

impl<'a> Ways<'a> {
    /// Adds the shapes of what moves to the bodies: those that are at rest are judged before.
    pub fn of(space: &mut Space<'_>, moved: &[Moved<'a>]) -> Result<Self, Cut> {
        let pieces = space.bodies.iter();
        let pieces = pieces.filter_map(|body| Some((body.part, body.rank?)));
        let mut making = Making {
            pieces: pieces.collect(),
            boxes: HashMap::new(),
            bodies: HashMap::new(),
            forms: Vec::new(),
        };
        let (mut ways, mut dropped) = (Vec::new(), Vec::new());
        for it in moved {
            for moving in it.moves.into_iter().flat_map(|moves| &moves.movements) {
                match making.way(space, it, moving)? {
                    Some(way) => ways.push(way),
                    None => dropped.push((moving.name.as_str(), it.part)),
                }
            }
        }
        Ok(Self { ways, dropped })
    }

    /// What a piece is in the way of. `is_meant` answers for a part that moves, and for the piece that it
    /// is in.
    pub fn judge(
        &self,
        space: &mut Space<'_>,
        piece: usize,
        is_meant: &dyn Fn(usize, Option<usize>) -> bool,
    ) -> Result<Found<'a>, Cut> {
        let mut found = Found::default();
        for way in &self.ways {
            space.work.look()?;
            // It is not at rest: this movement has it elsewhere.
            if way.moves(space.model, space.bodies[piece].part) {
                continue;
            }
            let mut first: Option<(usize, f64)> = None;
            for (at, mover) in way.movers.iter().enumerate() {
                let is_meant = is_meant(mover.part, mover.piece);
                let known = first.map_or(f64::INFINITY, |it| it.1);
                let until = if is_meant { f64::INFINITY } else { known };
                let Some(from) = way.meets(space, (piece, When::Now), at, until)? else {
                    continue;
                };
                // What it goes through at rest is said already. It is asked of the part alone: what holds
                // it may have more, that does not move.
                if way.is_through_at_rest(space, piece, at)? {
                    continue;
                }
                if is_meant {
                    found.meant.push((mover.part, mover.piece));
                } else if from < known && !way.was_met(space, piece, at, from)? {
                    first = Some((mover.part, from));
                }
            }
            found.first.extend(first.map(|(part, from)| Hit {
                movement: way.name,
                of: way.of,
                part,
                from,
            }));
        }
        Ok(found)
    }
}

/// What is known once for all the movements.
struct Making {
    /// The ranks of the pieces of a hand, by their parts.
    pieces: HashMap<usize, usize>,
    /// Around each mesh, in its own space.
    boxes: HashMap<usize, Option<Bounds>>,
    /// Those of what moves, by its part and what it draws: two movements may move the same. With what takes
    /// their shape to the own space of that part.
    bodies: HashMap<(usize, Vec<usize>), (usize, DMat4)>,
    /// Their forms: what each of the parts draws, and where in the own space of the one that moves. A model that
    /// is placed several times moves the same form: it has one shape, with what takes it to the own space of
    /// the part that it was made of.
    forms: Vec<(Form, usize, DMat4)>,
}

/// The meshes that a part that moves draws, each where it is in its own space.
type Form = Vec<(usize, DMat4)>;

/// Two places in a part that are so near are one, in metres: far under how exact places are.
const SAME_FORM: f64 = 1e-6;

impl Making {
    /// None when a place cannot be undone, as that of what is flat.
    fn way<'a>(
        &mut self,
        space: &mut Space<'_>,
        moved: &Moved<'a>,
        moving: &'a Moving,
    ) -> Result<Option<Way<'a>>, Cut> {
        let Some(moves) = moved.moves else {
            return Ok(None);
        };
        let model = space.model;
        let (start, end) = (moved.part, end_of(model, moved.part));
        space.work.looks += (end - start) / PASSED;
        space.work.look()?;
        let mut way = Way {
            name: &moving.name,
            of: moved.part,
            noted: &moving.noted,
            movers: Vec::with_capacity(moving.noted.tracks.len()),
            moving: HashSet::new(),
            holding: HashSet::new(),
        };
        // They are in the order of the parts.
        let mut tracks = moving.noted.tracks.iter().peekable();
        // For each part, what moves it, and for each of these what it draws.
        let mut movers: Vec<Option<usize>> = Vec::with_capacity(end - start);
        let mut drawn: Vec<Vec<usize>> = Vec::new();
        for part in start..end {
            let own = &model.parts[part];
            let parent = own.parent.filter(|_| part > start);
            let mut mover = parent.and_then(|parent| movers[parent - start]);
            let track = tracks.next_if(|it| it.part == part - start);
            // The root of a model that is placed is where it is placed: a build leaves its movement out.
            if let Some(track) = track.filter(|it| it.part > 0 || moved.part == 0) {
                let mut rest = moves.rest[track.part].local;
                if moved.is_mirrored {
                    rest = flipped(rest);
                }
                // The root is where it is placed, over the place that its script gives it.
                let before = own.world.as_dmat4() * rest.as_dmat4().inverse();
                let back = own.world.as_dmat4().inverse();
                if !before.is_finite() || !back.is_finite() {
                    return Ok(None);
                }
                way.movers.push(Mover {
                    part,
                    track,
                    is_mirrored: moved.is_mirrored,
                    above: mover,
                    before,
                    back,
                    shape_back: back,
                    corners: None,
                    body: 0,
                    piece: holders(model, part).find_map(|it| self.pieces.get(&it).copied()),
                    boxes: Vec::new(),
                });
                mover = Some(way.movers.len() - 1);
                drawn.push(Vec::new());
                way.moving.insert(part);
                way.holding.extend(holders(model, part).skip(1));
            }
            if let Some(mover) = mover.filter(|_| own.mesh.is_some()) {
                drawn[mover].push(part);
            }
            movers.push(mover);
        }
        for (at, parts) in drawn.into_iter().enumerate() {
            self.draw(space, &mut way.movers[at], parts);
            let count = moving.noted.times.len().saturating_sub(1);
            for moment in 0..count {
                space.work.look()?;
                let far = way.farthest(at, moment);
                // Never cut in two enough: numbers too large to be followed.
                if !far.is_finite() {
                    return Ok(None);
                }
                let around = way.around(at, moment, [0.0, 1.0], far);
                way.movers[at]
                    .boxes
                    .extend(around.map(|around| (around, far)));
            }
        }
        Ok(Some(way))
    }

    /// Notes what a part that moves draws.
    fn draw(&mut self, space: &mut Space<'_>, mover: &mut Mover<'_>, parts: Vec<usize>) {
        let model = space.model;
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for &part in &parts {
            let own = &model.parts[part];
            let Some(mesh) = own.mesh else { continue };
            let bounds = self.boxes.entry(mesh);
            let bounds = bounds.or_insert_with(|| model.meshes[mesh].bounds());
            let Some(Bounds { min, max }) = *bounds else {
                continue;
            };
            let to_own = mover.back * own.world.as_dmat4();
            for corner in corners_of([min.as_dvec3(), max.as_dvec3()]) {
                let place = to_own.transform_point3(corner);
                (low, high) = (low.min(place), high.max(place));
            }
        }
        if low.cmpgt(high).any() {
            return;
        }
        mover.corners = Some(corners_of([low, high]));
        let key = (mover.part, parts);
        let known = self.bodies.get(&key).copied();
        let (body, shape_back) = known.unwrap_or_else(|| {
            let drawn = key.1.iter().filter_map(|&part| {
                let own = &model.parts[part];
                Some((own.mesh?, mover.back * own.world.as_dmat4()))
            });
            let form: Form = drawn.collect();
            // A mirror is not a place.
            let is_mirrored = |back: &DMat4| back.determinant() < 0.0;
            let mut forms = self.forms.iter();
            let same = forms.find(|(known, _, back)| {
                is_same_form(known, &form) && is_mirrored(back) == is_mirrored(&mover.back)
            });
            let known = same.map(|(_, body, back)| (*body, *back));
            let known = known.unwrap_or_else(|| {
                space.bodies.push(Body {
                    parts: key.1.clone(),
                    ..Body::of(mover.part, None)
                });
                let body = space.bodies.len() - 1;
                self.forms.push((form, body, mover.back));
                (body, mover.back)
            });
            self.bodies.insert(key, known);
            known
        });
        (mover.body, mover.shape_back) = (body, shape_back);
    }
}

impl Way<'_> {
    /// Whether it moves a part, what holds it, or something in it.
    fn moves(&self, model: &Model, part: usize) -> bool {
        self.holding.contains(&part) || holders(model, part).any(|it| self.moving.contains(&it))
    }

    /// From the own space of a part to the model, at a share of the way from a moment to the next.
    fn place(&self, mover: usize, moment: usize, share: f64) -> DMat4 {
        let it = &self.movers[mover];
        let mut local = it.track.place(moment, share as f32).matrix();
        if it.is_mirrored {
            local = flipped(local);
        }
        let place = it.before * local.as_dmat4();
        match it.above {
            Some(above) => self.place(above, moment, share) * self.movers[above].back * place,
            None => place,
        }
    }

    /// The most that a point of a part goes from a moment to the next, in metres: what each one that
    /// moves it adds, from the nearest to the farthest. It is never less than the way that is gone.
    fn farthest(&self, mover: usize, moment: usize) -> f64 {
        let corners = self.movers[mover].corners.iter().flatten();
        // From the pivot of the one that is looked at.
        let mut reach = corners.map(|corner| corner.length()).fold(0.0, f64::max);
        let mut far = 0.0;
        let mut next = Some(mover);
        while let Some(at) = next {
            let it = &self.movers[at];
            let [one, other] = [moment, moment + 1].map(|moment| it.track.place(moment, 0.0));
            let longest = |scale: Vec3| f64::from(scale.abs().max_element());
            let size = longest(one.scale).max(longest(other.scale));
            let turned = angle_between(one.rotation, other.rotation);
            let moved = f64::from(one.translation.distance(other.translation));
            far = size * far
                + moved
                + turned * size * reach
                + longest(other.scale - one.scale) * reach;
            let pivot = one.translation.length().max(other.translation.length());
            reach = f64::from(pivot) + size * reach;
            let out = match it.above {
                Some(above) => self.movers[above].back * it.before,
                None => it.before,
            };
            let size = stretch(&out);
            far *= size;
            reach = out.w_axis.truncate().length() + size * reach;
            next = it.above;
        }
        far
    }

    /// A box around a part between two shares of the way from a moment to the next, on which no point of
    /// it goes farther than `far`. None when it draws nothing.
    fn around(
        &self,
        mover: usize,
        moment: usize,
        [from, to]: [f64; 2],
        far: f64,
    ) -> Option<[Vec3; 2]> {
        let corners = self.movers[mover].corners.as_ref()?;
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for share in [from, to] {
            let place = self.place(mover, moment, share);
            for corner in corners {
                let corner = place.transform_point3(*corner);
                (low, high) = (low.min(corner), high.max(corner));
            }
        }
        // A point is never farther than this from where it is at one of the two ends.
        let more = DVec3::splat(far * (to - from) / 2.0);
        Some([(low - more).as_vec3(), (high + more).as_vec3()])
    }

    /// When a part first goes through a piece, where it is then, in seconds from the start. What comes from
    /// `until` on is not looked for.
    fn meets(
        &self,
        space: &mut Space<'_>,
        (piece, when): (usize, When),
        mover: usize,
        until: f64,
    ) -> Result<Option<f64>, Cut> {
        let Some(Bounds { min, max }) = space.bodies[piece].bounds(when) else {
            return Ok(None);
        };
        let is_far = |around: [Vec3; 2]| gap(around, [min, max]) > 0.0;
        let boxes = &self.movers[mover].boxes;
        space.work.looks += boxes.len() / PASSED;
        for (moment, &(around, far)) in boxes.iter().enumerate() {
            if is_far(around) {
                continue;
            }
            let [start, end] =
                [moment, moment + 1].map(|moment| f64::from(self.noted.times[moment]));
            if start >= until {
                break;
            }
            let is_last = moment + 1 == boxes.len();
            // The soonest comes last, to be looked at first.
            let mut next = vec![[0.0, 1.0]];
            while let Some([from, to]) = next.pop() {
                space.work.look()?;
                if self
                    .around(mover, moment, [from, to], far)
                    .is_none_or(is_far)
                {
                    continue;
                }
                if far * (to - from) > STEP {
                    let half = (from + to) / 2.0;
                    next.extend([[half, to], [from, half]]);
                    continue;
                }
                // Its end is the start of the next one.
                let end_too = (is_last && to == 1.0).then_some(to);
                for share in iter::once(from).chain(end_too) {
                    if self.goes_through(space, (piece, when), mover, moment, share)? {
                        return Ok(Some(start + (end - start) * share));
                    }
                }
            }
        }
        Ok(None)
    }

    fn goes_through(
        &self,
        space: &mut Space<'_>,
        piece: (usize, When),
        mover: usize,
        moment: usize,
        share: f64,
    ) -> Result<bool, Cut> {
        let now = self.place(mover, moment, share) * self.movers[mover].shape_back;
        self.crosses(space, piece, mover, now)
    }

    /// Whether the script has a piece that a hand moved in the way of the same part already, and the part
    /// comes to it now sooner by [`SOONER`] at most: it is not said again. Only of a part that the script
    /// puts where it is: no piece of a hand holds it.
    fn was_met(
        &self,
        space: &mut Space<'_>,
        piece: usize,
        mover: usize,
        from: f64,
    ) -> Result<bool, Cut> {
        let body = &space.bodies[piece];
        if !body.is_moved || body.is_added || self.movers[mover].piece.is_some() {
            return Ok(false);
        }
        let before = self.meets(space, (piece, When::ByScript), mover, f64::INFINITY)?;
        Ok(before.is_some_and(|before| self.gone(mover, [from, before]) <= SOONER))
    }

    /// The most that a point of a part goes between two times, in seconds from the start: nothing when the
    /// second one is sooner.
    fn gone(&self, mover: usize, [from, to]: [f64; 2]) -> f64 {
        let times = &self.noted.times;
        let mut gone = 0.0;
        for (moment, &(_, far)) in self.movers[mover].boxes.iter().enumerate() {
            let [start, end] = [moment, moment + 1].map(|moment| f64::from(times[moment]));
            let shared = end.min(to) - start.max(from);
            if shared > 0.0 && end > start {
                gone += far * shared / (end - start);
            }
        }
        gone
    }

    /// Whether a part goes through a piece where it is at rest.
    fn is_through_at_rest(
        &self,
        space: &mut Space<'_>,
        piece: usize,
        mover: usize,
    ) -> Result<bool, Cut> {
        let it = &self.movers[mover];
        if it.shape_back == it.back {
            return Ok(space.through(piece, it.body, When::Now)?.is_some());
        }
        let rest = space.model.parts[it.part].world.as_dmat4() * it.shape_back;
        self.crosses(space, (piece, When::Now), mover, rest)
    }

    /// Whether a part goes through a piece, where that is, once the shape of the part is put so in the model.
    fn crosses(
        &self,
        space: &mut Space<'_>,
        (piece, when): (usize, When),
        mover: usize,
        now: DMat4,
    ) -> Result<bool, Cut> {
        let body = self.movers[mover].body;
        // From where it is back to its shape.
        let undone = now.inverse();
        if !undone.is_finite() {
            return Ok(false);
        }
        space.look_at(piece, when)?;
        space.look_at(body, When::Now)?;
        let shapes = [(piece, when), (body, When::Now)];
        let shapes = shapes.map(|(at, when)| space.bodies[at].shape(when));
        let [Some(one), Some(two)] = shapes else {
            return Ok(false);
        };
        if one.faces.is_empty() || one.frame.put(&undone).way_out(&two.frame) <= LET {
            return Ok(false);
        }
        // One of them is copied at each moment: the lighter one, or a heavy piece would take all the work. Not
        // when no triangles are near: what comes whole into the other one comes near it first, and only the
        // first moment is said.
        let deep = if one.faces.len() <= two.faces.len() {
            if !two.is_near(one, &undone, &mut space.work)? {
                return Ok(false);
            }
            let one = one.put(&undone, &mut space.work)?;
            one.through(two, &mut space.work)?
        } else {
            if !one.is_near(two, &now, &mut space.work)? {
                return Ok(false);
            }
            let two = two.put(&now, &mut space.work)?;
            one.through(&two, &mut space.work)?
        };
        Ok(deep.is_some())
    }
}

/// Whether two parts that move draw the same meshes at the same places of their own spaces.
fn is_same_form(one: &[(usize, DMat4)], other: &[(usize, DMat4)]) -> bool {
    let mut both = one.iter().zip(other);
    let is_same = |((one, at), (other, there)): (&(usize, DMat4), &(usize, DMat4))| {
        one == other && at.abs_diff_eq(*there, SAME_FORM)
    };
    one.len() == other.len() && both.all(is_same)
}

/// The shortest turn from one to the other. A cosine in 32 bits does not tell a small one from none.
fn angle_between(one: Quat, other: Quat) -> f64 {
    let (one, other) = (one.as_dquat(), other.as_dquat());
    // Both are one turn: the nearer one.
    let apart = (one - other).length().min((one + other).length());
    4.0 * (apart / 2.0).min(1.0).asin()
}

/// A part, then those that hold it.
fn holders(model: &Model, part: usize) -> impl Iterator<Item = usize> + '_ {
    iter::successors(Some(part), move |&part| model.parts[part].parent)
}

pub(super) fn corners_of([low, high]: [DVec3; 2]) -> [DVec3; 8] {
    [0, 1, 2, 3, 4, 5, 6, 7].map(|at: usize| {
        let side = |axis: usize| match at >> axis & 1 {
            0 => low[axis],
            _ => high[axis],
        };
        DVec3::new(side(0), side(1), side(2))
    })
}

/// How many times longer a length may be once it is put by this. It is exact for turns and sizes along the
/// axes, and never too short for the others.
fn stretch(by: &DMat4) -> f64 {
    let own = DMat3::from_mat4(*by);
    let square = own.transpose() * own;
    let rows = [square.x_axis, square.y_axis, square.z_axis];
    let longest = rows.map(|row| row.abs().element_sum());
    longest.into_iter().fold(0.0, f64::max).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_of_a_twentieth_of_a_degree_is_measured() {
        let turn = 0.05_f32.to_radians();
        let (one, other) = (Quat::IDENTITY, Quat::from_rotation_y(turn));
        for other in [other, -other] {
            let share = angle_between(one, other) / f64::from(turn);
            assert!((share - 1.0).abs() < 0.01, "{share}");
        }
        assert_eq!(angle_between(other, other), 0.0);
    }
}
