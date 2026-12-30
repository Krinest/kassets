//! Notes the places of the parts along a movement: the script is run at several values of its
//! setting, and what changes from one to the other may only be places. How, and why so, is in
//! `docs/movements.md`.

use std::collections::{BTreeSet, HashSet};
use std::f64::consts::{E, FRAC_1_SQRT_2};
use std::fmt;
use std::time::Duration;

use kassets_core::Model;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Mesh, Surface};
use kassets_core::motions::{Motion, Noted, Place, Track};

use crate::settings::Given;
use crate::words::plain;
use crate::{Asked, Made, ScriptError, ScriptErrorKind, Stop};

/// How far, in metres, a corner of a part may be from where the script puts it, between two moments
/// that are noted: as far as a round shape is from its true curve in the light detail.
pub const TOLERANCE: f32 = 0.001;

/// The most moments that are noted.
pub const MOST_MOMENTS: usize = 1000;

/// The places of parts that the runs of one movement may keep, those that are not where the model at
/// rest has them: 256 MiB.
pub const MOST_PLACES: usize = 4 << 20;

/// How long all the runs of one movement may take.
pub const LONGEST: Duration = Duration::from_secs(60);

/// The moments at first, evenly apart, after the start.
const FIRST: usize = 4;

/// Where the way between two moments is looked at, as shares of it: 1/e, a half and 1/√2. A part that
/// makes whole turns between two moments is at the same place at both: it is seen at one of these
/// unless it makes thousands of turns there (`docs/movements.md`).
const LOOKS: [f64; 3] = [1.0 / E, 0.5, FRAC_1_SQRT_2];

/// Moments closer than this share of the movement are one: what moves between them jumps.
const CLOSEST: f64 = 1e-5;

/// The cosine of a little less than a quarter turn, which is half of what a part may turn between two
/// moments: less than half a turn, by two degrees.
const LEAST_COSINE: f32 = 0.017_452_406;

/// Why a movement is not noted.
#[derive(Clone, Debug, PartialEq)]
pub enum Unnoted {
    /// The script gives no model at a value of the setting.
    Run {
        /// `open = 45`.
        with: String,
        error: ScriptError,
    },
    /// The movement is not one: a fault of the model, in a sentence.
    Refused(String),
    /// Its runs take longer than [`LONGEST`]: a sentence, that another machine may not say.
    TooLong(String),
    /// Someone asked for it.
    Stopped,
}

impl fmt::Display for Unnoted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run { with, error } => write!(f, "{error}, with {with}"),
            Self::Refused(what) | Self::TooLong(what) => f.write_str(what),
            Self::Stopped => f.write_str("it was stopped"),
        }
    }
}

impl std::error::Error for Unnoted {}

/// Notes the places of the parts along a movement of `rest`, the model as `asked`: `run` gives the
/// model with other settings. The other settings stay as they are asked.
pub fn note(
    motion: &Motion,
    rest: &Made,
    asked: &Asked,
    stop: &Stop,
    run: impl FnMut(&Asked) -> Result<Made, ScriptError>,
) -> Result<Noted, Unnoted> {
    let mut asked = asked.clone();
    // What is typed comes over all the rest.
    asked.typed.remove(&motion.setting);
    let model = &rest.reading.model;
    let corners = model.parts.iter().map(|part| match part.mesh {
        Some(mesh) => corners_of(&model.meshes[mesh]),
        None => vec![Vec3::ZERO],
    });
    let mut noting = Noting {
        motion,
        rest,
        asked,
        stop,
        run,
        spent: Duration::ZERO,
        corners: corners.collect(),
        worst: None,
        kept: 0,
    };
    let mut moments = vec![noting.moment(0.0)?];
    for at in 1..=FIRST {
        let next = noting.moment(at as f64 / FIRST as f64)?;
        noting.between(&mut moments, next)?;
    }
    noting.noted(&moments)
}

