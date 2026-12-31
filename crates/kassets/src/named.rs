//! What a project keeps under a name, as a command is given it: by its name or by its file.

use std::path::Path;

use kassets_core::variants::Variant;
pub use kassets_core::variants::matching;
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
        some.push_str(&format!(" and {more} more"));
    }
    some
}

/// A file as it is typed in a shell, from its name without `.toml`.
pub fn word(file: &str) -> String {
    typed(&format!("{file}{ENDING}"))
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
