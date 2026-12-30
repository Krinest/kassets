//! `ka export --engine`: what a project gives an engine, in one folder that an adapter reads. The build
//! is made by [`kassets_core::engine`], and its format is in `docs/engine.md`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kassets_core::engine::{Building, EngineError, Moves, Moving, Output, Place, Ran, Written};
use kassets_core::facts::{self, Facts};
use kassets_core::made_of::Source;
use kassets_core::scripts::is_script;
use kassets_core::trust::Trusted;
use kassets_core::{Folder, refusal};
use serde::Serialize;

use crate::asked::{Asked, Making};
use crate::clips::{Unwritten, noted_of};
use crate::export::{line_of, say};
use crate::inspect::not_misnamed;
use crate::output::{self, Code, Failure, shown};
use crate::picture;
use crate::script::Script;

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

    let mut building = Building::new(place.root(), |source| moves(project, source));
    let mut lost = Vec::new();
    for script in &scripts {
        let model = script.given();
        let making = Making::of_build();
        let asked = Asked {
            model,
            folder,
            making: &making,
            variant: None,
            trial: false,
        };
        let opened = asked.open_script(script)?;
        say(
            model,
            &Facts::of(model, &opened.reading, &opened.folder)?.findings,
            &[],
        );
        let ran = Ran {
            folder: &opened.folder,
            model: &opened.reading.model,
            made_of: &opened.made_of,
            signs: &opened.signs,
            line_of: &|part| line_of(&opened, part),
        };
        let added = building.add(&ran);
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
            if is_there {
                let file = facts::relative(project, script.path());
                lost.push(format!("{file}: {what}"));
            }
        }
    }
    let build = building.end(env!("CARGO_PKG_VERSION"));
    let build = build.map_err(|error| refused(None, &error))?;
    let written = place.write(&build);
    let Written { written, removed } = written.map_err(|error| refused(None, &error))?;

    lost.extend(build.lost);
    for what in &lost {
        output::message_line("warning", None, None, what);
    }
    if json {
        let report = Report {
            folder: place.said(),
            project: place.root().display().to_string(),
            outputs: build.outputs.iter().map(OutputFacts::of).collect(),
            written: &written,
            removed: &removed,
            lost: &lost,
        };
        return Ok(output::print_document(&report, Code::Done));
    }
    let count = |count: usize, what: &str| match count {
        1 => format!("1 {what}"),
        count => format!("{count} {what}s"),
    };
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
    Ok(output::print(&line, Code::Done))
}

/// The movements of a model, noted from its script alone, with the settings that it was made with. None
/// for a model that stays in a script, which gives back another one.
fn moves(project: &Folder, source: &Source) -> Result<Option<Moves>, String> {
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
