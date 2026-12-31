//! The movements of a script as the clips of its export, by the command and by the window alike, and those
//! of a model that is placed, noted from its script alone: see `docs/movements.md`.

use std::path::Path;

use kassets_core::engine::{Moves, Moving};
use kassets_core::exports::{ExportError, Exports, Inputs, Origin};
use kassets_core::facts;
use kassets_core::made_of::{MadeOf, Source};
use kassets_core::motions::{Clip, Motion, Noted};
use kassets_core::trust::Trusted;
use kassets_core::{Folder, refusal};
use kassets_script::motions::{Unnoted, note};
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
    /// settings, and the files it read. One that is refused is an error: no clip is left out in
    /// silence.
    pub fn of(
        rest: &Made,
        asked: &Asked,
        mut run: impl FnMut(&Asked) -> Result<(Made, Files), ScriptError>,
    ) -> Result<Self, Unwritten> {
        let mut files = Files::default();
        let mut noted = Vec::with_capacity(rest.motions.len());
        for motion in &rest.motions {
            let run = |asked: &Asked| {
                let (made, read) = run(asked)?;
                files.also(&read);
                Ok(made)
            };
            noted.push((motion.name.clone(), noted_of(motion, rest, asked, run)?));
        }
        Ok(Self { noted, files })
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

/// A movement noted from `rest`, the model as `asked`.
pub fn noted_of(
    motion: &Motion,
    rest: &Made,
    asked: &Asked,
    run: impl FnMut(&Asked) -> Result<Made, ScriptError>,
) -> Result<Noted, Unwritten> {
    note(motion, rest, asked, &Stop::default(), run).map_err(|error| match error {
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

/// The movements of a model, noted from its script alone, with the settings that it was made with. A build
/// for an engine has their values `on_grid`, and a model that is judged as it is placed does not. None for
/// a model that stays in a script, which gives back another one.
pub fn noted_alone(
    project: &Folder,
    source: &Source,
    on_grid: bool,
) -> Result<Option<Moves>, String> {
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
    let asked = Asked {
        settings: settings.collect(),
        detail: source.detail,
        on_grid,
        ..Asked::default()
    };
    let run = |asked: &Asked| script.run(asked).map(|(made, _)| made);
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
            "{count} {are} left out, of {model}: a model does not write those of what it places"
        )
    });
    lines.collect()
}

#[cfg(test)]
mod tests {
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
}
