//! The views of a project: a file for each, in `kassets/views/`. `docs/views.md` says what one
//! holds. A view is the eyes of someone and the side they look from, for any model.
//!
//! All of it asks the disk, and is for the background.

use std::path::{Path, PathBuf};
use std::{fmt, str};

use toml_edit::{Document, Item, Value};

use crate::changes::text::{self, TextError, VERSION_KEY};
use crate::eyes::{self, EyeLevel};
use crate::kept::{self, Files, HEAD};
use crate::{Folder, categories, project};

pub use crate::kept::{Deleted, KeptError, LONGEST_NAME, name_of};

/// From the root of the project.
pub const VIEWS: &str = "kassets/views";

/// The version written. It is raised when what is known here changes its meaning, and only then.
const VERSION: i64 = 1;

const NAME: &str = "name";
const HEIGHT: &str = "height";
const DISTANCE: &str = "distance";
const FIELD_OF_VIEW: &str = "fov";
const DIRECTION: &str = "direction";
/// The light, when it is not the usual one. What it says that is not known is the usual one too: a
/// light is no reason to lose the view.
const LIGHT: &str = "light";
const INSIDE: &str = "inside";
const USUAL: &str = "usual";

/// What the command line calls a view without any being kept. They win, so no view is given one.
pub const TAKEN: [&str; 7] = [
    "three-quarters",
    "front",
    "back",
    "left",
    "right",
    "top",
    "eye-level",
];

/// The one of [`TAKEN`] that a name is, whatever its case, its accents and what separates its words.
pub fn taken(name: &str) -> Option<&'static str> {
    let key = categories::key(name)?;
    let mut taken = TAKEN.into_iter();
    taken.find(|it| categories::key(it).as_ref() == Some(&key))
}

/// The views of the project the opened folder is in.
#[derive(Clone, Debug)]
pub struct Views {
    root: PathBuf,
    files: Files,
}

/// A view as it was read, or written.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The name of its file, without `.toml`: what tells it from the others.
    pub file: String,
    pub name: String,
    pub eyes: EyeLevel,
    /// Where the eyes are around the model, in degrees: 0 in front of it, 90 on the side of its +X.
    pub direction: f32,
    /// It is drawn in the light of the inside.
    pub is_inside: bool,
    bytes: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct Listed {
    /// By name, then by file.
    pub views: Vec<View>,
    /// The files that are not understood, by path, and why.
    pub unread: Vec<(PathBuf, ViewError)>,
    /// There are too many files: some were not seen.
    pub cut: bool,
}

