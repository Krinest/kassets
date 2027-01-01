//! `ka export`: the model of a script in a GLB or an FBX, with a record of what it was made from, and
//! the exports of a project that are out of date.

use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::export::{self, Seen};
use kassets_core::exports::{
    self, Checked, Export, ExportError, Exports, Inputs, KeptError, Listed, Origin, Place, ToWrite,
    Written,
};
use kassets_core::facts::{self, Facts};
use kassets_core::glb::{self, WriteError};
use kassets_core::motions::Clip;
use kassets_core::scripts::{SCRIPT, is_script};
use kassets_core::solids::grouped;
use kassets_core::times;
use kassets_core::trust::Trusted;
use kassets_core::{Finding, Folder, Limits, changes::Places, fbx, is_fbx, is_model, zones};
use kassets_script::Shown;
use serde::Serialize;

use crate::asked::{Asked, Making, Opened};
use crate::clips::{self, Clips, Unwritten};
use crate::engine;
use crate::inspect::{counted, not_misnamed};
use crate::named::{ENDING, Named};
use crate::output::{self, Code, Failure, shown};
use crate::picture::{self, Beside, Runs};
use crate::planned;
use crate::script::Script;
use crate::tried::TriedFacts;
use crate::trust;
use crate::validate::listable;
use crate::variants;

