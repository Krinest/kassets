//! The looks of a project: a file for each, in `kassets/looks/`. `docs/looks.md` says what one holds.
//! A look is what a part looks like, to be put on any other part of any model.
//!
//! All of it asks the disk, and is for the background.

mod taken;

use std::fmt;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::str;

use crate::changes::text::{self, One, TextError, Wrong};
use crate::changes::{Appearance, Changes};
use crate::folder::FolderError;
use crate::kept::{self, Files, HEAD};
use crate::variants::{Copied, CopyError, Shelf, TEXTURES};
use crate::{Folder, project};

pub use crate::kept::{Deleted, KeptError, LONGEST_NAME, folded, name_of};
pub use taken::{Pictures, Taken};

/// From the root of the project.
pub const LOOKS: &str = "kassets/looks";

const NAME: &str = "name";
/// In a text that goes from one window to another: where the paths of its pictures go from.
const FROM: &str = "folder";

/// What the text of a look that is copied starts with: nothing else is read.
const COPIED: &str = "# A look, copied by Kassets\n";

/// Where a look and what it wears are written.
const FOLDERS: [&str; 2] = [LOOKS, TEXTURES];

/// The looks of the project the opened folder is in.
#[derive(Clone, Debug)]
pub struct KeptLooks {
    project: Folder,
    files: Files,
    opened: Folder,
    /// The paths of the two, as they are written.
    root: String,
    from: String,
}

/// A look as it was read, or written.
#[derive(Clone, Debug)]
pub struct KeptLook {
    /// The name of its file, without `.toml`: what tells it from the others.
    pub file: String,
    pub name: String,
    /// The pictures go from the opened folder.
    pub look: Appearance,
    /// What is left out of it, and of the file once it is kept over.
    pub wrong: Vec<Wrong>,
    /// The textures that were copied in the project as it was kept. None for one that was read.
    pub copied: Vec<Copied>,
    /// The folders that were made then.
    made: Vec<PathBuf>,
    bytes: Vec<u8>,
}

impl KeptLook {
    /// Whether both are the same file, to the byte.
    pub fn is_as(&self, other: &Self) -> bool {
        self.file == other.file && self.bytes == other.bytes
    }

    /// Its file, from the root of the project.
    pub fn path(&self) -> String {
        format!("{LOOKS}/{}.toml", self.file)
    }
}

#[derive(Debug, Default)]
pub struct Listed {
    /// By name, then by file.
    pub looks: Vec<KeptLook>,
    /// The files that are not understood, by path, and why.
    pub unread: Vec<(PathBuf, KeptError)>,
    /// There are too many files: some were not seen.
    pub cut: bool,
}

/// Why a look is not taken, or not written. What is on the disk is as it was.
#[derive(Debug)]
pub enum LookError {
    /// Another look has this name, as it writes it. Neither the case nor the accents tell two of them
    /// apart.
    Taken(String),
    /// A picture of a texture from elsewhere cannot be copied.
    Texture(PathBuf, FolderError),
    /// What the part wears in its model cannot be written.
    Model(String),
    /// Nor can it be without a home: the pictures of a look that is not kept have no place.
    NoHome,
    Kept(KeptError),
}

