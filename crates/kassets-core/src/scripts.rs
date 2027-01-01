//! Which files are scripts, told from their names alone: a `.kasset` gives a model, a `.luau` is a
//! helper that serves them and gives none. The rule is in `docs/scripts.md`. Their texts are read here
//! too, to be shown.

pub mod asking;
pub mod values;

use std::collections::HashSet;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::{Folder, has_extension, project};

/// As much as may be run: see `docs/closed-scripts.md`.
pub const MOST_BYTES: u64 = 1 << 20;

/// As many as one that is run may ask for: see `docs/closed-scripts.md`.
const MOST_SCRIPTS: usize = 100;

/// The extension of a script, which gives a model.
pub const SCRIPT: &str = "kasset";

/// The extension of a helper, which serves the scripts and gives no model.
pub const HELPER: &str = "luau";

/// What a script may leave out of the path of a helper.
const ENDING: &str = ".luau";

/// A script to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    /// Its real path, or the one it was asked for by when it is not found.
    pub path: PathBuf,
    /// Or why it cannot be shown.
    pub text: Result<Arc<str>, String>,
}

/// The texts of a script and of those it uses: itself first, then those of `used`, which is what its
/// last run read. When `is_named`, those that a text asks for by its name come before them, each
/// after the one that asks for it. Nothing is run, and nothing is read out of the folder. It reads the
/// disk, so it is for the background.
pub fn texts(folder: &Folder, first: &Path, used: &[PathBuf], is_named: bool) -> Vec<Text> {
    let mut texts = Vec::new();
    let mut seen = HashSet::new();
    let mut read = |path: &Path, is_first: bool| {
        let real = match folder.locate(path) {
            Ok(real) => real,
            // One that was used and is gone has nothing left to show.
            Err(_) if !is_first => return None,
            Err(why) => {
                texts.push(Text {
                    path: path.to_owned(),
                    text: Err(why.to_string()),
                });
                return None;
            }
        };
        if seen.len() == MOST_SCRIPTS || !seen.insert(real.clone()) {
            return None;
        }
        let text = text_of(folder, &real);
        texts.push(Text {
            path: real.clone(),
            text: text.clone(),
        });
        Some((real, text.ok()?))
    };
    // Those still to read, the next one last.
    let mut next = vec![first.to_owned()];
    let mut is_first = true;
    while let Some(path) = next.pop() {
        let found = read(&path, is_first);
        is_first = false;
        let Some((path, text)) = found.filter(|_| is_named) else {
            continue;
        };
        let from = path.parent().unwrap_or(&path);
        let named = asked_for(text.as_bytes()).into_iter();
        let named = named.filter_map(|name| folder.find(from, &name).ok());
        let mut named = Vec::from_iter(named);
        named.reverse();
        next.append(&mut named);
    }
    for path in used {
        read(path, false);
    }
    texts
}

fn text_of(folder: &Folder, path: &Path) -> Result<Arc<str>, String> {
    let bytes = folder.read(path, MOST_BYTES);
    let bytes = bytes.map_err(|why| why.to_string())?;
    let text = String::from_utf8(bytes).ok();
    // No text has a zero in it.
    let text = text.filter(|text| !text.contains('\0'));
    text.map(Arc::from).ok_or_else(|| "it is not a text".into())
}

/// The scripts that a text asks for by a name that is written in it, as `require` reads it: from the
/// folder of the text. One whose name is made while it runs is not seen. Each is given once, and no
/// more of them than may be read: each is a question to the disk.
fn asked_for(text: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut before: &[u8] = b"";
    let mut words = Words(text).peekable();
    while let Some(word) = words.next() {
        let is_asked = word == b"require" && !matches!(before, b"." | b":" | b"function");
        before = word;
        if !is_asked {
            continue;
        }
        let is_called = words.next_if_eq(&&b"("[..]).is_some();
        let Some(name) = words.next_if(|word| quoted(word).is_some()) else {
            continue;
        };
        // `require("./a" .. b)` asks for another one.
        if is_called && words.peek() != Some(&&b")"[..]) {
            continue;
        }
        before = name;
        let name = with_ending(quoted(name).unwrap_or_default());
        if !names.contains(&name) {
            names.push(name);
        }
        if names.len() == MOST_SCRIPTS {
            break;
        }
    }
    names
}

