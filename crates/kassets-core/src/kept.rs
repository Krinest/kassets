//! What a project keeps under a name: a folder for each kind, and a file for each thing. The rules
//! are those of `docs/variants.md`, whatever the kind: they belong to the user, nothing is written
//! over that was not read first, and no link is followed.
//!
//! What a file holds is for the kind to say.

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File, Permissions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read as _};
use std::path::{Component, Path, PathBuf};

use deunicode::deunicode;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::changes::text::TextError;
use crate::own_file::refusal;
use crate::{folder, project, trials};

/// Where all that Kassets keeps in a project is, but `kassets.toml`.
pub(crate) const FOLDER: &str = "kassets";
const EXTENSION: &str = "toml";

/// The characters of a name.
pub const LONGEST_NAME: usize = 120;
/// The letters of a name that are in the one of its file.
const LONGEST_SLUG: usize = 40;

/// Those drawn at random for the name of a file: none is taken for another.
const DRAWN: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyz";

/// How many names of files are tried before giving up: something is wrong with the disk.
pub(crate) const TRIES: usize = 100;

/// How many entries of the folder are looked at.
const MOST_ENTRIES: usize = 100_000;

/// What is read of a file to list it.
pub(crate) const HEAD: u64 = 64 << 10;

/// Why a file is not read, or not written. What is on the disk is as it was.
#[derive(Debug)]
pub enum KeptError {
    /// It is not one to [`LONGEST_NAME`] characters on one line.
    NotAName,
    /// A path that has to be written is not UTF-8.
    NotUtf8,
    /// The text is not understood, too large, or of a later version.
    Text(TextError),
    /// There is no such file, or no more.
    NotThere,
    /// The file is not the one that was read: something else has written it.
    Changed,
    /// This is a link. None is followed under `kassets/`: it could lead to anything.
    Link(PathBuf),
    /// What the disk refuses.
    Io(io::Error),
}

impl fmt::Display for KeptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAName => write!(f, "a name is 1 to {LONGEST_NAME} characters on one line"),
            Self::NotUtf8 => f.write_str("a path is not UTF-8"),
            Self::Text(TextError::TooLarge) => f.write_str("it is too large"),
            Self::Text(error @ TextError::Newer(_)) => error.fmt(f),
            Self::Text(TextError::NotUnderstood(what)) => write!(f, "not understood: {what}"),
            Self::Text(TextError::NoThread) => f.write_str("the system gives no thread to read it"),
            Self::NotThere => f.write_str("it is not there any more"),
            Self::Changed => f.write_str("it was changed by something else"),
            Self::Link(path) => write!(f, "{} is a link, and none is followed", path.display()),
            Self::Io(error) => write!(f, "the disk refuses: {}", refusal(error)),
        }
    }
}

impl std::error::Error for KeptError {}

impl From<io::Error> for KeptError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<TextError> for KeptError {
    fn from(error: TextError) -> Self {
        Self::Text(error)
    }
}

/// What it takes to put back a file that was deleted.
#[derive(Clone, Debug)]
pub struct Deleted {
    pub(crate) file: String,
    pub(crate) bytes: Vec<u8>,
    rights: Option<Permissions>,
}

/// The files of one kind, in a project. Each goes by its name without `.toml`.
#[derive(Clone, Debug)]
pub(crate) struct Files {
    root: PathBuf,
    /// From the root.
    folder: &'static str,
    /// What a file is called when its name has neither a letter nor a digit.
    by_default: &'static str,
}

impl Files {
    pub fn new(root: &Path, folder: &'static str, by_default: &'static str) -> Self {
        Self {
            root: root.to_owned(),
            folder,
            by_default,
        }
    }

    /// Their folder, if it is there.
    pub fn folder(&self) -> Result<Option<PathBuf>, KeptError> {
        folder_in(&self.root, self.folder)
    }