/// Why a view is not read, or not written. What is on the disk is as it was.
#[derive(Debug)]
pub enum ViewError {
    /// It is one of [`TAKEN`].
    Taken(&'static str),
    /// A number that is given makes no sense.
    Number(&'static str),
    Kept(KeptError),
}

impl fmt::Display for ViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Taken(name) => write!(f, "`{name}` is there without any view: take another name"),
            Self::Number(what) => f.write_str(what),
            Self::Kept(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ViewError {}

impl From<KeptError> for ViewError {
    fn from(error: KeptError) -> Self {
        Self::Kept(error)
    }
}

impl From<TextError> for ViewError {
    fn from(error: TextError) -> Self {
        Self::Kept(error.into())
    }
}

impl Views {
    /// Those of the project the opened folder is in: see [`project::root_of`]. Nothing is written.
    pub fn of(opened: &Folder) -> Self {
        let root = project::root_of(opened);
        Self {
            root: root.to_owned(),
            files: Files::new(root, VIEWS, "view"),
        }
    }

    /// The root of the project.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// All those of the project.
    pub fn list(&self) -> Result<Listed, ViewError> {
        let (paths, cut) = self.files.paths()?;
        let mut listed = Listed {
            cut,
            ..Listed::default()
        };
        for path in paths {
            let read =
                kept::file_at(&path).and_then(|file| Ok(understood(file, kept::head_of(&path)?)?));
            match read {
                Ok(view) => listed.views.push(view),
                // Removed meanwhile.
                Err(KeptError::NotThere) => {}
                Err(why) => listed.unread.push((path, why.into())),
            }
        }
        listed.unread.sort_by(|(a, _), (b, _)| a.cmp(b));
        let key = |view: &View| (view.name.clone(), view.file.clone());
        listed.views.sort_by_cached_key(key);
        Ok(listed)
    }

    /// One of them, by the name of its file without `.toml`.
    pub fn open(&self, file: &str) -> Result<View, ViewError> {
        Ok(understood(file, self.files.bytes_of(file)?)?)
    }

    /// Where the file of a view is.
    pub fn path_of(&self, view: &View) -> Result<PathBuf, ViewError> {
        Ok(self.files.path_of(&view.file)?)
    }

    /// Keeps a view under a name, in a new file. Another one may have the same name: whoever asks
    /// for it says so.
    pub fn keep(
        &self,
        name: &str,
        eyes: EyeLevel,
        direction: f32,
        is_inside: bool,
    ) -> Result<View, ViewError> {
        let name = free_name(name)?;
        check(&eyes, direction).map_err(ViewError::Number)?;
        let mut text = format!("{VERSION_KEY} = {VERSION}\n");
        let numbers = numbers(&eyes, direction).map(|(key, value)| (key, written(value)));
        let light = is_inside.then(|| (LIGHT, INSIDE.into()));
        for (key, value) in [(NAME, text::on_one_line(&name))]
            .into_iter()
            .chain(numbers)
            .chain(light)
        {
            text.push_str(&format!("{key} = {}\n", value.to_string().trim()));
        }
        // Before it is there: what would not be read again is not written.
        let mut view = understood("", text.into_bytes())?;
        view.file =
            kept::or_no_folder(&self.root, &[VIEWS], || self.files.add(&name, &view.bytes))?;
        Ok(view)
    }

    /// Keeps other numbers, or another light, in a view. Only what changes is written.
    pub fn keep_over(
        &self,
        view: &View,
        eyes: EyeLevel,
        direction: f32,
        is_inside: bool,
    ) -> Result<View, ViewError> {
        check(&eyes, direction).map_err(ViewError::Number)?;
        // As the file says them, whatever was done to the view since.
        let read = understood(&view.file, view.bytes.clone())?;
        let before = numbers(&read.eyes, read.direction);
        let after = numbers(&eyes, direction).into_iter().zip(before);
        let changed = after.filter(|(after, before)| after != before);
        let mut changed: Vec<_> = changed
            .map(|((key, value), _)| (key, written(value)))
            .collect();
        if is_inside != read.is_inside {
            if changed.is_empty() {
                // The line of the light may not be there: it goes before one that is.
                changed.push((HEIGHT, as_written(utf8(&view.bytes)?, HEIGHT)?));
            }
            let light = if is_inside { INSIDE } else { USUAL };
            changed.push((LIGHT, light.into()));
        }
        self.write(view, &changed)
    }

    /// Changes one line of the file, which keeps its own name.
    pub fn rename(&self, view: &View, name: &str) -> Result<View, ViewError> {
        let name = free_name(name)?;
        self.write(view, &[(NAME, text::on_one_line(&name))])
    }

    pub fn delete(&self, view: &View) -> Result<Deleted, ViewError> {
        Ok(self.files.delete(&view.file, &view.bytes)?)
    }

    /// The same file again, to the byte. One that took its place meanwhile is left.
    pub fn put_back(&self, deleted: &Deleted) -> Result<View, ViewError> {
        let view = understood(&deleted.file, deleted.bytes.clone())?;
        self.files.put_back(deleted)?;
        Ok(view)
    }

    /// The folders that keeping a first view makes.
    pub fn not_there(&self) -> Vec<PathBuf> {
        kept::not_there(&self.root, &[VIEWS])
    }

    /// Takes back what was written last, a name or numbers: the file is again what it was before, to
    /// the byte. One that is new is removed, with the folders that were `made` for it. What something
    /// else has changed since is left.
    pub fn take_back(
        &self,
        now: &View,
        before: Option<&View>,
        made: &[PathBuf],
    ) -> Result<(), ViewError> {
        match before {
            Some(before) => {
                self.files.is_as_read(&now.file, &now.bytes)?;
                (self.files).replace(&now.file, &now.bytes, &before.bytes, || {})?;
            }
            None => {
                self.files.delete(&now.file, &now.bytes)?;
                kept::remove_empty(made);
            }
        }
        Ok(())
    }

    /// Writes other values under some keys of a view that is still as it was read. No other byte
    /// changes.
    fn write(&self, view: &View, own: &[(&str, Value)]) -> Result<View, ViewError> {
        self.files.is_as_read(&view.file, &view.bytes)?;
        let text = match own {
            [] => utf8(&view.bytes)?.to_owned(),
            own => text::with_values(utf8(&view.bytes)?, own)?,
        };
        let new = understood(&view.file, text.into_bytes())?;
        self.files
            .replace(&view.file, &view.bytes, &new.bytes, || {})?;
        Ok(new)
    }
}

/// Why the numbers of a view cannot be used.
pub fn check(eyes: &EyeLevel, direction: f32) -> Result<(), &'static str> {
    let mut numbers = numbers(eyes, direction).into_iter();
    numbers.try_for_each(|(key, value)| check_one(key, value))
}

fn check_one(key: &str, value: f32) -> Result<(), &'static str> {
    match key {
        HEIGHT => eyes::height(value),
        DISTANCE => eyes::distance(value),
        FIELD_OF_VIEW => eyes::field_of_view(value),
        _ => eyes::yaw(value),
    }
}

/// In the order they are written.
fn numbers(eyes: &EyeLevel, direction: f32) -> [(&'static str, f32); 4] {
    [
        (HEIGHT, eyes.height),
        (DISTANCE, eyes.distance),
        (FIELD_OF_VIEW, eyes.field_of_view),
        (DIRECTION, direction),
    ]
}

/// With the digits it takes to read the same number again, and no more: `1.6`, `45`.
pub(crate) fn written(value: f32) -> Value {
    let short = value.to_string().parse();
    short.unwrap_or_else(|_| f64::from(value).into())
}

/// A name that a view may be given.
fn free_name(name: &str) -> Result<String, ViewError> {
    let name = name_of(name).ok_or(KeptError::NotAName)?;
    match taken(&name) {
        Some(taken) => Err(ViewError::Taken(taken)),
        None => Ok(name),
    }
}

pub(crate) fn utf8(bytes: &[u8]) -> Result<&str, TextError> {
    str::from_utf8(bytes).map_err(|_| TextError::NotUnderstood("it is not UTF-8".to_owned()))
}

fn understood(file: &str, bytes: Vec<u8>) -> Result<View, TextError> {
    // Read to be listed, one that is cut is as large as that.
    if bytes.len() as u64 >= HEAD {
        return Err(TextError::TooLarge);
    }
    let (name, eyes, direction, is_inside) = read(utf8(&bytes)?)?;
    Ok(View {
        file: file.to_owned(),
        name,
        eyes,
        direction,
        is_inside,
        bytes,
    })
}

/// The value of a key that is there, with the digits it has.
fn as_written(text: &str, key: &str) -> Result<Value, TextError> {
    let document = text::parsed(text)?;
    let place = document.get(key).and_then(Item::span);
    let value = place.and_then(|place| text.get(place)?.parse().ok());
    value.ok_or_else(|| text::wrong_at(text, None, &format!("`{key}` is not there")))
}

/// The name, the eyes, the direction that a text says, and whether it is in the light of the inside.
fn read(text: &str) -> Result<(String, EyeLevel, f32, bool), TextError> {
    let document = text::parsed(text)?;
    text::check_version(document.get(VERSION_KEY), VERSION)?;
    let name = said(text, &document, NAME, |item| {
        let name = item.as_str().and_then(name_of);
        name.ok_or("it is not a name on one line")
    })?;
    let of_key = |key: &str| {
        said(text, &document, key, |item| {
            let value = number(item).ok_or("it is not a number")?;
            check_one(key, value).map(|()| value)
        })
    };
    let eyes = EyeLevel {
        height: of_key(HEIGHT)?,
        distance: of_key(DISTANCE)?,
        field_of_view: of_key(FIELD_OF_VIEW)?,
    };
    let is_inside = document.get(LIGHT).and_then(Item::as_str) == Some(INSIDE);
    Ok((name, eyes, of_key(DIRECTION)?, is_inside))
}

/// With a point or without.
pub(crate) fn number(item: &Item) -> Option<f32> {
    let whole = || Some(item.as_integer()? as f64);
    Some(item.as_float().or_else(whole)? as f32)
}

/// What `read` makes of the value of a key. All of them have to be there: what is not said would
/// change with what Kassets takes by default.
pub(crate) fn said<T>(
    text: &str,
    document: &Document<&str>,
    key: &str,
    read: impl FnOnce(&Item) -> Result<T, &'static str>,
) -> Result<T, TextError> {
    let item = document.get(key);
    let item = item.ok_or_else(|| text::wrong_at(text, None, &format!("`{key}` is not there")))?;
    read(item).map_err(|why| text::wrong_at(text, item.span(), &format!("`{key}`: {why}")))
}
