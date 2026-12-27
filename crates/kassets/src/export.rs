//! `ka export`: the model of a script in a GLB or an FBX, with a record of what it was made from, and
//! the exports of a project that are out of date.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use kassets_core::export::{self, Seen};
use kassets_core::exports::{
    self, Checked, Export, ExportError, Exports, Inputs, KeptError, Listed, Origin, Place, Written,
};
use kassets_core::facts::{self, Facts};
use kassets_core::glb::{self, WriteError};
use kassets_core::pieces::{self, Format};
use kassets_core::scripts::is_script;
use kassets_core::trust::Trusted;
use kassets_core::{Finding, Folder, Limits, Model, changes::Places, fbx, is_fbx, is_model, zones};
use serde::Serialize;

use crate::asked::{Asked, Making, Opened};
use crate::inspect::counted;
use crate::named::{ENDING, Named};
use crate::output::{self, Code, Failure, shown};
use crate::script::Script;
use crate::trust;
use crate::validate::listable;
use crate::variants;

#[derive(Args)]
pub struct Options {
    /// The script, which is run
    #[arg(required_unless_present = "all")]
    model: Option<PathBuf>,
    /// The folder files may be read from [default: the project of the script]. With `--all`, a folder
    /// of the project [default: the current one]
    #[arg(long)]
    folder: Option<PathBuf>,
    /// The file to write, `.glb` or `.fbx`. The pictures of an FBX go beside it, in `<name>_textures`
    /// [default: a GLB beside the script, with its name and the one of the variant]
    #[arg(long, value_name = "FILE")]
    to: Option<PathBuf>,
    #[command(flatten)]
    making: Making,
    /// With a variant of the script, by its name or by its file
    #[arg(long, value_name = "NAME OR FILE", allow_hyphen_values = true)]
    variant: Option<String>,
    /// In pieces: a file for each source, in `<name>_pieces`, and a description of where each
    /// occurrence goes, `<name>.json`, which `--to` then names. `--pieces=fbx` writes FBX pieces
    #[arg(
        long,
        value_name = "FORMAT",
        value_enum,
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "glb"
    )]
    pieces: Option<PiecesFormat>,
    /// Write again all the exports of the project that are out of date
    #[arg(long, conflicts_with_all = ["model", "to", "settings", "detail", "variant", "pieces"])]
    all: bool,
    /// With `--all`, only say which are out of date: no script is run and nothing is written. The exit
    /// code is 1 when there is one
    // A model that is given makes clap forget that `--all` is required.
    #[arg(long, requires = "all", conflicts_with = "model")]
    check: bool,
    /// With `--all`, run the scripts this time, whether the project is trusted or not
    #[arg(long, requires = "all", conflicts_with_all = ["check", "model"])]
    trust: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum PiecesFormat {
    Glb,
    Fbx,
}

impl From<PiecesFormat> for Format {
    fn from(format: PiecesFormat) -> Self {
        match format {
            PiecesFormat::Glb => Self::Glb,
            PiecesFormat::Fbx => Self::Fbx,
        }
    }
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    match &options.model {
        Some(model) => one(options, model, json),
        None => all(options, json),
    }
}

/// An export that was asked for.
#[derive(Serialize)]
struct Report {
    /// From the root of the project, or a whole path when it is out of it.
    file: String,
    /// None when the file is out of the project.
    record: Option<String>,
    /// The root of the project, a whole path.
    project: String,
    variant: Option<Named>,
    /// The pieces, from the root of the project. None for a model in one file.
    pieces: Option<Vec<String>>,
    /// The pieces of before that are no longer used and were taken away, from the root of the
    /// project.
    removed: Vec<String>,
    /// False when the file and its record were as they are already.
    written: bool,
    /// Those of the model, as `inspect` says them.
    findings: Vec<Finding>,
    /// What the file does not hold as the model does.
    lost: Vec<String>,
}

