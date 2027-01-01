//! The movements of a script as the clips of its export, by the command and by the window alike, and those
//! of a model that is placed, noted from its script alone: see `docs/movements.md`.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use kassets_core::engine::{Moves, Moving};
use kassets_core::exports::{ExportError, Exports, Inputs, Origin};
use kassets_core::facts;
use kassets_core::made_of::{MadeOf, Source};
use kassets_core::motions::{Clip, Motion, Noted};
use kassets_core::solids::grouped;
use kassets_core::times;
use kassets_core::trust::{Runnable, Trusted};
use kassets_core::{Folder, refusal};
use kassets_script::motions::{Runs, Unnoted, note};
use kassets_script::{Asked, Files, Made, ScriptError, Stop};

use crate::script::Script;

/// Said of a script that declares movements and asks for no clip.
pub const NONE_ASKED: &str =
    "its movements are not written: clips = \"file\" in ka.model writes them in the file";

/// The movements that an export writes, noted before anything else of it is made.
#[derive(Default)]
pub struct Clips {
    noted: Vec<(String, Noted)>,
    /// What the script read at their moments, and what it did not find.
    files: Files,
}

impl Clips {
    /// The movements of `rest`, the model as `asked`. `run` gives the model at each value of their
    /// settings, and the files it read, `threads` at once. One that is refused is an error: no clip is
    /// left out in silence.
    pub fn of(
        rest: &Made,
        asked: &Asked,
        threads: usize,
        run: impl Fn(&Asked) -> Result<(Made, Files), ScriptError> + Sync,
    ) -> Result<Self, Unwritten> {
        let files = Mutex::new(Files::default());
        let mut noted = Vec::with_capacity(rest.motions.len());
        let mut runs = Runs::new(threads);
        for motion in &rest.motions {
            let run = |asked: &Asked| {
                let (made, read) = run(asked)?;
                let mut files = files.lock().unwrap_or_else(PoisonError::into_inner);
                files.also(&read);
                Ok(made)
            };
            let one = noted_of(motion, || {
                note(motion, rest, asked, &Stop::default(), &mut runs, run)
            })?;
            noted.push((motion.name.clone(), one));
        }
        let files = files.into_inner().unwrap_or_else(PoisonError::into_inner);
        Ok(Self { noted, files })
    }

    /// The same, of a script that a command runs: what a command before noted may be taken, and the files
    /// are all that the script read.
    pub fn of_script(script: &Script, rest: &Made, asked: &Asked) -> Result<Self, Unwritten> {
        let mut noted = Vec::with_capacity(rest.motions.len());
        let mut runs = Runs::new(script.runs_at_once());
        for motion in &rest.motions {
            let one = noted_of(motion, || script.note(motion, rest, asked, &mut runs))?;
            noted.push((motion.name.clone(), one));
        }
        Ok(Self {
            noted,
            files: script.used(),
        })
    }

    /// What the export came from, with what the movements read too. `first` is that of the model,
    /// numbered from `inputs` before they were noted: noting takes long enough for a script to be
    /// written meanwhile. The clips are then of a mix, and `first` says that the export is out of date.
    pub fn origin(
        &self,
        first: Origin,
        exports: &Exports,
        inputs: &Inputs,
    ) -> Result<Origin, ExportError> {
        let files = self.files.after(inputs.files.to_vec());
        if files.len() == inputs.files.len() {
            return Ok(first);
        }
        let all = exports.origin(&Inputs {
            files: &files,
            ..*inputs
        })?;
        let is_as_before = exports.origin(inputs)?.is_as(&first);
        Ok(if is_as_before { all } else { first })
    }

    /// Of the parts that those of the model became in its file.
    pub fn in_file(&self, became: &[Option<usize>]) -> Vec<Clip> {
        let clips = self.noted.iter().map(|(name, noted)| Clip {
            name: name.clone(),
            noted: noted.of_parts(became),
        });
        clips.collect()
    }
}

/// Why a movement is not noted.
#[derive(Debug)]
pub enum Unwritten {
    /// In a sentence.
    Refused(String),
    /// Someone asked for it.
    Stopped,
}

