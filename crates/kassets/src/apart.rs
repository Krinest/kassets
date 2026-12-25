//! What a file of a folder is for a command that lists them: a model, a file beside the models, or the
//! export of one. The window says the same. The scripts are read, and none is run.

use std::path::{Path, PathBuf};

use kassets_core::Folder;
use kassets_core::exports::{Exports, Filed, Numbers};
use kassets_core::scripts::is_script;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A script, or a file in a folder that has no script.
    Model,
    /// No script of the folder made it.
    File,
    Export,
}

/// The kinds of what [`Folder::models_and_scripts`] gives.
pub struct Apart {
    has_script: bool,
    exports: Filed,
}

/// An export that is said, by paths from the folder.
#[derive(Serialize)]
pub struct Exported {
    pub file: String,
    pub script: String,
}

impl Apart {
    /// An export is only one when its script is listed, and records that cannot be read hide nothing.
    pub fn of(folder: &Folder, listed: &[PathBuf]) -> Self {
        let has_script = listed.iter().any(|file| is_script(file));
        let filed = || {
            let exports = Exports::of(folder).ok()?;
            Some(exports.filed(&exports.list().ok()?, &mut Numbers::default()))
        };
        let mut exports = has_script.then(filed).flatten().unwrap_or_default();
        exports.retain(|_, script| listed.contains(script));
        Self {
            has_script,
            exports,
        }
    }

    /// `file` is a whole path.
    pub fn kind(&self, file: &Path) -> Kind {
        if is_script(file) || !self.has_script {
            Kind::Model
        } else if self.exports.contains_key(file) {
            Kind::Export
        } else {
            Kind::File
        }
    }

    /// The script a file was exported from.
    pub fn script_of(&self, file: &Path) -> Option<&Path> {
        self.exports.get(file).map(PathBuf::as_path)
    }
}
