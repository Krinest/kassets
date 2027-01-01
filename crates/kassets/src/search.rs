//! `ka search`: the models of a folder, by their name and by the folders they are in, then its files.
//! A model is a script, or a file in a folder that has no script. A model that places others is
//! found by them too, after those found by their names: what it places is read from the thumbnails
//! kept by the window, and a model that the window has not read is not found that way.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use kassets_core::Folder;
use kassets_core::made_of::{ModelKind, Placing};
use kassets_core::scripts::is_script;
use kassets_core::search::{Index, Query};
use kassets_core::solids::grouped;
use kassets_render::thumbnails::Cache;
use serde::Serialize;

use crate::apart::{Apart, Exported, Kind};
use crate::output::{self, Code, Failure, shown};
use crate::validate::{self, listable, unseen};

#[derive(Serialize)]
struct Search {
    /// From the folder searched, the best first.
    models: Vec<String>,
    /// The files that are found beside the scripts, in the same way. None in a folder without a script.
    files: Vec<String>,
    /// The files that are found and that a script made.
    exports: Vec<Exported>,
    /// Whether every folder was looked into.
    complete: bool,
    /// What the models found place themselves, by their paths, when it is known.
    places: BTreeMap<String, Vec<Source>>,
    /// What the scripts found say their models are, by their paths, when it is known and said.
    kinds: BTreeMap<String, ModelKind>,
    /// Those found whose scripts say that they are of use alone, when it is known, the best first.
    standalone: Vec<String>,
}

#[derive(Serialize)]
struct Source {
    /// From the folder searched; none for a model that stays in the script that places it.
    path: Option<String>,
    name: String,
    times: u32,
}

pub fn run(words: &[String], folder: Option<&Path>, json: bool) -> Result<Code, Failure> {
    let query = Query::new(&words.join(" "))
        .ok_or_else(|| Failure::usage("there is no letter or digit to look for"))?;
    let folder = listable(folder)?;

    let listed = folder.models_and_scripts();
    let below = |file: &PathBuf| file.strip_prefix(folder.root()).map(Path::to_owned);
    let index = Index::new(listed.files.iter().filter_map(|file| below(file).ok()));
    let apart = Apart::of(&folder, &listed.files);
    let (mut models, mut files, mut exports) = (Vec::new(), Vec::new(), Vec::new());
    let placed = placed(&folder, &listed.files, &apart);
    for file in index.search(&query) {
        let whole = folder.root().join(file);
        match apart.kind(&whole) {
            Kind::Model => models.push(file),
            Kind::File => files.push(file),
            Kind::Export => {
                let script = apart
                    .script_of(&whole)
                    .and_then(|it| below(&it.to_owned()).ok());
                exports.push(Exported {
                    file: file.to_string_lossy().into(),
                    script: script.unwrap_or_default().to_string_lossy().into(),
                });
            }
        }
    }
    models.extend(placing(&placed, &query, &models));
    let places: BTreeMap<String, Vec<Source>> = models
        .iter()
        .filter_map(|model| {
            let sources = placed.get(model).map(|it| &it.placed);
            let sources = sources.filter(|sources| !sources.is_empty())?;
            let sources = sources.iter().map(|it| Source {
                path: it.path.as_ref().map(|path| path.to_string_lossy().into()),
                name: it.name.clone(),
                times: it.times,
            });
            Some((model.to_string_lossy().into(), sources.collect()))
        })
        .collect();
    let kinds: BTreeMap<String, ModelKind> = models
        .iter()
        .filter_map(|model| {
            let kind = placed.get(model)?.kind?;
            Some((model.to_string_lossy().into(), kind))
        })
        .collect();
    let standalone: Vec<String> = models
        .iter()
        .filter(|model| placed.get(*model).is_some_and(|it| it.standalone))
        .map(|model| model.to_string_lossy().into())
        .collect();
    let unseen = unseen(&folder, &listed);
    for what in &unseen {
        output::message_line("warning", None, None, what);
    }
    let misnamed = validate::misnamed(&folder);
    if !misnamed.is_empty() {
        let what = validate::said_of_misnamed(&misnamed);
        output::message_line("warning", None, None, &what);
    }

    if json {
        let search = Search {
            models: models.iter().map(|m| m.to_string_lossy().into()).collect(),
            files: files.iter().map(|m| m.to_string_lossy().into()).collect(),
            exports,
            complete: unseen.is_empty(),
            places,
            kinds,
            standalone,
        };
        return Ok(output::print_document(&search, Code::Done));
    }
    // Not with the paths, which are of what is worked on.
    for Exported { file, script } in &exports {
        let what = format!("an export of {script}");
        output::message_line("note", Some(file), None, &what);
    }
    for (model, sources) in &places {
        let what = format!("places {}", said(sources));
        output::message_line("note", Some(model), None, &what);
    }
    for model in &standalone {
        output::message_line("note", Some(model), None, "of use alone");
    }
    if models.is_empty() && files.is_empty() && exports.is_empty() {
        output::message_line("note", None, None, "no model is found");
        return Ok(Code::Done);
    }
    let terminal = io::stdout().is_terminal();
    let mut lines = Vec::new();
    for model in models.iter().copied().chain(files) {
        let bytes = model.as_os_str().as_encoded_bytes();
        if terminal {
            lines.extend_from_slice(shown(&model.to_string_lossy()).as_bytes());
        } else if bytes.contains(&b'\n') {
            let what = "its name has a line break: it is only listed by --json";
            let name = model.to_string_lossy();
            output::message_line("warning", Some(&name), None, what);
            continue;
        } else {
            // As it is on disk, so that it opens the file it names.
            lines.extend_from_slice(bytes);
        }
        lines.push(b'\n');
    }
    Ok(output::print_bytes(&lines, Code::Done))
}

