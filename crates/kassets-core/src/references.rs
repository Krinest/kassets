//! The references of a project: a photograph, or a capture from another tool, kept with where a model
//! was looked at from. A file for each in `kassets/references/`, and its picture beside it under the
//! same name: they come and go together. `docs/references.md` says what one holds.
//!
//! All of it asks the disk, and is for the background.

use std::fmt;
use std::fs::{self, Permissions};
use std::io;
use std::path::{Path, PathBuf};

use toml_edit::{Array, InlineTable, Item, Value};

use crate::changes::text::{self, TextError, VERSION_KEY};
use crate::eyes::Sight;
use crate::folder::{FolderError, read_at_most};
use crate::kept::{self, Files, HEAD, TRIES};
use crate::pictures::{self, Photo};
use crate::views::{number, said, utf8, written};
use crate::{Folder, Limits, lfs, project, sizes};

pub use crate::kept::{KeptError, LONGEST_NAME, folded, name_of};

/// From the root of the project.
pub const REFERENCES: &str = "kassets/references";

/// The version written. It is raised when what is known here changes its meaning, and only then.
const VERSION: i64 = 1;

const NAME: &str = "name";
/// The path of its model, from the root of the project.
const MODEL: &str = "model";
/// The name of its picture, which is beside it.
const PICTURE: &str = "picture";
const CAMERA: &str = "camera";
const PLACE: &str = "place";
const OPACITY: &str = "opacity";
const MOVE: &str = "move";
const SCALE: &str = "scale";

const TARGET: &str = "target";
const YAW: &str = "yaw";
const PITCH: &str = "pitch";
const DISTANCE: &str = "distance";
const FIELD_OF_VIEW: &str = "field_of_view";
/// With the camera, for whoever writes another one without knowing it to take it away: it is said of
/// these lengths only.
const MODEL_SCALE: &str = "model_scale";

const BESIDE: &str = "beside";
const OVER: &str = "over";

/// How the name of a picture may end. The first three are those that are written.
const KINDS: [&str; 4] = ["png", "jpg", "webp", "jpeg"];

const NOT_A_SCALE: &str = "model_scale is not a number from 0.000001 to 1000000";

/// Farther than so many times the height of the view, a picture is lost.
const FARTHEST: f32 = 100.0;

/// The references of the project the opened folder is in.
#[derive(Clone, Debug)]
pub struct References {
    project: Folder,
    files: Files,
}

/// A reference as it was read, or written.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    /// The name of its file, without `.toml`: what tells it from the others.
    pub file: String,
    pub name: String,
    /// The whole path of its model, which may not be there.
    pub model: PathBuf,
    /// The name of its picture, in the same folder.
    pub picture: String,
    pub stood: Stood,
    pub placed: Placed,
    bytes: Vec<u8>,
}

/// Where a model was looked at from, and the size it had then. The lengths are in metres, and the project
/// may [correct](crate::sizes) the model otherwise since.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stood {
    pub sight: Sight,
    /// How many times the size of its file the model had. None when nothing says it.
    pub scale: Option<f64>,
}

impl From<Sight> for Stood {
    fn from(sight: Sight) -> Self {
        Self { sight, scale: None }
    }
}

impl Stood {
    pub fn new(sight: Sight, scale: f64) -> Self {
        let scale = Some(scale);
        Self { sight, scale }
    }

    /// The same place around the model when it has so many times the size of its file. As it was written
    /// when nothing says the size it had, and when no camera may be there.
    pub fn at(&self, scale: f64) -> Sight {
        let Some(before) = self.scale.filter(|before| *before != scale) else {
            return self.sight;
        };
        let larger = |length: f32| (f64::from(length) * scale / before) as f32;
        let sight = Sight {
            target: self.sight.target.map(larger),
            distance: larger(self.sight.distance),
            ..self.sight
        };
        sight.check().map_or(self.sight, |()| sight)
    }