/// The corners of the box around a mesh, in its own space. Its pivot when it shows nothing.
fn corners_of(mesh: &Mesh) -> Vec<Vec3> {
    let Some(bounds) = mesh.bounds() else {
        return vec![Vec3::ZERO];
    };
    let (min, max) = (bounds.min, bounds.max);
    let pick = |bit: usize, axis: usize| if bit == 0 { min[axis] } else { max[axis] };
    let corner = |at: usize| Vec3::new(pick(at & 1, 0), pick((at >> 1) & 1, 1), pick(at >> 2, 2));
    (0..8).map(corner).collect()
}

struct Noting<'a, F> {
    motion: &'a Motion,
    rest: &'a Made,
    asked: Asked,
    stop: &'a Stop,
    run: F,
    /// The time of its runs, without what they wait for: the models that are looked at go first.
    spent: Duration,
    /// What shows where each part is, in its own space.
    corners: Vec<Vec<Vec3>>,
    /// The part that last left its way, and the value of the setting there.
    worst: Option<(usize, f64)>,
    /// The places that the runs gave, of parts that are not where they are at rest.
    kept: usize,
}

/// The model at one value of the setting.
struct Moment {
    /// Of the movement, from 0 to 1.
    share: f64,
    value: f64,
    /// The parts that are not where the model at rest has them, and where they are, relative to the
    /// part that holds them.
    moved: Vec<(usize, Mat4)>,
}

