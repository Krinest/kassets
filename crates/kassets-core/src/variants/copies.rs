//! The textures that a variant or a look brings in the project: those from elsewhere, copied when it is
//! kept. Those that are inside a model are written in the same way, where nothing is kept yet.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::changes::{Changes, TextureFile, Worn};
use crate::content::{self, Number};
use crate::folder::FolderError;
use crate::kept::{self, KeptError, TRIES, folder_in, make_folder, slug};
use crate::looks::LOOKS;
use crate::variants::VARIANTS;
use crate::{Folder, Role, trials};

/// Each in a folder of its own, named after its first file and the number of its content.
pub const TEXTURES: &str = "kassets/textures";

/// The digits of the number that are in the name of the folder.
const DIGITS: usize = 16;

type Files = BTreeMap<Role, TextureFile>;

/// Why a texture is not brought in the project. Nothing of it is there.
#[derive(Debug)]
pub(crate) enum CopyError {
    /// A picture from elsewhere cannot be read.
    Texture(PathBuf, FolderError),
    Kept(KeptError),
}

impl From<KeptError> for CopyError {
    fn from(error: KeptError) -> Self {
        Self::Kept(error)
    }
}

impl From<io::Error> for CopyError {
    fn from(error: io::Error) -> Self {
        Self::Kept(error.into())
    }
}

/// A texture that was not in the project before something was kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copied {
    /// The name of its folder.
    name: String,
    /// The number of each of its files, by name.
    numbers: BTreeMap<String, String>,
}

impl Copied {
    /// Its folder, from the root of the project.
    pub fn folder(&self) -> String {
        format!("{TEXTURES}/{}", self.name)
    }
}

/// Where a picture is before it is in the project.
enum Source {
    /// Its real path.
    File(PathBuf),
    /// All that its file holds.
    Made(Vec<u8>),
}

impl Source {
    fn number(&self) -> Result<String, CopyError> {
        match self {
            Self::File(path) => {
                let number = content::of_file(path);
                number.map_err(|why| CopyError::Texture(path.clone(), why.into()))
            }
            Self::Made(bytes) => {
                let mut number = Number::default();
                number.add(bytes);
                Ok(number.digits())
            }
        }
    }

    fn by_pieces(&self, mut each: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
        match self {
            Self::File(path) => content::by_pieces(path, each),
            Self::Made(bytes) => each(bytes),
        }
    }
}

/// The files of a texture, some of them from elsewhere.
struct Set {
    /// Those that are in the project already.
    inside: Files,
    /// The name of the copy for each of the others.
    copies: BTreeMap<Role, String>,
    /// What is copied, by the name of its copy.
    sources: BTreeMap<String, Source>,
}

/// The textures of a project.
pub(crate) struct Shelf<'a>(pub &'a Folder);

