//! How things are said in the errors.

pub use kassets_core::declared::{plain, quoted};
use mlua::Value;

use crate::things::{Model, Moving, Paint, Part, Settings, Shape, Stuff};

/// Names longer than this are not compared.
const LONGEST: usize = 64;

/// The one that was most likely meant, when it is near enough.
pub fn nearest<'a>(written: &str, all: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let written: Vec<char> = written.to_lowercase().chars().collect();
    if written.is_empty() || written.len() > LONGEST {
        return None;
    }
    let near = (written.len() / 3).max(1);
    let all = all.into_iter().filter(|name| name.len() <= LONGEST);
    let far = all.map(|name| (steps(&written, &name.to_lowercase()), name));
    far.filter(|(far, _)| *far <= near)
        .min_by_key(|(far, _)| *far)
        .map(|(_, name)| name)
}

/// How many letters have to be added, taken away, changed, or swapped with the next one.
fn steps(from: &[char], to: &str) -> usize {
    let to: Vec<char> = to.chars().collect();
    let mut before = Vec::new();
    let mut last: Vec<usize> = (0..=to.len()).collect();
    for (i, a) in from.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, b) in to.iter().enumerate() {
            let changed = last[j] + usize::from(a != b);
            let mut least = changed.min(last[j + 1] + 1).min(row[j] + 1);
            if i > 0 && j > 0 && *a == to[j - 1] && from[i - 1] == *b {
                least = least.min(before[j - 1] + 1);
            }
            row.push(least);
        }
        before = std::mem::replace(&mut last, row);
    }
    last[to.len()]
}

/// The end of the sentence that says that a name is not known: the one that was meant, or all of
/// them.
pub fn or_which<'a>(written: &str, all: impl IntoIterator<Item = &'a str> + Clone) -> String {
    const SHOWN: usize = 20;
    if let Some(name) = nearest(written, all.clone()) {
        return format!(": {name:?}?");
    }
    let mut names: Vec<_> = all.into_iter().map(quoted).collect();
    if names.is_empty() {
        return ": there is none".to_owned();
    }
    let more = names.len() > SHOWN;
    names.truncate(SHOWN);
    let end = if more { ", …" } else { "" };
    format!(": there are {}{end}", names.join(", "))
}

/// What ends the sentence of a function, an option or a version that this Kassets does not know.
pub const LATER: &str = ": it may be of a later Kassets, `ka update` installs it";

/// The same as `or_which`, but for the name of a function or an option that is near none of them and
/// is known nowhere: a script of a later Kassets, more likely than a mistake. A key that is no name is
/// no later function.
pub fn or_later<'a>(
    written: &str,
    all: impl IntoIterator<Item = &'a str> + Clone,
    is_known: bool,
) -> String {
    match written.is_empty() || is_known || nearest(written, all.clone()).is_some() {
        true => or_which(written, all),
        false => LATER.to_owned(),
    }
}

/// The key of a table, in a sentence.
pub fn key(key: &Value) -> String {
    match key {
        Value::String(text) => quoted(&text.to_string_lossy()),
        Value::Integer(number) => number.to_string(),
        Value::Number(number) => plain(*number),
        other => kind_of(other).to_owned(),
    }
}

/// What a value is.
pub fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Nil => "nothing",
        Value::Boolean(true) => "true",
        Value::Boolean(false) => "false",
        Value::Integer(_) | Value::Number(_) => "a number",
        Value::String(_) => "a text",
        Value::Table(_) => "a list",
        Value::Function(_) => "a function",
        Value::Vector(_) => "a vector",
        Value::UserData(it) if it.is::<Shape>() => "a shape",
        Value::UserData(it) if it.is::<Part>() => "a part",
        Value::UserData(it) if it.is::<Paint>() => "a material",
        Value::UserData(it) if it.is::<Stuff>() => "a matter",
        Value::UserData(it) if it.is::<Model>() => "a model",
        Value::UserData(it) if it.is::<Settings>() => "the settings of a model",
        Value::UserData(it) if it.is::<crate::things::Set>() => "a setting",
        Value::UserData(it) if it.is::<Moving>() => "a movement",
        _ => "something else",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_is_near_is_found_and_no_other() {
        let all = ["width", "height", "back_height", "lean", "arms"];
        for (written, wanted) in [
            ("widht", Some("width")),
            ("with", Some("width")),
            ("Height", Some("height")),
            ("backheight", Some("back_height")),
            ("arm", Some("arms")),
            ("colour", None),
            ("x", None),
            ("", None),
        ] {
            assert_eq!(nearest(written, all), wanted, "{written}");
        }
        assert_eq!(or_which("widht", all), ": \"width\"?");
        assert_eq!(or_which("zzz", ["a", "b"]), ": there are \"a\", \"b\"");
    }
}
