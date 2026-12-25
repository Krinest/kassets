//! What the parts of a script came from, as it is noted while they are made. What is said of it is in
//! [`Facts`](crate::facts::Facts), and `docs/assemblies.md` says it for whoever reads it.

use std::path::Path;
use std::sync::Arc;

use crate::changes::Given;

/// A model of a script, with the settings that it was given.
#[derive(Clone, Debug)]
pub struct Source {
    /// The real path of its script.
    pub script: Arc<Path>,
    /// Where it is made in that script. None for the model that the script gives back.
    pub line: Option<u32>,
    /// Those that were given, in the order of the script.
    pub settings: Vec<(String, Given)>,
}

/// The sources of the parts of a model. Nothing for a file.
#[derive(Clone, Debug, Default)]
pub struct MadeOf {
    /// Each once.
    pub sources: Vec<Source>,
    /// For each part of the model, the ranks of those that gave it: the last one first, then those
    /// whose part it gave back as it was. None for a part that is no occurrence.
    pub parts: Vec<Option<Arc<[usize]>>>,
}

impl MadeOf {
    /// That of a model that has only some of the parts, by their places in the whole one.
    pub fn left(mut self, parts: &[usize]) -> Self {
        let left = parts
            .iter()
            .map(|&part| self.parts.get(part).cloned().flatten());
        self.parts = left.collect();
        self
    }
}