impl Shelf<'_> {
    /// The changes, by their paths from the project, once what they wear from elsewhere is in it.
    /// When a picture is not there, nothing is copied. What was not in the project is put in
    /// `copied`, after an error too.
    pub fn with_copies(
        &self,
        changes: &Changes,
        copied: &mut Vec<Copied>,
    ) -> Result<Changes, CopyError> {
        let mut sets: BTreeMap<Files, Set> = BTreeMap::new();
        changes.with_textures(|worn| {
            let files = worn.files();
            if files.values().any(TextureFile::is_elsewhere) && !sets.contains_key(files) {
                sets.insert(files.clone(), self.set_of(files)?);
            }
            Ok::<_, CopyError>(worn.clone())
        })?;
        let mut inside: BTreeMap<Files, Worn> = BTreeMap::new();
        for (files, set) in sets {
            inside.insert(files, self.copy(set, copied)?);
        }
        changes.with_textures(|worn| Ok(inside.get(worn.files()).unwrap_or(worn).clone()))
    }

    /// Takes away textures that were copied, but for those that a variant, a look or one of these
    /// changes, by their paths from the project, wears. One that is not as it was copied stays, and so does
    /// one that nobody can say anything of.
    pub fn remove_copies(&self, copied: &[Copied], worn: &[Changes]) {
        if copied.is_empty() {
            return;
        }
        let Ok(Some(textures)) = folder_in(self.0.root(), TEXTURES) else {
            return;
        };
        // As they are written: a path of a copy holds nothing that a text says in another way.
        let mut texts = Vec::new();
        for (kind, by_default) in [(VARIANTS, "variant"), (LOOKS, "look")] {
            let files = kept::Files::new(self.0.root(), kind, by_default);
            let Some((paths, false)) = files.paths().ok() else {
                return;
            };
            let all = paths.iter().map(|path| trials::bytes_of(path));
            let Ok(all) = all.collect::<io::Result<Vec<_>>>() else {
                return;
            };
            texts.extend(all.into_iter().flatten());
        }
        for copy in copied {
            let folder = copy.folder();
            let in_text = |text: &Vec<u8>| {
                let mut places = text.windows(folder.len());
                places.any(|place| place == folder.as_bytes())
            };
            let is_worn =
                texts.iter().any(in_text) || worn.iter().any(|changes| wears(changes, &folder));
            let place = textures.join(&copy.name);
            if is_worn || !holds_only(&place, &copy.numbers) {
                continue;
            }
            for name in copy.numbers.keys() {
                let _ = fs::remove_file(place.join(name));
            }
            let _ = fs::remove_dir(place);
        }
    }

    fn set_of(&self, files: &Files) -> Result<Set, CopyError> {
        let mut set = Set {
            inside: Files::new(),
            copies: BTreeMap::new(),
            sources: BTreeMap::new(),
        };
        for (role, file) in files {
            if !file.is_elsewhere() {
                set.inside.insert(*role, file.clone());
                continue;
            }
            let path = Path::new(file.path());
            let real = file.locate(self.0);
            let real = real.map_err(|why| CopyError::Texture(path.to_owned(), why))?;
            // Its whole path may lead in the project all the same.
            let chosen = TextureFile::chosen(self.0, path);
            if let Some(inside) = chosen.filter(|file| !file.is_elsewhere()) {
                set.inside.insert(*role, inside);
                continue;
            }
            let name = path.file_name().and_then(OsStr::to_str);
            let name = set.free_name(name.ok_or(KeptError::NotUtf8)?, &real);
            set.sources.insert(name.clone(), Source::File(real));
            set.copies.insert(*role, name);
        }
        Ok(set)
    }

    fn copy(&self, set: Set, copied: &mut Vec<Copied>) -> Result<Worn, CopyError> {
        let mut files = set.inside.clone();
        if !set.copies.is_empty() {
            let (folder, new) = set.write(self.0.root(), TEXTURES)?;
            copied.extend(new);
            for (role, name) in &set.copies {
                let path = Path::new(TEXTURES).join(&folder).join(name);
                files.insert(*role, TextureFile::inside(&path).ok_or(KeptError::NotUtf8)?);
            }
        }
        Ok(Worn::new(files).ok_or(KeptError::NotUtf8)?)
    }
}

/// Writes the pictures of a texture in a folder of their own, in the one of this name, each by what it
/// is for with the name of its file and what that one holds. Gives where they are.
pub(crate) fn write_made(
    root: &Path,
    folder: &str,
    pictures: BTreeMap<Role, (String, Vec<u8>)>,
) -> Result<BTreeMap<Role, PathBuf>, CopyError> {
    let mut set = Set {
        inside: Files::new(),
        copies: BTreeMap::new(),
        sources: BTreeMap::new(),
    };
    for (role, (name, bytes)) in pictures {
        set.sources.insert(name.clone(), Source::Made(bytes));
        set.copies.insert(role, name);
    }
    let (name, _) = set.write(root, folder)?;
    let place = root.join(folder).join(name);
    let files = set.copies.iter();
    Ok(files
        .map(|(role, name)| (*role, place.join(name)))
        .collect())
}