    /// The paths of those that are there, in any order, and whether some were not looked at.
    pub fn paths(&self) -> Result<(Vec<PathBuf>, bool), KeptError> {
        let mut paths = Vec::new();
        let Some(folder) = self.folder()? else {
            return Ok((paths, false));
        };
        for (seen, entry) in fs::read_dir(folder)?.enumerate() {
            if seen == MOST_ENTRIES {
                return Ok((paths, true));
            }
            let path = entry?.path();
            // Neither what other tools leave there, nor those being written.
            let is_hidden = path.file_name().is_some_and(folder::is_hidden);
            if !is_hidden && path.extension() == Some(OsStr::new(EXTENSION)) {
                paths.push(path);
            }
        }
        Ok((paths, false))
    }

    /// Whether the folder is there and is no link is for [`Self::folder`] to say.
    pub fn path_of(&self, file: &str) -> Result<PathBuf, KeptError> {
        // What is given may have been typed: it is a name, and leads nowhere else.
        let is_name = Path::new(file).file_name() == Some(OsStr::new(file));
        if !is_name || file.starts_with('.') {
            return Err(KeptError::NotThere);
        }
        let file = format!("{file}.{EXTENSION}");
        Ok(self.root.join(self.folder).join(file))
    }

    pub fn bytes_of(&self, file: &str) -> Result<Vec<u8>, KeptError> {
        self.folder()?.ok_or(KeptError::NotThere)?;
        let path = self.path_of(file)?;
        if path.is_symlink() {
            return Err(KeptError::Link(path));
        }
        trials::bytes_of(&path)?.ok_or(KeptError::NotThere)
    }

    /// Whether the file holds what was read, to the byte. A date says less.
    pub fn is_as_read(&self, file: &str, bytes: &[u8]) -> Result<(), KeptError> {
        if self.bytes_of(file)? == bytes {
            Ok(())
        } else {
            Err(KeptError::Changed)
        }
    }

    /// Writes a new file, over none, and says how it is called.
    pub fn add(&self, name: &str, bytes: &[u8]) -> Result<String, KeptError> {
        make_folder(&self.root, self.folder)?;
        let slug = slug(name, self.by_default);
        for _ in 0..TRIES {
            let file = format!("{slug}-{}", drawn());
            if place(&self.path_of(&file)?, bytes, None)? {
                return Ok(file);
            }
        }
        Err(io::Error::from(io::ErrorKind::AlreadyExists).into())
    }

    /// A name that no file has, as [`Self::add`] makes it, for one that is written with others.
    pub fn free(&self, name: &str) -> Result<String, KeptError> {
        let slug = slug(name, self.by_default);
        for _ in 0..TRIES {
            let file = format!("{slug}-{}", drawn());
            if fs::symlink_metadata(self.path_of(&file)?).is_err() {
                return Ok(file);
            }
        }
        Err(io::Error::from(io::ErrorKind::AlreadyExists).into())
    }

    /// Writes over a file that is still as it was read. `meanwhile` is what happens just before:
    /// nothing, but for a test.
    pub fn replace(
        &self,
        file: &str,
        read: &[u8],
        new: &[u8],
        meanwhile: impl FnOnce(),
    ) -> Result<(), KeptError> {
        let path = self.path_of(file)?;
        if new != read {
            let beside = project::write_beside(&path, new)?;
            meanwhile();
            self.is_as_read(file, read)?;
            beside.persist(&path).map_err(|error| error.error)?;
        }
        Ok(())
    }

    /// Removes a file that is still as it was read.
    pub fn delete(&self, file: &str, read: &[u8]) -> Result<Deleted, KeptError> {
        let path = self.path_of(file)?;
        let rights = project::rights_of(&path)?;
        self.is_as_read(file, read)?;
        fs::remove_file(path)?;
        Ok(Deleted {
            file: file.to_owned(),
            bytes: read.to_owned(),
            rights,
        })
    }

