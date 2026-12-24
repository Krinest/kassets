//! `ka validate`: whether a model, or every model of a folder, can be used.

use std::fs;
use std::path::Path;

use kassets_core::facts::{self, Facts};
use kassets_core::folder::Models;
use kassets_core::project;
use kassets_core::sizes::Sizes;
use kassets_core::{Finding, FindingKind, Folder, Limits, read_model};
use serde::Serialize;

use crate::inspect::{counted, open};
use crate::output::{self, Code, Failure, shown};

#[derive(Serialize)]
struct Validation {
    /// By path.
    models: Vec<Checked>,
    counts: Counts,
    /// Whether every folder was looked into.
    complete: bool,
    /// Why the sizes corrected in `kassets.toml` are not known.
    not_corrected: Option<String>,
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
    let findings = match check(&folder, path, sizes.as_ref()) {
        // The path given itself: there is nothing to report on.
        Err(failure) if failure.is_unreadable() => return Err(failure),
        checked => checked,
    };
    report.add(facts::relative(&folder, &real), path, findings);
    Ok(report.end(Vec::new()))
}

/// Every model of a folder, one in memory at a time.
fn all(path: &Path, json: bool) -> Result<Code, Failure> {
    let folder = Folder::open(path).map_err(|e| Failure::unreadable(path, e.to_string()))?;
    let found = folder.models();
    let mut report = Report::new(json);
    let sizes = report.sizes(&folder);
    for file in &found.files {
        let name = facts::relative(&folder, file);
        let given = path.join(&name);
        let findings = check(&folder, file, sizes.as_ref()).map_err(|failure| failure.of(&given));
        report.add(name, &given, findings);
    }
    let unseen = unseen(&folder, &found);
    Ok(report.end(unseen))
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

fn check(folder: &Folder, file: &Path, sizes: Option<&Sizes>) -> Result<Vec<Finding>, Failure> {
    let reading = read_model(folder, file, &Limits::default())?;
    let size = sizes.and_then(|sizes| sizes.of(&folder.locate(file).ok()?));
    let (reading, _) = reading.corrected(Ok(size));
    Ok(Facts::of(file, &reading, folder)?.findings)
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
            for finding in &findings {
                let message = counted(finding);
                output::message_line("warning", Some(&file), Some(&finding.place), &message);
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
        let findings = findings.iter().map(|f| line(&f.place, &counted(f)));
        block.extend(errors.chain(findings));
        if broken {
            self.out.write(&block);
        } else {
            self.warnings.push_str(&block);
        }
    }

    /// `unseen` says what was not looked into.
    fn end(mut self, unseen: Vec<String>) -> Code {
        let code = if self.counts.errors > 0 {
            Code::ModelErrors
        } else {
            Code::Done
        };
        if self.json {
            for what in &unseen {
                output::message_line("warning", None, None, what);
            }
            let validation = Validation {
                models: self.models,
                counts: self.counts,
                complete: unseen.is_empty(),
                not_corrected: self.not_corrected,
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
        for what in &unseen {
            end.push_str(&format!("not seen: {}\n", shown(what)));
        }
        if errors + warnings > 0 || !unseen.is_empty() {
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
