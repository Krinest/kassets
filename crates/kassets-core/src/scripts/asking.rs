//! The line by which a script asks for the places that a hand gave, `placed = "./yard.placed.toml"`,
//! written in its text. Only the text is read: a run says whether the line does what it is there for.

use std::ffi::OsStr;
use std::ops::Range;
use std::path::{Path, PathBuf};

use super::{MOST_BYTES, Words, depth_after, is_script, quoted, words_of};
use crate::by_hand::{ENDING, is_by_hand};
use crate::report::{Finding, FindingKind};
use crate::{Folder, project};

/// How the line begins.
const PLACED: &str = "placed";

/// The same text, that asks for these places. None where it is not sure: the script does not write one
/// table in one `ka.model({ … })`, or that table may ask for some already.
pub fn asking(text: &str, places: &str) -> Option<String> {
    let all = words_of(text);
    let word = |at: usize| word_at(text, &all, at);
    let calls = calls(text, &all);
    let &[first] = &calls[..] else {
        return None;
    };
    if word(first + 3) != b"(" || word(first + 4) != b"{" {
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

fn word_at<'a>(text: &'a str, all: &[Range<usize>], at: usize) -> &'a [u8] {
    all.get(at)
        .map_or(&b""[..], |at| &text.as_bytes()[at.clone()])
}

/// Where a script writes `ka.model`, among its words.
fn calls(text: &str, all: &[Range<usize>]) -> Vec<usize> {
    let word = |at: usize| word_at(text, all, at);
    let is_call = |at: &usize| {
        let at = *at;
        let is_own = at == 0 || !matches!(word(at - 1), b"." | b":");
        is_own && word(at) == b"ka" && word(at + 1) == b"." && word(at + 2) == b"model"
    };
    (0..all.len()).filter(is_call).collect()
}

/// Which `ka.model` of a script asks for its places, for whoever writes the line: the one that it gives back,
/// when it writes several.
pub fn its_model(text: &str) -> String {
    let all = words_of(text);
    let calls = calls(text, &all);
    if calls.len() < 2 {
        return "its ka.model".to_owned();
    }
    let is_given = |at: &&usize| **at > 0 && word_at(text, &all, **at - 1) == b"return";
    let given = calls.iter().rev().find(is_given);
    match given {
        Some(at) => {
            let line = text[..all[*at].start].matches('\n').count() + 1;
            format!("the ka.model that it gives back, line {line}")
        }
        None => "the ka.model that it gives back".to_owned(),
    }
}

/// Whether a script has a plain text that leads to a file of this name. What a comment says is none.
pub fn names(text: &str, file: &str) -> bool {
    let mut plain = plain_texts(text);
    plain.any(|written| Path::new(written).file_name() == Some(OsStr::new(file)))
}

fn plain_texts(text: &str) -> impl Iterator<Item = &str> {
    Words(text.as_bytes()).filter_map(quoted)
}

/// Says that the places of a script that asks for none are beside it, under its name, with the line to write: Git
/// may have brought back the script without them. None when they are not there, or when a script of the project
/// has a plain text that leads to them. No script runs for it. `script` may be a link.
pub fn not_asked(folder: &Folder, script: &Path) -> Option<Finding> {
    let script = folder.locate(script).ok()?;
    let own = script.with_extension(&ENDING[1..]);
    let real = folder.locate(&own).ok()?;
    // The project may be above the folder that is opened.
    let project = project::open(folder).ok()?;
    let is_asked_by = |file: &PathBuf| {
        let text = project.read(file, MOST_BYTES).ok();
        let text = text.and_then(|bytes| String::from_utf8(bytes).ok());
        let from = file.parent();
        text.zip(from).is_some_and(|(text, from)| {
            let mut places = plain_texts(&text).filter(|it| is_by_hand(Path::new(it)));
            places.any(|written| project.find(from, written).is_ok_and(|it| it == real))
        })
    };
    let files = project.models_and_scripts().files;
    let mut scripts = files.iter().filter(|file| is_script(file));
    if scripts.any(is_asked_by) {
        return None;
    }
    let text = folder.read(&script, MOST_BYTES).ok();
    let text = text.and_then(|bytes| String::from_utf8(bytes).ok());
    let model = its_model(&text.unwrap_or_default());
    let name = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    let (places, script) = (name(&own), name(&script));
    let line = format!("placed = {:?}", ["./", places.as_str()].concat());
    let what =
        format!("{places} is beside it, and {script} does not ask for it: write {line} in {model}");
    Some(Finding::new(FindingKind::NotPlaced, "", what))
}

#[cfg(test)]
mod tests {
    use std::fs;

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
    fn the_ka_model_that_asks_is_the_one_that_is_given_back() {
        for (text, expected) in [
            ("return ka.model({ version = 1 })", "its ka.model"),
            ("return require('./other.kasset')", "its ka.model"),
            (
                "local crate = ka.model({ version = 1 })\nreturn ka.model({ version = 1 })",
                "the ka.model that it gives back, line 2",
            ),
            (
                "local crate = ka.model({})\nlocal yard = ka.model({})\nreturn yard",
                "the ka.model that it gives back",
            ),
        ] {
            assert_eq!(its_model(text), expected, "{text}");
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
    fn a_file_of_places_that_no_script_asks_for_is_said() {
        let home = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| {
            let file = home.path().join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        let plain = "return ka.model({ version = 1, make = f })";
        write("yard.kasset", plain);
        let folder = Folder::open(home.path()).unwrap();
        let said = || {
            let found = not_asked(&folder, &home.path().join("yard.kasset"));
            found.map(|it| (it.kind, it.place, it.what))
        };
        assert_eq!(said(), None);
        write("yard.placed.toml", "version = 1\n");
        let what = "yard.placed.toml is beside it, and yard.kasset does not ask for it: write placed = \
                    \"./yard.placed.toml\" in its ka.model";
        let expected = (FindingKind::NotPlaced, String::new(), what.to_owned());
        assert_eq!(said(), Some(expected.clone()));
        // That of another folder has the same name, and a comment asks for nothing.
        let asks = "return ka.model({ placed = './yard.placed.toml' })";
        write("other/yard.kasset", asks);
        write("other/yard.placed.toml", "version = 1\n");
        write("shed.kasset", "-- placed = './yard.placed.toml'\nreturn 1");
        assert_eq!(said(), Some(expected));
        // Another script asks for that one.
        write(
            "other/town.kasset",
            "return ka.model({ placed = '../yard.placed.toml' })",
        );
        assert_eq!(said(), None);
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
