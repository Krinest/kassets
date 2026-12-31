//! What the variants and the trials of a model lost, and what is given back in all of them at
//! once: a part that is not there any more, or the model itself.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};

use super::{MODEL, VARIANTS, Variant, VariantError, Variants, values_of, with_values};
use crate::changes::text::{self, TextError, Wrong};
use crate::changes::{Changes, Giving, Known, Lost, Places, lost_but};
use crate::folder::FolderError;
use crate::rewrite::{self, Step, Stopped, Why};
use crate::trials::{Found, TrialError, Trials};

/// The parts that the variants and the trials of a model say, and that it does not have.
#[derive(Debug, Default)]
pub struct Losses {
    pub parts: Vec<Lost>,
    /// Whose changes were looked at, in the order of the ranks that [`Lost::set`] gives.
    pub holders: Vec<Holder>,
    /// The files that are not understood, and why. They may have lost something too.
    pub unread: Vec<(PathBuf, VariantError)>,
}

/// All that is changed on a model, in its variants and in its trials.
#[derive(Debug, Default)]
pub struct AllChanges {
    pub changes: Vec<Changes>,
    /// Who says each of them.
    pub holders: Vec<Holder>,
    /// The files that are not understood, and why.
    pub unread: Vec<(PathBuf, VariantError)>,
}

impl AllChanges {
    /// The parts they say and that the model does not have. For the model of a script, those that
    /// are `known` to come back with other settings are left out.
    pub fn lost(self, places: &Places, known: &Known) -> Losses {
        let all: Vec<&Changes> = self.changes.iter().collect();
        Losses {
            parts: lost_but(places, known, &all),
            holders: self.holders,
            unread: self.unread,
        }
    }
}

/// Who says some changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holder {
    /// A variant, by the name of its file without `.toml`.
    Variant(String),
    /// The trial of a variant, there or not, or the one of the model as opened.
    Trial(Option<String>),
}

/// What stays with a model that is gone when its trials are given, by the names alone. By the variant of
/// each trial, None for the one of the model as opened: a trial that is not here goes as a whole.
pub type Staying = BTreeMap<Option<String>, Changes>;

/// What was given, and what it takes to take it back.
#[derive(Debug, Default)]
pub struct Given {
    steps: Vec<Step>,
    /// The files that were written.
    pub holders: Vec<Holder>,
    /// The files that are not understood, and why. They are as they were.
    pub unread: Vec<(PathBuf, VariantError)>,
    /// What was wrong in the changes, as [`Variant::wrong`] says it.
    pub wrong: Vec<(PathBuf, Vec<Wrong>)>,
    /// The trials that stay with the model that is gone, by their variants: the other one has its own.
    pub stayed: Vec<Option<String>>,
}

/// Why nothing was given, or taken back.
#[derive(Debug)]
pub enum GiveError {
    /// The model that takes the variants is not one of the project.
    Model(FolderError),
    /// The variants, or the trials, cannot be looked for.
    Files(VariantError),
    /// This file cannot be written, or is not the one that was read.
    File(PathBuf, VariantError),
    /// The same, but some of the files that were done could not be put back. The first path is the
    /// one that stopped it all.
    Half {
        file: PathBuf,
        why: VariantError,
        left: Vec<PathBuf>,
    },
}

impl fmt::Display for GiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Model(error) => write!(f, "the model: {error}"),
            Self::Files(error) => error.fmt(f),
            Self::File(file, why) => of_file(f, file, why),
            Self::Half { file, why, left } => {
                of_file(f, file, why)?;
                f.write_str(". Not put back as they were:")?;
                left.iter()
                    .try_for_each(|file| write!(f, " {}", file.display()))
            }
        }
    }
}

fn of_file(f: &mut fmt::Formatter<'_>, file: &Path, why: &VariantError) -> fmt::Result {
    match why {
        VariantError::Changed => write!(f, "{} was changed by something else", file.display()),
        why => write!(f, "{}: {why}", file.display()),
    }
}

impl std::error::Error for GiveError {}

impl From<VariantError> for GiveError {
    fn from(error: VariantError) -> Self {
        Self::Files(error)
    }
}

impl From<io::Error> for GiveError {
    fn from(error: io::Error) -> Self {
        Self::Files(error.into())
    }
}

impl From<Stopped> for GiveError {
    fn from(stopped: Stopped) -> Self {
        let file = stopped.path;
        let why = match stopped.why {
            Why::Changed => VariantError::Changed,
            Why::Io(error) => VariantError::Io(error),
        };
        if stopped.left.is_empty() {
            return Self::File(file, why);
        }
        Self::Half {
            file,
            why,
            left: stopped.left,
        }
    }
}

/// The files of a model.
#[derive(Default)]
struct Files {
    variants: Vec<Variant>,
    /// The file of each trial, its variant, and what it holds.
    trials: Vec<(PathBuf, Option<String>, Found)>,
    unread: Vec<(PathBuf, VariantError)>,
    /// The variants of the model that are not understood.
    damaged: HashSet<String>,
}

