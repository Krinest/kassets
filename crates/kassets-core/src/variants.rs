//! The variants of a project: a file for each, in `kassets/variants/`. `docs/variants.md` says what
//! one holds. They belong to the user, who may version them and write in them: nothing is written
//! over that was not read first, and one that is not understood is said and left.
//!
//! All of it asks the disk, and is for the background.

mod copies;
mod given;
mod moved;
mod placed;

use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Value};

use crate::changes::Changes;
use crate::changes::text::{self, TextError, Unknown, VERSION, VERSION_KEY, Wrong};
use crate::folder::FolderError;
use crate::kept::{self, Files, HEAD, KeptError};
use crate::own_file::refusal;
use crate::{Folder, content, project, toml_text, trials};

pub use crate::kept::{Deleted, LONGEST_NAME, folded, matching, name_of};
pub use copies::{Copied, TEXTURES};
pub(crate) use copies::{CopyError, Shelf, is_copy, write_made};
pub use given::{AllChanges, GiveError, Given, Holder, Losses, Staying};
pub use moved::Found;
pub use placed::Placed;

/// From the root of the project.
pub const VARIANTS: &str = "kassets/variants";

/// Its name, as somebody gave it.
const NAME: &str = "name";
/// The path of its model, from the root of the project.
const MODEL: &str = "model";
/// The number of the content of its model, when it was kept.
const CONTENT: &str = "content";
/// The bytes of the file of its model then. It tells without reading them the models that are not
/// this one.
const SIZE: &str = "size";
/// Whether an engine gets it: see [`crate::engine::plan`]. A hand writes it, and no change of the variant.
const ENGINE: &str = "engine";

/// Where a variant and what it wears are written.
const FOLDERS: [&str; 2] = [VARIANTS, TEXTURES];

const OWN: [&str; 5] = [NAME, MODEL, CONTENT, SIZE, ENGINE];

/// The variants of the project the opened folder is in.
#[derive(Clone, Debug)]
pub struct Variants {
    project: Folder,
    files: Files,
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
    /// What it says of an engine, as it is written: empty when it is no text. None without the line.
    pub engine: Option<String>,
    /// The pictures go from the opened folder.
    pub changes: Changes,
    /// What is left out of the changes, and of the file once they are kept over.
    pub wrong: Vec<Wrong>,
    /// The textures that were copied in the project as it was kept. None for one that was read.
    pub copied: Vec<Copied>,
    /// The folders that were made then.
    made: Vec<PathBuf>,
    /// Of its changes, as the file says them: another name, or a comment, does not change it.
    pub number: String,
    unknown: Unknown,
    bytes: Vec<u8>,
}

impl Variant {
    /// Whether both are the same file, to the byte.
    pub fn is_as(&self, other: &Self) -> bool {
        self.file == other.file && self.bytes == other.bytes
    }

    /// Its file, from the root of the project.
    pub fn path(&self) -> String {
        format!("{VARIANTS}/{}.toml", self.file)
    }

    /// What its changes say that is not known, which changes nothing: a line of its file each, from 1, when
    /// it has one, and a sentence.
    pub fn not_known(&self) -> Vec<(Option<usize>, String)> {
        let text = str::from_utf8(&self.bytes);
        text.map(text::not_known).unwrap_or_default()
    }
}

/// `Blue 2` for `Blue`, or the next number that is free, and so for `Blue 2`. `taken` are the names
/// that are not, [folded].
pub fn next_name(name: &str, taken: &HashSet<String>) -> String {
    let numbered = name.rsplit_once(' ').filter(|(_, number)| {
        !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit())
    });
    let name = numbered.map_or(name, |(name, _)| name);
    let mut rank = 2;
    loop {
        let end = format!(" {rank}");
        let start: String = name.chars().take(LONGEST_NAME - end.len()).collect();
        let free = start.trim_end().to_owned() + &end;
        if !taken.contains(&folded(&free)) {
            return free;
        }
        rank += 1;
    }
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
    /// As [`Variant::engine`].
    pub engine: Option<String>,
    /// Whether the model is at this path.
    pub is_there: bool,
    /// Another variant of this model has the same name: they came from two branches.
    pub has_twin: bool,
}

