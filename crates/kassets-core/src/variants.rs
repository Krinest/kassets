//! The variants of a project: a file for each, in `kassets/variants/`. `docs/variants.md` says what
//! one holds. They belong to the user, who may version them and write in them: nothing is written
//! over that was not read first, and one that is not understood is said and left.
//!
//! All of it asks the disk, and is for the background.

mod copies;
mod given;
mod moved;

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File, Permissions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read as _};
use std::path::{Component, Path, PathBuf};

use deunicode::deunicode;
use toml_edit::{DocumentMut, Item, Value};
use unicode_normalization::UnicodeNormalization;

use crate::changes::Changes;
use crate::changes::text::{self, TextError, Unknown, VERSION, VERSION_KEY, Wrong};
use crate::folder::FolderError;
use crate::{Folder, content, project, trials};

pub use copies::TEXTURES;
pub(crate) use copies::is_copy;
pub use given::{GiveError, Given, Holder, Losses};
pub use moved::Found;

/// Where all that Kassets keeps in a project is, but `kassets.toml`.
const FOLDER: &str = "kassets";
/// From the root of the project.
pub const VARIANTS: &str = "kassets/variants";
const EXTENSION: &str = "toml";

/// Its name, as somebody gave it.
const NAME: &str = "name";
/// The path of its model, from the root of the project.
const MODEL: &str = "model";
/// The number of the content of its model, when it was kept.
const CONTENT: &str = "content";
/// The bytes of the file of its model then. It tells without reading them the models that are not
/// this one.
const SIZE: &str = "size";
const OWN: [&str; 4] = [NAME, MODEL, CONTENT, SIZE];

/// The characters of a name.
pub const LONGEST_NAME: usize = 120;
/// The letters of a name that are in the one of its file.
const LONGEST_SLUG: usize = 40;

/// Those drawn at random for the name of a file: none is taken for another.
const DRAWN: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyz";

/// How many names of files are tried before giving up: something is wrong with the disk.
const TRIES: usize = 100;

/// How many entries of the folder are looked at.
const MOST_ENTRIES: usize = 100_000;

/// What is read of a file to list it: the name and the model are in the first lines.
const HEAD: u64 = 64 << 10;

/// The variants of the project the opened folder is in.
#[derive(Clone, Debug)]
pub struct Variants {
    project: Folder,
    /// The root of the project, and the opened folder.
    root: String,
    opened: String,
}

/// A variant as it was read, or written. Changed by hand, it is not the one of the file.
#[derive(Clone, Debug)]
pub struct Variant {
    /// The name of its file, without `.toml`: what tells it from the others.
    pub file: String,
    pub name: String,
    /// The whole path of its model, which may not be there.
    pub model: PathBuf,
    /// The number of the content of the model, when the variant was kept.
    pub content: Option<String>,
    /// The bytes of its file then.
    pub size: Option<u64>,
    /// The pictures go from the opened folder.
    pub changes: Changes,
    /// What is left out of the changes, and of the file once they are kept over.
    pub wrong: Vec<Wrong>,
    /// Of its changes, as the file says them.
    pub(crate) number: String,
    unknown: Unknown,
    bytes: Vec<u8>,
}

/// The variants of a project, without their changes.
#[derive(Debug, Default)]
pub struct Listed {
    /// By model, then by name.
    pub variants: Vec<Summary>,
    /// The files that are not understood, by path, and why.
    pub unread: Vec<(PathBuf, VariantError)>,
    /// There are too many files: some were not seen.
    pub cut: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    /// What [`Variants::open`] takes.
    pub file: String,
    pub name: String,
    /// The whole path of its model.
    pub model: PathBuf,
    pub content: Option<String>,
    pub size: Option<u64>,
    /// Whether the model is at this path.
    pub is_there: bool,
    /// Another variant of this model has the same name: they came from two branches.
    pub has_twin: bool,
}

/// What it takes to put back a variant that was deleted.
#[derive(Clone, Debug)]
pub struct Deleted {
    file: String,
    bytes: Vec<u8>,
    rights: Option<Permissions>,
}

/// Why a variant is not read, or not written. What is on the disk is as it was.
#[derive(Debug)]
pub enum VariantError {
    /// It is not one to [`LONGEST_NAME`] characters on one line.
    NotAName,
    /// The model is not one of the project.
    Model(FolderError),
    /// A path that has to be written is not UTF-8.
    NotUtf8,
    /// A picture of a texture from elsewhere cannot be copied.
    Texture(PathBuf, FolderError),
    /// The text is not understood, too large, or of a later version.
    Text(TextError),
    /// The variant has no file any more.
    NotThere,
    /// The file is not the one that was read: something else has written it.
    Changed,
    /// This is a link. None is followed under `kassets/`: it could lead to anything.
    Link(PathBuf),
    /// What the disk refuses.
    Io(io::Error),
}

