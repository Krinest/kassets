//! What every command shares: the exit codes, the JSON document, the messages and the errors.
//! The contract is written in `docs/cli.md`.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::slice;

use kassets_core::{ReadError, ReadErrorKind};
use serde::Serialize;
use serde_json::Value;

/// The version of the JSON documents.
const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub enum Code {
    Done = 0,
    ModelErrors = 1,
    Usage = 2,
    Unreadable = 3,
    NoPicture = 4,
}

impl From<Code> for ExitCode {
    fn from(code: Code) -> Self {
        Self::from(code as u8)
    }
}

/// Why a command could not do what was asked.
#[derive(Debug)]
pub struct Failure {
    code: Code,
    /// Apart, as it is large and every command returns it.
    error: Box<Error>,
}

#[derive(Debug, Serialize)]
pub struct Error {
    /// A word that never changes.
    kind: Value,
    /// As it was given to the command.
    file: Option<String>,
    place: Option<String>,
    /// Of a script.
    line: Option<u32>,
    message: String,
    /// What the error output says in place of the message, a line each. Empty when it says the message.
    #[serde(skip)]
    lines: Vec<String>,
    /// What a tool said, word for word, under a message in plain words.
    #[serde(skip)]
    detail: Option<String>,
}

impl Error {
    /// Where it is, for whoever knows the model: the place in its file, or the line of a script,
    /// which may not be the one that was run.
    pub fn place(&self) -> String {
        match self.line {
            Some(_) => self.file_and_line().unwrap_or_default(),
            None => self.place.clone().unwrap_or_default(),
        }
    }

    /// `chair.kasset:78`, as editors take it.
    fn file_and_line(&self) -> Option<String> {
        let file = self.file.as_ref()?;
        Some(match self.line {
            Some(line) => format!("{file}:{line}"),
            None => file.clone(),
        })
    }

    /// Its word, which never changes.
    pub fn kind(&self) -> Option<&str> {
        self.kind.as_str()
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }

    pub fn file(&self) -> Option<&str> {
        self.file.as_deref()
    }

    /// The script that is wrong, as it is named here, and its line.
    pub fn script_line(&self) -> Option<(&str, u32)> {
        self.file.as_deref().zip(self.line)
    }

    /// The same, its file named from this folder when it is there.
    pub fn name_from(&mut self, folder: &Path) {
        let inside = |file: &String| {
            let inside = Path::new(file).strip_prefix(folder).ok()?;
            Some(inside.to_string_lossy().into_owned())
        };
        if let Some(inside) = self.file.as_ref().and_then(inside) {
            self.file = Some(inside);
        }
    }

    /// Says it on the error output.
    pub fn say(&self) {
        let (file, place) = (self.file_and_line(), self.place.as_deref());
        let lines = match self.lines.is_empty() {
            true => slice::from_ref(&self.message),
            false => &self.lines[..],
        };
        for line in lines {
            message_line("error", file.as_deref(), place, line);
        }
        if let Some(detail) = &self.detail {
            // Under the message, as what it comes from.
            let _ = writeln!(io::stderr(), "  {}", shown(detail));
        }
    }
}

impl Failure {
    /// Whether a file could not be read at all.
    pub fn is_unreadable(&self) -> bool {
        matches!(self.code, Code::Unreadable)
    }

    /// The same failure, its file named as `file`.
    pub fn of(mut self, file: &Path) -> Self {
        self.error.file = Some(file.to_string_lossy().into_owned());
        self
    }

    #[cfg(test)]
    pub fn code(&self) -> Code {
        self.code
    }

    /// The same failure, on a line of its file.
    pub fn on_line(mut self, line: Option<u32>) -> Self {
        self.error.line = line;
        self
    }

    pub fn into_error(self) -> Error {
        *self.error
    }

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

    /// A failure with its own word, which never changes.
    pub fn of_kind(
        code: Code,
        kind: &str,
        file: Option<&Path>,
        message: impl Into<String>,
    ) -> Self {
        let file = file.map(|file| file.to_string_lossy().into_owned());
        Self::new(code, kind.into(), file, message.into())
    }

    /// A failure of several refusals, each on its line. In JSON they are one message, a line each.
    pub fn of_lines(code: Code, kind: &str, lines: &[String]) -> Self {
        Self::new(code, kind.into(), None, lines.join("\n")).said_by(lines.to_vec())
    }

    /// The same failure, with what a tool said of it under its message.
    pub fn detailed(mut self, detail: impl Into<String>) -> Self {
        self.error.detail = Some(detail.into());
        self
    }

    /// The same failure, said by these lines on the error output. JSON has its message all the same.
    pub fn said_by(mut self, lines: Vec<String>) -> Self {
        self.error.lines = lines;
        self
    }