fn one(options: &Options, model: &Path, json: bool) -> Result<Code, Failure> {
    // All that is wrong in the command is said before the script is run.
    if !is_script(model) {
        let what = "only the model of a script is exported: this file is one already";
        return Err(Failure::usage_of(model, what));
    }
    if options.making.has_zones() {
        // The record of the export could not say it, and the next one would be without it.
        let what = "a zone is exported with the variant that holds it, and not with --set";
        return Err(Failure::usage(what));
    }
    let in_pieces = options.pieces.map(Format::from);
    if let Some(to) = &options.to {
        let checked = match in_pieces {
            Some(_) => exports::check_description(to),
            None => exports::check_format(to),
        };
        checked.map_err(|error| refused(to, &error))?;
    }
    let script = Script::named(model, options.folder.as_deref())?;
    let exports = Exports::of(script.folder()).map_err(|error| not_kept(model, &error))?;
    let to = match &options.to {
        Some(to) => {
            let at = match in_pieces {
                Some(_) => exports.description_at(to),
                None => exports.file_at(to),
            };
            Some(at.map_err(|error| refused(to, &error))?)
        }
        None => None,
    };
    if let (Some(_), Some(None), Some(to)) = (in_pieces, &to, &options.to) {
        // Without it, nothing would say which pieces are those of Kassets.
        let what =
            "pieces are written in the project only: its record says which are those of Kassets";
        return Err(Failure::usage_of(to, what));
    }
    let asked = Asked {
        model,
        folder: options.folder.as_deref(),
        making: &options.making,
        variant: options.variant.as_deref(),
        trial: false,
    };
    let opened = asked.open_script(&script)?;
    let made = Made::of(&exports, &asked, &opened, in_pieces)?;

    let mut lost = made.lost.clone();
    let mut removed = Vec::new();
    let mut pieces = None;
    let (file, record, is_unchanged) = if let (Some(None), Some(to)) = (&to, &options.to) {
        let written = if is_fbx(to) {
            fbx::write(&made.seen.model, to, false)
        } else {
            glb::write(&made.seen.model, to, &glb::Options::default())
        };
        let written = written.map_err(|error| refused(to, &ExportError::Model(error)))?;
        lost.extend(written.lost);
        let to = std::path::absolute(to).unwrap_or_else(|_| to.clone());
        (to.to_string_lossy().into_owned(), None, false)
    } else {
        let is_named = to.is_some();
        let file = match to.flatten() {
            Some(file) => file,
            None => {
                let (variant, detail) = (opened.variant.as_ref(), options.making.detail());
                let file = exports.default_file(&opened.real, variant, detail);
                let file = file.map_err(|error| not_kept(model, &error))?;
                match (in_pieces, file.strip_suffix(".glb")) {
                    (Some(_), Some(stem)) => format!("{stem}.json"),
                    _ => file,
                }
            }
        };
        let written = exports.target(&made.origin, &file, is_named);
        let written =
            written.and_then(|(file, before)| made.write(&exports, &opened, &file, before));
        let written = written.map_err(|error| refused(Path::new(&file), &error))?;
        let Written {
            export,
            is_unchanged,
            lost: of_file,
            undo: _,
            removed: taken_away,
            left,
        } = written;
        lost.extend(of_file);
        for left in &left {
            let what = "it is no longer used, and was changed since it was written: it is left";
            output::message_line("warning", Some(left), None, what);
        }
        removed = taken_away;
        pieces = in_pieces.map(|_| export.piece_files());
        let record = export.record_path();
        (export.file, Some(record), is_unchanged)
    };

    say(model, &made.findings, &lost);
    if record.is_none() {
        let what = "it is out of the project: no record says what it was made from, and nothing will \
                    say that it is out of date";
        output::message_line("warning", Some(&file), None, what);
    }
    let mut line: String = removed
        .iter()
        .map(|it| format!("{}: no longer used, taken away\n", shown(it)))
        .collect();
    line.push_str(&match (&record, is_unchanged) {
        (Some(record), false) => format!("{}: written, {} says it\n", shown(&file), shown(record)),
        (_, true) => format!("{}: up to date already\n", shown(&file)),
        (None, _) => format!("{}: written\n", shown(&file)),
    });
    if !json {
        return Ok(output::print(&line, Code::Done));
    }
    let report = Report {
        file,
        record,
        project: exports.root().display().to_string(),
        variant: opened.variant.clone().map(Named::from),
        pieces,
        removed,
        written: !is_unchanged,
        findings: made.findings,
        lost,
    };
    Ok(output::print_document(&report, Code::Done))
}

/// The model of a script as it is written.
struct Made<'a> {
    origin: Origin,
    seen: Seen,
    /// The model the changes were put on, with its zones.
    changed: Cow<'a, Model>,
    findings: Vec<Finding>,
    lost: Vec<String>,
    /// How its pieces are written, for an export in pieces.
    pieces: Option<Format>,
}