impl fmt::Display for VariantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAName => write!(f, "a name is 1 to {LONGEST_NAME} characters on one line"),
            Self::Model(error) => write!(f, "the model: {error}"),
            Self::NotUtf8 => f.write_str("a path is not UTF-8"),
            Self::Texture(file, error) => write!(f, "the texture {}: {error}", file.display()),
            Self::Text(error) => error.fmt(f),
            Self::NotThere => f.write_str("the variant is not there any more"),
            Self::Changed => f.write_str("the variant was changed by something else"),
            Self::Link(path) => write!(f, "{} is a link, and none is followed", path.display()),
            Self::Io(error) => write!(f, "the disk refuses: {error}"),
        }
    }
}

impl std::error::Error for VariantError {}

impl From<io::Error> for VariantError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<TextError> for VariantError {
    fn from(error: TextError) -> Self {
        Self::Text(error)
    }
}

/// What a variant says of itself, once it is understood.
struct Heading {
    name: String,
    model: PathBuf,
    content: Option<String>,
    size: Option<u64>,
}

/// The number of the content of a model, and the bytes of its file.
type Content = (Option<String>, Option<u64>);

impl Variants {
    /// Those of the project the opened folder is in: see [`project::root_of`]. Nothing is written.
    pub fn of(opened: &Folder) -> Result<Self, VariantError> {
        let project = Folder::open(project::root_of(opened))?;
        let whole = |folder: &Folder| folder.root().to_str().map(str::to_owned);
        Ok(Self {
            root: whole(&project).ok_or(VariantError::NotUtf8)?,
            opened: whole(opened).ok_or(VariantError::NotUtf8)?,
            project,
        })
    }

    /// The root of the project.
    pub fn root(&self) -> &Path {
        self.project.root()
    }

    /// All those of the project. No model is read, and only the first lines of each file are.
    pub fn list(&self) -> Result<Listed, VariantError> {
        let mut listed = Listed::default();
        let Some(folder) = self.folder(VARIANTS)? else {
            return Ok(listed);
        };
        for (seen, entry) in fs::read_dir(folder)?.enumerate() {
            if seen == MOST_ENTRIES {
                listed.cut = true;
                break;
            }
            let path = entry?.path();
            // Neither what other tools leave there, nor those being written.
            let is_hidden = path.file_name().is_some_and(crate::folder::is_hidden);
            if is_hidden || path.extension() != Some(OsStr::new(EXTENSION)) {
                continue;
            }
            match self.summary(&path) {
                Ok(summary) => listed.variants.push(summary),
                // Removed meanwhile.
                Err(VariantError::NotThere) => {}
                Err(why) => listed.unread.push((path, why)),
            }
        }
        listed.unread.sort_by(|(a, _), (b, _)| a.cmp(b));
        let variants = &mut listed.variants;
        variants.sort_by(|a, b| {
            let [a, b] = [a, b].map(|it| (&it.model, &it.name, &it.file));
            a.cmp(&b)
        });
        for of_model in variants.chunk_by_mut(|a, b| a.model == b.model) {
            let is_there = self.project.locate(&of_model[0].model).is_ok();
            for of_name in of_model.chunk_by_mut(|a, b| a.name == b.name) {
                let has_twin = of_name.len() > 1;
                for variant in of_name {
                    variant.is_there = is_there;
                    variant.has_twin = has_twin;
                }
            }
        }
        Ok(listed)
    }

    /// The same for one model, by its real path. The files that are not understood are all there:
    /// each may be one of it.
    pub fn of_model(&self, model: &Path) -> Result<Listed, VariantError> {
        let mut listed = self.list()?;
        listed.variants.retain(|it| {
            it.model == model || self.project.locate(&it.model).ok().as_deref() == Some(model)
        });
        Ok(listed)
    }

    /// Whether a model, by its real path, has this variant. Only the first lines are read. One that
    /// is not understood is there: it is to be mended, and is not gone.
    pub(crate) fn has(&self, model: &Path, file: &str) -> bool {
        let read = || {
            self.folder(VARIANTS)?.ok_or(VariantError::NotThere)?;
            self.summary(&self.path_of(file)?)
        };
        match read() {
            Ok(it) => self.project.locate(&it.model).unwrap_or(it.model) == model,
            Err(VariantError::NotThere) => false,
            Err(_) => true,
        }
    }