/// The path of another script, as `require` completes it: a script is asked for with its extension,
/// and a helper may be without it, as in Luau.
pub fn with_ending(written: &str) -> String {
    let ending = if is_luau(Path::new(written)) {
        ""
    } else {
        ENDING
    };
    format!("{written}{ending}")
}

/// What is between the quotes of a word that is a plain text.
fn quoted(word: &[u8]) -> Option<&str> {
    let (quote, rest) = word.split_first()?;
    let inside = rest.strip_suffix(&[*quote])?;
    let is_plain = matches!(quote, b'"' | b'\'') && !inside.contains(&b'\\');
    is_plain.then(|| str::from_utf8(inside).ok())?
}

/// Whether a file is a script, which gives a model: by its name alone.
pub fn is_script(path: &Path) -> bool {
    has_extension(path, SCRIPT)
}

/// Whether a file is a helper, which gives no model: by its name alone.
pub fn is_helper(path: &Path) -> bool {
    has_extension(path, HELPER)
}

/// Whether a file is a text of Luau: a script or a helper.
pub fn is_luau(path: &Path) -> bool {
    is_script(path) || is_helper(path)
}

/// The name that a file of the folder should have to be the script that it was meant to be: a helper
/// that ends with `return ka.model(…)`, as one of before that gave a model, or a file in `.kassets`.
/// Nothing renames it, and nothing takes it for a model. None when a file has that name already: a
/// script may take its model from the helper beside it. A helper is read, so it is for the background.
pub fn misnamed(folder: &Folder, path: &Path) -> Option<PathBuf> {
    let is_meant = has_extension(path, "kassets")
        || (is_helper(path)
            && (folder.read(path, MOST_BYTES)).is_ok_and(|text| ends_with_model(&text)));
    let right = is_meant.then(|| path.with_extension(SCRIPT))?;
    (!right.exists()).then_some(right)
}

/// Whether a text ends with `return ka.model(…)`, out of its comments. It is the least that finds the
/// helpers of before that gave a model: one that had it from a module is not seen.
fn ends_with_model(text: &[u8]) -> bool {
    let words = Vec::from_iter(Words(text));
    let words = match &words[..] {
        [before @ .., b";"] => before,
        all => all,
    };
    // The last `return` that is in no bracket.
    let mut depth = 0;
    let mut last = None;
    for (at, word) in words.iter().enumerate() {
        if depth == 0 && *word == b"return" {
            last = Some(at);
        }
        depth = depth_after(depth, word);
    }
    match last.map(|at| &words[at + 1..]) {
        Some([b"ka", b".", b"model", call @ ..]) if matches!(call, [b"(" | b"{", ..]) => {
            after_brackets(call).is_empty()
        }
        _ => false,
    }
}

/// Writes a new script, whole or not at all, and over nothing: neither a file, also one that comes
/// meanwhile, nor a link, wherever it leads. [`io::ErrorKind::AlreadyExists`] says that something is
/// there.
pub fn write_new(path: &Path, text: &[u8]) -> io::Result<()> {
    write_new_while(path, text, || {})
}

/// `meanwhile` is what happens before the file takes its name: nothing, but for a test.
fn write_new_while(path: &Path, text: &[u8], meanwhile: impl FnOnce()) -> io::Result<()> {
    let beside = project::beside(path, text, None)?;
    meanwhile();
    let placed = beside.persist_noclobber(path);
    placed.map(drop).map_err(|error| error.error)
}

/// What follows the bracket that begins these words, once it is closed.
fn after_brackets<'w, 'a>(words: &'w [&'a [u8]]) -> &'w [&'a [u8]] {
    let mut depth = 0;
    for (at, word) in words.iter().enumerate() {
        depth = depth_after(depth, word);
        if depth == 0 {
            return &words[at + 1..];
        }
    }
    &[]
}

/// In how many brackets one is after a word.
fn depth_after(depth: usize, word: &[u8]) -> usize {
    match word {
        b"(" | b"[" | b"{" => depth + 1,
        b")" | b"]" | b"}" => depth.saturating_sub(1),
        _ => depth,
    }
}

/// The names, the texts and the signs of a script, one after the other. A comment is not given.
struct Words<'a>(&'a [u8]);