impl fmt::Display for LookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Taken(name) => write!(f, "a look is called `{name}` already"),
            Self::Texture(file, error) => write!(f, "the texture {}: {error}", file.display()),
            Self::Model(what) => f.write_str(what),
            Self::NoHome => f.write_str(
                "its pictures are inside the model, and there is no home folder to write them in",
            ),
            Self::Kept(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for LookError {}

impl From<KeptError> for LookError {
    fn from(error: KeptError) -> Self {
        Self::Kept(error)
    }
}

impl From<TextError> for LookError {
    fn from(error: TextError) -> Self {
        Self::Kept(error.into())
    }
}

impl From<CopyError> for LookError {
    fn from(error: CopyError) -> Self {
        match error {
            CopyError::Texture(file, why) => Self::Texture(file, why),
            CopyError::Kept(error) => Self::Kept(error),
        }
    }
}

impl KeptLooks {
    /// Those of the project the opened folder is in: see [`project::root_of`]. Nothing is written.
    pub fn of(opened: &Folder) -> Result<Self, KeptError> {
        let project = project::open(opened)?;
        let whole = |folder: &Folder| folder.root().to_str().map(str::to_owned);
        Ok(Self {
            root: whole(&project).ok_or(KeptError::NotUtf8)?,
            from: whole(opened).ok_or(KeptError::NotUtf8)?,
            files: Files::new(project.root(), LOOKS, "look"),
            opened: opened.clone(),
            project,
        })
    }

    /// The root of the project.
    pub fn root(&self) -> &Path {
        self.project.root()
    }

    /// All those of the project.
    pub fn list(&self) -> Result<Listed, KeptError> {
        let (paths, cut) = self.files.paths()?;
        let mut listed = Listed {
            cut,
            ..Listed::default()
        };
        for path in paths {
            let read = kept::file_at(&path)
                .and_then(|file| Ok(self.understood(file, kept::head_of(&path)?)?));
            match read {
                Ok(look) => listed.looks.push(look),
                // Removed meanwhile.
                Err(KeptError::NotThere) => {}
                Err(why) => listed.unread.push((path, why)),
            }
        }
        listed.unread.sort_by(|(a, _), (b, _)| a.cmp(b));
        let key = |look: &KeptLook| (look.name.clone(), look.file.clone());
        listed.looks.sort_by_cached_key(key);
        Ok(listed)
    }

    /// One of them, by the name of its file without `.toml`.
    pub fn open(&self, file: &str) -> Result<KeptLook, KeptError> {
        Ok(self.understood(file, self.files.bytes_of(file)?)?)
    }

    /// Keeps a look under a name, in a new file. Another one may have the same name: whoever asks for
    /// it says so.
    pub fn keep(&self, name: &str, look: &Appearance) -> Result<KeptLook, LookError> {
        let name = name_of(name).ok_or(KeptError::NotAName)?;
        self.with_copies(look, |look| {
            let text = text::write_one(look, None, &[(NAME, text::on_one_line(&name))])?;
            // Before it is there: what would not be read again is not written.
            let mut kept = self.understood("", text.into_bytes())?;
            kept.file = self.files.add(&name, &kept.bytes)?;
            Ok(kept)
        })
    }

    /// Keeps another look in the place of one. The parts that took the one before stay as they are:
    /// they have a copy.
    pub fn keep_over(&self, kept: &KeptLook, look: &Appearance) -> Result<KeptLook, LookError> {
        self.files.is_as_read(&kept.file, &kept.bytes)?;
        self.with_copies(look, |look| {
            let read = text::read_one(utf8(&kept.bytes)?)?;
            if read.wrong.is_empty() && read.look == *look {
                return Ok(kept.clone());
            }
            let own = [(NAME, text::on_one_line(&kept.name))];
            let text = text::write_one(look, Some(&read), &own)?;
            let text = text::with_ends_of(Some(&kept.bytes), &text);
            self.replace(kept, text)
        })
    }

    /// Undoes what was just kept or renamed: the file is again the one of `before`, to the byte, or is
    /// not there when it is None. So are the textures that were copied for it, unless something kept or
    /// some of the changes `worn` in the opened folder have them. A file that something else has written
    /// since is left, and nothing is done.
    pub fn take_back_kept(
        &self,
        kept: &KeptLook,
        before: Option<&KeptLook>,
        worn: &[Changes],
    ) -> Result<(), LookError> {
        match before {
            Some(before) => {
                self.files.is_as_read(&kept.file, &kept.bytes)?;
                if before.name != kept.name {
                    self.is_free(&before.name, &before.file)?;
                }
                let (read, new) = (&kept.bytes, &before.bytes);
                self.files.replace(&kept.file, read, new, || {})?;
            }
            None => drop(self.files.delete(&kept.file, &kept.bytes)?),
        }
        let worn = worn.iter().map(|it| it.rebased(&self.from, &self.root));
        Shelf(&self.project).remove_copies(&kept.copied, &worn.collect::<Vec<_>>());
        kept::remove_empty(&kept.made);
        Ok(())
    }

    /// Changes one line of the file, which keeps its own name. A name that another look has is refused.
    pub fn rename(&self, kept: &KeptLook, name: &str) -> Result<KeptLook, LookError> {
        self.files.is_as_read(&kept.file, &kept.bytes)?;
        let name = name_of(name).ok_or(KeptError::NotAName)?;
        self.is_free(&name, &kept.file)?;
        let own = [(NAME, text::on_one_line(&name))];
        self.replace(kept, text::with_values(utf8(&kept.bytes)?, &own)?)
    }

    /// Removes the file. The textures that were copied for it stay: something else may wear them, on
    /// another branch too.
    pub fn delete(&self, kept: &KeptLook) -> Result<Deleted, LookError> {
        Ok(self.files.delete(&kept.file, &kept.bytes)?)
    }

    /// The same file again, to the byte. One that took its place meanwhile is left, and so is one that
    /// took its name.
    pub fn put_back(&self, deleted: &Deleted) -> Result<KeptLook, LookError> {
        let kept = self.understood(&deleted.file, deleted.bytes.clone())?;
        self.is_free(&kept.name, &kept.file)?;
        self.files.put_back(deleted)?;
        Ok(kept)
    }

    /// A look as a text that goes through the clipboard of the desktop, to another window too.
    pub fn to_text(&self, look: &Appearance) -> Result<String, TextError> {
        let from = [(FROM, text::on_one_line(&self.from))];
        let text = text::write_one(look, None, &from)?;
        Ok(format!("{COPIED}{text}"))
    }

    /// The look of such a text. None for any other text: it may come from anywhere, and what is wrong
    /// in it is not to be said.
    pub fn of_text(&self, text: &str) -> Option<Appearance> {
        if text.len() as u64 >= HEAD {
            return None;
        }
        // Some desktops change the ends of the lines.
        let text = text.replace("\r\n", "\n");
        let read = text::read_one(text.strip_prefix(COPIED)?).ok()?;
        let from = read.own(FROM)?;
        let mut steps = Path::new(from).components();
        let is_whole = steps.next() == Some(Component::RootDir)
            && steps.all(|step| matches!(step, Component::Normal(_)));
        is_whole.then(|| read.look.rebased(from, &self.from))
    }

    /// Whether no other look than the one of this file has this name.
    fn is_free(&self, name: &str, but: &str) -> Result<(), LookError> {
        let name = folded(name);
        let mut others = self.list()?.looks.into_iter();
        let other = others.find(|it| it.file != but && folded(&it.name) == name);
        other.map_or(Ok(()), |it| Err(LookError::Taken(it.name)))
    }

    /// Writes a look, by its paths from the project, once its textures are there. After an error, what
    /// was brought there is taken back.
    fn with_copies(
        &self,
        look: &Appearance,
        write: impl FnOnce(&Appearance) -> Result<KeptLook, LookError>,
    ) -> Result<KeptLook, LookError> {
        let made = kept::not_there(self.root(), &FOLDERS);
        let shelf = Shelf(&self.project);
        let mut copied = Vec::new();
        let look = look.rebased(&self.from, &self.root);
        let inside = look.with_changes(|changes| shelf.with_copies(changes, &mut copied));
        let written = inside.map_err(LookError::from).and_then(|it| write(&it));
        match written {
            Ok(kept) => Ok(KeptLook {
                copied,
                made,
                ..kept
            }),
            Err(why) => {
                shelf.remove_copies(&copied, &[]);
                kept::remove_empty(&made);
                Err(why)
            }
        }
    }

    /// Writes over a file that is still as it was read.
    fn replace(&self, kept: &KeptLook, text: String) -> Result<KeptLook, LookError> {
        let new = self.understood(&kept.file, text.into_bytes())?;
        self.files
            .replace(&kept.file, &kept.bytes, &new.bytes, || {})?;
        Ok(new)
    }

    fn understood(&self, file: &str, bytes: Vec<u8>) -> Result<KeptLook, TextError> {
        // Read to be listed, one that is cut is as large as that.
        if bytes.len() as u64 >= HEAD {
            return Err(TextError::TooLarge);
        }
        let read: One = text::read_one(utf8(&bytes)?)?;
        let name = read.own(NAME).and_then(name_of);
        let name = name.ok_or_else(|| {
            let what = "`name` is not a name on one line";
            TextError::NotUnderstood(what.to_owned())
        })?;
        Ok(KeptLook {
            file: file.to_owned(),
            name,
            look: read.look.rebased(&self.root, &self.from),
            wrong: read.wrong,
            copied: Vec::new(),
            made: Vec::new(),
            bytes,
        })
    }
}

fn utf8(bytes: &[u8]) -> Result<&str, TextError> {
    str::from_utf8(bytes).map_err(|_| TextError::NotUnderstood("it is not UTF-8".to_owned()))
}

impl From<io::Error> for LookError {
    fn from(error: io::Error) -> Self {
        Self::Kept(error.into())
    }
}