    /// One of them, by the name of its file without `.toml`.
    pub fn open(&self, file: &str) -> Result<Variant, VariantError> {
        let bytes = self.bytes_of(file)?;
        self.understood(file, bytes)
    }

    /// Keeps the changes of a model of the opened folder under a name, in a new file. Another
    /// variant may have the same name: whoever asks for it says so.
    pub fn keep(
        &self,
        model: &Path,
        name: &str,
        changes: &Changes,
    ) -> Result<Variant, VariantError> {
        self.create(model, name, changes, None)
    }

    /// The same for changes made on a variant, which stays as it is. What is not known in it goes
    /// in the new one too.
    pub fn keep_as_new(
        &self,
        variant: &Variant,
        name: &str,
        changes: &Changes,
    ) -> Result<Variant, VariantError> {
        self.create(&variant.model, name, changes, Some(variant))
    }

    /// Keeps changes in place of those of a variant. Where the model is not there any more, the
    /// number of its content stays.
    pub fn keep_over(&self, variant: &Variant, changes: &Changes) -> Result<Variant, VariantError> {
        self.is_as_read(variant)?;
        let content = match self.project.locate(&variant.model) {
            Err(FolderError::NotFound) => (variant.content.clone(), variant.size),
            real => self.content_of(&real.map_err(VariantError::Model)?)?,
        };
        self.or_no_folder(|| {
            let kept = self.with_copies(&changes.rebased(&self.opened, &self.root))?;
            let before = variant.changes.rebased(&self.opened, &self.root);
            let is_same = content.0 == variant.content && content.1 == variant.size;
            if kept == before && is_same {
                return Ok(variant.clone());
            }
            let text = self.text(
                &variant.name,
                &variant.model,
                &content,
                &kept,
                Some(variant),
            )?;
            self.replace(variant, text, || {})
        })
    }

    /// Changes one line of the file, which keeps its own name.
    pub fn rename(&self, variant: &Variant, name: &str) -> Result<Variant, VariantError> {
        self.is_as_read(variant)?;
        let (_, text) = renamed(variant, name)?;
        self.replace(variant, text, || {})
    }

    /// The same variant under another name, in a new file, with all that was read in it.
    pub fn duplicate(&self, variant: &Variant, name: &str) -> Result<Variant, VariantError> {
        let (name, text) = renamed(variant, name)?;
        self.or_no_folder(|| self.add(&name, text))
    }

    /// Removes the file. The textures that were copied for it stay: another variant may wear them,
    /// on another branch too.
    pub fn delete(&self, variant: &Variant) -> Result<Deleted, VariantError> {
        let path = self.path_of(&variant.file)?;
        let rights = project::rights_of(&path)?;
        self.is_as_read(variant)?;
        fs::remove_file(path)?;
        Ok(Deleted {
            file: variant.file.clone(),
            bytes: variant.bytes.clone(),
            rights,
        })
    }

