//! The movements that a script declares, and the places of its parts that are noted along one: what
//! the window plays, what the command line shows and what an export writes as a clip all read a
//! moment with [`Noted::at`]. How they are noted is in `docs/movements.md`.

use glam::{Mat4, Quat, Vec3};

use crate::Model;

/// The longest a movement may take, in seconds.
pub const LONGEST_SECONDS: f64 = 3600.0;

/// What a place made again from a matrix may differ by in its last bits, and is no change: the size
/// of a part that only turns is 0.99999994 at a moment and 1 at another.
const NOISE: f32 = 1e-6;

/// What the places that a script gives to one piece may differ by, in metres, and be one: those of a hand are
/// written to the millimetre, and the last bit of an `f32` is 4 micrometres at 40 m.
pub const ONE_PLACE: f32 = 1e-4;

/// A movement, as a script declares it: one setting goes evenly from a value to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub name: String,
    /// The setting that goes: a length, an angle or a number of the model.
    pub setting: String,
    pub from: f64,
    /// Never `from`.
    pub to: f64,
    /// More than 0.
    pub seconds: f64,
}

impl Motion {
    /// The value of the setting at a share of the movement, from 0 to 1: both ends exactly, and never
    /// past one of them.
    pub fn value_at(&self, share: f64) -> f64 {
        if share <= 0.0 || share.is_nan() {
            return self.from;
        }
        if share >= 1.0 {
            return self.to;
        }
        let value = self.from + (self.to - self.from) * share;
        value.clamp(self.from.min(self.to), self.from.max(self.to))
    }
}

/// Where a part is relative to the part that holds it, as a clip of a GLB says it: moved, turned
/// around its pivot, and made larger, in the order that undoes this one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub translation: Vec3,
    pub rotation: Quat,
    /// The size along each axis of the part. One that is negative is a mirror.
    pub scale: Vec3,
}

impl Place {
    /// None for what no move, turn and size give: a part that is skewed, or flat.
    pub fn of(local: &Mat4) -> Option<Self> {
        if !local.is_finite() || local.determinant() == 0.0 {
            return None;
        }
        let (scale, rotation, translation) = local.to_scale_rotation_translation();
        let place = Self {
            translation,
            rotation: rotation.normalize(),
            scale,
        };
        // What is left of a skew is seen in the matrix that is made again.
        let largest = local
            .to_cols_array()
            .iter()
            .fold(1.0_f32, |most, it| most.max(it.abs()));
        let made = place.matrix().to_cols_array();
        let is_same = made
            .iter()
            .zip(local.to_cols_array())
            .all(|(made, it)| (made - it).abs() <= 1e-4 * largest);
        (is_same && place.rotation.is_finite()).then_some(place)
    }

    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    /// The place at a share of the way to `next`: in a straight line, and turned by the shortest way.
    pub fn towards(&self, next: &Self, share: f32) -> Self {
        Self {
            translation: self.translation.lerp(next.translation, share),
            rotation: self.rotation.slerp(next.rotation, share),
            scale: self.scale.lerp(next.scale, share),
        }
    }
}

/// The places noted along a movement.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Noted {
    /// The moments, in seconds from its start: the first is 0, the last is its length, and each is
    /// later than the one before.
    pub times: Vec<f32>,
    /// The value of the setting at each moment.
    pub values: Vec<f64>,
    /// One for each part that moves, in the order of the parts.
    pub tracks: Vec<Track>,
    /// The pieces that the script moves along it and that stay where a hand put them, in the order of the parts.
    /// One that still turns there with its script has a track too.
    pub stays: Vec<usize>,
}

/// A movement as a file holds it: its name, and its places, of the parts of the model that is
/// written.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    pub noted: Noted,
}

/// Where one part is at each moment of a movement, relative to the part that holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Its index among the parts of the model.
    pub part: usize,
    pub translations: Vec<Vec3>,
    /// Each one on the side of the one before: the shortest way from one to the next is the way the
    /// part turns, by less than half a turn.
    pub rotations: Vec<Quat>,
    /// One when it does not change.
    pub scales: Vec<Vec3>,
}

