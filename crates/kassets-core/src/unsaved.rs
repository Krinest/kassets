//! The texts of scripts that are typed and not saved, on the disk: a file for each, in the state
//! folder of the user and for them alone, so that they are there at the next start.
//! `docs/scripts.md` says what one holds.
//!
//! A text of a trusted project is run as if it was in the project: a file that someone else could
//! have written does not count. All of this is for the background.

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use rustix::fs::OFlags;
use toml_edit::{DocumentMut, Item, value};

use crate::by_hand::is_by_hand;
use crate::changes::text::{later, on_one_line};
use crate::content::Number;
use crate::scripts::{self, is_luau};
use crate::toml_text::{self, Refused};
use crate::trust::{self, TrustError};
use crate::{Folder, own_file};

/// Beside `state.toml`.
const TEXTS: &str = "texts";

const VERSION_KEY: &str = "version";
const VERSION: i64 = 1;
/// Of places given by hand: a Kassets that knows none of them would set the file aside as a damaged one.
const VERSION_BY_HAND: i64 = 2;
/// The real path of the script.
const SCRIPT: &str = "script";
/// The model it was typed beside.
const MODEL: &str = "model";
/// The number of the file it was typed over.
const BASE: &str = "base";
const TEXT: &str = "text";
/// That file, for places given by hand: what another tool writes in it meanwhile is joined.
const OVER: &str = "over";

/// The largest text, with every character of it escaped.
const MOST_BYTES: u64 = 8 * scripts::MOST_BYTES;

/// Texts that are kept. One more is refused, and none is ever removed to make room.
const MOST_TEXTS: usize = 200;

/// Where the texts of the user are.
#[derive(Clone, Debug)]
pub struct Unsaved {
    folder: PathBuf,
}

/// A text that is not saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    /// The real path of its script.
    pub script: PathBuf,
    /// The model it was typed beside, as the list gives it: itself, or one that uses it.
    pub model: PathBuf,
    /// What tells the file it was typed over: see [`number_of`].
    pub base: String,
    /// All that the file would hold.
    pub text: Arc<str>,
    /// The file it was typed over, whole. None when only its number is known.
    pub over: Option<Arc<str>>,
}

/// The texts of the scripts of a folder.
#[derive(Debug, Default)]
pub struct Listed {
    /// Sorted by the paths of their scripts.
    pub texts: Vec<Text>,
    /// The files that are not used, and why: of any folder. A damaged one is renamed beside itself.
    pub unread: Vec<String>,
}

/// Why a text is not kept.
#[derive(Debug)]
pub enum NotKept {
    /// The path of the script, or of its model.
    NotUtf8,
    TooLarge,
    TooMany,
    /// The folder may be written by someone else.
    NotOurs(String),
    /// A later Kassets keeps a text of this script. It is left as it is.
    Later(i64),
    Io(io::Error),
}

impl fmt::Display for NotKept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUtf8 => f.write_str("the path of the script is not UTF-8"),
            Self::TooLarge => write!(
                f,
                "the text is larger than the {} bytes allowed",
                scripts::MOST_BYTES
            ),
            Self::TooMany => write!(f, "{MOST_TEXTS} texts wait to be saved already"),
            Self::NotOurs(what) => f.write_str(what),
            Self::Later(version) => write!(f, "another one waits, which is {}", later(*version)),
            Self::Io(error) => f.write_str(&own_file::refusal(error)),
        }
    }
}

impl std::error::Error for NotKept {}

impl From<io::Error> for NotKept {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Why a file is not used.
enum Refusal {
    /// It is set aside.
    Damaged(String),
    /// It is left as it is.
    Left(String),
    /// So is one of this version.
    Later(i64),
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        Self::Left(error.to_string())
    }
}

/// What tells the text of a file from any other.
pub fn number_of(text: &str) -> String {
    let mut number = Number::default();
    number.add(text.as_bytes());
    number.digits()
}

impl Unsaved {
    /// Those beside the file [`state::path`](crate::state::path) gives. The disk is not asked.
    pub fn beside(state: &Path) -> Self {
        Self {
            folder: state.with_file_name(TEXTS),
        }
    }

