//! The pieces of the shapes of one part, each broken alone, settled with each other: see `docs/broken.md`.
//!
//! An engine collides the envelopes, and two that begin in each other are pushed apart at once. So where
//! two of them go into each other, the shallowest cut that parts them is taken off one of the two. An
//! envelope that would lose more than a fifth is not cut: the two are one piece, with one envelope. What is
//! drawn is never cut.
//!
//! All goes by the ranks of the pieces, in 64 bits, so every machine finds the same.

use std::collections::BTreeMap;

use glam::DVec3;

use super::cells::Plane;
use super::{Measure, last_of, measure, rounded};
use crate::model::{self, NotConvex, Surface, convex};

/// The share of its envelope that a piece keeps at least, all its cuts counted.
const KEPT: f64 = 0.8;
/// A shape that stays whole, and that is under this share of the mean volume of the pieces, goes with what it
/// touches the most, as a bolt.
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

pub(super) struct Touch {
    pub pieces: [u32; 2],
    pub area: f64,
    pub centre: [f64; 3],
    /// From the first to the second.
    pub way: [f64; 3],
}

/// None once `go_on` says no. `loose` is in the order of the shapes, then of their pieces.
///
/// Two pieces of one shape are not compared, as they fit already, unless one of them went with a piece of
/// another shape.
pub(super) fn settled(
    loose: &[Loose],
    go_on: &dyn Fn() -> bool,
) -> Option<Result<Settled, NotConvex>> {
    match settle(loose, go_on) {
        Err(NotConvex::Stopped) => None,
        made => Some(made),
    }
}