impl<'a> Made<'a> {
    /// What is not right in the changes is said on the error output.
    fn of(
        exports: &Exports,
        asked: &Asked,
        opened: &'a Opened,
        pieces: Option<Format>,
    ) -> Result<Self, Failure> {
        let settings = asked.making.given(&opened.settings);
        let files: Vec<PathBuf> = opened.used.iter().chain(&opened.missing).cloned().collect();
        let inputs = Inputs {
            script: &opened.real,
            variant: opened.variant.as_ref(),
            settings: &settings,
            detail: asked.making.detail(),
            files: &files,
        };
        // First: what changes while the pictures are read is then seen.
        let origin = match pieces {
            Some(format) => exports.origin_in_pieces(&inputs, format),
            None => exports.origin(&inputs),
        };
        let origin = origin.map_err(|error| refused(asked.model, &error))?;
        if !origin.elsewhere.is_empty() {
            let what = match origin.elsewhere.len() {
                1 => "1 of its textures is out of the project: nothing will say that it changed"
                    .to_owned(),
                count => format!(
                    "{count} of its textures are out of the project: nothing will say that they changed"
                ),
            };
            asked.warn(&what);
        }

        let findings = Facts::of(asked.model, &opened.reading, &opened.folder)?.findings;
        let (changed, mut seen) = seen_on(asked, opened)?;
        // The description of the pieces holds them.
        if pieces.is_none() {
            seen.say_labels(&opened.made_of);
        }
        Ok(Self {
            origin,
            lost: seen.lost.clone(),
            seen,
            changed,
            findings,
            pieces,
        })
    }

    /// Writes it in its file, or in pieces with their description.
    fn write(
        &self,
        exports: &Exports,
        opened: &Opened,
        file: &str,
        before: Option<Export>,
    ) -> Result<Written, ExportError> {
        if self.pieces.is_none() {
            return exports.write(&self.origin, file, before.as_ref(), &self.seen.model);
        }
        let of = pieces::Of {
            model: &self.changed,
            changes: &opened.changes,
            made_of: &opened.made_of,
            root: exports.root(),
        };
        exports.write_in_pieces(&self.origin, file, before.as_ref(), (&of, &self.seen))
    }
}

/// The model with its changes, as a file holds it. The parts that they say and that are gone are said
/// on the error output.
pub(crate) fn seen(asked: &Asked, opened: &Opened) -> Result<Seen, Failure> {
    let (_, mut seen) = seen_on(asked, opened)?;
    seen.say_labels(&opened.made_of);
    Ok(seen)
}

/// The same, with the model the changes were put on.
fn seen_on<'a>(asked: &Asked, opened: &'a Opened) -> Result<(Cow<'a, Model>, Seen), Failure> {
    let (model, unfound) = zones::on(&opened.reading.model, &opened.changes);
    let places = Places::of(&model);
    for gone in variants::gone(&model, &places, &opened.known, &opened.changes) {
        asked.warn(&variants::line(&gone));
    }
    for unfound in &unfound {
        asked.warn(&shown(&variants::unfound(unfound)));
    }
    let looks = places.looks(&opened.changes);
    let seen = export::as_seen(&model, &looks, &opened.folder, &Limits::default());
    let seen = seen.map_err(|error| refused(asked.model, &ExportError::Model(error)))?;
    Ok((model, seen))
}

/// What is not right in a model, and what its file does not hold.
pub(crate) fn say(model: &Path, findings: &[Finding], lost: &[String]) {
    let model = model.to_string_lossy();
    for finding in findings {
        let what = counted(finding);
        output::message_line("warning", Some(&model), Some(&finding.place), &what);
    }
    for what in lost {
        output::message_line("warning", Some(&model), None, what);
    }
}

