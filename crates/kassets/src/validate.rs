//! `ka validate`: whether a model, or every model of a folder, can be used.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::iter;
use std::mem;
use std::path::{Path, PathBuf};
use std::slice;

use kassets_core::categories::Categories;
use kassets_core::changes::{Known, Places};
use kassets_core::facts::{self, Facts, Memory};
use kassets_core::fixings::HANGS;
use kassets_core::folder::Models;
use kassets_core::layout::Signs;
use kassets_core::limits::{Kind, ModelLimits, ProjectLimits};
use kassets_core::project::{self, Modules, ProjectError};
use kassets_core::scripts::is_script;
use kassets_core::sizes::Sizes;
use kassets_core::solids::grouped;
use kassets_core::times;
use kassets_core::{Finding, FindingKind, Folder, Limits, Sources, read_with_sources};
use kassets_render::memory;
use serde::Serialize;

use crate::inspect::{counted, open, triangles};
use crate::named::{giving_back, leads_to, typed, typed_path};
use crate::output::{self, Code, Failure, shown};
use crate::script::Script;
use crate::tries::{self, Broken, Tried};
use crate::trust::{self, NotTrusted};
use crate::variants::{self, OfFolder, Unread, WithoutModel};

/// The most lines of a list that may hold thousands, and of what is said of a model: beyond, only their number
/// is said.
const MOST_LINES: usize = 40;

/// The most lines for what is of one kind in a model, before how many more there are.
const MOST_OF_KIND: usize = 5;

/// The most helpers that are named on their line.
const MOST_NAMES: usize = 5;

/// The document of the command, which the window copies too.
#[derive(Serialize)]
pub struct Validation<M> {
    /// By path.
    pub models: Vec<M>,
    pub counts: Counts,
    /// Whether every folder was looked into.
    pub complete: bool,
    /// Why the sizes corrected in `kassets.toml` are not known.
    pub not_corrected: Option<String>,
    /// Why the limits in `kassets.toml` are not known.
    pub not_judged: Option<String>,
    /// Why the materials left out in `kassets.toml` are not known.
    pub not_left_out: Option<String>,
    /// Why the modules in `kassets.toml` are not known.
    pub modules_not_known: Option<String>,
    /// The files of variants that are not understood.
    pub unread_variants: Vec<Unread>,
    /// The variants, and the other files, that name a model that is not there any more.
    pub without_model: Vec<WithoutModel>,
    /// None when every script could run, or when there is none.
    pub scripts_not_run: Option<NotRun>,
    /// The helpers of the folder, which are not checked: a helper gives no model. From the opened
    /// folder, by path, without those of `misnamed`.
    pub helpers: Vec<String>,
    /// The files that are named as no model, and are meant to be one.
    pub misnamed: Vec<Misnamed>,
}

/// A file that is meant to be a model, and is not named as one: a helper that ends with
/// `return ka.model(…)`, or a file in `.kassets`. Nothing renames it.
#[derive(Clone, Serialize)]
pub struct Misnamed {
    /// From the opened folder.
    pub file: String,
    /// The name it is to have, in the same folder.
    pub name: String,
}

/// The scripts of a project that is not trusted.
#[derive(Serialize)]
pub struct NotRun {
    /// From the opened folder, by path.
    pub scripts: Vec<String>,
    /// The root of the project, a whole path.
    pub project: String,
    /// Beyond that nobody said that it is trusted.
    pub why: Option<String>,
}

#[derive(Serialize)]
pub struct Checked {
    /// From the opened folder.
    pub model: String,
    pub error: Option<output::Error>,
    pub findings: Vec<Finding>,
    /// As for `inspect`, and so are the three that follow. None with an error.
    pub triangles: Option<usize>,
    pub unique_triangles: Option<usize>,
    pub meshes: Option<usize>,
    pub memory_bytes: Option<Memory>,
    /// How many times a script was run with other settings. None for a file.
    pub tried: Option<usize>,
    /// The settings, and the variants, that give no model.
    pub broken: Vec<Broken>,
}

