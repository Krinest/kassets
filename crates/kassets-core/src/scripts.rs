//! Which files are scripts that give a model, told from their text alone: nothing is run. One that
//! only serves others, as `caster.luau` may serve `chair.luau`, never calls `ka.model`.

use std::path::Path;

use crate::{Folder, has_extension};

/// As much as may be run: see `docs/closed-scripts.md`.
const MOST_BYTES: u64 = 1 << 20;

/// Whether a file is a script, judged on its name alone.
pub fn is_script(path: &Path) -> bool {
    has_extension(path, "luau")
}

/// Whether a file of the folder is a script that calls `ka.model`. It is read, so it is for the
/// background.
pub fn gives_model(folder: &Folder, path: &Path) -> bool {
    is_script(path)
        && folder
            .read(path, MOST_BYTES)
            .is_ok_and(|text| calls_model(&text))
}

/// Whether `ka.model` is called in a text of Luau, out of its comments and its texts.
fn calls_model(text: &[u8]) -> bool {
    let mut words = Words(text);
    let mut last: [&[u8]; 4] = [b""; 4];
    while let Some(word) = words.next() {
        last.rotate_left(1);
        last[3] = word;
        if let [b"ka", b".", b"model", b"(" | b"{"] = last {
            return true;
        }
    }
    false
}

/// The names and the signs of a script, one after the other. A text is given as the sign it begins
/// with, and a comment is not.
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
            (&self.0[..1], rest)
        } else if matches!(self.0[0], b'"' | b'\'' | b'`') {
            (&self.0[..1], after_quoted(self.0))
        } else {
            let of_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte >= 128;
            let length = self.0.iter().take_while(|byte| of_name(byte)).count();
            self.0.split_at(length.max(1))
        };
        self.0 = rest;
        Some(word)
    }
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
}
