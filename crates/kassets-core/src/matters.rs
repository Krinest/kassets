//! What the parts of a script are made of, whatever they look like, and what there is to say of those that
//! are to be broken into pieces. `docs/scripts.md` says it for whoever writes one.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

use serde::Serialize;

use crate::facts::PartFacts;
use crate::made_of::{MadeOf, path_from};
use crate::model::Surface;
use crate::project::{self, Modules};
use crate::report::{Finding, FindingKind};
use crate::solids::{Form, Pieces, Solid, grouped};

/// The smallest size of the pieces that a matter may ask for, in metres: under a centimetre, they are dust, that a
/// game draws otherwise.
pub const SMALLEST_PIECE: f64 = 0.01;

/// What a part is made of. It is no material: that one is how a surface looks. Its name and its `id` are what
/// a game knows, and go together. How it is broken is of each call: a wall may be large and another one small.
#[derive(Clone, Debug, PartialEq)]
pub struct Matter {
    /// What a game finds its own numbers by.
    pub name: String,
    /// What an engine holds it by: what its script wrote with `id`, or else its name.
    pub id: String,
    /// The size of the pieces that it is broken into, in metres. None for one that is only a name.
    pub pieces: Option<f64>,
    /// None for lumps, and without `pieces`.
    pub into: Option<Form>,
    /// The material of the faces inside, by the `id` that its script wrote, or else by its name. None for
    /// that of the shape.
    pub inside: Option<String>,
    /// Another one gives other pieces. None without `pieces`.
    pub seed: Option<u64>,
}

/// What tells a matter from the others of a script, by its name, and one way to break it from another.
pub type Way = (
    String,
    Option<u64>,
    Option<Form>,
    Option<String>,
    Option<u64>,
);

impl Matter {
    pub fn way(&self) -> Way {
        let pieces = self.pieces.map(f64::to_bits);
        let inside = self.inside.clone();
        (self.name.clone(), pieces, self.into, inside, self.seed)
    }

    /// What it breaks a shape into. None for one that is only a name.
    pub fn breaks_into(&self) -> Option<Pieces> {
        let into = self.into;
        self.pieces.map(|size| Pieces { size, into })
    }
}

/// A matter for whoever reads, once for all the ways that a model breaks it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MatterFacts {
    pub name: String,
    pub id: String,
    /// Each way once, in the order they are met. Empty for one that is only a name.
    pub breaks: Vec<BreakFacts>,
}

/// One way to break a matter: see [`Matter`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BreakFacts {
    pub pieces: f64,
    pub into: Option<Form>,
    pub inside: Option<String>,
    pub seed: u64,
}

impl MatterFacts {
    /// Those of a model, in the order they are met: two of one identity are one.
    pub fn of<'a>(matters: impl Iterator<Item = &'a Matter>) -> Vec<Self> {
        let mut all: Vec<Self> = Vec::new();
        let mut known: HashMap<&str, usize> = HashMap::new();
        for matter in matters {
            let at = *known.entry(&matter.id).or_insert(all.len());
            if at == all.len() {
                all.push(Self {
                    name: matter.name.clone(),
                    id: matter.id.clone(),
                    breaks: Vec::new(),
                });
            }
            if let Some(pieces) = matter.pieces {
                all[at].breaks.push(BreakFacts {
                    pieces,
                    into: matter.into,
                    inside: matter.inside.clone(),
                    seed: matter.seed.unwrap_or_default(),
                });
            }
        }
        all
    }
}

/// Why a part is not broken as its matter asks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NotBroken {
    /// Its shape has a hole that nothing closes.
    Open,
    /// One of so many shapes that it holds has one.
    OneOpen(usize),
    /// A file gives it. What holds it has the matter, and not itself.
    File,
    /// It holds no shape that has its matter, and models that keep their own.
    Placed,
    /// Pieces of this size, in metres, leave it in one.
    Whole(f64),
    /// Splinters of this size, in metres, leave it in one.
    Splinters(f64),
    /// The same, and so would those of [`SMALLEST_PIECE`].
    Thin(f64),
    /// It is larger than these pieces, that its matter asks for, and all that would come off it is too small to be
    /// one. Known once it is broken.
    Joined(Pieces),
    /// What its shapes break into is one piece: they go far into each other, or are small and go with a large one.
    /// Known once it is broken, but for what [`stays_in_one`](crate::solids::BrokenPart::stays_in_one) tells before.
    Tied(Pieces),
    /// It is a rope, which a game cuts where it chooses: nothing is said of it.
    Rope,
}

/// See [`NotBroken::same_size`].
pub(crate) type SameSize = (Option<Form>, u8, u64);

impl NotBroken {
    /// For a shape that [`Solid::stays_whole`] says of these pieces.
    pub fn too_large(shape: &Solid, pieces: Pieces) -> Self {
        let Pieces { size, into } = pieces;
        let least = Pieces {
            size: SMALLEST_PIECE,
            into,
        };
        match into {
            None => Self::Whole(size),
            Some(Form::Splinters) if shape.stays_whole(least) => Self::Thin(size),
            Some(Form::Splinters) => Self::Splinters(size),
        }
    }

    /// What the parts have in common that one size leaves in one, with a number for each reason: they are said
    /// once. None for another reason.
    pub(crate) fn same_size(self) -> Option<SameSize> {
        match self {
            Self::Whole(size) => Some((None, 0, size.to_bits())),
            Self::Splinters(size) => Some((Some(Form::Splinters), 0, size.to_bits())),
            Self::Thin(size) => Some((Some(Form::Splinters), 1, size.to_bits())),
            Self::Tied(Pieces { size, into }) => Some((into, 2, size.to_bits())),
            _ => None,
        }
    }
}

