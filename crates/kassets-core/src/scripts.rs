//! Which files are scripts that give a model, told from their text alone: nothing is run. One that
//! only serves others is a helper: it never calls `ka.model`, or does so for them and gives back a
//! table or a function. The rule is in `docs/scripts.md`. Their texts are read here too, to be shown.

pub mod values;

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::folder::read_at_most;
use crate::{Folder, has_extension, project};

/// As much as may be run: see `docs/closed-scripts.md`.
pub const MOST_BYTES: u64 = 1 << 20;

/// As many as one that is run may ask for: see `docs/closed-scripts.md`.
const MOST_SCRIPTS: usize = 100;

/// What a script may leave out of the path of another one.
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

/// The path of another script, as `require` completes it.
fn with_ending(written: &str) -> String {
    let ending = if written.ends_with(ENDING) {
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

/// Whether a file is a script, judged on its name alone.
pub fn is_script(path: &Path) -> bool {
    has_extension(path, "luau")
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

/// Whether a file of the folder is a script that gives a model. It is read, with those it may have the
/// model from, so it is for the background. For many files, one [`Reader`] reads each script once.
pub fn gives_model(folder: &Folder, path: &Path) -> bool {
    Reader::default().gives_model(folder, path)
}

/// Tells which scripts of a folder give a model, and keeps what their texts said: thousands may use the
/// same module, and each reading is a question to the disk.
#[derive(Debug, Default)]
pub struct Reader(HashMap<PathBuf, Option<Arc<Said>>>);

/// What the text of a script says of the model it may give.
#[derive(Debug)]
struct Said {
    /// It calls `ka.model`.
    calls: bool,
    /// The whole paths of the scripts it asks for. They may not be there.
    asks: Vec<PathBuf>,
    end: End,
    is_link: bool,
}

/// What a script gives back.
#[derive(Debug)]
enum End {
    /// What `ka.model` gives, and nothing else.
    Model,
    /// A table that it made itself.
    Table,
    /// A function that it made itself.
    Function,
    /// What a call to something of another script gives. `is_make` when it is the `:make` that every
    /// model has.
    Call {
        of: PathBuf,
        is_make: bool,
    },
    Unknown,
}

impl Reader {
    /// The same as [`gives_model`].
    pub fn gives_model(&mut self, folder: &Folder, path: &Path) -> bool {
        if !is_script(path) {
            return false;
        }
        let Some(said) = self.said(folder, path) else {
            return false;
        };
        match &said.end {
            End::Table | End::Function => false,
            // In doubt it is one: a model too many is seen, one that is left out is not.
            _ if said.calls => true,
            End::Call { of, is_make } => {
                // What the `:make` of a model gives is a part.
                let is_part = *is_make && self.has_model_of_another(folder, of);
                !is_part && self.makes_models(folder, of)
            }
            _ => false,
        }
    }

    /// Forgets the others than these, which are read again when they are asked for. So is one behind
    /// a link: nothing tells that it changed.
    pub fn keep(&mut self, is_kept: impl Fn(&Path) -> bool) {
        self.0
            .retain(|path, said| is_kept(path) && said.as_ref().is_none_or(|said| !said.is_link));
    }

    /// Whether a script ends with a call that may have given it a model.
    fn has_model_of_another(&mut self, folder: &Folder, path: &Path) -> bool {
        let said = self.said(folder, path);
        said.is_some_and(|said| matches!(said.end, End::Call { is_make: false, .. }))
    }

    /// Whether something of a script may make a model for another: it calls `ka.model`, or one of those
    /// it asks for does. One that gives a model back has nothing else to give.
    fn makes_models(&mut self, folder: &Folder, first: &Path) -> bool {
        let mut seen = HashSet::new();
        let mut next = vec![first.to_owned()];
        while let Some(path) = next.pop() {
            // One that asks for more does not run.
            if seen.len() == MOST_SCRIPTS {
                break;
            }
            if seen.contains(&path) {
                continue;
            }
            if let Some(said) = self.said(folder, &path)
                && !matches!(said.end, End::Model)
            {
                if said.calls {
                    return true;
                }
                next.extend(said.asks.iter().cloned());
            }
            seen.insert(path);
        }
        false
    }

    /// None for a script that cannot be read, or that is not in the folder.
    fn said(&mut self, folder: &Folder, path: &Path) -> Option<Arc<Said>> {
        if let Some(said) = self.0.get(path) {
            return said.clone();
        }
        let said = Said::read(folder, path).map(Arc::new);
        self.0.insert(path.to_owned(), said.clone());
        said
    }
}

impl Said {
    fn read(folder: &Folder, path: &Path) -> Option<Self> {
        let real = folder.locate(path).ok()?;
        let text = read_at_most(&real, MOST_BYTES).ok()?;
        let from = real.parent().unwrap_or(&real);
        // By their names alone: the disk is asked once for a module, and not by each that uses it.
        let whole = |name: &str| folder.whole(from, name);
        let end = match Value::given_back(&Vec::from_iter(Words(&text))) {
            Value::Model => End::Model,
            Value::Table => End::Table,
            Value::Function => End::Function,
            Value::Of {
                script,
                is_called: true,
                is_make,
            } => match whole(&with_ending(script)) {
                Some(of) => End::Call { of, is_make },
                None => End::Unknown,
            },
            _ => End::Unknown,
        };
        let asks = asked_for(&text).into_iter();
        Some(Self {
            calls: calls_model(&text),
            asks: asks.filter_map(|name| whole(&name)).collect(),
            end,
            is_link: real != path,
        })
    }
}

/// What the words of an expression give, as far as they tell it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Value<'a> {
    /// What `ka.model` gives.
    Model,
    /// A table that is written there.
    Table,
    /// A function that is written there.
    Function,
    /// What another script gives, by the name it is asked for, or something in it.
    Of {
        script: &'a str,
        /// It was called, or something in it was: this is what that gave.
        is_called: bool,
        /// That was its `:make`.
        is_make: bool,
    },
    Unknown,
}

impl<'a> Value<'a> {
    /// What a script gives back. Its blocks are not told apart: a name that is used twice is what it is
    /// in both, or is not known.
    fn given_back(words: &[&'a [u8]]) -> Self {
        let mut names: HashMap<&'a [u8], Self> = HashMap::new();
        // What follows the last `return` that is in no bracket: the one of the script, when it has one.
        let mut given = &words[words.len()..];
        // What is open in a function that a `return` gives back, then what follows it. A `return` in it
        // is not the one of the script.
        let mut function = Blocks::default();
        let mut after_function = None;
        let mut depth = 0;
        let mut before: &[u8] = b"";
        for (at, word) in words.iter().copied().enumerate() {
            let is_given = depth == 0 && before == b"return" && word == b"function";
            if is_given || !function.0.is_empty() {
                function.read(&words[..at], word);
                if function.0.is_empty() {
                    after_function = Some(&words[at + 1..]);
                }
            }
            if depth == 0 && word == b"return" {
                given = &words[at + 1..];
                if function.0.is_empty() {
                    after_function = None;
                }
            } else if depth == 0
                && let Some(value) = put_in_name(before, &words[at..])
            {
                let value = match (before, value) {
                    // The one of `local a, b = 1, 2` is further.
                    (b",", _) => Self::Unknown,
                    (_, [b"function", ..]) => Self::Function,
                    _ => Self::of(value, &names).0,
                };
                let known = names.entry(word).or_insert(value);
                *known = known.or(value);
            }
            depth = depth_after(depth, word);
            before = word;
        }
        let end = after_function.map(|rest| (Self::Function, rest));
        match end.unwrap_or_else(|| Self::of(given, &names)) {
            // What follows `::` is only its type.
            (value, [] | [b";"] | [b":", b":", ..]) => value,
            // There is more to it, or that `return` was the one of a function.
            _ => Self::Unknown,
        }
    }

    /// What the expression that begins these words gives, and the words after it.
    fn of<'w>(words: &'w [&'a [u8]], names: &HashMap<&'a [u8], Self>) -> (Self, &'w [&'a [u8]]) {
        let (mut value, mut rest) = match words {
            [b"ka", b".", b"model", call @ ..] if matches!(call, [b"(" | b"{", ..]) => {
                (Self::Model, after_brackets(call))
            }
            [b"{", ..] => (Self::Table, after_brackets(words)),
            [b"require", b"(", name, b")", rest @ ..] | [b"require", name, rest @ ..] => {
                let of = |script| Self::Of {
                    script,
                    is_called: false,
                    is_make: false,
                };
                (quoted(name).map_or(Self::Unknown, of), rest)
            }
            [name, rest @ ..] => (names.get(name).copied().unwrap_or(Self::Unknown), rest),
            [] => (Self::Unknown, words),
        };
        // What is taken in it, and what is called, one after the other.
        loop {
            let (calls, makes, after) = match rest {
                [b":", b":", ..] | [b".", b".", ..] => break,
                [b".", _, after @ ..] => (false, false, after),
                [b":", method, after @ ..] => (false, *method == b"make", after),
                [b"[", ..] => (false, false, after_brackets(rest)),
                [b"(" | b"{", ..] => (true, false, after_brackets(rest)),
                [[b'"' | b'\'' | b'[', ..], after @ ..] => (true, false, after),
                _ => break,
            };
            rest = after;
            value = match value {
                Self::Of {
                    script,
                    is_called,
                    is_make,
                } => Self::Of {
                    script,
                    is_called: is_called || calls,
                    is_make: is_make || (makes && !is_called),
                },
                _ => Self::Unknown,
            };
        }
        (value, rest)
    }

    /// What a name is that is given two values. What another script gave comes first: in doubt, it is a
    /// model.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (one, other) if one == other => one,
            (
                Self::Of {
                    is_called: true, ..
                },
                _,
            ) => self,
            (_, Self::Of { .. }) => other,
            (Self::Of { .. }, _) => self,
            _ => Self::Unknown,
        }
    }
}