impl Checked {
    /// With the facts that the findings are about.
    pub fn of(model: String, checked: Result<Found, Failure>) -> (Self, Facts) {
        let (error, found) = match checked {
            Ok(found) => (None, found),
            Err(failure) => (Some(failure.into_error()), Found::default()),
        };
        let mut findings = found.findings;
        // It is said once for all the models.
        findings.retain(|finding| finding.kind != FindingKind::NotLeftOut);
        // What makes the model wrong is read first.
        findings.sort_by_key(|finding| !finding.kind.is_error());
        let facts = found.facts;
        let is_read = error.is_none();
        let count = |count: usize| is_read.then_some(count);
        let checked = Self {
            model,
            error,
            findings,
            triangles: count(facts.triangles),
            unique_triangles: count(facts.unique_triangles),
            meshes: count(facts.meshes),
            memory_bytes: found.memory,
            tried: found.tried,
            broken: found.broken,
        };
        (checked, facts)
    }

    fn has_errors(&self) -> bool {
        let mut findings = self.findings.iter();
        self.error.is_some()
            || !self.broken.is_empty()
            || findings.any(|finding| finding.kind.is_error())
    }
}

/// What was found in a model that gives something to see.
#[derive(Default)]
pub struct Found {
    findings: Vec<Finding>,
    memory: Option<Memory>,
    /// For a script.
    tried: Option<usize>,
    broken: Vec<Broken>,
    /// What the findings are about. They are not in it.
    facts: Facts,
}

impl From<Tried> for Found {
    fn from(tried: Tried) -> Self {
        Self {
            findings: tried.findings,
            memory: Some(tried.memory),
            tried: Some(tried.count),
            broken: tried.broken,
            facts: tried.facts,
        }
    }
}

/// What a piece put by hand meets ends with the command that says it is right so, a fixing that it undid with
/// the one that gives the piece back, and a setting that its table keeps for nothing with the one that takes it out,
/// when that table is of this `model`. The window has a button for the first two instead. `folder` is the one to give
/// it, without which the script may not run.
fn with_commands(mut found: Found, (model, given): (&str, &Path), folder: Option<&Path>) -> Found {
    for finding in &mut found.findings {
        if !finding.gives_back.is_empty() {
            let command = giving_back(given, folder, &finding.gives_back);
            // It gives the piece back: where the piece hangs comes after.
            let at = finding.what.find(HANGS).unwrap_or(finding.what.len());
            finding.what.insert_str(at, &format!(": {command}"));
        }
    }
    let script = typed_path(given);
    let folder = folder.map(|it| format!(" --folder {}", typed_path(it)));
    let folder = folder.unwrap_or_default();
    for finding in &mut found.findings {
        let Some(dead) = finding.dead.as_deref().filter(|it| it.script == model) else {
            continue;
        };
        // A question ends the sentence already.
        let after = match finding.what.ends_with(['?', '…']) {
            true => " ",
            false => ". ",
        };
        // The name is as the text has it, which nothing checks. `--setting` parts it from its value at the first
        // `=`: such a name is never given back.
        let name = &dead.name;
        if name.contains('=') {
            finding
                .what
                .push_str(&format!("{after}Take it out of the text"));
            continue;
        }
        // What begins with a dash would be taken for an option.
        let sign = if name.starts_with('-') { '=' } else { ' ' };
        let setting = format!("--setting{sign}{}={folder}", typed(name));
        let what = match dead.key.starts_with('-') {
            true => format!("{setting} -- {}", typed(&dead.key)),
            false => format!("{} {setting}", typed(&dead.key)),
        };
        let command = format!("{after}ka place {script} {what} takes it out");
        finding.what.push_str(&command);
    }
    for finding in &mut found.findings {
        let (Some(key), Some(meeting)) = (&finding.object, &finding.meeting) else {
            continue;
        };
        // What begins with a dash would be taken for an option.
        let is_dashed = |it: &str| it.starts_with('-');
        let sign = if is_dashed(&meeting.word) { '=' } else { ' ' };
        let meant = format!("--meant{sign}{}{folder}", typed(&meeting.word));
        let what = match is_dashed(key) {
            true => format!("{meant} -- {}", typed(key)),
            false => format!("{} {meant}", typed(key)),
        };
        let command = format!(". If it is right so: ka place {script} {what}");
        finding.what.push_str(&command);
    }
    found
}

/// Each model counts once, under the worst it has.
#[derive(Default, Serialize)]
pub struct Counts {
    models: usize,
    errors: usize,
    warnings: usize,
    right: usize,
}

