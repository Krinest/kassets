//! `ka export --engine`: what a project gives an engine, in one folder that an adapter reads. The build
//! is made by [`kassets_core::engine`], and its format is in `docs/engine.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use kassets_core::engine::plan::{Choices, Plan};
use kassets_core::engine::{
    Build, Building, EngineError, Moves, Moving, Output, Place, Ran, Written,
};
use kassets_core::facts::{self, Facts};
use kassets_core::made_of::Source;
use kassets_core::scripts::is_script;
use kassets_core::trust::Trusted;
use kassets_core::{Finding, Folder, project, refusal};
use serde::Serialize;

use crate::asked::{self, Asked};
use crate::clips::{Unwritten, noted_of};
use crate::export::{line_of, say};
use crate::inspect::not_misnamed;
use crate::output::{self, Code, Failure, shown};
use crate::picture;
use crate::script::Script;
use crate::validate::listable;
use crate::{trust, wanted};

#[derive(Serialize)]
struct Report<'a> {
    /// The folder of the build, from the root of the project.
    folder: &'a str,
    /// The root of the project, a whole path.
    project: String,
    /// All that the build has, each after those it places.
    outputs: Vec<OutputFacts<'a>>,
    /// The files that were written now, and those of before that were taken away, from the folder.
    written: &'a [String],
    removed: &'a [String],
    /// What the build does not say as the models do.
    lost: &'a [String],
}

#[derive(Serialize)]
struct OutputFacts<'a> {
    id: &'a str,
    name: &'a str,
    file: &'a str,
    model: Option<&'a str>,
    asked: &'static str,
    needed_by: &'a [String],
}

impl<'a> OutputFacts<'a> {
    fn of(output: &'a Output) -> Self {
        Self {
            id: &output.id,
            name: &output.name,
            file: &output.file,
            model: output.model.as_deref(),
            asked: output.asked(),
            needed_by: &output.needed_by,
        }
    }
}

/// Builds these scripts as their files write them, with all that they place.
pub fn run(models: &[PathBuf], folder: Option<&Path>, json: bool) -> Result<Code, Failure> {
    // All that is wrong in the command is said before a script is run.
    let scripts = models.iter().map(|model| {
        not_misnamed(model)?;
        if !is_script(model) {
            let what = "only the models of scripts are built: this file is one already";
            return Err(Failure::usage_of(model, what));
        }
        Script::named(model, folder)
    });
    let scripts: Vec<Script> = scripts.collect::<Result<_, _>>()?;
    let Some(first) = scripts.first() else {
        return Err(Failure::usage("a build is of one script at least"));
    };
    let project = first.folder();
    if let Some(other) = scripts
        .iter()
        .find(|it| it.folder().root() != project.root())
    {
        let what = format!(
            "it is not in the project of {}: a build is of one project",
            first.given().display()
        );
        return Err(Failure::usage_of(other.given(), what));
    }
    let place = Place::of(project).map_err(|error| refused(None, &error))?;
    let mut making = Making::new(project, &place);
    for script in &scripts {
        making.add(script, None)?;
    }
    let (build, lost) = making.end()?;
    let written = place.write(&build);
    let written = written.map_err(|error| refused(None, &error))?;
    Ok(said(&place, (&build, &written), &lost, json))
}

/// A build while its models are run.
struct Making<'a> {
    project: &'a Folder,
    building: Building<'a>,
    /// What it does not say of the scripts, a sentence each.
    lost: Vec<String>,
    /// The same, to say each once.
    said: BTreeSet<String>,
}

impl<'a> Making<'a> {
    fn new(project: &'a Folder, place: &Place) -> Self {
        Self {
            project,
            building: Building::new(place.root(), move |source| moves(project, source)),
            lost: Vec::new(),
            said: BTreeSet::new(),
        }
    }