    /// The same file again, to the byte. One that took its place meanwhile is left.
    pub fn put_back(&self, deleted: &Deleted) -> Result<Variant, VariantError> {
        let variant = self.understood(&deleted.file, deleted.bytes.clone())?;
        self.make_folder(VARIANTS)?;
        let path = self.path_of(&deleted.file)?;
        let beside = project::write_beside(&path, &deleted.bytes)?;
        if let Some(rights) = &deleted.rights {
            beside.as_file().set_permissions(rights.clone())?;
        }
        match beside.persist_noclobber(&path) {
            Ok(_) => Ok(variant),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                self.is_as_read(&variant)?;
                Ok(variant)
            }
            Err(error) => Err(error.error.into()),
        }
    }

    fn create(
        &self,
        model: &Path,
        name: &str,
        changes: &Changes,
        like: Option<&Variant>,
    ) -> Result<Variant, VariantError> {
        let name = name_of(name).ok_or(VariantError::NotAName)?;
        let model = self.project.locate(model).map_err(VariantError::Model)?;
        let content = self.content_of(&model)?;
        self.or_no_folder(|| {
            let changes = self.with_copies(&changes.rebased(&self.opened, &self.root))?;
            let text = self.text(&name, &model, &content, &changes, like)?;
            self.add(&name, text)
        })
    }

    fn content_of(&self, model: &Path) -> Result<Content, VariantError> {
        let content = content::of_model(&self.project, model).map_err(VariantError::Model)?;
        let size = fs::metadata(model)?.len();
        Ok((Some(content), Some(size)))
    }

    /// The text of a variant, with the paths of the pictures from the project.
    fn text(
        &self,
        name: &str,
        model: &Path,
        content: &Content,
        changes: &Changes,
        like: Option<&Variant>,
    ) -> Result<String, VariantError> {
        let model = self.path_in(model).ok_or(VariantError::NotUtf8)?;
        let mut own = vec![
            (NAME, text::on_one_line(name)),
            (MODEL, text::on_one_line(&model)),
        ];
        own.extend(values_of(content));
        let nothing = Unknown::default();
        let unknown = like.map_or(&nothing, |like| &like.unknown);
        let text = text::write_whole(changes, unknown, &own)?;
        // Those of the comments that were read are the only ones that are not `\n`.
        let text = text.replace("\r\n", "\n");
        let is_windows = like.is_some_and(|like| like.bytes.windows(2).any(|it| it == b"\r\n"));
        Ok(if is_windows {
            text.replace('\n', "\r\n")
        } else {
            text
        })
    }

    /// Writes a new file, over none.
    fn add(&self, name: &str, text: String) -> Result<Variant, VariantError> {
        self.make_folder(VARIANTS)?;
        let slug = slug(name, "variant");
        for _ in 0..TRIES {
            let file = format!("{slug}-{}", drawn());
            let path = self.path_of(&file)?;
            // Before it is there: what would not be read again is not written.
            let variant = self.understood(&file, text.clone().into_bytes())?;
            let beside = project::write_beside(&path, &variant.bytes)?;
            match beside.persist_noclobber(&path) {
                Ok(_) => return Ok(variant),
                Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.error.into()),
            }
        }
        Err(io::Error::from(io::ErrorKind::AlreadyExists).into())
    }

    /// Writes over a file that is still as it was read. `meanwhile` is what happens just before:
    /// nothing, but for a test.
    fn replace(
        &self,
        variant: &Variant,
        text: String,
        meanwhile: impl FnOnce(),
    ) -> Result<Variant, VariantError> {
        let path = self.path_of(&variant.file)?;
        let new = self.understood(&variant.file, text.into_bytes())?;
        if new.bytes != variant.bytes {
            let beside = project::write_beside(&path, &new.bytes)?;
            meanwhile();
            self.is_as_read(variant)?;
            beside.persist(&path).map_err(|error| error.error)?;
        }
        Ok(new)
    }

    /// Whether the file holds what was read, to the byte. A date says less.
    fn is_as_read(&self, variant: &Variant) -> Result<(), VariantError> {
        if self.bytes_of(&variant.file)? == variant.bytes {
            Ok(())
        } else {
            Err(VariantError::Changed)
        }
    }

    fn bytes_of(&self, file: &str) -> Result<Vec<u8>, VariantError> {
        self.folder(VARIANTS)?.ok_or(VariantError::NotThere)?;
        let path = self.path_of(file)?;
        if path.is_symlink() {
            return Err(VariantError::Link(path));
        }
        trials::bytes_of(&path)?.ok_or(VariantError::NotThere)
    }

    /// Whether the folder is there and is no link is for [`Self::folder`] to say.
    fn path_of(&self, file: &str) -> Result<PathBuf, VariantError> {
        // What is given may have been typed: it is a name, and leads nowhere else.
        let is_name = Path::new(file).file_name() == Some(OsStr::new(file));
        if !is_name || file.starts_with('.') {
            return Err(VariantError::NotThere);
        }
        let file = format!("{file}.{EXTENSION}");
        Ok(self.root().join(VARIANTS).join(file))
    }

    fn understood(&self, file: &str, bytes: Vec<u8>) -> Result<Variant, VariantError> {
        let read = trials::read(&bytes)?;
        let own = self.heading(|key| read.unknown.item(key))?;
        Ok(Variant {
            file: file.to_owned(),
            name: own.name,
            model: own.model,
            content: own.content,
            size: own.size,
            changes: read.changes.rebased(&self.root, &self.opened),
            wrong: read.wrong,
            number: text::number_of(&read.changes),
            unknown: read.unknown,
            bytes,
        })
    }

    /// What a variant says of itself, from what is written under each key.
    fn heading<'a>(&self, item: impl Fn(&str) -> Option<&'a Item>) -> Result<Heading, TextError> {
        let [name, model, content] =
            [NAME, MODEL, CONTENT].map(|key| Some(item(key)?.as_str()?.to_owned()));
        let size = item(SIZE).and_then(Item::as_integer);
        let wrong = |what: &str| TextError::NotUnderstood(what.to_owned());
        let name = name.and_then(|name| name_of(&name));
        let name = name.ok_or_else(|| wrong("`name` is not a name on one line"))?;
        let is_inside = |model: &String| {
            let mut steps = Path::new(model).components();
            !model.is_empty() && steps.all(|step| matches!(step, Component::Normal(_)))
        };
        let model = model.filter(is_inside);
        let model = model.ok_or_else(|| wrong("`model` is not a path from the project"))?;
        Ok(Heading {
            name,
            model: self.root().join(model),
            content,
            size: size.and_then(|size| u64::try_from(size).ok()),
        })
    }

    fn summary(&self, path: &Path) -> Result<Summary, VariantError> {
        let file = path.file_stem().and_then(OsStr::to_str);
        let file = file.ok_or(VariantError::NotUtf8)?;
        let bytes = head_of(path)?;
        let own = match first_lines(&bytes)? {
            Some(document) => self.heading(|key| document.get(key))?,
            // Put in another order by hand: all of it is read, when it is not large.
            None if (bytes.len() as u64) < HEAD => {
                let read = trials::read(&bytes)?;
                self.heading(|key| read.unknown.item(key))?
            }
            None => {
                let what = "`name` and `model` are not in its first lines";
                return Err(TextError::NotUnderstood(what.to_owned()).into());
            }
        };
        Ok(Summary {
            file: file.to_owned(),
            name: own.name,
            model: own.model,
            content: own.content,
            size: own.size,
            is_there: false,
            has_twin: false,
        })
    }

    /// The path of a file of the project, from its root, with `/` between the folders.
    fn path_in(&self, path: &Path) -> Option<String> {
        let steps = path.strip_prefix(self.root()).ok()?.components();
        let steps: Option<Vec<&str>> = steps.map(|step| step.as_os_str().to_str()).collect();
        Some(steps?.join("/"))
    }

    /// One of the folders where Kassets writes, if it is there. One that a link leads to is
    /// refused: it is not known what is there.
    fn folder(&self, name: &str) -> Result<Option<PathBuf>, VariantError> {
        let path = self.root().join(name);
        match fs::canonicalize(&path) {
            Ok(real) if real != path => Err(VariantError::Link(path)),
            Ok(_) if !path.is_dir() => Err(io::Error::from(io::ErrorKind::NotADirectory).into()),
            Ok(_) => Ok(Some(path)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // It, or the one that holds it, may be a link to nothing.
                let mut both = path.ancestors().take(2);
                match both.find(|it| it.is_symlink()) {
                    Some(link) => Err(VariantError::Link(link.to_owned())),
                    None => Ok(None),
                }
            }
            Err(error) => Err(error.into()),
        }
    }

    fn make_folder(&self, name: &str) -> Result<PathBuf, VariantError> {
        if let Some(folder) = self.folder(name)? {
            return Ok(folder);
        }
        let folder = self.root().join(name);
        fs::create_dir_all(&folder)?;
        Ok(folder)
    }

    /// Takes back the folders made by some work that ends with an error.
    fn or_no_folder<T>(
        &self,
        work: impl FnOnce() -> Result<T, VariantError>,
    ) -> Result<T, VariantError> {
        let folders = [FOLDER, VARIANTS, TEXTURES].map(|name| self.root().join(name));
        let is_new = |folder: &PathBuf| fs::symlink_metadata(folder).is_err();
        let new: Vec<PathBuf> = folders.into_iter().filter(is_new).collect();
        let done = work();
        if done.is_err() {
            for folder in new.iter().rev() {
                // Only an empty one goes away.
                let _ = fs::remove_dir(folder);
            }
        }
        done
    }
}

