use std::fmt;
use std::path::{Path, PathBuf};

use mlua::Lua;

/// Why a script gave nothing back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptError {
    pub kind: ScriptErrorKind,
    /// The script it happened in, from the folder: the one that was run, or one it asked for.
    pub file: PathBuf,
    /// From 1. None when it is the script as a whole, or when no memory was left to look for it.
    pub line: Option<u32>,
    /// A plain sentence.
    pub what: String,
    /// The occurrence that was made again with what is tried on it when it happened, by its key.
    pub placed: Option<String>,
}

impl ScriptError {
    /// What is wrong, after the occurrence that it is about when something is tried on one.
    pub fn sentence(&self) -> String {
        match &self.placed {
            Some(key) => format!("{}: {}", shortened(key), self.what),
            None => self.what.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptErrorKind {
    /// A script is missing, outside the folder, too large, or cannot be opened.
    Unreadable,
    /// It is not written in Luau.
    NotUnderstood,
    /// It ran into an error, was given a wrong value, or gave back something else than what is asked
    /// for.
    Failed,
    /// A setting does not take the value that was asked for, or there is no such setting: whoever ran
    /// the script is to be told, as the script is not at fault.
    Refused,
    /// Or more triangles than allowed.
    TooMuchMemory,
    TooLong,
    /// Someone asked for it.
    Stopped,
    /// It was not started, or Kassets itself failed: the script is not at fault.
    NotRun,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.file.display())?;
        if let Some(line) = self.line {
            write!(f, "{line}:")?;
        }
        write!(f, " {}", self.sentence())
    }
}

impl std::error::Error for ScriptError {}

/// What Luau puts between an error and where it was.
const TRACE: &str = "\nstack traceback:";

/// Calls looked at for one of a script: what is above it is ours.
const DEEPEST_LOOK: usize = 20;

/// An error before the names of the files are put on it. Luau knows a script by its rank, `@0` for the
/// first: a name could be too long for it, or look like a place.
#[derive(Clone, Debug)]
pub struct Said {
    pub kind: ScriptErrorKind,
    /// The rank of the script, and the line.
    pub at: Option<(usize, u32)>,
    pub what: String,
}

impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.what)
    }
}

impl std::error::Error for Said {}

impl From<Said> for mlua::Error {
    fn from(said: Said) -> Self {
        Self::external(said)
    }
}

impl Said {
    pub fn failed(what: impl Into<String>) -> Self {
        Self {
            kind: ScriptErrorKind::Failed,
            at: None,
            what: what.into(),
        }
    }

    /// What a script gets where it is told to stop.
    pub fn stopped(lua: &Lua) -> Self {
        Self {
            at: place_in(lua),
            ..Self::failed("it is stopped")
        }
    }

    pub fn of(error: &mlua::Error) -> Self {
        match error {
            // An error of a function of ours, or of a script that was asked for: the first place
            // that is known is the right one.
            mlua::Error::CallbackError { traceback, cause } => {
                let mut said = Self::of(cause);
                said.at = said.at.or_else(|| first_place(traceback));
                said
            }
            mlua::Error::ExternalError(error) => match error.downcast_ref::<Self>() {
                Some(said) => said.clone(),
                None => Self::failed(error.to_string()),
            },
            mlua::Error::MemoryError(_) => Self {
                kind: ScriptErrorKind::TooMuchMemory,
                at: None,
                what: "it needs more memory than allowed".into(),
            },
            mlua::Error::RuntimeError(text) => {
                let (text, trace) = text.rsplit_once(TRACE).unwrap_or((text, ""));
                let (at, what) = without_place(text);
                Self {
                    at: at.or_else(|| first_place(trace)),
                    ..Self::failed(in_words(what))
                }
            }
            other => Self::failed(other.to_string()),
        }
    }

    /// The error of a text that is not Luau, `3: Expected…`, in the script of that rank.
    pub fn not_understood(script: usize, error: &mlua::Error) -> Self {
        let mlua::Error::SyntaxError { message, .. } = error else {
            return Self::of(error);
        };
        let line = message.split_once(": ");
        let line = line.and_then(|(line, what)| Some((line.parse().ok()?, what)));
        Self {
            kind: ScriptErrorKind::NotUnderstood,
            at: line.map(|(line, _)| (script, line)),
            what: line.map_or(message.as_str(), |(_, what)| what).to_owned(),
        }
    }

    /// The error as it is given to whoever ran the script, from the paths of all the scripts.
    pub fn named(self, scripts: &[PathBuf], root: &Path) -> ScriptError {
        let name = |path: &PathBuf| path.strip_prefix(root).unwrap_or(path).to_owned();
        let at = self.at.filter(|(script, _)| *script < scripts.len());
        let mut what = shortened(&self.what);
        // The places in the text of an error that a script caught, then said again.
        for (rank, path) in scripts.iter().enumerate() {
            let path = format!("{}:", name(path).display());
            what = what.replace(&format!("@{rank}:"), &path);
        }
        ScriptError {
            kind: self.kind,
            file: name(&scripts[at.map_or(0, |(script, _)| script)]),
            line: at.map(|(_, line)| line),
            what: shortened(&what),
            placed: None,
        }
    }
}

/// The line of a script that is running, or that called what is: its rank, and the line.
pub fn place_in(lua: &Lua) -> Option<(usize, u32)> {
    let mut calls = (0..DEEPEST_LOOK).map_while(|level| {
        lua.inspect_stack(level, |call| {
            let script = call.source().short_src?;
            let line = call.current_line()?;
            place_of(&format!("{script}:{line}"))
        })
    });
    calls.find_map(|place| place)
}

/// The place an error of Luau starts with, `@0:12: `, and the rest. Each coroutine it goes through
/// puts one more before it: the last is where it was. That of the prelude says nothing to whoever
/// wrote the script.
fn without_place(mut text: &str) -> (Option<(usize, u32)>, &str) {
    let mut at = None;
    while let Some((place, rest)) = text.split_once(": ") {
        let of_prelude = place.strip_prefix("prelude:");
        if let Some(found) = place_of(place) {
            at = Some(found);
        } else if of_prelude.is_none_or(|line| line.parse::<u32>().is_err()) {
            break;
        }
        text = rest;
    }
    (at, text)
}

/// The first line of a script in the calls that led to an error, the last call first.
fn first_place(trace: &str) -> Option<(usize, u32)> {
    let mut calls = trace.lines().map(|call| call.trim_start());
    calls.find_map(|call| place_of(call.split_once(": ").map_or(call, |(place, _)| place)))
}

/// `@0:12`.
fn place_of(text: &str) -> Option<(usize, u32)> {
    let (script, line) = text.strip_prefix('@')?.split_once(':')?;
    Some((script.parse().ok()?, line.parse().ok()?))
}

/// What an error says. One that is no text comes as `table: 0x00007f…`, which is another each time.
fn in_words(text: &str) -> String {
    let kind = text.split_once(": 0x").map(|(kind, _)| kind);
    match kind.filter(|kind| kind.bytes().all(|byte| byte.is_ascii_alphabetic())) {
        Some(kind) => format!("the error is a {kind}, not a text"),
        None if text.trim().is_empty() => "the error has no text".into(),
        None => text.to_owned(),
    }
}

/// Fit for a sentence: short, on one line, and without the characters that would act on a terminal.
fn shortened(text: &str) -> String {
    const LONGEST: usize = 300;
    let mut short: String = text.chars().take(LONGEST).collect();
    if short.len() < text.len() {
        short.push('…');
    }
    short.replace(char::is_control, " ")
}
