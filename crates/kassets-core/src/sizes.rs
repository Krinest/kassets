//! The size of a model whose file says a wrong unit, corrected by a factor. `docs/kassets-toml.md`
//! says it for whoever uses it. Nothing here touches the disk: `project` keeps the factors.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use glam::Vec3;
use serde::Serialize;

use crate::categories::{place_of, place_of_folder};
use crate::facts::{self, Size};
use crate::model::FARTHEST;
use crate::scripts::is_script;
use crate::{Finding, FindingKind, Reading, checks};

/// From a micrometre taken for a metre to the contrary: no unit is farther from another.
const SMALLEST: f64 = 1e-6;
const LARGEST: f64 = 1e6;

/// How far a factor may be from the length it was made from, so that it reads well.
const NEAR: f64 = 1e-5;
/// The same for a length that is read to the millimetre, which decides most of the time: this is for a
/// model so small that it reads as nothing.
const LOOSE: f64 = 1e-3;

/// The longest side of a model of an ordinary size, in metres: over the first one beside what is too
/// small, under the second one beside what is too large. The beds and the walls of a pack a hundred
/// times too small are over a centimetre, and under this.
const ORDINARY_OVER: f64 = 0.5;
const ORDINARY_UNDER: f64 = 5.0;

/// Longer than this once a hundred times smaller, the usual model of a pack was in millimetres.
const LONG: f64 = 20.0;

/// A factor as it may be kept, or what it is instead.
pub fn factor(factor: f64) -> Result<f64, &'static str> {
    if (SMALLEST..=LARGEST).contains(&factor) {
        Ok(factor)
    } else {
        Err("not a number from 0.000001 to 1000000")
    }
}

/// The factor that makes a length from another one, with no more digits than it needs. None when
/// there is none that may be kept.
pub fn factor_between(said: f64, real: f64) -> Option<f64> {
    let exact = factor(real / said).ok()?;
    shortened(exact, |short| (short / exact - 1.0).abs() <= NEAR)
}

/// The factor that makes one of the three sides of a model, as its file says them, so long. It has no
/// more digits than it takes for each of the three to read as it would with all of them: to the
/// millimetre. None when it may not be kept, or gives a model without a size, or one farther than any
/// may be.
pub fn factor_of_side(said: [f64; 3], side: usize, real: f64) -> Option<f64> {
    let exact = factor(real / said[side]).ok()?;
    if !makes_sense(said, exact) {
        return None;
    }
    let read = |by: f64| said.map(|side| (side * by * 1e3).round());
    shortened(exact, |short| {
        (short / exact - 1.0).abs() <= LOOSE && read(short) == read(exact)
    })
}

/// Whether something is left of a model whose file says these three sides, once it is so many times
/// larger, and no farther than any may be.
pub fn makes_sense(said: [f64; 3], factor: f64) -> bool {
    let sides = said.map(|side| (side * factor) as f32);
    let is_nothing = facts::size(Vec3::from_array(sides)).longest() == 0.0;
    !is_nothing && sides.iter().all(|side| *side <= FARTHEST)
}

/// With as few digits as it takes to be right.
fn shortened(exact: f64, is_right: impl Fn(f64) -> bool) -> Option<f64> {
    let rounded = (0..17).filter_map(|digits| format!("{exact:.digits$e}").parse().ok());
    let mut right = rounded.filter(|short: &f64| is_right(*short));
    right.find(|short| factor(*short).is_ok())
}

/// A length as it is typed, in metres, whatever number it is. Without a unit, it is in the one that is
/// given: `mm`, `cm` or `m`.
pub fn in_metres(text: &str, unit: Option<&str>) -> Option<f64> {
    // The longest first: `m` ends them all.
    let units = [("mm", 1e3), ("cm", 1e2), ("m", 1.0)];
    let text = text.trim();
    let of = |number: &str, in_a_metre: f64| {
        let number: f64 = number.trim_end().parse().ok()?;
        Some(number / in_a_metre)
    };
    let mut all = units.into_iter();
    let said = all.find_map(|(unit, in_a_metre)| of(text.strip_suffix(unit)?, in_a_metre));
    said.or_else(|| {
        let (_, in_a_metre) = units.into_iter().find(|(name, _)| Some(*name) == unit)?;
        of(text, in_a_metre)
    })
}

/// The factor of a model, and the place it is given for.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Correction {
    pub factor: f64,
    /// The model or a folder it is in, as it is written: from the root of the project.
    pub place: String,
}

