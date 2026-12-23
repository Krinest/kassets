//! What every command shares: the exit codes, the JSON document, the messages and the errors.
//! The contract is written in `docs/cli.md`.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use kassets_core::{ReadError, ReadErrorKind};
use serde::Serialize;
use serde_json::Value;

/// The version of the JSON documents.
const VERSION: u32 = 1;

#[derive(Clone, Copy)]
pub enum Code {
    Done = 0,
    ModelErrors = 1,
    Usage = 2,
    Unreadable = 3,
}

impl From<Code> for ExitCode {
    fn from(code: Code) -> Self {
        Self::from(code as u8)
    }
}

/// Why a command could not do what was asked.
pub struct Failure {
    code: Code,
    error: Error,
}

#[derive(Serialize)]
struct Error {
    /// A word that never changes.
    kind: Value,
    /// As it was given to the command.
    file: Option<String>,
    place: Option<String>,
    message: String,
}

impl Failure {
    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(Code::Usage, "usage".into(), None, message.into())
    }

    /// A wrong command about one of the files it names.
    pub fn usage_of(file: &Path, message: impl Into<String>) -> Self {
        let file = Some(file.to_string_lossy().into_owned());
        Self::new(Code::Usage, "usage".into(), file, message.into())
    }

    pub fn unreadable(file: &Path, message: impl Into<String>) -> Self {
        let file = Some(file.to_string_lossy().into_owned());
        Self::new(Code::Unreadable, "unreadable".into(), file, message.into())
    }

    fn new(code: Code, kind: Value, file: Option<String>, message: String) -> Self {
        let error = Error {
            kind,
            file,
            place: None,
            message,
        };
        Self { code, error }
    }

    /// Says the failure on the error output, and in JSON on the standard output too.
    pub fn report(self, json: bool) -> Code {
        let Error {
            file,
            place,
            message,
            ..
        } = &self.error;
        message_line("error", file.as_deref(), place.as_deref(), message);
        if !json {
            return self.code;
        }
        #[derive(Serialize)]
        struct Document {
            version: u32,
            error: Error,
        }
        print_json(
            &Document {
                version: VERSION,
                error: self.error,
            },
            self.code,
        )
    }
}

impl From<ReadError> for Failure {
    fn from(error: ReadError) -> Self {
        let code = match error.kind {
            ReadErrorKind::Unreadable => Code::Unreadable,
            _ => Code::ModelErrors,
        };
        // A word without data: it cannot fail.
        let kind = serde_json::to_value(error.kind).unwrap_or_default();
        let file = Some(error.file.to_string_lossy().into_owned());
        let mut failure = Self::new(code, kind, file, error.what);
        failure.error.place = (!error.place.is_empty()).then_some(error.place);
        failure
    }
}

/// The document of a command that did what was asked: its version, no error, then what it has to
/// say.
pub fn print_document<T: Serialize>(body: &T, code: Code) -> Code {
    #[derive(Serialize)]
    struct Document<'a, T> {
        version: u32,
        error: (),
        #[serde(flatten)]
        body: &'a T,
    }
    let document = Document {
        version: VERSION,
        error: (),
        body,
    };
    print_json(&document, code)
}

fn print_json<T: Serialize>(document: &T, code: Code) -> Code {
    written(code, |out| {
        serde_json::to_writer_pretty(&mut *out, document)?;
        out.write_all(b"\n")
    })
}

/// Writes a text on the standard output.
pub fn print(text: &str, code: Code) -> Code {
    written(code, |out| out.write_all(text.as_bytes()))
}

fn written(code: Code, write: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> Code {
    let mut out = io::BufWriter::new(io::stdout().lock());
    match write(&mut out).and_then(|()| out.flush()) {
        // Whoever reads has had enough, as `head` does.
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            let message = format!("the output cannot be written: {error}");
            message_line("error", None, None, &message);
            Code::Unreadable
        }
        _ => code,
    }
}

/// One line on the error output: `warning: file: place: message`.
pub fn message_line(level: &str, file: Option<&str>, place: Option<&str>, message: &str) {
    let mut line = format!("{level}: ");
    let known = [file, place].into_iter().flatten();
    for part in known.filter(|part| !part.is_empty()) {
        line.push_str(&shown(part));
        line.push_str(": ");
    }
    line.push_str(&shown(message));
    // With nowhere left to say it, the exit code still does.
    let _ = writeln!(io::stderr(), "{line}");
}

/// A text from a file or from the disk, fit for a terminal: what would act on it is escaped.
pub fn shown(text: &str) -> String {
    let acts = |c: char| {
        // Controls, and the marks that reorder what is around them.
        c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let mut clean = String::with_capacity(text.len());
    for c in text.chars() {
        if acts(c) {
            clean.extend(c.escape_default());
        } else {
            clean.push(c);
        }
    }
    clean
}
