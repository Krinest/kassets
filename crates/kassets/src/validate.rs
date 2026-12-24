//! `ka validate`: whether a model, or every model of a folder, can be used.

use std::fs;
use std::path::Path;

use kassets_core::changes::Places;
use kassets_core::facts::{self, Facts};
use kassets_core::folder::Models;
use kassets_core::project;
use kassets_core::sizes::Sizes;
use kassets_core::{Finding, FindingKind, Folder, Limits, read_model};
use serde::Serialize;

use crate::inspect::{counted, open};
use crate::output::{self, Code, Failure, shown};
use crate::render::part_gone;
use crate::variants::{self, OfFolder, Unread, WithoutModel};

/// The most lines of a list that may hold thousands: beyond, only their number is said.
const MOST_LINES: usize = 40;

#[derive(Serialize)]
struct Validation {
    /// By path.
    models: Vec<Checked>,
    counts: Counts,
    /// Whether every folder was looked into.
    complete: bool,
    /// Why the sizes corrected in `kassets.toml` are not known.
    not_corrected: Option<String>,
    /// The files of variants that are not understood.
    unread_variants: Vec<Unread>,
    variants_without_model: Vec<WithoutModel>,
}

#[derive(Serialize)]
struct Checked {
    /// From the opened folder.
    model: String,
    error: Option<output::Error>,
    findings: Vec<Finding>,
}

/// Each model counts once, under the worst it has.
#[derive(Default, Serialize)]
struct Counts {
    models: usize,
    errors: usize,
    warnings: usize,
    right: usize,
}

pub fn run(path: &Path, folder: Option<&Path>, json: bool) -> Result<Code, Failure> {
    let unreadable = |error: std::io::Error| Failure::unreadable(path, error.to_string());
    if fs::metadata(path).map_err(unreadable)?.is_dir() {
        if folder.is_some() {
            let what = "--folder goes with a model: a folder given is the opened one";
            return Err(Failure::usage_of(path, what));
        }
        // What cannot be listed would pass for an empty folder.
        fs::read_dir(path).map_err(unreadable)?;
        all(path, json)
    } else {
        one(path, folder, json)
    }
}

fn one(path: &Path, folder: Option<&Path>, json: bool) -> Result<Code, Failure> {
    let (folder, real) = open(path, folder)?;
    let mut report = Report::new(json);
    let sizes = report.sizes(&folder);
    let mut of_folder = OfFolder::list(&folder);
    let findings = match check(&folder, path, sizes.as_ref(), &mut of_folder) {
        // The path given itself: there is nothing to report on.
        Err(failure) if failure.is_unreadable() => return Err(failure),
        checked => checked,
    };
    report.add(facts::relative(&folder, &real), path, findings);
    // The model that is checked is there: none of its variants is without it.
    let unread = of_folder.unread();
    Ok(report.end(Vec::new(), unread, Vec::new()))
}

/// Every model of a folder, one in memory at a time.
fn all(path: &Path, json: bool) -> Result<Code, Failure> {
    let folder = Folder::open(path).map_err(|e| Failure::unreadable(path, e.to_string()))?;
    let found = folder.models();
    let mut report = Report::new(json);
    let sizes = report.sizes(&folder);
    let mut of_folder = OfFolder::list(&folder);
    for file in &found.files {
        let name = facts::relative(&folder, file);
        let given = path.join(&name);
        let findings = check(&folder, file, sizes.as_ref(), &mut of_folder)
            .map_err(|failure| failure.of(&given));
        report.add(name, &given, findings);
    }
    let unseen = unseen(&folder, &found);
    let unread = of_folder.unread();
    Ok(report.end(unseen, unread, of_folder.without_model))
}