impl<F: FnMut(&Asked) -> Result<Made, ScriptError>> Noting<'_, F> {
    /// `open = 45`.
    fn with(&self, value: f64) -> String {
        format!("{} = {}", self.motion.setting, plain(value))
    }

    fn refused(&self, what: &str, value: f64) -> Unnoted {
        let (name, with) = (&self.motion.name, self.with(value));
        Unnoted::Refused(format!("the movement {name} {what} at {with}"))
    }

    fn moment(&mut self, share: f64) -> Result<Moment, Unnoted> {
        if self.stop.is_asked() {
            return Err(Unnoted::Stopped);
        }
        if self.spent > LONGEST {
            let (name, seconds) = (&self.motion.name, LONGEST.as_secs());
            return Err(Unnoted::TooLong(format!(
                "the movement {name} is not noted in {seconds} s: the script takes too long to be run at so many values of {}",
                self.motion.setting
            )));
        }
        let value = self.motion.value_at(share);
        let mut asked = self.asked.clone();
        let setting = self.motion.setting.clone();
        asked.settings.insert(setting, Given::Number(value));
        let with = self.with(value);
        let made = (self.run)(&asked).map_err(|error| match error.kind {
            ScriptErrorKind::Stopped => Unnoted::Stopped,
            _ => Unnoted::Run { with, error },
        })?;
        self.spent += made.took.script + made.took.shapes;
        if let Some(what) = differs(self.rest, &made) {
            return Err(self.refused(&what, value));
        }
        let (rest, model) = (&self.rest.reading.model, &made.reading.model);
        let mut moved = Vec::new();
        for (part, (now, before)) in model.parts.iter().zip(&rest.parts).enumerate() {
            if now.local != before.local {
                if Place::of(&now.local).is_none() {
                    let path = rest.part_path(part);
                    let what = format!("gives {path} a place that no move, turn and size give");
                    return Err(self.refused(&what, value));
                }
                moved.push((part, now.local));
            }
        }
        self.kept += moved.len();
        if self.kept > MOST_PLACES {
            let what = format!("moves too many parts to be noted: more than {MOST_PLACES} places");
            return Err(self.refused(&what, value));
        }
        Ok(Moment {
            share,
            value,
            moved,
        })
    }

    /// Notes what is between the last moment that is noted and `next`, then `next`.
    fn between(&mut self, noted: &mut Vec<Moment>, next: Moment) -> Result<(), Unnoted> {
        let last = noted.last().map_or(0.0, |it| it.share);
        if noted.len() >= MOST_MOMENTS || next.share - last < CLOSEST {
            let (part, value) = self.worst.unwrap_or((0, next.value));
            let path = self.rest.reading.model.part_path(part);
            let what = if noted.len() >= MOST_MOMENTS {
                format!("moves {path} too fast to be noted: more than {MOST_MOMENTS} moments")
            } else {
                format!("makes {path} jump")
            };
            return Err(self.refused(&what, value));
        }
        let mut looks = Vec::with_capacity(LOOKS.len());
        for share in LOOKS {
            looks.push(self.moment(last + (next.share - last) * share)?);
        }
        let start = noted
            .last()
            .ok_or_else(|| Unnoted::Refused("no start".into()))?;
        match self.fits(start, &next, &looks) {
            None => noted.push(next),
            Some(worst) => {
                self.worst = Some(worst);
                for moment in looks.into_iter().chain([next]) {
                    self.between(noted, moment)?;
                }
            }
        }
        Ok(())
    }

    /// Where each part is relative to the part that holds it.
    fn locals(&self, moment: &Moment) -> Vec<Mat4> {
        let parts = &self.rest.reading.model.parts;
        let mut locals: Vec<Mat4> = parts.iter().map(|part| part.local).collect();
        for (part, local) in &moment.moved {
            locals[*part] = *local;
        }
        locals
    }

    /// Whether the places between two moments are those that the script gives at the looks: the part
    /// that is not, and the value where it is not, when one is not.
    fn fits(&self, start: &Moment, end: &Moment, looks: &[Moment]) -> Option<(usize, f64)> {
        let parts = &self.rest.reading.model.parts;
        let (from, to) = (self.locals(start), self.locals(end));
        let mut ways: Vec<Option<(Place, Place)>> = Vec::with_capacity(parts.len());
        for (part, (one, other)) in from.iter().zip(&to).enumerate() {
            if one == other {
                ways.push(None);
                continue;
            }
            let (Some(one), Some(other)) = (Place::of(one), Place::of(other)) else {
                return Some((part, end.value));
            };
            // By the shortest way, it turns the other way past half a turn.
            if one.rotation.dot(other.rotation).abs() < LEAST_COSINE {
                return Some((part, end.value));
            }
            ways.push(Some((one, other)));
        }
        for look in looks {
            let share = ((look.share - start.share) / (end.share - start.share)) as f32;
            let truth = self.locals(look);
            let mut seen: Vec<Mat4> = Vec::with_capacity(parts.len());
            let mut given: Vec<Mat4> = Vec::with_capacity(parts.len());
            for (part, it) in parts.iter().enumerate() {
                let local = match &ways[part] {
                    Some((one, other)) => one.towards(other, share).matrix(),
                    None => from[part],
                };
                let (above_seen, above_given) = match it.parent {
                    Some(parent) => (seen[parent], given[parent]),
                    None => (Mat4::IDENTITY, Mat4::IDENTITY),
                };
                let (shown, made) = (above_seen * local, above_given * truth[part]);
                seen.push(shown);
                given.push(made);
                let far = self.corners[part].iter().map(|corner| {
                    shown
                        .transform_point3(*corner)
                        .distance(made.transform_point3(*corner))
                });
                if far.fold(0.0_f32, f32::max) > TOLERANCE {
                    return Some((part, look.value));
                }
            }
        }
        None
    }

    /// The moments, and the places of the parts that move.
    fn noted(&self, moments: &[Moment]) -> Result<Noted, Unnoted> {
        let seconds = self.motion.seconds;
        let times: Vec<f32> = moments
            .iter()
            .map(|it| (it.share * seconds) as f32)
            .collect();
        if !times.windows(2).all(|two| two[0] < two[1]) {
            let what = "has moments too close to be told apart";
            return Err(self.refused(what, self.motion.to));
        }
        let moving: BTreeSet<usize> = moments
            .iter()
            .flat_map(|it| it.moved.iter().map(|(part, _)| *part))
            .collect();
        let parts = &self.rest.reading.model.parts;
        let mut tracks = Vec::with_capacity(moving.len());
        for part in moving {
            let mut track = Track {
                part,
                translations: Vec::with_capacity(moments.len()),
                rotations: Vec::with_capacity(moments.len()),
                scales: Vec::with_capacity(moments.len()),
            };
            for moment in moments {
                // They are in the order of the parts.
                let found = moment.moved.binary_search_by_key(&part, |(it, _)| *it);
                let local = found.map_or(parts[part].local, |at| moment.moved[at].1);
                let Some(place) = Place::of(&local) else {
                    let path = self.rest.reading.model.part_path(part);
                    let what = format!("gives {path} a place that no move, turn and size give");
                    return Err(self.refused(&what, self.motion.from));
                };
                let mut rotation = place.rotation;
                // On the side of the one before, so that no reader turns it the long way.
                if track
                    .rotations
                    .last()
                    .is_some_and(|it| it.dot(rotation) < 0.0)
                {
                    rotation = -rotation;
                }
                track.translations.push(place.translation);
                track.rotations.push(rotation);
                track.scales.push(place.scale);
            }
            if track.scales.iter().all(|it| *it == track.scales[0]) {
                track.scales.truncate(1);
            }
            tracks.push(track);
        }
        Ok(Noted {
            times,
            values: moments.iter().map(|it| it.value).collect(),
            tracks,
        })
    }
}

