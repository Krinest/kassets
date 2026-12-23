//! The opened folder: the only place files are read from.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use percent_encoding::percent_decode_str;

use crate::is_model;

use crate::textures::Index;

/// The folder opened by the user. Every file a model names goes through it.
#[derive(Clone, Debug)]
pub struct Folder {
    root: PathBuf,
    /// How many entries a search sees, and how many folders deep it goes.
    most_entries: usize,
    deepest: usize,
    /// The folders already listed, shared by the clones: many models are read from one folder,
    /// which may be a whole home or a network disk.
    listed: Arc<Mutex<HashMap<PathBuf, Arc<Listing>>>>,
    /// The names of those files, sorted once for all the models.
    indexed: Arc<Mutex<Indexes>>,
}

/// By the folder they start from, and whether the folders under it are in.
type Indexes = HashMap<(PathBuf, bool), Arc<Index>>;

/// What a folder held when it was first listed, sorted.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub files: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    /// It holds more than a search sees: none of it is given, as which part would be read first
    /// depends on the disk.
    pub too_many: bool,
    /// The folder, or an entry of it, could not be read.
    unread: bool,
}

/// What is under a folder.
pub(crate) struct Walk {
    /// Every entry that is not a folder, the nearest first.
    pub files: Vec<PathBuf>,
    /// A limit was reached: some were not seen.
    pub cut: bool,
    unread: Vec<PathBuf>,
}

/// The models of the opened folder.
#[derive(Debug)]
pub struct Models {
    /// Their paths, sorted.
    pub files: Vec<PathBuf>,
    /// The folders that could not be read: what they hold is not listed.
    pub unread: Vec<PathBuf>,
    /// The folder is too large or too deep: some of it was not seen.
    pub cut: bool,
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
        Ok(Self {
            root,
            most_entries: 100_000,
            deepest: 16,
            listed: Arc::default(),
            indexed: Arc::default(),
        })
    }

    /// The same folder, where a search for textures sees at most `entries` files and folders, and
    /// goes at most `depth` folders down.
    pub fn searching_at_most(self, entries: usize, depth: usize) -> Self {
        Self {
            most_entries: entries,
            deepest: depth,
            listed: Arc::default(),
            indexed: Arc::default(),
            ..self
        }
    }

    pub(crate) fn search_limits(&self) -> (usize, usize) {
        (self.most_entries, self.deepest)
    }

    /// What is directly in a folder of the opened one. It is read from the disk once: open the
    /// folder again to see what was added since.
    pub(crate) fn list(&self, folder: &Path) -> Arc<Listing> {
        // A panic cannot leave the map half written.
        let mut listed = self.listed.lock().unwrap_or_else(PoisonError::into_inner);
        let listing = listed.entry(folder.to_owned());
        listing
            .or_insert_with(|| Arc::new(listing_of(folder, self.most_entries)))
            .clone()
    }

    /// The files directly in a folder, or all those under it, by their names. Built once, as the
    /// listings are.
    pub(crate) fn index(&self, from: &Path, under: bool) -> Arc<Index> {
        let key = (from.to_owned(), under);
        let mut indexed = self.indexed.lock().unwrap_or_else(PoisonError::into_inner);
        let index = indexed.entry(key).or_insert_with(|| {
            Arc::new(if under {
                let Walk { files, cut, .. } = self.walk(from);
                Index::of(&files, cut)
            } else {
                let listing = self.list(from);
                Index::of(&listing.files, listing.too_many)
            })
        });
        index.clone()
    }

    /// Every model under the folder. A linked folder is not followed, a hidden one is not entered,
    /// and a link that leads out of the folder is left out.
    pub fn models(&self) -> Models {
        let Walk {
            mut files,
            cut,
            unread,
        } = self.walk(&self.root);
        files.retain(|file| is_model(file) && !self.leaves_out(file));
        files.sort();
        Models { files, unread, cut }
    }

    /// Whether an entry that is not a folder is no file of this one. A link to a folder is listed as
    /// a file. What cannot be opened is kept: it is a model with an error.
    pub(crate) fn leaves_out(&self, file: &Path) -> bool {
        let left_out = |e| matches!(e, FolderError::Outside | FolderError::NotAFile);
        self.locate(file).is_err_and(left_out)
    }

    /// What is under a folder, itself included. No link to a folder is followed, and no hidden
    /// folder is entered.
    pub(crate) fn walk(&self, from: &Path) -> Walk {
        let mut files = Vec::new();
        let mut unread = Vec::new();
        let mut cut = false;
        let mut left = self.most_entries;
        let mut next = VecDeque::from([(from.to_owned(), 0)]);
        while let Some((folder, depth)) = next.pop_front() {
            let listing = self.list(&folder);
            if listing.unread {
                unread.push(folder.clone());
            }
            let seen = listing.files.len() + listing.folders.len();
            if listing.too_many || seen > left {
                cut = true;
                break;
            }
            left -= seen;
            files.extend_from_slice(&listing.files);
            if depth < self.deepest {
                let folders = listing.folders.iter();
                next.extend(folders.map(|folder| (folder.clone(), depth + 1)));
            } else {
                cut |= !listing.folders.is_empty();
            }
        }
        Walk { files, cut, unread }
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
        // Asked for in one piece: a machine that does not have it says so, and is not stopped.
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        let room = bytes.try_reserve_exact(size);
        room.map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
        // The file may grow while it is read.
        file.take(most).read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

/// A folder that is not entered.
pub(crate) fn is_hidden(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

/// A folder that cannot be read holds nothing.
pub(crate) fn listing_of(folder: &Path, most: usize) -> Listing {
    let mut listing = Listing::default();
    let Ok(entries) = fs::read_dir(folder) else {
        listing.unread = true;
        return listing;
    };
    for (seen, entry) in entries.enumerate() {
        if seen == most {
            return Listing {
                too_many: true,
                ..Listing::default()
            };
        }
        // The type of the entry itself: a link to a folder is not a folder here.
        let Ok((entry, kind)) = entry.and_then(|e| e.file_type().map(|kind| (e, kind))) else {
            listing.unread = true;
            continue;
        };
        if !kind.is_dir() {
            listing.files.push(entry.path());
        } else if !is_hidden(&entry.file_name()) {
            listing.folders.push(entry.path());
        }
    }
    listing.files.sort();
    listing.folders.sort();
    listing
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
