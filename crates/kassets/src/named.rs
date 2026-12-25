//! What a project keeps under a name, as a command is given it: by its name or by its file.

use std::path::Path;

use kassets_core::variants::Variant;
use kassets_core::views::name_of;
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

/// Those that are meant, `of` giving the file of each, without `.toml`, and its name. What ends with
/// `.toml` and is a file is that one; otherwise a name and a file both count.
pub fn matching<'a, T>(all: &'a [T], given: &str, of: fn(&T) -> (&str, &str)) -> Vec<&'a T> {
    if let Some(stem) = given.strip_suffix(ENDING) {
        let found: Vec<&T> = all.iter().filter(|it| of(it).0 == stem).collect();
        if !found.is_empty() {
            return found;
        }
    }
    let kept = name_of(given);
    let is_it = |it: &&T| {
        let (file, name) = of(it);
        file == given || kept.as_deref() == Some(name)
    };
    all.iter().filter(is_it).collect()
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
