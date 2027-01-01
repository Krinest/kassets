//! The movements of a model as the animations of its FBX: a stack for each, under its name, whose
//! keys are the moments that were noted, and more where three angles would leave the way of a turn.
//! See `docs/movements.md`.

use std::f64::consts::TAU;

use glam::{DMat3, DMat4, DVec3};

use super::place;
use super::records::{Record, record};
use super::{CENTIMETRES, WriteError, link, named_as, properties};
use crate::Model;
use crate::motions::{Clip, Track};
use crate::report::quoted;
use crate::solids::grouped;

/// Ticks of an FBX in a second.
const KTIME: f64 = 46_186_158_000.0;

/// How far, in metres, a corner of the box of a part may be from where [`Noted::at`] puts it, between
/// two keys: a tenth of the 1 mm that the noting allows, so that what an FBX plays stays within what
/// was noted.
///
/// [`Noted::at`]: crate::motions::Noted::at
const TOLERANCE: f64 = 1e-4;

/// What is let through beside, for each metre of a corner from the origin: the turns are noted in 32
/// bits, and a kilometre away their last bits alone are a tenth of a millimetre. No key is nearer.
const ROUNDING: f64 = 1e-6;

/// The way between two keys is looked at in so many even steps.
const STEPS: u32 = 8;

/// Keys closer than this, in seconds, are not parted any more: a turn that its angles follow so
/// badly is rare enough that it is written as it is.
const SHORTEST: f64 = 1e-7;

/// The most keys of a movement: past them, it is refused rather than written with turns that are not
/// its own.
const MOST_KEYS: usize = 100_000;

/// Closer than this to a quarter turn around Y, the turns around X and Z are around one axis: the one
/// around Z is kept from the key before.
const POLE: f64 = 1e-6;

/// What a place made again from a matrix may differ by in its last bits, and is no change, as in a
/// GLB.
const NOISE: f64 = 1e-6;

/// What the flags of a key say: a straight line to the next one.
const LINEAR: i32 = 0x4;

/// The objects of the animations, and what is not written of them.
#[derive(Default)]
pub(super) struct Animations {
    pub stacks: Vec<Record>,
    pub layers: Vec<Record>,
    pub nodes: Vec<Record>,
    pub curves: Vec<Record>,
    pub links: Vec<Record>,
    pub lost: Vec<String>,
}

/// Which of the three properties of a part a movement writes: those that are anywhere other than
/// where the part is at rest in the file.
struct Written {
    moved: bool,
    turned: bool,
    sized: bool,
}

/// A key: at a share of the way from a moment to the next, and the angles of each part that turns.
struct Key {
    at: usize,
    share: f64,
    /// In radians, by track.
    angles: Vec<DVec3>,
}

