//! `ka limits`: what the models of a project may be. `ka validate` judges by it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::{Args, Subcommand};
use kassets_core::categories;
use kassets_core::limits::{Allowed, Kind, Line, ProjectLimits, Style};
use kassets_core::project::{self, Done};
use kassets_core::sizes::in_metres;
use serde::Serialize;
use serde_json::Value;

use crate::categories::{action, by_folder, failed};
use crate::inspect::table;
use crate::output::{self, Code, Failure, shown};
use crate::validate::listable;

#[derive(Args)]
pub struct Options {
    /// A folder of the project [default: the current one]
    #[arg(long, global = true)]
    folder: Option<PathBuf>,
    #[command(subcommand)]
    change: Option<Change>,
}

#[derive(Subcommand)]
enum Change {
    /// Set a limit of the project, or of one of its categories
    Set {
        /// triangles, unique_triangles, parts, materials, textures, texture_size, density,
        /// sign_texels, stretch, stretch_share, memory_mb, width, depth, height, apart or names
        #[arg(value_name = "LIMIT", value_parser = kind)]
        limit: Kind,
        /// The most there may be, such as 20000. For a side, the smallest and the largest length,
        /// such as 40cm 1.4m. For the density, the fewest and the most pixels by metre, such as 400
        /// 1200. For the smaller side of a sign, the fewest texels, such as 32. For the stretch, how
        /// many times, such as 2, and for its share a percent, such as 10.
        /// For how far a piece may be from all the others, a length, such as 2mm. For the names,
        /// snake_case, kebab-case, PascalCase or camelCase
        #[arg(required = true, num_args = 1..=2, value_name = "VALUE", allow_negative_numbers = true)]
        value: Vec<String>,
        /// For the models of this category only
        #[arg(long)]
        category: Option<String>,
    },
    /// Take back limits of the project, or of one of its categories
    Unset {
        #[arg(required = true, value_name = "LIMIT", value_parser = kind)]
        limits: Vec<Kind>,
        /// Those of this category
        #[arg(long)]
        category: Option<String>,
    },
}

fn kind(name: &str) -> Result<Kind, String> {
    Kind::named(name).ok_or_else(|| {
        let all = Kind::ALL.map(Kind::name).join(", ");
        format!("the limits are {all}")
    })
}

fn allowed(kind: Kind, value: &[String]) -> Result<Allowed, Failure> {
    let is_side = matches!(kind, Kind::Width | Kind::Depth | Kind::Height);
    let said = match value {
        [from, to] if is_side => {
            let ends = in_metres(from, None).zip(in_metres(to, None));
            ends.map(|(from, to)| Allowed::Between(from, to))
        }
        [from, to] if kind == Kind::Density => {
            let end = |end: &str| end.trim().parse::<f64>().ok();
            let ends = end(from).zip(end(to));
            ends.map(|(from, to)| Allowed::Between(from, to))
        }
        [name] if kind == Kind::Names => Style::named(name).map(Allowed::Named),
        [most] if kind == Kind::Apart => in_metres(most, None).map(Allowed::Most),
        [most] => most.trim().parse().ok().map(Allowed::Most),
        _ => None,
    };
    kind.takes(said).map_err(|what| {
        let such_as = match kind {
            Kind::Density => ": 400 1200",
            Kind::Apart => ": 2mm",
            _ if is_side => ": 40cm 1.4m",
            _ => "",
        };
        Failure::usage(format!("`{}` is {what}{such_as}", kind.name()))
    })
}

#[derive(Serialize)]
struct Listed {
    name: &'static str,
    category: Option<String>,
    /// As it is written.
    value: Value,
    line: usize,
}

#[derive(Serialize)]
struct Listing {
    /// `kassets.toml`, by the folder given, or its whole path when it is not in that folder.
    file: String,
    /// Those of the project, then those of each category.
    limits: Vec<Listed>,
}

#[derive(Serialize)]
struct Changed {
    /// `written`, `removed` or `unchanged`.
    action: &'static str,
    /// The limits given that are other ones, or are gone.
    changed: Vec<&'static str>,
    #[serde(flatten)]
    listing: Listing,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let (category, changes) = match &options.change {
        None => (None, BTreeMap::new()),
        Some(Change::Set {
            limit,
            value,
            category,
        }) => {
            let allowed = allowed(*limit, value)?;
            (category.as_deref(), [(*limit, Some(allowed))].into())
        }
        Some(Change::Unset { limits, category }) => {
            let changes = limits.iter().map(|limit| (*limit, None));
            (category.as_deref(), changes.collect())
        }
    };
    if category.is_some_and(|name| categories::key(name).is_none()) {
        return Err(Failure::usage("a category needs a name"));
    }
    let folder = listable(options.folder.as_deref())?;
    let file = project::file_of(&folder);
    let file = by_folder(file, &folder, options.folder.as_deref());
    let before = project::limits(&folder).map_err(|error| failed(&file, &error))?;
    let listing = |limits: &ProjectLimits| Listing {
        file: file.to_string_lossy().into_owned(),
        limits: limits.iter().map(listed).collect(),
    };

    if options.change.is_none() {
        if json {
            return Ok(output::print_document(&listing(&before), Code::Done));
        }
        return Ok(output::print(&text(&before), Code::Done));
    }
    let kept = project::limit(&folder, category, &changes);
    let (after, done) = kept.map_err(|error| failed(&file, &error))?;
    if json {
        let own = |limits: &ProjectLimits, kind: Kind| {
            let line = limits.get(kind, category);
            line.map(|line| line.allowed)
        };
        let kinds = changes.into_keys();
        let changed = kinds.filter(|kind| own(&before, *kind) != own(&after, *kind));
        let body = Changed {
            action: action(done),
            changed: changed.map(Kind::name).collect(),
            listing: listing(&after),
        };
        return Ok(output::print_document(&body, Code::Done));
    }
    let lines = changes.keys().map(|kind| now(*kind, category, &after));
    let lines: String = lines.collect();
    let file = shown(&file.to_string_lossy());
    let said = match done {
        Done::Unchanged => "nothing to change\n".to_owned(),
        Done::Written => format!("{lines}written: {file}\n"),
        Done::Removed => format!("{lines}removed: {file}, no limit is left\n"),
    };
    Ok(output::print(&said, Code::Done))
}

fn listed(line: &Line) -> Listed {
    Listed {
        name: line.kind.name(),
        category: line.category.clone(),
        value: line.value(),
        line: line.number,
    }
}

fn text(limits: &ProjectLimits) -> String {
    let rows = limits.iter().map(|line| {
        let words = line.words() + &shown(&line.whose());
        vec![line.kind.name().to_owned(), words]
    });
    let rows = table(rows.collect());
    if rows.is_empty() {
        return "no limit is set\n".to_owned();
    }
    let rows = rows.iter().map(|row| format!("{}\n", row.trim_start()));
    rows.collect()
}

/// What counts for a limit once it was changed: the one of the project, for a category without its own.
fn now(kind: Kind, category: Option<&str>, limits: &ProjectLimits) -> String {
    let own = limits.get(kind, category);
    let said = match own.or_else(|| limits.get(kind, None)) {
        Some(line) if own.is_none() => format!("{}, by the project", line.words()),
        Some(line) => line.words() + &shown(&line.whose()),
        None => "no limit".to_owned(),
    };
    format!("{}: {said}\n", kind.name())
}
