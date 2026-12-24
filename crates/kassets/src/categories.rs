//! `ka categories`: the categories of the models of a folder, and the changes made to them.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use kassets_core::Folder;
use kassets_core::categories::{self, Categories, Refusal};
use kassets_core::project::{self, Done, ProjectError};
use serde::Serialize;

use crate::output::{self, Code, Failure, shown};
use crate::validate::{listable, unseen};

#[derive(Args)]
pub struct Options {
    /// The folder of the models [default: the current one]
    #[arg(long, global = true)]
    folder: Option<PathBuf>,
    #[command(subcommand)]
    change: Option<Change>,
}

#[derive(Subcommand)]
enum Change {
    /// Put models in a category, a new one if there is none of that name. No file is moved
    Move {
        /// The models, as files
        #[arg(required = true)]
        models: Vec<PathBuf>,
        /// The category they go to
        #[arg(long, value_name = "CATEGORY")]
        to: String,
    },
    /// Rename a category. A name already taken merges the two
    Rename {
        category: String,
        #[arg(value_name = "NEW NAME")]
        name: String,
    },
    /// Go back to what the folders say, for one category or for all
    Reset {
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        category: Option<String>,
        /// Take back every change
        #[arg(long)]
        all: bool,
    },
}

#[derive(Serialize)]
struct Listing {
    /// By name.
    categories: Vec<Listed>,
    /// Whether every folder was looked into.
    complete: bool,
}

#[derive(Serialize)]
struct Listed {
    name: String,
    /// From the folder, by path.
    models: Vec<String>,
}

#[derive(Serialize)]
struct Changed {
    /// `written`, `removed` or `unchanged`.
    action: &'static str,
    /// `kassets.toml`, by the folder given, or its whole path when it is above that folder.
    file: String,
    /// The models whose category is another, or has another name.
    changed: Vec<String>,
    #[serde(flatten)]
    listing: Listing,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let path = options.folder.as_deref().unwrap_or(Path::new("."));
    let folder = listable(path)?;
    let file = by_folder(
        project::file_of(&folder),
        &folder,
        options.folder.as_deref(),
    );

    let listed = folder.models();
    let below = listed
        .files
        .iter()
        .filter_map(|model| model.strip_prefix(folder.root()).ok());
    let models: Vec<PathBuf> = below.map(Path::to_owned).collect();
    let rules = project::read(&folder).map_err(|error| failed(&file, &error))?;
    let before = Categories::new(folder.root(), models.clone(), rules);

    let out = Out {
        models: &models,
        unseen: unseen(&folder, &listed),
        json,
    };
    let Some(change) = &options.change else {
        return Ok(out.list(&before));
    };
    let steps = change.of(&before, &folder, &models)?;
    let kept = project::keep(&folder, &steps).map_err(|error| failed(&file, &error))?;
    let after = before.with(kept.rules);
    Ok(out.changed(change, &before, &after, &file, kept.done))
}

/// How a file of the project is said: by the folder given, or by its whole path when it is not in it.
pub(crate) fn by_folder(file: PathBuf, folder: &Folder, given: Option<&Path>) -> PathBuf {
    match (file.strip_prefix(folder.root()), given) {
        (Ok(name), Some(folder)) => folder.join(name),
        (Ok(name), None) => name.to_owned(),
        (Err(_), _) => file,
    }
}

impl Change {
    fn of(
        &self,
        categories: &Categories,
        folder: &Folder,
        models: &[PathBuf],
    ) -> Result<categories::Change, Failure> {
        let change = match self {
            Self::Move { models: given, to } => {
                let ranks = models.iter().enumerate();
                let ranks: HashMap<_, _> = ranks.map(|(rank, m)| (m.as_path(), rank)).collect();
                let given = given.iter().map(|model| rank_of(model, folder, &ranks));
                categories.move_to(&given.collect::<Result<Vec<_>, _>>()?, to)
            }
            Self::Rename { category, name } => categories.rename(category, name),
            Self::Reset {
                category: Some(category),
                ..
            } => categories.reset(category),
            Self::Reset { category: None, .. } => Ok(categories.reset_all()),
        };
        change.map_err(|refusal: Refusal| Failure::usage(refusal.to_string()))
    }

