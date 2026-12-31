//! What the parts of a script are made of, whatever they look like, and what there is to say of those that
//! are to be broken into pieces. `docs/scripts.md` says it for whoever writes one.

use serde::Serialize;

use crate::facts::PartFacts;
use crate::made_of::MadeOf;
use crate::project::{self, Modules};
use crate::report::{Finding, FindingKind};

/// What a part is made of. It is no material: that one is how a surface looks.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Matter {
    /// What a game finds its own numbers by.
    pub name: String,
    /// What an engine holds it by: what its script wrote with `id`, or else its name.
    pub id: String,
    /// The size of the pieces that it is broken into, in metres. None for one that is only a name.
    pub pieces: Option<f64>,
    /// The material of the faces inside, by the `id` that its script wrote, or else by its name. None for
    /// that of the shape.
    pub inside: Option<String>,
    /// Another one gives other pieces. None without `pieces`.
    pub seed: Option<u64>,
}

/// Why a part is not broken as its matter asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotBroken {
    /// It holds so many shapes.
    Shapes(usize),
    /// Its shape has a hole that nothing closes.
    Open,
    /// A file gives it. What holds it has the matter, and not itself.
    File,
}

/// What `ka validate` says of the matters of a script, in a project that turns on these modules. What cannot
/// be broken is only said where something breaks it.
pub fn findings(made_of: &MadeOf, parts: &[PartFacts], modules: &Modules) -> Vec<Finding> {
    match modules.destruction {
        Some(true) => cannot_be_broken(made_of, parts),
        Some(false) => Vec::new(),
        None => not_said(made_of).into_iter().collect(),
    }
}

/// That a script asks for `destruction`, for a project that has no line for it.
pub fn not_said(made_of: &MadeOf) -> Option<Finding> {
    let what = format!(
        "a script asks for the module destruction, and no line turns it on: write destruction = true under \
         [modules] in {}, or destruction = false to leave it off",
        project::FILE
    );
    made_of
        .asks_for_destruction()
        .then(|| Finding::new(FindingKind::ModuleNotSaid, "", what))
}

fn cannot_be_broken(made_of: &MadeOf, parts: &[PartFacts]) -> Vec<Finding> {
    let all = parts.iter().zip(&made_of.not_broken);
    let all = all.filter_map(|(part, why)| {
        let why = match (*why)? {
            NotBroken::Shapes(count) => format!(
                "it holds {count} shapes, and one is broken at a time. Give each its own part"
            ),
            NotBroken::Open => {
                "its shape is open, and has no inside. Close it, as ka.skin does without \"open\""
                    .to_owned()
            }
            NotBroken::File => {
                "a file gives it, and has no matter. Make its shape in a script, which says its own"
                    .to_owned()
            }
        };
        let what = format!("it cannot be broken into pieces: {why}");
        let path = part.path.clone();
        let finding = Finding::new(FindingKind::CannotBreak, path.clone(), what);
        Some(finding.about(Some(path), None))
    });
    all.collect()
}