impl Noted {
    /// Where each part that moves is at a time, in seconds from the start, relative to the part that
    /// holds it. Before the start it is at the start, and after the end at the end. The other parts
    /// are where the model has them.
    pub fn at(&self, seconds: f32) -> impl Iterator<Item = (usize, Mat4)> + '_ {
        let (at, share) = self.between(seconds);
        let tracks = self.tracks.iter();
        tracks.map(move |track| (track.part, track.place(at, share).matrix()))
    }

    /// Whether a clip of it has something to write: one of its parts is, at a moment, elsewhere than
    /// where `model` has it at rest.
    pub fn moves(&self, model: &Model) -> bool {
        self.tracks.iter().any(|track| {
            let part = model.parts.get(track.part);
            let rest = part.and_then(|part| Place::of(&part.local));
            rest.is_none_or(|rest| track.changes(&rest).contains(&true))
        })
    }

    /// Why it moves nothing, for the sentence that says so, when that is for the pieces that a hand put:
    /// `, as crate_2 is placed by hand`.
    pub fn why_still(&self, model: &Model) -> String {
        let there = self.stays.iter().filter(|part| **part < model.parts.len());
        let there: Vec<usize> = there.copied().collect();
        let Some(first) = there.first() else {
            return String::new();
        };
        let path = model.part_path(*first);
        let name = path.rsplit('/').next().unwrap_or_default();
        match there.len() - 1 {
            0 => format!(", as {name} is placed by hand"),
            more => format!(", as {name} and {more} more are placed by hand"),
        }
    }

    /// How long it takes.
    pub fn seconds(&self) -> f32 {
        self.times.last().copied().unwrap_or_default()
    }

    /// The same, of the parts that those of its model became in another one: `became` has, for each
    /// part, its index there, or None when it is not there. One that is not there moves nothing: what
    /// it held is not there either.
    pub fn of_parts(&self, became: &[Option<usize>]) -> Self {
        let tracks = self.tracks.iter().filter_map(|track| {
            let part = became.get(track.part).copied().flatten()?;
            Some(Track {
                part,
                ..track.clone()
            })
        });
        Self {
            times: self.times.clone(),
            values: self.values.clone(),
            tracks: tracks.collect(),
            stays: (self.stays.iter())
                .filter_map(|part| became.get(*part).copied().flatten())
                .collect(),
        }
    }

    /// The moment just before a time, and how far it is towards the next one.
    fn between(&self, seconds: f32) -> (usize, f32) {
        let last = self.times.len().saturating_sub(1);
        // Past the first: what is not a number is the start.
        let next = self.times.partition_point(|time| *time <= seconds);
        if next == 0 {
            return (0, 0.0);
        }
        if next > last {
            return (last, 0.0);
        }
        let (start, end) = (self.times[next - 1], self.times[next]);
        (
            next - 1,
            ((seconds - start) / (end - start)).clamp(0.0, 1.0),
        )
    }
}

impl Track {
    /// Whether its move, its turn and its size are anything other than those of `rest`, at any moment.
    pub fn changes(&self, rest: &Place) -> [bool; 3] {
        let is_moved = |it: &Vec3| !it.abs_diff_eq(rest.translation, NOISE);
        // Both are one turn.
        let is_turned = |it: &Quat| {
            !it.abs_diff_eq(rest.rotation, NOISE) && !(-*it).abs_diff_eq(rest.rotation, NOISE)
        };
        let is_sized = |it: &Vec3| !it.abs_diff_eq(rest.scale, NOISE);
        [
            self.translations.iter().any(is_moved),
            self.rotations.iter().any(is_turned),
            self.scales.iter().any(is_sized),
        ]
    }

    /// At a share of the way from a moment to the next.
    pub fn place(&self, at: usize, share: f32) -> Place {
        let one = |at: usize| Place {
            translation: self.translations[at],
            rotation: self.rotations[at],
            scale: self.scales[at.min(self.scales.len() - 1)],
        };
        let next = (at + 1).min(self.translations.len() - 1);
        if share == 0.0 || next == at {
            return one(at);
        }
        one(at).towards(&one(next), share)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_made_again_as_it_was() {
        let turned = Mat4::from_rotation_y(1.0) * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        let local = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)) * turned;
        let place = Place::of(&local).unwrap();
        assert!(place.matrix().abs_diff_eq(local, 1e-5), "{place:?}");
        let skewed = Mat4::from_cols_array(&[
            1.0, 0.5, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]);
        assert_eq!(Place::of(&skewed), None);
        assert_eq!(Place::of(&Mat4::ZERO), None);
    }

    #[test]
    fn a_moment_is_read_between_the_two_that_were_noted() {
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let noted = Noted {
            times: vec![0.0, 1.0, 2.0],
            values: vec![0.0, 90.0, 180.0],
            tracks: vec![Track {
                part: 3,
                translations: vec![Vec3::ZERO, Vec3::X, Vec3::X],
                rotations: vec![Quat::IDENTITY, quarter, quarter * quarter],
                scales: vec![Vec3::ONE],
            }],
            stays: Vec::new(),
        };
        let at = |seconds: f32| noted.at(seconds).collect::<Vec<_>>();
        let [(part, half)] = at(0.5)[..] else {
            panic!("one part moves");
        };
        assert_eq!(part, 3);
        let eighth = Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);
        let wanted = Mat4::from_rotation_translation(eighth, Vec3::X / 2.0);
        assert!(half.abs_diff_eq(wanted, 1e-5), "{half}");
        // Before and after, the ends.
        assert_eq!(at(-1.0), at(0.0));
        assert_eq!(at(9.0), at(2.0));
        assert_eq!(at(f32::NAN), at(0.0));
        assert_eq!(noted.seconds(), 2.0);
    }

    #[test]
    fn the_value_of_a_setting_stays_within_its_ends() {
        let motion = Motion {
            name: "close".into(),
            setting: "open".into(),
            from: 90.0,
            to: 0.1,
            seconds: 3.0,
        };
        assert_eq!(motion.value_at(0.0), 90.0);
        assert_eq!(motion.value_at(1.0), 0.1);
        assert!((motion.value_at(0.5) - 45.05).abs() < 1e-9);
        for share in 0..=1000 {
            let value = motion.value_at(f64::from(share) / 1000.0);
            assert!((0.1..=90.0).contains(&value), "{value}");
        }
    }
}