impl Counts {
    pub fn add(&mut self, checked: &Checked) {
        self.models += 1;
        *if checked.has_errors() {
            &mut self.errors
        } else if checked.findings.is_empty() {
            &mut self.right
        } else {
            &mut self.warnings
        } += 1;
    }
}

/// `is_trusted` is `--trust`: the scripts of a folder run this time.
pub fn run(
    path: &Path,
    folder: Option<&Path>,
    is_trusted: bool,
    json: bool,
) -> Result<Code, Failure> {
    let unreadable = |error: std::io::Error| Failure::unreadable(path, error.to_string());
    if fs::metadata(path).map_err(unreadable)?.is_dir() {
        if folder.is_some() {
            let what = "--folder goes with a model: a folder given is the opened one";
            return Err(Failure::usage_of(path, what));
        }
        // What cannot be listed would pass for an empty folder.
        fs::read_dir(path).map_err(unreadable)?;
        let (report, rest) = all(path, is_trusted, json)?;
        Ok(report.end(rest))
    } else {
        one(path, folder, json)
    }
}

fn one(path: &Path, folder: Option<&Path>, json: bool) -> Result<Code, Failure> {
    if is_script(path) {
        return one_script(&Script::named(path, folder)?, folder, json);
    }
    let (folder, real) = open(path, folder)?;
    let mut report = Report::new(json);
    let sizes = report.sizes(&folder);
    let allowed = report.limits(&folder, slice::from_ref(&real)).of(0);
    report.left_out(&folder);
    report.modules(&folder);
    let mut of_folder = OfFolder::list(&folder);
    let said = (sizes.as_ref(), &allowed);
    let sources = &mut Sources::default();
    let findings = match check(&folder, path, said, &mut of_folder, sources) {
        // The path given itself: there is nothing to report on.
        Err(failure) if failure.is_unreadable() => return Err(failure),
        checked => checked,
    };
    let triangles = findings.as_ref().ok().map(|found| triangles(&found.facts));
    report.add(facts::relative(&folder, &real), path, findings);
    // The model that is checked is there: none of its variants is without it.
    Ok(report.end(Rest {
        triangles,
        unread: of_folder.unread(),
        ..Rest::default()
    }))
}

/// `given` is the folder that was, if any.
fn one_script(script: &Script, given: Option<&Path>, json: bool) -> Result<Code, Failure> {
    let folder = script.folder();
    let mut report = Report::new(json);
    report.folder = given.map(Path::to_owned);
    let file = script.path().to_owned();
    let allowed = report.limits(folder, slice::from_ref(&file)).of(0);
    report.left_out(folder);
    let modules = report.modules(folder);
    let mut of_folder = OfFolder::list(folder);
    let found = match tries::check(script, &allowed, modules, &mut of_folder, tries::LONGEST) {
        Err(failure) if failure.is_unreadable() => return Err(failure),
        checked => checked.map(Found::from),
    };
    let name = facts::relative(folder, script.path());
    let triangles = found.as_ref().ok().map(|found| triangles(&found.facts));
    report.add(name, script.given(), found);
    Ok(report.end(Rest {
        triangles,
        unread: of_folder.unread(),
        ..Rest::default()
    }))
}

/// What there is to say beside the models.
#[derive(Default)]
struct Rest {
    /// What was not looked into.
    unseen: Vec<String>,
    unread: Vec<Unread>,
    without_model: Vec<WithoutModel>,
    /// The scripts that were not run.
    not_run: Option<(Vec<String>, NotTrusted)>,
    /// The helpers.
    helpers: Vec<String>,
    misnamed: Vec<Misnamed>,
    /// Those of a model that is checked alone, in words: in a folder, only JSON says them.
    triangles: Option<String>,
}