    /// The same file again, to the byte. One that took its place meanwhile is left.
    pub fn put_back(&self, deleted: &Deleted) -> Result<(), KeptError> {
        make_folder(&self.root, self.folder)?;
        let path = self.path_of(&deleted.file)?;
        if place(&path, &deleted.bytes, deleted.rights.clone())? {
            Ok(())
        } else {
            self.is_as_read(&deleted.file, &deleted.bytes)
        }
    }
}

/// Writes a file whole, over none. False when something has its name.
pub(crate) fn place(
    path: &Path,
    bytes: &[u8],
    rights: Option<Permissions>,
) -> Result<bool, KeptError> {
    match project::beside(path, bytes, rights)?.persist_noclobber(path) {
        Ok(_) => Ok(true),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error.error.into()),
    }
}

/// A path that a file says, from the root of the project and with `/` between the folders. None when it
/// may leave it.
pub(crate) fn inside(written: &str) -> Option<String> {
    let steps = Path::new(written).components().map(|step| match step {
        Component::Normal(name) => name.to_str(),
        _ => None,
    });
    let steps: Option<Vec<&str>> = steps.collect();
    steps.filter(|it| !it.is_empty()).map(|it| it.join("/"))
}

/// The path of a file of the project, as [`inside`] gives it.
pub(crate) fn path_in(root: &Path, path: &Path) -> Option<String> {
    inside(path.strip_prefix(root).ok()?.to_str()?)
}

