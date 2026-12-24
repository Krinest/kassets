//! The trials that are not finished, on the disk: one file for each model that has one, in the state
//! folder of the user. `docs/changes.md` says what it holds.
//!
//! [`Trials::open`] gives what was kept of a model and its [`TrialFile`], which writes what comes
//! next. Nothing is written, nor removed, before a change is given to it.

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read as _};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use toml_edit::DocumentMut;

use crate::changes::Changes;
use crate::changes::text::{self, MOST_BYTES, TextError, Unknown, Wrong};
use crate::folder::FolderError;
use crate::{Folder, own_file};

/// Beside `state.toml`.
const TRIALS: &str = "trials";

/// The real path of the model.
const MODEL: &str = "model";
/// The folder the paths of the pictures go from. It stays the one of the first write, whatever is
/// opened later: what is not known in the file may hold such paths too.
const FOLDER: &str = "folder";

/// What is read of a file to know its model: far more than the longest path takes.
const HEAD: u64 = 64 << 10;

/// Where the trials of the user are.
#[derive(Clone, Debug)]
pub struct Trials {
    folder: PathBuf,
}

/// What was kept of a model. All is empty when nothing was.
#[derive(Debug)]
pub struct Opened {
    pub file: TrialFile,
    /// The pictures go from the opened folder, whatever the one they were chosen in.
    pub changes: Changes,
    /// What is left out of the changes, and of the file once it is written again.
    pub wrong: Vec<Wrong>,
    /// A file was there and is not understood.
    pub set_aside: Option<SetAside>,
}

/// A file that is not understood was renamed, for the next one to take its place.
#[derive(Debug)]
pub struct SetAside {
    pub why: TextError,
    /// Where it is now.
    pub file: PathBuf,
}

/// The models of a folder that have a trial.
#[derive(Debug, Default)]
pub struct Listed {
    /// Sorted by their paths.
    pub models: Vec<TriedModel>,
    /// The files that do not say their model as Kassets writes it: it may be in any folder.
    pub unread: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TriedModel {
    /// Its real path when the trial was written. [`Trials::open`] takes it, there or not.
    pub path: PathBuf,
    /// Whether there is a file at this path.
    pub is_there: bool,
}

/// Why a trial is not read, or not written. The file of before is still there.
#[derive(Debug)]
pub enum TrialError {
    /// The model is not one of the opened folder.
    Model(FolderError),
    /// The path of the model is not UTF-8, and cannot be written.
    NotUtf8,
    /// The changes are too large to be written, or the file is of a later version.
    Text(TextError),
    /// The file is of another model, this one. It is left as it is.
    OfAnother(PathBuf),
    /// The file is not the one that was read: another window has written it, or removed it.
    /// [`Trials::open`] takes the other, and [`TrialFile::write_over`] keeps this one.
    Changed,
    /// The file is not understood, and could not be set aside.
    NotSetAside(TextError, io::Error),
    /// What the disk refuses.
    Io(io::Error),
}

impl fmt::Display for TrialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Model(error) => write!(f, "the model: {error}"),
            Self::NotUtf8 => f.write_str("the path of the model is not UTF-8"),
            Self::Text(error) => error.fmt(f),
            Self::OfAnother(model) => {
                write!(f, "the file is of another model, {}", model.display())
            }
            Self::Changed => f.write_str("another window has changed the trial of this model"),
            Self::NotSetAside(why, error) => write!(f, "{why}. It cannot be set aside: {error}"),
            Self::Io(error) => write!(f, "the trial cannot be kept: {error}"),
        }
    }
}

impl std::error::Error for TrialError {}

impl From<io::Error> for TrialError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<TextError> for TrialError {
    fn from(error: TextError) -> Self {
        Self::Text(error)
    }
}

/// A file that is understood.
struct Found {
    bytes: Vec<u8>,
    read: text::Read,
    from: String,
}

impl Trials {
    /// Those beside the file [`state::path`](crate::state::path) gives. The disk is not asked.
    pub fn beside(state: &Path) -> Self {
        Self {
            folder: state.with_file_name(TRIALS),
        }
    }