/// The name as it is kept, without spaces around it and with each accent stored in one way. None
/// when it is not one.
pub fn name_of(text: &str) -> Option<String> {
    let name: String = text.trim().nfc().collect();
    let ends_line = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    let is_name = (1..=LONGEST_NAME).contains(&name.chars().count()) && !name.contains(ends_line);
    is_name.then_some(name)
}

/// The text of a variant once its name is another one, and that name. No other byte changes.
fn renamed(variant: &Variant, name: &str) -> Result<(String, String), VariantError> {
    let name = name_of(name).ok_or(VariantError::NotAName)?;
    let new = with_values(variant, &[(NAME, text::on_one_line(&name))])?;
    Ok((name, new))
}

/// The text of a variant with other values under some of its own keys. The first one is there.
fn with_values(variant: &Variant, own: &[(&str, Value)]) -> Result<String, TextError> {
    let text = str::from_utf8(&variant.bytes);
    let text = text.map_err(|_| TextError::NotUnderstood("it is not UTF-8".to_owned()))?;
    text::with_values(text, own)
}

/// What is written of the content of a model.
fn values_of(content: &Content) -> impl Iterator<Item = (&'static str, Value)> {
    let (content, size) = content;
    let size = size.and_then(|size| i64::try_from(size).ok());
    let content = content.as_deref().map(text::on_one_line);
    let content = content.map(|content| (CONTENT, content));
    content
        .into_iter()
        .chain(size.map(|size| (SIZE, size.into())))
}