/// Why a variant is not read, or not written. What is on the disk is as it was.
#[derive(Debug)]
pub enum VariantError {
    /// It is not one to [`LONGEST_NAME`] characters on one line.
    NotAName,
    /// Another variant of the model has this name, as it writes it. Neither the case nor the accents
    /// tell two of them apart.
    Taken(String),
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
            Self::Taken(name) => write!(f, "a variant of this model is called `{name}` already"),
            Self::Model(error) => write!(f, "the model: {error}"),
            Self::NotUtf8 => f.write_str("a path is not UTF-8"),
            Self::Texture(file, error) => write!(f, "the texture {}: {error}", file.display()),
            Self::Text(error) => error.fmt(f),
            Self::NotThere => f.write_str("the variant is not there any more"),
            Self::Changed => f.write_str("the variant was changed by something else"),
            Self::Link(path) => write!(f, "{} is a link, and none is followed", path.display()),
            Self::Io(error) => write!(f, "the disk refuses: {}", refusal(error)),
        }
    }
}

impl std::error::Error for VariantError {}

impl From<KeptError> for VariantError {
    fn from(error: KeptError) -> Self {
        match error {
            KeptError::NotAName => Self::NotAName,
            KeptError::NotUtf8 => Self::NotUtf8,
            KeptError::Text(error) => Self::Text(error),
            KeptError::NotThere => Self::NotThere,
            KeptError::Changed => Self::Changed,
            KeptError::Link(path) => Self::Link(path),
            KeptError::Io(error) => Self::Io(error),
        }
    }
}

impl From<CopyError> for VariantError {
    fn from(error: CopyError) -> Self {
        match error {
            CopyError::Texture(file, why) => Self::Texture(file, why),
            CopyError::Kept(error) => error.into(),
        }
    }
}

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
    engine: Option<String>,
}

/// The number of the content of a model, and the bytes of its file.
type Content = (Option<String>, Option<u64>);

impl Variants {
    /// Those of the project the opened folder is in: see [`project::root_of`]. Nothing is written.
    pub fn of(opened: &Folder) -> Result<Self, VariantError> {
        let project = project::open(opened)?;
        let whole = |folder: &Folder| folder.root().to_str().map(str::to_owned);
        Ok(Self {
            root: whole(&project).ok_or(VariantError::NotUtf8)?,
            opened: whole(opened).ok_or(VariantError::NotUtf8)?,
            files: Files::new(project.root(), VARIANTS, "variant"),
            project,
        })
    }

    /// The root of the project.
    pub fn root(&self) -> &Path {
        self.project.root()
    }

    /// All those of the project. No model is read, and only the first lines of each file are.
    pub fn list(&self) -> Result<Listed, VariantError> {
        self.list_while(&|| true)
    }

