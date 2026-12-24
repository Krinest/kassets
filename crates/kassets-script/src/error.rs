use std::fmt;
use std::path::PathBuf;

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptErrorKind {
    /// A script is missing, outside the folder, too large, or cannot be opened.
    Unreadable,
    /// It is not written in Luau.
    NotUnderstood,
    /// It ran into an error, or gave back something that is not a plain value.
    Failed,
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
        write!(f, " {}", self.what)
    }
}

impl std::error::Error for ScriptError {}