impl<'a> Iterator for Words<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        loop {
            let first = *self.0.first()?;
            if first.is_ascii_whitespace() {
                self.0 = &self.0[1..];
            } else if let Some(comment) = self.0.strip_prefix(b"--") {
                let end = after_long(comment).unwrap_or_else(|| {
                    let line = comment.iter().position(|byte| *byte == b'\n');
                    line.map_or(&[][..], |line| &comment[line..])
                });
                self.0 = end;
            } else {
                break;
            }
        }
        let (word, rest) = if let Some(rest) = after_long(self.0) {
            self.0.split_at(self.0.len() - rest.len())
        } else if matches!(self.0[0], b'"' | b'\'' | b'`') {
            let rest = after_quoted(self.0);
            self.0.split_at(self.0.len() - rest.len())
        } else if let Some(length) = number(self.0) {
            self.0.split_at(length)
        } else {
            let of_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte >= 128;
            let length = self.0.iter().take_while(|byte| of_name(byte)).count();
            self.0.split_at(length.max(1))
        };
        self.0 = rest;
        Some(word)
    }
}

/// Where each word of a script is in it, in bytes.
fn words_of(text: &str) -> Vec<Range<usize>> {
    let mut words = Words(text.as_bytes());
    let mut all = Vec::new();
    while let Some(word) = words.next() {
        let end = text.len() - words.0.len();
        all.push(end - word.len()..end);
    }
    all
}

/// How long the number is that begins a text, as Luau reads it: what cannot be one is still a single
/// word. None when none begins there.
fn number(text: &[u8]) -> Option<usize> {
    if !matches!(text, [b'0'..=b'9', ..] | [b'.', b'0'..=b'9', ..]) {
        return None;
    }
    let count = |from: usize, is_in: fn(&u8) -> bool| {
        let rest = text[from..].iter();
        from + rest.take_while(|byte| is_in(byte)).count()
    };
    let mut end = count(0, |byte| {
        byte.is_ascii_digit() || matches!(byte, b'.' | b'_')
    });
    if matches!(text.get(end), Some(b'e' | b'E')) {
        end += 1;
        end += usize::from(matches!(text.get(end), Some(b'+' | b'-')));
    }
    Some(count(end, |byte| {
        byte.is_ascii_alphanumeric() || *byte == b'_'
    }))
}

/// What follows a text between `[[` and `]]`, or `[=[` and `]=]`, which goes to the end when it is
/// not closed. None when none begins there.
fn after_long(text: &[u8]) -> Option<&[u8]> {
    let inside = text.strip_prefix(b"[")?;
    let level = inside.iter().take_while(|byte| **byte == b'=').count();
    let inside = inside[level..].strip_prefix(b"[")?;
    let mut end = vec![b']'];
    end.resize(level + 1, b'=');
    end.push(b']');
    let at = inside.windows(end.len()).position(|bytes| bytes == end);
    Some(at.map_or(&[], |at| &inside[at + end.len()..]))
}