/// `objects` are the numbers of the parts in the file, and `last` that of its last object: those of
/// the animations come after it, so that the others are the same as without them.
pub(super) fn animations(
    clips: &[Clip],
    model: &Model,
    objects: &[i64],
    last: &mut i64,
) -> Result<Animations, WriteError> {
    let mut next = || {
        *last += 1;
        *last
    };
    let mut made = Animations::default();
    for clip in clips {
        let noted = &clip.noted;
        let name = quoted(&clip.name);
        let wrong = |what: &str| WriteError::Model(format!("the movement {name} {what}"));
        let count = noted.times.len();
        // At rest, as the file says it, by track.
        let mut rests: Vec<[DVec3; 3]> = Vec::with_capacity(noted.tracks.len());
        let mut written: Vec<Written> = Vec::with_capacity(noted.tracks.len());
        for track in &noted.tracks {
            let (Some(part), Some(_)) = (model.parts.get(track.part), objects.get(track.part))
            else {
                return Err(wrong("moves a part that is not there"));
            };
            let is_whole = count > 0
                && track.translations.len() == count
                && track.rotations.len() == count
                && (track.scales.len() == 1 || track.scales.len() == count);
            if !is_whole {
                return Err(wrong("has a part without a place at each moment"));
            }
            let rest = place::values(part)?;
            written.push(written_of(track, &rest));
            rests.push(rest);
        }
        let is_moved = |it: &Written| it.moved || it.turned || it.sized;
        if !written.iter().any(is_moved) {
            made.lost.push(format!(
                "the movement {name} moves nothing that is written{}: it has no clip",
                noted.why_still(model)
            ));
            continue;
        }
        let keys = keys(model, &noted.tracks, &written, &rests, &noted.times).ok_or_else(|| {
            wrong(&format!(
                "turns in a way that takes more than {} keys",
                grouped(MOST_KEYS as u64)
            ))
        })?;
        let times: Vec<i64> = keys
            .iter()
            .map(|key| ktime(time_of(&noted.times, key)))
            .collect();
        let end = times.last().copied().unwrap_or_default();

        let stack = next();
        let layer = next();
        let span = [
            ("LocalStart", 0),
            ("LocalStop", end),
            ("ReferenceStart", 0),
            ("ReferenceStop", end),
        ];
        let span = span.map(|(name, time)| {
            let head = [name, "KTime", "Time", ""];
            head.into_iter()
                .fold(record("P"), Record::value)
                .value(time)
        });
        made.stacks.push(
            named_as("AnimationStack", "AnimStack", stack, &clip.name, "")?
                .holds([properties(span)]),
        );
        // Unity finds no movement at all in a file whose layer has not the end of a block.
        made.layers
            .push(named_as("AnimationLayer", "AnimLayer", layer, &clip.name, "")?.block());
        made.links.push(link(layer, stack));
        for (index, track) in noted.tracks.iter().enumerate() {
            let object = objects[track.part];
            let it = &written[index];
            let place = |key: &Key| track.place(key.at, key.share as f32);
            let mut values: Vec<(&str, &str, Vec<DVec3>)> = Vec::new();
            if it.moved {
                let moved = keys.iter().map(|key| place(key).translation.as_dvec3());
                let moved = moved.map(|it| it * CENTIMETRES);
                values.push(("Lcl Translation", "T", moved.collect()));
            }
            if it.turned {
                let turned = keys
                    .iter()
                    .map(|key| key.angles[index].map(f64::to_degrees));
                values.push(("Lcl Rotation", "R", turned.collect()));
            }
            if it.sized {
                let sized = keys.iter().map(|key| place(key).scale.as_dvec3());
                values.push(("Lcl Scaling", "S", sized.collect()));
            }
            for (property, short, values) in values {
                let node = next();
                let first = values[0] + DVec3::ZERO;
                let defaults = ["d|X", "d|Y", "d|Z"].into_iter().zip(first.to_array());
                let defaults = defaults.map(|(axis, value)| {
                    let head = [axis, "Number", "", "A"];
                    head.into_iter()
                        .fold(record("P"), Record::value)
                        .value(value)
                });
                made.nodes.push(
                    named_as("AnimationCurveNode", "AnimCurveNode", node, short, "")?
                        .holds([properties(defaults)]),
                );
                made.links.push(link(node, layer));
                made.links.push(link_to(node, object, property));
                for (axis, name) in ["d|X", "d|Y", "d|Z"].into_iter().enumerate() {
                    let curve = next();
                    let keyed: Vec<f32> = values.iter().map(|it| it[axis] as f32).collect();
                    made.curves.push(curve_of(curve, &times, keyed)?);
                    made.links.push(link_to(curve, node, name));
                }
            }
        }
    }
    Ok(made)
}

/// Whether a clip holds a track: at some moment, the part is elsewhere than at rest.
pub(super) fn is_moving(track: &Track, rest: &[DVec3; 3]) -> bool {
    let written = written_of(track, rest);
    written.moved || written.turned || written.sized
}

/// Which properties differ from where the part is at rest, at any moment: between two moments, a
/// straight line or a turn by the shortest way between the same two places is that place too.
fn written_of(track: &Track, [moved, turned, sized]: &[DVec3; 3]) -> Written {
    let rest = turn(turned.map(f64::to_radians));
    Written {
        moved: track
            .translations
            .iter()
            .any(|it| !(it.as_dvec3() * CENTIMETRES).abs_diff_eq(*moved, NOISE * CENTIMETRES)),
        turned: track.rotations.iter().any(|it| {
            let it = DMat3::from_quat(it.as_dquat().normalize());
            !it.abs_diff_eq(rest, NOISE)
        }),
        sized: track
            .scales
            .iter()
            .any(|it| !it.as_dvec3().abs_diff_eq(*sized, NOISE)),
    }
}