#[derive(Args)]
pub struct Options {
    /// The script, which is run. With `--engine`, as many as are asked for
    #[arg(value_name = "MODEL", required_unless_present = "all")]
    models: Vec<PathBuf>,
    /// The folder files may be read from [default: the project of the script]. With `--all`, a folder
    /// of the project [default: the current one]
    #[arg(long)]
    folder: Option<PathBuf>,
    /// The file to write, `.glb` or `.fbx`. The pictures of an FBX go beside it: in `textures` in the
    /// folder of the models that `kassets.toml` names, else in `<name>_textures` [default: in that
    /// folder of the models, or else beside the script, with its name and the one of the variant]
    #[arg(long, value_name = "FILE")]
    to: Option<PathBuf>,
    #[command(flatten)]
    making: Making,
    /// With a variant of the script, by its name or by its file
    #[arg(long, value_name = "NAME OR FILE", allow_hyphen_values = true)]
    variant: Option<String>,
    /// Write again all the exports of the project that are out of date
    #[arg(long, conflicts_with_all = ["models", "to", "settings", "piece_variants", "detail", "variant"])]
    all: bool,
    /// With `--all`, only say which are out of date: no script is run and nothing is written. The exit
    /// code is 1 when there is one
    // A model that is given makes clap forget that `--all` is required.
    #[arg(long, requires = "all", conflicts_with = "models")]
    check: bool,
    /// With `--all`, only say what an engine would get, why, and what is new or changed: the scripts of
    /// what it always gets are run, and nothing is written
    #[arg(long, requires = "all", conflicts_with_all = ["check", "models"])]
    plan: bool,
    /// With `--all`, run the scripts this time, whether the project is trusted or not
    #[arg(long, requires = "all", conflicts_with_all = ["check", "models"])]
    trust: bool,
    /// Write what an engine needs of the scripts, as their files write them, and of all that they
    /// place: in the folder that `[engine]` names in `kassets.toml` [default: `kassets/build`]. With
    /// `--all`, of all that `ka engine set` says that an engine always gets
    #[arg(long, conflicts_with_all = ["check", "to", "settings", "piece_variants", "detail", "variant"])]
    engine: bool,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    if options.plan {
        return planned::run(options.folder.as_deref(), options.trust, json);
    }
    if options.engine && options.all {
        return engine::run_all(options.folder.as_deref(), options.trust, json);
    }
    if options.engine {
        return engine::run(&options.models, options.folder.as_deref(), json);
    }
    match &options.models[..] {
        [] => all(options, json),
        [model] => one(options, model, json),
        [_, other, ..] => {
            let what = "one script is exported at a time: several of them go with --engine";
            Err(Failure::usage_of(other, what))
        }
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
    /// False when the file and its record were as they are already.
    written: bool,
    /// The names of the parts that the file of before had, and this one has not.
    parts_gone: Vec<String>,
    /// Those of the model, as `inspect` says them.
    findings: Vec<Finding>,
    /// What the file does not hold as the model does.
    lost: Vec<String>,
}

fn one(options: &Options, model: &Path, json: bool) -> Result<Code, Failure> {
    // All that is wrong in the command is said before the script is run.
    not_misnamed(model)?;
    if !is_script(model) {
        let what = "only the model of a script is exported: this file is one already";
        return Err(Failure::usage_of(model, what));
    }
    if options.making.has_zones() {
        // The record of the export could not say it, and the next one would be without it.
        let what = "a zone is exported with the variant that holds it, and not with --set";
        return Err(Failure::usage(what));
    }
    if let Some(to) = &options.to {
        exports::check_format(to).map_err(|error| refused(to, &error))?;
    }
    let script = Script::named(model, options.folder.as_deref())?;
    let exports = Exports::of(script.folder()).map_err(|error| not_kept(model, &error))?;
    let to = match &options.to {
        Some(to) => Some(exports.file_at(to).map_err(|error| refused(to, &error))?),
        None => None,
    };
    let asked = Asked {
        model,
        folder: options.folder.as_deref(),
        making: &options.making,
        variant: options.variant.as_deref(),
        trial: false,
    };
    let opened = asked.open_script(&script)?;
    let tried = TriedFacts::of(&opened);
    if !tried.is_empty() {
        // Its record could not say it, as for a zone. The script was run to give the line to write.
        let lines = tried.iter().map(TriedFacts::line);
        let lines = lines.collect::<Vec<_>>().join(", and ");
        let what = format!("a piece is tried, and not exported: write {lines}");
        return Err(Failure::usage_of(model, what));
    }
    let made = Made::of(&exports, &asked, (&script, &opened))?;
    // With a table that is not understood, a model that has volumes is refused: as points, they would
    // be lost.
    let volumes = exports.volumes_of(&made.seen.model);
    let volumes = volumes.map_err(|error| refused(model, &error))?;
    if volumes == glb::Volumes::Meshes
        && let Some((at, what)) = made.seen.model.same_volumes()
    {
        let error = ExportError::Model(WriteError::Model(what));
        let before = made.seen.became.iter().position(|it| *it == Some(at));
        return Err(match before.and_then(|before| line_of(&opened, before)) {
            Some((script, line)) => refused(&script, &error).on_line(Some(line)),
            None => refused(model, &error),
        });
    }

    let mut lost = made.lost.clone();
    let mut parts_gone = Vec::new();
    let (file, record, is_unchanged) = if let (Some(None), Some(to)) = (&to, &options.to) {
        let written = times::spent(times::WRITTEN, || {
            if is_fbx(to) {
                fbx::write_beside(
                    &made.seen.model,
                    to,
                    false,
                    volumes,
                    &made.beside,
                    &made.clips,
                )
            } else {
                let options = glb::Options {
                    volumes,
                    ..glb::Options::default()
                };
                glb::write_beside(&made.seen.model, to, &options, &made.beside, &made.clips)
            }
        });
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
                file.map_err(|error| refused(model, &error))?
            }
        };
        let target = exports.target(&made.origin, &file, is_named);
        let (at, before) = target.map_err(|error| refused(Path::new(&file), &error))?;
        let written = || exports.write_moving(&made.origin, &at, before.as_ref(), made.to_write());
        let written = times::spent(times::WRITTEN, written);
        let written = written.map_err(|error| refused(Path::new(&file), &error))?;
        let Written {
            export,
            is_unchanged,
            lost: of_file,
            undo: _,
            parts_gone: gone,
        } = written;
        lost.extend(of_file);
        say_gone(&export.file, &gone);
        parts_gone = gone;
        // Said once, when the model goes in the folder of the models.
        if !is_named && before.is_none() {
            for before in exports.elsewhere(&made.origin, &export.file) {
                let what = format!(
                    "an export of before of the same script, which stays where it is: the next ones \
                     go to {}",
                    export.file
                );
                output::message_line("warning", Some(&before), None, &what);
            }
        }
        let record = export.record_path();
        (export.file, Some(record), is_unchanged)
    };

    say(model, &made.findings, &lost);
    if record.is_none() {
        let what = "it is out of the project: no record says what it was made from, and nothing will \
                    say that it is out of date";
        output::message_line("warning", Some(&file), None, what);
    }
    let mut line = match (&record, is_unchanged) {
        (Some(record), false) => format!("{}: written, {} says it\n", shown(&file), shown(record)),
        (_, true) => format!("{}: up to date already\n", shown(&file)),
        (None, _) => format!("{}: written\n", shown(&file)),
    };
    if !opened.clips && !opened.motions.is_empty() {
        line.push_str(clips::NONE_ASKED);
        line.push('\n');
    }
    if !json {
        return Ok(output::print(&line, Code::Done));
    }
    let report = Report {
        file,
        record,
        project: exports.root().display().to_string(),
        variant: opened.variant.clone().map(Named::from),
        written: !is_unchanged,
        parts_gone,
        findings: made.findings,
        lost,
    };
    Ok(output::print_document(&report, Code::Done))
}