fn refused(file: &Path, error: &ExportError) -> Failure {
    let (code, kind) = match error {
        ExportError::Kept(error) => return not_kept(file, error),
        ExportError::Model(WriteError::Model(_)) => (Code::ModelErrors, "not_written"),
        // Another name is to be given, or a file to be taken away.
        ExportError::Format(_)
        | ExportError::Taken(_)
        | ExportError::Foreign(_)
        | ExportError::NotAsWritten(_)
        | ExportError::Picture(_)
        | ExportError::Piece(_)
        | ExportError::Description(_)
        | ExportError::Case(_)
        | ExportError::Twice(_)
        | ExportError::Model(WriteError::Foreign(_)) => (Code::Usage, "usage"),
        ExportError::Source(..) => (Code::Unreadable, "unreadable"),
        ExportError::TooMany | ExportError::Later(..) => (Code::Unreadable, "not_understood"),
        ExportError::Folder(..)
        | ExportError::Stopped(_)
        | ExportError::Model(WriteError::Io(..)) => (Code::Unreadable, "unwritable"),
    };
    // It is not the file that was named, which a link may give another name.
    let is_picture = |path: &Path| !is_model(path);
    let what = match error {
        ExportError::Model(WriteError::Foreign(path)) if is_picture(path) => {
            ExportError::Picture(path.display().to_string()).to_string()
        }
        ExportError::Model(error @ WriteError::Io(path, _)) if is_picture(path) => {
            error.to_string()
        }
        // The file is named already.
        ExportError::Model(WriteError::Foreign(_)) => {
            "it is there already, and Kassets did not write it: it is left".to_owned()
        }
        ExportError::Model(WriteError::Io(_, error)) => error.to_string(),
        _ => error.to_string(),
    };
    Failure::of_kind(code, kind, Some(file), what)
}

fn not_kept(file: &Path, error: &KeptError) -> Failure {
    let kind = match error {
        KeptError::Text(_) => "not_understood",
        _ => "unwritable",
    };
    Failure::of_kind(Code::Unreadable, kind, Some(file), error.to_string())
}

#[derive(Serialize)]
struct Reports {
    /// The root of the project, a whole path.
    project: String,
    /// By file.
    exports: Vec<Entry>,
    counts: Counts,
    /// The records that are not understood.
    unread_records: Vec<UnreadRecord>,
    /// Whether all the records were read.
    complete: bool,
    /// None when every script that had to could run.
    scripts_not_run: Option<NotRun>,
}

#[derive(Default, Serialize)]
struct Counts {
    exports: usize,
    up_to_date: usize,
    out_of_date: usize,
    /// Nobody can tell whether they are.
    unknown: usize,
    /// How many of those that are up to date were written now.
    written: usize,
}

#[derive(Serialize)]
struct UnreadRecord {
    /// From the root of the project.
    file: String,
    message: String,
}

#[derive(Serialize)]
struct NotRun {
    /// From the root of the project.
    scripts: Vec<String>,
    /// Beyond that nobody said that the project is trusted.
    why: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    UpToDate,
    OutOfDate,
    Unknown,
}

/// An export, once what could be done of it is done. Its paths go from the root of the project.
#[derive(Serialize)]
struct Entry {
    /// Where it is: when it was moved, where it is now.
    file: String,
    record: String,
    script: String,
    /// The name of its file.
    variant: Option<String>,
    state: State,
    /// Whether the file was written now.
    written: bool,
    /// Where its record said it was, when it was moved.
    moved_from: Option<String>,
    /// What is to be looked at by somebody.
    problem: Option<String>,
    /// The pieces of before that are no longer used and were taken away now.
    removed: Vec<String>,
    /// Why it could not be made or written again.
    error: Option<output::Error>,
    #[serde(skip)]
    is_unreadable: bool,
}

impl Entry {
    fn of(export: &Export, checked: &Checked) -> Self {
        let mut problems = Vec::new();
        let state = match &checked.is_current {
            Ok(true) => State::UpToDate,
            Ok(false) => State::OutOfDate,
            Err(why) => {
                problems.push(format!("nobody can tell whether it is up to date: {why}"));
                State::Unknown
            }
        };
        let mut file = export.file.clone();
        let mut moved_from = None;
        match &checked.place {
            Place::There => {}
            Place::Moved(to) => moved_from = Some(std::mem::replace(&mut file, to.clone())),
            Place::Changed => problems
                .push("something else has written it since it was exported: it is left".to_owned()),
            Place::Several(files) => problems.push(format!(
                "it was moved, and each of these is the same: {}. Keep one, or export it again",
                files.join(", ")
            )),
            Place::Gone => problems.push(
                "it is nowhere in the project. Export it again, or take its record away".to_owned(),
            ),
            Place::Piece(piece) => problems.push(format!(
                "its piece {piece} was changed since it was exported: it is left"
            )),
        }
        Self {
            file,
            record: export.record_path(),
            script: export.script.clone(),
            variant: export.variant.as_ref().map(|it| format!("{it}{ENDING}")),
            state,
            written: false,
            moved_from,
            problem: (!problems.is_empty()).then(|| problems.join(". ")),
            removed: Vec::new(),
            error: None,
            is_unreadable: false,
        }
    }