    /// What was done, `count` being the models it concerns.
    fn said(&self, before: &Categories, after: &Categories, count: usize) -> String {
        let count = match count {
            1 => "1 model".to_owned(),
            count => format!("{count} models"),
        };
        let name = |categories: &Categories, given: &str| {
            let there = categories.named(given).map(|c| c.name.clone());
            shown(&there.unwrap_or_else(|| given.to_owned()))
        };
        match self {
            Self::Move { to, .. } => format!("now in {}: {count}", name(after, to)),
            Self::Rename {
                category,
                name: new,
            } => {
                let was = before.named(category).map(|c| &c.name);
                let taken = before.named(new).map(|c| &c.name);
                let verb = if taken.is_some() && taken != was {
                    "is now in"
                } else {
                    "is now"
                };
                let (was, is) = (name(before, category), name(after, new));
                format!("{was} {verb} {is}: {count}")
            }
            Self::Reset { .. } => format!("as the folders: {count}"),
        }
    }
}

/// The rank of a model given as a file.
fn rank_of(given: &Path, folder: &Folder, ranks: &HashMap<&Path, usize>) -> Result<usize, Failure> {
    let unreadable = |error: io::Error| Failure::unreadable(given, error.to_string());
    let not_one = || Failure::usage_of(given, "it is not one of the models of the folder");
    let name = given.file_name().ok_or_else(not_one)?;
    let beside = given.parent().filter(|p| !p.as_os_str().is_empty());
    // A model that is a link is listed where the link is.
    let path = fs::canonicalize(beside.unwrap_or(Path::new("."))).map_err(unreadable)?;
    let path = path.join(name);
    path.symlink_metadata().map_err(unreadable)?;
    let inside = path.strip_prefix(folder.root()).map_err(|_| not_one())?;
    ranks.get(inside).copied().ok_or_else(not_one)
}

pub(crate) fn failed(file: &Path, error: &ProjectError) -> Failure {
    let kind = match error {
        ProjectError::Unreadable(_) => "unreadable",
        ProjectError::NotUnderstood(_) => "not_understood",
        ProjectError::Unwritable(_) | ProjectError::Busy => "unwritable",
    };
    Failure::of_kind(Code::Unreadable, kind, Some(file), error.to_string())
}

/// The word of `action`, which never changes.
pub(crate) fn action(done: Done) -> &'static str {
    match done {
        Done::Written => "written",
        Done::Removed => "removed",
        Done::Unchanged => "unchanged",
    }
}

/// What the command says.
struct Out<'a> {
    models: &'a [PathBuf],
    /// What was not looked into.
    unseen: Vec<String>,
    json: bool,
}

impl Out<'_> {
    fn name(&self, model: usize) -> String {
        let steps = self.models[model].iter();
        let steps: Vec<_> = steps.map(|step| step.to_string_lossy()).collect();
        steps.join("/")
    }

    fn listing(&self, categories: &Categories) -> Listing {
        let listed = categories.list().iter().map(|category| Listed {
            name: category.name.clone(),
            models: category.models.iter().map(|m| self.name(*m)).collect(),
        });
        Listing {
            categories: listed.collect(),
            complete: self.unseen.is_empty(),
        }
    }

    fn warn(&self) {
        for what in &self.unseen {
            output::message_line("warning", None, None, what);
        }
    }

    fn list(&self, categories: &Categories) -> Code {
        self.warn();
        if self.json {
            return output::print_document(&self.listing(categories), Code::Done);
        }
        let list = categories.list();
        if list.is_empty() {
            return output::print("no model in the folder\n", Code::Done);
        }
        let most = list.iter().map(|c| c.models.len()).max().unwrap_or(0);
        let width = most.to_string().len();
        let rows = list
            .iter()
            .map(|c| format!("{:>width$}  {}\n", c.models.len(), shown(&c.name)));
        output::print(&rows.collect::<String>(), Code::Done)
    }

    fn changed(
        &self,
        change: &Change,
        before: &Categories,
        after: &Categories,
        file: &Path,
        done: Done,
    ) -> Code {
        self.warn();
        let other = |model: &usize| before.of(*model).name != after.of(*model).name;
        let changed: Vec<usize> = (0..self.models.len()).filter(other).collect();
        let file = file.to_string_lossy().into_owned();
        if self.json {
            let body = Changed {
                action: action(done),
                file,
                changed: changed.iter().map(|model| self.name(*model)).collect(),
                listing: self.listing(after),
            };
            return output::print_document(&body, Code::Done);
        }
        let file = shown(&file);
        let text = match done {
            Done::Unchanged => "nothing to change\n".to_owned(),
            Done::Written => {
                let said = change.said(before, after, changed.len());
                format!("{said}\nwritten: {file}\n")
            }
            Done::Removed => {
                let said = change.said(before, after, changed.len());
                format!("{said}\nremoved: {file}, no change is left\n")
            }
        };
        output::print(&text, Code::Done)
    }
}