/// Every model of a folder, one in memory at a time.
fn all(path: &Path, is_trusted: bool, json: bool) -> Result<(Report, Rest), Failure> {
    let folder = Folder::open(path).map_err(|e| Failure::unreadable(path, e.to_string()))?;
    let found = folder.models_and_scripts();
    // It is not asked for a folder without a script.
    let has_scripts = found.files.iter().any(|file| is_script(file));
    let trusted = has_scripts.then(|| trust::of_folder(&folder, is_trusted));
    let mut not_run = Vec::new();
    let mut report = Report::new(json);
    let sizes = report.sizes(&folder);
    let limits = report.limits(&folder, &found.files);
    report.left_out(&folder);
    let modules = report.modules(&folder);
    let root = project::root_of(&folder);
    let mut of_folder = OfFolder::list(&folder);
    for (at, file) in found.files.iter().enumerate() {
        let name = facts::relative(&folder, file);
        let given = path.join(&name);
        let checked = if !is_script(file) {
            let said = (sizes.as_ref(), &limits.of(at));
            let sources = &mut Sources::default();
            let checked = check(&folder, file, said, &mut of_folder, sources);
            checked.map_err(|failure| failure.of(&given))
        } else if let Some(Ok(trusted)) = &trusted {
            let script = trusted.script(file);
            let script = script.map_err(|error| Failure::unreadable(&given, error.to_string()));
            script.and_then(|script| {
                let script = Script::of(script, &given);
                let allowed = limits.of(at);
                tries::check(&script, &allowed, modules, &mut of_folder, tries::LONGEST)
                    .map(Found::from)
            })
        } else {
            not_run.push(name);
            continue;
        };
        // From the script alone, its project may be another one.
        let is_found = given.parent().is_some_and(|beside| leads_to(beside, root));
        report.folder = (!is_found).then(|| path.to_owned());
        report.add(name, &given, checked);
    }
    let not_run = trusted.and_then(Result::err).map(|why| (not_run, why));
    let mut without_model = mem::take(&mut of_folder.without_model);
    without_model.extend(variants::others_without_model(&folder));
    let misnamed = misnamed(&folder);
    let rest = Rest {
        unseen: unseen(&folder, &found),
        unread: of_folder.unread(),
        without_model,
        not_run,
        helpers: helpers(&folder, &misnamed),
        misnamed,
        triangles: None,
    };
    Ok((report, rest))
}

