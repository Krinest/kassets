//! `ka size`: the sizes of the models whose files say a wrong unit, and the factors that correct them.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::{fs, path};

use clap::{Args, Subcommand};
use kassets_core::facts::{self, Size};
use kassets_core::project::{self, Done};
use kassets_core::scripts::is_script;
use kassets_core::sizes::{self, Correction, Sizes};
use kassets_core::{Folder, Limits, is_model, read_model};
use serde::Serialize;

use crate::categories::{action, by_folder, failed};
use crate::output::{self, Code, Failure, length, shown};
use crate::validate::listable;

#[derive(Args)]
pub struct Options {
    /// A folder of the project [default: the project of the models given, or else the current folder]
    #[arg(long, global = true)]
    folder: Option<PathBuf>,
    #[command(subcommand)]
    change: Option<Change>,
}

#[derive(Subcommand)]
enum Change {
    /// Correct the size of models, or of all that folders hold. The files are not modified
    Set {
        /// The models or the folders
        #[arg(required = true, value_name = "MODEL OR FOLDER")]
        paths: Vec<PathBuf>,
        #[command(flatten)]
        real: Real,
    },
    /// Take back what was set for models or folders
    Reset {
        #[arg(required = true, value_name = "MODEL OR FOLDER")]
        paths: Vec<PathBuf>,
    },
}

// How the real size is said: one of them. Not for the help, where it would be the one of `set`.
#[derive(Args)]
#[group(required = true, multiple = false)]
struct Real {
    /// So many times what the file says, such as 100 or 0.01
    #[arg(long, value_name = "N", value_parser = factor, allow_negative_numbers = true)]
    factor: Option<f64>,
    /// The real width of each model, such as 77cm, 1.2m or 770mm
    #[arg(long, value_name = "LENGTH", value_parser = metres)]
    width: Option<f64>,
    /// Its real depth
    #[arg(long, value_name = "LENGTH", value_parser = metres)]
    depth: Option<f64>,
    /// Its real height
    #[arg(long, value_name = "LENGTH", value_parser = metres)]
    height: Option<f64>,
}

fn factor(text: &str) -> Result<f64, &'static str> {
    sizes::factor(text.trim().parse().unwrap_or(f64::NAN))
}

fn metres(text: &str) -> Result<f64, &'static str> {
    let is_length = |metres: &f64| metres.is_finite() && *metres > 0.0;
    in_metres(text)
        .filter(is_length)
        .ok_or("a length is above 0 and has its unit: 77cm, 1.2m or 770mm")
}

/// A number with its unit, whatever number it is.
pub(crate) fn in_metres(text: &str) -> Option<f64> {
    // The longest first: `m` ends them all.
    let units = [("mm", 1e3), ("cm", 1e2), ("m", 1.0)];
    let text = text.trim();
    units.into_iter().find_map(|(unit, in_a_metre)| {
        let number: f64 = text.strip_suffix(unit)?.trim_end().parse().ok()?;
        Some(number / in_a_metre)
    })
}

#[derive(Serialize)]
struct Listing {
    /// `kassets.toml`, by the folder given, or its whole path when it is not in that folder.
    file: String,
    /// As they are written, by place.
    corrections: Vec<Correction>,
}

#[derive(Serialize)]
struct Changed {
    /// `written`, `removed` or `unchanged`.
    action: &'static str,
    /// The places whose factor is another, or is gone.
    changed: Vec<String>,
    /// The scripts of the folders that were given, by place: no factor applies to them.
    left: Vec<String>,
    #[serde(flatten)]
    listing: Listing,
}