/// The folder of the commands that only list it.
pub fn listable(path: &Path) -> Result<Folder, Failure> {
    let unreadable = |error: std::io::Error| Failure::unreadable(path, error.to_string());
    let folder = Folder::open(path).map_err(unreadable)?;
    // What cannot be listed would pass for an empty folder.
    fs::read_dir(path).map_err(unreadable)?;
    Ok(folder)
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

/// The findings of a model, with the parts its variants say and that it does not have.
fn check(
    folder: &Folder,
    file: &Path,
    sizes: Option<&Sizes>,
    of_folder: &mut OfFolder,
) -> Result<Vec<Finding>, Failure> {
    // Before the model is read: a variant that is not understood is said all the same.
    let of_model = of_folder.open(file);
    let reading = read_model(folder, file, &Limits::default())?;
    let size = sizes.and_then(|sizes| sizes.of(&folder.locate(file).ok()?));
    let (reading, _) = reading.corrected(Ok(size));
    let mut findings = Facts::of(file, &reading, folder)?.findings;
    if !of_model.is_empty() {
        let places = Places::of(&reading.model);
        for (summary, variant) in of_model {
            let mut name = format!("`{}`", shown(&variant.name));
            // Two of the same name are told apart by their files.
            if summary.has_twin {
                name.push_str(&format!(" ({}.toml)", shown(&summary.file)));
            }
            let gone = variants::gone(&places, &variant.changes).into_iter();
            findings.extend(gone.map(|gone| {
                let mut finding = part_gone(gone);
                finding.place = shown(&finding.place);
                let what = shown(&finding.what);
                finding.what = format!("in the variant {name}, {what}");
                finding
            }));
        }
    }
    Ok(findings)
}

/// The text form is written model by model, those with errors first: their lines go out at once,
/// and those of the warnings wait for the end. JSON is one document, written at the end.
struct Report {
    json: bool,
    out: output::Stream,
    models: Vec<Checked>,
    warnings: String,
    /// The models that are an animation and nothing else: they are too many to be listed.
    animations: usize,
    counts: Counts,
    not_corrected: Option<String>,
}

impl Report {
    fn new(json: bool) -> Self {
        Self {
            json,
            out: output::Stream::default(),
            models: Vec::new(),
            warnings: String::new(),
            animations: 0,
            counts: Counts::default(),
            not_corrected: None,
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

    /// `given` names the model in the messages.
    fn add(&mut self, model: String, given: &Path, checked: Result<Vec<Finding>, Failure>) {
        let (error, findings) = match checked {
            Ok(findings) => (None, findings),
            Err(failure) => (Some(failure.into_error()), Vec::new()),
        };
        let broken = error.is_some() || findings.iter().any(|f| f.kind.is_error());
        self.counts.models += 1;
        *if broken {
            &mut self.counts.errors
        } else if findings.is_empty() {
            &mut self.counts.right
        } else {
            &mut self.counts.warnings
        } += 1;

        if self.json {
            let file = given.to_string_lossy();
            if let Some(error) = &error {
                error.say();
            }
            let (said, left) = listed(&findings);
            for finding in said {
                let message = counted(finding);
                output::message_line("warning", Some(&file), Some(&finding.place), &message);
            }
            if left > 0 {
                let message = format!("{left} more parts gone, all in the JSON");
                output::message_line("warning", Some(&file), None, &message);
            }
            self.models.push(Checked {
                model,
                error,
                findings,
            });
            return;
        }
        if error.is_none() && findings.is_empty() {
            return;
        }
        if only_an_animation(&findings) {
            self.animations += 1;
            return;
        }
        let level = if broken { "error" } else { "warning" };
        let mut block = format!("{level}: {}\n", shown(&model));
        let errors = error.iter().map(|e| line(e.place(), e.message()));
        let (said, left) = listed(&findings);
        let findings = said.into_iter().map(|f| line(&f.place, &counted(f)));
        block.extend(errors.chain(findings));
        if left > 0 {
            block.push_str(&format!(
                "  … {left} more parts gone, all listed with --json\n"
            ));
        }
        if broken {
            self.out.write(&block);
        } else {
            self.warnings.push_str(&block);
        }
    }

    /// `unseen` says what was not looked into.
    fn end(
        mut self,
        unseen: Vec<String>,
        unread: Vec<Unread>,
        without_model: Vec<WithoutModel>,
    ) -> Code {
        let code = if self.counts.errors > 0 {
            Code::ModelErrors
        } else {
            Code::Done
        };
        // What is said of the variants: the file, then what is wrong with it.
        let unread_lines = unread
            .iter()
            .map(|it| (it.file.clone(), it.message.clone()));
        let gone_lines = without_model.iter().map(|it| {
            let what = format!(
                "the model of the variant `{}` is not there: {}",
                it.name, it.model
            );
            (it.file.clone(), what)
        });
        let mut of_variants: Vec<_> = unread_lines.chain(gone_lines).collect();
        let left = of_variants.len().saturating_sub(MOST_LINES);
        of_variants.truncate(MOST_LINES);
        if self.json {
            for what in &unseen {
                output::message_line("warning", None, None, what);
            }
            for (file, what) in &of_variants {
                output::message_line("warning", Some(file), None, what);
            }
            if left > 0 {
                let what = format!("{left} more files of variants, all in the JSON");
                output::message_line("warning", None, None, &what);
            }
            let validation = Validation {
                models: self.models,
                counts: self.counts,
                complete: unseen.is_empty(),
                not_corrected: self.not_corrected,
                unread_variants: unread,
                variants_without_model: without_model,
            };
            return output::print_document(&validation, code);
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
                "warning: {n} models hold an animation and no mesh\n"
            )),
        }
        for (file, what) in &of_variants {
            end.push_str(&format!("warning: {}: {}\n", shown(file), shown(what)));
        }
        if left > 0 {
            end.push_str(&format!(
                "  … {left} more files of variants, all listed with --json\n"
            ));
        }
        for what in &unseen {
            end.push_str(&format!("not seen: {}\n", shown(what)));
        }
        if errors + warnings > 0 || !unseen.is_empty() || !of_variants.is_empty() {
            end.push('\n');
        }
        end.push_str(&match models {
            0 => "no model in the folder\n".to_owned(),
            _ => {
                let noun = if models == 1 { "model" } else { "models" };
                format!(
                    "{models} {noun}: {errors} with errors, {warnings} with warnings, {right} right\n"
                )
            }
        });
        self.out.write(&end);
        self.out.end(code)
    }
}

/// The findings that are said one by one, and how many parts gone are left out: the variants of a
/// model may have lost thousands.
fn listed(findings: &[Finding]) -> (Vec<&Finding>, usize) {
    let mut parts = 0;
    let said = findings.iter().filter(|finding| {
        if finding.kind != FindingKind::PartGone {
            return true;
        }
        parts += 1;
        parts <= MOST_LINES
    });
    let said = said.collect();
    (said, parts.saturating_sub(MOST_LINES))
}

/// Whether all there is to say is that the file is an animation.
fn only_an_animation(findings: &[Finding]) -> bool {
    // What a reader says of the animation itself adds nothing.
    let of_it = |f: &Finding| f.kind == FindingKind::NotRead && f.place == "animations";
    findings
        .iter()
        .any(|f| f.kind == FindingKind::AnimationOnly)
        && findings
            .iter()
            .all(|f| f.kind == FindingKind::AnimationOnly || of_it(f))
}

fn line(place: &str, message: &str) -> String {
    match place {
        "" => format!("  {}\n", shown(message)),
        place => format!("  {}: {}\n", shown(place), shown(message)),
    }
}
