//! `ka engine`: what an engine gets of a model, or of a variant of it, and the command that settles what a
//! build refuses.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use clap::{Args, Subcommand, ValueEnum};
use kassets_core::Folder;
use kassets_core::engine::plan::{self, ChoiceError, Left, Plan, Stopped, Wanted};
use kassets_core::project::{self, Done};
use kassets_core::scripts::{self, is_script};
use kassets_core::solids::grouped;
use kassets_core::variants::{VARIANTS, VariantError};
use serde::Serialize;

use crate::categories::{action, by_folder, failed};
use crate::inspect::not_misnamed;
use crate::named::{ENDING, typed, word};
use crate::output::{self, Code, Failure, shown};
use crate::size::gone;
use crate::validate::listable;
use crate::variants;

/// How many of what needs one that is never made a message says.
const MOST_NEEDERS: usize = 3;

#[derive(Args)]
pub struct Options {
    /// A folder of the project [default: the project of the model, or else the current folder]
    #[arg(long, global = true)]
    folder: Option<PathBuf>,
    #[command(subcommand)]
    change: Change,
}

#[derive(Subcommand)]
enum Change {
    /// Say what an engine gets of a model, whatever its settings, or of one of its variants. Nothing is
    /// made: `ka export --all --plan` says what will be
    Set {
        model: PathBuf,
        /// always: made each time. on-demand: made when something that is made places it, as when
        /// nothing is said. never: not made, and what is made and places it is stopped
        #[arg(value_name = "WORD")]
        word: Word,
        /// Of this variant of the model, by its name or by its file, and not of the model
        #[arg(long, value_name = "NAME OR FILE", allow_hyphen_values = true)]
        variant: Option<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Word {
    Always,
    OnDemand,
    Never,
}

impl From<Word> for Wanted {
    fn from(word: Word) -> Self {
        match word {
            Word::Always => Self::Always,
            Word::OnDemand => Self::OnDemand,
            Word::Never => Self::Never,
        }
    }
}

#[derive(Serialize)]
struct Report {
    /// `written`, `removed` or `unchanged`.
    action: &'static str,
    /// From the root of the project.
    model: String,
    /// The name of its file.
    variant: Option<String>,
    wanted: Wanted,
    /// The file that says it, or that said it when it is removed: by the folder given, or its whole path
    /// when it is not in that folder.
    file: String,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let Change::Set {
        model,
        word,
        variant,
    } = &options.change;
    let wanted = Wanted::from(*word);
    let current = listable(options.folder.as_deref())?;
    let real = match fs::canonicalize(model) {
        // The line of a model that is gone may still be taken away.
        Err(error) if error.kind() == io::ErrorKind::NotFound && wanted == Wanted::OnDemand => {
            gone(model).ok_or(error)
        }
        real => real,
    };
    let real = real.map_err(|error| Failure::unreadable(model, error.to_string()))?;
    if wanted != Wanted::OnDemand {
        // A line that was written by hand for such a file may still be taken away.
        not_misnamed(model)?;
    }
    let found = match options.folder {
        Some(_) => None,
        None => around(&real),
    };
    let folder = match found {
        // The folder one is in is kept: `kassets.toml` stays, empty, when it says alone where the project is.
        Some(root) if root != project::root_of(&current) => {
            Folder::open(&root).map_err(|error| Failure::unreadable(&root, error.to_string()))?
        }
        _ => current.clone(),
    };
    let source = real.strip_prefix(project::root_of(&folder)).ok();
    let source = source.and_then(Path::to_str).ok_or_else(|| {
        let what = "it is not in the project, or its name is not UTF-8: --folder says where the \
                    project is";
        Failure::usage_of(model, what)
    })?;
    let variant = match variant {
        Some(given) => Some(variants::named(&folder, model, &real, given, "--variant")?.file),
        None => None,
    };
    let variant = variant.as_deref();

    // Before it is written: the file may say alone where the project is.
    let file = match variant {
        Some(file) => {
            let file = format!("{VARIANTS}/{file}{ENDING}");
            project::root_of(&folder).join(file)
        }
        None => project::file_of(&folder),
    };
    let done = plan::want(&folder, source, variant, wanted).map_err(|error| refused(&error))?;
    let file = by_folder(file, &current, options.folder.as_deref());
    let file = file.to_string_lossy().into_owned();
    if json {
        let report = Report {
            action: action(done),
            model: source.to_owned(),
            variant: variant.map(|file| format!("{file}{ENDING}")),
            wanted,
            file,
        };
        return Ok(output::print_document(&report, Code::Done));
    }
    let file = shown(&file);
    let end = match done {
        Done::Unchanged => return Ok(output::print("nothing to change\n", Code::Done)),
        Done::Written => format!("written: {file}\n"),
        Done::Removed => format!("removed: {file}, it had nothing left to say\n"),
    };
    let of = match variant {
        Some(file) => format!("{source}, {file}{ENDING}"),
        None => source.to_owned(),
    };
    let line = format!("{}: {}\n{end}", shown(&of), in_words(wanted));
    Ok(output::print(&line, Code::Done))
}

pub fn in_words(wanted: Wanted) -> &'static str {
    match wanted {
        Wanted::Always => "always",
        Wanted::OnDemand => "on demand",
        Wanted::Never => "never",
    }
}

/// The root of the project that something is kept in around a file, which may be gone.
fn around(file: &Path) -> Option<PathBuf> {
    let above = file.ancestors().skip(1).find(|above| above.is_dir())?;
    let folder = Folder::open(above).ok()?;
    project::around(&folder).map(Path::to_owned)
}

/// A file as it is found from the current folder.
pub fn from_here(whole: &Path) -> PathBuf {
    let here = env::current_dir().ok();
    let inside = here.and_then(|here| whole.strip_prefix(here).ok().map(Path::to_owned));
    inside.unwrap_or_else(|| whole.to_owned())
}

/// The command that says a word of a model of the project, or of a variant, as it is typed in a shell from
/// the current folder.
pub fn command(root: &Path, source: &str, variant: Option<&str>, wanted: Wanted) -> String {
    let whole = root.join(source);
    let is_found = match around(&whole) {
        Some(found) => found == root,
        None => Folder::open(Path::new(".")).is_ok_and(|here| project::root_of(&here) == root),
    };
    let mut said = "ka engine set".to_owned();
    if !is_found {
        said.push_str(&format!(" --folder {}", typed(&root.to_string_lossy())));
    }
    let path = from_here(&whole);
    let mut path = path.to_string_lossy().into_owned();
    if path.starts_with('-') {
        // It would be an option.
        path.insert_str(0, "./");
    }
    let wanted = match wanted {
        Wanted::Always => "always",
        Wanted::OnDemand => "on-demand",
        Wanted::Never => "never",
    };
    said.push_str(&format!(" {} {wanted}", typed(&path)));
    if let Some(variant) = variant {
        said.push_str(&format!(" --variant {}", word(variant)));
    }
    said
}

/// `a, b and c`, and no more than `most` of them.
pub fn listed(all: &[&str], most: usize) -> String {
    let (last, before) = match all {
        [] => return String::new(),
        [one] => return (*one).to_owned(),
        [before @ .., last] if all.len() <= most => ((*last).to_owned(), before),
        _ => {
            let before = &all[..most - 1];
            (
                format!("{} more", grouped((all.len() - before.len()) as u64)),
                before,
            )
        }
    };
    format!("{} and {last}", before.join(", "))
}

/// Why nothing is written, and what to do of it.
pub fn stopped(root: &Path, stopped: &Stopped) -> String {
    let needers: Vec<&str> = stopped.needed_by.iter().map(|it| it.id.as_str()).collect();
    let mut sources: Vec<&str> = stopped
        .needed_by
        .iter()
        .map(|it| it.source.as_str())
        .collect();
    sources.sort_unstable();
    sources.dedup();
    let need = if needers.len() == 1 { "needs" } else { "need" };
    format!(
        "{} is never made, and {} {need} it: nothing is written. `{}` lets it be made, or take it out of {}",
        stopped.id,
        listed(&needers, MOST_NEEDERS),
        settling(root, stopped),
        listed(&sources, MOST_NEEDERS)
    )
}

pub fn settling(root: &Path, stopped: &Stopped) -> String {
    let variant = stopped.variant.as_deref();
    command(root, &stopped.source, variant, Wanted::OnDemand)
}

/// The command that asks for a first model: one that places others and that none places, as the window
/// offers it, or else the first. None when no script may be.
pub fn asking(root: &Path, plan: &Plan) -> Option<String> {
    let free = plan.left.iter().filter(|it| {
        it.wanted == Wanted::OnDemand && it.variant.is_none() && is_script(Path::new(&it.source))
    });
    let free: Vec<&Left> = free.collect();
    let first = placing(root, plan, &free).or_else(|| free.first().copied())?;
    Some(command(root, &first.source, None, Wanted::Always))
}

/// The first of `free` that places others and that none places. Nothing has run when nothing is asked
/// for: what a script places is read in its text, by the scripts it `require`s, and in theirs.
fn placing<'a>(root: &Path, plan: &Plan, free: &[&'a Left]) -> Option<&'a Left> {
    let folder = Folder::open(root).ok()?;
    let mut sources: Vec<&str> = plan.left.iter().map(|it| it.source.as_str()).collect();
    sources.sort_unstable();
    sources.dedup();
    let mut places: HashMap<&str, BTreeSet<String>> = HashMap::new();
    for source in sources.into_iter().filter(|it| is_script(Path::new(it))) {
        let texts = scripts::texts(&folder, &folder.root().join(source), &[], true);
        let placed = texts.iter().skip(1).filter(|it| is_script(&it.path));
        let placed = placed.filter_map(|it| it.path.strip_prefix(folder.root()).ok());
        let placed = placed.map(|it| it.to_string_lossy().replace('\\', "/"));
        places.insert(source, placed.filter(|it| it != source).collect());
    }
    let is_placed = |source: &str| places.values().any(|placed| placed.contains(source));
    let first = free.iter().find(|it| {
        let places_others = places
            .get(it.source.as_str())
            .is_some_and(|it| !it.is_empty());
        places_others && !is_placed(&it.source)
    });
    first.copied()
}