/// A movement as `note` notes it, in the words of an export.
pub fn noted_of(
    motion: &Motion,
    note: impl FnOnce() -> Result<Noted, Unnoted>,
) -> Result<Noted, Unwritten> {
    let noted = times::spent_with(times::MOTION, || motion.name.clone(), note);
    noted.map_err(|error| match error {
        Unnoted::Stopped => Unwritten::Stopped,
        Unnoted::Run { with, error } => {
            let name = &motion.name;
            Unwritten::Refused(format!(
                "the movement {name} gives no model with {with}: {error}"
            ))
        }
        other => Unwritten::Refused(other.to_string()),
    })
}

/// The movements of a model, noted on this model alone.
pub struct Alone {
    pub moves: Moves,
    /// Whether its script gives its part in a mirror.
    pub is_mirrored: bool,
}

/// The movements of a model, noted from its script alone for a build, `runs` of each at once. None for a
/// model that stays in a script, which gives back another one.
pub fn noted_alone(
    project: &Folder,
    source: &Source,
    runs: usize,
) -> Result<Option<Moves>, String> {
    let Some(script) = script_alone(project, source)? else {
        return Ok(None);
    };
    let script = Script::of(script, &source.script);
    let noted = moves_of(&script, project, source, true, runs, || false)?;
    Ok(noted.map(|noted| noted.moves))
}

/// The script of a model, to be run alone. None for a model that stays in a script, which gives back
/// another one.
pub fn script_alone(project: &Folder, source: &Source) -> Result<Option<Runnable>, String> {
    if source.file.is_some() || source.line.is_some() {
        return Ok(None);
    }
    let trusted = Trusted::for_this_run(project);
    let trusted = trusted.map_err(|error| of_source(project, source, &refusal(&error)))?;
    // It ran already: what was asked for places it.
    let script = trusted.script(&source.script);
    let script = script.map_err(|error| of_source(project, source, &error.to_string()))?;
    Ok(Some(script))
}

/// The movements of a model whose script this is, noted with the settings that it was made with, `runs` of
/// each at once. A build for an engine has their values `on_grid`, and a model that is judged as it is
/// placed does not. `is_over` is asked before each movement: None once it says so.
pub fn moves_of(
    script: &Script,
    project: &Folder,
    source: &Source,
    on_grid: bool,
    runs: usize,
    is_over: impl Fn() -> bool,
) -> Result<Option<Alone>, String> {
    let made_with = &source.made_with;
    let settings = made_with.settings.iter().zip(&made_with.values);
    let settings = settings.map(|(setting, made)| (setting.name.clone(), made.value.clone()));
    let asked = Asked {
        settings: settings.collect(),
        detail: source.detail,
        on_grid,
        ..Asked::default()
    };
    let (rest, _) = script.run(&asked).map_err(|error| error.to_string())?;
    let mut movements = Vec::with_capacity(rest.motions.len());
    let mut runs = Runs::new(runs);
    for motion in &rest.motions {
        if is_over() {
            return Ok(None);
        }
        let noted = noted_of(motion, || script.note(motion, &rest, &asked, &mut runs));
        let noted = noted.map_err(|why| match why {
            Unwritten::Refused(what) => of_source(project, source, &what),
            Unwritten::Stopped => of_source(project, source, "it was stopped"),
        })?;
        movements.push(Moving {
            name: motion.name.clone(),
            seconds: motion.seconds,
            noted,
        });
    }
    let is_mirrored = rest.made_of.mirrored.first().copied();
    Ok(Some(Alone {
        is_mirrored: is_mirrored.unwrap_or_default(),
        moves: Moves {
            rest: rest.reading.model.parts,
            movements,
        },
    }))
}

fn of_source(project: &Folder, source: &Source, what: &str) -> String {
    format!("{}: {what}", facts::relative(project, &source.script))
}