    /// The trial of a model of the opened folder. A model that is not there any more may have one.
    ///
    /// After an error there is nothing to write with: what is on the disk is not to be covered.
    pub fn open(&self, folder: &Folder, model: &Path) -> Result<Opened, TrialError> {
        let real = match folder.locate(model) {
            Err(FolderError::NotFound) if model.starts_with(folder.root()) => model.to_owned(),
            real => real.map_err(TrialError::Model)?,
        };
        let (Some(model), Some(root)) = (real.to_str(), folder.root().to_str()) else {
            return Err(TrialError::NotUtf8);
        };
        let path = self.file_of(model);
        let (found, set_aside) = match find(&path, model) {
            Err(TrialError::Text(why)) if is_damage(&why) => self.set_aside(&path, model, why)?,
            found => (found?, None),
        };
        let (on_disk, wrong) = match found {
            Some(Found { bytes, read, from }) => {
                let on_disk = OnDisk {
                    bytes: Some(bytes),
                    changes: read.changes.rebased(&from, root),
                    unknown: read.unknown,
                    from,
                };
                (on_disk, read.wrong)
            }
            None => {
                let from = root.to_owned();
                let on_disk = OnDisk {
                    bytes: None,
                    changes: Changes::default(),
                    unknown: Unknown::default(),
                    from,
                };
                (on_disk, Vec::new())
            }
        };
        Ok(Opened {
            changes: on_disk.changes.clone(),
            wrong,
            set_aside,
            file: TrialFile {
                path,
                model: model.to_owned(),
                root: root.to_owned(),
                given: Mutex::default(),
                on_disk: Mutex::new(on_disk),
            },
        })
    }

    /// The models under a folder that have a trial. No model is read, and only the first lines of
    /// each trial are. One of a later version is listed too.
    pub fn list(&self, folder: &Folder) -> io::Result<Listed> {
        let mut listed = Listed::default();
        let entries = match fs::read_dir(&self.folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(listed),
            entries => entries?,
        };
        for entry in entries {
            let file = entry?.path();
            // Neither those that were set aside, nor those being written.
            if file.extension() != Some(OsStr::new("toml")) {
                continue;
            }
            match model_of(&file).filter(|model| self.file_of(model) == file) {
                Some(model) => {
                    let path = PathBuf::from(model);
                    if path.starts_with(folder.root()) {
                        let is_there = path.is_file();
                        listed.models.push(TriedModel { path, is_there });
                    }
                }
                // Another window may have removed it.
                None if fs::symlink_metadata(&file).is_ok() => listed.unread.push(file),
                None => {}
            }
        }
        listed.models.sort();
        listed.unread.sort();
        Ok(listed)
    }

    fn file_of(&self, model: &str) -> PathBuf {
        // FNV-1a on 64 bits: the same on every machine and in every version.
        let number = model.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        self.folder.join(format!("{number:016x}.toml"))
    }

    /// Another window may have done it, and written a new one since: that one is found.
    fn set_aside(
        &self,
        path: &Path,
        model: &str,
        why: TextError,
    ) -> Result<(Option<Found>, Option<SetAside>), TrialError> {
        let _lock = match lock_folder(&self.folder) {
            Ok(lock) => lock,
            Err(error) => return Err(TrialError::NotSetAside(why, error)),
        };
        let why = match find(path, model) {
            Err(TrialError::Text(why)) if is_damage(&why) => why,
            found => return Ok((found?, None)),
        };
        let mut file = path.with_added_extension("damaged");
        let mut round = 1;
        while fs::symlink_metadata(&file).is_ok() {
            round += 1;
            file = path.with_added_extension(format!("damaged-{round}"));
        }
        match fs::rename(path, &file) {
            Ok(()) => Ok((None, Some(SetAside { why, file }))),
            Err(error) => Err(TrialError::NotSetAside(why, error)),
        }
    }
}

/// The file of the trial of one model. It can be shared by several threads.
///
/// To give a change costs nothing, and is for who makes it. To write is for the background. What is
/// written is always the last that was given, so two writes cannot be done in the wrong order.
#[derive(Debug)]
pub struct TrialFile {
    path: PathBuf,
    model: String,
    /// The opened folder.
    root: String,
    /// What was given last, until it is written.
    given: Mutex<Option<Changes>>,
    on_disk: Mutex<OnDisk>,
}

/// The file as it was read, or written last.
#[derive(Debug)]
struct OnDisk {
    /// None without a file.
    bytes: Option<Vec<u8>>,
    /// As they are for the opened folder.
    changes: Changes,
    unknown: Unknown,
    /// The folder its paths go from.
    from: String,
}

impl TrialFile {
    /// All the changes of the model, in place of those given before. The disk is not asked.
    pub fn give(&self, changes: Changes) {
        *held(&self.given) = Some(changes);
    }

    /// Writes what was given last, if it is not what the file holds. Without a change left, the file
    /// is removed, unless it holds something that is not known here.
    ///
    /// After an error, what was given waits for the next write.
    pub fn write(&self) -> Result<(), TrialError> {
        self.write_given(false)
    }

    /// The same, in place of what another window has written. A file of a later version is still
    /// left as it is.
    pub fn write_over(&self) -> Result<(), TrialError> {
        self.write_given(true)
    }