impl Set {
    /// Writes what is copied in the folder of this name. Gives the name of the one made there, and what it
    /// is when it was not there. The same content is the same folder, whoever copies it.
    fn write(&self, root: &Path, folder: &str) -> Result<(String, Option<Copied>), CopyError> {
        let mut numbers: BTreeMap<&str, String> = BTreeMap::new();
        for (name, source) in &self.sources {
            numbers.insert(name, source.number()?);
        }
        let first = self.copies.values().next().map_or("", String::as_str);
        let (stem, _) = first.rsplit_once('.').unwrap_or((first, ""));
        let stem = slug(stem, "texture");
        let number = number_of(&numbers);
        let textures = make_folder(root, folder)?;
        for round in 1..=TRIES {
            let name = match round {
                1 => format!("{stem}-{number}"),
                // A copy that somebody changed is theirs, and is not what is worn.
                _ => format!("{stem}-{round}-{number}"),
            };
            let folder = textures.join(&name);
            let is_there = fs::symlink_metadata(&folder).is_ok();
            if !is_there && self.place(&textures, &folder, &numbers)? {
                let numbers = numbers.iter();
                let copied = Copied {
                    numbers: numbers
                        .map(|(it, is)| (it.to_string(), is.clone()))
                        .collect(),
                    name: name.clone(),
                };
                return Ok((name, Some(copied)));
            }
            if holds(&folder, &numbers) {
                return Ok((name, None));
            }
        }
        let what = format!("{} has too many copies of {stem}", textures.display());
        Err(io::Error::other(what).into())
    }

    /// The name of a file, unless another one has it. Some disks do not tell cases apart.
    fn free_name(&self, name: &str, real: &Path) -> String {
        let is_real = |source: &Source| matches!(source, Source::File(path) if path == real);
        let is_taken = |free: &str| {
            let mut others = self.sources.iter();
            others.any(|(name, source)| {
                name.to_lowercase() == free.to_lowercase() && (name != free || !is_real(source))
            })
        };
        let mut free = name.to_owned();
        let mut round = 1;
        while is_taken(&free) {
            round += 1;
            free = format!("{round}-{name}");
        }
        free
    }