/// The words of the value, when the first one is a name that is given one there.
fn put_in_name<'w, 'a>(before: &[u8], words: &'w [&'a [u8]]) -> Option<&'w [&'a [u8]]> {
    match words {
        // A field, or a comparison.
        _ if before == b"." => None,
        // That of `function a.b()` is a field.
        [_, b"(" | b"<", ..] if before == b"function" => Some(&[b"function"]),
        [_, b"=", b"=", ..] => None,
        [_, b"=", value @ ..] => Some(value),
        [_, b":", kind @ ..] if before == b"local" => {
            let ends = |word: &&[u8]| matches!(*word, b"=" | b"local" | b"return" | b"function");
            let at = kind.iter().position(ends)?;
            (kind[at] == b"=").then(|| &kind[at + 1..])
        }
        _ => None,
    }
}

/// What is open in a function, itself first, to tell its own `end` from the others.
#[derive(Default)]
struct Blocks(Vec<Block>);

#[derive(PartialEq)]
enum Block {
    /// An `end` closes it.
    Closed,
    /// An `if` that gives a value: no `end` closes it, so it may be over and still be here.
    Choice { has_else: bool },
}

impl Blocks {
    /// Goes through a word, `before` being all those that come before it.
    fn read(&mut self, before: &[&[u8]], word: &[u8]) {
        match word {
            b"function" | b"do" => self.0.push(Block::Closed),
            b"if" if self.is_choice(before) => self.0.push(Block::Choice { has_else: false }),
            b"if" => self.0.push(Block::Closed),
            b"then" | b"else" | b"elseif" => {
                // One that has its `else` is over: the word is of another, around it.
                let is_over = |block: &mut Block| *block == Block::Choice { has_else: true };
                while self.0.pop_if(is_over).is_some() {}
                if word == b"else"
                    && let Some(Block::Choice { has_else }) = self.0.last_mut()
                {
                    *has_else = true;
                }
            }
            b"end" => while let Some(Block::Choice { .. }) = self.0.pop() {},
            _ => {}
        }
    }

