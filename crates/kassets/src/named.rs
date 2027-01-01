//! What a project keeps under a name, as a command is given it: by its name or by its file.

use std::path::Path;

use kassets_core::solids::grouped;
use kassets_core::variants::Variant;
pub use kassets_core::variants::matching;
use kassets_core::{Folder, project};
use serde::Serialize;

/// The ending of the files.
pub const ENDING: &str = ".toml";

/// How many names a message says.
const MOST_NAMED: usize = 8;

/// What was asked for by a name or a file, as a document says it.
#[derive(Serialize)]
pub struct Named {
    pub name: String,
    /// The name of its file, as the option takes it.
    pub file: String,
}

impl From<Variant> for Named {
    fn from(variant: Variant) -> Self {
        Self {
            file: format!("{}{ENDING}", variant.file),
            name: variant.name,
        }
    }
}

/// Whether a path is the one of the file that was given, with or without `.toml`.
pub fn is_file(path: &Path, given: &str) -> bool {
    let stem = given.strip_suffix(ENDING).unwrap_or(given);
    let name = path.file_name().and_then(|name| name.to_str());
    name.and_then(|name| name.strip_suffix(ENDING)) == Some(stem)
}

/// Some of the names, and how many more there are.
pub fn some_of<'a>(names: impl ExactSizeIterator<Item = &'a str>) -> String {
    let more = names.len().saturating_sub(MOST_NAMED);
    let names: Vec<_> = names
        .take(MOST_NAMED)
        .map(|name| format!("`{name}`"))
        .collect();
    let mut some = names.join(", ");
    if more > 0 {
        some.push_str(&format!(" and {} more", grouped(more as u64)));
    }
    some
}

/// A file as it is typed in a shell, from its name without `.toml`.
pub fn word(file: &str) -> String {
    typed(&format!("{file}{ENDING}"))
}

/// Whether a command that is given nothing else than what is in `folder` finds the project of this root.
pub fn leads_to(folder: &Path, root: &Path) -> bool {
    Folder::open(folder).is_ok_and(|folder| project::root_of(&folder) == root)
}

/// A command that says what the project of this root keeps, as it is typed from the current folder.
pub fn listing(command: &str, root: &Path) -> String {
    match leads_to(Path::new("."), root) {
        true => format!("`ka {command}`"),
        false => format!("`ka {command} --folder {}`", typed_path(root)),
    }
}

/// What gives these pieces of a script back to it, as it is typed in a shell. `folder` is the one to give it.
pub fn giving_back(script: &Path, folder: Option<&Path>, pieces: &[String]) -> String {
    let script = typed_path(script);
    let folder = folder.map(|it| format!(" --folder {}", typed_path(it)));
    let folder = folder.unwrap_or_default();
    // What begins with a dash would be taken for an option.
    let is_dashed = pieces.iter().any(|it| it.starts_with('-'));
    let pieces: Vec<String> = pieces.iter().map(|it| typed(it)).collect();
    let pieces = pieces.join(" ");
    match is_dashed {
        true => format!("ka place {script} --as-script{folder} -- {pieces}"),
        false => format!("ka place {script} {pieces} --as-script{folder}"),
    }
}

/// A path as it is typed in a shell: one that begins with a dash is not taken for an option.
pub fn typed_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    match text.starts_with('-') {
        true => typed(&format!("./{text}")),
        false => typed(&text),
    }
}

/// A text as it is typed in a shell.
pub fn typed(text: &str) -> String {
    let is_plain = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '/');
    if text.chars().all(is_plain) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}