/// The script and the line that made a part of the model, before its changes, when they are known.
pub(crate) fn line_of(opened: &Opened, part: usize) -> Option<(PathBuf, u32)> {
    let lines = opened.lines.as_ref()?;
    // The innermost first: the call that made it.
    let line = *lines.of_part(part).next()?.first()?;
    let script = lines.scripts().get(line.script as usize)?;
    Some((script.path.clone(), line.line))
}

/// The model of a script as it is written.
struct Made {
    origin: Origin,
    seen: Seen,
    /// What goes beside the file: the distances of one picture.
    beside: Beside,
    clips: Vec<Clip>,
    findings: Vec<Finding>,
    lost: Vec<String>,
}

impl Made {
    /// What is not right in the changes is said on the error output.
    fn of(
        exports: &Exports,
        asked: &Asked,
        (script, opened): (&Script, &Opened),
    ) -> Result<Self, Failure> {
        let settings = asked.making.given(&opened.settings);
        let detail = asked.making.detail();
        // The settings that share its picture are run first: it is made from what they read too.
        let run = |asked: &kassets_script::Asked| script.run(asked);
        let runs = Runs::of((opened.picture, &opened.sharing), detail, run);
        let files: Vec<PathBuf> = opened.used.iter().chain(&opened.missing).cloned().collect();
        let files = match &runs {
            Some(runs) => runs.files.after(files),
            None => files,
        };
        let inputs = Inputs {
            script: &opened.real,
            variant: opened.variant.as_ref(),
            settings: &settings,
            detail,
            files: &files,
        };
        // First: what changes while the pictures are read is then seen.
        let origin = exports.origin(&inputs);
        let origin = origin.map_err(|error| refused(asked.model, &error))?;
        let clips = match &opened.run_with {
            Some(run_with) if opened.clips => clips_of(asked, script, (opened, run_with))?,
            _ => Clips::default(),
        };
        let origin = clips.origin(origin, exports, &inputs);
        let origin = origin.map_err(|error| refused(asked.model, &error))?;
        if !origin.elsewhere.is_empty() {
            let what = match origin.elsewhere.len() {
                1 => "1 of its textures is out of the project: nothing will say that it changed"
                    .to_owned(),
                count => format!(
                    "{} of its textures are out of the project: nothing will say that they changed",
                    grouped(count as u64)
                ),
            };
            asked.warn(&what);
        }

        let findings = Facts::of(asked.model, &opened.reading, &opened.folder)?.findings;
        let (seen, beside) = match runs {
            Some(runs) => times::spent(times::PREPARED, || in_picture(asked, opened, runs))?,
            None => {
                let mut seen = seen(asked, opened)?;
                if !opened.numbers.is_empty() {
                    seen.lost.push(picture::NO_NUMBERS.to_owned());
                }
                if picture::has_sign_with_alpha(&opened.signs) {
                    seen.lost.push(picture::NO_ALPHA.to_owned());
                }
                (seen, Beside::new())
            }
        };
        let mut lost = seen.lost.clone();
        lost.extend(clips::left_out(&opened.made_of, &opened.folder));
        Ok(Self {
            origin,
            lost,
            clips: clips.in_file(&seen.became),
            seen,
            beside,
            findings,
        })
    }

    fn to_write(&self) -> ToWrite<'_> {
        (&self.seen.model, &self.beside, &self.clips)
    }
}

/// The movements of a script, noted from its model as it was asked. One that is refused refuses the
/// export.
fn clips_of(
    asked: &Asked,
    script: &Script,
    (opened, run_with): (&Opened, &kassets_script::Asked),
) -> Result<Clips, Failure> {
    let (rest, _) = script
        .run(run_with)
        .map_err(|error| script.failure(error))?;
    // The clips are of the parts of this run, by their rank.
    let (now, before) = (&rest.reading.model.parts, &opened.reading.model.parts);
    let mut both = now.iter().zip(before);
    if now.len() != before.len() || !both.all(|(a, b)| (&a.name, a.parent) == (&b.name, b.parent)) {
        let what = "it changed while it was exported: export it again";
        let model = Some(asked.model);
        return Err(Failure::of_kind(
            Code::ModelErrors,
            "not_written",
            model,
            what,
        ));
    }
    let clips = Clips::of_script(script, &rest, run_with);
    clips.map_err(|why| not_noted(asked, &why))
}