    /// Whether an `if` after these words gives a value: one is awaited there.
    fn is_choice(&self, before: &[&[u8]]) -> bool {
        match before {
            [.., b"then" | b"else"] => matches!(self.0.last(), Some(Block::Choice { .. })),
            // Not the two dots that join texts.
            [.., b".", b".", b"."] => false,
            [.., last] => matches!(
                *last,
                b"=" | b"("
                    | b"["
                    | b"{"
                    | b","
                    | b"."
                    | b"+"
                    | b"-"
                    | b"*"
                    | b"/"
                    | b"%"
                    | b"^"
                    | b"<"
                    | b"#"
                    | b"and"
                    | b"or"
                    | b"not"
                    | b"return"
                    | b"if"
                    | b"elseif"
                    | b"while"
                    | b"until"
                    | b"in"
            ),
            [] => false,
        }
    }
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

/// Whether `ka.model` is called in a text of Luau, out of its comments and its texts.
fn calls_model(text: &[u8]) -> bool {
    let mut last: [&[u8]; 4] = [b""; 4];
    for word in Words(text) {
        last.rotate_left(1);
        last[3] = word;
        if let [b"ka", b".", b"model", b"(" | b"{"] = last {
            return true;
        }
    }
    false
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
        let path = home.path().join("chair.luau");
        let comes = || fs::write(&path, "theirs").unwrap();
        let error = write_new_while(&path, b"new", comes).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
        // Nothing is left beside it.
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_script_gives_a_model_when_it_calls_for_one() {
        for text in [
            "return ka.model({ version = 1 })",
            "return ka.model{ version = 1 }",
            "return ka . model -- the chair\n\t({})",
            "local a = 'it\\'s' .. \"-- [[\"\nreturn ka.model({})",
            "local a = [==[ ]] ]==] return ka.model({})",
            "--[[ a chair\n ]] return ka.model({})",
            "local a = `{b}` return ka.model({})",
            "--[ one line\nreturn ka.model({})",
            "return ka.model({",
        ] {
            assert!(calls_model(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn a_script_gives_none_when_it_only_speaks_of_it() {
        for text in [
            "",
            "return 1",
            "-- return ka.model({})",
            "--[[ return\nka.model({}) ]] return 1",
            "--[=[ ]] ka.model({})",
            "return 'ka.model({})'",
            "return \"\\\"ka.model({})\"",
            "return [[ka.model({})]]",
            "return `ka.model({{}})`",
            "return ka.models({})",
            "return oka.model({})",
            "return ka.model",
            "return ka.part('model', {})",
        ] {
            assert!(!calls_model(text.as_bytes()), "{text}");
        }
        // Whatever a file holds, it is gone through to its end.
        for text in [
            &b"'\\"[..],
            b"`",
            b"[",
            b"[==",
            b"--",
            b"--[[",
            b"\xff\x00[[",
            b"\"",
        ] {
            assert!(!calls_model(text), "{text:?}");
        }
    }

    #[test]
    fn a_script_names_those_it_asks_for() {
        let text = r#"--!strict
            local a = require("./a")
            local b = require './sub/b.luau'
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
            ["./a.luau", "./sub/b.luau", "../c.luau"]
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
                "chair.luau",
                "require('./sub/a') require('./b') require('../secret') require('./absent')",
            ),
            ("sub/a.luau", "require('./c') require('../chair')"),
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
            let texts = texts(&folder, &inside.join("chair.luau"), &used, is_named);
            let name = |text: &Text| {
                assert!(text.text.is_ok(), "{text:?}");
                let name = text.path.strip_prefix(&root).unwrap();
                name.to_str().unwrap().to_owned()
            };
            Vec::from_iter(texts.iter().map(name))
        };
        // After a run that went well, those it read, and what is only named is not looked for.
        let used = ["made.luau", "b.luau", "gone.luau", "chair.luau"];
        assert_eq!(names(&used, false), ["chair.luau", "made.luau", "b.luau"]);
        // Without a run, those that are named, in the order in which it would ask for them.
        let named = ["chair.luau", "sub/a.luau", "sub/c.luau", "b.luau"];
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
        assert!(why("large.luau").contains("more than the 1048576 allowed"));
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

    #[test]
    fn only_a_script_of_the_folder_is_read() {
        let home = tempfile::tempdir().unwrap();
        let inside = home.path().join("inside");
        fs::create_dir(&inside).unwrap();
        let text = "return ka.model({})";
        for name in ["inside/chair.luau", "inside/chair.LUAU", "inside/chair.txt"] {
            fs::write(home.path().join(name), text).unwrap();
        }
        fs::write(home.path().join("outside.luau"), text).unwrap();
        let large = format!("{text}{}", " ".repeat(1 << 20));
        fs::write(inside.join("large.luau"), large).unwrap();
        let folder = Folder::open(&inside).unwrap();
        let gives = |name: &str| gives_model(&folder, &inside.join(name));
        assert!(gives("chair.luau") && gives("chair.LUAU"));
        assert!(!gives("chair.txt") && !gives("../outside.luau"));
        assert!(!gives("large.luau") && !gives("absent.luau"));
    }

    /// What a project gives its models through.
    const COMMON: &str = "local M = {}\n\
        function M.model(make)\n\
        \treturn ka.model({ version = 1, make = make })\n\
        end\n\
        return M\n";

    /// Those of these scripts that give a model, by their names.
    fn told(files: &[(&str, &str)]) -> Vec<String> {
        let home = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = home.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let folder = Folder::open(home.path()).unwrap();
        let models = folder.models_and_scripts().files.into_iter();
        let below = models.map(|path| path.strip_prefix(folder.root()).unwrap().to_owned());
        below.map(|path| path.to_str().unwrap().into()).collect()
    }

    #[test]
    fn a_model_given_through_a_module_is_found() {
        for text in [
            "local common = require('./common')\nreturn common.model(function() return 1 end)",
            "local common = require './common.luau'; return common.model(f); -- the stool",
            "local common: Common = require('./common') return common.model { a = 1 } :: Model",
            "return require('./common').model(function()\n\treturn { ka.box(1, 1, 1) }\nend)",
            "local model = require('./common').model\nreturn model(function() end)",
            "local common = require('./common') local model = common.model return model(f)",
            "local common = require('./common') return common['model']('stool')",
            // One that stops halfway, and names that are used again elsewhere.
            "local common = require('./common')\n\
             local function top(common) if common == nil then return end return { 1 } end\n\
             return common.model(function() local common = 1 return top(common) end)",
        ] {
            let files = [("common.luau", COMMON), ("stool.luau", text)];
            assert_eq!(told(&files), ["stool.luau"], "{text}");
        }
        // Through others, from another folder, and in a circle.
        let through = "local base = require('../common')\n\
            local M = {}\n\
            M.model = function(make) return base.model(make) end\n\
            return M";
        let stool = "local kit = require('./kit') return kit.model(function() end)";
        let around = format!("require('./seats/kit') {COMMON}");
        let files = [
            ("common.luau", &*around),
            ("seats/kit.luau", through),
            ("seats/stool.luau", stool),
        ];
        assert_eq!(told(&files), ["seats/stool.luau"]);

        // A module that makes no model, one that is not there, and one that asks for itself.
        for module in ["return { model = print }", "return require('./common')"] {
            let text = "return require('./common').model(f)";
            let files = [("common.luau", module), ("stool.luau", text)];
            assert!(told(&files).is_empty(), "{module}");
        }
        assert!(told(&[("stool.luau", stool)]).is_empty());
        // Not a call to it, nor to what is only named beside it.
        for text in [
            "local common = require('./common') return 1",
            "local common = require('./common') return common.model",
            "local common = require('./common') return print(common.model(f))",
            "local common = require('./common') return function() return common.model(f) end",
            "require('./common') return other.model(f)",
            "-- require('./common')\nreturn common.model(f)",
        ] {
            let files = [("common.luau", COMMON), ("stool.luau", text)];
            assert!(told(&files).is_empty(), "{text}");
        }
        // What a model gives is a part: a helper may give one.
        let stool = "return require('./common').model(f)";
        for text in [
            "return require('./chair'):make({})",
            "return require('./stool'):make({})",
            "local stool = require('./stool') local part = stool:make({}) return part:move(0, 1, 0)",
        ] {
            let files = [
                ("chair.luau", "return ka.model({})"),
                ("common.luau", COMMON),
                ("part.luau", text),
                ("stool.luau", stool),
            ];
            assert_eq!(told(&files), ["chair.luau", "stool.luau"], "{text}");
        }
    }

    #[test]
    fn a_module_is_read_once_for_those_that_use_it() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let common = folder.root().join("common.luau");
        fs::write(&common, COMMON).unwrap();
        let mut reader = Reader::default();
        let stool = |rank: usize| {
            let path = folder.root().join(format!("stool{rank}.luau"));
            fs::write(&path, "return require('./common').model(f)").unwrap();
            path
        };
        assert!(reader.gives_model(&folder, &stool(0)));
        fs::remove_file(&common).unwrap();
        assert!(reader.gives_model(&folder, &stool(1)));
        reader.keep(|path| path != common);
        assert!(!reader.gives_model(&folder, &stool(2)));
        // One that was kept has its module told again.
        assert!(!reader.gives_model(&folder, &stool(0)));
    }

    /// Whatever a text holds, it is gone through a few times, and not once for each of its words.
    #[test]
    fn a_long_text_is_told_at_once() {
        for piece in [
            "return ",
            "local a: ",
            "a = ",
            "a = (",
            "a = (]",
            "a = b.c",
            "a: b = ",
            "a = {}\n",
            "(((",
            "return function ",
            "a = function ",
            "return function if ",
            "return function if then else ",
        ] {
            let text = piece.repeat((1 << 20) / piece.len());
            let words = Vec::from_iter(Words(text.as_bytes()));
            let start = std::time::Instant::now();
            Value::given_back(&words);
            assert!(start.elapsed().as_secs() < 5, "{piece:?}");
        }
    }

    #[test]
    fn a_module_of_another_folder_is_not_read() {
        let home = tempfile::tempdir().unwrap();
        let inside = home.path().join("inside");
        fs::create_dir(&inside).unwrap();
        fs::write(home.path().join("common.luau"), COMMON).unwrap();
        let large = format!("{COMMON}{}", " ".repeat(1 << 20));
        fs::write(inside.join("large.luau"), large).unwrap();
        fs::write(inside.join("common.luau"), COMMON).unwrap();
        for (name, module) in [
            ("out.luau", "../common"),
            ("over.luau", "./large"),
            ("stool.luau", "./common"),
        ] {
            let text = format!("return require('{module}').model(f)");
            fs::write(inside.join(name), text).unwrap();
        }
        let folder = Folder::open(&inside).unwrap();
        let models = folder.models_and_scripts().files;
        assert_eq!(models, [folder.root().join("stool.luau")]);
    }

    #[test]
    fn a_module_that_gives_a_table_is_a_helper() {
        for text in [
            COMMON,
            "return { model = function(make) return ka.model({ make = make }) end }",
            "local M: Common = {}\nM.chair = ka.model({})\nreturn M :: Common; -- all of it",
            "local M = {} :: Common\nfunction M.model() return ka.model({}) end\nreturn M",
            "local M = { chair = ka.model({}) }\nif M == nil then return nil end\nreturn M",
        ] {
            assert!(told(&[("common.luau", text)]).is_empty(), "{text}");
        }
    }

    /// A module that gives the one function that makes its models.
    const KIT: &str = "local function make(name)\n\
        \treturn ka.model({ version = 1, make = function() return ka.part(name, {}) end })\n\
        end\n\
        return make\n";

    #[test]
    fn a_module_that_gives_a_function_is_a_helper() {
        for text in [
            KIT,
            "return function(name) return ka.model({ name = name }) end",
            "return function(name) return ka.model({}) end :: Maker; -- all of it",
            "return function<T>(name: T): Model return ka.model({}) end",
            "local make = function(name) return ka.model({}) end return make",
            "local make: Maker = function(name) return ka.model({}) end return make :: Maker",
            "local make: (string) -> Model = function(name) return ka.model({}) end\nreturn make;",
            "local function make<T>(name: string): Model return ka.model({}) end return make",
            "local make function make(name) return ka.model({}) end return make",
            "local function make() return ka.model({}) end local kept = make return kept",
            // Given twice, and a function both times.
            "local make = function() end make = function() return ka.model({}) end return make",
            "local function make() end local function make() return ka.model({}) end return make",
            // Its own `end` is told from those of its blocks. An `if` that gives a value has none.
            "return function(name, is_tall, ...)\n\
             \tlocal rest = ...\n\
             \tif rest then return nil end\n\
             \tlocal height = if is_tall then 2 else 1\n\
             \tlocal width = if is_tall then if rest then 3 else 2 else if rest then 1 else 0\n\
             \tif if is_tall then rest else name then\n\
             \t\theight = if rest then 1 else 2\n\
             \telseif is_tall then\n\
             \t\theight = 3\n\
             \telse\n\
             \t\tif rest then height = 4 end\n\
             \tend\n\
             \tfor _ = 1, 3 do while if rest then false else true do height += 1 end end\n\
             \trepeat height -= 1 until height < 1\n\
             \tlocal text = name .. if rest then 'a' else 'b'\n\
             \tlocal top = function() do return (if rest then text else name) end end\n\
             \treturn ka.model({ make = function() if top() then return width end end })\n\
             end\n",
        ] {
            assert!(told(&[("kit.luau", text)]).is_empty(), "{text}");
        }
    }

    #[test]
    fn a_model_that_such_a_module_makes_is_still_listed() {
        let through = "local make = require('./kit')\n\
            return function(name) return make(name) end";
        let files = [
            ("again.luau", "return require('./through')"),
            ("crate.luau", "return require(\"./kit\")(\"crate\")"),
            ("kit.luau", KIT),
            (
                "shelf.luau",
                "local make = require('./again') return make('shelf')",
            ),
            (
                "stool.luau",
                "local make = require('./kit') return make('stool')",
            ),
            ("table.luau", "return require('./through')('table')"),
            ("through.luau", through),
        ];
        let models = ["crate.luau", "shelf.luau", "stool.luau", "table.luau"];
        assert_eq!(told(&files), models);
    }

    #[test]
    fn a_function_that_a_script_does_not_give_back_leaves_it_a_model() {
        for text in [
            "local function make(name) return ka.model({}) end return make('crate')",
            "local make = function(name) return ka.model({}) end return make 'crate'",
            "return (function() return ka.model({}) end)()",
            // A name that is given something else too.
            "local make = function() end make = ka.model({}) return make",
            "local make = ka.model({}) do local function make() end end return make",
            "local function make() end local make = ka.model({}) return make",
            "local a, make = function() end, ka.model({}) return make",
            "local make = ka.model({}) function kit.make() end return make",
            // The `return` of a function inside.
            "local function top() return function() return 1 end end\n\
             return ka.model({ make = top() })",
            "local function top() return function() return 1 end :: Top end return ka.model({})",
            "local function top() return function() return 1 end end ka.model({})",
            // In doubt, it is one.
            "local function make() end return make, ka.model({})",
            "local function make() end return make or ka.model({})",
            "if a then return ka.model({}) else return function() end end",
            "ka.model({}) return function() if a then",
        ] {
            assert_eq!(told(&[("crate.luau", text)]), ["crate.luau"], "{text}");
        }
    }

    #[test]
    fn a_model_kept_in_a_name_is_still_found() {
        for text in [
            "local chair = ka.model({ version = 1 }) return chair",
            "local chair = {} chair = ka.model({}) return chair",
            // In doubt, it is one.
            "local M = {} return M, ka.model({})",
            "local M = {} return setmetatable(M, ka.model({}))",
            "local M = {} return M.chair or ka.model({})",
            "local a, M = {}, ka.model({}) return M",
            "ka.model({})",
        ] {
            assert_eq!(told(&[("chair.luau", text)]), ["chair.luau"], "{text}");
        }
        let text = "local common = require('./common')\n\
            local chair = common.model(function() end)\n\
            return chair";
        let files = [("chair.luau", text), ("common.luau", COMMON)];
        assert_eq!(told(&files), ["chair.luau"]);
    }
}