impl Correction {
    /// Whether it is said of the model itself, and not of a folder it is in.
    pub fn is_own(&self) -> bool {
        !self.place.ends_with('/')
    }
}

/// What the project says of the size of a model. An error is why that is not known.
pub type SaidSize = Result<Option<Correction>, String>;

/// The factors of a project.
#[derive(Clone, Debug, PartialEq)]
pub struct Sizes {
    /// The real path of the root.
    root: PathBuf,
    factors: BTreeMap<String, f64>,
}

impl Sizes {
    pub(crate) fn new(root: &Path, factors: BTreeMap<String, f64>) -> Self {
        Self {
            root: root.to_owned(),
            factors,
        }
    }

    /// The places and their factor, in the order they are written.
    pub fn iter(&self) -> impl Iterator<Item = (&str, f64)> {
        let factors = self.factors.iter();
        factors.map(|(place, factor)| (place.as_str(), *factor))
    }

    pub fn get(&self, place: &str) -> Option<f64> {
        self.factors.get(place).copied()
    }

    /// The correction of a model, given by its real path: its own, or the one of the nearest folder.
    pub fn of(&self, model: &Path) -> Option<Correction> {
        let own = self.place(model, false).and_then(|place| {
            let factor = self.get(&place)?;
            Some(Correction { factor, place })
        });
        own.or_else(|| self.above(model))
    }

    /// The one of the nearest folder that a model or a folder is in, whatever is said of itself.
    pub fn above(&self, model: &Path) -> Option<Correction> {
        let inside = model.strip_prefix(&self.root).ok()?;
        let mut places = inside.ancestors().skip(1).filter_map(place_of_folder);
        places.find_map(|place| {
            let factor = self.get(&place)?;
            Some(Correction { factor, place })
        })
    }

    /// How a model or a folder is written, given by its real path. None when it is not in the project
    /// or cannot be written.
    pub fn place(&self, path: &Path, is_folder: bool) -> Option<String> {
        let inside = path.strip_prefix(&self.root).ok()?;
        if is_folder {
            place_of_folder(inside)
        } else {
            place_of(inside)
        }
    }

    /// What to propose for a model whose size is strange, under a centimetre or over a kilometre: the
    /// highest folder where a quarter of the models are strange and none has an ordinary size, or else
    /// the model alone. None when its size is not strange or not known, when the project corrects it
    /// already, and for a script, which is in metres.
    ///
    /// The models are given by their real paths, with the size that their files say. Those without a
    /// size are left out.
    pub fn proposed<'a>(
        &self,
        model: &Path,
        sizes: impl IntoIterator<Item = (&'a Path, Size)>,
    ) -> Option<Correction> {
        if is_script(model) || self.of(model).is_some() {
            return None;
        }
        let inside = model.strip_prefix(&self.root).ok()?;
        let nearest = inside.parent()?;
        let folders: Vec<&Path> = nearest.ancestors().collect();
        // The longest sides of the models of each folder, without those of the folder before it.
        let mut held = vec![Vec::new(); folders.len()];
        let mut own = None;
        for (path, size) in sizes {
            let longest = size.longest();
            let is_known = longest.is_finite() && longest > 0.0;
            let Ok(other) = path.strip_prefix(&self.root) else {
                continue;
            };
            if !is_known || is_script(path) {
                continue;
            }
            if path == model {
                own = Some(longest);
            }
            let steps = other.parent().unwrap_or(other).components();
            let shared = nearest.components().zip(steps);
            let shared = shared.take_while(|(a, b)| a == b).count();
            held[folders.len() - 1 - shared].push(longest);
        }

        let is_strange = |longest: f64| longest < checks::SMALLEST || longest > checks::BIGGEST;
        let own = own.filter(|own| is_strange(*own))?;
        let is_small = own < checks::SMALLEST;
        let is_ordinary = |longest: f64| match is_small {
            true => longest > ORDINARY_OVER,
            false => longest < ORDINARY_UNDER,
        };
        let mut place = place_of(inside)?;
        let mut middle = own;
        let mut all: Vec<f64> = Vec::new();
        for (folder, held) in folders.into_iter().zip(held) {
            // It is in all the folders above too.
            if held.iter().any(|longest| is_ordinary(*longest)) {
                break;
            }
            all.extend(held);
            let strange = all.iter().filter(|longest| is_strange(**longest)).count();
            if strange * 4 >= all.len()
                && let Some(folder) = place_of_folder(folder)
            {
                all.sort_by(f64::total_cmp);
                middle = all[all.len() / 2];
                place = folder;
            }
        }
        let factor = match is_small {
            true if middle * 100.0 < checks::SMALLEST => 1000.0,
            true => 100.0,
            false if middle * 0.01 > LONG => 0.001,
            false => 0.01,
        };
        Some(Correction { factor, place })
    }
}

