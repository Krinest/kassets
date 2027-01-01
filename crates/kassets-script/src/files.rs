//! The files a run went through.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A script may look for names without end.
const MOST_MISSING: usize = 1_000;

/// What a script used, by the real paths: the model is right as long as they do not change. Filled as
/// far as the run went, also when it ends with an error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    /// The one that was run, then those it asked for, in the order they were first read.
    pub scripts: Vec<PathBuf>,
    /// Those of its materials, whether a shape wears them or not.
    pub textures: Vec<PathBuf>,
    /// The files of the variants that were asked for, whether they are right or not. Their pictures are
    /// among the textures.
    pub variants: Vec<PathBuf>,
    /// The files that [`ka.file`](crate::api) placed, whether they could be read or not, the files that
    /// hold their data, and the record that refused one as an export. Their pictures are among the
    /// textures.
    pub models: Vec<PathBuf>,
    /// The texts of the places that a hand gave to the pieces of a model, whether they are right or not.
    pub placed: Vec<PathBuf>,
    /// The `kassets.toml` that gave its size to a file that was placed: the model is made again when it
    /// changes. It is not among those that are read: an export counts the sizes alone.
    pub project: Option<PathBuf>,
    /// Scripts, textures, variants and files that were not found: the script may be right once they come.
    pub missing: Vec<PathBuf>,
}

impl Files {
    /// All those that were read, the scripts first.
    pub fn read(&self) -> impl Iterator<Item = &PathBuf> {
        let scripts = self.scripts.iter();
        let others = self.textures.iter().chain(&self.variants);
        scripts
            .chain(others)
            .chain(&self.models)
            .chain(&self.placed)
    }

    /// What was read and what was not found, after `before`, each once.
    pub fn after(&self, mut before: Vec<PathBuf>) -> Vec<PathBuf> {
        for file in self.read().chain(&self.missing) {
            add(&mut before, file);
        }
        before
    }

    /// Whether all that was not found is listed: past so many, no more is.
    pub fn has_all_missing(&self) -> bool {
        self.missing.len() < MOST_MISSING
    }

    /// With those of another run of the same script.
    pub fn also(&mut self, other: &Self) {
        for file in &other.scripts {
            add(&mut self.scripts, file);
        }
        for file in &other.textures {
            add(&mut self.textures, file);
        }
        for file in &other.variants {
            add(&mut self.variants, file);
        }
        for file in &other.models {
            add(&mut self.models, file);
        }
        for file in &other.placed {
            add(&mut self.placed, file);
        }
        if self.project.is_none() {
            self.project.clone_from(&other.project);
        }
        for file in &other.missing {
            if self.missing.len() < MOST_MISSING {
                add(&mut self.missing, file);
            }
        }
    }
}

/// Shared with whoever waits for the run, which may be left to itself.
#[derive(Clone, Default)]
pub struct Used(Arc<Mutex<Files>>);

impl Used {
    pub fn script(&self, path: &Path) {
        add(&mut self.lock().scripts, path);
    }

    pub fn texture(&self, path: &Path) {
        add(&mut self.lock().textures, path);
    }

    pub fn variant(&self, path: &Path) {
        add(&mut self.lock().variants, path);
    }

    pub fn model(&self, path: &Path) {
        add(&mut self.lock().models, path);
    }

    pub fn placed(&self, path: &Path) {
        add(&mut self.lock().placed, path);
    }

    pub fn project(&self, path: &Path) {
        self.lock().project = Some(path.to_owned());
    }

    pub fn missing(&self, path: &Path) {
        let mut files = self.lock();
        if files.missing.len() < MOST_MISSING {
            add(&mut files.missing, path);
        }
    }

    pub fn so_far(&self) -> Files {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Files> {
        // A panic cannot leave a list half written.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn add(files: &mut Vec<PathBuf>, path: &Path) {
    if !files.iter().any(|known| known == path) {
        files.push(path.to_owned());
    }
}
