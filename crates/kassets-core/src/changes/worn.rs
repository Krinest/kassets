//! The pictures put on a model in place of its own.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use crate::folder::{FolderError, read_at_most};
use crate::model::Channel;
use crate::roles::PICTURES;
use crate::{Folder, Role, has_extension, sisters};

/// A picture, by its path. It is not read here, and may not be there any more.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextureFile {
    /// With `/` between the folders. It has no `.` nor `..`.
    path: String,
    is_elsewhere: bool,
}

impl TextureFile {
    /// One of the opened folder, by its path from it. None for a path that leaves the folder, that
    /// is not UTF-8 and could not be written, or that is not the one of a picture.
    pub fn inside(path: &Path) -> Option<Self> {
        let steps = path.components().map(|step| match step {
            Component::Normal(name) => name.to_str(),
            _ => None,
        });
        let steps: Vec<&str> = steps.collect::<Option<_>>()?;
        is_picture(path).then(|| Self {
            path: steps.join("/"),
            is_elsewhere: false,
        })
    }

    /// One from elsewhere on the disk, by its whole path.
    pub fn elsewhere(path: &Path) -> Option<Self> {
        let goes_back = path.components().any(|step| step == Component::ParentDir);
        let is_whole = path.is_absolute() && !goes_back && is_picture(path);
        let path = path.to_str().filter(|_| is_whole)?;
        Some(Self {
            path: path.to_owned(),
            is_elsewhere: true,
        })
    }

    /// A file chosen anywhere on the disk, given in full: it may be in the folder all the same.
    /// The disk is asked, and None says that there is no such picture.
    pub fn chosen(folder: &Folder, file: &Path) -> Option<Self> {
        let real = fs::canonicalize(file).ok()?;
        // By its own name: the file behind a link may have another one.
        let named = fs::canonicalize(file.parent()?).ok()?;
        let named = named.join(file.file_name()?);
        if !real.is_file() {
            return None;
        }
        match named.strip_prefix(folder.root()) {
            Ok(inside) if real.starts_with(folder.root()) => Self::inside(inside),
            _ => Self::elsewhere(&named),
        }
    }

    /// From the opened folder, or in full for one from elsewhere.
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn is_elsewhere(&self) -> bool {
        self.is_elsewhere
    }

    /// The real path of the file. Only one that is said to be from elsewhere is found out of the
    /// opened folder.
    pub fn locate(&self, folder: &Folder) -> Result<PathBuf, FolderError> {
        if !self.is_elsewhere {
            return folder.locate(&folder.root().join(&self.path));
        }
        let real = fs::canonicalize(&self.path)?;
        if !real.is_file() {
            return Err(FolderError::NotAFile);
        }
        Ok(real)
    }

    /// The bytes of the file, if it has no more than `most`. One that is said to be from elsewhere is
    /// read there: whoever gives it has decided that it may be.
    pub fn read(&self, folder: &Folder, most: u64) -> Result<Vec<u8>, FolderError> {
        read_at_most(&self.locate(folder)?, most)
    }

    /// The same picture for whoever opens the folder `to`, when the path goes from the folder
    /// `from`. Both are whole. The disk is only asked whether a link leads out of the folder.
    fn rebased(&self, from: &str, to: &str) -> Self {
        let whole = if self.is_elsewhere {
            self.path.clone()
        } else {
            format!("{}/{}", from.trim_end_matches('/'), self.path)
        };
        // One that is not there any more is where its path says.
        let leaves = || fs::canonicalize(&whole).is_ok_and(|real| !real.starts_with(to));
        let inside = Path::new(&whole).strip_prefix(to).ok();
        let inside = inside.and_then(Self::inside).filter(|_| !leaves());
        inside.unwrap_or(Self {
            path: whole,
            is_elsewhere: true,
        })
    }
}

fn is_picture(path: &Path) -> bool {
    PICTURES.iter().any(|kind| has_extension(path, kind))
}

/// A texture that is worn: its pictures, each with what it is for. There is at least one. A copy
/// costs nothing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Worn(Arc<BTreeMap<Role, TextureFile>>);

impl Worn {
    /// None without a file.
    pub fn new(files: BTreeMap<Role, TextureFile>) -> Option<Self> {
        (!files.is_empty()).then(|| Self(Arc::new(files)))
    }

    /// Files of the opened folder, by their paths from it: those
    /// [`Textures::together`](sisters::Textures::together) gives. None when one of them cannot be
    /// written: see [`TextureFile::inside`].
    pub fn inside(files: &BTreeMap<Role, PathBuf>) -> Option<Self> {
        let files = files.iter();
        let files = files.map(|(role, file)| Some((*role, TextureFile::inside(file)?)));
        Self::new(files.collect::<Option<_>>()?)
    }

    /// A file chosen anywhere on the disk, given in full, with those that go with it. The disk is
    /// asked for what is beside it.
    pub fn chosen(folder: &Folder, file: &Path) -> Option<Self> {
        let files = sisters::beside(file).into_iter();
        let files = files.map(|(role, file)| Some((role, TextureFile::chosen(folder, &file)?)));
        Self::new(files.collect::<Option<_>>()?)
    }

    /// See [`Changes::rebased`](super::Changes::rebased).
    pub(crate) fn rebased(&self, from: &str, to: &str) -> Self {
        let files = self.0.iter();
        let files = files.map(|(role, file)| (*role, file.rebased(from, to)));
        Self(Arc::new(files.collect()))
    }

    pub fn files(&self) -> &BTreeMap<Role, TextureFile> {
        &self.0
    }

    /// The picture to read for a role, and where it is in it. A picture of its own comes before the
    /// one where occlusion, roughness and metal are packed.
    pub fn map(&self, role: Role) -> Option<(&TextureFile, Channel)> {
        if let Some(file) = self.0.get(&role) {
            return Some((file, role.channel(false)));
        }
        let packed = self.0.get(&Role::Packed)?;
        role.is_in_packed().then(|| (packed, role.channel(true)))
    }
}
