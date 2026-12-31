//! The trials that are not finished, on the disk: a file for each, in the state folder of the user.
//! The model as opened and each of its variants have their own. `docs/changes.md` says what it holds.
//!
//! [`Trials::open`] gives what was kept of a model and its [`TrialFile`], which writes what comes
//! next, and [`Trials::open_on`] the same for a variant. Nothing is written, nor removed, before a
//! change is given to it.

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read as _};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use toml_edit::{DocumentMut, Value};

use crate::changes::Changes;
use crate::changes::text::{self, MOST_BYTES, TextError, Unknown, Wrong};
use crate::folder::FolderError;
use crate::variants::{Variant, Variants};
use crate::{Folder, own_file};

/// Beside `state.toml`.
const TRIALS: &str = "trials";

/// The real path of the model.
const MODEL: &str = "model";
/// The folder the paths of the pictures go from. It stays the one of the first write, whatever is
/// opened later: what is not known in the file may hold such paths too.
const FOLDER: &str = "folder";
/// The variant the trial was made on, by the name of its file without `.toml`. Absent for the model
/// as opened.
const VARIANT: &str = "variant";
/// The number of the changes of that variant when the trial began, to know that it is another now.
const BASE: &str = "base";

/// What is read of a file to know its model: far more than the longest path takes.
const HEAD: u64 = 64 << 10;

/// Where the trials of the user are.
#[derive(Clone, Debug)]
pub struct Trials {
    folder: PathBuf,
}

/// What was kept of a model, or of a variant. When nothing was, it is as it starts.
#[derive(Debug)]
pub struct Opened {
    pub file: TrialFile,
    /// All that is seen, with what the variant says. The pictures go from the opened folder,
    /// whatever the one they were chosen in.
    pub changes: Changes,
    /// The variant does not say any more what it did when the trial began: something else has
    /// changed it. It stays so until the trial is taken away, or the same as the variant.
    pub has_moved: bool,
    /// The number of the changes of the variant when the trial began. None when the file does not say
    /// it, and for the model as opened.
    pub base: Option<String>,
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

/// The trials of the models of a folder.
#[derive(Debug, Default)]
pub struct Listed {
    /// One for each trial, sorted by the paths of the models. For one model, its own trial is before
    /// those of its variants.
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
    /// None for the trial of the model as opened.
    pub variant: Option<TriedVariant>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TriedVariant {
    /// The name of its file, without `.toml`.
    pub file: String,
    /// Whether the model has this variant in the project. When it has not, [`Trials::open_left`]
    /// gives the trial.
    pub is_there: bool,
}

impl Listed {
    /// The trials of one model, by its real path.
    pub fn of(&self, model: &Path) -> &[TriedModel] {
        let start = self.models.partition_point(|it| it.path < model);
        let end = self.models.partition_point(|it| it.path <= model);
        &self.models[start..end]
    }
}

/// Why a trial is not read, or not written. The file of before is still there.
#[derive(Debug)]
pub enum TrialError {
    /// The model is not one of the opened folder.
    Model(FolderError),
    /// The path of the model is not UTF-8, and cannot be written.
    NotUtf8,
    /// The changes are too large to be written.
    Text(TextError),
    /// The file is of a later version. It is left as it is.
    Later(PathBuf, i64),
    /// The file is of another trial, for this model. It is left as it is.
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
            Self::Later(file, version) => {
                let file = file.file_name().unwrap_or_default().to_string_lossy();
                let later = text::later(*version);
                write!(f, "its trial, kassets/{TRIALS}/{file}, is {later}")
            }
            Self::OfAnother(model) => {
                write!(f, "the file is of another trial, for {}", model.display())
            }
            Self::Changed => f.write_str("another window has changed the trial of this model"),
            Self::NotSetAside(why, error) => write!(f, "{why}. It cannot be set aside: {error}"),
            Self::Io(error) => write!(f, "the trial cannot be kept: {}", own_file::refusal(error)),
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

/// The model of a trial, and its variant.
type Heading = (String, Option<String>);

/// What a trial is made on.
#[derive(Clone, Copy)]
struct Of<'a> {
    model: &'a str,
    variant: Option<&'a str>,
}

/// What is seen without a trial.
#[derive(Debug, Default)]
struct Start {
    changes: Changes,
    /// The one of the changes of a variant.
    number: Option<String>,
}

/// A file that is understood.
pub(crate) struct Found {
    pub bytes: Vec<u8>,
    pub read: text::Read,
    from: String,
}

impl Found {
    /// The folder the paths of its pictures go from.
    pub fn from(&self) -> &str {
        &self.from
    }

