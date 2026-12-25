//! Which scripts may run. A script is a program that comes with a folder somebody else made, so it
//! runs only when that was asked: see `docs/scripts.md`. Every doubt answers no.
//!
//! What runs a script takes a [`Runnable`], which only this module makes:
//!
//! - [`Trust::ask`] says whether the project of the opened folder is in the list of the user, and
//!   gives a [`Trusted`] or a [`Question`]. [`Trust::trust`] is the yes to that question.
//! - [`Trusted::for_this_run`] is `--trust`: nothing is written.
//! - [`Runnable::named`] is a script that is named on the command line: naming it is asking.
//!
//! No value is to be kept for later: the project may be taken from the list meanwhile. All of this
//! asks the disk, and is for the background.

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf, absolute};
use std::time::SystemTime;

use rustix::fs::OFlags;
use toml_edit::{Array, DocumentMut, Item, Value, value};

use crate::Folder;
use crate::changes::text::later;
use crate::folder::FolderError;
use crate::toml_text::{self, Refused};
use crate::typed::Typed;
use crate::{own_file, project};

/// Beside `state.toml`.
const FILE: &str = "trusted.toml";
/// Held by the one who writes the list. The list itself is replaced, so it cannot be the lock.
const LOCK: &str = "trusted.lock";

const VERSION_KEY: &str = "version";
/// It is raised for any change that an older Kassets would read as more than what was allowed.
const VERSION: i64 = 1;
const PROJECTS: &str = "projects";

/// Some ten thousand projects.
const MOST_BYTES: usize = 1 << 20;

/// The rights to write of everybody, and of the group too.
pub(crate) const ALL: u32 = 0o002;
pub(crate) const GROUP_AND_ALL: u32 = 0o022;
/// Everybody writes there, and each removes only what is theirs: `/tmp`.
const SHARED: u32 = 0o1002;

/// Why a project is not trusted, or cannot be, beyond not being in the list.
#[derive(Debug)]
pub enum TrustError {
    /// The root is the home folder, or holds it, as `/` does.
    TooWide,
    /// The root is a folder where every user of the machine writes, as `/tmp`.
    Shared,
    /// The path of the root is not UTF-8: a text that stands for it could stand for another one.
    NotUtf8,
    /// The folder is not the one that was asked for any more.
    Moved,
    /// The list would be in the project, which could then have brought it.
    ListInProject,
    /// The list, or its folder, may have been written by someone else. It says which and why.
    NotOurs(String),
    /// The list is not understood.
    Damaged(String),
    /// The list is of a later version.
    Newer(i64),
    /// The list has no room left.
    Full,
    /// What the disk refuses.
    Io(io::Error),
}

impl fmt::Display for TrustError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooWide => f.write_str(
                "the root of this project is the home folder, or holds it: all that is ever \
                 downloaded would be trusted with it",
            ),
            Self::Shared => f.write_str(
                "the root of this project is a folder where every user of this machine writes",
            ),
            Self::NotUtf8 => f.write_str("the path of this project is not UTF-8"),
            Self::Moved => f.write_str("the folder is not the one that was asked for any more"),
            Self::ListInProject => f.write_str(
                "the list of the trusted projects is inside this one, which could have brought it",
            ),
            Self::NotOurs(what) => {
                write!(f, "the list of the trusted projects is not used: {what}")
            }
            Self::Damaged(what) => write!(f, "the list of the trusted projects is damaged: {what}"),
            Self::Newer(version) => write!(
                f,
                "the list of the trusted projects, kassets/{FILE}, is {}",
                later(*version)
            ),
            Self::Full => f.write_str("the list of the trusted projects is full"),
            Self::Io(error) => write!(f, "the disk refuses: {}", own_file::refusal(error)),
        }
    }
}

impl std::error::Error for TrustError {}

impl From<io::Error> for TrustError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// A project whose scripts may run. Only this module makes one:
///
/// ```compile_fail
/// let folder = kassets_core::Folder::open(std::path::Path::new("/")).unwrap();
/// let trusted = kassets_core::trust::Trusted { folder };
/// ```
#[derive(Debug)]
pub struct Trusted {
    /// Opened at the root of the project.
    folder: Folder,
}