    /// Copies the files under a hidden name, which becomes the one of the folder once all of them
    /// are there. False when something took that name meanwhile.
    fn place(
        &self,
        textures: &Path,
        folder: &Path,
        numbers: &BTreeMap<&str, String>,
    ) -> Result<bool, CopyError> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(".copy-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // As any new folder: the mask of the user takes away what it takes.
            builder.permissions(fs::Permissions::from_mode(0o777));
        }
        // It goes away by itself, with what is in it, unless it is given its name.
        let beside = builder.tempdir_in(textures)?;
        for (name, source) in &self.sources {
            let mut copy = File::create_new(beside.path().join(name))?;
            let mut number = Number::default();
            source.by_pieces(|piece| {
                number.add(piece);
                copy.write_all(piece)
            })?;
            copy.sync_all()?;
            if numbers.get(name.as_str()) != Some(&number.digits()) {
                let why = io::Error::other("it was changed while it was copied");
                return Err(match source {
                    Source::File(path) => CopyError::Texture(path.clone(), why.into()),
                    Source::Made(_) => why.into(),
                });
            }
        }
        // Not every system opens a folder. The files are on the disk already.
        let _ = File::open(beside.path()).and_then(|folder| folder.sync_all());
        match fs::rename(beside.path(), folder) {
            Ok(()) => {
                let _ = beside.keep();
                Ok(true)
            }
            Err(_) if fs::symlink_metadata(folder).is_ok() => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

/// The start of the number of the text that `sha256sum` gives for these files, sorted by name.
fn number_of(numbers: &BTreeMap<&str, String>) -> String {
    let mut all = Number::default();
    for (name, number) in numbers {
        all.add(format!("{number}  {name}\n").as_bytes());
    }
    let mut digits = all.digits();
    digits.truncate(DIGITS);
    digits
}

/// Whether a texture of these changes is in this folder.
fn wears(changes: &Changes, folder: &str) -> bool {
    let mut is_worn = false;
    let _ = changes.with_textures(|worn| {
        let mut files = worn.files().values();
        is_worn |= files.any(|file| Path::new(file.path()).starts_with(folder));
        Ok::<_, Infallible>(worn.clone())
    });
    is_worn
}

/// Whether a folder has these files as they are, and nothing else.
fn holds_only(folder: &Path, numbers: &BTreeMap<String, String>) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    let as_text = numbers
        .iter()
        .map(|(name, number)| (&**name, number.clone()));
    entries.count() == numbers.len() && holds(folder, &as_text.collect())
}

/// Whether a folder has these files as they are. What else is in it does not count: other tools
/// put their own files beside a picture.
fn holds(folder: &Path, numbers: &BTreeMap<&str, String>) -> bool {
    let is_dir = fs::symlink_metadata(folder).is_ok_and(|it| it.is_dir());
    is_dir
        && numbers.iter().all(|(name, number)| {
            let file = folder.join(name);
            fs::symlink_metadata(&file).is_ok_and(|it| it.is_file())
                && content::of_file(&file).is_ok_and(|it| it == *number)
        })
}

/// Whether a file is in a folder made here, judged on its path alone.
pub(crate) fn is_copy(file: &Path) -> bool {
    let Some(folder) = file.parent() else {
        return false;
    };
    let name = folder.file_name().and_then(OsStr::to_str);
    let number = name.and_then(|name| name.rsplit_once('-'));
    let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    number.is_some_and(|(_, number)| number.len() == DIGITS && number.bytes().all(is_digit))
        && folder.parent().is_some_and(|it| it.ends_with(TEXTURES))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_cut_in_the_middle_leaves_nothing() {
        let home = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(home.path()).unwrap();
        let textures = root.join("textures");
        fs::create_dir(&textures).unwrap();
        let source = root.join("a.png");
        fs::write(&source, "a colour").unwrap();
        let mut set = Set {
            inside: Files::new(),
            copies: BTreeMap::from([(Role::Colour, "a.png".to_owned())]),
            sources: BTreeMap::from([("a.png".to_owned(), Source::File(source.clone()))]),
        };
        let was = content::of_file(&source).unwrap();
        let numbers = |names: &[&'static str]| -> BTreeMap<&'static str, String> {
            names.iter().map(|name| (*name, was.clone())).collect()
        };
        let is_empty = || fs::read_dir(&textures).unwrap().next().is_none();
        let folder = textures.join("a-1");

        // The second file is not there: the first one was copied.
        let gone = root.join("gone.png");
        set.sources.insert("b.png".to_owned(), Source::File(gone));
        let placed = set.place(&textures, &folder, &numbers(&["a.png", "b.png"]));
        assert!(placed.is_err() && is_empty(), "{placed:?}");

        // Another picture took its place since it was read.
        set.sources.remove("b.png");
        fs::write(&source, "another").unwrap();
        let placed = set.place(&textures, &folder, &numbers(&["a.png"]));
        let is_said = matches!(&placed, Err(CopyError::Texture(file, _)) if *file == source);
        assert!(is_said && is_empty(), "{placed:?}");

        fs::write(&source, "a colour").unwrap();
        let placed = set.place(&textures, &folder, &numbers(&["a.png"]));
        assert!(placed.unwrap() && holds(&folder, &numbers(&["a.png"])));
        // Somebody else was faster.
        let placed = set.place(&textures, &folder, &numbers(&["a.png"]));
        assert!(!placed.unwrap());
        assert_eq!(fs::read_dir(&textures).unwrap().count(), 1);
    }

    #[test]
    fn a_copy_is_told_by_its_path() {
        let is = |path: &str| is_copy(Path::new(path));
        assert!(is("/p/kassets/textures/wool-0123456789abcdef/wool.png"));
        assert!(is("/p/kassets/textures/wool-2-0123456789abcdef/wool.png"));
        // A folder of the user may be called so.
        assert!(!is("/p/kassets/textures/wool.png"));
        assert!(!is("/p/kassets/textures/wool-01234567/wool.png"));
        assert!(!is("/p/textures/wool-0123456789abcdef/wool.png"));
    }
}