/// What each script of the folder places, by its path from the folder, for those whose thumbnail is
/// kept and still right.
fn placed<'a>(folder: &Folder, files: &'a [PathBuf], apart: &Apart) -> BTreeMap<&'a Path, Placing> {
    let cache = Cache::folder(
        env::var_os("XDG_CACHE_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    );
    let Some(cache) = cache else {
        return BTreeMap::new();
    };
    // Only read: the limit is never reached.
    let cache = Cache::new(cache, u64::MAX, SystemTime::now);
    let scripts = files.iter().filter(|file| is_script(file));
    let scripts = scripts.filter(|file| apart.kind(file) == Kind::Model);
    scripts
        .filter_map(|file| {
            let inside = file.strip_prefix(folder.root()).ok()?;
            Some((inside, cache.placed(folder, file)?))
        })
        .collect()
}

/// The models that place what is looked for and are not among `found`, the best first.
fn placing<'a>(
    placed: &BTreeMap<&'a Path, Placing>,
    query: &Query,
    found: &[&Path],
) -> Vec<&'a Path> {
    let mut models = Vec::new();
    let mut keys = Vec::new();
    for (model, sources) in placed {
        for source in sources.placed.iter() {
            models.push(*model);
            keys.push(
                source
                    .path
                    .clone()
                    .unwrap_or_else(|| source.name.clone().into()),
            );
        }
    }
    let index = Index::new(keys);
    let mut had: HashSet<&Path> = found.iter().copied().collect();
    let numbers = index.numbers(query).into_iter();
    let placing = numbers.filter_map(|number| models.get(number).copied());
    placing.filter(|model| had.insert(model)).collect()
}

/// As the window says it: `wheel ×4, handle`.
fn said(sources: &[Source]) -> String {
    let each = sources.iter().map(|source| match source.times {
        1 => shown(&source.name),
        times => format!("{} ×{}", shown(&source.name), grouped(times.into())),
    });
    each.collect::<Vec<_>>().join(", ")
}