impl Trusted {
    /// `--trust`: the project of the opened folder, whatever it is, for this run only. Nothing is
    /// written, and the list is not read.
    pub fn for_this_run(opened: &Folder) -> io::Result<Self> {
        let folder = project::open(opened)?;
        Ok(Self { folder })
    }

    pub fn root(&self) -> &Path {
        self.folder.root()
    }

    /// A script of this project. One that is elsewhere, through a link too, is refused.
    pub fn script(&self, path: &Path) -> Result<Runnable, FolderError> {
        Ok(Runnable {
            path: self.folder.locate(path)?,
            folder: self.folder.clone(),
            typed: Typed::default(),
        })
    }
}

/// One script that may run, and the only folder it may ask files from. Only this module makes one:
/// a copy is of the same script.
#[derive(Clone, Debug)]
pub struct Runnable {
    folder: Folder,
    path: PathBuf,
    typed: Typed,
}

impl Runnable {
    /// The script that the user named on the command line, whether its project is trusted or not.
    /// Never for a script that was found in a folder, or that a file names.
    pub fn named(opened: &Folder, path: &Path) -> Result<Self, FolderError> {
        Trusted::for_this_run(opened)?.script(path)
    }

    /// Opened at the root of the project.
    pub fn folder(&self) -> &Folder {
        &self.folder
    }

    /// The real path of the script.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The same, with texts that stand for those of the disk: for it, and for those it asks for.
    pub fn with(self, typed: Typed) -> Self {
        Self { typed, ..self }
    }

    pub fn typed(&self) -> &Typed {
        &self.typed
    }
}

/// Whether the scripts of a project may run.
#[derive(Debug)]
pub enum Answer {
    Trusted(Trusted),
    /// Nothing runs. The user may be asked.
    Not(Question),
}

/// What the user is asked: one project, as it was then.
#[derive(Debug)]
pub struct Question {
    root: PathBuf,
    /// None when it could not be trusted then.
    place: Option<Place>,
    why: Option<TrustError>,
}

impl Question {
    /// The real path of what a yes would trust. It may be above the opened folder: it is to be shown.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What is wrong, when the project is not merely absent from the list. A yes still works on a
    /// list that is damaged; for the others it gives this error again.
    pub fn why(&self) -> Option<&TrustError> {
        self.why.as_ref()
    }
}

/// Tells a folder from another one that took its path. A number alone is given again to the next
/// folder that is made. Not every disk knows when it was made.
#[derive(Debug, PartialEq, Eq)]
struct Place {
    device: u64,
    number: u64,
    made: Option<SystemTime>,
}

/// The list of the user: the real paths of the roots of the projects, in their state folder.
#[derive(Clone, Debug)]
pub struct Trust {
    /// The one of `state.toml`.
    folder: PathBuf,
    home: PathBuf,
}