    /// Why a number cannot be used.
    pub fn check(&self) -> Result<(), &'static str> {
        self.sight.check()?;
        let scale = self.scale.map_or(Ok(1.0), sizes::factor);
        scale.map(|_| ()).map_err(|_| NOT_A_SCALE)
    }
}

impl Reference {
    /// Its file, from the root of the project.
    pub fn path(&self) -> String {
        format!("{REFERENCES}/{}.toml", self.file)
    }

    /// Its picture, from the root of the project.
    pub fn picture_path(&self) -> String {
        format!("{REFERENCES}/{}", self.picture)
    }
}

/// Where a picture is put with a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Whole, next to it.
    Beside,
    Over,
}

impl Way {
    /// How the files say it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Beside => BESIDE,
            Self::Over => OVER,
        }
    }
}

/// How a picture is put with a view. All but the first is for one that is over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub way: Way,
    /// From 0 to 1.
    pub opacity: f32,
    /// How far its middle is from the one of the view, to the right then down, in shares of the height
    /// of the view.
    pub moved: [f32; 2],
    /// At 1, the picture is as high as the view.
    pub scale: f32,
}

impl Default for Placed {
    fn default() -> Self {
        Self {
            way: Way::Beside,
            opacity: 0.5,
            moved: [0.0; 2],
            scale: 1.0,
        }
    }
}

/// Where a whole picture goes, from the top left corner of the view, in the unit that the view was
/// measured in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub middle: [f64; 2],
    pub size: [f64; 2],
}

impl Placed {
    /// Why a number cannot be used.
    pub fn check(&self) -> Result<(), &'static str> {
        opacity(self.opacity)?;
        moved(self.moved)?;
        scale(self.scale)
    }

    /// Where a picture whose width is `ratio` times its height goes with a view of this size: the one
    /// place where that is decided, for the window and for the command line. Beside, it is as high as
    /// the view, in the middle of the `room` at its right, and smaller when it is too wide for it.
    pub fn area(&self, [width, height]: [f64; 2], room: f64, ratio: f64) -> Area {
        match self.way {
            Way::Beside => {
                let wide = (height * ratio).min(room);
                Area {
                    middle: [width + room / 2.0, height / 2.0],
                    size: [wide, wide / ratio],
                }
            }
            Way::Over => {
                let high = height * f64::from(self.scale);
                let [right, down] = self.moved.map(|it| f64::from(it) * height);
                Area {
                    middle: [width / 2.0 + right, height / 2.0 + down],
                    size: [high * ratio, high],
                }
            }
        }
    }
}

fn opacity(value: f32) -> Result<(), &'static str> {
    let is_one = (0.0..=1.0).contains(&value);
    is_one.then_some(()).ok_or("the opacity goes from 0 to 1")
}

fn moved(value: [f32; 2]) -> Result<(), &'static str> {
    let is_one = value.iter().all(|it| it.abs() <= FARTHEST);
    let why = "a picture is moved to the right and down, by shares of the height of the view, 100 at most";
    is_one.then_some(()).ok_or(why)
}

fn scale(value: f32) -> Result<(), &'static str> {
    let is_one = (0.01..=100.0).contains(&value);
    is_one
        .then_some(())
        .ok_or("the scale goes from 0.01 to 100")
}

/// A picture that was read whole, and may be kept.
#[derive(Clone, Debug)]
pub struct Taken {
    bytes: Vec<u8>,
    photo: Photo,
}

impl Taken {
    /// One from anywhere on the disk. It is only read.
    pub fn of_file(path: &Path, limits: &Limits) -> Result<Self, ReferenceError> {
        let unread = |why| ReferenceError::Picture(path.to_owned(), why);
        // Before it is opened: a pipe would wait for ever.
        let kind = fs::metadata(path).map_err(|why| unread(why.into()))?;
        if !kind.is_file() {
            return Err(unread(FolderError::NotAFile));
        }
        let bytes = read_at_most(path, limits.file).map_err(unread)?;
        let damaged = |why| ReferenceError::Damaged(path.to_owned(), why);
        Self::of_bytes(bytes, limits).map_err(damaged)
    }