    /// The worst of what is left. A file that is to be looked at is an error, not one that a command
    /// brings up to date.
    fn code(&self) -> Code {
        if self.is_unreadable || (self.error.is_none() && self.problem.is_some()) {
            Code::Unreadable
        } else if self.error.is_some() || self.state != State::UpToDate {
            Code::ModelErrors
        } else {
            Code::Done
        }
    }

    fn line(&self) -> Option<String> {
        let removed = self.removed.iter();
        let removed = removed.map(|it| format!("{}: no longer used, taken away\n", shown(it)));
        let removed: String = removed.collect();
        let mut line = match self.state {
            _ if self.error.is_some() => "error: ",
            State::UpToDate if self.written => "written: ",
            State::OutOfDate => "out of date: ",
            _ if self.problem.is_some() => "warning: ",
            _ if self.moved_from.is_some() => "moved: ",
            _ if removed.is_empty() => return None,
            _ => return Some(removed),
        }
        .to_owned();
        line.push_str(&self.file);
        if let Some(from) = &self.moved_from {
            line.push_str(&format!(", which was {from}"));
        }
        if let Some(error) = &self.error {
            match error.place() {
                place if place.is_empty() => {}
                place => line.push_str(&format!(": {place}")),
            }
            line.push_str(&format!(": {}", error.message()));
        } else if let Some(problem) = &self.problem {
            line.push_str(&format!(": {problem}"));
        }
        Some(format!("{removed}{}\n", shown(&line)))
    }
}

/// Those of the project of a folder.
fn all(options: &Options, json: bool) -> Result<Code, Failure> {
    let path = options.folder.as_deref().unwrap_or(Path::new("."));
    let folder = listable(options.folder.as_deref())?;
    let of_records = |error: KeptError| {
        let records = Path::new(exports::EXPORTS);
        let kind = "not_understood";
        Failure::of_kind(Code::Unreadable, kind, Some(records), error.to_string())
    };
    let exports = Exports::of(&folder).map_err(of_records)?;
    let listed = exports.list().map_err(of_records)?;
    let checked = exports.check(&listed);
    let both = || listed.exports.iter().zip(&checked);
    let mut entries: Vec<Entry> = both().map(|(it, checked)| Entry::of(it, checked)).collect();

    let mut not_run = None;
    if !options.check {
        // One that is not as it was written may be what a cut left: made again, it is the same.
        let is_to_make = |checked: &Checked| {
            let place = &checked.place;
            checked.is_current == Ok(false)
                && matches!(place, Place::There | Place::Moved(_) | Place::Changed)
        };
        let to_make: Vec<&Export> = both()
            .filter(|(_, checked)| is_to_make(checked))
            .map(|(export, _)| export)
            .collect();
        let has_scripts = !to_make.is_empty();
        match has_scripts.then(|| trust::of_folder(&folder, options.trust)) {
            Some(Err(why)) => not_run = Some((to_make, why)),
            trusted => {
                let trusted = trusted.and_then(Result::ok);
                for ((export, checked), entry) in both().zip(&mut entries) {
                    if let Some(trusted) = trusted.as_ref().filter(|_| is_to_make(checked)) {
                        write_again(&exports, trusted, &folder, path, export, entry);
                    } else if entry.moved_from.is_some() && entry.state == State::UpToDate {
                        let followed = exports.follow(export, &entry.file);
                        if let Err(error) = followed {
                            entry.fail(refused(Path::new(&entry.record), &error));
                        }
                    }
                }
            }
        }
    }
    let not_run = not_run.map(|(exports, why)| {
        let mut scripts: Vec<String> = exports.iter().map(|it| it.script.clone()).collect();
        scripts.sort();
        scripts.dedup();
        (why.words(scripts.len()), scripts, why.why)
    });
    let (not_run_words, scripts_not_run) = match not_run {
        Some((words, scripts, why)) => (Some(words), Some(NotRun { scripts, why })),
        None => (None, None),
    };
    Ok(end(
        &exports,
        &listed,
        entries,
        not_run_words,
        scripts_not_run,
        json,
    ))
}

impl Entry {
    fn fail(&mut self, failure: Failure) {
        self.is_unreadable = failure.is_unreadable();
        self.error = Some(failure.into_error());
    }
}