    /// The number of the changes of its variant when it began.
    pub fn base(&self) -> Option<&str> {
        self.read.unknown.own(BASE)
    }

    /// The same file once what was read is changed, with this number of the changes of its variant.
    pub fn written(&self, base: Option<&str>) -> Result<Vec<u8>, TextError> {
        let unknown = &self.read.unknown;
        let own = [MODEL, FOLDER, VARIANT].map(|key| (key, unknown.own(key)));
        let own = own.into_iter().chain([(BASE, base)]);
        let own = own.filter_map(|(key, text)| Some((key, text::on_one_line(text?))));
        let own: Vec<(&str, Value)> = own.collect();
        Ok(text::write_whole(&self.read.changes, unknown, &own)?.into_bytes())
    }

    /// Takes out what these changes say too, by the names alone, for a file of the same trial that has
    /// nothing else. Both are then to be [written](Self::written).
    pub fn take_out(&mut self, of: &Changes) -> Self {
        Self {
            bytes: Vec::new(),
            read: self.read.take_out(of, &[MODEL, FOLDER, VARIANT, BASE]),
            from: self.from.clone(),
        }
    }

    /// The same file once its model has another path. No other byte changes.
    pub fn with_model(&self, model: &str) -> Result<Vec<u8>, TextError> {
        let text = str::from_utf8(&self.bytes);
        let text = text.map_err(|_| TextError::NotUnderstood("it is not UTF-8".into()))?;
        let new = text::with_values(text, &[(MODEL, text::on_one_line(model))])?;
        Ok(new.into_bytes())
    }
}

impl Trials {
    /// Those beside the file [`state::path`](crate::state::path) gives. The disk is not asked.
    pub fn beside(state: &Path) -> Self {
        Self {
            folder: state.with_file_name(TRIALS),
        }
    }

    /// The trial of a model of the opened folder, as it was opened. A model that is not there any
    /// more may have one.
    ///
    /// After an error there is nothing to write with: what is on the disk is not to be covered.
    pub fn open(&self, folder: &Folder, model: &Path) -> Result<Opened, TrialError> {
        self.open_of(folder, model, None, Start::default())
    }

    /// The trial of a variant, which was read for the same opened folder. To begin another one on
    /// what the variant says now, the first is taken away, then this is asked again.
    pub fn open_on(&self, folder: &Folder, variant: &Variant) -> Result<Opened, TrialError> {
        let start = Start {
            changes: variant.changes.clone(),
            number: Some(variant.number.clone()),
        };
        self.open_of(folder, &variant.model, Some(&variant.file), start)
    }

    /// The trial of a variant that is not there any more, as [`Listed`] says it. It is given as one
    /// of the model as opened, and takes nothing from the one the model may have. It stays in its
    /// file, where the variant finds it if it comes back.
    pub fn open_left(
        &self,
        folder: &Folder,
        model: &Path,
        variant: &str,
    ) -> Result<Opened, TrialError> {
        self.open_of(folder, model, Some(variant), Start::default())
    }