/// The movements of the models that a script places, which its file does not hold: how many, once
/// for each model, named from `folder`.
pub fn left_out(made_of: &MadeOf, folder: &Folder) -> Vec<String> {
    // The model that the script gives back, its own or that of another one: the last to give the part
    // that holds all the others.
    let whole = made_of.parts.first().and_then(Option::as_ref);
    let own = whole.and_then(|ranks| ranks.first().copied());
    let mut counted: Vec<(&Path, Option<u32>, usize)> = Vec::new();
    for (rank, source) in made_of.sources.iter().enumerate() {
        let (of, line) = (&*source.script, source.line);
        let is_own = own == Some(rank);
        let is_said = counted.iter().any(|it| (it.0, it.1) == (of, line));
        if source.motions > 0 && !is_own && !is_said {
            counted.push((of, line, source.motions));
        }
    }
    let lines = counted.into_iter().map(|(of, line, count)| {
        let of = facts::relative(folder, of);
        let model = match line {
            Some(line) => format!("{of}:{line}"),
            None => of,
        };
        let are = if count == 1 {
            "movement is"
        } else {
            "movements are"
        };
        format!(
            "{} {are} left out, of {model}: a model does not write those of what it places",
            grouped(count as u64)
        )
    });
    lines.collect()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;

    use kassets_core::changes::Choices;
    use kassets_core::solids::Detail;

    use super::*;

    /// A script that is written while its movements are noted leaves an export that is out of date,
    /// not one that says it is of the new text.
    #[test]
    fn a_script_written_while_its_movements_are_noted_is_seen() {
        let root = tempfile::tempdir().unwrap();
        let at = |name: &str| root.path().canonicalize().unwrap().join(name);
        fs::write(at("kassets.toml"), "").unwrap();
        fs::write(at("door.kasset"), "one").unwrap();
        fs::write(at("away.luau"), "one").unwrap();
        let exports = Exports::of(&Folder::open(root.path()).unwrap()).unwrap();
        let script = at("door.kasset");
        let files = [script.clone()];
        let inputs = Inputs {
            script: &script,
            variant: None,
            settings: &Choices::default(),
            detail: Detail::Fine,
            files: &files,
        };
        let first = exports.origin(&inputs).unwrap();
        let clips = Clips {
            files: Files {
                scripts: vec![script.clone(), at("away.luau")],
                ..Files::default()
            },
            ..Clips::default()
        };
        let all = clips.origin(first.clone(), &exports, &inputs).unwrap();
        assert!(!all.is_as(&first), "what the movements read is not in it");

        fs::write(&script, "two").unwrap();
        let mixed = clips.origin(first.clone(), &exports, &inputs).unwrap();
        assert!(mixed.is_as(&first));
        assert!(!exports.origin(&inputs).unwrap().is_as(&mixed));
    }

    /// A build notes all the movements of a model, and a check no other one once its time is over.
    #[test]
    fn no_movement_is_begun_once_the_time_is_over() {
        let root = tempfile::tempdir().unwrap();
        let gate = "return ka.model({ version = 1,
            settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
            motions = {
                ka.motion('open', 'open', 0, 90, { seconds = 1 }),
                ka.motion('close', 'open', 90, 0, { seconds = 1 }),
            },
            make = function(s)
                local leaf = ka.part('leaf', { ka.box(2, 1, 0.1) })
                return ka.part('gate', { leaf:turn('y', s.open) })
            end })";
        let yard = "local gate = require('./gate.kasset')
            return ka.model({ version = 1, make = function()
                return ka.part('yard', { gate:make() })
            end })";
        fs::write(root.path().join("gate.kasset"), gate).unwrap();
        fs::write(root.path().join("yard.kasset"), yard).unwrap();
        let script = Script::named(&root.path().join("yard.kasset"), None).unwrap();
        let (made, _) = script.run(&Asked::default()).unwrap();
        let sources = &made.made_of.sources;
        let source = sources.iter().find(|it| it.motions > 0).unwrap();
        let project = script.folder();

        let all = noted_alone(project, source, 1).unwrap().unwrap();
        assert_eq!(all.movements.len(), 2);
        let runnable = script_alone(project, source).unwrap().unwrap();
        let alone = script.another(runnable, &source.script);
        // It is over when the second one is asked for.
        let asked = Cell::new(0);
        let is_over = || asked.replace(asked.get() + 1) == 1;
        let noted = moves_of(&alone, project, source, false, 1, is_over).unwrap();
        assert!(noted.is_none());
        assert_eq!(asked.get(), 2);
    }
}