impl Trust {
    /// From `XDG_STATE_HOME` and `HOME`. None without a home, which could then not be told from a
    /// project: nothing is trusted.
    pub fn of(state_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<Self> {
        let folder = own_file::folder(state_home, home, ".local/state")?;
        let home = PathBuf::from(home?);
        home.is_absolute().then_some(Self { folder, home })
    }

    /// Where the list is, to say it.
    pub fn file(&self) -> PathBuf {
        self.folder.join(FILE)
    }

    /// Whether the scripts of the project of the opened folder may run. Nothing is written.
    pub fn ask(&self, opened: &Folder) -> Answer {
        let root = project::root_of(opened);
        let not = |place, why| {
            Answer::Not(Question {
                root: root.to_owned(),
                place,
                why,
            })
        };
        let (folder, place) = match self.fit(root) {
            Ok(fit) => fit,
            Err(why) => return not(None, Some(why)),
        };
        match self.list() {
            Ok(list) if list.holds(root) => Answer::Trusted(Trusted { folder }),
            Ok(_) => not(Some(place), None),
            Err(why) => not(Some(place), Some(why)),
        }
    }

    /// The yes of the user to a question. A damaged list is renamed beside and a new one is started:
    /// what it held is asked again.
    pub fn trust(&self, question: &Question) -> Result<Trusted, TrustError> {
        let root = &question.root;
        // Before anything is written.
        self.fit(root)?;
        let _lock = self.lock()?;
        let (folder, place) = self.fit(root)?;
        if question.place.as_ref() != Some(&place) {
            return Err(TrustError::Moved);
        }
        let mut list = match self.list() {
            Err(TrustError::Damaged(_)) => {
                own_file::rename_aside(&self.file())?;
                List::default()
            }
            list => list?,
        };
        if !list.holds(root) {
            let root = root.to_str().ok_or(TrustError::NotUtf8)?;
            list.projects.push(root.to_owned());
            self.write(list)?;
        }
        Ok(Trusted { folder })
    }

    /// Takes back the project a folder is in, and the folder itself if it was trusted as a project
    /// of its own. It may be gone from the disk. Gives what was in the list: nothing, perhaps.
    pub fn remove(&self, folder: &Path) -> Result<Vec<PathBuf>, TrustError> {
        let mut removed = vec![real_of(&absolute(folder)?)?];
        if let Ok(folder) = Folder::open(folder) {
            removed.push(project::root_of(&folder).to_owned());
        }
        let is_removed = |project: &String| removed.iter().any(|it| it == Path::new(project));
        if !self.list()?.projects.iter().any(is_removed) {
            return Ok(Vec::new());
        }
        let _lock = self.lock()?;
        let mut list = self.list()?;
        let gone = list.projects.extract_if(.., |it| is_removed(it));
        let gone: Vec<PathBuf> = gone.map(PathBuf::from).collect();
        if !gone.is_empty() {
            self.write(list)?;
        }
        Ok(gone)
    }

    /// Those of the list, in the order they were added. Some may be gone from the disk.
    pub fn projects(&self) -> Result<Vec<PathBuf>, TrustError> {
        let projects = self.list()?.projects;
        Ok(projects.into_iter().map(PathBuf::from).collect())
    }

    /// Whether this may be a trusted project, in the list or not.
    fn fit(&self, root: &Path) -> Result<(Folder, Place), TrustError> {
        let folder = Folder::open(root)?.known_as_project();
        if folder.root() != root {
            // A link took its place.
            return Err(TrustError::Moved);
        }
        if root.to_str().is_none() {
            return Err(TrustError::NotUtf8);
        }
        if fs::canonicalize(&self.home)?.starts_with(root) {
            return Err(TrustError::TooWide);
        }
        let known = fs::metadata(root)?;
        if is_shared(&known) {
            return Err(TrustError::Shared);
        }
        if real_of(&self.folder)?.starts_with(root) {
            return Err(TrustError::ListInProject);
        }
        let place = Place {
            device: known.dev(),
            number: known.ino(),
            made: known.created().ok(),
        };
        Ok((folder, place))
    }

    /// A list that is not there is empty.
    fn list(&self) -> Result<List, TrustError> {
        let is_absent = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
        match fs::metadata(&self.folder) {
            Ok(known) => is_ours(&self.folder, &known, ALL)?,
            Err(error) if is_absent(&error) => return Ok(List::default()),
            Err(error) => return Err(error.into()),
        }
        let path = self.file();
        match fs::symlink_metadata(&path) {
            Ok(known) if known.is_symlink() => {
                let what = format!("{} is a link", path.display());
                return Err(TrustError::NotOurs(what));
            }
            Err(error) if is_absent(&error) => return Ok(List::default()),
            _ => {}
        }
        // What is checked is what was opened. A pipe does not make it wait.
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(flags(OFlags::NOFOLLOW | OFlags::NONBLOCK))
            .open(&path)?;
        let known = file.metadata()?;
        if !known.is_file() {
            let what = format!("{} is not a file", path.display());
            return Err(TrustError::NotOurs(what));
        }
        is_ours(&path, &known, GROUP_AND_ALL)?;
        let mut bytes = Vec::new();
        file.take(MOST_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        List::read(&bytes)
    }

    /// No other Kassets writes the list as long as what is given is held. Without a lock nothing is
    /// written: the removal of a project could be lost.
    fn lock(&self) -> Result<File, TrustError> {
        let mut folder = DirBuilder::new();
        folder.recursive(true).mode(0o700).create(&self.folder)?;
        is_ours(&self.folder, &fs::metadata(&self.folder)?, ALL)?;
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(flags(OFlags::NOFOLLOW | OFlags::NONBLOCK))
            .open(self.folder.join(LOCK))?;
        file.lock()?;
        Ok(file)
    }

    /// In one step, for the user alone: a temporary file has the rights 0600.
    fn write(&self, list: List) -> Result<(), TrustError> {
        let text = list.text();
        if text.len() > MOST_BYTES {
            return Err(TrustError::Full);
        }
        let mut beside = tempfile::Builder::new()
            .prefix(".trusted.")
            .tempfile_in(&self.folder)?;
        beside.write_all(text.as_bytes())?;
        beside.as_file().sync_all()?;
        beside.persist(self.file()).map_err(|error| error.error)?;
        // So that a removal is not undone by a power cut. Not every disk can.
        let _ = File::open(&self.folder).and_then(|folder| folder.sync_all());
        Ok(())
    }
}

/// What the file holds. What is not known here is kept as it is.
#[derive(Debug, Default)]
struct List {
    document: DocumentMut,
    projects: Vec<String>,
}

impl List {
    /// All of it is understood, or none of it counts.
    fn read(bytes: &[u8]) -> Result<Self, TrustError> {
        let damaged = |what: &str| TrustError::Damaged(what.to_owned());
        if bytes.len() > MOST_BYTES {
            return Err(damaged("it is too large"));
        }
        let text = str::from_utf8(bytes).map_err(|_| damaged("it is not UTF-8"))?;
        let document = toml_text::parse(text).map_err(|refused| match refused {
            // Not the fault of the file.
            Refused::NotRead(_) => TrustError::Io(io::Error::other(refused.to_string())),
            _ => damaged(&refused.to_string()),
        })?;
        match document.get(VERSION_KEY).and_then(Item::as_integer) {
            Some(VERSION) => {}
            Some(version) if version > VERSION => return Err(TrustError::Newer(version)),
            _ => return Err(damaged("it does not say its version")),
        }
        let projects = document.get(PROJECTS).and_then(Item::as_array);
        let projects = projects.ok_or_else(|| damaged("it has no list of projects"))?;
        let whole = |project: &Value| {
            let path = project.as_str().filter(|it| Path::new(it).is_absolute());
            path.map(str::to_owned)
        };
        let projects: Option<Vec<String>> = projects.iter().map(whole).collect();
        let projects = projects.ok_or_else(|| damaged("a project is not a whole path"))?;
        Ok(Self {
            document: document.into_mut(),
            projects,
        })
    }

    /// To the letter: a path that is written otherwise, by its case too, is another one.
    fn holds(&self, root: &Path) -> bool {
        let root = root.to_str();
        root.is_some_and(|root| self.projects.iter().any(|it| it == root))
    }

    fn text(mut self) -> String {
        let mut projects = Array::from_iter(self.projects);
        for project in projects.iter_mut() {
            project.decor_mut().set_prefix("\n  ");
        }
        projects.set_trailing_comma(!projects.is_empty());
        projects.set_trailing(if projects.is_empty() { "" } else { "\n" });
        self.document[VERSION_KEY] = value(VERSION);
        self.document[PROJECTS] = value(projects);
        self.document.to_string()
    }
}

/// Whether every user of the machine writes in this folder.
pub(crate) fn is_shared(known: &Metadata) -> bool {
    known.mode() & SHARED == SHARED
}

/// Refuses what another user could have written. `shared` are the rights that nobody else may have.
pub(crate) fn is_ours(path: &Path, known: &Metadata, shared: u32) -> Result<(), TrustError> {
    let path = path.display();
    if known.uid() != rustix::process::geteuid().as_raw() {
        let what = format!("{path} belongs to another user");
        return Err(TrustError::NotOurs(what));
    }
    if known.mode() & shared != 0 {
        let what = format!("other users can write in {path}");
        return Err(TrustError::NotOurs(what));
    }
    Ok(())
}

pub(crate) fn flags(flags: OFlags) -> i32 {
    flags.bits().cast_signed()
}

/// The real path of what may not be there: links are followed as far as it is.
fn real_of(path: &Path) -> io::Result<PathBuf> {
    for at in path.ancestors() {
        match fs::canonicalize(at) {
            Ok(mut real) => {
                real.extend(path.strip_prefix(at).unwrap_or(Path::new("")));
                return Ok(real);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

#[cfg(test)]
mod tests;