    /// The texts of the scripts under a folder, which may be gone from it.
    pub fn list(&self, folder: &Folder) -> io::Result<Listed> {
        let mut listed = Listed::default();
        let known = match fs::metadata(&self.folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(listed),
            known => known?,
        };
        if let Err(what) = not_ours(&self.folder, &known, trust::ALL) {
            listed.unread.push(what);
            return Ok(listed);
        }
        for file in self.files()? {
            let why = match self.read(&file) {
                Ok(Some(text)) => {
                    if text.script.starts_with(folder.root()) {
                        listed.texts.push(text);
                    }
                    continue;
                }
                // Another window has saved it.
                Ok(None) => continue,
                Err(Refusal::Left(why)) => format!("{}: {why}", file.display()),
                Err(Refusal::Later(version)) => {
                    format!("{}: it is {}", file.display(), later(version))
                }
                Err(Refusal::Damaged(why)) => match own_file::rename_aside(&file) {
                    Ok(aside) => format!("{why}. It is now {}", aside.display()),
                    Err(error) => format!("{}: {why}. It stays: {error}", file.display()),
                },
            };
            listed.unread.push(why);
        }
        listed.texts.sort_by(|a, b| a.script.cmp(&b.script));
        listed.unread.sort();
        Ok(listed)
    }

    /// The scripts whose text is kept, wherever they are. A file that is not used is left out, and
    /// left as it is.
    pub fn scripts(&self) -> io::Result<Vec<PathBuf>> {
        let files = match self.files() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            files => files?,
        };
        let texts = files
            .iter()
            .filter_map(|file| self.read(file).ok().flatten());
        let mut scripts: Vec<PathBuf> = texts.map(|text| text.script).collect();
        scripts.sort();
        Ok(scripts)
    }

    /// Keeps a text, in place of the one that was kept of this script, unless a later Kassets kept that
    /// one: in one step, and with the rights of a temporary file, which are 0600.
    pub fn keep(&self, text: &Text) -> Result<(), NotKept> {
        if text.text.len() as u64 > scripts::MOST_BYTES {
            return Err(NotKept::TooLarge);
        }
        let utf8 = |path: &Path| path.to_str().map(on_one_line).ok_or(NotKept::NotUtf8);
        let mut document = DocumentMut::new();
        let version = match is_by_hand(&text.script) {
            true => VERSION_BY_HAND,
            false => VERSION,
        };
        document[VERSION_KEY] = value(version);
        document[SCRIPT] = value(utf8(&text.script)?);
        document[MODEL] = value(utf8(&text.model)?);
        document[BASE] = value(on_one_line(&text.base));
        document[TEXT] = value(on_one_line(&text.text));
        if let Some(over) = &text.over {
            document[OVER] = value(on_one_line(over));
            // The text itself is what must not be lost.
            if document.to_string().len() as u64 > MOST_BYTES {
                document.remove(OVER);
            }
        }

        let mut folder = DirBuilder::new();
        folder.recursive(true).mode(0o700).create(&self.folder)?;
        let known = fs::metadata(&self.folder)?;
        not_ours(&self.folder, &known, trust::ALL).map_err(NotKept::NotOurs)?;
        let file = self.file_of(&text.script).ok_or(NotKept::NotUtf8)?;
        if let Some(version) = self.later_version(&file) {
            return Err(NotKept::Later(version));
        }
        if fs::symlink_metadata(&file).is_err() && self.files()?.len() >= MOST_TEXTS {
            return Err(NotKept::TooMany);
        }
        let mut beside = tempfile::Builder::new()
            .prefix(".text.")
            .tempfile_in(&self.folder)?;
        beside.write_all(document.to_string().as_bytes())?;
        beside.as_file().sync_all()?;
        beside.persist(file).map_err(|error| error.error)?;
        Ok(())
    }

    /// The text of a script is saved, or thrown away. One that a later Kassets keeps is not that text,
    /// and stays.
    pub fn forget(&self, script: &Path) -> io::Result<()> {
        let Some(file) = self.file_of(script) else {
            return Ok(());
        };
        if self.later_version(&file).is_some() {
            return Ok(());
        }
        match fs::remove_file(file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            removed => removed,
        }
    }

    fn file_of(&self, script: &Path) -> Option<PathBuf> {
        Some(self.folder.join(own_file::named_after(script.to_str()?)))
    }

    /// Neither those that were set aside, nor those being written.
    fn files(&self) -> io::Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.folder)? {
            let file = entry?.path();
            if file.extension() == Some(OsStr::new("toml")) {
                files.push(file);
            }
        }
        Ok(files)
    }

    /// The version of the text of a file, when it is a later one.
    fn later_version(&self, file: &Path) -> Option<i64> {
        match self.read(file) {
            Err(Refusal::Later(version)) => Some(version),
            _ => None,
        }
    }

    /// None when the file is not there any more.
    fn read(&self, file: &Path) -> Result<Option<Text>, Refusal> {
        // What is checked is what was opened. A pipe does not make it wait.
        let opened = OpenOptions::new()
            .read(true)
            .custom_flags(trust::flags(OFlags::NOFOLLOW | OFlags::NONBLOCK))
            .open(file);
        let opened = match opened {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            opened => opened?,
        };
        let known = opened.metadata()?;
        if !known.is_file() {
            return Err(Refusal::Left("it is not a file".into()));
        }
        not_ours(file, &known, trust::GROUP_AND_ALL).map_err(Refusal::Left)?;
        let mut bytes = Vec::new();
        opened.take(MOST_BYTES + 1).read_to_end(&mut bytes)?;
        let text = parse(&bytes)?;
        if self.file_of(&text.script).as_deref() != Some(file) {
            let what = "it has not the name of its script";
            return Err(Refusal::Damaged(what.into()));
        }
        Ok(Some(text))
    }
}

