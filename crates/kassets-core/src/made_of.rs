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
    /// The variant it was given, by the name of its file without `.toml`. Its settings are not among
    /// those above.
    pub variant: Option<String>,
    /// The real path of the file it is, for one that `ka.file` gives. `script` and `line`
    /// are then where it is asked for.
    pub file: Option<Arc<Path>>,
}

/// The sources of the parts of a model. Nothing for a file.
#[derive(Clone, Debug, Default)]
pub struct MadeOf {
    /// Each once.
    pub sources: Vec<Source>,
    /// For each part of the model, the ranks of those that gave it: the last one first, then those
    /// whose part it gave back as it was. None for a part that is no occurrence.
    pub parts: Vec<Option<Arc<[usize]>>>,
    /// For each part of the model, the text to read beside its name.
    pub labels: Vec<Option<Arc<str>>>,
    /// For each part of the model, whether its shapes are those of a mirror: no part is mirrored
    /// itself, the mirror goes down into the shapes.
    pub mirrored: Vec<bool>,
}

impl MadeOf {
    /// That of the model once changes are put on it, from what each part became.
    pub fn left(self, became: &[Option<usize>]) -> Self {
        Self {
            sources: self.sources,
            parts: left_of(self.parts, became),
            labels: left_of(self.labels, became),
            mirrored: left_of(self.mirrored, became),
        }
    }
}

/// They keep their order, and the zones come after all of them.
fn left_of<T>(parts: Vec<T>, became: &[Option<usize>]) -> Vec<T> {
    let parts = parts.into_iter().zip(became);
    let left = parts.filter(|(_, became)| became.is_some());
    left.map(|(part, _)| part).collect()
}