impl Reading {
    /// The model in the size the project says, and what corrected it. It is done here and nowhere
    /// else: all that comes after sees a model of that size. When it cannot be done, the model has
    /// the size its file says, and a finding tells why.
    pub fn corrected(mut self, size: SaidSize) -> (Self, Option<Correction>) {
        let why = match size {
            Ok(None) => return (self, None),
            Ok(Some(correction)) => {
                if self.model.scale(correction.factor) {
                    return (self, Some(correction));
                }
                let Correction { factor, place } = correction;
                format!("{factor} times larger, by {place:?}, is too large")
            }
            Err(why) => why,
        };
        let what = format!("the model has the size its file says: {why}");
        self.findings
            .push(Finding::new(FindingKind::NotCorrected, "", what));
        (self, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is proposed for the first of these models, given with their longest side in metres.
    fn proposed(corrected: &[(&str, f64)], models: &[(&str, f64)]) -> Option<(String, f64)> {
        let root = Path::new("/shop");
        let factors = corrected
            .iter()
            .map(|(place, by)| ((*place).to_owned(), *by));
        let models: Vec<_> = models
            .iter()
            .map(|(path, height)| {
                let size = Size {
                    width: height / 2.0,
                    depth: 0.0,
                    height: *height,
                };
                (root.join(path), size)
            })
            .collect();
        let sizes = models.iter().map(|(path, size)| (path.as_path(), *size));
        Sizes::new(root, factors.collect())
            .proposed(&models[0].0, sizes)
            .map(|correction| (correction.place, correction.factor))
    }

    fn of(place: &str, factor: f64) -> Option<(String, f64)> {
        Some((place.to_owned(), factor))
    }

    #[test]
    fn the_folder_of_a_pack_is_proposed() {
        // Most of them are over a centimetre: a quarter is enough. What is beside the pack is not in it,
        // nor is a folder whose name begins the same.
        let pack = [
            ("kit/seats/stool.glb", 0.0045),
            ("kit/seats/chair.glb", 0.0098),
            ("kit/seats/bench.glb", 0.012),
            ("kit/walls/wall.glb", 0.038),
            ("kit/walls/door.glb", 0.021),
            ("kit/beds/bed.glb", 0.02),
            ("kit/beds/sofa.glb", 0.022),
            ("kitchen/table.glb", 1.4),
        ];
        assert_eq!(proposed(&[], &pack), of("kit/", 100.0));
        // Less than a quarter of the whole pack, but not of the folder.
        let beds = [("kit/beds/long.glb", 0.03), ("kit/beds/high.glb", 0.02)];
        let more = [&pack[..], &beds].concat();
        assert_eq!(proposed(&[], &more), of("kit/seats/", 100.0));
        // A model that is ordinary, in the folder above, stops there too.
        let more = [&pack[..], &[("kit/box.glb", 0.6)]].concat();
        assert_eq!(proposed(&[], &more), of("kit/seats/", 100.0));
        // Without anything else, it is the whole project.
        assert_eq!(proposed(&[], &pack[..7]), of("./", 100.0));

        // Neither what is not in the project, nor a script, which is in metres, says anything.
        let others = [("/far/table.glb", 1.0), ("kit/seats/made.kasset", 1.0)];
        let more = [&pack[..], &others].concat();
        assert_eq!(proposed(&[], &more), of("kit/", 100.0));

        // When a hundred is not enough, then what is too large, in centimetres and in millimetres.
        let kit = |a, b| [("kit/a.glb", a), ("kit/b.glb", b), ("lamp.glb", 0.6)];
        assert_eq!(proposed(&[], &kit(8e-6, 2e-5)), of("kit/", 1000.0));
        let kit = |a, b| [("kit/a.glb", a), ("kit/b.glb", b), ("lamp.glb", 3.0)];
        assert_eq!(proposed(&[], &kit(1200.0, 90.0)), of("kit/", 0.01));
        assert_eq!(proposed(&[], &kit(3000.0, 2100.0)), of("kit/", 0.001));
    }

    #[test]
    fn without_such_a_folder_the_model_is_proposed() {
        let beside = [("kit/screw.glb", 0.008), ("kit/chair.glb", 0.9)];
        assert_eq!(proposed(&[], &beside), of("kit/screw.glb", 100.0));
        let beside = [("kit/sign.glb", 2400.0), ("kit/chair.glb", 0.9)];
        assert_eq!(proposed(&[], &beside), of("kit/sign.glb", 0.001));

        // Nothing for one that is not strange, for a script, nor for one whose size is not known.
        assert_eq!(proposed(&[], &[("kit/bolt.glb", 0.01)]), None);
        assert_eq!(proposed(&[], &[("kit/made.kasset", 0.001)]), None);
        assert_eq!(proposed(&[], &[("kit/flat.glb", 0.0)]), None);
        assert_eq!(proposed(&[], &[("kit/odd.glb", f64::INFINITY)]), None);
        // Nor for one that the project corrects, or says to be right.
        assert_eq!(proposed(&[("kit/", 1.0)], &beside), None);
    }

    #[test]
    fn a_factor_reads_well() {
        for (said, real, expected) in [
            (0.007_700_000_1, 0.77, "100"),
            (77.000_01, 0.77, "0.01"),
            (1.0, 2.54, "2.54"),
            (0.7, 1.0, "1.42857"),
            (1.0, 1.0, "1"),
        ] {
            let factor = factor_between(said, real).unwrap();
            assert_eq!(factor.to_string(), expected);
        }
        for (said, real) in [(0.0, 1.0), (1.0, 0.0), (1e-9, 1.0), (1e9, 1.0), (0.0, 0.0)] {
            assert_eq!(factor_between(said, real), None, "{said} {real}");
        }
    }

    #[test]
    fn a_length_without_a_unit_is_in_the_one_that_was_read() {
        for (text, unit, expected) in [
            ("77", Some("cm"), Some(0.77)),
            (" 77 ", Some("cm"), Some(0.77)),
            ("77 cm", Some("m"), Some(0.77)),
            ("0.8 m", Some("cm"), Some(0.8)),
            ("770 mm", Some("cm"), Some(0.77)),
            ("770mm", None, Some(0.77)),
            ("1.2", Some("m"), Some(1.2)),
            // Which numbers make sense is for who asks.
            ("0", Some("cm"), Some(0.0)),
            ("-3", Some("m"), Some(-3.0)),
            ("77", None, None),
            ("", Some("cm"), None),
            ("cm", Some("cm"), None),
            ("77 km", Some("cm"), None),
            ("7 7", Some("cm"), None),
            ("1,2", Some("m"), None),
        ] {
            assert_eq!(in_metres(text, unit), expected, "{text:?} {unit:?}");
        }
    }

    #[test]
    fn a_side_reads_as_it_was_typed() {
        let chair = [0.45, 0.5, 0.87];
        assert_eq!(factor_of_side(chair, 2, 0.77), Some(0.885));
        assert_eq!(factor_of_side(chair, 2, 0.87), Some(1.0));
        let small = [0.0045, 0.005, 0.0087];
        assert_eq!(factor_of_side(small, 2, 0.87), Some(100.0));
        // A small side makes no mistake on a long one.
        for (said, side, real) in [
            ([0.013, 2.4, 0.7], 0, 0.011),
            ([0.33, 0.021, 1.713], 1, 0.02),
            ([812.0, 40.0, 95.0], 2, 1.0),
        ] {
            let exact = real / said[side];
            let short = factor_of_side(said, side, real).unwrap();
            for length in said {
                let [short, exact] = [short, exact].map(|by| (length * by * 1e3).round());
                assert_eq!(short, exact, "{length} of {said:?}");
            }
        }

        // A side without a length, a factor out of the limits, and what leaves nothing of the model.
        for (said, side, real) in [
            ([0.5, 0.0, 0.5], 1, 0.1),
            (chair, 2, 0.0),
            (chair, 2, f64::INFINITY),
            (chair, 2, f64::NAN),
            (chair, 2, 1e9),
            (chair, 2, 1e-9),
            ([1e-3, 1e-3, 1e-3], 0, 2e-8),
            ([1e9, 1e9, 1e9], 0, 1e14),
        ] {
            assert_eq!(factor_of_side(said, side, real), None, "{said:?} {real}");
        }
    }
}