/// The document of the command on a folder.
#[cfg(test)]
pub(crate) fn said(path: &Path, is_trusted: bool) -> serde_json::Value {
    let all = all(path, is_trusted, true);
    let (report, rest) = all.unwrap_or_else(|failure| panic!("{failure:?}"));
    let text = output::document(&report.validation(rest)).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The folder of the commands that only list it: the one of `--folder`, or the current one.
pub fn listable(given: Option<&Path>) -> Result<Folder, Failure> {
    let path = given.unwrap_or(Path::new("."));
    let unreadable = |error: std::io::Error| Failure::unreadable(path, error.to_string());
    let folder = Folder::open(path).map_err(unreadable)?;
    // What cannot be listed would pass for an empty folder.
    fs::read_dir(path).map_err(unreadable)?;
    Ok(match given {
        Some(_) => folder.known_as_project(),
        None => folder,
    })
}

/// What a listing of the models did not look into.
pub fn unseen(folder: &Folder, found: &Models) -> Vec<String> {
    let mut unseen: Vec<String> = found
        .unread
        .iter()
        .map(|unread| {
            let name = facts::relative(folder, unread);
            format!("{name}: the folder cannot be read")
        })
        .collect();
    if found.cut {
        unseen.push("the folder is too large or too deep: some of it was not seen".into());
    }
    unseen
}

/// The helpers of a folder, which are not checked, but those that are meant to be models.
pub fn helpers(folder: &Folder, misnamed: &[Misnamed]) -> Vec<String> {
    let misnamed = HashSet::<&str>::from_iter(misnamed.iter().map(|it| &*it.file));
    let helpers = folder.helpers();
    let helpers = helpers.iter().map(|file| facts::relative(folder, file));
    let helpers = helpers.filter(|file| !misnamed.contains(&**file));
    helpers.collect()
}

/// The files of a folder that are meant to be models, and are not named so. Each helper is read.
pub fn misnamed(folder: &Folder) -> Vec<Misnamed> {
    let misnamed = folder.misnamed().into_iter();
    let misnamed = misnamed.map(|(file, right)| Misnamed {
        file: facts::relative(folder, &file),
        name: facts::relative(folder, &right),
    });
    misnamed.collect()
}

/// The findings of a model, with the parts its variants say and that it does not have. `sources` is
/// filled with what the model is made of.
pub fn check(
    folder: &Folder,
    file: &Path,
    (sizes, allowed): (Option<&Sizes>, &ModelLimits),
    of_folder: &mut OfFolder,
    sources: &mut Sources,
) -> Result<Found, Failure> {
    // Before the model is read: a variant that is not understood is said all the same.
    let of_model = of_folder.open(file);
    times::making(|| facts::relative(folder, file));
    let reading = || read_with_sources(folder, file, &Limits::default(), sources);
    let reading = times::spent(times::READ, reading)?;
    let size = sizes.and_then(|sizes| sizes.of(&folder.locate(file).ok()?));
    let (reading, _) = reading.corrected(Ok(size));
    let mut facts = Facts::of(file, &reading, folder)?;
    let memory = memory(folder, &reading.model, &Limits::default());
    let over = allowed.judge(file, &facts, &reading.model, folder, &Signs::new(), || {
        memory
    });
    let mut findings = mem::take(&mut facts.findings);
    findings.retain(|finding| !allowed.replaces(finding));
    findings.extend(over);
    if !of_model.is_empty() {
        let places = Places::of(&reading.model);
        for (summary, variant) in of_model {
            findings.extend(variants::unknown_keys(&variant));
            let name = variants::called(&summary, &variant);
            let known = Known::default();
            let gone = variants::gone(&reading.model, &places, &known, &variant.changes);
            findings.extend(gone.into_iter().map(|gone| tries::gone_in(&name, gone)));
            let alone = variants::patterns_alone(&reading.model, &places, &variant.changes);
            let alone = alone.into_iter();
            findings.extend(alone.map(|part| tries::pattern_alone_in(&name, part)));
        }
    }
    Ok(Found {
        findings,
        memory: Some(memory),
        facts,
        ..Found::default()
    })
}

/// What the project says that the models that are checked may be.
#[derive(Default)]
pub struct Judges {
    limits: ProjectLimits,
    /// None when no limit is for a category.
    categories: Option<Categories>,
}

impl Judges {
    /// `files` are the models, of the opened folder and by path.
    pub fn read(folder: &Folder, files: &[PathBuf]) -> Result<Self, ProjectError> {
        let limits = project::limits(folder)?;
        let categories = if limits.has_categories() {
            let below = files.iter().map(|file| {
                let below = file.strip_prefix(folder.root()).unwrap_or(file);
                below.to_owned()
            });
            let rules = project::read(folder)?;
            Some(Categories::new(folder.root(), below.collect(), rules))
        } else {
            None
        };
        Ok(Self { limits, categories })
    }

    /// What a model may be, by its rank among the files.
    pub fn of(&self, model: usize) -> ModelLimits {
        let categories = self.categories.as_ref();
        self.limits.of(categories.map(|all| all.of(model).key()))
    }
}

/// The text form is written model by model, those with errors first: their lines go out at once,
/// and those of the warnings wait for the end. JSON is one document, written at the end.
struct Report {
    json: bool,
    /// The one of `--folder`, for a command that has to be given it.
    folder: Option<PathBuf>,
    out: output::Stream,
    models: Vec<Checked>,
    warnings: String,
    /// The models that are an animation and nothing else: they are too many to be listed.
    animations: usize,
    counts: Counts,
    not_corrected: Option<String>,
    not_judged: Option<String>,
    not_left_out: Option<String>,
    modules_not_known: Option<String>,
}

impl Report {
    fn new(json: bool) -> Self {
        Self {
            json,
            folder: None,
            out: output::Stream::default(),
            models: Vec::new(),
            warnings: String::new(),
            animations: 0,
            counts: Counts::default(),
            not_corrected: None,
            not_judged: None,
            not_left_out: None,
            modules_not_known: None,
        }
    }

    /// The sizes that are corrected, read once for all the models. When they are not known, it is
    /// said once, and each model is judged in the size its file says.
    fn sizes(&mut self, folder: &Folder) -> Option<Sizes> {
        let error = match project::sizes(folder) {
            Ok(sizes) => return Some(sizes),
            Err(error) => error.to_string(),
        };
        let what = format!("{error}. No size is corrected");
        output::message_line("warning", Some(project::FILE), None, &what);
        self.not_corrected = Some(error);
        None
    }

    /// The limits of the project, read once for all the models. When one of them is not understood, it
    /// is said once, and none is judged: the others alone would look as if all were well.
    fn limits(&mut self, folder: &Folder, files: &[PathBuf]) -> Judges {
        let error = match Judges::read(folder, files) {
            Ok(judges) => return judges,
            Err(error) => error.to_string(),
        };
        let what = format!("{error}. No limit is judged");
        output::message_line("warning", Some(project::FILE), None, &what);
        self.not_judged = Some(error);
        Judges::default()
    }

    /// Whether the materials that the project leaves out are known. When they are not, it is said once,
    /// and all are checked.
    fn left_out(&mut self, folder: &Folder) {
        if let Err(error) = project::left_out(folder) {
            let error = error.to_string();
            let what = format!("{error}. No material is left out");
            output::message_line("warning", Some(project::FILE), None, &what);
            self.not_left_out = Some(error);
        }
    }

    /// The modules that the project turns on, read once for all the models. When they are not understood,
    /// it is said once, and none is on.
    fn modules(&mut self, folder: &Folder) -> Option<Modules> {
        let error = match project::modules(folder) {
            Ok(modules) => return Some(modules),
            Err(error) => error.to_string(),
        };
        let what = format!("{error}. No module is on");
        output::message_line("error", Some(project::FILE), None, &what);
        self.modules_not_known = Some(error);
        None
    }

    /// `given` names the model in the messages.
    fn add(&mut self, model: String, given: &Path, checked: Result<Found, Failure>) {
        let folder = self.folder.as_deref();
        let checked = checked.map(|found| with_commands(found, (model.as_str(), given), folder));
        let (checked, _) = Checked::of(model, checked);
        self.counts.add(&checked);
        let has_errors = checked.has_errors();
        let Checked {
            model,
            error,
            findings,
            broken,
            ..
        } = &checked;

        if self.json {
            let file = given.to_string_lossy();
            if let Some(error) = error {
                error.say();
            }
            for said in said_of(broken, findings, true) {
                let file = said.script.as_deref().unwrap_or(&file);
                output::message_line(said.level, Some(file), Some(said.place), &said.message);
            }
            self.models.push(checked);
            return;
        }
        if error.is_none() && broken.is_empty() && findings.is_empty() {
            return;
        }
        if only_an_animation(findings) {
            self.animations += 1;
            return;
        }
        let level = if has_errors { "error" } else { "warning" };
        let mut block = format!("{level}: {}\n", shown(model));
        block.extend(error.iter().map(|e| line("", &e.place(), e.message())));
        // The head says it for all the lines when they are of one level.
        let has_both = has_errors && findings.iter().any(|it| !it.kind.is_error());
        block.extend(said_of(broken, findings, false).iter().map(|said| {
            let level = if has_both { said.level } else { "" };
            let place = said.script.as_deref().unwrap_or(said.place);
            line(level, place, &said.message)
        }));
        if has_errors {
            self.out.write(&block);
        } else {
            self.warnings.push_str(&block);
        }
    }

    fn validation(self, rest: Rest) -> Validation<Checked> {
        Validation {
            models: self.models,
            counts: self.counts,
            complete: rest.unseen.is_empty(),
            not_corrected: self.not_corrected,
            not_judged: self.not_judged,
            not_left_out: self.not_left_out,
            modules_not_known: self.modules_not_known,
            unread_variants: rest.unread,
            without_model: rest.without_model,
            scripts_not_run: rest.not_run.map(|(scripts, not_trusted)| NotRun {
                scripts,
                project: not_trusted.root.display().to_string(),
                why: not_trusted.why,
            }),
            helpers: rest.helpers,
            misnamed: rest.misnamed,
        }
    }

    fn end(mut self, rest: Rest) -> Code {
        let Rest {
            unseen,
            unread,
            without_model,
            not_run,
            helpers,
            misnamed,
            triangles,
        } = &rest;
        let code = if self.counts.errors > 0 {
            Code::ModelErrors
        } else if self.not_judged.is_some() || self.modules_not_known.is_some() {
            // A mistake in a line must not pass for models that are right.
            Code::Unreadable
        } else {
            Code::Done
        };
        // What is said of the variants: the file, then what is wrong with it.
        let unread_lines = unread
            .iter()
            .map(|it| (it.file.clone(), it.message.clone()));
        let gone_lines = without_model.iter().map(|it| (it.file.clone(), it.what()));
        let mut of_variants: Vec<_> = unread_lines.chain(gone_lines).collect();
        let left = of_variants.len().saturating_sub(MOST_LINES);
        of_variants.truncate(MOST_LINES);
        let not_run_words = not_run.as_ref().map(|(all, why)| why.words(all.len()));
        if self.json {
            if let Some(words) = &not_run_words {
                output::message_line("warning", None, None, &format!("not run: {words}"));
            }
            for what in unseen {
                output::message_line("warning", None, None, what);
            }
            for (file, what) in &of_variants {
                output::message_line("warning", Some(file), None, what);
            }
            if left > 0 {
                let what = format!(
                    "{} more files of variants, all in the JSON",
                    grouped(left as u64)
                );
                output::message_line("warning", None, None, &what);
            }
            return output::print_document(&self.validation(rest), code);
        }
        let Counts {
            models,
            errors,
            warnings,
            right,
        } = self.counts;
        let mut end = std::mem::take(&mut self.warnings);
        match self.animations {
            0 => {}
            1 => end.push_str("warning: 1 model holds an animation and no mesh\n"),
            n => end.push_str(&format!(
                "warning: {} models hold an animation and no mesh\n",
                grouped(n as u64)
            )),
        }
        for (file, what) in &of_variants {
            end.push_str(&format!("warning: {}: {}\n", shown(file), shown(what)));
        }
        if left > 0 {
            end.push_str(&format!(
                "  … {} more files of variants, all listed with --json\n",
                grouped(left as u64)
            ));
        }
        for what in unseen {
            end.push_str(&format!("not seen: {}\n", shown(what)));
        }
        if let Some(words) = &not_run_words {
            end.push_str(&format!("not run: {}\n", shown(words)));
        }
        end.extend(line_of_misnamed(misnamed));
        end.extend(line_of_helpers(helpers));
        let is_all = unseen.is_empty()
            && of_variants.is_empty()
            && not_run_words.is_none()
            && helpers.is_empty()
            && misnamed.is_empty();
        if errors + warnings > 0 || !is_all {
            end.push('\n');
        }
        if let Some(triangles) = triangles {
            end.push_str(&format!("triangles  {triangles}\n"));
        }
        end.push_str(&match models {
            0 if not_run_words.is_some() => "no other model in the folder\n".to_owned(),
            0 => "no model in the folder\n".to_owned(),
            _ => {
                let noun = if models == 1 { "model" } else { "models" };
                format!(
                    "{} {noun}: {} with errors, {} with warnings, {} right\n",
                    grouped(models as u64),
                    grouped(errors as u64),
                    grouped(warnings as u64),
                    grouped(right as u64)
                )
            }
        });
        self.out.write(&end);
        self.out.end(code)
    }
}

/// The files that are meant to be models, on one line. None without any.
fn line_of_misnamed(misnamed: &[Misnamed]) -> Option<String> {
    (!misnamed.is_empty()).then(|| format!("warning: {}\n", said_of_misnamed(misnamed)))
}

/// What is said of the files that are meant to be models: the first three, and how many more.
pub fn said_of_misnamed(misnamed: &[Misnamed]) -> String {
    const MOST_MISNAMED: usize = 3;
    let [one] = misnamed else {
        let names = Vec::from_iter(misnamed.iter().map(|it| it.file.clone()));
        return format!(
            "{} files make a model, and a model is a .kasset file: rename them to .kasset: {}",
            grouped(misnamed.len() as u64),
            some_names(&names, MOST_MISNAMED, "")
        );
    };
    format!(
        "{} makes a model, and a model is a .kasset file: rename it to {}",
        shown(&one.file),
        shown(&one.name)
    )
}

/// The first of many names, and how many more. `after` follows that number.
fn some_names(names: &[String], most: usize, after: &str) -> String {
    let named: Vec<String> = names.iter().take(most).map(|it| shown(it)).collect();
    let more = match names.len().saturating_sub(most) {
        0 => String::new(),
        more => format!(" and {} more{after}", grouped(more as u64)),
    };
    format!("{}{more}", named.join(", "))
}

/// The helpers, which were not checked, on one line. None without any.
fn line_of_helpers(helpers: &[String]) -> Option<String> {
    let are = match helpers.len() {
        0 => return None,
        1 => "1 is".to_owned(),
        count => format!("{} are", grouped(count as u64)),
    };
    Some(format!(
        "helpers: {are} not checked, as a helper gives no model: {}\n",
        some_names(helpers, MOST_NAMES, ", all listed with --json")
    ))
}

/// A line of what is said of a model.
struct Said<'a> {
    level: &'static str,
    /// The line of the script that is wrong, which names the model too.
    script: Option<String>,
    place: &'a str,
    message: String,
}