/// A model or a folder of the command.
struct Given<'a> {
    path: &'a Path,
    /// Its real path, or what it would be.
    real: PathBuf,
    is_there: bool,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let current = listable(options.folder.as_deref())?;
    let given = match &options.change {
        None => Vec::new(),
        Some(Change::Set { paths, .. }) => given(paths, false)?,
        Some(Change::Reset { paths }) => given(paths, true)?,
    };
    let folder = match options.folder {
        Some(_) => current.clone(),
        None => project_of(&given, &current)?,
    };
    let file = project::file_of(&folder);
    let file = by_folder(file, &current, options.folder.as_deref());
    let before = project::sizes(&folder).map_err(|error| failed(&file, &error))?;
    let listing = |sizes: &Sizes| Listing {
        file: file.to_string_lossy().into_owned(),
        corrections: all(sizes),
    };

    let Some(change) = &options.change else {
        if json {
            return Ok(output::print_document(&listing(&before), Code::Done));
        }
        return Ok(output::print(&listed(&before), Code::Done));
    };
    let mut changes = BTreeMap::new();
    let mut lines = Vec::new();
    let mut left = BTreeSet::new();
    match change {
        Change::Set { real, .. } => {
            // All that a model is made of may be read there.
            let root = Folder::open(project::root_of(&folder))
                .map_err(|error| Failure::unreadable(&file, error.to_string()))?;
            for given in &given {
                let place = given.place(&before)?;
                let (factor, size) = real.of(given, &root)?;
                let size = size.map_or(String::new(), |size| format!(", {}", sides(size)));
                lines.push(format!("{}: × {factor}{size}\n", shown(&place)));
                changes.insert(place, Some(factor));
                if given.is_folder() {
                    left.extend(given.scripts(&before)?);
                }
            }
        }
        Change::Reset { .. } => {
            for given in &given {
                changes.extend(given.taken_back(&before)?);
            }
        }
    }
    let said_of_left: String = left
        .iter()
        .map(|place| format!("left: {}, a script says its own size\n", shown(place)))
        .collect();
    let kept = project::correct(&folder, &changes);
    let (after, done) = kept.map_err(|error| failed(&file, &error))?;
    if let Change::Reset { .. } = change {
        lines.extend(given.iter().map(|given| given.now(&after)));
    }

    if json {
        let places = changes.into_keys();
        let body = Changed {
            action: action(done),
            changed: places
                .filter(|place| before.get(place) != after.get(place))
                .collect(),
            left: left.into_iter().collect(),
            listing: listing(&after),
        };
        return Ok(output::print_document(&body, Code::Done));
    }
    let file = shown(&file.to_string_lossy());
    let end = match done {
        Done::Unchanged => {
            let said = said_of_left + "nothing to change\n";
            return Ok(output::print(&said, Code::Done));
        }
        Done::Written => format!("written: {file}\n"),
        Done::Removed => format!("removed: {file}, no correction is left\n"),
    };
    Ok(output::print(
        &(lines.concat() + &said_of_left + &end),
        Code::Done,
    ))
}

fn all(sizes: &Sizes) -> Vec<Correction> {
    let all = sizes.iter().map(|(place, factor)| Correction {
        factor,
        place: place.to_owned(),
    });
    all.collect()
}

fn listed(sizes: &Sizes) -> String {
    let rows: Vec<_> = sizes
        .iter()
        .map(|(place, factor)| (factor.to_string(), shown(place)))
        .collect();
    let width = rows.iter().map(|(factor, _)| factor.len()).max();
    let Some(width) = width else {
        return "no size is corrected\n".to_owned();
    };
    let rows = rows
        .iter()
        .map(|(factor, place)| format!("× {factor:<width$}  {place}\n"));
    rows.collect()
}

fn sides(size: Size) -> String {
    let sides = [size.width, size.depth, size.height].map(length);
    format!("{} (width × depth × height)", sides.join(" × "))
}

/// The real paths of those of the command. One that is gone may still have a correction to take back.
fn given(paths: &[PathBuf], may_be_gone: bool) -> Result<Vec<Given<'_>>, Failure> {
    let real = |path: &PathBuf| match fs::canonicalize(path) {
        Ok(real) => Ok((real, true)),
        Err(error) if may_be_gone && error.kind() == io::ErrorKind::NotFound => {
            Ok((gone(path).ok_or(error)?, false))
        }
        Err(error) => Err(error),
    };
    let given = paths.iter().map(|path| {
        let (real, is_there) =
            real(path).map_err(|error| Failure::unreadable(path, error.to_string()))?;
        Ok(Given {
            path,
            real,
            is_there,
        })
    });
    given.collect()
}

/// The path of what is not there any more, from the nearest folder that is.
pub(crate) fn gone(path: &Path) -> Option<PathBuf> {
    let whole = path::absolute(path).ok()?;
    let there = whole.ancestors().find(|above| above.is_dir())?;
    let rest = whole.strip_prefix(there).ok()?;
    let is_plain = rest.components().all(|c| matches!(c, Component::Normal(_)));
    let there = fs::canonicalize(there).ok()?;
    is_plain.then(|| there.join(rest))
}

/// The project that the models are in: the one that whoever opens them alone finds. The current folder
/// when nothing is kept around them.
fn project_of(given: &[Given], current: &Folder) -> Result<Folder, Failure> {
    let mut roots = BTreeSet::new();
    for given in given {
        let above = given.real.ancestors().find(|above| above.is_dir());
        let above = above.unwrap_or(&given.real);
        let unreadable = |error: io::Error| Failure::unreadable(given.path, error.to_string());
        let folder = Folder::open(above).map_err(unreadable)?;
        let root = project::around(&folder).unwrap_or(project::root_of(current));
        roots.insert(root.to_owned());
    }
    if roots.len() > 1 {
        let what = "they are not all in the same project: give those of one at a time";
        return Err(Failure::usage(what));
    }
    match roots.pop_first() {
        // The folder one is in is kept: the file stays, empty, when it says alone where the project is.
        Some(root) if root != project::root_of(current) => {
            Folder::open(&root).map_err(|error| Failure::unreadable(&root, error.to_string()))
        }
        _ => Ok(current.clone()),
    }
}