    fn write_given(&self, over: bool) -> Result<(), TrialError> {
        let mut on_disk = held(&self.on_disk);
        // Only now: another thread may have written meanwhile.
        let Some(changes) = held(&self.given).take() else {
            return Ok(());
        };
        let written = self.replace(&mut on_disk, &changes, over);
        if written.is_err() {
            held(&self.given).get_or_insert(changes);
        }
        written
    }

    fn replace(
        &self,
        on_disk: &mut OnDisk,
        changes: &Changes,
        over: bool,
    ) -> Result<(), TrialError> {
        if !over && *changes == on_disk.changes {
            return Ok(());
        }
        let own = [
            (MODEL, self.model.as_str()),
            (FOLDER, on_disk.from.as_str()),
        ];
        let rebased = changes.rebased(&self.root, &on_disk.from);
        let new = text::write_with(&rebased, &on_disk.unknown, own)?;
        let new = new.map(String::into_bytes);

        let folder = self.path.parent().unwrap_or(Path::new(""));
        let _lock = lock_folder(folder)?;
        let found = bytes_of(&self.path)?;
        if found != new {
            if found != on_disk.bytes {
                if !over {
                    return Err(TrialError::Changed);
                }
                if let Some(Err(error @ TextError::Newer(_))) = found.as_deref().map(read) {
                    return Err(error.into());
                }
            }
            match &new {
                Some(new) => own_file::write_bytes(new, &self.path)?,
                None => fs::remove_file(&self.path)?,
            }
        }
        on_disk.bytes = new;
        on_disk.changes = changes.clone();
        Ok(())
    }
}

/// What a thread that panicked left is whole: it is only changed once the disk has answered.
fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One window at a time looks at a file and writes it, for as long as what is given is held.
fn lock_folder(folder: &Path) -> io::Result<File> {
    fs::create_dir_all(folder)?;
    let file = File::create(folder.join(".lock"))?;
    // Some network disks have no lock. Two windows are then told apart too, unless they write at
    // the very same time.
    let _ = file.lock();
    Ok(file)
}

/// Whether a file is to be set aside, and not left as it is.
fn is_damage(why: &TextError) -> bool {
    matches!(why, TextError::NotUnderstood(_) | TextError::TooLarge)
}

/// The file of a model, if it has one.
fn find(path: &Path, model: &str) -> Result<Option<Found>, TrialError> {
    let Some(bytes) = bytes_of(path)? else {
        return Ok(None);
    };
    let read = read(&bytes)?;
    let not_said = |what: &str| TextError::NotUnderstood(format!("`{what}` is not a whole path"));
    let whole = |key| {
        let path = read.unknown.own(key).filter(|path| {
            let path = Path::new(path);
            path.is_absolute() && !path.components().any(|step| step == Component::ParentDir)
        });
        path.ok_or_else(|| not_said(key))
    };
    let of = whole(MODEL)?;
    if of != model {
        return Err(TrialError::OfAnother(of.into()));
    }
    let from = whole(FOLDER)?.to_owned();
    Ok(Some(Found { bytes, read, from }))
}

fn read(bytes: &[u8]) -> Result<text::Read, TextError> {
    if bytes.len() > MOST_BYTES {
        return Err(TextError::TooLarge);
    }
    let text = str::from_utf8(bytes);
    text::read(text.map_err(|_| TextError::NotUnderstood("it is not UTF-8".into()))?)
}

/// None without a file. No more is read than it takes to know that one is too large.
fn bytes_of(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let read = || {
        // Before it is opened: a pipe would wait for ever.
        if !fs::metadata(path)?.is_file() {
            let what = format!("{} is not a file", path.display());
            return Err(own_file::invalid(what));
        }
        let mut bytes = Vec::new();
        let most = MOST_BYTES as u64 + 1;
        File::open(path)?.take(most).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    match read() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    }
}

/// The model a file says it is of, from its first lines.
fn model_of(file: &Path) -> Option<String> {
    if !fs::metadata(file).ok()?.is_file() {
        return None;
    }
    let head = File::open(file).ok()?.take(HEAD);
    let lines = BufReader::with_capacity(1 << 10, head).lines();
    // Under a table, it would be a key of that table.
    let mut lines = lines
        .map_while(Result::ok)
        .take_while(|line| !line.starts_with('['));
    lines.find_map(|line| {
        let value = line.strip_prefix(MODEL)?.trim_start().strip_prefix('=')?;
        // Only a text is given to the parser: it has no lists inside each other.
        if !value.trim_start().starts_with(['"', '\'']) {
            return None;
        }
        let line: DocumentMut = line.parse().ok()?;
        Some(line.get(MODEL)?.as_str()?.to_owned())
    })
}