/// What is said when nothing is asked for.
pub fn nothing_asked(root: &Path, plan: &Plan) -> String {
    match asking(root, plan) {
        Some(command) => {
            format!(
                "no model is asked for: nothing is written. Say it of those that an engine always gets: `{command}`"
            )
        }
        None => "no model is asked for, and no script of the project may be: nothing is written"
            .to_owned(),
    }
}

/// Why what an engine gets is not written.
fn refused(error: &ChoiceError) -> Failure {
    match error {
        ChoiceError::Project(error) => failed(Path::new(project::FILE), error),
        ChoiceError::Variant(file, error) => {
            let kind = match error {
                VariantError::Io(_) | VariantError::Changed => "unwritable",
                _ => "not_understood",
            };
            let file = Some(Path::new(file));
            Failure::of_kind(Code::Unreadable, kind, file, error.to_string())
        }
        ChoiceError::Model { model, what, .. } => Failure::usage_of(Path::new(model), *what),
    }
}

/// The same for a plan, with the command that takes back what is said of a model.
pub fn not_planned(root: &Path, error: &ChoiceError) -> Failure {
    let ChoiceError::Model {
        model,
        variant,
        what,
    } = error
    else {
        return refused(error);
    };
    let command = command(root, model, variant.as_deref(), Wanted::OnDemand);
    let what = format!("{what}. `{command}` takes that back");
    Failure::usage_of(Path::new(model), what)
}