/// The keys of a movement, shared by all its curves: the moments, and between two of them as many
/// as the angles need to stay on the way of the turns. None past [`MOST_KEYS`].
fn keys(
    model: &Model,
    tracks: &[Track],
    written: &[Written],
    rests: &[[DVec3; 3]],
    times: &[f32],
) -> Option<Vec<Key>> {
    let looks = Looks::of(model, tracks);
    let angles_at = |at: usize, share: f64, before: &[DVec3]| -> Vec<DVec3> {
        let tracks = tracks.iter().zip(written).zip(before);
        let angles = tracks.map(|((track, it), before)| {
            if !it.turned {
                return *before;
            }
            let rotation = track.place(at, share as f32).rotation;
            near(DMat3::from_quat(rotation.as_dquat().normalize()), *before)
        });
        angles.collect()
    };
    // The first key is as near as it can be to the rest.
    let rest: Vec<DVec3> = rests
        .iter()
        .map(|[_, turned, _]| turned.map(f64::to_radians))
        .collect();
    let mut keys = vec![Key {
        at: 0,
        share: 0.0,
        angles: angles_at(0, 0.0, rest.as_slice()),
    }];
    for at in 0..times.len().saturating_sub(1) {
        let seconds = f64::from(times[at + 1]) - f64::from(times[at]);
        // The shares of this way that are still to reach, the nearest last.
        let mut pending = vec![1.0_f64];
        let mut from = 0.0_f64;
        while let Some(&to) = pending.last() {
            let before = keys.last()?.angles.as_slice();
            let angles = angles_at(at, to, before);
            let is_short = (to - from) * seconds < SHORTEST;
            if is_short || looks.fit(at, (from, before), (to, angles.as_slice()), written) {
                // The end of a way is the next moment, as it was noted.
                let (key_at, share) = if to == 1.0 { (at + 1, 0.0) } else { (at, to) };
                keys.push(Key {
                    at: key_at,
                    share,
                    angles,
                });
                if keys.len() > MOST_KEYS {
                    return None;
                }
                from = to;
                pending.pop();
            } else {
                pending.push((from + to) / 2.0);
            }
        }
    }
    Some(keys)
}

/// What a way between two keys is compared on: the corners of the box of each part that moves or is
/// held by one that does, in the space of the model, as the noting does it.
struct Looks<'a> {
    model: &'a Model,
    tracks: &'a [Track],
    /// By part: the track that moves it.
    track_of: Vec<Option<usize>>,
    /// By part: its corners, or its pivot when it shows nothing. None for one whose place stays.
    corners: Vec<Option<Vec<DVec3>>>,
    /// By part: where it is in the model at rest.
    rests: Vec<DMat4>,
}

impl<'a> Looks<'a> {
    fn of(model: &'a Model, tracks: &'a [Track]) -> Self {
        let mut track_of = vec![None; model.parts.len()];
        for (index, track) in tracks.iter().enumerate() {
            track_of[track.part] = Some(index);
        }
        let mut corners: Vec<Option<Vec<DVec3>>> = Vec::with_capacity(model.parts.len());
        let mut rests: Vec<DMat4> = Vec::with_capacity(model.parts.len());
        for (at, part) in model.parts.iter().enumerate() {
            let above = part.parent.and_then(|parent| rests.get(parent).copied());
            rests.push(above.unwrap_or(DMat4::IDENTITY) * part.local.as_dmat4());
            let is_held = part
                .parent
                .is_some_and(|parent| corners.get(parent).is_some_and(Option::is_some));
            if track_of[at].is_none() && !is_held {
                corners.push(None);
                continue;
            }
            let bounds = part.mesh.and_then(|mesh| model.meshes.get(mesh)?.bounds());
            corners.push(Some(match bounds {
                Some(bounds) => {
                    let (min, max) = (bounds.min.as_dvec3(), bounds.max.as_dvec3());
                    let pick =
                        |bit: usize, axis: usize| if bit == 0 { min[axis] } else { max[axis] };
                    let corner = |at: usize| {
                        DVec3::new(pick(at & 1, 0), pick((at >> 1) & 1, 1), pick(at >> 2, 2))
                    };
                    (0..8).map(corner).collect()
                }
                None => vec![DVec3::ZERO],
            }));
        }
        Self {
            model,
            tracks,
            track_of,
            corners,
            rests,
        }
    }