/// A movement that is refused is an error of the model, with its sentence.
pub(crate) fn not_noted(asked: &Asked, why: &Unwritten) -> Failure {
    let what = match why {
        Unwritten::Refused(what) => what,
        Unwritten::Stopped => "it was stopped",
    };
    Failure::of_kind(Code::ModelErrors, "motion_refused", Some(asked.model), what)
}

/// The model with its changes in its one picture, as a file holds it, and what goes beside it. The
/// parts that they say and that are gone are said on the error output.
fn in_picture(asked: &Asked, opened: &Opened, runs: Runs) -> Result<(Seen, Beside), Failure> {
    let model = &opened.reading.model;
    let places = Places::of(model);
    for gone in variants::gone(model, &places, &opened.known, &opened.changes) {
        asked.warn(&variants::line(&gone));
    }
    let shown = Shown {
        model,
        made_of: &opened.made_of,
        settings: &opened.settings,
        numbers: &opened.numbers,
        signs: &opened.signs,
    };
    let name = opened
        .real
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let seen = runs.seen(shown, &name, &opened.changes, &opened.folder, &|| true);
    seen.map_err(|why| Failure::of_kind(Code::ModelErrors, "not_written", Some(asked.model), why))
}

/// The model with its changes, as a file holds it. The parts that they say and that are gone are said
/// on the error output.
pub(crate) fn seen(asked: &Asked, opened: &Opened) -> Result<Seen, Failure> {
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
    let mut seen = seen.map_err(|error| refused(asked.model, &ExportError::Model(error)))?;
    seen.say_labels(&opened.made_of);
    Ok(seen)
}

