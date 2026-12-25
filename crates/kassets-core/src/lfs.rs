//! What Git leaves in the place of a file that Git LFS did not download: a few lines of text that
//! say which file it is.

use std::path::Path;

use crate::facts::relative;
use crate::folder::Folder;
use crate::model::{Model, TextureSource};
use crate::report::{Finding, FindingKind, Findings, ReadError, quoted};

const START: &[u8] = b"version https://git-lfs.github.com/spec/v1";

/// The format of Git LFS says that a pointer is smaller than this.
const LARGEST: usize = 1_024;

pub(crate) const NOT_DOWNLOADED: &str =
    "the file was not downloaded by Git LFS (run `git lfs pull`)";

pub(crate) fn is_pointer(bytes: &[u8]) -> bool {
    bytes.len() < LARGEST && bytes.starts_with(START)
}

fn is_pointer_file(folder: &Folder, path: &Path) -> bool {
    // A larger file is refused before it is read.
    let bytes = folder.read(path, LARGEST as u64);
    bytes.is_ok_and(|bytes| is_pointer(&bytes))
}

/// The pictures that were not downloaded are missing ones, wherever they were found.
pub(crate) fn report_textures(model: &mut Model, folder: &Folder, findings: &mut Findings) {
    for (index, texture) in model.textures.iter_mut().enumerate() {
        let name = match &texture.source {
            TextureSource::File(path) if is_pointer_file(folder, path) => relative(folder, path),
            TextureSource::Embedded(bytes) if is_pointer(bytes) => texture.name.clone(),
            _ => continue,
        };
        let what = format!(
            "the texture {} is left out: {NOT_DOWNLOADED}",
            quoted(&name)
        );
        findings.push(Finding::new(FindingKind::NotFound, "", what).without(index));
        texture.source = TextureSource::Missing(name);
        texture.found = None;
    }
}

impl ReadError {
    /// Whether the file only has to be downloaded.
    pub fn is_not_downloaded(&self) -> bool {
        self.what.contains(NOT_DOWNLOADED)
    }
}

impl Finding {
    /// Whether the texture only has to be downloaded.
    pub fn is_not_downloaded(&self) -> bool {
        self.what.contains(NOT_DOWNLOADED)
    }
}