    /// Runs a script as its file writes it, or with one of its variants, and adds all that it places.
    fn add(&mut self, script: &Script, variant: Option<&str>) -> Result<(), Failure> {
        let model = script.given();
        let making = asked::Making::of_build(variant);
        let asked = Asked {
            model,
            folder: None,
            making: &making,
            variant: None,
            trial: false,
        };
        let opened = kassets_core::engine::timed("cli open_script", || asked.open_script(script))?;
        let mut findings = kassets_core::engine::timed("cli facts", || {
            Facts::of(model, &opened.reading, &opened.folder)
        })?
        .findings;
        // A variant is seldom without what is not right in its model.
        let about = |it: &Finding| format!("{}\n{}\n{}", model.display(), it.place, it.what);
        findings.retain(|it| self.said.insert(about(it)));
        say(model, &findings, &[]);
        let ran = Ran {
            folder: &opened.folder,
            model: &opened.reading.model,
            made_of: &opened.made_of,
            signs: &opened.signs,
            line_of: &|part| line_of(&opened, part),
        };
        let added = kassets_core::engine::timed("cli building add", || self.building.add(&ran));
        added.map_err(|error| refused(Some(model), &error))?;
        for (is_there, what) in [
            (
                opened.picture.is_some(),
                "it asks for one picture, and a build has those of its materials",
            ),
            (
                !opened.numbers.is_empty(),
                "its numbers for the engine are not in a build",
            ),
            (
                picture::has_sign_with_alpha(&opened.signs),
                picture::NO_ALPHA,
            ),
        ] {
            let what = format!("{}: {what}", facts::relative(self.project, script.path()));
            // A script is run once more for each of its variants.
            if is_there && self.said.insert(what.clone()) {
                self.lost.push(what);
            }
        }
        Ok(())
    }

    /// The build, and all that it does not say as the models do.
    fn end(self) -> Result<(Build, Vec<String>), Failure> {
        let build = self.building.end(env!("CARGO_PKG_VERSION"));
        let build = build.map_err(|error| refused(None, &error))?;
        let mut lost = self.lost;
        lost.extend(build.lost.iter().cloned());
        Ok((build, lost))
    }
}

/// Says what a build wrote.
fn said(place: &Place, (build, written): (&Build, &Written), lost: &[String], json: bool) -> Code {
    let Written { written, removed } = written;
    for what in lost {
        output::message_line("warning", None, None, what);
    }
    if json {
        let report = Report {
            folder: place.said(),
            project: place.root().display().to_string(),
            outputs: build.outputs.iter().map(OutputFacts::of).collect(),
            written,
            removed,
            lost,
        };
        return output::print_document(&report, Code::Done);
    }
    let mut line = format!(
        "{}: {}, ",
        shown(place.said()),
        count(build.outputs.len(), "output")
    );
    if written.is_empty() {
        line.push_str("up to date already");
    } else {
        line.push_str(&format!("{} written", count(written.len(), "file")));
    }
    if !removed.is_empty() {
        line.push_str(&format!(", {} removed", removed.len()));
    }
    line.push('\n');
    output::print(&line, Code::Done)
}

fn count(count: usize, what: &str) -> String {
    match count {
        1 => format!("1 {what}"),
        count => format!("{count} {what}s"),
    }
}

/// All that a project asks for, made and not written.
struct Made {
    place: Place,
    build: Build,
    plan: Plan,
}

impl Made {
    /// Runs the scripts of what is always made, when the project is trusted or `for_this_run` is given.
    fn of(project: &Folder, for_this_run: bool) -> Result<Self, Failure> {
        let done =
            kassets_core::engine::timed("cli all", || Self::of_untimed(project, for_this_run));
        if std::env::var_os("KASSETS_ENGINE_TIMES").is_some() {
            kassets_core::engine::say_times();
        }
        done
    }
    fn of_untimed(project: &Folder, for_this_run: bool) -> Result<Self, Failure> {
        let project = project::open(project)
            .map_err(|error| Failure::unreadable(project.root(), error.to_string()))?;
        let project = &project;
        let choices = Choices::of(project);
        let choices = choices.map_err(|error| wanted::not_planned(project.root(), &error))?;
        let place = kassets_core::engine::timed("cli place", || Place::of(project))
            .map_err(|error| refused(None, &error))?;
        let mut making = Making::new(project, &place);
        let asked: Vec<_> = choices.asked().collect();
        if !asked.is_empty() {
            let trusted = trust::of_folder(project, for_this_run).map_err(|why| {
                let scripts: BTreeSet<&str> = asked.iter().map(|(model, _)| *model).collect();
                let words = format!("not run: {}", why.words(scripts.len()));
                Failure::of_kind(Code::ModelErrors, "not_trusted", None, words)
            })?;
            for (model, variant) in asked {
                let whole = place.root().join(model);
                let given = wanted::from_here(&whole);
                let script = trusted.script(&whole);
                let script =
                    script.map_err(|error| Failure::unreadable(&given, error.to_string()))?;
                making.add(&Script::of(script, &given), variant)?;
            }
        }
        let (build, lost) = making.end()?;
        let plan =
            kassets_core::engine::timed("cli plan of", || Plan::of(&place, &build, &choices));
        let plan = Plan {
            lost,
            ..plan.map_err(|error| refused(None, &error))?
        };
        Ok(Self { place, build, plan })
    }