impl Variants {
    /// The parts that a model does not have any more, with what was set on them in each of its
    /// variants and of its trials. What a window holds and has not written is not seen.
    pub fn lost(
        &self,
        trials: &Trials,
        model: &Path,
        places: &Places,
    ) -> Result<Losses, VariantError> {
        let all = self.all_changes(trials, model)?;
        Ok(all.lost(places, &Known::default()))
    }

    /// What is changed on a model, there or not, in each of its variants and of its trials. What a
    /// window holds and has not written is not seen.
    pub fn all_changes(&self, trials: &Trials, model: &Path) -> Result<AllChanges, VariantError> {
        let files = self.files_of(trials, model)?;
        let mut holders = Vec::new();
        let mut all: Vec<Changes> = Vec::new();
        for variant in files.variants {
            holders.push(Holder::Variant(variant.file));
            all.push(variant.changes);
        }
        for (_, variant, found) in files.trials {
            holders.push(Holder::Trial(variant));
            all.push(found.read.changes.rebased(found.from(), &self.opened));
        }
        Ok(AllChanges {
            changes: all,
            holders,
            unread: files.unread,
        })
    }

    /// Gives a part that is not in the model any more to one that is, in all the variants and all
    /// the trials that say it: see [`Changes::given`]. All these files are written, or none.
    ///
    /// A window first writes the trials it holds, and opens them again after.
    pub fn give_part(
        &self,
        trials: &Trials,
        model: &Path,
        giving: &Giving,
    ) -> Result<Given, GiveError> {
        let files = self.files_of(trials, model)?;
        let mut given = Given {
            unread: files.unread,
            ..Given::default()
        };
        // The numbers of the changes of each variant, before and after.
        let mut numbers: HashMap<String, (String, String)> = HashMap::new();
        for variant in files.variants {
            let path = self.path_of(&variant.file)?;
            let at = |why: VariantError| GiveError::File(path.clone(), why);
            // As they are written, with their paths from the project.
            let mut read = crate::trials::read(&variant.bytes).map_err(|why| at(why.into()))?;
            if !read.give(giving) {
                continue;
            }
            let content = (variant.content.clone(), variant.size);
            let like = Variant {
                unknown: read.unknown,
                ..variant
            };
            let text = self.text(
                &like.name,
                &like.model,
                &content,
                &read.changes,
                Some(&like),
            );
            let new = text.and_then(|text| self.understood(&like.file, text.into_bytes()));
            let new = new.map_err(at)?;
            numbers.insert(like.file.clone(), (like.number, new.number));
            given.wrong_in(&path, read.wrong);
            given.steps.push(Step {
                path,
                before: Some(like.bytes),
                after: Some(new.bytes),
            });
            given.holders.push(Holder::Variant(like.file));
        }
        for (path, variant, mut found) in files.trials {
            let at = |why: TextError| GiveError::File(path.clone(), why.into());
            let is_touched = found.read.give(giving);
            // The variant was changed here, and by nobody else.
            let base = found.base().map(str::to_owned);
            let numbers = variant.as_ref().and_then(|variant| numbers.get(variant));
            let new = numbers.filter(|(before, _)| base.as_ref() == Some(before));
            if !is_touched && new.is_none() {
                continue;
            }
            let base = new.map(|(_, after)| after.clone()).or(base);
            let text = found.written(base.as_deref()).map_err(at)?;
            crate::trials::read_trial(&text).map_err(at)?;
            given.wrong_in(&path, found.read.wrong);
            given.steps.push(Step {
                path,
                before: Some(found.bytes),
                after: Some(text),
            });
            given.holders.push(Holder::Trial(variant));
        }
        self.write_all(trials, &given.steps)?;
        Ok(given)
    }