    /// The same, as long as `still_wanted` says so. Stopped, it is cut, and of no use.
    pub fn list_while(&self, still_wanted: &dyn Fn() -> bool) -> Result<Listed, VariantError> {
        let (paths, cut) = self.files.paths()?;
        let mut listed = Listed {
            cut,
            ..Listed::default()
        };
        for path in paths {
            if !still_wanted() {
                listed.cut = true;
                break;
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
            self.files.folder()?.ok_or(VariantError::NotThere)?;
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
        let bytes = self.files.bytes_of(file)?;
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
        self.with_changes(changes, |kept| {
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

    /// Undoes what was just kept, renamed or copied: the file is again the one of `before`, to the
    /// byte, or is not there when it is None. So are the textures that were copied for it, unless
    /// another variant or some of the changes `worn` in the opened folder have them. A file that
    /// something else has written since is left, and nothing is done.
    pub fn take_back_kept(
        &self,
        kept: &Variant,
        before: Option<&Variant>,
        worn: &[Changes],
    ) -> Result<(), VariantError> {
        match before {
            Some(before) => {
                self.is_as_read(kept)?;
                if before.name != kept.name {
                    self.is_free(before, &before.name, Some(&before.file))?;
                }
                let (read, new) = (&kept.bytes, &before.bytes);
                self.files.replace(&kept.file, read, new, || {})?;
            }
            None => drop(self.files.delete(&kept.file, &kept.bytes)?),
        }
        let worn = worn.iter().map(|it| it.rebased(&self.opened, &self.root));
        Shelf(&self.project).remove_copies(&kept.copied, &worn.collect::<Vec<_>>());
        kept::remove_empty(&kept.made);
        Ok(())
    }

    /// Changes one line of the file, which keeps its own name. One that another variant of the model
    /// has is refused.
    pub fn rename(&self, variant: &Variant, name: &str) -> Result<Variant, VariantError> {
        self.is_as_read(variant)?;
        let (name, text) = renamed(variant, name)?;
        self.is_free(variant, &name, Some(&variant.file))?;
        self.replace(variant, text, || {})
    }

    /// Has the file say this word of an engine, or nothing. No other line changes.
    pub(crate) fn want(
        &self,
        variant: &Variant,
        word: Option<&str>,
    ) -> Result<Variant, VariantError> {
        self.is_as_read(variant)?;
        let text = with_engine(variant, word)?;
        self.replace(variant, text, || {})
    }

    /// The same variant under another name, in a new file, with all that was read in it. The name is
    /// one that no variant of the model has.
    pub fn duplicate(&self, variant: &Variant, name: &str) -> Result<Variant, VariantError> {
        let (name, text) = renamed(variant, name)?;
        self.is_free(variant, &name, None)?;
        self.or_no_folder(|| self.add(&name, text))
    }

    /// The name of a copy: `Blue 2` for `Blue`, or the next number that is free. So it is for
    /// `Blue 2`.
    pub fn free_name(&self, variant: &Variant) -> Result<String, VariantError> {
        let taken = self.beside(variant)?;
        let taken = taken.iter().map(|it| folded(&it.name)).collect();
        Ok(next_name(&variant.name, &taken))
    }

    /// Whether no variant of the same model has this name, but for the one of the file `but`.
    fn is_free(&self, of: &Variant, name: &str, but: Option<&str>) -> Result<(), VariantError> {
        let name = folded(name);
        let mut others = self.beside(of)?.into_iter();
        let other = others.find(|it| Some(&*it.file) != but && folded(&it.name) == name);
        other.map_or(Ok(()), |it| Err(VariantError::Taken(it.name)))
    }

    /// The variants of the model of this one, itself included when it is there.
    fn beside(&self, variant: &Variant) -> Result<Vec<Summary>, VariantError> {
        let model = self.project.locate(&variant.model);
        let model = model.unwrap_or_else(|_| variant.model.clone());
        Ok(self.of_model(&model)?.variants)
    }

    /// Removes the file. The textures that were copied for it stay: another variant may wear them,
    /// on another branch too.
    pub fn delete(&self, variant: &Variant) -> Result<Deleted, VariantError> {
        Ok(self.files.delete(&variant.file, &variant.bytes)?)
    }

    /// The same file again, to the byte. One that took its place meanwhile is left, and so is one that
    /// took its name.
    pub fn put_back(&self, deleted: &Deleted) -> Result<Variant, VariantError> {
        let variant = self.understood(&deleted.file, deleted.bytes.clone())?;
        self.is_free(&variant, &variant.name, Some(&variant.file))?;
        self.files.put_back(deleted)?;
        Ok(variant)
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
        self.with_changes(changes, |changes| {
            let text = self.text(&name, &model, &content, &changes, like)?;
            self.add(&name, text)
        })
    }

    /// Writes a variant with these changes, once their textures are in the project. After an error,
    /// what was brought there is taken back.
    fn with_changes(
        &self,
        changes: &Changes,
        write: impl FnOnce(Changes) -> Result<Variant, VariantError>,
    ) -> Result<Variant, VariantError> {
        let made = kept::not_there(self.root(), &FOLDERS);
        let mut copied = Vec::new();
        // What is tried on single pieces of an assembly stays in the trial.
        let changes = changes.without_placed();
        let changes = changes.rebased(&self.opened, &self.root);
        let shelf = Shelf(&self.project);
        let inside = shelf.with_copies(&changes, &mut copied);
        let written = inside.map_err(VariantError::from).and_then(write);
        match written {
            Ok(variant) => Ok(Variant {
                copied,
                made,
                ..variant
            }),
            Err(why) => {
                shelf.remove_copies(&copied, &[]);
                kept::remove_empty(&made);
                Err(why)
            }
        }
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
        Ok(text::with_ends_of(like.map(|like| &*like.bytes), &text))
    }

    /// Writes a new file, over none.
    fn add(&self, name: &str, text: String) -> Result<Variant, VariantError> {
        // Before it is there: what would not be read again is not written.
        let mut variant = self.understood("", text.into_bytes())?;
        variant.file = self.files.add(name, &variant.bytes)?;
        Ok(variant)
    }

    /// Writes over a file that is still as it was read. `meanwhile` is what happens just before:
    /// nothing, but for a test.
    fn replace(
        &self,
        variant: &Variant,
        text: String,
        meanwhile: impl FnOnce(),
    ) -> Result<Variant, VariantError> {
        let new = self.understood(&variant.file, text.into_bytes())?;
        let (read, written) = (&variant.bytes, &new.bytes);
        self.files
            .replace(&variant.file, read, written, meanwhile)?;
        Ok(new)
    }

    /// Whether the file holds what was read, to the byte. A date says less.
    fn is_as_read(&self, variant: &Variant) -> Result<(), VariantError> {
        Ok(self.files.is_as_read(&variant.file, &variant.bytes)?)
    }

    fn path_of(&self, file: &str) -> Result<PathBuf, VariantError> {
        Ok(self.files.path_of(file)?)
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
            engine: own.engine,
            changes: read.changes.rebased(&self.root, &self.opened),
            wrong: read.wrong,
            copied: Vec::new(),
            made: Vec::new(),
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
        let engine = item(ENGINE).map(|it| it.as_str().unwrap_or_default().to_owned());
        let wrong = |what: &str| TextError::NotUnderstood(what.to_owned());
        let name = name.and_then(|name| name_of(&name));
        let name = name.ok_or_else(|| wrong("`name` is not a name on one line"))?;
        let model = model.filter(|model| kept::inside(model).is_some());
        let model = model.ok_or_else(|| wrong("`model` is not a path from the project"))?;
        Ok(Heading {
            name,
            model: self.root().join(model),
            content,
            size: size.and_then(|size| u64::try_from(size).ok()),
            engine,
        })
    }

    fn summary(&self, path: &Path) -> Result<Summary, VariantError> {
        let file = kept::file_at(path)?;
        let bytes = kept::head_of(path)?;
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
            engine: own.engine,
            is_there: false,
            has_twin: false,
        })
    }

    /// The path of a file of the project, from its root, with `/` between the folders.
    fn path_in(&self, path: &Path) -> Option<String> {
        kept::path_in(self.root(), path)
    }

    /// Takes back the folders made by some work that ends with an error.
    fn or_no_folder<T>(
        &self,
        work: impl FnOnce() -> Result<T, VariantError>,
    ) -> Result<T, VariantError> {
        kept::or_no_folder(self.root(), &FOLDERS, work)
    }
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

/// The text of a variant once it says this word of an engine, on a line after those that say what it is,
/// or once that line is gone.
fn with_engine(variant: &Variant, word: Option<&str>) -> Result<String, TextError> {
    let not_understood = |what: &str| TextError::NotUnderstood(what.to_owned());
    let said = str::from_utf8(&variant.bytes);
    let mut said = said
        .map_err(|_| not_understood("it is not UTF-8"))?
        .to_owned();
    let (at, last) = {
        let document = toml_text::parse(&said).map_err(|_| TextError::NoThread)?;
        let place = |key: &str| document.get(key)?.as_value()?.span();
        let at = place(ENGINE);
        if at.is_none() && document.get(ENGINE).is_some() {
            return Err(not_understood("`engine` is a table"));
        }
        let last = OWN.into_iter().filter_map(place).map(|it| it.end).max();
        (at, last.unwrap_or_default())
    };
    let end = if said.contains("\r\n") { "\r\n" } else { "\n" };
    let line_end = |said: &str, at: usize| {
        let end = said[at..].find('\n');
        end.map_or(said.len(), |end| at + end + 1)
    };
    match (at, word) {
        (Some(at), Some(word)) => said.replace_range(at, &format!("\"{word}\"")),
        (Some(at), None) => {
            let start = said[..at.start].rfind('\n').map_or(0, |end| end + 1);
            let stop = line_end(&said, at.end);
            said.replace_range(start..stop, "");
        }
        (None, Some(word)) => {
            let at = line_end(&said, last);
            let line = match said[..at].ends_with('\n') {
                true => format!("{ENGINE} = \"{word}\"{end}"),
                false => format!("{end}{ENGINE} = \"{word}\""),
            };
            said.insert_str(at, &line);
        }
        (None, None) => {}
    }
    Ok(said)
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
}