/// What follows a text between quotes. One that is not closed ends with its line, but for those
/// between backquotes, which may have several.
fn after_quoted(text: &[u8]) -> &[u8] {
    let quote = text[0];
    let mut at = 1;
    while let Some(byte) = text.get(at) {
        match byte {
            b'\\' => at += 1,
            b'\n' if quote != b'`' => break,
            byte if *byte == quote => {
                at += 1;
                break;
            }
            _ => {}
        }
        at += 1;
    }
    &text[at.min(text.len())..]
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_file_that_appears_meanwhile_is_not_written_over() {
        let home = tempfile::TempDir::new().unwrap();
        let path = home.path().join("chair.kasset");
        let comes = || fs::write(&path, "theirs").unwrap();
        let error = write_new_while(&path, b"new", comes).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
        // Nothing is left beside it.
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_kasset_is_a_model_and_a_luau_is_not() {
        let home = tempfile::tempdir().unwrap();
        let model = "return ka.model({})";
        for (name, text) in [
            ("chair.kasset", "return require('./chair')"),
            ("chair.luau", model),
            ("crate.kasset", "return require('./kit')('crate')"),
            ("kit.luau", "return function(name) return ka.model({}) end"),
            ("empty.kasset", ""),
            ("lamp.KASSET", "return 1"),
            ("notes.txt", model),
        ] {
            fs::write(home.path().join(name), text).unwrap();
        }
        let folder = Folder::open(home.path()).unwrap();
        let models = folder.models_and_scripts().files;
        let names = models
            .iter()
            .map(|path| path.strip_prefix(folder.root()).unwrap());
        let names = Vec::from_iter(names.map(|path| path.to_str().unwrap()));
        // The text says nothing: a `.kasset` that gives no model is one, a helper that gives one is not.
        assert_eq!(
            names,
            [
                "chair.kasset",
                "crate.kasset",
                "empty.kasset",
                "lamp.KASSET"
            ]
        );
        let helpers = folder.helpers();
        assert_eq!(
            helpers,
            [
                folder.root().join("chair.luau"),
                folder.root().join("kit.luau")
            ]
        );
        assert!(is_luau(Path::new("a/kit.luau")) && is_luau(Path::new("chair.kasset")));
        assert!(!is_script(Path::new("chair.luau")) && !is_helper(Path::new("chair.kasset")));
    }

    #[test]
    fn a_luau_that_makes_a_model_says_to_rename_it() {
        for text in [
            "return ka.model({ version = 1 })",
            "return ka.model{ version = 1 };",
            "local a = 'return 1'\nreturn ka . model -- the chair\n\t({})",
            "local function top() return 1 end\nreturn ka.model({ make = function() return top() end })",
            "--[[ a chair ]] return ka.model({",
        ] {
            assert!(ends_with_model(text.as_bytes()), "{text}");
        }
        for text in [
            "",
            "return 1",
            "-- return ka.model({})",
            "return 'ka.model({})'",
            "return [[ka.model({})]]",
            "return ka.model",
            "return ka.model({}).parts",
            "local M = {}\nfunction M.model() return ka.model({}) end\nreturn M",
            "return function(name) return ka.model({}) end",
            "local function make() return ka.model({}) end\nreturn make('crate')",
            "return require('./kit')('crate')",
        ] {
            assert!(!ends_with_model(text.as_bytes()), "{text}");
        }
        let home = tempfile::tempdir().unwrap();
        for (name, text) in [
            ("chair.luau", "return ka.model({})"),
            ("kit.luau", "return function() return ka.model({}) end"),
            ("stool.kassets", ""),
            ("lamp.kasset", "return ka.model({})"),
        ] {
            fs::write(home.path().join(name), text).unwrap();
        }
        let folder = Folder::open(home.path()).unwrap();
        let root = folder.root();
        let misnamed = |name: &str| misnamed(&folder, &root.join(name));
        assert_eq!(misnamed("chair.luau"), Some(root.join("chair.kasset")));
        assert_eq!(misnamed("stool.kassets"), Some(root.join("stool.kasset")));
        assert_eq!(misnamed("kit.luau"), None);
        assert_eq!(misnamed("lamp.kasset"), None);
        assert_eq!(misnamed("absent.luau"), None);
        // The script beside takes its model from it: its name is taken, and it is a helper.
        fs::write(root.join("chair.kasset"), "return require('./chair')").unwrap();
        assert_eq!(misnamed("chair.luau"), None);
    }

    #[test]
    fn a_name_is_whole_with_its_extension_in_any_case() {
        for (written, name) in [
            ("./lamp", "./lamp.luau"),
            ("./lamp.v2", "./lamp.v2.luau"),
            ("./lamp.luau", "./lamp.luau"),
            ("./lamp.kasset", "./lamp.kasset"),
            ("./lamp.KASSET", "./lamp.KASSET"),
        ] {
            assert_eq!(with_ending(written), name);
        }
    }

    #[test]
    fn a_text_of_anything_is_no_model() {
        for text in [
            &b"\xff\x00[["[..],
            b"--[[",
            b"return",
            b"return ka.model",
            b"return ka.model({}) + 1",
            b"[==[ return ka.model({})",
            b";",
            b"",
        ] {
            assert!(!ends_with_model(text), "{}", text.escape_ascii());
        }
        // One that is still being written is meant to be one.
        assert!(ends_with_model(b"return ka.model({"));
        assert!(ends_with_model(b"return ka.model(\""));
    }

    #[test]
    fn a_script_names_those_it_asks_for() {
        let text = r#"--!strict
            local a = require("./a")
            local b = require './sub/b.luau'
            local chair = require("./chair.kasset")
            local c = require
                ( '../c' ) -- require("./commented")
            local text = 'require("./quoted")' .. [[ require("./long") ]] .. `{require("./held")}`
            local d = require("./" .. name)
            local e = require(name)
            local f = other.require("./other")
            function require("./declared") end
            local g = require("./e\\"")
            local h = require [[./long]]
            return require("./last"#;
        assert_eq!(
            asked_for(text.as_bytes()),
            ["./a.luau", "./sub/b.luau", "./chair.kasset", "../c.luau"]
        );
        for text in [
            &b"require"[..],
            b"require(",
            b"require('",
            b"require('\xff')",
            b"require(\"\\",
            b"require\"",
        ] {
            assert!(asked_for(text).is_empty(), "{text:?}");
        }
        let many = String::from_iter((0..300).map(|at| format!("require('./s{}')\n", at / 2)));
        let names = asked_for(many.as_bytes());
        assert_eq!((names.len(), &*names[1]), (100, "./s1.luau"));
        // As long as it may be, it is gone through once.
        let long = "require(".repeat((1 << 20) / 8);
        assert!(asked_for(long.as_bytes()).is_empty());
    }

    #[test]
    fn a_script_and_those_it_uses_give_their_texts() {
        let home = tempfile::tempdir().unwrap();
        let inside = home.path().join("inside");
        fs::create_dir_all(inside.join("sub")).unwrap();
        fs::write(home.path().join("secret.luau"), "return 1").unwrap();
        for (name, text) in [
            (
                "chair.kasset",
                "require('./sub/a') require('./b') require('../secret') require('./absent')",
            ),
            ("sub/a.luau", "require('./c') require('../chair.kasset')"),
            ("sub/c.luau", "return 1"),
            ("b.luau", "require('./sub/c')"),
            ("made.luau", "return 2"),
        ] {
            fs::write(inside.join(name), text).unwrap();
        }
        let folder = Folder::open(&inside).unwrap();
        let root = folder.root().to_owned();
        let names = |used: &[&str], is_named| {
            let used = Vec::from_iter(used.iter().map(|name| root.join(name)));
            let texts = texts(&folder, &inside.join("chair.kasset"), &used, is_named);
            let name = |text: &Text| {
                assert!(text.text.is_ok(), "{text:?}");
                let name = text.path.strip_prefix(&root).unwrap();
                name.to_str().unwrap().to_owned()
            };
            Vec::from_iter(texts.iter().map(name))
        };
        // After a run that went well, those it read, and what is only named is not looked for.
        let used = ["made.luau", "b.luau", "gone.luau", "chair.kasset"];
        assert_eq!(names(&used, false), ["chair.kasset", "made.luau", "b.luau"]);
        // Without a run, those that are named, in the order in which it would ask for them.
        let named = ["chair.kasset", "sub/a.luau", "sub/c.luau", "b.luau"];
        assert_eq!(names(&[], true), named);
        let all = names(&["b.luau", "made.luau"], true);
        assert_eq!(all[..4], named);
        assert_eq!(all[4..], ["made.luau"]);
    }

    #[test]
    fn a_script_that_cannot_be_shown_says_why() {
        let home = tempfile::tempdir().unwrap();
        let inside = home.path().join("inside");
        fs::create_dir(&inside).unwrap();
        fs::write(home.path().join("outside.luau"), "return 1").unwrap();
        fs::write(inside.join("large.luau"), " ".repeat((1 << 20) + 1)).unwrap();
        fs::write(inside.join("picture.luau"), b"\x89PNG\xff").unwrap();
        fs::write(inside.join("zero.luau"), b"return\0").unwrap();
        let folder = Folder::open(&inside).unwrap();
        let why = |name: &str| {
            let texts = texts(&folder, &inside.join(name), &[], true);
            assert_eq!(texts.len(), 1, "{texts:?}");
            texts[0].text.clone().unwrap_err()
        };
        assert_eq!(why("picture.luau"), "it is not a text");
        assert_eq!(why("zero.luau"), "it is not a text");
        assert_eq!(why("../outside.luau"), "it is outside the opened folder");
        assert_eq!(why("absent.luau"), "the file is not found");
        assert!(why("large.luau").contains("more than the 1,048,576 allowed"));
    }

    #[test]
    fn no_more_scripts_are_read_than_one_may_ask_for() {
        let home = tempfile::tempdir().unwrap();
        for rank in 0..150 {
            let next = format!("return require('./s{}')", rank + 1);
            fs::write(home.path().join(format!("s{rank}.luau")), next).unwrap();
        }
        let folder = Folder::open(home.path()).unwrap();
        let first = home.path().join("s0.luau");
        assert_eq!(texts(&folder, &first, &[], true).len(), 100);
    }
}
