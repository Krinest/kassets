//! Reading, model, variants and checks: no GPU, no window.

mod apart;
pub mod boxes;
pub mod by_hand;
pub mod categories;
pub mod changes;
pub mod checking;
mod checks;
mod conflicts;
pub mod content;
pub mod coordinates;
pub mod declared;
pub mod distances;
pub mod engine;
pub mod export;
pub mod exports;
pub mod eyes;
mod faces;
pub mod facts;
pub mod fbx;
pub mod fixings;
pub mod folder;
pub mod glb;
mod gltf;
mod kept;
pub mod known_parts;
pub mod layout;
mod lfs;
pub mod limits;
pub mod looks;
pub mod made_of;
pub mod masks;
pub mod matters;
pub mod meets;
mod memory;
pub mod model;
pub mod motions;
mod own_file;
pub mod pictures;
pub mod pieces;
pub mod pixels;
pub mod project;
pub mod references;
pub mod report;
mod rewrite;
mod roles;
pub mod ropes;
pub mod same;
pub mod scripts;
pub mod search;
pub mod settings;
mod shape;
pub mod sisters;
pub mod sizes;
pub mod solids;
mod sources;
pub mod state;
mod stretch;
pub mod tangents;
mod textures;
pub mod threads;
pub mod times;
mod toml_text;
pub mod trials;
#[cfg(target_os = "linux")]
pub mod trust;
pub mod typed;
#[cfg(target_os = "linux")]
pub mod unsaved;
#[cfg(target_os = "linux")]
pub mod user_cache;
pub mod variants;
pub mod views;
#[cfg(target_os = "linux")]
pub mod watch;
pub mod zones;

use std::path::Path;
use std::time::Duration;

pub use folder::Folder;
/// The vectors and matrices of the model, so that everyone uses the same version.
pub use glam;
pub use model::Model;
/// Where Kassets keeps what is the user's: see the XDG specification.
pub use own_file::folder as user_folder;
pub use own_file::refusal;
pub use report::{Finding, FindingKind, ReadError, ReadErrorKind};
pub use roles::{Role, is_texture};
pub use sources::Sources;
pub use textures::{pictures_named, same_pictures};

use report::Problem;

/// Whether a file is a model Kassets opens, judged on its name alone.
pub fn is_model(path: &Path) -> bool {
    is_fbx(path) || is_gltf(path)
}

/// Whether a file is an FBX, judged on its name alone.
pub fn is_fbx(path: &Path) -> bool {
    has_extension(path, "fbx")
}

fn is_gltf(path: &Path) -> bool {
    has_extension(path, "glb") || has_extension(path, "gltf")
}

fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(wanted))
}

/// What a model may ask for before it is refused.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Bytes of one file: the model, or a file it is made of.
    pub file: u64,
    /// Bytes of what is unpacked from the model: geometry, and the pictures inside it.
    pub memory: u64,
    /// Triangles shown. A mesh counts as many times as it is used.
    pub triangles: u64,
    /// How long an FBX file may take. The library that reads it is not ours, and a few of its
    /// loops can last for hours on a small file. The work of glTF is bounded by the rest.
    pub time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file: 1 << 30,
            memory: 2 << 30,
            triangles: 50_000_000,
            time: Duration::from_secs(60),
        }
    }
}

/// A model, and what there is to say about it.
#[derive(Clone, Debug)]
pub struct Reading {
    pub model: Model,
    pub findings: Vec<Finding>,
}

impl Reading {
    /// A model that a script made, whose textures are files of the folder: one that was not
    /// downloaded is said, as for any other model.
    pub fn made(mut model: Model, folder: &Folder) -> Self {
        let mut findings = report::Findings::default();
        lfs::report_textures(&mut model, folder, &mut findings);
        Self {
            model,
            findings: findings.into_vec(),
        }
    }
}

/// Reads a model of the opened folder. Nothing outside that folder is read, the model included.
///
/// It has the size its file says: [`Reading::corrected`] gives it the one the project says.
pub fn read_model(folder: &Folder, path: &Path, limits: &Limits) -> Result<Reading, ReadError> {
    read_with_sources(folder, path, limits, &mut Sources::default())
}

/// The same, and says what the model is made of.
pub fn read_with_sources(
    folder: &Folder,
    path: &Path,
    limits: &Limits,
    sources: &mut Sources,
) -> Result<Reading, ReadError> {
    let mut read = || {
        if !is_model(path) {
            let what = "this kind of file is not read";
            return Err(Problem::new(ReadErrorKind::NotRead, "", what));
        }
        let real = folder.locate(path).map_err(|e| Problem::file("", e))?;
        let bytes = folder
            .read(&real, limits.file)
            .map_err(|e| Problem::file("", e))?;
        if lfs::is_pointer(&bytes) {
            let what = lfs::NOT_DOWNLOADED;
            return Err(Problem::new(ReadErrorKind::Unreadable, "", what));
        }
        let draft = if is_fbx(path) {
            fbx::read(folder, &real, bytes, limits)
        } else {
            gltf::read(folder, &real, &bytes, limits, sources)
        }?;
        Ok(textures::complete(draft, folder, &real, sources))
    };
    read().map_err(|problem| ReadError {
        file: path.to_owned(),
        kind: problem.kind,
        place: problem.place,
        what: problem.what,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_an_fbx_or_a_gltf_whatever_the_case() {
        assert!(is_model(Path::new("chairs/chair.fbx")));
        assert!(is_model(Path::new("chairs/CHAIR.GLB")));
        assert!(is_model(Path::new("chairs/chair.gltf")));
    }

    #[test]
    fn another_file_is_not_a_model() {
        assert!(!is_model(Path::new("chairs/chair.png")));
        assert!(!is_model(Path::new("chairs/fbx")));
    }
}
