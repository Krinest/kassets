//! A variant that a script puts in its model.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::Variant;
use crate::Folder;
use crate::changes::text::number_of;
use crate::changes::{Changes, TextureFile};
use crate::folder::FolderError;
use crate::solids::grouped;

/// What a script has of a variant. It reaches nothing out of the project, whatever the file says: it is
/// the script that asks, and nobody has looked at that file.
#[derive(Debug, Default)]
pub struct Placed {
    /// Without what is left out. The pictures go from the folder the variant was opened from.
    pub changes: Changes,
    /// The real paths of its pictures.
    pub pictures: Vec<PathBuf>,
    /// Where those that are not there would be.
    pub missing: Vec<PathBuf>,
    /// What is left out, one sentence each.
    pub left: Vec<String>,
}

impl Variant {
    /// What a script of `project`, from which the variant was opened, has of it. Nothing of a picture is
    /// read. None when it has more than `most` of them.
    pub fn placed(&self, project: &Folder, most: usize) -> Option<Placed> {
        let mut placed = Placed::default();
        placed
            .left
            .extend(self.wrong.iter().map(|it| it.to_string()));

        let changes = self.on_parts();
        let mut files: BTreeSet<&TextureFile> = BTreeSet::new();
        for file in changes.pictures() {
            files.insert(file);
            if files.len() > most {
                return None;
            }
        }
        let mut out: BTreeSet<&TextureFile> = BTreeSet::new();
        for file in files {
            let real = match file.is_elsewhere() {
                true => Err(FolderError::Outside),
                false => file.locate(project),
            };
            match real {
                Ok(real) => placed.pictures.push(real),
                Err(FolderError::Address | FolderError::Outside) => {
                    out.insert(file);
                }
                Err(_) => placed.missing.push(project.root().join(file.path())),
            }
        }
        if !out.is_empty() {
            let count = out.len();
            let (are, they) = match count {
                1 => ("picture is", "it is"),
                _ => ("pictures are", "they are"),
            };
            let what = format!(
                "{} {are} out of the project: {they} not worn",
                grouped(count as u64)
            );
            placed.left.push(what);
        }
        if self.changes.zones().next().is_some() {
            let what = "its zones are not put on: only what is set on whole parts is";
            placed.left.push(what.to_owned());
        }
        placed.changes = changes.without_pictures(|file| out.contains(file));
        Some(placed)
    }

    /// Its changes without its zones, nor what is set on them.
    fn on_parts(&self) -> Changes {
        let mut changes = self.changes.clone();
        for (zone, _) in self.changes.zones() {
            changes.put_zone(zone.clone(), None);
        }
        changes
    }

    /// The number of what a script puts on: that of the variant when it has no zone.
    pub(crate) fn placed_number(&self) -> String {
        number_of(&self.on_parts())
    }

    /// The bytes of its file.
    pub fn weight(&self) -> usize {
        self.bytes.len()
    }
}
