//! The opened folder: the only place files are read from.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use percent_encoding::percent_decode_str;

/// The folder opened by the user. Every file a model names goes through it.
#[derive(Clone, Debug)]
pub struct Folder {
    root: PathBuf,
}

/// Why a file of the folder is not read.
#[derive(Debug)]
pub enum FolderError {
    /// It is an address, not a path: `http:`, `file:`…
    Address,
    /// The path, or the link it goes through, leaves the opened folder.
    Outside,
    NotFound,
    /// A folder, a device…
    NotAFile,
    TooLarge {
        size: u64,
        most: u64,
    },
    Io(io::Error),
}

impl fmt::Display for FolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Address => f.write_str("it is an address, and only files are read"),
            Self::Outside => f.write_str("it is outside the opened folder"),
            Self::NotFound => f.write_str("the file is not found"),
            Self::NotAFile => f.write_str("it is not a file"),
            Self::TooLarge { size, most } => {
                write!(f, "the file has {size} bytes, more than the {most} allowed")
            }
            Self::Io(error) => write!(f, "the file cannot be read: {error}"),
        }
    }
}

impl std::error::Error for FolderError {}

impl From<io::Error> for FolderError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Self::NotFound,
            _ => Self::Io(error),
        }
    }
}

impl Folder {
    pub fn open(root: &Path) -> io::Result<Self> {
        let root = fs::canonicalize(root)?;
        if !root.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        Ok(Self { root })
    }

    /// The real path of the folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The real path of a file, once every link is followed, if it is in the folder.
    pub fn locate(&self, path: &Path) -> Result<PathBuf, FolderError> {
        let real = fs::canonicalize(path)?;
        if !real.starts_with(&self.root) {
            return Err(FolderError::Outside);
        }
        if !real.is_file() {
            return Err(FolderError::NotAFile);
        }
        Ok(real)
    }

    /// The file a model names by a path, from the real folder the model is in.
    pub fn find(&self, from: &Path, written: &str) -> Result<PathBuf, FolderError> {
        match scheme(written) {
            // The drive of another system.
            Some(name) if name.len() == 1 => Err(FolderError::Outside),
            Some(_) => Err(FolderError::Address),
            None => self.find_path(from, written),
        }
    }

    /// The file a model names by a relative address, where a space is written `%20`.
    pub fn find_uri(&self, from: &Path, written: &str) -> Result<PathBuf, FolderError> {
        if scheme(written).is_some() {
            return self.find(from, written);
        }
        let decoded = percent_decode_str(written)
            .decode_utf8()
            .map_err(|_| FolderError::NotFound)?;
        self.find_path(from, &decoded)
    }

    fn find_path(&self, from: &Path, written: &str) -> Result<PathBuf, FolderError> {
        // Many tools write the separators of Windows, wherever they run.
        let written = written.replace('\\', "/");
        // What leaves the folder by its name alone is refused before the disk is asked: a path can
        // be enough to wake a network drive.
        let path = without_dots(&from.join(written)).ok_or(FolderError::Outside)?;
        if !path.starts_with(&self.root) {
            return Err(FolderError::Outside);
        }
        self.locate(&path)
    }

    /// The bytes of a file of the folder, if it has no more than `most`.
    pub fn read(&self, path: &Path, most: u64) -> Result<Vec<u8>, FolderError> {
        let file = File::open(self.locate(path)?)?;
        let size = file.metadata()?.len();
        if size > most {
            return Err(FolderError::TooLarge { size, most });
        }
        let mut bytes = Vec::new();
        // The file may grow while it is read.
        file.take(most).read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

/// The `http` of `http://…`. A drive, `C:`, looks like one.
fn scheme(written: &str) -> Option<&str> {
    let (name, _) = written.split_once(':')?;
    let known = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
    (name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(known)).then_some(name)
}

/// The path with its `.` and `..` resolved by name. None when it climbs above the root.
fn without_dots(path: &Path) -> Option<PathBuf> {
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !clean.pop() {
                    return None;
                }
            }
            other => clean.push(other),
        }
    }
    Some(clean)
}
