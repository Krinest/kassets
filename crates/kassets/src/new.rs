//! `ka new`: a script to start from, written over nothing.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf, is_separator};

use clap::Args;
use kassets_core::Folder;
use kassets_core::scripts::{is_script, write_new};
use kassets_script::api::START;
use serde::Serialize;

use crate::named::typed;
use crate::output::{self, Code, Failure, shown};
use crate::trust;

#[derive(Args)]
pub struct Options {
    /// The script to write. `.luau` is added to a name without an ending
    file: PathBuf,
}

#[derive(Serialize)]
struct Report {
    /// As it was given, with its ending.
    file: String,
    /// The root of its project, a whole path.
    project: Option<String>,
    /// Whether the commands on a folder run the scripts of that project.
    trusted: bool,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let path = script_at(&options.file)?;
    // `path` passed `script_at`: it is UTF-8.
    let file = path.to_string_lossy().into_owned();
    let folder = match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    write_new(&path, START.as_bytes()).map_err(|error| refused(&path, folder, &error))?;

    // The script is written: what cannot be known of its project is left unsaid.
    let project = Folder::open(folder).ok().map(|folder| {
        let project = trust::of_folder(&folder, false);
        match project {
            Ok(trusted) => (trusted.root().to_owned(), None),
            Err(not) => (not.root.clone(), Some(not)),
        }
    });
    if json {
        let trusted = matches!(&project, Some((_, None)));
        let root = project.map(|(root, _)| root.display().to_string());
        let report = Report {
            file,
            project: root,
            trusted,
        };
        return Ok(output::print_document(&report, Code::Done));
    }
    // A name that begins as an option would be taken for one.
    let written = if file.starts_with('-') {
        format!("./{file}")
    } else {
        file.clone()
    };
    let mut lines = format!(
        "{}: written. See it: ka render {}\n",
        shown(&file),
        shown(&typed(&written))
    );
    if let Some((_, Some(not))) = &project
        && let Some(line) = not.line_for_a_new_script()
    {
        lines.push_str(&shown(&line));
        lines.push('\n');
    }
    Ok(output::print(&lines, Code::Done))
}

/// The path of the script that is meant, or why it is a wrong command.
fn script_at(given: &Path) -> Result<PathBuf, Failure> {
    let wrong = |what: &str| Err(Failure::usage_of(given, what));
    let Some(text) = given.to_str() else {
        return wrong(
            "the name is not UTF-8: an export could not say which script it was made from",
        );
    };
    // `seats/` would otherwise be read as `seats`.
    let name = given.file_name().and_then(OsStr::to_str);
    let Some(name) = name.filter(|name| text.ends_with(name)) else {
        return wrong("this is no name of a file: `ka new chair.luau`");
    };
    if name.starts_with('.') {
        return wrong("a name that begins with a dot is hidden: Kassets passes over it");
    }
    if name.contains(char::is_control) {
        return wrong("the name holds a control character");
    }
    // A script asks for another one by a path, where `\` parts folders.
    if name.contains('\\') && !is_separator('\\') {
        return wrong("the name holds a \\, which parts folders where a script names a file");
    }
    if given.extension().is_none() {
        return Ok(given.with_extension("luau"));
    }
    if !is_script(given) {
        let right = given.with_extension("luau");
        let right = typed(&right.to_string_lossy());
        return wrong(&format!("a script ends in .luau: `ka new {right}`"));
    }
    Ok(given.to_owned())
}

fn refused(path: &Path, folder: &Path, error: &io::Error) -> Failure {
    if error.kind() == io::ErrorKind::AlreadyExists {
        let what = "it is there already: it is left as it is. Give another name";
        return Failure::usage_of(path, what);
    }
    let what = if folder.is_dir() {
        error.to_string()
    } else {
        format!("there is no folder \"{}\": make it first", folder.display())
    };
    Failure::of_kind(Code::Unreadable, "unwritable", Some(path), what)
}
