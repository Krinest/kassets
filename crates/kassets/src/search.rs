//! `ka search`: the models of a folder, by their name and by the folders they are in.

use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use kassets_core::Folder;
use kassets_core::search::{Index, Query};
use serde::Serialize;

use crate::output::{self, Code, Failure, shown};
use crate::validate::unseen;

#[derive(Serialize)]
struct Search {
    /// From the folder searched, the best first.
    models: Vec<String>,
    /// Whether every folder was looked into.
    complete: bool,
}

pub fn run(words: &[String], folder: Option<&Path>, json: bool) -> Result<Code, Failure> {
    let query = Query::new(&words.join(" "))
        .ok_or_else(|| Failure::usage("there is no letter or digit to look for"))?;
    let path = folder.unwrap_or(Path::new("."));
    let unreadable = |error: io::Error| Failure::unreadable(path, error.to_string());
    let folder = Folder::open(path).map_err(unreadable)?;
    // What cannot be listed would pass for an empty folder.
    fs::read_dir(path).map_err(unreadable)?;

    let listed = folder.models();
    let below = |file: &PathBuf| file.strip_prefix(folder.root()).map(Path::to_owned);
    let index = Index::new(listed.files.iter().filter_map(|file| below(file).ok()));
    let found = index.search(&query);
    let unseen = unseen(&folder, &listed);
    for what in &unseen {
        output::message_line("warning", None, None, what);
    }

    if json {
        let search = Search {
            models: found.iter().map(|m| m.to_string_lossy().into()).collect(),
            complete: unseen.is_empty(),
        };
        return Ok(output::print_document(&search, Code::Done));
    }
    if found.is_empty() {
        output::message_line("note", None, None, "no model is found");
        return Ok(Code::Done);
    }
    let terminal = io::stdout().is_terminal();
    let mut lines = Vec::new();
    for model in found {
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
