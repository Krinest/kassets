//! What the parts of a script are made of, whatever they look like, and what there is to say of those that
//! are to be broken into pieces. `docs/scripts.md` says it for whoever writes one.

use std::fmt;

use serde::Serialize;

use crate::facts::PartFacts;
use crate::made_of::MadeOf;
use crate::model::Surface;
use crate::project::{self, Modules};
use crate::report::{Finding, FindingKind};
use crate::solids::Solid;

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

impl fmt::Display for NotBroken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shapes(count) => write!(
                f,
                "it holds {count} shapes, and one is broken at a time. Give each its own part"
            ),
            Self::Open => f.write_str(
                "its shape is open, and has no inside. Close it, as ka.skin does without \"open\"",
            ),
            Self::File => f.write_str(
                "a file gives it, and has no matter. Make its shape in a script, which says its own",
            ),
        }
    }
}

/// The shape of a part that is broken, kept for a build for an engine: a model holds only its triangles.
#[derive(Clone, Debug)]
pub struct Breakable {
    /// As the mesh of the part has it, in its mirror too.
    pub shape: Solid,
    /// For each mark of its faces.
    pub faces: Vec<Faces>,
    /// The material of the shape, by its place in the model.
    pub paint: Option<usize>,
    /// The one that the matter gives the faces inside, in the same way. None for that of the shape.
    pub inside: Option<usize>,
}

/// What the faces of a mark of a shape wear.
#[derive(Clone, Copy, Debug)]
pub struct Faces {
    pub mark: u32,
    /// By its place in the model.
    pub material: Option<usize>,
    /// What [`Solid::surfaces`] is given for them.
    pub pattern: Option<f64>,
    /// What [`cover`] is given, for a sign that shows a material.
    pub cover: Option<f32>,
}

/// Lays the whole of the picture of a material on the faces of its sign: from 0 to 1 in the first set of
/// coordinates, the one that an engine reads, before their metres. The material is that of the script
/// wherever it is worn: `pattern`, how long its pictures are in metres, is taken off here.
pub fn cover(surface: &mut Surface, pattern: f32) {
    surface.uv_sets.swap(0, 1);
    for spot in &mut surface.uv_sets[0] {
        *spot *= pattern;
    }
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
        let why = (*why)?;
        let what = format!("it cannot be broken into pieces: {why}");
        let path = part.path.clone();
        let finding = Finding::new(FindingKind::CannotBreak, path.clone(), what);
        Some(finding.about(Some(path), None))
    });
    all.collect()
}