/// The parts that a file no longer has, which an engine may have given something by their names.
fn say_gone(file: &str, gone: &[String]) {
    for name in gone {
        let what = format!(
            "the part \"{name}\" is no longer in it: what an engine gave it by its name is lost"
        );
        output::message_line("warning", Some(file), None, &what);
    }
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
        ExportError::Models(_) => (Code::Unreadable, "not_understood"),
        // Another name is to be given, or a file to be taken away.
        ExportError::Format(_)
        | ExportError::Taken(_)
        | ExportError::Foreign(_)
        | ExportError::NotAsWritten(_)
        | ExportError::Picture(_)
        | ExportError::Same(..)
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
    /// Whose file is gone, or is not as it was written.
    to_look_at: usize,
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
pub(crate) enum State {
    UpToDate,
    OutOfDate,
    /// Its file is gone, or is not as it was written, or its record names a script of before: somebody
    /// has to look at it, whatever its script.
    ToLookAt,
    /// What it was made from is not there.
    Unknown,
}

/// An export, once what could be done of it is done. Its paths go from the root of the project.
#[derive(Serialize)]
pub(crate) struct Entry {
    /// Where it is: when it was moved, where it is now.
    pub(crate) file: String,
    record: String,
    script: String,
    /// The name of its file.
    variant: Option<String>,
    pub(crate) state: State,
    /// Whether the file was written now.
    written: bool,
    /// Where its record said it was, when it was moved.
    moved_from: Option<String>,
    /// What is to be looked at by somebody.
    pub(crate) problem: Option<String>,
    /// The names of the parts that the file of before had, and the one written now has not.
    parts_gone: Vec<String>,
    /// Why it could not be made or written again.
    error: Option<output::Error>,
    #[serde(skip)]
    is_unreadable: bool,
    /// Whether its script has the name of before of a model: it is not made again.
    #[serde(skip)]
    is_renamed: bool,
}

/// What is to be done for an export whose script is a model by its name of before 1.4. Nothing for another.
fn renamed(root: &Path, export: &Export) -> Option<String> {
    let script = &export.script;
    let path = root.join(script);
    if is_script(&path) {
        return None;
    }
    let right = Path::new(script).with_extension(SCRIPT);
    let is_there = root.join(&right).is_file();
    let right = right.to_string_lossy();
    if is_there {
        Some(format!(
            "its record says {script}, and a model is a .kasset file: write {right} in {}",
            export.record_path()
        ))
    } else {
        path.is_file().then(|| {
            format!(
                "its script is {script}, and a model is a .kasset file: rename it to {right}, then say so in {}",
                export.record_path()
            )
        })
    }
}

impl Entry {
    fn of(root: &Path, export: &Export, checked: &Checked) -> Self {
        let renamed = renamed(root, export);
        let is_renamed = renamed.is_some();
        let mut problems = Vec::from_iter(renamed);
        if let Err(why) = &checked.is_current
            && !is_renamed
        {
            // The new name says it all.
            problems.push(format!("nobody can tell whether it is up to date: {why}"));
        }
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
        }
        // A file that is gone is not up to date, whatever its script: the window counts from here.
        let state = match &checked.is_current {
            Err(_) => State::Unknown,
            _ if !problems.is_empty() => State::ToLookAt,
            Ok(true) => State::UpToDate,
            Ok(false) => State::OutOfDate,
        };
        Self {
            file,
            record: export.record_path(),
            script: export.script.clone(),
            variant: export.variant.as_ref().map(|it| format!("{it}{ENDING}")),
            state,
            written: false,
            moved_from,
            problem: (!problems.is_empty()).then(|| problems.join(". ")),
            parts_gone: Vec::new(),
            error: None,
            is_unreadable: false,
            is_renamed,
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
        let mut line = match self.state {
            _ if self.error.is_some() => "error: ",
            State::UpToDate if self.written => "written: ",
            State::OutOfDate => "out of date: ",
            _ if self.problem.is_some() => "warning: ",
            _ if self.moved_from.is_some() => "moved: ",
            _ => return None,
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
        Some(format!("{}\n", shown(&line)))
    }
}

/// What `--all` and `--check` say of each export of a list, in its order: the order they are made in.
/// Nothing is run nor written.
pub(crate) fn entries(exports: &Exports, listed: &Listed, checked: &[Checked]) -> Vec<Entry> {
    let both = listed.exports.iter().zip(checked);
    both.map(|(it, checked)| Entry::of(exports.root(), it, checked))
        .collect()
}

impl Entry {
    /// Whether `--all` makes it again. One that is not as it was written may be what a cut left: made
    /// again, it is the same.
    pub(crate) fn is_to_make(&self, checked: &Checked) -> bool {
        let place = &checked.place;
        !self.is_renamed
            && checked.is_current == Ok(false)
            && matches!(place, Place::There | Place::Moved(_) | Place::Changed)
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
    times::making(|| "the exports".to_owned());
    let checked = times::spent(times::READ, || exports.check(&listed));
    let both = || listed.exports.iter().zip(&checked);
    let mut entries = entries(&exports, &listed, &checked);

    let mut not_run = None;
    if !options.check {
        let is_to_make = |checked: &Checked, entry: &Entry| entry.is_to_make(checked);
        let to_make: Vec<&Export> = both()
            .zip(&entries)
            .filter(|((_, checked), entry)| is_to_make(checked, entry))
            .map(|((export, _), _)| export)
            .collect();
        let has_scripts = !to_make.is_empty();
        match has_scripts.then(|| trust::of_folder(&folder, options.trust)) {
            Some(Err(why)) => not_run = Some((to_make, why)),
            trusted => {
                let trusted = trusted.and_then(Result::ok);
                for ((export, checked), entry) in both().zip(&mut entries) {
                    if let Some(trusted) = trusted.as_ref().filter(|_| is_to_make(checked, entry)) {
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
        let script = Script::of(script, &given);
        let opened = asked.open_script(&script)?;
        let made = Made::of(exports, &asked, (&script, &opened))?;
        let written =
            || exports.write_moving(&made.origin, &entry.file, Some(export), made.to_write());
        let written = times::spent(times::WRITTEN, written);
        let written = written.map_err(|error| refused(Path::new(&entry.file), &error))?;
        let mut lost = made.lost;
        lost.extend(written.lost);
        say(&given, &made.findings, &lost);
        say_gone(&entry.file, &written.parts_gone);
        Ok(written.parts_gone)
    };
    match done() {
        Ok(gone) => {
            entry.state = State::UpToDate;
            entry.written = true;
            entry.problem = None;
            entry.parts_gone = gone;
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
        to_look_at: count(&|it| it.state == State::ToLookAt),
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
            let mut said = vec![format!("{} up to date", grouped(counts.up_to_date as u64))];
            if counts.written > 0 {
                said[0].push_str(&format!(
                    " ({} written now)",
                    grouped(counts.written as u64)
                ));
            }
            said.push(format!(
                "{} out of date",
                grouped(counts.out_of_date as u64)
            ));
            // In the words of the window, which lists both under `To look at`.
            let look = counts.to_look_at + counts.unknown;
            if look > 0 {
                let mut words = format!("{} to look at", grouped(look as u64));
                if counts.unknown > 0 {
                    let unknown = grouped(counts.unknown as u64);
                    words.push_str(&format!(" ({unknown} that nobody can tell)"));
                }
                said.push(words);
            }
            let noun = if all == 1 { "export" } else { "exports" };
            format!("{} {noun}: {}\n", grouped(all as u64), said.join(", "))
        }
    });
    output::print(&text, code)
}