/// What a run changes of the model at rest, other than places, in a few words. None when it changes
/// only places.
fn differs(rest: &Made, made: &Made) -> Option<String> {
    let (one, other) = (&rest.reading.model, &made.reading.model);
    let paths = |model: &Model| -> Vec<String> {
        (0..model.parts.len())
            .map(|part| model.part_path(part))
            .collect()
    };
    let (were, are) = (paths(one), paths(other));
    if were != are {
        let (were_set, are_set): (HashSet<&String>, HashSet<&String>) =
            (were.iter().collect(), are.iter().collect());
        let first = were.iter().zip(&are).find(|(was, is)| was != is);
        if let Some((was, is)) = first.filter(|_| were.len() == are.len()) {
            let parent = |path: &str| path.rsplit_once('/').map(|(above, _)| above.to_owned());
            let is_renamed = !are_set.contains(was) && !were_set.contains(is);
            if is_renamed && parent(was) == parent(is) {
                let name = is.rsplit('/').next().unwrap_or(is);
                return Some(format!("renames {was} as {name}"));
            }
        }
        if let Some(gone) = were.iter().find(|it| !are_set.contains(it)) {
            return Some(format!("makes {gone} go"));
        }
        if let Some(come) = are.iter().find(|it| !were_set.contains(it)) {
            return Some(format!("makes {come} come"));
        }
        let first = first.map_or("", |(was, _)| was.as_str());
        return Some(format!("changes the order of the parts, from {first}"));
    }
    for (part, (was, is)) in one.parts.iter().zip(&other.parts).enumerate() {
        let path = &were[part];
        if was.volume != is.volume {
            return Some(format!("changes what {path} carries"));
        }
        let (was, is) = match (was.mesh, is.mesh) {
            (None, None) => continue,
            (Some(was), Some(is)) => (&one.meshes[was], &other.meshes[is]),
            _ => return Some(format!("changes the shape of {path}")),
        };
        let same_surfaces = was.surfaces.len() == is.surfaces.len()
            && was.surfaces.iter().zip(&is.surfaces).all(same_shape);
        if !same_surfaces {
            return Some(format!("changes the shape of {path}"));
        }
        let material = |model: &Model, surface: &Surface| {
            surface.material.map(|it| model.materials[it].clone())
        };
        let mut surfaces = was.surfaces.iter().zip(&is.surfaces);
        if !surfaces.all(|(a, b)| material(one, a) == material(other, b)) {
            return Some(format!("changes the material of {path}"));
        }
        if was.name != is.name {
            return Some(format!("renames the mesh of {path}"));
        }
    }
    let same_materials = one.materials == other.materials
        && one.textures == other.textures
        && rest.numbers == made.numbers;
    if !same_materials {
        return Some("changes the materials".to_owned());
    }
    if one.dressed != other.dressed {
        return Some("changes the variants it places".to_owned());
    }
    None
}

/// Whether two surfaces have the same shape, whatever their materials, to the last bit.
fn same_shape((one, other): (&Surface, &Surface)) -> bool {
    // Whole: a field that is added has to be compared to compile.
    let Surface {
        material: _,
        positions,
        normals,
        tangents,
        uv_sets,
        colours,
        triangles,
    } = one;
    *positions == other.positions
        && *normals == other.normals
        && *tangents == other.tangents
        && *uv_sets == other.uv_sets
        && *colours == other.colours
        && *triangles == other.triangles
}