    /// Gives all the variants of a model, by the path they say, to another one of the project, with
    /// their trials and the one of the model as opened. All these files are written, or none. In
    /// the variants, only the lines of the model change.
    ///
    /// What is `staying` is all that is left of the trials of the first one.
    ///
    /// A window first writes the trials it holds, and opens them again after.
    pub fn give_model(
        &self,
        trials: &Trials,
        from: &Path,
        to: &Path,
        staying: &Staying,
    ) -> Result<Given, GiveError> {
        let to = self.project.locate(to).map_err(GiveError::Model)?;
        if to == from {
            return Ok(Given::default());
        }
        let inside = self.path_in(&to).ok_or(VariantError::NotUtf8)?;
        let whole = to.to_str().ok_or(VariantError::NotUtf8)?;
        let content = match self.content_of(&to) {
            Err(VariantError::Model(why)) => return Err(GiveError::Model(why)),
            content => content?,
        };
        let mut own = vec![(MODEL, text::on_one_line(&inside))];
        own.extend(values_of(&content));

        let files = self.files_of(trials, from)?;
        let mut given = Given {
            unread: files.unread,
            ..Given::default()
        };
        for variant in files.variants {
            let path = self.path_of(&variant.file)?;
            let new = with_values(&variant, &own).map_err(VariantError::from);
            let new = new.and_then(|text| self.understood(&variant.file, text.into_bytes()));
            let new = new.map_err(|why| GiveError::File(path.clone(), why))?;
            given.steps.push(Step {
                path,
                before: Some(variant.bytes),
                after: Some(new.bytes),
            });
            given.holders.push(Holder::Variant(variant.file));
        }
        for (path, variant, mut found) in files.trials {
            // It stays with its variant.
            if variant
                .as_ref()
                .is_some_and(|it| files.damaged.contains(it))
            {
                continue;
            }
            let at = |why: TextError| GiveError::File(path.clone(), why.into());
            let before = found.bytes.clone();
            let mut left = None;
            if let Some(staying) = staying.get(&variant) {
                let rest = found.take_out(staying);
                if found.read.changes.is_empty() {
                    continue;
                }
                if !rest.read.changes.is_empty() {
                    left = Some(rest.written(rest.base()).map_err(at)?);
                    found.bytes = found.written(found.base()).map_err(at)?;
                    given.wrong_in(&path, mem::take(&mut found.read.wrong));
                }
            }
            let text = found.with_model(whole).map_err(at)?;
            let new = trials.path_of(whole, variant.as_deref());
            // It was given already when a machine stopped before the first one was cut.
            let is_there = fs::symlink_metadata(&new).is_ok();
            let is_given =
                is_there && !new.is_symlink() && rewrite::holds(&new, Some(text.as_slice()))?;
            if is_there && !is_given {
                given.stayed.push(variant);
                continue;
            }
            // In this order: a machine that stops between the two leaves the trial twice.
            if !is_given {
                given.steps.push(Step {
                    path: new,
                    before: None,
                    after: Some(text),
                });
            }
            given.steps.push(Step {
                path,
                before: Some(before),
                after: left,
            });
            given.holders.push(Holder::Trial(variant));
        }
        self.write_all(trials, &given.steps)?;
        Ok(given)
    }

    /// Puts back all the files that were written, to the byte, or none of them when one is not any
    /// more as it was given.
    pub fn take_back(&self, trials: &Trials, given: &Given) -> Result<(), GiveError> {
        let steps: Vec<Step> = given.steps.iter().rev().map(Step::reversed).collect();
        self.write_all(trials, &steps)
    }

    fn write_all(&self, trials: &Trials, steps: &[Step]) -> Result<(), GiveError> {
        if steps.is_empty() {
            return Ok(());
        }
        // No link is followed there: it may have become one.
        self.files.folder().map_err(VariantError::from)?;
        let variants = self.root().join(VARIANTS);
        let has_trials = steps.iter().any(|it| !it.path.starts_with(&variants));
        let _lock = has_trials.then(|| trials.lock()).transpose()?;
        rewrite::all(steps).map_err(GiveError::from)
    }

    fn files_of(&self, trials: &Trials, model: &Path) -> Result<Files, VariantError> {
        let listed = self.list()?;
        let mut files = Files {
            unread: listed.unread,
            ..Files::default()
        };
        for of_model in listed.variants.chunk_by(|a, b| a.model == b.model) {
            let said = &of_model[0].model;
            if said != model && self.project.locate(said).ok().as_deref() != Some(model) {
                continue;
            }
            for it in of_model {
                match self.open(&it.file) {
                    Ok(variant) => files.variants.push(variant),
                    // Removed meanwhile.
                    Err(VariantError::NotThere) => {}
                    Err(why) => {
                        files.unread.push((self.path_of(&it.file)?, why));
                        files.damaged.insert(it.file.clone());
                    }
                }
            }
        }
        let model = model.to_str().ok_or(VariantError::NotUtf8)?;
        for (path, variant) in trials.of_model(model)? {
            if path.is_symlink() {
                files.unread.push((path.clone(), VariantError::Link(path)));
                continue;
            }
            match Trials::found(&path, model, variant.as_deref()) {
                Ok(Some(found)) => files.trials.push((path, variant, found)),
                Ok(None) => {}
                Err(why) => files.unread.push((path, of_trial(why))),
            }
        }
        Ok(files)
    }
}

impl Given {
    fn wrong_in(&mut self, path: &Path, wrong: Vec<Wrong>) {
        if !wrong.is_empty() {
            self.wrong.push((path.to_owned(), wrong));
        }
    }
}

/// Why the file of a trial is not understood.
fn of_trial(why: TrialError) -> VariantError {
    match why {
        TrialError::Text(why) => VariantError::Text(why),
        TrialError::Later(_, version) => VariantError::Text(TextError::Newer(version)),
        TrialError::Io(error) => VariantError::Io(error),
        // It was written over since it was listed.
        _ => VariantError::Changed,
    }
}
