//! What a model is made of besides its own file. Whoever keeps something made from a model looks at
//! this to know whether it is still right, without reading the model again.

use std::path::PathBuf;

use crate::made_of::{ModelKind, Placed};

/// Filled as far as a reading went, also when it ends with an error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// The real paths of the files the model uses, in the opened folder.
    pub files: Vec<PathBuf>,
    /// The files of geometry that were not found, as the model writes them:
    /// [`Folder::find_uri`](crate::Folder::find_uri) says whether one has come.
    pub missing: Vec<String>,
    /// The names pictures were looked for by, sorted: the answer is still the same as long as
    /// [`pictures_named`](crate::pictures_named) gives the same files.
    pub names: Vec<String>,
    /// The models that it places itself, for a script that was run: see
    /// [`MadeOf::placed`](crate::made_of::MadeOf::placed).
    pub placed: Vec<Placed>,
    /// What the script says the model is, when it was run and says it.
    pub kind: Option<ModelKind>,
    /// Whether the script says that the model is of use alone, when it was run.
    pub standalone: bool,
}