    fn open_of(
        &self,
        folder: &Folder,
        model: &Path,
        variant: Option<&str>,
        start: Start,
    ) -> Result<Opened, TrialError> {
        let real = match folder.locate(model) {
            Err(FolderError::NotFound) if model.starts_with(folder.root()) => model.to_owned(),
            real => real.map_err(TrialError::Model)?,
        };
        let (Some(model), Some(root)) = (real.to_str(), folder.root().to_str()) else {
            return Err(TrialError::NotUtf8);
        };
        let of = Of { model, variant };
        let path = self.file_of(of);
        let (found, set_aside) = match find(&path, of) {
            Err(TrialError::Text(why)) if is_damage(&why) => self.set_aside(&path, of, why)?,
            found => (found?, None),
        };
        let (on_disk, wrong) = match found {
            Some(Found { bytes, read, from }) => {
                let mut changes = read.changes.rebased(&from, root);
                let mut base = read.unknown.own(BASE).map(str::to_owned);
                if let Some(number) = start
                    .number
                    .as_ref()
                    .filter(|it| base.as_ref() != Some(*it))
                {
                    let is_same = changes.without_placed() == start.changes;
                    let has_pieces = !changes.placed().is_empty();
                    if is_same {
                        // The variant came to say the same: what is tried next starts from it.
                        base = Some(number.clone());
                    } else if has_pieces && base.is_some() && number_in(folder, &changes) == base {
                        // Nothing else than single pieces is tried, and a variant says nothing of
                        // them: it is seen as it is now, with them.
                        changes = start.changes.with_placed(changes.placed());
                        base = Some(number.clone());
                    }
                }
                let on_disk = OnDisk {
                    bytes: Some(bytes),
                    changes,
                    unknown: read.unknown,
                    from,
                    base,
                };
                (on_disk, read.wrong)
            }
            None => {
                let from = root.to_owned();
                let on_disk = OnDisk {
                    bytes: None,
                    changes: start.changes.clone(),
                    unknown: Unknown::default(),
                    from,
                    base: start.number.clone(),
                };
                (on_disk, Vec::new())
            }
        };
        Ok(Opened {
            changes: on_disk.changes.clone(),
            has_moved: start.number.is_some() && on_disk.base != start.number,
            base: on_disk.base.clone(),
            wrong,
            set_aside,
            file: TrialFile {
                path,
                model: model.to_owned(),
                variant: variant.map(str::to_owned),
                root: root.to_owned(),
                start: Mutex::new(start),
                given: Mutex::default(),
                on_disk: Mutex::new(on_disk),
            },
        })
    }