    /// The same for one that has no file yet, or else why it is not read.
    pub fn of_bytes(bytes: Vec<u8>, limits: &Limits) -> Result<Self, String> {
        if lfs::is_pointer(&bytes) {
            return Err(lfs::NOT_DOWNLOADED.to_owned());
        }
        let photo = pictures::photo(&bytes, limits.memory)?;
        Ok(Self { bytes, photo })
    }

    pub fn photo(&self) -> &Photo {
        &self.photo
    }

    pub fn into_photo(self) -> Photo {
        self.photo
    }
}

/// What it takes to put back a reference that was deleted.
#[derive(Clone, Debug)]
pub struct Deleted {
    text: kept::Deleted,
    /// Its name and its bytes. None when it was not there.
    picture: Option<(String, Vec<u8>, Option<Permissions>)>,
}

#[derive(Debug, Default)]
pub struct Listed {
    /// By model, by name, then by file.
    pub references: Vec<Reference>,
    /// The files that are not understood, by path, and why.
    pub unread: Vec<(PathBuf, ReferenceError)>,
    /// There are too many files: some were not seen.
    pub cut: bool,
}

/// Why a reference is not read, or not written. What is on the disk is as it was.
#[derive(Debug)]
pub enum ReferenceError {
    /// Another reference of the model has this name, as it writes it. Neither the case nor the accents
    /// tell two of them apart.
    Taken(String),
    /// The model is not one of the project.
    Model(FolderError),
    /// The file of a picture cannot be read.
    Picture(PathBuf, FolderError),
    /// It is no picture that is read.
    Damaged(PathBuf, String),
    /// A number that is given makes no sense.
    Number(&'static str),
    Kept(KeptError),
}

impl fmt::Display for ReferenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Taken(name) => {
                write!(f, "a reference of this model is called `{name}` already")
            }
            Self::Model(error) => write!(f, "the model: {error}"),
            Self::Picture(file, error) => write!(f, "the picture {}: {error}", file.display()),
            Self::Damaged(file, why) => write!(f, "the picture {}: {why}", file.display()),
            Self::Number(what) => f.write_str(what),
            Self::Kept(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ReferenceError {}

impl From<KeptError> for ReferenceError {
    fn from(error: KeptError) -> Self {
        Self::Kept(error)
    }
}

impl From<TextError> for ReferenceError {
    fn from(error: TextError) -> Self {
        Self::Kept(error.into())
    }
}

impl From<io::Error> for ReferenceError {
    fn from(error: io::Error) -> Self {
        Self::Kept(error.into())
    }
}

impl References {
    /// Those of the project the opened folder is in: see [`project::root_of`]. Nothing is written.
    pub fn of(opened: &Folder) -> Result<Self, ReferenceError> {
        let project = project::open(opened)?;
        Ok(Self {
            files: Files::new(project.root(), REFERENCES, "reference"),
            project,
        })
    }

    /// The root of the project.
    pub fn root(&self) -> &Path {
        self.project.root()
    }

    /// All those of the project. No picture is opened.
    pub fn list(&self) -> Result<Listed, ReferenceError> {
        let (paths, cut) = self.files.paths()?;
        let mut listed = Listed {
            cut,
            ..Listed::default()
        };
        for path in paths {
            let read = kept::file_at(&path)
                .and_then(|file| Ok(understood(self.root(), file, kept::head_of(&path)?)?));
            match read {
                Ok(reference) => listed.references.push(reference),
                // Removed meanwhile.
                Err(KeptError::NotThere) => {}
                Err(why) => listed.unread.push((path, why.into())),
            }
        }
        listed.unread.sort_by(|(a, _), (b, _)| a.cmp(b));
        listed.references.sort_by(|a, b| {
            let [a, b] = [a, b].map(|it| (&it.model, &it.name, &it.file));
            a.cmp(&b)
        });
        Ok(listed)
    }

    /// The same for one model, by its real path. The files that are not understood are all there: each
    /// may be one of it.
    pub fn of_model(&self, model: &Path) -> Result<Listed, ReferenceError> {
        let mut listed = self.list()?;
        listed.references.retain(|it| {
            it.model == model || self.project.locate(&it.model).ok().as_deref() == Some(model)
        });
        Ok(listed)
    }

    /// The real path of the model of a reference, or the one that its file says when it is not there.
    pub fn model_of(&self, reference: &Reference) -> PathBuf {
        let real = self.project.locate(&reference.model);
        real.unwrap_or_else(|_| reference.model.clone())
    }

    /// Whether the model of a reference is there.
    pub fn is_there(&self, reference: &Reference) -> bool {
        self.project.locate(&reference.model).is_ok()
    }

    /// Whether its picture is.
    pub fn has_picture(&self, reference: &Reference) -> bool {
        let path = self.root().join(reference.picture_path());
        fs::symlink_metadata(path).is_ok_and(|it| it.is_file())
    }

    /// One of them, by the name of its file without `.toml`.
    pub fn open(&self, file: &str) -> Result<Reference, ReferenceError> {
        Ok(understood(self.root(), file, self.files.bytes_of(file)?)?)
    }

    /// The picture of a reference, read whole.
    pub fn photo(&self, reference: &Reference, limits: &Limits) -> Result<Photo, ReferenceError> {
        Ok(self.taken(reference, limits)?.into_photo())
    }

    /// The same with its bytes, to be kept again.
    pub fn taken(&self, reference: &Reference, limits: &Limits) -> Result<Taken, ReferenceError> {
        let path = self.root().join(reference.picture_path());
        let bytes = self.picture(reference, limits)?;
        let bytes =
            bytes.ok_or_else(|| ReferenceError::Picture(path.clone(), FolderError::NotFound))?;
        let taken = Taken::of_bytes(bytes, limits);
        taken.map_err(|why| ReferenceError::Damaged(path, why))
    }

    /// Keeps a picture for a model of the project, under a name that no other reference of the model
    /// has, in two new files.
    pub fn add(
        &self,
        model: &Path,
        name: &str,
        picture: &Taken,
        stood: impl Into<Stood>,
        placed: Placed,
    ) -> Result<Reference, ReferenceError> {
        let name = name_of(name).ok_or(KeptError::NotAName)?;
        let stood = stood.into();
        stood.check().map_err(ReferenceError::Number)?;
        placed.check().map_err(ReferenceError::Number)?;
        let model = self.project.locate(model).map_err(ReferenceError::Model)?;
        self.is_free(&model, &name, None)?;
        let written = kept::path_in(self.root(), &model).ok_or(KeptError::NotUtf8)?;
        self.or_no_folder(|| {
            for _ in 0..TRIES {
                let file = self.files.free(&name)?;
                let beside = format!("{file}.{}", picture.photo.kind);
                let text = text_of(&name, &written, &beside, &stood, &placed);
                // Before it is there: what would not be read again is not written.
                let reference = understood(self.root(), &file, text.into_bytes())?;
                if self.place(&reference, &picture.bytes)? {
                    return Ok(reference);
                }
            }
            Err(io::Error::from(io::ErrorKind::AlreadyExists).into())
        })
    }

    /// Keeps another camera, or another place, in a reference. Only what changes is written, and its
    /// picture is not touched.
    pub fn keep_over(
        &self,
        reference: &Reference,
        stood: impl Into<Stood>,
        placed: Placed,
    ) -> Result<Reference, ReferenceError> {
        let stood = stood.into();
        stood.check().map_err(ReferenceError::Number)?;
        placed.check().map_err(ReferenceError::Number)?;
        self.files.is_as_read(&reference.file, &reference.bytes)?;
        // As the file says them, whatever was done to the reference since.
        let read = understood(self.root(), &reference.file, reference.bytes.clone())?;
        let before = values_of(&read.stood, &read.placed);
        let after = values_of(&stood, &placed).into_iter().zip(before);
        let changed = after.filter(|((_, now), (_, before))| now.to_string() != before.to_string());
        let changed: Vec<(&str, Value)> = changed.map(|(now, _)| now).collect();
        let text = match &changed[..] {
            [] => utf8(&reference.bytes)?.to_owned(),
            changed => text::with_values(utf8(&reference.bytes)?, changed)?,
        };
        let new = understood(self.root(), &reference.file, text.into_bytes())?;
        let (read, written) = (&reference.bytes, &new.bytes);
        self.files.replace(&reference.file, read, written, || {})?;
        Ok(new)
    }

    /// The folders that keeping a first reference makes.
    pub fn not_there(&self) -> Vec<PathBuf> {
        kept::not_there(self.root(), &[REFERENCES])
    }

    /// Takes back what was written last: the file is again what it was before, to the byte. One that
    /// is new is removed with its picture, and with the folders that were `made` for it. What something
    /// else has changed since is left.
    pub fn take_back(
        &self,
        now: &Reference,
        before: Option<&Reference>,
        made: &[PathBuf],
        limits: &Limits,
    ) -> Result<(), ReferenceError> {
        match before {
            Some(before) => {
                self.files.is_as_read(&now.file, &now.bytes)?;
                (self.files).replace(&now.file, &now.bytes, &before.bytes, || {})?;
            }
            None => {
                self.delete(now, limits)?;
                kept::remove_empty(made);
            }
        }
        Ok(())
    }

    /// Changes one line of the file. Neither it nor its picture has another name.
    pub fn rename(&self, reference: &Reference, name: &str) -> Result<Reference, ReferenceError> {
        self.files.is_as_read(&reference.file, &reference.bytes)?;
        let name = name_of(name).ok_or(KeptError::NotAName)?;
        self.is_free(&reference.model, &name, Some(&reference.file))?;
        let own = [(NAME, text::on_one_line(&name))];
        let text = text::with_values(utf8(&reference.bytes)?, &own)?;
        let new = understood(self.root(), &reference.file, text.into_bytes())?;
        let (read, written) = (&reference.bytes, &new.bytes);
        self.files.replace(&reference.file, read, written, || {})?;
        Ok(new)
    }

    /// Removes the file and its picture, or none of them.
    pub fn delete(
        &self,
        reference: &Reference,
        limits: &Limits,
    ) -> Result<Deleted, ReferenceError> {
        let path = self.root().join(reference.picture_path());
        let rights = project::rights_of(&path)?;
        let bytes = self.picture(reference, limits)?;
        let text = self.files.delete(&reference.file, &reference.bytes)?;
        if bytes.is_some()
            && let Err(why) = fs::remove_file(path)
        {
            self.files.put_back(&text)?;
            return Err(why.into());
        }
        let picture = bytes.map(|bytes| (reference.picture.clone(), bytes, rights));
        Ok(Deleted { text, picture })
    }

    /// The same two files again, to the byte. Those that took their places meanwhile are left, and so
    /// is a reference that took the name.
    pub fn put_back(&self, deleted: &Deleted) -> Result<Reference, ReferenceError> {
        let text = &deleted.text;
        let reference = understood(self.root(), &text.file, text.bytes.clone())?;
        self.is_free(&reference.model, &reference.name, Some(&text.file))?;
        self.or_no_folder(|| {
            let folder = kept::make_folder(self.root(), REFERENCES)?;
            let mut written = None;
            if let Some((name, bytes, rights)) = &deleted.picture {
                let path = folder.join(name);
                if kept::place(&path, bytes, rights.clone())? {
                    written = Some(path);
                } else if !is_as(&path, bytes) {
                    return Err(KeptError::Changed.into());
                }
            }
            if let Err(why) = self.files.put_back(text) {
                if let Some(path) = written {
                    let _ = fs::remove_file(path);
                }
                return Err(why.into());
            }
            Ok(reference)
        })
    }

    /// Writes the two files, the picture first: a reference that is there has one. False when something
    /// has the name of one of them, and nothing is then written.
    fn place(&self, reference: &Reference, picture: &[u8]) -> Result<bool, KeptError> {
        kept::make_folder(self.root(), REFERENCES)?;
        let path = self.root().join(reference.picture_path());
        if !kept::place(&path, picture, None)? {
            return Ok(false);
        }
        let file = self.files.path_of(&reference.file)?;
        let placed = kept::place(&file, &reference.bytes, None);
        if !matches!(placed, Ok(true)) {
            let _ = fs::remove_file(path);
        }
        placed
    }

    /// The bytes of the picture of a reference. None when it is not there.
    fn picture(
        &self,
        reference: &Reference,
        limits: &Limits,
    ) -> Result<Option<Vec<u8>>, ReferenceError> {
        let Some(folder) = self.files.folder()? else {
            return Ok(None);
        };
        let path = folder.join(&reference.picture);
        let kind = match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            kind => kind?,
        };
        if kind.is_symlink() {
            return Err(KeptError::Link(path).into());
        }
        let read = match kind.is_file() {
            true => read_at_most(&path, limits.file),
            false => Err(FolderError::NotAFile),
        };
        Ok(Some(
            read.map_err(|why| ReferenceError::Picture(path, why))?,
        ))
    }

    /// Whether no reference of a model has this name, but for the one of the file `but`.
    fn is_free(&self, model: &Path, name: &str, but: Option<&str>) -> Result<(), ReferenceError> {
        let real = self.project.locate(model);
        let real = real.unwrap_or_else(|_| model.to_owned());
        let name = folded(name);
        let mut others = self.of_model(&real)?.references.into_iter();
        let other = others.find(|it| Some(&*it.file) != but && folded(&it.name) == name);
        other.map_or(Ok(()), |it| Err(ReferenceError::Taken(it.name)))
    }

    /// Takes back the folders made by some work that ends with an error.
    fn or_no_folder<T>(
        &self,
        work: impl FnOnce() -> Result<T, ReferenceError>,
    ) -> Result<T, ReferenceError> {
        kept::or_no_folder(self.root(), &[REFERENCES], work)
    }
}

/// Whether a file is one of a reference, judged on its path alone: its picture is no texture.
pub(crate) fn is_kept(file: &Path) -> bool {
    file.parent()
        .is_some_and(|folder| folder.ends_with(REFERENCES))
}

/// Whether a file has these bytes. No link is followed.
fn is_as(path: &Path, bytes: &[u8]) -> bool {
    let is_file = fs::symlink_metadata(path).is_ok_and(|it| it.is_file());
    is_file && read_at_most(path, bytes.len() as u64).is_ok_and(|it| it == bytes)
}

/// Where the model is looked at from, and where the picture is, as they are written.
fn values_of(stood: &Stood, placed: &Placed) -> [(&'static str, Value); 5] {
    let list = |values: &[f32]| Value::from(values.iter().copied().map(written).collect::<Array>());
    let mut camera = InlineTable::new();
    let sight = &stood.sight;
    camera.insert(TARGET, list(&sight.target));
    for (key, value) in [
        (YAW, sight.yaw),
        (PITCH, sight.pitch),
        (DISTANCE, sight.distance),
        (FIELD_OF_VIEW, sight.field_of_view),
    ] {
        camera.insert(key, written(value));
    }
    if let Some(scale) = stood.scale {
        // With no point when it is whole, as a hand writes it.
        let short = scale.to_string().parse();
        camera.insert(MODEL_SCALE, short.unwrap_or_else(|_| scale.into()));
    }
    [
        (CAMERA, camera.into()),
        (PLACE, placed.way.key().into()),
        (OPACITY, written(placed.opacity)),
        (MOVE, list(&placed.moved)),
        (SCALE, written(placed.scale)),
    ]
}

fn text_of(name: &str, model: &str, picture: &str, stood: &Stood, placed: &Placed) -> String {
    let names = [(NAME, name), (MODEL, model), (PICTURE, picture)];
    let names = names.map(|(key, name)| (key, text::on_one_line(name)));
    let mut text = format!("{VERSION_KEY} = {VERSION}\n");
    for (key, value) in names.into_iter().chain(values_of(stood, placed)) {
        text.push_str(&format!("{key} = {}\n", value.to_string().trim()));
    }
    text
}

/// A reference as the file of this name says it, in the project of this root. The disk is not asked.
pub fn understood(root: &Path, file: &str, bytes: Vec<u8>) -> Result<Reference, TextError> {
    // Read to be listed, one that is cut is as large as that.
    if bytes.len() as u64 >= HEAD {
        return Err(TextError::TooLarge);
    }
    let text = utf8(&bytes)?;
    let document = text::parsed(text)?;
    text::check_version(document.get(VERSION_KEY), VERSION)?;
    let name = said(text, &document, NAME, |item| {
        let name = item.as_str().and_then(name_of);
        name.ok_or("it is not a name on one line")
    })?;
    let model = said(text, &document, MODEL, |item| {
        let model = item.as_str().and_then(kept::inside);
        model.ok_or("it is not a path from the project")
    })?;
    let picture = said(text, &document, PICTURE, |item| {
        let picture = item.as_str().filter(|it| is_beside(it, file));
        let picture = picture.map(str::to_owned);
        picture.ok_or("it is not the picture beside, which has the name of this file and ends with .png, .jpg, .jpeg or .webp")
    })?;
    let stood = said(text, &document, CAMERA, |item| {
        let why = "it does not have target (3 numbers), yaw, pitch, distance and field_of_view";
        let sight = camera(item).ok_or(why)?;
        let scale = item.as_table_like().and_then(|it| it.get(MODEL_SCALE));
        let scale = scale.map(|it| exact(it).ok_or(NOT_A_SCALE)).transpose()?;
        let stood = Stood { sight, scale };
        stood.check().map(|()| stood)
    })?;
    let way = said(text, &document, PLACE, |item| match item.as_str() {
        Some(BESIDE) => Ok(Way::Beside),
        Some(OVER) => Ok(Way::Over),
        _ => Err("it is neither beside nor over"),
    })?;
    let one = |key: &str, check: fn(f32) -> Result<(), &'static str>| {
        said(text, &document, key, |item| {
            let value = number(item).ok_or("it is not a number")?;
            check(value).map(|()| value)
        })
    };
    let placed = Placed {
        way,
        opacity: one(OPACITY, opacity)?,
        moved: said(text, &document, MOVE, |item| {
            let value = numbers(item).ok_or("it is not two numbers")?;
            moved(value).map(|()| value)
        })?,
        scale: one(SCALE, scale)?,
    };
    Ok(Reference {
        file: file.to_owned(),
        name,
        model: root.join(model),
        picture,
        stood,
        placed,
        bytes,
    })
}

/// Whether a picture has the name of a file but for its end: it then leads nowhere else.
fn is_beside(picture: &str, file: &str) -> bool {
    let end = picture.strip_prefix(file);
    let end = end.and_then(|end| end.strip_prefix('.'));
    end.is_some_and(|end| KINDS.contains(&end))
}

fn camera(item: &Item) -> Option<Sight> {
    let table = item.as_table_like()?;
    let of = |key: &str| number(table.get(key)?);
    Some(Sight {
        target: numbers(table.get(TARGET)?)?,
        yaw: of(YAW)?,
        pitch: of(PITCH)?,
        distance: of(DISTANCE)?,
        field_of_view: of(FIELD_OF_VIEW)?,
    })
}

/// A number to the last bit, with a point or without.
fn exact(item: &Item) -> Option<f64> {
    let whole = || Some(item.as_integer()? as f64);
    item.as_float().or_else(whole)
}

fn numbers<const COUNT: usize>(item: &Item) -> Option<[f32; COUNT]> {
    let values = item.as_array()?.iter();
    let values = values.map(|value| number(&Item::Value(value.clone())));
    let values: Vec<f32> = values.take(COUNT + 1).collect::<Option<_>>()?;
    values.try_into().ok()
}