    /// Whether the angles, in a straight line from one key to the next, keep every corner within
    /// [`TOLERANCE`] of where `Noted::at` puts it, on the way from moment `at`.
    fn fit(
        &self,
        at: usize,
        (from, one): (f64, &[DVec3]),
        (to, other): (f64, &[DVec3]),
        written: &[Written],
    ) -> bool {
        // Without a turn, the straight lines are what was noted.
        if !written.iter().any(|it| it.turned) {
            return true;
        }
        let parts = &self.model.parts;
        for step in 1..STEPS {
            let share = f64::from(step) / f64::from(STEPS);
            let along = from + (to - from) * share;
            // By part: where it is in the model as noted, and as the angles put it.
            let mut noted: Vec<DMat4> = Vec::with_capacity(parts.len());
            let mut keyed: Vec<DMat4> = Vec::with_capacity(parts.len());
            for (index, part) in parts.iter().enumerate() {
                let Some(corners) = &self.corners[index] else {
                    noted.push(self.rests[index]);
                    keyed.push(self.rests[index]);
                    continue;
                };
                let (truth, by_angles) = match self.track_of[index] {
                    Some(track) => {
                        let place = self.tracks[track].place(at, along as f32);
                        // Both in 64 bits: what is compared is the way, not the rounding.
                        let (moved, sized) = (place.translation.as_dvec3(), place.scale.as_dvec3());
                        let truth = DMat3::from_quat(place.rotation.as_dquat().normalize());
                        let by_angles = if written[track].turned {
                            turn(one[track].lerp(other[track], share))
                        } else {
                            truth
                        };
                        let matrix = |turned: DMat3| {
                            DMat4::from_translation(moved)
                                * DMat4::from_mat3(turned)
                                * DMat4::from_scale(sized)
                        };
                        (matrix(truth), matrix(by_angles))
                    }
                    None => (part.local.as_dmat4(), part.local.as_dmat4()),
                };
                let (above_noted, above_keyed) = match part.parent {
                    Some(parent) => (noted[parent], keyed[parent]),
                    None => (DMat4::IDENTITY, DMat4::IDENTITY),
                };
                let (truth, by_angles) = (above_noted * truth, above_keyed * by_angles);
                let is_far = corners.iter().any(|corner| {
                    let noted = truth.transform_point3(*corner);
                    let distance = noted.distance(by_angles.transform_point3(*corner));
                    distance > TOLERANCE + ROUNDING * noted.length()
                });
                if is_far {
                    return false;
                }
                noted.push(truth);
                keyed.push(by_angles);
            }
        }
        true
    }
}

/// The turn around X, then around Y, then around Z, by angles in radians.
fn turn(angles: DVec3) -> DMat3 {
    let [x, y, z] = angles.to_array().map(libm::sincos);
    let around_x = DMat3::from_cols(
        DVec3::X,
        DVec3::new(0.0, x.1, x.0),
        DVec3::new(0.0, -x.0, x.1),
    );
    let around_y = DMat3::from_cols(
        DVec3::new(y.1, 0.0, -y.0),
        DVec3::Y,
        DVec3::new(y.0, 0.0, y.1),
    );
    let around_z = DMat3::from_cols(
        DVec3::new(z.1, z.0, 0.0),
        DVec3::new(-z.0, z.1, 0.0),
        DVec3::Z,
    );
    around_z * around_y * around_x
}

