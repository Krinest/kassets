//! The size of a model whose file says a wrong unit, corrected by a factor. `docs/kassets-toml.md`
//! says it for whoever uses it. Nothing here touches the disk: `project` keeps the factors.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::categories::{place_of, place_of_folder};
use crate::{Finding, FindingKind, Reading};

/// From a micrometre taken for a metre to the contrary: no unit is farther from another.
const SMALLEST: f64 = 1e-6;
const LARGEST: f64 = 1e6;

/// How far a factor may be from the length it was made from, so that it reads well.
const NEAR: f64 = 1e-5;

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
    let rounded = (0..17).filter_map(|digits| format!("{exact:.digits$e}").parse().ok());
    let mut near = rounded.filter(|short: &f64| (short / exact - 1.0).abs() <= NEAR);
    near.find(|short| factor(*short).is_ok())
}

/// The factor of a model, and the place it is given for.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Correction {
    pub factor: f64,
    /// The model or a folder it is in, as it is written: from the root of the project.
    pub place: String,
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
        let inside = model.strip_prefix(&self.root).ok()?;
        let folders = inside.ancestors().skip(1).filter_map(place_of_folder);
        let mut places = place_of(inside).into_iter().chain(folders);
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
        self.findings.push(Finding {
            kind: FindingKind::NotCorrected,
            place: String::new(),
            what: format!("the model has the size its file says: {why}"),
            count: 1,
        });
        (self, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
