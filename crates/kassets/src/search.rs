//! `ka search`: the models of a folder, by their name and by the folders they are in, then its files.
//! A model is a script, or a file in a folder that has no script.

use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use kassets_core::scripts::is_script;
use kassets_core::search::{Index, Query};
use serde::Serialize;

use crate::output::{self, Code, Failure, shown};
use crate::validate::{listable, unseen};

#[derive(Serialize)]
struct Search {
    /// From the folder searched, the best first.
    models: Vec<String>,
    /// The files that are found beside the scripts, in the same way. None in a folder without a script.
    files: Vec<String>,
    /// Whether every folder was looked into.
    complete: bool,
}

pub fn run(words: &[String], folder: Option<&Path>, json: bool) -> Result<Code, Failure> {
    let query = Query::new(&words.join(" "))
        .ok_or_else(|| Failure::usage("there is no letter or digit to look for"))?;
    let folder = listable(folder)?;

    let listed = folder.models_and_scripts();
    let below = |file: &PathBuf| file.strip_prefix(folder.root()).map(Path::to_owned);
    let index = Index::new(listed.files.iter().filter_map(|file| below(file).ok()));
    let has_script = listed.files.iter().any(|file| is_script(file));
    let found = index.search(&query).into_iter();
    let (models, files): (Vec<_>, Vec<_>) = found.partition(|file| !has_script || is_script(file));
    let unseen = unseen(&folder, &listed);
    for what in &unseen {
        output::message_line("warning", None, None, what);
    }

    if json {
        let search = Search {
            models: models.iter().map(|m| m.to_string_lossy().into()).collect(),
            files: files.iter().map(|m| m.to_string_lossy().into()).collect(),
            complete: unseen.is_empty(),
        };
        return Ok(output::print_document(&search, Code::Done));
    }
    if models.is_empty() && files.is_empty() {
        output::message_line("note", None, None, "no model is found");
        return Ok(Code::Done);
    }
    let terminal = io::stdout().is_terminal();
    let mut lines = Vec::new();
    for model in models.into_iter().chain(files) {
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