impl Given<'_> {
    fn is_folder(&self) -> bool {
        self.real.is_dir()
    }

    fn place(&self, sizes: &Sizes) -> Result<String, Failure> {
        if !self.is_folder() && is_script(&self.real) {
            let what = "it is a script: its size is the one that its text says, in metres. \
                        Change it there";
            let file = Some(self.path);
            return Err(Failure::of_kind(Code::Usage, "a_script", file, what));
        }
        if !self.is_folder() && !is_model(&self.real) {
            let what = "it is neither a model nor a folder";
            return Err(Failure::usage_of(self.path, what));
        }
        sizes.place(&self.real, self.is_folder()).ok_or_else(|| {
            let what = "it is not in the project, or its name is not UTF-8: --folder says where the \
                        project is";
            Failure::usage_of(self.path, what)
        })
    }

    /// The scripts that give a model in this folder, by place: no factor applies to them.
    fn scripts(&self, sizes: &Sizes) -> Result<Vec<String>, Failure> {
        let folder = Folder::open(&self.real)
            .map_err(|error| Failure::unreadable(self.path, error.to_string()))?;
        let files = folder.models_and_scripts().files.into_iter();
        let scripts = files.filter(|file| is_script(file));
        Ok(scripts
            .filter_map(|file| sizes.place(&file, false))
            .collect())
    }

    /// The places to take back. Whether what is gone was a folder is not known.
    fn taken_back(&self, sizes: &Sizes) -> Result<Vec<(String, Option<f64>)>, Failure> {
        let places = [false, true].map(|is_folder| sizes.place(&self.real, is_folder));
        let places = places.into_iter().flatten();
        let places: Vec<_> = places.filter(|place| sizes.get(place).is_some()).collect();
        if places.is_empty() {
            if !self.is_there {
                let what = "it is not there, and nothing corrects it";
                return Err(Failure::usage_of(self.path, what));
            }
            self.place(sizes)?;
        }
        Ok(places.into_iter().map(|place| (place, None)).collect())
    }

    /// What is said of it once its own correction is taken back.
    fn now(&self, sizes: &Sizes) -> String {
        let name = shown(&self.path.to_string_lossy());
        if !self.is_folder() && is_script(&self.real) {
            return format!("{name}: a script says its own size\n");
        }
        match sizes.of(&self.real) {
            Some(Correction { factor, place }) => {
                format!("{name}: × {factor}, by {}\n", shown(&place))
            }
            None => format!("{name}: as the file says\n"),
        }
    }
}

impl Real {
    /// The factor for a model or a folder, and the size it gives to a model.
    fn of(&self, given: &Given, root: &Folder) -> Result<(f64, Option<Size>), Failure> {
        let wrong = |what: &str| Failure::usage_of(given.path, what);
        let asked = [
            ("width", 0, self.width),
            ("depth", 2, self.depth),
            ("height", 1, self.height),
        ];
        let asked = asked.into_iter().find_map(|(side, axis, metres)| {
            let metres = metres?;
            Some((side, axis, metres))
        });
        if given.is_folder() {
            let what =
                "a folder has no length: give a factor with --factor, or the length of a model";
            // One of the four is there.
            return Ok((self.factor.ok_or_else(|| wrong(what))?, None));
        }

        let reading = read_model(root, &given.real, &Limits::default());
        let reading = reading.map_err(|error| Failure::from(error).of(given.path))?;
        let said = reading.model.bounds().map(|bounds| bounds.size());
        let factor = match (asked, self.factor) {
            (Some((side, axis, real)), _) => {
                let said = said.ok_or_else(|| wrong("nothing is shown: it has no size"))?;
                let factor = sizes::factor_between(f64::from(said[axis]), real);
                factor.ok_or_else(|| {
                    let said = length(f64::from(said[axis]));
                    let real = length(real);
                    wrong(&format!(
                        "its {side} is {said}, and no factor that makes sense gives {real}"
                    ))
                })?
            }
            (None, Some(factor)) => factor,
            (None, None) => return Err(wrong("--factor or a length is missing")),
        };
        let correction = Correction {
            factor,
            place: String::new(),
        };
        let (reading, corrected) = reading.corrected(Ok(Some(correction)));
        let size = reading.model.bounds();
        let size = size.map(|bounds| facts::size(bounds.size()));
        let is_point = |size: &Size| size.width.max(size.depth).max(size.height) == 0.0;
        if corrected.is_none() || size.as_ref().is_some_and(is_point) {
            return Err(wrong(&format!("{factor} times its size makes no sense")));
        }
        Ok((factor, size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_has_its_unit() {
        for (text, expected) in [
            ("77cm", 0.77),
            ("1.2 m", 1.2),
            (" 770mm ", 0.77),
            ("2m", 2.0),
        ] {
            assert_eq!(metres(text), Ok(expected), "{text}");
        }
        for text in [
            "77", "", "m", "0m", "-1m", "infm", "NaNcm", "1,2m", "1km", "1 inch",
        ] {
            assert!(metres(text).is_err(), "{text}");
        }
    }
}
