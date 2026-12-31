//! The line by which a script asks for the places that a hand gave, `placed = "./yard.placed.toml"`,
//! written in its text. Only the text is read: a run says whether the line does what it is there for.

use std::ffi::OsStr;
use std::path::Path;

use super::{Words, depth_after, quoted, words_of};

/// How the line begins.
const PLACED: &str = "placed";

/// The same text, that asks for these places. None where it is not sure: the script does not write one
/// table in one `ka.model({ … })`, or that table may ask for some already.
pub fn asking(text: &str, places: &str) -> Option<String> {
    let all = words_of(text);
    let word = |at: usize| {
        all.get(at)
            .map_or(&b""[..], |at| &text.as_bytes()[at.clone()])
    };
    let is_call = |at: &usize| {
        let at = *at;
        let is_own = at == 0 || !matches!(word(at - 1), b"." | b":");
        is_own && word(at) == b"ka" && word(at + 1) == b"." && word(at + 2) == b"model"
    };
    let mut calls = (0..all.len()).filter(is_call);
    let (first, other) = (calls.next()?, calls.next());
    if other.is_some() || word(first + 3) != b"(" || word(first + 4) != b"{" {
        return None;
    }
    let open = first + 4;
    let mut deep = 0_usize;
    let mut close = None;
    for at in open..all.len() {
        deep = depth_after(deep, word(at));
        if deep == 0 {
            close = Some(at);
            break;
        }
        // `placed = …` and `["placed"] = …`. What is in a function may look like it: it is then not sure.
        let is_key = word(at + 1) == b"=" && matches!(word(at - 1), b"{" | b"," | b";");
        let is_named = deep == 1 && is_key && word(at) == PLACED.as_bytes();
        let is_quoted = deep == 2 && quoted(word(at)) == Some(PLACED);
        if is_named || is_quoted {
            return None;
        }
    }
    let close = close?;
    // What is given is the table, and not what is made of it.
    if word(close) != b"}" || word(close + 1) != b")" {
        return None;
    }

    let is_version = word(open + 1) == b"version" && word(open + 2) == b"=";
    let is_version = is_version && matches!(word(open + 4), b"," | b";");
    let after = all[if is_version { open + 4 } else { open }].end;
    let line = format!("{PLACED} = {places:?},");
    let rest = &text[after..];
    let end = rest.find('\n').unwrap_or(rest.len());
    let left = rest[..end].trim();
    let is_comment = left.starts_with("--") && !left.starts_with("--[");
    let (at, line) = if end < rest.len() && (left.is_empty() || is_comment) {
        // On a line of its own, as far in as what comes first in the table.
        let first = all[open + 1].start;
        let start = text[..first].rfind('\n').map_or(0, |end| end + 1);
        let before = &text[start..first];
        let inside = if before.trim().is_empty() { before } else { "" };
        (after + end + 1, format!("{inside}{line}\n"))
    } else {
        (after, format!(" {line}"))
    };
    Some(format!("{}{line}{}", &text[..at], &text[at..]))
}

/// Whether a script has a plain text that leads to a file of this name. What a comment says is none.
pub fn names(text: &str, file: &str) -> bool {
    let mut plain = Words(text.as_bytes()).filter_map(quoted);
    plain.any(|written| Path::new(written).file_name() == Some(OsStr::new(file)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: &str = "./yard.placed.toml";

    #[test]
    fn the_line_comes_after_the_version() {
        for (text, expected) in [
            (
                "return ka.model({\n\tversion = 1, -- of ka\n\tmake = f,\n})\n",
                "return ka.model({\n\tversion = 1, -- of ka\n\tplaced = \"./yard.placed.toml\",\n\tmake = f,\n})\n",
            ),
            (
                "return ka.model({\n  make = f,\n  version = 1,\n})\n",
                "return ka.model({\n  placed = \"./yard.placed.toml\",\n  make = f,\n  version = 1,\n})\n",
            ),
            (
                "return ka.model({ version = 1, make = f })",
                "return ka.model({ version = 1, placed = \"./yard.placed.toml\", make = f })",
            ),
            (
                "return ka.model({ make = f })",
                "return ka.model({ placed = \"./yard.placed.toml\", make = f })",
            ),
            // A comment of several lines is not cut.
            (
                "return ka.model({ version = 1, --[[ a\nb ]] make = f })",
                "return ka.model({ version = 1, placed = \"./yard.placed.toml\", --[[ a\nb ]] make = f })",
            ),
        ] {
            assert_eq!(asking(text, PLACES).as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn a_name_in_a_comment_is_no_line() {
        let is_named = |text: &str| names(text, "yard.placed.toml");
        assert!(is_named(
            "return ka.model({ placed = \"./yard.placed.toml\" })"
        ));
        assert!(is_named("local places = 'yard.placed.toml'"));
        for text in [
            "-- placed = \"./yard.placed.toml\",\nreturn ka.model({})",
            "--[[ placed = './yard.placed.toml' ]] return ka.model({})",
            "return ka.model({ placed = './back_yard.placed.toml' })",
        ] {
            assert!(!is_named(text), "{text}");
        }
    }

    #[test]
    fn what_is_not_sure_is_left() {
        for text in [
            "return require('./other.kasset')",
            "return ka.model(said)",
            "return ka.model(with({ version = 1 }))",
            "return ka.model({ version = 1 }, 2)",
            "local a = ka.model({ version = 1 })\nreturn ka.model({ version = 1 })",
            "return ka.model({ version = 1, placed = PLACES })",
            "return ka.model({ [\"placed\"] = PLACES })",
            "return my.ka.model({ version = 1 })",
            "-- ka.model({ version = 1 })",
            "return ka.model({ version = 1",
            "return ka.model({",
            "",
        ] {
            assert_eq!(asking(text, PLACES), None, "{text}");
        }
    }
}