impl fmt::Display for NotBroken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open => f.write_str(
                "its shape is open, and has no inside. Close it, as ka.skin does without \"open\"",
            ),
            Self::OneOpen(count) => write!(
                f,
                "one of its {} shapes is open, and has no inside. Close it, as ka.skin does without \"open\", \
                 or give it its own part",
                grouped(*count as u64)
            ),
            Self::File => f.write_str(
                "a file gives it, and has no matter. Make its shape in a script, which says its own",
            ),
            Self::Placed => f.write_str(
                "it has no shape of its own, and a model that is placed keeps its own matter. Say the matter in \
                 the script of that model",
            ),
            Self::Whole(size) => write!(
                f,
                "pieces of {size} m are too large for it, and leave it in one. Write a smaller size, as half of \
                 its longest side or less, or ka.matter(\"…\") without \"pieces\", to keep it whole"
            ),
            Self::Splinters(size) => write!(
                f,
                "splinters of {size} m are too large for it, and leave it in one. Write a smaller size, as half of \
                 its width or a sixteenth of its length, and {SMALLEST_PIECE} at least"
            ),
            Self::Rope => f.write_str("it is a rope, which a game cuts where it chooses"),
            Self::Thin(size) => write!(
                f,
                "splinters of {size} m are too large for it, and leave it in one, as the smallest would, of \
                 {SMALLEST_PIECE} m. Leave \"into\" out, for lumps of half of its longest side or less, or \
                 \"pieces\" too, to keep it whole"
            ),
            Self::Joined(pieces) => write!(
                f,
                "in {} of {} m, what would come off is too small to be a piece, and it stays in one. Write a \
                 smaller size",
                called(pieces.into),
                pieces.size
            ),
            Self::Tied(pieces) => write!(
                f,
                "in {} of {} m, its shapes stay in one: they go far into each other, or are too small to come off \
                 alone. Write a smaller size, or give what comes off its own part",
                called(pieces.into),
                pieces.size
            ),
        }
    }
}

fn called(into: Option<Form>) -> &'static str {
    match into {
        None => "pieces",
        Some(Form::Splinters) => "splinters",
    }
}

/// The shapes of a part that is broken, kept for what breaks it: a model holds only its triangles.
#[derive(Clone, Debug)]
pub struct Breakable {
    /// In the order of the script.
    pub shapes: Vec<Painted>,
    /// The material that the matter gives the faces inside, by its place in the model. None for that of each shape.
    pub inside: Option<usize>,
}

/// A shape of a part, and what it wears.
#[derive(Clone, Debug)]
pub struct Painted {
    /// As the mesh of the part has it, in its mirror too.
    pub shape: Solid,
    /// For each mark of its faces.
    pub faces: Vec<Faces>,
    /// The material of the shape, by its place in the model.
    pub paint: Option<usize>,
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
/// be broken is only said where something breaks it. `root` is that of the project.
pub fn findings(
    made_of: &MadeOf,
    parts: &[PartFacts],
    modules: &Modules,
    root: &Path,
) -> Vec<Finding> {
    match modules.destruction {
        Some(true) => cannot_be_broken(made_of, parts),
        Some(false) => Vec::new(),
        None => not_said(made_of, root).into_iter().collect(),
    }
}

/// That a script asks for `destruction`, for a project that has no line for it. It names the line of the matter,
/// or of what a point holds when nothing is to be broken, which may be in a script that the model asks for. What
/// holds a rope is there without the module, and asks for nothing.
pub fn not_said(made_of: &MadeOf, root: &Path) -> Option<Finding> {
    let line = match made_of.first_to_break() {
        Some(first) => made_of.matter_lines.get(first).and_then(Option::as_ref),
        None => {
            let mut fixings = made_of.fixings.iter();
            fixings.find(|it| !made_of.is_on_rope(it))?.line.as_ref()
        }
    };
    let who = match line {
        Some((script, line)) => format!("{}:{line}", path_from(root, script)),
        None => "a script".to_owned(),
    };
    let what = format!(
        "{who} asks for the module destruction, and no line turns it on: write destruction = true under \
         [modules] in {}, or destruction = false to leave it off",
        project::FILE
    );
    Some(Finding::new(FindingKind::ModuleNotSaid, "", what))
}

fn cannot_be_broken(made_of: &MadeOf, parts: &[PartFacts]) -> Vec<Finding> {
    let mut findings: Vec<Finding> = Vec::new();
    // Hundreds of posts may be too thin for the same pieces: they are said once, at the first.
    let mut whole: HashMap<SameSize, usize> = HashMap::new();
    for (part, why) in parts.iter().zip(&made_of.not_broken) {
        let Some(why) = *why else {
            continue;
        };
        if why == NotBroken::Rope {
            continue;
        }
        if let Some(same) = why.same_size() {
            let next = findings.len();
            let at = *whole.entry(same).or_insert(next);
            if at < next {
                findings[at].count += 1;
                continue;
            }
        }
        let what = format!("it cannot be broken into pieces: {why}");
        let path = part.path.clone();
        let finding = Finding::new(FindingKind::CannotBreak, path.clone(), what);
        findings.push(finding.about(Some(path), None));
    }
    findings
}