fn settle(loose: &[Loose], go_on: &dyn Fn() -> bool) -> Result<Settled, NotConvex> {
    let mut touches = touches_of(loose, go_on)?;
    let carriers = carriers(loose, &touches);
    let mut bodies = Vec::new();
    for (rank, one) in (0_u32..).zip(loose) {
        if carriers[rank as usize].is_some() {
            continue;
        }
        let ranks = (0_u32..).zip(&carriers);
        let holds = ranks.filter(|&(it, carrier)| it == rank || *carrier == Some(rank));
        bodies.push(Body {
            holds: holds.map(|(it, _)| it).collect(),
            shape: Some(one.shape),
            envelope: one.envelope.clone(),
            hull: Hull::new(one.envelope),
            centre: DVec3::from_array(one.centre),
        });
    }
    // A bolt may be before what it goes with.
    bodies.sort_by_key(|body| body.holds[0]);
    // It ends: each time but the last, two bodies at least became one, and one alone is in no other.
    let envelopes = loop {
        let mut one: Vec<u32> = (0..bodies.len() as u32).collect();
        let cuts = cut_apart(&bodies, &mut one, go_on)?;
        if are_apart(&one) {
            let envelopes = envelopes_of(&bodies, &cuts, go_on)?;
            // The proof, on what is given and not on what it was made from.
            let hulls: Vec<Hull> = envelopes.iter().map(Hull::new).collect();
            let shapes = bodies.iter().map(|body| body.shape);
            for pair in near(hulls.iter().zip(shapes), 0.0, go_on)? {
                goes_on(go_on)?;
                if go_in(pair.map(|at| &hulls[at]), MOST) {
                    join(&mut one, pair);
                }
            }
            if are_apart(&one) {
                break envelopes;
            }
        }
        // All is cut again from what it was: a cut may have been for a body that is no longer there.
        bodies = joined(bodies, &one, loose, &carriers, go_on)?;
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

fn goes_on(go_on: &dyn Fn() -> bool) -> Result<(), NotConvex> {
    match go_on() {
        true => Ok(()),
        false => Err(NotConvex::Stopped),
    }
}

/// What touches what across two shapes, by the ranks of the loose pieces, before anything is cut.
fn touches_of(loose: &[Loose], go_on: &dyn Fn() -> bool) -> Result<Vec<Touch>, NotConvex> {
    let hulls: Vec<Hull> = loose.iter().map(|it| Hull::new(it.envelope)).collect();
    let shapes = loose.iter().map(|it| Some(it.shape));
    let mut touches = Vec::new();
    for pair in near(hulls.iter().zip(shapes), TOUCH, go_on)? {
        goes_on(go_on)?;
        touches.extend(touch(pair, pair.map(|at| &hulls[at])));
    }
    Ok(touches)
}

/// What two pieces share once one is brought a [`TOUCH`] nearer, across the plane that parts them the best:
/// its area is seen along that plane.
fn touch(pair: [usize; 2], [one, other]: [&Hull; 2]) -> Option<Touch> {
    let of_one = one.planes.iter();
    let of_one = of_one.map(|&(way, far)| (far - other.least(way), way));
    let of_other = other.planes.iter();
    let of_other = of_other.map(|&(way, far)| (far - one.least(way), -way));
    let (into, way) = of_one
        .chain(of_other)
        .min_by_key(|&(into, _)| in_steps(into))?;
    if into < -TOUCH {
        return None;
    }
    let nearer = other.planes.iter();
    let nearer = nearer.map(|&(side, far)| (side, far - side.dot(way) * TOUCH));
    let shared = one.within(nearer)?;
    // Seen along the way, from both sides.
    let twice = shared.triangles().map(|[a, b, c]| {
        let across = (b - a).cross(c - a) / 2.0;
        across.dot(way).abs()
    });
    let area = twice.sum::<f64>() / 2.0;
    // Back by a half of what it was brought nearer: half way between the two faces.
    let centre = shared.measure().centre + way * (TOUCH / 2.0);
    (area > LEAST_AREA).then(|| Touch {
        pieces: pair.map(|at| at as u32),
        area,
        centre: centre.to_array(),
        way: way.to_array(),
    })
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
fn carriers(loose: &[Loose], touches: &[Touch]) -> Vec<Option<u32>> {
    let whole: f64 = loose.iter().map(|it| it.volume).sum();
    let least = SMALL * whole / loose.len() as f64;
    let is_small = |rank: u32| {
        let it = &loose[rank as usize];
        it.is_whole && it.volume < least
    };
    let mut carriers = vec![None; loose.len()];
    for (rank, carrier) in (0_u32..).zip(&mut carriers) {
        if !is_small(rank) {
            continue;
        }
        let mut most = 0.0;
        for touch in touches {
            let to = match touch.pieces {
                [one, other] if one == rank => other,
                [one, other] if other == rank => one,
                _ => continue,
            };
            if touch.area > most && !is_small(to) {
                most = touch.area;
                *carrier = Some(to);
            }
        }
    }
    carriers
}

/// What is one piece so far.
struct Body {
    /// The ranks of what it holds, in their order.
    holds: Vec<u32>,
    /// None once it is of several, what it carries left out.
    shape: Option<u32>,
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
    go_on: &dyn Fn() -> bool,
) -> Result<Vec<Option<Hull>>, NotConvex> {
    let mut cuts: Vec<Option<Hull>> = vec![None; bodies.len()];
    let all = bodies.iter().map(|body| (&body.hull, body.shape));
    // A cut only takes away: two that are parted stay so, and each pair is looked at once.
    for pair in near(all, 0.0, go_on)? {
        goes_on(go_on)?;
        let [first, second] = pair.map(|at| last_of(one, at as u32));
        let now = pair.map(|at| cuts[at].as_ref().unwrap_or(&bodies[at].hull));
        if first == second || !go_in(now, PARTED) {
            continue;
        }
        let wholes = pair.map(|at| bodies[at].hull.measure().volume);
        match least_cut(now, wholes) {
            Some((which, left)) => cuts[pair[which]] = Some(left),
            None => join(one, pair),
        }
    }
    Ok(cuts)
}

/// The shallowest cut that parts two hulls, by a face of one of them, and that leaves enough of the other one:
/// which of the two it cuts, and what is left of it.
fn least_cut(hulls: [&Hull; 2], wholes: [f64; 2]) -> Option<(usize, Hull)> {
    let mut found = Vec::new();
    for (own, cut) in [(0, 1), (1, 0)] {
        for &(way, far) in &hulls[own].planes {
            let into = far - hulls[cut].least(way);
            found.push((in_steps(into), cut, way, far));
        }
    }
    // Those that are as deep stay in their order.
    found.sort_by_key(|&(into, ..)| into);
    found.into_iter().find_map(|(_, cut, way, far)| {
        let left = hulls[cut].clone().behind(-way, -far)?;
        (left.measure().volume >= KEPT * wholes[cut]).then_some((cut, left))
    })
}

/// A depth in tenths of a thousandth of a millimetre, so that two that differ by a rounding are as deep.
fn in_steps(into: f64) -> i64 {
    (into * 1e7).round() as i64
}

/// Whether two hulls are in each other by more than `most`. It misses none: two are told to be apart where they
/// share nothing, or where one has no more than that to go to be out of a face of the other one. Two that
/// cross by their edges alone, by less than that, are told to be in each other.
fn go_in([one, other]: [&Hull; 2], most: f64) -> bool {
    let is_deep = |own: &Hull, beyond: &Hull| {
        let mut planes = own.planes.iter();
        planes.all(|&(way, far)| far - beyond.least(way) > most)
    };
    is_deep(one, other) && is_deep(other, one) && one.within(other.planes.iter().copied()).is_some()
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
    go_on: &dyn Fn() -> bool,
) -> Result<Vec<Surface>, NotConvex> {
    let envelopes = bodies.iter().zip(cuts).map(|(body, cut)| match cut {
        Some(left) => around(left.corners.iter().copied(), body.centre, go_on),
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
    go_on: &dyn Fn() -> bool,
) -> Result<Vec<Body>, NotConvex> {
    let mut groups: BTreeMap<u32, Vec<Body>> = BTreeMap::new();
    for (at, body) in (0_u32..).zip(bodies) {
        groups.entry(last_of(one, at)).or_default().push(body);
    }
    let groups = groups.into_values();
    groups
        .map(|group| one_body(group, loose, carriers, go_on))
        .collect()
}

/// Some bodies as one. What they were cut to is not looked at.
fn one_body(
    group: Vec<Body>,
    loose: &[Loose],
    carriers: &[Option<u32>],
    go_on: &dyn Fn() -> bool,
) -> Result<Body, NotConvex> {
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
    let envelope = around(places.map(|it| it.as_dvec3()), centre, go_on)?;
    Ok(Body {
        holds,
        // Two of one shape are never joined but through another one.
        shape: None,
        hull: Hull::new(&envelope),
        envelope,
        centre,
    })
}

/// The envelope around some places. It is found from the centre of what it holds, as that of a piece.
fn around(
    places: impl Iterator<Item = DVec3>,
    centre: DVec3,
    go_on: &dyn Fn() -> bool,
) -> Result<Surface, NotConvex> {
    let points = model::Mesh {
        name: String::new(),
        surfaces: vec![Surface {
            positions: places.map(|it| (it - centre).as_vec3()).collect(),
            ..Surface::default()
        }],
    };
    let form = convex(&points, go_on)?;
    let mut envelope = form.surfaces.into_iter().next().unwrap_or_default();
    for position in &mut envelope.positions {
        *position = rounded(centre + position.as_dvec3());
    }
    Ok(envelope)
}

/// The pairs whose boxes are `by` from each other or nearer, but those of one shape, in the order of their
/// ranks. The boxes are sorted along X: most of those that are far are never looked at.
fn near<'a>(
    hulls: impl Iterator<Item = (&'a Hull, Option<u32>)>,
    by: f64,
    go_on: &dyn Fn() -> bool,
) -> Result<Vec<[usize; 2]>, NotConvex> {
    let boxes: Vec<([DVec3; 2], Option<u32>)> =
        hulls.map(|(hull, shape)| (hull.ends(), shape)).collect();
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    let start = |at: usize| boxes[at].0[0].x;
    order.sort_by(|&one, &other| start(one).total_cmp(&start(other)));
    let mut pairs = Vec::new();
    for (at, &one) in order.iter().enumerate() {
        goes_on(go_on)?;
        let ([low, high], shape) = boxes[one];
        for &other in &order[at + 1..] {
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
        let place = |at: u32| envelope.positions[at as usize].as_dvec3();
        let triangles = envelope.triangles.iter();
        let faces: Vec<Vec<DVec3>> = triangles.map(|it| it.map(place).to_vec()).collect();
        // A corner is there once for each of its faces.
        let mut corners: Vec<DVec3> = envelope.positions.iter().map(|it| it.as_dvec3()).collect();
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
                let far = corners.iter().map(|it| it.dot(way));
                planes.push((way, far.fold(f64::NEG_INFINITY, f64::max)));
            }
        }
        Self {
            corners,
            faces,
            planes,
        }
    }

    /// The lowest and the highest corner of its box.
    fn ends(&self) -> [DVec3; 2] {
        let around = [DVec3::INFINITY, DVec3::NEG_INFINITY];
        let corners = self.corners.iter();
        corners.fold(around, |[low, high], &it| [low.min(it), high.max(it)])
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
    fn within(&self, planes: impl IntoIterator<Item = Plane>) -> Option<Self> {
        let mut planes = planes.into_iter();
        planes.try_fold(self.clone(), |left, (way, far)| left.behind(way, far))
    }

    /// What is behind a plane, closed there. None when nothing is.
    fn behind(mut self, way: DVec3, far: f64) -> Option<Self> {
        let off = |place: DVec3| place.dot(way) - far;
        if self.corners.iter().all(|&it| off(it) <= ON_PLANE) {
            return Some(self);
        }
        if self.corners.iter().all(|&it| off(it) >= -ON_PLANE) {
            return None;
        }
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
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::super::{Form, Piece, Pieces, seed_of};
    use super::*;
    use crate::solids::{Axis, Budget, Detail, Solid, cuboid, extruded, turned};

    /// More than any shape of these tests: each stays whole.
    const WHOLE: f64 = 10.0;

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
            let made = settle(&loose, &|| true).expect("envelopes that an engine takes");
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

    /// The shape that all of a piece is of.
    fn shape_of(loose: &[Loose], piece: &[u32]) -> Option<u32> {
        let mut shapes = piece.iter().map(|&it| loose[it as usize].shape);
        let first = shapes.next();
        first.filter(|&first| shapes.all(|it| it == first))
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
                let shapes = [at, other].map(|it| shape_of(loose, &made.pieces[it]));
                let is_one_shape = shapes[0].is_some() && shapes[0] == shapes[1];
                assert!(
                    is_one_shape || !go_in([one, beyond], MOST),
                    "{what}: {at} and {other}"
                );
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
            let whole = around(places, centre, &|| true).expect("an envelope");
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
    fn a_hundred_boxes_are_settled_in_any_order() {
        for seed in 0..10 {
            let shapes: Vec<Solid> = (0..100)
                .map(|rank| {
                    let share = |what: &str| {
                        let whole = seed_of(seed, &format!("{rank} {what}"));
                        whole as f64 / (1_u64 << 53) as f64
                    };
                    let size = ["width", "height", "depth"].map(|it| 0.1 + 0.4 * share(it));
                    let at = ["x", "y", "z"].map(|it| 3.0 * share(it));
                    let axis = [Axis::X, Axis::Y, Axis::Z][rank % 3];
                    let turned = block(size, [0.0; 3]).turned(axis, 180.0 * share("turn"));
                    turned.and_then(|it| it.moved(at)).expect("a box")
                })
                .collect();
            let mut alone = Alone::new(&shapes, WHOLE, seed);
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
        let made = settled(&alone.loose(), &|| true).expect("nobody stopped it");
        assert!(matches!(made, Err(NotConvex::TooManyCorners(_))));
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
        assert!(settled(&loose, &count).is_some());
        let all = asked.get();
        for most in [0, 1, all / 2, all - 1] {
            let left = Cell::new(most);
            let go_on = || {
                let is_left = left.get() > 0;
                left.set(left.get().max(1) - 1);
                is_left
            };
            assert!(settled(&loose, &go_on).is_none(), "{most} of {all}");
        }
    }
}
