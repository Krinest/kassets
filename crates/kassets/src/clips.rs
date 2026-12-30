//! The movements of a script as the clips of its export, by the command and by the window alike: see
//! `docs/movements.md`.

use std::path::Path;

use kassets_core::Folder;
use kassets_core::facts;
use kassets_core::made_of::MadeOf;
use kassets_core::motions::{Clip, Motion, Noted};
use kassets_script::motions::{Unnoted, note};
use kassets_script::{Asked, Files, Made, ScriptError, Stop};

/// Said of a script that declares movements and asks for no clip.
pub const NONE_ASKED: &str =
    "its movements are not written: clips = \"file\" in ka.model writes them";

/// Said of an FBX of a script that asks for clips.
pub const NOT_IN_FBX: &str =
    "the movements are not written in an FBX yet: a GLB holds them as clips";

/// The movements that an export writes, noted before anything else of it is made.
#[derive(Default)]
pub struct Clips {
    noted: Vec<(String, Noted)>,
    /// What the script read at their moments, and what it did not find: the export is made from it
    /// too.
    pub files: Files,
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

/// The movements of the models that a script places, which its file does not hold: how many, once
/// for each model. `script` is the real path of the one that is exported, and `folder` what the
/// others are named from.
pub fn left_out(made_of: &MadeOf, script: &Path, folder: &Folder) -> Vec<String> {
    let mut counted: Vec<(&Path, Option<u32>, usize)> = Vec::new();
    for source in &made_of.sources {
        let (of, line) = (&*source.script, source.line);
        let is_own = line.is_none() && of == script;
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