    /// Puts it in its folder. Nothing is written when something is never made and is needed, nor when
    /// nothing is asked for: the build of before would be lost for a line that is not written yet.
    fn write(&self) -> Result<Written, Failure> {
        let root = self.place.root();
        if !self.plan.stopped.is_empty() {
            let why = self.plan.stopped.iter().map(|it| wanted::stopped(root, it));
            let why = why.collect::<Vec<_>>().join(". ");
            return Err(Failure::of_kind(Code::ModelErrors, "never_made", None, why));
        }
        if self.plan.is_unasked() {
            return Err(Failure::usage(wanted::nothing_asked(root, &self.plan)));
        }
        let written = kassets_core::engine::timed("cli write", || self.place.write(&self.build));
        if std::env::var_os("KASSETS_ENGINE_TIMES").is_some() {
            kassets_core::engine::say_times();
        }
        written.map_err(|error| refused(None, &error))
    }
}

/// What a build of the project would hold: its scripts are run, and nothing is written.
pub fn plan(project: &Folder) -> Result<Plan, Failure> {
    Ok(Made::of(project, false)?.plan)
}

/// The same, whether the project is trusted or not: `--trust`.
pub fn plan_this_time(project: &Folder) -> Result<Plan, Failure> {
    Ok(Made::of(project, true)?.plan)
}

/// Writes it, with what was planned just before.
pub fn build(project: &Folder) -> Result<(Plan, Written), Failure> {
    let made = Made::of(project, false)?;
    let written = made.write()?;
    Ok((made.plan, written))
}

/// `ka export --all --engine`.
pub fn run_all(folder: Option<&Path>, trust: bool, json: bool) -> Result<Code, Failure> {
    let made = Made::of(&listable(folder)?, trust)?;
    let written = made.write()?;
    Ok(said(
        &made.place,
        (&made.build, &written),
        &made.plan.lost,
        json,
    ))
}

/// The movements of a model, noted from its script alone, with the settings that it was made with. None
/// for a model that stays in a script, which gives back another one.
fn moves(project: &Folder, source: &Source) -> Result<Option<Moves>, String> {
    kassets_core::engine::timed("cli moves", || moves_untimed(project, source))
}
fn moves_untimed(project: &Folder, source: &Source) -> Result<Option<Moves>, String> {
    if source.file.is_some() || source.line.is_some() {
        return Ok(None);
    }
    let named = |what: String| format!("{}: {what}", facts::relative(project, &source.script));
    let trusted = Trusted::for_this_run(project).map_err(|error| named(refusal(&error)))?;
    // It ran already: what was asked for places it.
    let script = trusted.script(&source.script);
    let script = script.map_err(|error| named(error.to_string()))?;
    let script = Script::of(script, &source.script);
    let made_with = &source.made_with;
    let settings = made_with.settings.iter().zip(&made_with.values);
    let settings = settings.map(|(setting, made)| (setting.name.clone(), made.value.clone()));
    let asked = kassets_script::Asked {
        settings: settings.collect::<BTreeMap<_, _>>(),
        detail: source.detail,
        on_grid: true,
        ..kassets_script::Asked::default()
    };
    let run = |asked: &kassets_script::Asked| script.run(asked).map(|(made, _)| made);
    let rest = run(&asked).map_err(|error| error.to_string())?;
    let mut movements = Vec::with_capacity(rest.motions.len());
    for motion in &rest.motions {
        let noted = noted_of(motion, &rest, &asked, run).map_err(|why| match why {
            Unwritten::Refused(what) => named(what),
            Unwritten::Stopped => named("it was stopped".to_owned()),
        })?;
        movements.push(Moving {
            name: motion.name.clone(),
            seconds: motion.seconds,
            noted,
        });
    }
    Ok(Some(Moves {
        rest: rest.reading.model.parts,
        movements,
    }))
}

fn refused(model: Option<&Path>, error: &EngineError) -> Failure {
    let (code, kind) = match error {
        EngineError::Model(_) => (Code::ModelErrors, "not_written"),
        EngineError::Movement(_) => (Code::ModelErrors, "motion_refused"),
        EngineError::Folder(_) => (Code::Unreadable, "not_understood"),
        // Another folder is to be named, or this one to be emptied.
        EngineError::Foreign(_) => (Code::Usage, "usage"),
        EngineError::Io(..) => (Code::Unreadable, "unwritable"),
    };
    Failure::of_kind(code, kind, model, error.to_string())
}
