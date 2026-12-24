//! A model as it is seen under its changes, ready to be written in a file.

use crate::changes::Looks;
use crate::glb::WriteError;
use crate::{Folder, Limits, Model};

/// A model as it is seen.
#[derive(Debug)]
pub struct Seen {
    pub model: Model,
    /// What it does not hold as it is seen, one sentence each.
    pub lost: Vec<String>,
}

pub fn as_seen(
    model: &Model,
    _looks: &Looks,
    _folder: &Folder,
    _limits: &Limits,
) -> Result<Seen, WriteError> {
    Ok(Seen {
        model: model.clone(),
        lost: Vec::new(),
    })
}