/// One of the folders where Kassets writes, if it is there. One that a link leads to is refused: it
/// is not known what is there.
pub(crate) fn folder_in(root: &Path, name: &str) -> Result<Option<PathBuf>, KeptError> {
    let path = root.join(name);
    match fs::canonicalize(&path) {
        Ok(real) if real != path => Err(KeptError::Link(path)),
        Ok(_) if !path.is_dir() => Err(io::Error::from(io::ErrorKind::NotADirectory).into()),
        Ok(_) => Ok(Some(path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // It, or the one that holds it, may be a link to nothing.
            let mut both = path.ancestors().take(2);
            match both.find(|it| it.is_symlink()) {
                Some(link) => Err(KeptError::Link(link.to_owned())),
                None => Ok(None),
            }
        }
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn make_folder(root: &Path, name: &str) -> Result<PathBuf, KeptError> {
    if let Some(folder) = folder_in(root, name)? {
        return Ok(folder);
    }
    // A disk that is away leaves its place: what would be made there is taken for the project.
    fs::metadata(root)?;
    let folder = root.join(name);
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Takes back the folders made by some work that ends with an error: the one of Kassets, and those
/// given.
pub(crate) fn or_no_folder<T, E>(
    root: &Path,
    folders: &[&str],
    work: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let new = not_there(root, folders);
    let done = work();
    if done.is_err() {
        remove_empty(&new);
    }
    done
}

/// The folder of Kassets and those given, the outer ones first, but for those that are there.
pub(crate) fn not_there(root: &Path, folders: &[&str]) -> Vec<PathBuf> {
    let folders = [FOLDER].into_iter().chain(folders.iter().copied());
    let folders = folders.map(|name| root.join(name));
    let is_new = |folder: &PathBuf| fs::symlink_metadata(folder).is_err();
    folders.filter(is_new).collect()
}

/// The folders that are not there, among these and those that hold them, the outer ones first.
pub(crate) fn missing(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut missing = Vec::new();
    for folder in folders {
        for above in folder.ancestors() {
            if fs::symlink_metadata(above).is_ok() {
                break;
            }
            if !missing.contains(&above.to_owned()) {
                missing.push(above.to_owned());
            }
        }
    }
    missing.sort_by_key(|it| it.components().count());
    missing
}

/// Takes away folders that [`not_there`] or [`missing`] gave, unless something is in them.
pub(crate) fn remove_empty(folders: &[PathBuf]) {
    for folder in folders.iter().rev() {
        let _ = fs::remove_dir(folder);
    }
}

/// The start of a file that is no link.
pub(crate) fn head_of(path: &Path) -> Result<Vec<u8>, KeptError> {
    let read = || -> Result<Vec<u8>, KeptError> {
        let kind = fs::symlink_metadata(path)?;
        if kind.is_symlink() {
            return Err(KeptError::Link(path.to_owned()));
        }
        // Before it is opened: a pipe would wait for ever.
        if !kind.is_file() {
            return Err(io::Error::other("it is not a file").into());
        }
        let mut bytes = Vec::new();
        File::open(path)?.take(HEAD).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    match read() {
        Err(KeptError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
            Err(KeptError::NotThere)
        }
        read => read,
    }
}

/// The name of the file at this path, as [`Files`] takes it.
pub(crate) fn file_at(path: &Path) -> Result<&str, KeptError> {
    let file = path.file_stem().and_then(OsStr::to_str);
    file.ok_or(KeptError::NotUtf8)
}

/// The name as it is kept, without spaces around it and with each accent stored in one way. None
/// when it is not one.
pub fn name_of(text: &str) -> Option<String> {
    let name: String = text.trim().nfc().collect();
    let ends_line = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    let is_name = (1..=LONGEST_NAME).contains(&name.chars().count()) && !name.contains(ends_line);
    is_name.then_some(name)
}

/// Those that are meant, `of` giving the file of each, without `.toml`, and its name. What ends with
/// `.toml` and is a file is that one; otherwise a name and a file both count.
pub fn matching<'a, T>(all: &'a [T], given: &str, of: fn(&T) -> (&str, &str)) -> Vec<&'a T> {
    if let Some(stem) = given.strip_suffix(".toml") {
        let found: Vec<&T> = all.iter().filter(|it| of(it).0 == stem).collect();
        if !found.is_empty() {
            return found;
        }
    }
    let kept = name_of(given);
    let is_it = |it: &&T| {
        let (file, name) = of(it);
        file == given || kept.as_deref() == Some(name)
    };
    all.iter().filter(is_it).collect()
}

/// A name without what the eye does not tell apart: its case and its accents.
pub fn folded(name: &str) -> String {
    let letters = name.nfd().filter(|letter| !is_combining_mark(*letter));
    letters.flat_map(char::to_lowercase).collect()
}

/// The letters and the digits of a name, without accents, for the name of a file.
pub(crate) fn slug(name: &str, by_default: &str) -> String {
    let plain = deunicode(name).to_ascii_lowercase();
    let words = plain.split(|c: char| !c.is_ascii_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let mut slug = words.join("-");
    slug.truncate(LONGEST_SLUG);
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { by_default } else { slug };
    slug.to_owned()
}

/// Four characters at random. The standard library draws the keys of its tables from the system.
pub(crate) fn drawn() -> String {
    let mut number = RandomState::new().hash_one(DRAWN);
    let count = DRAWN.len() as u64;
    let draw = |_| {
        let drawn = DRAWN[(number % count) as usize];
        number /= count;
        char::from(drawn)
    };
    (0..4).map(draw).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neither_the_case_nor_the_accents_tell_two_names_apart() {
        assert_eq!(folded("\u{c9}t\u{e9} BLEU"), folded("e\u{301}te bleu"));
        assert_ne!(folded("Blue"), folded("Blue 2"));
    }

    #[test]
    fn a_file_is_named_after_the_letters_and_digits_of_a_name() {
        for (name, expected) in [
            ("Blue seat", "blue-seat"),
            ("  \u{c9}t\u{e9} / 2:  B ", "ete-2-b"),
            ("CON", "con"),
            ("../..", "variant"),
            ("\u{10ffff}", "variant"),
        ] {
            assert_eq!(slug(name, "variant"), expected, "{name}");
        }
        assert_eq!(slug(&"a".repeat(120), "variant").len(), LONGEST_SLUG);
        let drawn = drawn();
        assert!(drawn.len() == 4 && drawn.bytes().all(|it| DRAWN.contains(&it)));
    }
}