fn write_again(
    exports: &Exports,
    trusted: &Trusted,
    folder: &Folder,
    path: &Path,
    export: &Export,
    entry: &mut Entry,
) {
    // As it is found from the current folder, for who reads the messages.
    let whole = exports.root().join(&export.script);
    let given = match whole.strip_prefix(folder.root()) {
        Ok(inside) if path == Path::new(".") => inside.to_owned(),
        Ok(inside) => path.join(inside),
        Err(_) => whole.clone(),
    };
    let done = || {
        let script = trusted.script(&whole);
        let script = script.map_err(|error| Failure::unreadable(&given, error.to_string()))?;
        let variant = export.variant.as_ref().map(|it| format!("{it}{ENDING}"));
        let making = Making::of(export.settings.clone(), export.detail);
        let asked = Asked {
            model: &given,
            folder: None,
            making: &making,
            variant: variant.as_deref(),
            trial: false,
        };
        let opened = asked.open_script(&Script::of(script, &given))?;
        let made = Made::of(exports, &asked, &opened, export.pieces())?;
        let written = made.write(exports, &opened, &entry.file, Some(export.clone()));
        let written = written.map_err(|error| refused(Path::new(&entry.file), &error))?;
        for left in &written.left {
            let what = "it is no longer used, and was changed since it was written: it is left";
            output::message_line("warning", Some(left), None, what);
        }
        let mut lost = made.lost;
        lost.extend(written.lost);
        say(&given, &made.findings, &lost);
        Ok(written.removed)
    };
    match done() {
        Ok(removed) => {
            entry.state = State::UpToDate;
            entry.written = true;
            entry.problem = None;
            entry.removed = removed;
        }
        Err(failure) => entry.fail(failure),
    }
}

/// Says what was found and done.
fn end(
    exports: &Exports,
    listed: &Listed,
    entries: Vec<Entry>,
    not_run_words: Option<String>,
    scripts_not_run: Option<NotRun>,
    json: bool,
) -> Code {
    let count = |is_it: &dyn Fn(&Entry) -> bool| entries.iter().filter(|it| is_it(it)).count();
    let counts = Counts {
        exports: entries.len(),
        up_to_date: count(&|it| it.state == State::UpToDate),
        out_of_date: count(&|it| it.state == State::OutOfDate),
        unknown: count(&|it| it.state == State::Unknown),
        written: count(&|it| it.written),
    };
    let unread_records: Vec<UnreadRecord> = match Folder::open(exports.root()) {
        Ok(root) => {
            let unread = listed.unread.iter().map(|(path, why)| UnreadRecord {
                file: facts::relative(&root, path),
                message: why.to_string(),
            });
            unread.collect()
        }
        Err(_) => Vec::new(),
    };
    let is_all_read = listed.unread.is_empty() && !listed.cut;
    let codes = entries.iter().map(Entry::code);
    let codes = codes.chain((!is_all_read).then_some(Code::Unreadable));
    let code = codes.max_by_key(|code| *code as u8).unwrap_or(Code::Done);

    if json {
        for entry in &entries {
            if let Some(error) = &entry.error {
                error.say();
            } else if let Some(problem) = &entry.problem {
                output::message_line("warning", Some(&entry.file), None, problem);
            }
        }
        for unread in &unread_records {
            output::message_line("warning", Some(&unread.file), None, &unread.message);
        }
        if let Some(words) = &not_run_words {
            output::message_line("warning", None, None, &format!("not run: {words}"));
        }
        let reports = Reports {
            project: exports.root().display().to_string(),
            exports: entries,
            counts,
            unread_records,
            complete: is_all_read,
            scripts_not_run,
        };
        return output::print_document(&reports, code);
    }

    let mut text: String = entries.iter().filter_map(Entry::line).collect();
    for UnreadRecord { file, message } in &unread_records {
        text.push_str(&format!("warning: {}: {}\n", shown(file), shown(message)));
    }
    if listed.cut {
        text.push_str(&format!(
            "not seen: there are too many records in {}\n",
            exports::EXPORTS
        ));
    }
    if let Some(words) = &not_run_words {
        text.push_str(&format!("not run: {}\n", shown(words)));
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&match counts.exports {
        0 => "no export in the project\n".to_owned(),
        all => {
            let mut said = vec![format!("{} up to date", counts.up_to_date)];
            if counts.written > 0 {
                said[0].push_str(&format!(" ({} written now)", counts.written));
            }
            said.push(format!("{} out of date", counts.out_of_date));
            if counts.unknown > 0 {
                said.push(format!("{} that nobody can tell", counts.unknown));
            }
            let noun = if all == 1 { "export" } else { "exports" };
            format!("{all} {noun}: {}\n", said.join(", "))
        }
    });
    output::print(&text, code)
}