/// What is said of a model that is read, kind by kind: the settings that give none, then its findings, whose
/// errors are first already. A few of each kind, with how many more there are: one that comes hundreds of times
/// must not hide another. `json` is whether the document is asked for, which has them all.
fn said_of<'a>(broken: &[Broken], findings: &'a [Finding], json: bool) -> Vec<Said<'a>> {
    let kinds = by_kind(findings);
    let counts = || iter::once(broken.len()).chain(kinds.iter().map(Vec::len));
    // The model has its own line.
    let fits = |most: &usize| {
        let lines = counts().map(|count| count.min(most + 1));
        lines.sum::<usize>() < MOST_LINES
    };
    // Each kind is seen, even when there are too many of them.
    let most = (1..=MOST_OF_KIND).rev().find(fits).unwrap_or(1);
    // Where only one more is left, it is said in place of its number.
    let shown = |count: usize| if count > most + 1 { most } else { count };
    let more = |level: &'static str, what: String| Said {
        level,
        script: None,
        place: "",
        message: match json {
            true => format!("{what} (all in the JSON)"),
            false => format!("… {what} (all listed with --json)"),
        },
    };

    let mut said = Vec::new();
    let first = shown(broken.len());
    said.extend(broken[..first].iter().map(|it| Said {
        level: "error",
        script: Some(it.error.place()).filter(|place| !place.is_empty()),
        place: "",
        message: it.message(),
    }));
    if first < broken.len() {
        let left = broken.len() - first;
        said.push(more(
            "error",
            format!("{} more settings give no model", grouped(left as u64)),
        ));
    }
    for kind in kinds {
        let level = match kind[0].kind.is_error() {
            true => "error",
            false => "warning",
        };
        let first = shown(kind.len());
        said.extend(kind[..first].iter().map(|finding| Said {
            level,
            script: None,
            place: &finding.place,
            message: counted(finding),
        }));
        if first < kind.len() {
            said.push(more(level, more_of(kind[0], kind.len() - first)));
        }
    }
    said
}