/// The angles of a turn, in radians, that are nearest to those of the key before: each of the two
/// ways three angles say a turn, by whole turns too, so that a wheel keeps its turns and nothing
/// flips near a quarter turn around Y.
fn near(turned: DMat3, before: DVec3) -> DVec3 {
    let (u, v, w) = (turned.x_axis, turned.y_axis, turned.z_axis);
    let flat = (u.x * u.x + u.y * u.y).sqrt();
    let way = |sign: f64| {
        let y = libm::atan2(-u.z, sign * flat);
        let z = if flat > POLE {
            libm::atan2(sign * u.y, sign * u.x)
        } else {
            before.z
        };
        let angles = DVec3::new(place::around_x(z, [v, w]), y, z);
        // By whole turns, as near as can be.
        angles + ((before - angles) / TAU).round() * TAU
    };
    let (one, other) = (way(1.0), way(-1.0));
    let far = |angles: DVec3| (angles - before).abs().element_sum();
    if far(other) < far(one) { other } else { one }
}

/// In seconds from the start.
fn time_of(times: &[f32], key: &Key) -> f64 {
    let start = f64::from(times[key.at]);
    if key.share == 0.0 {
        return start;
    }
    start + key.share * (f64::from(times[key.at + 1]) - start)
}

fn ktime(seconds: f64) -> i64 {
    (seconds * KTIME).round() as i64
}

/// A curve of straight lines between its keys.
fn curve_of(number: i64, times: &[i64], values: Vec<f32>) -> Result<Record, WriteError> {
    let first = f64::from(values.first().copied().unwrap_or_default());
    let count = values.len() as i32;
    Ok(
        named_as("AnimationCurve", "AnimCurve", number, "", "")?.holds([
            record("Default").value(first),
            record("KeyVer").value(4009),
            record("KeyTime").value(times.to_vec()),
            record("KeyValueFloat").value(values),
            // One flag and its four numbers, for all the keys.
            record("KeyAttrFlags").value(vec![LINEAR]),
            record("KeyAttrDataFloat").value(vec![0.0_f32; 4]),
            record("KeyAttrRefCount").value(vec![count]),
        ]),
    )
}

/// `child` moves the property of `parent` that is named.
fn link_to(child: i64, parent: i64, property: &str) -> Record {
    let link = record("C").value("OP").value(child).value(parent);
    link.value(property)
}

#[cfg(test)]
mod tests {
    use glam::DQuat;

    use super::*;

    #[test]
    fn the_angles_are_those_of_the_turn() {
        let angles = DVec3::new(0.3, -1.1, 2.5);
        let turned = DQuat::from_rotation_z(angles.z)
            * DQuat::from_rotation_y(angles.y)
            * DQuat::from_rotation_x(angles.x);
        assert!(turn(angles).abs_diff_eq(DMat3::from_quat(turned), 1e-12));
        let found = near(turn(angles), DVec3::ZERO);
        assert!(turn(found).abs_diff_eq(turn(angles), 1e-12), "{found}");
    }

    #[test]
    fn the_angles_go_on_from_the_key_before() {
        // A wheel that has turned twice and a little more.
        let before = DVec3::new(2.0 * TAU + 0.1, 0.0, 0.0);
        let found = near(turn(DVec3::new(0.2, 0.0, 0.0)), before);
        assert!(
            found.abs_diff_eq(DVec3::new(2.0 * TAU + 0.2, 0.0, 0.0), 1e-9),
            "{found}"
        );
        // Past a quarter turn around Y, the other way of saying it.
        let before = DVec3::new(0.0, 1.5, 0.0);
        let found = near(turn(DVec3::new(0.0, 1.7, 0.0)), before);
        assert!(
            found.abs_diff_eq(DVec3::new(0.0, 1.7, 0.0), 1e-9),
            "{found}"
        );
        // On the pole, the angle around Z is the one before.
        let before = DVec3::new(0.4, 1.5, 0.3);
        let on_pole = turn(DVec3::new(0.5, std::f64::consts::FRAC_PI_2, 0.3));
        let found = near(on_pole, before);
        assert!((found.z - 0.3).abs() < 1e-9, "{found}");
        assert!(turn(found).abs_diff_eq(on_pole, 1e-9), "{found}");
    }

    #[test]
    fn a_time_is_a_whole_number_of_ticks() {
        assert_eq!(ktime(1.0), 46_186_158_000);
        assert_eq!(ktime(f64::from(1.1_f32)), 50_804_774_901);
    }
}
