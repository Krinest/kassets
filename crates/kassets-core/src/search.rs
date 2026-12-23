//! Models found by their name and by the folders they are in, whatever the accents and the case.
//! It works on names already listed and reads nothing: a window can ask at each key.

use std::path::{Path, PathBuf};

/// The names of the models of a folder, prepared once.
pub struct Index;

/// What is looked for.
pub struct Query;

impl Query {
    pub fn new(_text: &str) -> Option<Self> {
        Some(Self)
    }
}

impl Index {
    pub fn new(_paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Self
    }

    pub fn search(&self, _query: &Query) -> Vec<&Path> {
        Vec::new()
    }
}
