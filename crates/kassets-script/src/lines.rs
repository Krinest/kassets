//! The lines of the scripts that led to each part. They are noted as the shapes and the parts are made,
//! from outside: the scripts see nothing of it, and what they give is the same.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use mlua::Lua;

/// The calls looked at, from what is made: a function that calls itself may be in thousands.
const DEEPEST: usize = 100;

/// A line of a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Line {
    /// Its rank in [`Lines::scripts`].
    pub script: u32,
    /// From 1.
    pub line: u32,
}

/// The lines that were running when something was made, the innermost first, each once. Those that are
/// the same are kept once: a loop has one for all it makes.
pub type Calls = Arc<[Line]>;

/// A script that ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RanScript {
    /// Its real path.
    pub path: PathBuf,
    /// What tells its text from any other, as it is shown: that of
    /// [`number_of`](kassets_core::unsaved::number_of). Empty when it is not a text.
    pub number: String,
    /// The identity that it wrote for the model it gives back, when it wrote one.
    pub id: Option<Arc<str>>,
}

/// The lines that led to each part of a model. Nothing for a file.
#[derive(Clone, Debug, Default)]
pub struct Lines {
    scripts: Vec<RanScript>,
    /// In the order of the parts of the model.
    parts: Vec<Lead>,
}

/// What led to one part.
#[derive(Clone, Debug)]
pub(crate) struct Lead {
    /// Where the part itself was made: the last name it was given comes first.
    pub own: Vec<Calls>,
    /// Those of its shapes, shared by its copies.
    pub shapes: Arc<[Shaped]>,
    /// Where each of its shapes was made, in their order, which its pieces and its refusals say them by.
    pub each: Arc<[Calls]>,
}

/// The shapes of a part that have one material, by its place in the model.
#[derive(Clone, Debug)]
pub(crate) struct Shaped {
    pub material: Option<usize>,
    pub calls: Vec<Calls>,
}

impl Lines {
    pub(crate) fn new(scripts: Vec<RanScript>, parts: Vec<Lead>) -> Self {
        Self { scripts, parts }
    }

    pub fn scripts(&self) -> &[RanScript] {
        &self.scripts
    }

    /// Whether a line is of a script, by its real path.
    pub fn is_of(&self, line: Line, script: &Path) -> bool {
        let ran = self.scripts.get(line.script as usize);
        ran.is_some_and(|ran| ran.path == script)
    }

    /// Whether what is told of a script is of this text, by its number.
    pub fn is_right(&self, script: &Path, number: &str) -> bool {
        // One that failed, was caught and was asked for again is there twice.
        let mut own = self.scripts.iter().filter(|ran| ran.path == script);
        let is_there = own.clone().next().is_some();
        is_there && !number.is_empty() && own.all(|ran| ran.number == number)
    }

    /// Where a part was made, by its place in the model.
    pub fn of_part(&self, part: usize) -> impl Iterator<Item = &Calls> {
        self.parts.get(part).into_iter().flat_map(|lead| &lead.own)
    }

    /// Where the shapes of a part that have a material were made.
    pub fn of_shapes(&self, part: usize, material: Option<usize>) -> impl Iterator<Item = &Calls> {
        let lead = self.parts.get(part).into_iter();
        let shaped = lead.flat_map(|lead| lead.shapes.iter());
        let shaped = shaped.filter(move |shaped| shaped.material == material);
        shaped.flat_map(|shaped| &shaped.calls)
    }

    /// Where a shape of a part was made, by its rank among the shapes of the part.
    pub fn of_shape(&self, part: usize, rank: u32) -> Option<&Calls> {
        self.parts.get(part)?.each.get(rank as usize)
    }
}

/// The lines of the scripts that are running, the innermost first. What a coroutine makes has only the
/// lines of that one.
pub(crate) fn running(lua: &Lua) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for level in 0..DEEPEST {
        let line = lua.inspect_stack(level, |call| {
            let source = call.source();
            // `@0` is the first script: what is not one of them has another name.
            let script = source.short_src.as_deref()?.strip_prefix('@')?;
            Some(Line {
                script: script.parse().ok()?,
                line: call.current_line()?.try_into().ok()?,
            })
        });
        match line {
            None => break,
            Some(Some(line)) if !lines.contains(&line) => lines.push(line),
            Some(_) => {}
        }
    }
    lines
}