    /// The trials of the models under a folder. No model is read, and only the first lines of each
    /// trial, and of its variant, are. One of a later version is listed too.
    pub fn list(&self, folder: &Folder) -> io::Result<Listed> {
        let mut listed = Listed::default();
        // When they cannot be read, none is there to be opened.
        let variants = Variants::of(folder).ok();
        for (file, heading) in self.headings()? {
            match heading {
                Some((model, variant)) => {
                    let path = PathBuf::from(model);
                    if path.starts_with(folder.root()) {
                        let variant = variant.map(|file| TriedVariant {
                            is_there: variants.as_ref().is_some_and(|it| it.has(&path, &file)),
                            file,
                        });
                        listed.models.push(TriedModel {
                            is_there: path.is_file(),
                            path,
                            variant,
                        });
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

    /// The model of each trial, wherever it is, by its real path, and the variant that the trial is
    /// made on, by the name of its file. Nothing is written.
    pub fn all(&self) -> io::Result<Vec<(String, Option<String>)>> {
        let all = self.headings()?.into_iter();
        let mut all: Vec<Heading> = all.filter_map(|(_, heading)| heading).collect();
        all.sort();
        Ok(all)
    }

    /// The files that may be trials, and the model and the variant of each. None for one that does
    /// not say them, or that has not the name they give.
    fn headings(&self) -> io::Result<Vec<(PathBuf, Option<Heading>)>> {
        let mut headings = Vec::new();
        let entries = match fs::read_dir(&self.folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(headings),
            entries => entries?,
        };
        for entry in entries {
            let file = entry?.path();
            // Neither those that were set aside, nor those being written.
            if file.extension() != Some(OsStr::new("toml")) {
                continue;
            }
            let is_named_after = |(model, variant): &Heading| {
                let variant = variant.as_deref();
                self.file_of(Of { model, variant }) == file
            };
            let heading = heading_of(&file).filter(is_named_after);
            headings.push((file, heading));
        }
        Ok(headings)
    }

    /// The files of the trials of a model, by the path they say, and the variant of each. That of
    /// the model as opened is the first.
    pub(crate) fn of_model(&self, model: &str) -> io::Result<Vec<(PathBuf, Option<String>)>> {
        let all = self.headings()?.into_iter();
        let of_model = all.filter_map(|(file, heading)| {
            let (of, variant) = heading?;
            (of == model).then_some((file, variant))
        });
        let mut of_model: Vec<_> = of_model.collect();
        of_model.sort_by(|(_, a), (_, b)| a.cmp(b));
        Ok(of_model)
    }

    /// The file of a trial, there or not.
    pub(crate) fn path_of(&self, model: &str, variant: Option<&str>) -> PathBuf {
        self.file_of(Of { model, variant })
    }

    /// What a file that [`Self::of_model`] gives holds. None when it is not there any more.
    pub(crate) fn found(
        file: &Path,
        model: &str,
        variant: Option<&str>,
    ) -> Result<Option<Found>, TrialError> {
        find(file, Of { model, variant })
    }

    /// No other window writes a trial as long as what is given is held.
    pub(crate) fn lock(&self) -> io::Result<File> {
        lock_folder(&self.folder)
    }

    fn file_of(&self, of: Of<'_>) -> PathBuf {
        let name = match of.variant {
            None => own_file::named_after(of.model),
            // No path holds this character.
            Some(variant) => own_file::named_after(&format!("{}\0{variant}", of.model)),
        };
        self.folder.join(name)
    }

    /// Another window may have done it, and written a new one since: that one is found.
    fn set_aside(
        &self,
        path: &Path,
        of: Of<'_>,
        why: TextError,
    ) -> Result<(Option<Found>, Option<SetAside>), TrialError> {
        let _lock = match lock_folder(&self.folder) {
            Ok(lock) => lock,
            Err(error) => return Err(TrialError::NotSetAside(why, error)),
        };
        let why = match find(path, of) {
            Err(TrialError::Text(why)) if is_damage(&why) => why,
            found => return Ok((found?, None)),
        };
        match own_file::rename_aside(path) {
            Ok(file) => Ok((None, Some(SetAside { why, file }))),
            Err(error) => Err(TrialError::NotSetAside(why, error)),
        }
    }
}

/// The file of one trial. It can be shared by several threads.
///
/// To give a change costs nothing, and is for who makes it. To write is for the background. What is
/// written is always the last that was given, so two writes cannot be done in the wrong order.
#[derive(Debug)]
pub struct TrialFile {
    path: PathBuf,
    model: String,
    variant: Option<String>,
    /// The opened folder.
    root: String,
    start: Mutex<Start>,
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
    /// The number of the changes of the variant it began on.
    base: Option<String>,
}

impl TrialFile {
    /// All that is seen on the model, with what its variant says, in place of what was given before.
    /// The disk is not asked.
    pub fn give(&self, changes: Changes) {
        *held(&self.given) = Some(changes);
    }

    /// The variant was kept over, or taken as something else wrote it: the trial starts from what it says
    /// now, or goes away once it says the same. The disk is not asked.
    pub fn stands_on(&self, variant: &Variant) {
        let mut on_disk = held(&self.on_disk);
        let mut start = held(&self.start);
        // The file may have been read with this variant, and still say what the trial began on.
        on_disk.base = Some(variant.number.clone());
        if start.number.as_ref() != Some(&variant.number) {
            *start = Start {
                changes: variant.changes.clone(),
                number: Some(variant.number.clone()),
            };
        }
    }

    /// The trial was made on what the variant said then, by its number: [`Opened::base`]. A file that was
    /// taken away and comes back says it again. The disk is not asked.
    pub fn stood_on(&self, base: Option<String>) {
        held(&self.on_disk).base = base;
    }

    /// Writes what was given last, if it is not what the file holds. When it is what is seen without
    /// a trial, the model as opened or the variant, the file is removed, unless it holds something
    /// that is not known here.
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
        let start = held(&self.start);
        let is_start = *changes == start.changes;
        // Back at what the variant says now, what is tried next starts from it.
        let base = match &start.number {
            Some(number) if is_start => Some(number.clone()),
            _ => on_disk.base.clone(),
        };
        let mut own = vec![
            (MODEL, text::on_one_line(&self.model)),
            (FOLDER, text::on_one_line(&on_disk.from)),
        ];
        if let Some(variant) = &self.variant {
            own.push((VARIANT, text::on_one_line(variant)));
            own.extend(base.as_deref().map(|base| (BASE, text::on_one_line(base))));
        }
        let is_nothing = is_start && on_disk.unknown.holds_only(&own);
        // The variant may have come to say what its trial does: the file has to go.
        let is_stale = is_nothing && self.variant.is_some() && on_disk.bytes.is_some();
        // And once the variant says something else again, it has to come back.
        let is_missing = !is_nothing && on_disk.bytes.is_none();
        if !over && *changes == on_disk.changes && !is_stale && !is_missing {
            return Ok(());
        }
        let new = if is_nothing {
            None
        } else {
            let rebased = changes.rebased(&self.root, &on_disk.from);
            let text = text::write_whole(&rebased, &on_disk.unknown, &own)?;
            Some(text.into_bytes())
        };

        let folder = self.path.parent().unwrap_or(Path::new(""));
        let _lock = lock_folder(folder)?;
        let found = bytes_of(&self.path)?;
        if found != new {
            if found != on_disk.bytes {
                if !over {
                    return Err(TrialError::Changed);
                }
                if let Some(Err(TextError::Newer(version))) = found.as_deref().map(read) {
                    return Err(TrialError::Later(self.path.clone(), version));
                }
            }
            match &new {
                Some(new) => own_file::write_bytes(new, &self.path)?,
                None => fs::remove_file(&self.path)?,
            }
        }
        on_disk.bytes = new;
        on_disk.changes = changes.clone();
        on_disk.base = base;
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

/// The number that a variant which says these changes has. None when its project is not found.
fn number_in(folder: &Folder, changes: &Changes) -> Option<String> {
    let variants = Variants::of(folder).ok()?;
    let (opened, project) = (folder.root().to_str()?, variants.root().to_str()?);
    Some(text::number_of(&changes.rebased(opened, project)))
}

/// Whether a file is to be set aside, and not left as it is.
fn is_damage(why: &TextError) -> bool {
    matches!(why, TextError::NotUnderstood(_) | TextError::TooLarge)
}

/// The file of a trial, if there is one.
fn find(path: &Path, of: Of<'_>) -> Result<Option<Found>, TrialError> {
    let Some(bytes) = bytes_of(path)? else {
        return Ok(None);
    };
    let read = read_trial(&bytes).map_err(|why| match why {
        TextError::Newer(version) => TrialError::Later(path.to_owned(), version),
        why => why.into(),
    })?;
    let not_said = |what: &str| TextError::NotUnderstood(format!("`{what}` is not a whole path"));
    let whole = |key| {
        let path = read.unknown.own(key).filter(|path| {
            let path = Path::new(path);
            path.is_absolute() && !path.components().any(|step| step == Component::ParentDir)
        });
        path.ok_or_else(|| not_said(key))
    };
    let model = whole(MODEL)?;
    let variant = read.unknown.own(VARIANT);
    if model == of.model && variant.is_none() && of.variant.is_some() {
        let what = format!("`{VARIANT}` is not the name of a file");
        return Err(TextError::NotUnderstood(what).into());
    }
    if (model, variant) != (of.model, of.variant) {
        return Err(TrialError::OfAnother(model.into()));
    }
    let from = whole(FOLDER)?.to_owned();
    Ok(Some(Found { bytes, read, from }))
}

/// What a file holds that is not a trial.
pub(crate) fn read(bytes: &[u8]) -> Result<text::Read, TextError> {
    text::read(text_of(bytes)?)
}

/// The same for a trial, which alone has what is tried on single pieces.
pub(crate) fn read_trial(bytes: &[u8]) -> Result<text::Read, TextError> {
    text::read_trial(text_of(bytes)?)
}

fn text_of(bytes: &[u8]) -> Result<&str, TextError> {
    if bytes.len() > MOST_BYTES {
        return Err(TextError::TooLarge);
    }
    str::from_utf8(bytes).map_err(|_| TextError::NotUnderstood("it is not UTF-8".into()))
}

/// None without a file. No more is read than it takes to know that one is too large.
pub(crate) fn bytes_of(path: &Path) -> io::Result<Option<Vec<u8>>> {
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

/// The model and the variant a file says it is of, from its first lines.
fn heading_of(file: &Path) -> Option<Heading> {
    if !fs::metadata(file).ok()?.is_file() {
        return None;
    }
    let head = File::open(file).ok()?.take(HEAD);
    let lines = BufReader::with_capacity(1 << 10, head).lines();
    // Under a table, it would be a key of that table.
    let lines = lines
        .map_while(Result::ok)
        .take_while(|line| !line.starts_with('['));
    let (mut model, mut variant) = (None, None);
    for line in lines {
        model = model.or_else(|| said_in(&line, MODEL));
        variant = variant.or_else(|| said_in(&line, VARIANT));
    }
    Some((model?, variant))
}

/// The text a line gives to a key.
fn said_in(line: &str, key: &str) -> Option<String> {
    let value = line.strip_prefix(key)?.trim_start().strip_prefix('=')?;
    // Only a text is given to the parser: it has no lists inside each other.
    if !value.trim_start().starts_with(['"', '\'']) {
        return None;
    }
    let line: DocumentMut = line.parse().ok()?;
    Some(line.get(key)?.as_str()?.to_owned())
}