/// The letters and the digits of a name, without accents, for the name of a file.
fn slug(name: &str, by_default: &str) -> String {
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
fn drawn() -> String {
    let mut number = RandomState::new().hash_one(DRAWN);
    let count = DRAWN.len() as u64;
    let draw = |_| {
        let drawn = DRAWN[(number % count) as usize];
        number /= count;
        char::from(drawn)
    };
    (0..4).map(draw).collect()
}

/// The start of a file that is no link.
fn head_of(path: &Path) -> Result<Vec<u8>, VariantError> {
    let read = || -> Result<Vec<u8>, VariantError> {
        let kind = fs::symlink_metadata(path)?;
        if kind.is_symlink() {
            return Err(VariantError::Link(path.to_owned()));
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
        Err(VariantError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
            Err(VariantError::NotThere)
        }
        read => read,
    }
}

/// What the file says of itself, when it is in its first lines as Kassets writes it. The changes
/// are not looked at. None when only reading it all can tell.
fn first_lines(bytes: &[u8]) -> Result<Option<DocumentMut>, TextError> {
    let mut kept = String::new();
    for line in bytes.split(|byte| *byte == b'\n') {
        let line = str::from_utf8(line).unwrap_or("?").trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            break;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Ok(None);
        };
        let (key, value) = (key.trim(), value.trim());
        if key == VERSION_KEY {
            match value.parse::<i64>() {
                Ok(VERSION) => continue,
                Ok(version) if version > VERSION => return Err(TextError::Newer(version)),
                _ => return Ok(None),
            }
        }
        // Texts on one line and whole numbers alone go to the parser: they have nothing inside each
        // other.
        let is_number = key == SIZE && value.bytes().all(|byte| byte.is_ascii_digit());
        let is_text = value.starts_with(['"', '\'']);
        let is_long = value.starts_with("\"\"\"") || value.starts_with("'''");
        if !OWN.contains(&key) || !(is_text || is_number) || is_long {
            return Ok(None);
        }
        kept.push_str(line);
        kept.push('\n');
    }
    Ok(kept.parse().ok())
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;

    #[test]
    fn a_cut_in_the_middle_leaves_the_file_before() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("chair.glb"), "content").unwrap();
        let variants = Variants::of(&Folder::open(home.path()).unwrap()).unwrap();
        let model = home.path().join("chair.glb");
        let blue = variants.keep(&model, "Blue", &Changes::default()).unwrap();
        let folder = variants.root().join(VARIANTS);
        let file = folder.join(format!("{}.toml", blue.file));
        let before = fs::read(&file).unwrap();
        let (_, text) = renamed(&blue, "Green").unwrap();

        let cut = catch_unwind(AssertUnwindSafe(|| {
            variants.replace(&blue, text.clone(), || {
                // All of the new one is written, and the file is the one of before.
                assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
                assert_eq!(fs::read(&file).unwrap(), before);
                panic!("cut");
            })
        }));
        assert!(cut.is_err());
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);

        // Written by something else at the last moment.
        let other = variants.replace(&blue, text.clone(), || fs::write(&file, "mine").unwrap());
        assert!(matches!(other, Err(VariantError::Changed)), "{other:?}");
        assert_eq!(fs::read(&file).unwrap(), b"mine");

        // What a machine that stopped leaves beside is not taken for a variant.
        fs::write(&file, &before).unwrap();
        fs::write(folder.join(format!(".{}.toml.a1b2c3", blue.file)), "ver").unwrap();
        let listed = variants.list().unwrap();
        assert_eq!((listed.variants.len(), listed.unread.len()), (1, 0));
        assert_eq!(variants.replace(&blue, text, || {}).unwrap().name, "Green");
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
