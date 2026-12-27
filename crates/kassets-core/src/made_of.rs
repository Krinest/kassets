//! What the parts of a script came from, as it is noted while they are made. What is said of it is in
//! [`Facts`](crate::facts::Facts), and `docs/assemblies.md` says it for whoever reads it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::Model;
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

/// A model that another one places itself, as the list of the window says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Its script, or the file it is, from the root of the project. None for a model that stays in the
    /// script that places it, and for a script outside of the root.
    pub path: Option<PathBuf>,
    /// Its file without its folders and its extension, or `street:5` for a model that stays at line 5 of
    /// `street.luau`.
    pub name: String,
    /// How many times the model places it itself.
    pub times: u32,
}

impl MadeOf {
    /// What the model places itself, in the order of its parts, each once whatever the settings and the
    /// variant it was given. What those hold is not there, nor the model itself: it is no tree.
    pub fn placed(&self, model: &Model, root: &Path) -> Vec<Placed> {
        let own = |part: usize| self.parts.get(part)?.as_ref()?.first().copied();
        // The nearest source around each part: the last one of its list, which gave it back.
        let mut around: Vec<Option<usize>> = Vec::with_capacity(model.parts.len());
        for (at, part) in model.parts.iter().enumerate() {
            let parent = part
                .parent
                .and_then(|parent| around.get(parent).copied().flatten());
            let last = self
                .parts
                .get(at)
                .and_then(|it| it.as_ref()?.last().copied());
            around.push(last.or(parent));
        }
        let root_part = model.parts.iter().position(|part| part.parent.is_none());
        let Some(itself) = root_part.and_then(own) else {
            return Vec::new();
        };
        let script = self.sources.get(itself).map(|it| it.script.clone());
        let mut placed: Vec<Placed> = Vec::new();
        // A street may place a thousand lamps.
        let mut known: HashMap<(Option<PathBuf>, String), usize> = HashMap::new();
        for (at, part) in model.parts.iter().enumerate() {
            let Some(source) = own(at).filter(|source| *source != itself) else {
                continue;
            };
            let parent = part
                .parent
                .and_then(|parent| around.get(parent).copied().flatten());
            if parent != Some(itself) {
                continue;
            }
            let Some(source) = self.sources.get(source) else {
                continue;
            };
            let stem = |path: &Path| {
                let stem = path.file_stem().unwrap_or_default();
                stem.to_string_lossy().into_owned()
            };
            let inside = |path: &Path| path.strip_prefix(root).ok().map(Path::to_owned);
            let (path, name) = match (&source.file, source.line) {
                (Some(file), _) => (inside(file), stem(file)),
                (None, Some(line)) => (None, format!("{}:{line}", stem(&source.script))),
                // A model that makes itself is not said to place itself.
                (None, None) if script.as_ref() == Some(&source.script) => continue,
                (None, None) => (inside(&source.script), stem(&source.script)),
            };
            let next = placed.len();
            let at = *known.entry((path.clone(), name.clone())).or_insert(next);
            match placed.get_mut(at) {
                Some(there) => there.times = there.times.saturating_add(1),
                None => placed.push(Placed {
                    path,
                    name,
                    times: 1,
                }),
            }
        }
        placed
    }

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