fn parse(bytes: &[u8]) -> Result<Text, Refusal> {
    let damaged = |what: &str| Refusal::Damaged(what.to_owned());
    if bytes.len() as u64 > MOST_BYTES {
        return Err(damaged("it is too large"));
    }
    let text = str::from_utf8(bytes).map_err(|_| damaged("it is not UTF-8"))?;
    let document = toml_text::parse(text).map_err(|refused| match refused {
        // Not the fault of the file.
        Refused::NotRead(why) => Refusal::Left(why.into()),
        _ => damaged(&refused.to_string()),
    })?;
    let script = document.get(SCRIPT).and_then(Item::as_str);
    let is_places = script.is_some_and(|script| is_by_hand(Path::new(script)));
    match document.get(VERSION_KEY).and_then(Item::as_integer) {
        Some(VERSION) => {}
        Some(VERSION_BY_HAND) if is_places => {}
        Some(version) if version > VERSION => return Err(Refusal::Later(version)),
        _ => return Err(damaged("it does not say its version")),
    }
    let said = |key: &str| {
        let said = document.get(key).and_then(Item::as_str);
        said.ok_or_else(|| damaged(&format!("it does not say its `{key}`")))
    };
    // What was typed may be one of the helpers that the model uses. A text of before, typed beside a
    // model in `.luau`, stays as it was: it is written for nobody, and is not lost. The places that a hand
    // gives are a text beside their model too.
    let whole = |key: &str, is_one: fn(&Path) -> bool| {
        let path = Path::new(said(key)?);
        let is_whole =
            path.is_absolute() && !path.components().any(|it| it == Component::ParentDir);
        let is_whole = is_whole && is_one(path);
        let path = is_whole.then(|| path.to_owned());
        path.ok_or_else(|| damaged(&format!("`{key}` is not the whole path of a script")))
    };
    let text = said(TEXT)?;
    if text.len() as u64 > scripts::MOST_BYTES || text.contains('\0') {
        return Err(damaged("`text` is not the text of a script"));
    }
    let over = document.get(OVER).and_then(Item::as_str);
    let over = over.filter(|over| said(BASE).is_ok_and(|base| base == number_of(over)));
    Ok(Text {
        script: whole(SCRIPT, |path| is_luau(path) || is_by_hand(path))?,
        model: whole(MODEL, is_luau)?,
        base: said(BASE)?.to_owned(),
        text: text.into(),
        over: over.map(Into::into),
    })
}

/// Refuses what another user could have written, in words of its own.
fn not_ours(path: &Path, known: &fs::Metadata, shared: u32) -> Result<(), String> {
    trust::is_ours(path, known, shared).map_err(|error| match error {
        TrustError::NotOurs(what) => what,
        error => error.to_string(),
    })
}