/// The findings by kind, in the order of the first of each. Each limit of the project is a kind of its own.
fn by_kind(findings: &[Finding]) -> Vec<Vec<&Finding>> {
    let mut kinds: Vec<Vec<&Finding>> = Vec::new();
    let mut known = HashMap::new();
    for finding in findings {
        let limit = finding.limit.as_ref().map(|limit| limit.name);
        let next = kinds.len();
        let at = *known.entry((finding.kind, limit)).or_insert(next);
        if at == next {
            kinds.push(Vec::new());
        }
        kinds[at].push(finding);
    }
    kinds
}

/// That so many more are of the kind of this one.
fn more_of(finding: &Finding, left: usize) -> String {
    let limit = finding.limit.as_ref();
    let limit = limit.and_then(|limit| Kind::named(limit.name));
    let several = limit.and_then(|limit| limit.of_several(left));
    if let Some(several) = several.or_else(|| finding.kind.of_several(left)) {
        // Its number comes first.
        return several.replacen(' ', " more ", 1);
    }
    // Each of them says something else: they share the word that the JSON has for them.
    let word = serde_json::to_value(finding.kind).unwrap_or_default();
    let word = word.as_str().unwrap_or_default();
    format!("{} more of the kind {word}", grouped(left as u64))
}

/// Whether all there is to say is that the file is an animation.
pub fn only_an_animation(findings: &[Finding]) -> bool {
    // What a reader says of the animation itself adds nothing.
    let of_it = |f: &Finding| f.kind == FindingKind::NotRead && f.place == "animations";
    findings
        .iter()
        .any(|f| f.kind == FindingKind::AnimationOnly)
        && findings
            .iter()
            .all(|f| f.kind == FindingKind::AnimationOnly || of_it(f))
}

/// `level` is empty where the head of the model says it.
fn line(level: &str, place: &str, message: &str) -> String {
    let mut line = String::from("  ");
    for part in [level, place].into_iter().filter(|part| !part.is_empty()) {
        line.push_str(&format!("{}: ", shown(part)));
    }
    format!("{line}{}\n", shown(message))
}