    fn new(code: Code, kind: Value, file: Option<String>, message: String) -> Self {
        let error = Error {
            kind,
            file,
            place: None,
            line: None,
            message,
            lines: Vec::new(),
            detail: None,
        };
        Self {
            code,
            error: Box::new(error),
        }
    }

    /// Says the failure on the error output, and in JSON on the standard output too.
    pub fn report(self, json: bool) -> Code {
        self.error.say();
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
                error: *self.error,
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
#[derive(Serialize)]
struct Document<'a, T> {
    version: u32,
    error: (),
    #[serde(flatten)]
    body: &'a T,
}

impl<'a, T> Document<'a, T> {
    fn of(body: &'a T) -> Self {
        Self {
            version: VERSION,
            error: (),
            body,
        }
    }
}

pub fn print_document<T: Serialize>(body: &T, code: Code) -> Code {
    print_json(&Document::of(body), code)
}

/// The text of the same document, for whoever does not print it.
pub fn document<T: Serialize>(body: &T) -> serde_json::Result<String> {
    serde_json::to_string_pretty(&Document::of(body))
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

/// A text written on the standard output bit by bit, each one at once.
#[derive(Default)]
pub struct Stream {
    /// Nothing more is written: whoever reads has had enough, or it cannot be written.
    closed: bool,
    failed: bool,
}

impl Stream {
    pub fn write(&mut self, text: &str) {
        if self.closed {
            return;
        }
        let code = written(Code::Done, |out| {
            let done = out.write_all(text.as_bytes()).and_then(|()| out.flush());
            self.closed = done.is_err();
            done
        });
        self.failed |= matches!(code, Code::Unreadable);
    }

    /// The code the command ends with, `code` if all that was to be written could be.
    pub fn end(self, code: Code) -> Code {
        if self.failed { Code::Unreadable } else { code }
    }
}

/// Writes a file on the standard output.
pub fn print_bytes(bytes: &[u8], code: Code) -> Code {
    written(code, |out| out.write_all(bytes))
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

/// Asks a question to whoever is at the terminal. Any other answer than yes is a no.
pub fn ask(question: &str) -> bool {
    eprint!("{question} [y/N] ");
    let mut answer = String::new();
    let read = io::stderr()
        .flush()
        .and_then(|()| io::stdin().read_line(&mut answer));
    read.is_ok() && matches!(answer.trim(), "y" | "Y" | "yes")
}

/// A length as it is read: in centimetres under one metre, to the millimetre.
pub fn length(metres: f64) -> String {
    let millimetres = (metres * 1e3).round();
    let (number, unit) = if millimetres < 1e3 {
        (format!("{:.1}", millimetres / 10.0), "cm")
    } else {
        (format!("{:.3}", millimetres / 1e3), "m")
    };
    let number = number.trim_end_matches('0').trim_end_matches('.');
    format!("{number} {unit}")
}

/// What follows an end of a fixing that is far from its part: `, 0.3 cm away`. Under half a millimetre, it is written
/// as none, and so is a distance that is not known.
pub fn away(distance: Option<f64>) -> String {
    let far = distance.filter(|far| *far >= 5e-4);
    far.map(|far| format!(", {} away", length(far)))
        .unwrap_or_default()
}

/// Where a fixing is on a rope, from its start: `2 m`, or `2 m or 6.03 m` when it is as near to another place.
pub fn along(along: f64, also: Option<f64>) -> String {
    let also = also.map(|also| format!(" or {}", length(also)));
    length(along) + &also.unwrap_or_default()
}

/// So many bytes, as they are read.
pub fn bytes(count: u64) -> String {
    let count = count as f64;
    let (number, unit) = match count {
        ..999.5 => return format!("{count} B"),
        ..999_950.0 => (count / 1e3, "kB"),
        ..999_950_000.0 => (count / 1e6, "MB"),
        _ => (count / 1e9, "GB"),
    };
    format!("{number:.1} {unit}")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_of_bytes_is_read_in_the_unit_that_suits_it() {
        for (count, expected) in [
            (0, "0 B"),
            (999, "999 B"),
            (1_000, "1.0 kB"),
            (999_949, "999.9 kB"),
            (999_950, "1.0 MB"),
            (44_736_000, "44.7 MB"),
            (2_400_000_000, "2.4 GB"),
        ] {
            assert_eq!(bytes(count), expected);
        }
    }

    #[test]
    fn a_length_is_read_in_the_unit_that_suits_it() {
        for (metres, expected) in [
            (0.0, "0 cm"),
            (0.0004, "0 cm"),
            (0.115, "11.5 cm"),
            (0.5, "50 cm"),
            (0.683_998, "68.4 cm"),
            (0.999_6, "1 m"),
            (1.0, "1 m"),
            (1.057, "1.057 m"),
            (1.75, "1.75 m"),
            (100.0, "100 m"),
        ] {
            assert_eq!(length(metres), expected);
        }
    }
}
