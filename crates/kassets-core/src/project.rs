//! `kassets.toml`, at the root of the project: what is kept for it, the same from any of its folders.
//! Its shape is written in `docs/kassets-toml.md`. It belongs to the user, who may version it and
//! write in it: a change touches the lines of its own rules, and no other byte.

mod checks;
mod engine;
mod export;
mod limits;
mod modules;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, Permissions};
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;
use toml_edit::{Document, Item, Value};

use crate::Folder;
use crate::categories::{Change, Rules};
use crate::engine::plan::Wanted;
use crate::exports::EXPORTS;
use crate::folder::FolderError;
use crate::limits::{Allowed, Kind, ProjectLimits};
use crate::looks::LOOKS;
use crate::own_file::refusal;
use crate::pixels::Filter;
use crate::references::REFERENCES;
use crate::sizes::{self, SaidSize, Sizes};
use crate::toml_text::{self, Refused};
use crate::trust;
use crate::variants::VARIANTS;
use crate::views::VIEWS;

pub use checks::LeftOut;
pub use export::Exported;
pub use modules::Modules;

pub const FILE: &str = "kassets.toml";

/// Some hundred thousand rules. Once parsed, a text made for harm takes many times its size.
const MOST_BYTES: u64 = 8 << 20;

/// How many times a change starts again because the file was changed meanwhile.
const TRIES: usize = 10;

#[derive(Debug)]
pub enum ProjectError {
    Unreadable(FolderError),
    /// What is wrong in it, and where. It is never written over.
    NotUnderstood(String),
    Unwritable(io::Error),
    /// Someone else goes on writing it.
    Busy,
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(error) => error.fmt(f),
            Self::NotUnderstood(what) => write!(f, "not understood, so left as it is: {what}"),
            Self::Unwritable(error) => {
                write!(f, "the file cannot be written: {}", refusal(error))
            }
            Self::Busy => f.write_str("the file is being written by something else"),
        }
    }
}

impl std::error::Error for ProjectError {}

/// What was done of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Written,
    /// It had nothing left to keep.
    Removed,
    Unchanged,
}

/// The rules as they are in the file once a change is kept, those written elsewhere included.
#[derive(Debug)]
pub struct Kept {
    pub rules: Rules,
    pub done: Done,
}

/// In a worktree or a submodule, it is a file.
pub(crate) const REPOSITORY: &str = ".git";

/// The root of the project the opened folder is in: from it up, the nearest folder where Kassets
/// keeps something, or else the root of its Git repository, or else itself. A project does not go
/// past the root of its repository. The window and the commands all ask it here: what a script may
/// read, what is trusted and where the exports go follow from it.
pub fn root_of(folder: &Folder) -> &Path {
    let found = around(folder).or_else(|| repository(folder));
    found.unwrap_or(folder.root())
}

/// The project the opened folder is in, opened at its root.
pub fn open(opened: &Folder) -> io::Result<Folder> {
    Ok(Folder::open(root_of(opened))?.known_as_project())
}

/// The same, or None when Kassets keeps nothing around the folder.
pub fn around(folder: &Folder) -> Option<&Path> {
    for at in folder.root().ancestors() {
        let file = at.join(FILE);
        // A link that leads to nothing was put there all the same: it is said, not passed over.
        if file.is_file() || file.is_symlink() || keeps_files(at) {
            return Some(at);
        }
        if at.join(REPOSITORY).exists() {
            break;
        }
    }
    None
}

/// The root of the repository the folder is in, when it can be a project that nobody named. None for
/// the home folder and what holds it, which may be a repository for its settings alone, and for a
/// folder where every user writes, `.git` included. Without a home, nothing tells them: None too.
fn repository(folder: &Folder) -> Option<&Path> {
    if folder.is_project() {
        return None;
    }
    repository_of(folder.root())
}

/// The root of the repository a folder is in, as [`root_of`] takes it: None when it is the home
/// folder, what holds it, or a folder where every user writes.
pub(crate) fn repository_of(folder: &Path) -> Option<&Path> {
    let root = folder.ancestors().find(|at| at.join(REPOSITORY).exists())?;
    let home = env::var_os("HOME").map(PathBuf::from);
    let home = fs::canonicalize(home.filter(|home| home.is_absolute())?).ok()?;
    let is_shared = trust::is_shared(&fs::metadata(root).ok()?);
    (!home.starts_with(root) && !is_shared).then_some(root)
}

/// The folders that Kassets keeps in a project, from its root.
pub(crate) const KEPT: [&str; 5] = [VARIANTS, VIEWS, LOOKS, REFERENCES, EXPORTS];

/// Whether something was kept there under a name.
pub(crate) fn keeps_files(root: &Path) -> bool {
    KEPT.iter().any(|it| root.join(it).is_dir())
}

/// The `kassets.toml` of the project the opened folder is in, whether it is there or not.
pub fn file_of(folder: &Folder) -> PathBuf {
    root_of(folder).join(FILE)
}

/// The project the opened folder is in.
struct Project {
    folder: Folder,
    /// The path of the opened folder in it. Empty when it is the root.
    inside: PathBuf,
    /// Whether the root is the one of the repository of the opened folder.
    is_repository: bool,
}

impl Project {
    fn of(opened: &Folder) -> Result<Self, ProjectError> {
        let root = root_of(opened);
        let inside = opened.root().strip_prefix(root).unwrap_or(Path::new(""));
        let folder = if inside.as_os_str().is_empty() {
            opened.clone()
        } else {
            Folder::open(root).map_err(|error| ProjectError::Unreadable(error.into()))?
        };
        Ok(Self {
            folder,
            inside: inside.to_owned(),
            is_repository: repository(opened) == Some(root),
        })
    }

    /// Whether it is still the project of the opened folder without its `kassets.toml`.
    fn holds_without_file(&self) -> bool {
        self.inside.as_os_str().is_empty() || self.is_repository || keeps_files(self.folder.root())
    }

    fn table<T: Values>(&self) -> Result<T, ProjectError> {
        let text = Found::read(&self.folder)?.map(|found| found.text);
        Ok(Content::of(text.as_deref().unwrap_or_default())?.rules)
    }

    /// The rules of the file, as the opened folder sees them.
    fn seen(&self, rules: Rules) -> Rules {
        rules.below(self.folder.root(), &self.inside)
    }
}

/// The rules of the opened folder, by the paths from it. A file that is not there holds none.
pub fn read(folder: &Folder) -> Result<Rules, ProjectError> {
    let project = Project::of(folder)?;
    let rules = project.table()?;
    Ok(project.seen(rules))
}

/// The sizes that are corrected in the project the opened folder is in.
pub fn sizes(folder: &Folder) -> Result<Sizes, ProjectError> {
    let project = Project::of(folder)?;
    let factors = project.table()?;
    Ok(Sizes::new(project.folder.root(), factors))
}

/// What the project says of the size of one model, given by its real path. To read many models of a
/// folder, take its [`sizes`] once.
pub fn size_of(folder: &Folder, model: &Path) -> SaidSize {
    match sizes(folder) {
        Ok(sizes) => Ok(sizes.of(model)),
        Err(error) => Err(format!("{FILE}: {error}")),
    }
}

/// What the project the opened folder is in says its models may be.
pub fn limits(folder: &Folder) -> Result<ProjectLimits, ProjectError> {
    let project = Project::of(folder)?;
    let text = Found::read(&project.folder)?.map(|found| found.text);
    limits::read(text.as_deref().unwrap_or_default())
}

/// The materials that the project the opened folder is in leaves out of what is said of the surface of
/// its models. Every check that they are left out of asks it here.
pub fn left_out(folder: &Folder) -> Result<LeftOut, ProjectError> {
    let project = Project::of(folder)?;
    let text = Found::read(&project.folder)?.map(|found| found.text);
    checks::left_out(text.as_deref().unwrap_or_default())
}

/// The modules that the project the opened folder is in turns on, or off.
pub fn modules(folder: &Folder) -> Result<Modules, ProjectError> {
    let project = Project::of(folder)?;
    let text = Found::read(&project.folder)?.map(|found| found.text);
    modules::modules(text.as_deref().unwrap_or_default())
}

/// Where the project the opened folder is in exports the models that nobody names, and in which
/// format.
pub fn exported(folder: &Folder) -> Result<Exported, ProjectError> {
    let project = Project::of(folder)?;
    let text = Found::read(&project.folder)?.map(|found| found.text);
    export::exported(text.as_deref().unwrap_or_default())
}

/// Where the project the opened folder is in puts its build for an engine, as it is written: from its
/// root. None when it says nothing.
pub(crate) fn engine_folder(folder: &Folder) -> Result<Option<String>, ProjectError> {
    let project = Project::of(folder)?;
    let text = Found::read(&project.folder)?.map(|found| found.text);
    engine::folder(text.as_deref().unwrap_or_default())
}

/// What the project the opened folder is in says that an engine gets of its models, by their paths from
/// its root. Those that no line names are made on demand.
pub(crate) fn engine_models(folder: &Folder) -> Result<BTreeMap<String, Wanted>, ProjectError> {
    let project = Project::of(folder)?;
    let text = Found::read(&project.folder)?.map(|found| found.text);
    engine::models(text.as_deref().unwrap_or_default())
}

/// What the project the opened folder is in says, but for what an engine gets of each model: all of it
/// that may change what a model gives a build. Empty without the file.
pub fn rules_of_build(folder: &Folder) -> Result<String, ProjectError> {
    let project = Project::of(folder)?;
    let text = Found::read(&project.folder)?.map(|found| found.text);
    engine::without_models(text.as_deref().unwrap_or_default())
}

/// Has the project say what an engine gets of a model, by its path from the root. The rest of the file
/// stays as it is written.
pub(crate) fn want_model(
    folder: &Folder,
    model: &str,
    wanted: Wanted,
) -> Result<Done, ProjectError> {
    let change = |_: &Project, text: &str| engine::changed(text, model, wanted);
    let (_, (), done) = rewrite_text(folder, change, || {})?;
    Ok(done)
}

/// Sets limits of the project, or of one of its categories, or takes them back. The values are those
/// that [`Kind::takes`] gives. The rest of the file stays as it is written.
pub fn limit(
    folder: &Folder,
    category: Option<&str>,
    changes: &BTreeMap<Kind, Option<Allowed>>,
) -> Result<(ProjectLimits, Done), ProjectError> {
    let change = |_: &Project, text: &str| limits::changed(text, category, changes);
    let (_, limits, done) = rewrite_text(folder, change, || {})?;
    Ok((limits, done))
}

/// Gives a factor to places of the project, or takes back the one they have. The places are those of
/// [`Sizes::place`]. The rest of the file stays as it is written.
pub fn correct(
    folder: &Folder,
    changes: &BTreeMap<String, Option<f64>>,
) -> Result<(Sizes, Done), ProjectError> {
    let change = |_: &Project, factors: &BTreeMap<String, f64>| {
        let mut factors = factors.clone();
        for (place, factor) in changes {
            match factor {
                Some(factor) => factors.insert(place.clone(), *factor),
                None => factors.remove(place),
            };
        }
        Ok(factors)
    };
    let (project, factors, done) = rewrite(folder, change, || {})?;
    Ok((Sizes::new(project.folder.root(), factors), done))
}

/// A model or a folder that is given another size, by its real path.
#[derive(Clone, Debug)]
pub struct Resize {
    pub path: PathBuf,
    pub is_folder: bool,
    /// So many times the size its files say, whatever corrects the folders it is in. None takes away
    /// the line it has.
    pub factor: Option<f64>,
}

/// The line that the project has for the size of a model or of a folder, before and after a change.
/// None when there is no such line.
#[derive(Clone, Debug, PartialEq)]
pub struct Resized {
    pub place: String,
    pub before: Option<f64>,
    pub after: Option<f64>,
}

/// Gives models and folders another size, in one writing. Each only has a line of its own when the
/// folders it is in give it another size. What they were given comes back in the same order.
pub fn resize(
    folder: &Folder,
    asked: &[Resize],
) -> Result<(Vec<Resized>, Sizes, Done), ProjectError> {
    say_sizes(folder, |sizes| {
        let line = |asked: &Resize| {
            let place = sizes.place(&asked.path, asked.is_folder).ok_or_else(|| {
                let name = asked.path.file_name().unwrap_or_default();
                let what = format!("{name:?} is not in the project, or its name is not UTF-8");
                ProjectError::Unwritable(io::Error::new(io::ErrorKind::InvalidInput, what))
            })?;
            let above = sizes.above(&asked.path).map_or(1.0, |above| above.factor);
            Ok((place, asked.factor.filter(|factor| *factor != above)))
        };
        asked.iter().map(line).collect()
    })
}

/// Takes back what was changed, in one writing. What something else has written since stays.
pub fn take_sizes_back(
    folder: &Folder,
    kept: &[Resized],
) -> Result<(Vec<Resized>, Sizes, Done), ProjectError> {
    say_sizes(folder, |sizes| {
        let line = |kept: &Resized| {
            let now = sizes.get(&kept.place);
            let factor = if now == kept.after { kept.before } else { now };
            (kept.place.clone(), factor)
        };
        Ok(kept.iter().map(line).collect())
    })
}

fn say_sizes(
    folder: &Folder,
    say: impl Fn(&Sizes) -> Result<Vec<(String, Option<f64>)>, ProjectError>,
) -> Result<(Vec<Resized>, Sizes, Done), ProjectError> {
    type Factors = BTreeMap<String, f64>;
    let said = RefCell::new(Vec::new());
    let change = |project: &Project, factors: &Factors| -> Result<Factors, ProjectError> {
        let sizes = Sizes::new(project.folder.root(), factors.clone());
        let mut factors = factors.clone();
        let lines = say(&sizes)?.into_iter().map(|(place, after)| {
            let before = match after {
                Some(factor) => factors.insert(place.clone(), factor),
                None => factors.remove(&place),
            };
            Resized {
                place,
                before,
                after,
            }
        });
        said.replace(lines.collect());
        Ok(factors)
    };
    let (project, factors, done) = rewrite(folder, change, || {})?;
    let sizes = Sizes::new(project.folder.root(), factors);
    Ok((said.into_inner(), sizes, done))
}

/// What the project the opened folder is in says of how its textures look from close. None when it
/// says nothing.
pub fn textures(folder: &Folder) -> Result<Option<Filter>, ProjectError> {
    Ok(Project::of(folder)?.table::<Render>()?.textures)
}

/// How the project said its textures look, before and after a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Said {
    pub before: Option<Filter>,
    pub after: Option<Filter>,
}

/// Has the project say how its textures look from close.
pub fn keep_textures(folder: &Folder, filter: Filter) -> Result<(Said, Done), ProjectError> {
    say_textures(folder, |_| Some(filter))
}

/// Takes back what was kept. What something else has written since stays.
pub fn take_textures_back(folder: &Folder, kept: Said) -> Result<(Said, Done), ProjectError> {
    say_textures(folder, |now| match now == kept.after {
        true => kept.before,
        false => now,
    })
}

fn say_textures(
    folder: &Folder,
    say: impl Fn(Option<Filter>) -> Option<Filter>,
) -> Result<(Said, Done), ProjectError> {
    let before = Cell::new(None);
    let change = |_: &Project, render: &Render| {
        before.set(render.textures);
        Ok(Render {
            textures: say(render.textures),
            ..render.clone()
        })
    };
    let (_, render, done) = rewrite(folder, change, || {})?;
    let said = Said {
        before: before.get(),
        after: render.textures,
    };
    Ok((said, done))
}

/// Keeps a change, made to the rules of the opened folder as they are in the file now. The other
/// rules of the project stay as they are written.
pub fn keep(folder: &Folder, change: &Change) -> Result<Kept, ProjectError> {
    keep_while(folder, change, || {})
}

/// `meanwhile` is what happens between the two readings: nothing, but for a test.
fn keep_while(
    folder: &Folder,
    change: &Change,
    meanwhile: impl FnMut(),
) -> Result<Kept, ProjectError> {
    let change = |project: &Project, rules: &Rules| -> Result<Rules, ProjectError> {
        let change = change.at_root(&project.inside).ok_or_else(|| {
            let what = "the path of the opened folder is not UTF-8";
            ProjectError::Unwritable(io::Error::new(io::ErrorKind::InvalidInput, what))
        })?;
        Ok(change.applied(rules))
    };
    let (project, rules, done) = rewrite(folder, change, meanwhile)?;
    Ok(Kept {
        rules: project.seen(rules),
        done,
    })
}

/// Writes what `change` makes of a table of the file, and gives the table as it is then.
fn rewrite<T: Values>(
    folder: &Folder,
    change: impl Fn(&Project, &T) -> Result<T, ProjectError>,
    meanwhile: impl FnMut(),
) -> Result<(Project, T, Done), ProjectError> {
    let change = |project: &Project, text: &str| -> Result<(T, Option<String>), ProjectError> {
        let content = Content::<T>::of(text)?;
        let rules = change(project, &content.rules)?;
        if rules == content.rules {
            return Ok((rules, None));
        }
        let new = content.with(text, &rules);
        if Content::<T>::of(&new)?.rules != rules {
            return Err(no_place());
        }
        Ok((rules, Some(new)))
    };
    rewrite_text(folder, change, meanwhile)
}

fn no_place() -> ProjectError {
    ProjectError::NotUnderstood("a change has no place in it".to_owned())
}

/// Writes the text that `change` makes of the one of the file, unless it gives none, and gives what
/// is then said of it.
fn rewrite_text<T>(
    folder: &Folder,
    change: impl Fn(&Project, &str) -> Result<(T, Option<String>), ProjectError>,
    mut meanwhile: impl FnMut(),
) -> Result<(Project, T, Done), ProjectError> {
    for _ in 0..TRIES {
        let project = Project::of(folder)?;
        let folder = &project.folder;
        let found = Found::read(folder)?;
        let text = found.as_ref().map_or("", |found| &found.text);
        let (rules, new) = change(&project, text)?;
        let Some(new) = new else {
            return Ok((project, rules, Done::Unchanged));
        };
        let path = match &found {
            Some(found) => found.path.clone(),
            None => folder.root().join(FILE),
        };
        // A link was put there by the user: it still leads to a file. And one that alone says where
        // the project is stays, empty: else the undo of this change would be written elsewhere.
        let remove = new.trim().is_empty()
            && !folder.root().join(FILE).is_symlink()
            && project.holds_without_file();
        let beside = write_beside(&path, new.as_bytes()).map_err(ProjectError::Unwritable)?;
        meanwhile();
        if Found::read(folder)? != found {
            continue;
        }
        let done = if remove {
            fs::remove_file(&path).map(|()| Done::Removed)
        } else {
            let named = beside.persist(&path).map_err(|error| error.error);
            named.map(|_| Done::Written)
        };
        let done = done.map_err(ProjectError::Unwritable)?;
        return Ok((project, rules, done));
    }
    Err(ProjectError::Busy)
}

/// The new content, in a file beside that goes away by itself unless it is given the name.
pub(crate) fn write_beside(path: &Path, content: &[u8]) -> io::Result<NamedTempFile> {
    beside(path, content, rights_of(path)?)
}

/// The same, with the rights of the file it takes the place of, if it takes one.
pub(crate) fn beside(
    path: &Path,
    content: &[u8],
    rights: Option<Permissions>,
) -> io::Result<NamedTempFile> {
    let folder = match path.parent() {
        Some(folder) if folder.as_os_str().is_empty() => Path::new("."),
        folder => folder.unwrap_or(path),
    };
    let mut prefix = OsString::from(".");
    prefix.push(path.file_name().unwrap_or_default());
    prefix.push(".");
    let mut builder = tempfile::Builder::new();
    builder.prefix(&prefix);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // As any new file: the mask of the user takes away what it takes.
        builder.permissions(Permissions::from_mode(0o666));
    }
    let mut beside = builder.tempfile_in(folder)?;
    if let Some(rights) = rights {
        beside.as_file().set_permissions(rights)?;
    }
    beside.write_all(content)?;
    beside.as_file().sync_all()?;
    Ok(beside)
}

/// Those of a file that may be replaced. None when it is not there.
pub(crate) fn rights_of(path: &Path) -> io::Result<Option<Permissions>> {
    let rights = match fs::metadata(path) {
        Ok(old) => old.permissions(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if rights.readonly() {
        // A rename would not mind.
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "it is read-only",
        ));
    }
    Ok(Some(rights))
}

/// The file as it is on the disk.
#[derive(PartialEq, Eq)]
struct Found {
    /// The real one, when it is a link.
    path: PathBuf,
    text: String,
}

impl Found {
    fn read(folder: &Folder) -> Result<Option<Self>, ProjectError> {
        let path = folder.root().join(FILE);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(ProjectError::Unreadable(error.into())),
            Ok(_) => {}
        }
        // A link that leads out of the folder, or to nothing, is an error from here on.
        let path = folder.locate(&path).map_err(ProjectError::Unreadable)?;
        let bytes = folder.read(&path, MOST_BYTES);
        let bytes = bytes.map_err(ProjectError::Unreadable)?;
        let text = String::from_utf8(bytes)
            .map_err(|_| ProjectError::NotUnderstood("it is not UTF-8".into()))?;
        Ok(Some(Self { path, text }))
    }
}

/// What a table of the file holds: a value for each place, on a line of its own. Each table is read
/// and written without the others: what is wrong in one says nothing of the rest.
trait Values: Default + PartialEq {
    const NAME: &'static str;

    /// How a place that is new is written.
    fn key(place: &str) -> String {
        quoted(place)
    }

    /// In the order they are written.
    fn places(&self) -> impl Iterator<Item = &str>;

    /// The value of a place, as it is written.
    fn written(&self, place: &str) -> Option<String>;

    /// Takes the value of a place, None when it is a table. Else, what it is not.
    fn take(&mut self, place: &str, value: Option<&Value>) -> Result<(), String>;
}

impl Values for Rules {
    const NAME: &'static str = "categories";

    fn places(&self) -> impl Iterator<Item = &str> {
        self.iter().map(|(place, _)| place)
    }

    fn written(&self, place: &str) -> Option<String> {
        self.get(place).map(quoted)
    }

    fn take(&mut self, place: &str, value: Option<&Value>) -> Result<(), String> {
        let category = value.and_then(Value::as_str);
        let category = category.filter(|name| !name.trim().is_empty());
        let category =
            category.ok_or_else(|| format!("the category of \"{place}\" is not a name"))?;
        self.set(place, category);
        Ok(())
    }
}

/// The factors of the sizes.
impl Values for BTreeMap<String, f64> {
    const NAME: &'static str = "scale";

    fn places(&self) -> impl Iterator<Item = &str> {
        self.keys().map(String::as_str)
    }

    fn written(&self, place: &str) -> Option<String> {
        self.get(place).map(f64::to_string)
    }

    fn take(&mut self, place: &str, value: Option<&Value>) -> Result<(), String> {
        let whole = |value: &Value| value.as_integer().map(|number| number as f64);
        let factor = value.and_then(|value| value.as_float().or_else(|| whole(value)));
        let factor = factor.ok_or("not a number").and_then(sizes::factor);
        let factor = factor.map_err(|what| format!("the factor of \"{place}\" is {what}"))?;
        self.insert(place.to_owned(), factor);
        Ok(())
    }
}

/// How the pictures of the models are drawn.
#[derive(Clone, Debug, Default, PartialEq)]
struct Render {
    textures: Option<Filter>,
    /// What another version of Kassets may have written there: it is left as it is. With whether it is
    /// a value, on lines that are known; a key with a dot, or a table below, has none.
    others: BTreeMap<String, bool>,
}

const TEXTURES: &str = "textures";

impl Values for Render {
    const NAME: &'static str = "render";

    /// The names are those of Kassets: nothing in them has to be quoted.
    fn key(place: &str) -> String {
        place.to_owned()
    }

    fn places(&self) -> impl Iterator<Item = &str> {
        let textures = self.textures.map(|_| TEXTURES);
        self.others.keys().map(String::as_str).chain(textures)
    }

    fn written(&self, place: &str) -> Option<String> {
        if place == TEXTURES {
            return self.textures.map(|filter| quoted(filter.name()));
        }
        // The same as before for its lines to be kept, and nothing to write where none is known.
        self.others.get(place)?.then(|| place.to_owned())
    }

    fn take(&mut self, place: &str, value: Option<&Value>) -> Result<(), String> {
        if place != TEXTURES {
            self.others.insert(place.to_owned(), value.is_some());
            return Ok(());
        }
        let said = value.and_then(Value::as_str);
        let filter = Filter::ALL.into_iter().find(|it| Some(it.name()) == said);
        let filter = filter.ok_or(r#"`textures` is neither "smooth" nor "sharp""#)?;
        self.textures = Some(filter);
        Ok(())
    }
}

/// What the text of the file says in one of its tables, and where.
struct Content<T> {
    rules: T,
    /// As it is written, or would be.
    header: String,
    table: Option<Table>,
}

/// Where the table is, in bytes.
struct Table {
    /// The line of its header.
    header: Range<usize>,
    /// In the order of the file.
    entries: Vec<Entry>,
}

/// One rule: a line of its own.
struct Entry {
    place: String,
    line: Range<usize>,
    value: Range<usize>,
}

impl<T: Values> Content<T> {
    fn of(text: &str) -> Result<Self, ProjectError> {
        let document = parsed(text)?;
        let header = format!("[{}]", T::NAME);
        let Some(item) = document.get(T::NAME) else {
            return Ok(Self::without_table(header));
        };
        Self::of_table(text, header, table_of(text, T::NAME, item)?, None)
    }

    fn without_table(header: String) -> Self {
        Self {
            rules: T::default(),
            header,
            table: None,
        }
    }

    /// The lines of a table, whose header is at `at`. One that is `apart` is read by itself.
    fn of_table(
        text: &str,
        header: String,
        (table, at): (&toml_edit::Table, Range<usize>),
        apart: Option<&str>,
    ) -> Result<Self, ProjectError> {
        let mut rules = T::default();
        let mut entries = Vec::new();
        for (place, item) in table.iter().filter(|(place, _)| Some(*place) != apart) {
            let key = table.key(place).and_then(|key| key.span());
            let taken = rules.take(place, item.as_value());
            taken.map_err(|what| not_understood(text, key.clone(), &what))?;
            // A table of its own that is nobody's here: its lines are not touched.
            let Some(value) = item.as_value() else {
                continue;
            };
            let (Some(key), Some(value)) = (key.clone(), value.span()) else {
                let what = format!("\"{place}\" is nowhere in it");
                return Err(not_understood(text, key, &what));
            };
            entries.push(Entry {
                place: place.to_owned(),
                line: line_of(text, key.start..value.end),
                value,
            });
        }
        let table = Table {
            header: line_of(text, at),
            entries,
        };
        Ok(Self {
            rules,
            header,
            table: Some(table),
        })
    }

    /// The text once it holds `rules`.
    fn with(&self, text: &str, rules: &T) -> String {
        let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let entries = self.table.iter().flat_map(|table| &table.entries);
        let there: HashSet<&str> = entries.map(|entry| entry.place.as_str()).collect();
        let new = rules.places().filter(|place| !there.contains(place));
        let new = new.filter_map(|place| Some((place, rule::<T>(place, &rules.written(place)?))));
        let mut new = new.peekable();

        let mut out = text.to_owned();
        let Some(table) = &self.table else {
            // The last line stays as it was, with its end or without: what is taken back leaves
            // the same bytes.
            let closed = text.is_empty() || text.ends_with('\n');
            if !closed {
                out.push_str(end);
            }
            if !text.is_empty() {
                out.push_str(end);
            }
            out.push_str(&self.header);
            for (_, line) in new {
                out.push_str(end);
                out.push_str(&line);
            }
            if closed {
                out.push_str(end);
            }
            return out;
        };

        out.truncate(table.header.end);
        let mut done = table.header.end;
        for entry in &table.entries {
            // Right after the rule before, so that a comment stays over the rule it is about.
            while let Some((_, line)) = new.next_if(|(place, _)| *place < entry.place.as_str()) {
                add_line(&mut out, &line, end);
            }
            out.push_str(&text[done..entry.line.start]);
            done = entry.line.end;
            let line = &text[entry.line.clone()];
            match rules.written(&entry.place) {
                value if value.is_some() && value == self.rules.written(&entry.place) => {
                    out.push_str(line);
                }
                Some(value) => {
                    out.push_str(&text[entry.line.start..entry.value.start]);
                    out.push_str(&value);
                    out.push_str(&text[entry.value.end..entry.line.end]);
                }
                None if line.ends_with('\n') => {}
                None => drop_line_end(&mut out),
            }
        }
        for (_, line) in new {
            add_line(&mut out, &line, end);
        }
        out.push_str(&text[done..]);
        if rules.places().next().is_none() {
            drop_header(&mut out, table.header.clone(), &self.header);
        }
        out
    }
}

fn parsed(text: &str) -> Result<Document<&str>, ProjectError> {
    toml_text::parse(text).map_err(|refused| match refused {
        Refused::NotToml(error) => {
            let what = error.message().lines().collect::<Vec<_>>().join(", ");
            not_understood(text, error.span(), &what)
        }
        refused => ProjectError::NotUnderstood(refused.to_string()),
    })
}

/// A table that is under its header, and where that header is.
fn table_of<'a>(
    text: &str,
    name: &str,
    item: &'a Item,
) -> Result<(&'a toml_edit::Table, Range<usize>), ProjectError> {
    let table = item.as_table().filter(|table| !table.is_dotted());
    let found = table.and_then(|table| Some((table, table.span()?)));
    found.ok_or_else(|| {
        let what = format!("`{name}` is not a table with its header");
        not_understood(text, item.span(), &what)
    })
}

fn not_understood(text: &str, at: Option<Range<usize>>, what: &str) -> ProjectError {
    let before = at.and_then(|at| text.get(..at.start));
    ProjectError::NotUnderstood(match before {
        Some(before) => format!("line {}: {what}", before.matches('\n').count() + 1),
        None => what.to_owned(),
    })
}

/// The whole lines of what is at `at`, the end of the last one included.
fn line_of(text: &str, at: Range<usize>) -> Range<usize> {
    let start = text[..at.start].rfind('\n').map_or(0, |end| end + 1);
    let end = text[at.end..].find('\n');
    start..end.map_or(text.len(), |end| at.end + end + 1)
}

/// After a last line that has no end, the new one has none either.
fn add_line(out: &mut String, line: &str, end: &str) {
    if out.ends_with('\n') {
        out.push_str(line);
        out.push_str(end);
    } else {
        out.push_str(end);
        out.push_str(line);
    }
}

fn drop_line_end(out: &mut String) {
    if out.ends_with('\n') {
        out.pop();
        if out.ends_with('\r') {
            out.pop();
        }
    }
}

/// Takes away the header of a table without rules, and the empty line that was put before it. One
/// with a comment of its own stays.
fn drop_header(out: &mut String, header: Range<usize>, name: &str) {
    // It may have lost its end with the last rule.
    let header = header.start..header.end.min(out.len());
    let line = &out[header.clone()];
    let next = out[header.end..].trim_start_matches([' ', '\t']);
    if line.trim() != name || next.starts_with('#') {
        return;
    }
    let closed = line.ends_with('\n');
    let after = out.split_off(header.end);
    out.truncate(header.start);
    let empty_line = out.lines().next_back() == Some("");
    if empty_line {
        drop_line_end(out);
    }
    if !closed {
        drop_line_end(out);
    }
    let first = after.strip_prefix("\r\n").or(after.strip_prefix('\n'));
    out.push_str(match first {
        Some(rest) if out.is_empty() => rest,
        _ => &after,
    });
}

/// Always written the same way, on one line, whatever the names hold.
fn rule<T: Values>(place: &str, value: &str) -> String {
    format!("{} = {value}", T::key(place))
}

fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => quoted.extend(['\\', c]),
            c if c.is_control() => quoted.push_str(&format!("\\u{:04X}", c as u32)),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::categories::Categories;

    fn rules(rules: &[(&str, &str)]) -> Rules {
        let mut all = Rules::default();
        for (place, category) in rules {
            all.set(place, category);
        }
        all
    }

    /// The text once its rules are those given, then once they are what they were.
    fn there_and_back(text: &str, new: &[(&str, &str)]) -> (String, String) {
        let content = Content::of(text).unwrap();
        let changed = content.with(text, &rules(new));
        let again = Content::<Rules>::of(&changed).unwrap();
        assert_eq!(again.rules, rules(new), "{changed}");
        let back = again.with(&changed, &content.rules);
        (changed, back)
    }

    #[test]
    fn a_table_that_comes_and_goes_leaves_the_same_bytes() {
        for text in [
            "",
            "[views]\nfront = 1",
            "# mine\n[views]\nfront = 1 # yes\n",
            "[views]\r\nfront = 1\r\n",
            "[views]\r\nfront = 1",
            "a = 1\n\n\n",
            "a = 1\n# the end",
        ] {
            let (changed, back) = there_and_back(text, &[("a/", "Seats"), ("b/c.glb", "Lamps")]);
            assert!(changed.starts_with(text), "{changed}");
            assert_eq!(back, text, "{changed:?}");
        }
        let (changed, _) = there_and_back("a = 1\n", &[("a/", "Seats"), ("b/c.glb", "Lamps")]);
        let table = "\n[categories]\n\"a/\" = \"Seats\"\n\"b/c.glb\" = \"Lamps\"\n";
        assert_eq!(changed, format!("a = 1\n{table}"));
    }

    #[test]
    fn a_change_touches_its_own_line_only() {
        let text = "# first\n[categories] # mine\n# the b\n  'b/' = 'Bees' # why\n\n\
                    \"d/\" = \"Dogs\"\n\n# next\n[views]\nz = 1\na = 2\n";
        let (changed, back) = there_and_back(
            text,
            &[
                ("a/", "Ants"),
                ("b/", "Birds"),
                ("c/", "Cats"),
                ("d/", "Dogs"),
            ],
        );
        let expected = "# first\n[categories] # mine\n\"a/\" = \"Ants\"\n# the b\n  \
                        'b/' = \"Birds\" # why\n\"c/\" = \"Cats\"\n\n\
                        \"d/\" = \"Dogs\"\n\n# next\n[views]\nz = 1\na = 2\n";
        assert_eq!(changed, expected);
        assert_eq!(back, text.replace("'Bees'", "\"Bees\""));

        // All that others wrote is still there once no rule is.
        let content = Content::of(text).unwrap();
        let empty = content.with(text, &Rules::default());
        assert_eq!(
            empty,
            "# first\n[categories] # mine\n# the b\n\n\n# next\n[views]\nz = 1\na = 2\n"
        );
    }

    #[test]
    fn a_table_between_others_goes_without_a_hole() {
        let first = "[categories]\n\"a/\" = \"Ants\"\n\n[views]\nz = 1\n";
        let gone = |text| Content::of(text).unwrap().with(text, &Rules::default());
        assert_eq!(gone(first), "[views]\nz = 1\n");
        let second = "[looks]\nb = 1\n\n[categories]\n\"a/\" = \"Ants\"\n\n[views]\nz = 1\n";
        assert_eq!(gone(second), "[looks]\nb = 1\n\n[views]\nz = 1\n");
    }

    #[test]
    fn any_name_is_one_line() {
        let odd = "a\"b\\c\nd\u{1b}\u{7f}é/";
        let (changed, _) = there_and_back("", &[(odd, "Chaises \"du\" fond")]);
        assert_eq!(changed.lines().count(), 2, "{changed}");
        assert!(changed.contains('é'), "{changed}");
    }

    #[test]
    fn what_is_not_a_rule_is_not_understood() {
        for (text, line) in [
            ("a = 1\ncategories = 3\n", "line 2"),
            ("a =\n", "line 1"),
            ("categories.\"a/\" = \"Seats\"\n", ""),
            ("[[categories]]\n\"a/\" = \"Seats\"\n", ""),
            ("[categories]\n\"a/\" = \"Seats\"\n\"b/\" = 3\n", "line 3"),
            ("[categories]\n\"a/\" = \" \"\n", "line 2"),
            ("[categories.a]\nb = \"Seats\"\n", ""),
        ] {
            let error = Content::<Rules>::of(text).err().expect(text).to_string();
            assert!(error.contains(line), "{text}: {error}");
        }
    }

    #[test]
    fn a_factor_has_its_line_and_touches_no_other() {
        let text = "[scale] # mine\n\"a/\" = 1_00.0 # why\n\n[categories]\n\"a/\" = 3\n";
        let content = Content::<BTreeMap<String, f64>>::of(text).unwrap();
        let factors = [("a/", 100.0), ("a/b.glb", 0.000_001), ("c/", 2.54)];
        let mut factors: BTreeMap<_, _> = factors.map(|(at, by)| (at.to_owned(), by)).into();
        let changed = content.with(text, &factors);
        assert_eq!(
            changed,
            "[scale] # mine\n\"a/\" = 1_00.0 # why\n\"a/b.glb\" = 0.000001\n\"c/\" = 2.54\n\n\
             [categories]\n\"a/\" = 3\n"
        );
        factors.insert("a/".to_owned(), 0.5);
        let changed = content.with(text, &factors);
        assert!(changed.contains("\"a/\" = 0.5 # why\n"), "{changed}");
    }

    #[test]
    fn what_the_project_says_of_textures_is_one_line() {
        let said = |text: &str| Content::<Render>::of(text);
        let with = |text: &str, textures: Option<Filter>| {
            let content = said(text).unwrap();
            let others = content.rules.others.clone();
            content.with(text, &Render { textures, others })
        };
        let sharp = Some(Filter::Sharp);
        assert_eq!(with("", sharp), "[render]\ntextures = \"sharp\"\n");
        for text in [
            "",
            "[scale]\n\"a/\" = 2\n",
            "[render]\nlater = 1 # of another version\n\n[scale]\n\"a/\" = 2\n",
            "[render]\nwide.b = 1\nzoom = [\n  1,\n  2,\n]\n",
            "[render]\nlater = 1\n\n[render.below]\ntextures = 3\n",
            // Nothing there is a line that Kassets knows: its header stays with it.
            "[scale]\n\"a/\" = 2\n\n[render]\nwide.b = 1\n",
        ] {
            let changed = with(text, sharp);
            assert_eq!(said(&changed).unwrap().rules.textures, sharp, "{changed}");
            assert_eq!(with(&changed, None), text, "{changed}");
        }
        let text = "[render] # mine\n  textures = 'smooth' # why\nlater = 1\n";
        assert_eq!(
            with(text, sharp),
            text.replace("'smooth'", "\"sharp\""),
            "a change touches its value only"
        );
        for (text, line) in [
            ("[render]\ntextures = \"Sharp\"\n", "line 2"),
            ("a = 1\n\n[render]\ntextures = true\n", "line 4"),
            ("[render.textures]\na = 1\n", ""),
            ("render = 3\n", "line 1"),
        ] {
            let error = said(text).err().expect(text).to_string();
            assert!(error.contains(line), "{text}: {error}");
        }
    }

    #[test]
    fn a_change_made_elsewhere_is_not_lost() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let file = home.path().join(FILE);
        let models = vec![PathBuf::from("chairs/a.glb"), PathBuf::from("lamps/b.glb")];
        let categories = Categories::new(folder.root(), models, Rules::default());
        let change = categories.rename("Chairs", "Seats").unwrap();

        // Between the two readings, someone else writes the file for the first time.
        let mut first = true;
        let kept = keep_while(&folder, &change, || {
            if std::mem::take(&mut first) {
                fs::write(&file, "[categories]\n\"lamps/\" = \"Lights\"\n").unwrap();
            }
        });
        let both = rules(&[("chairs/", "Seats"), ("lamps/", "Lights")]);
        assert_eq!(kept.unwrap().rules, both);
        assert_eq!(read(&folder).unwrap(), both);

        // Taken back, it leaves alone what was written since for the same folder.
        fs::write(&file, "[categories]\n\"chairs/\" = \"Benches\"\n").unwrap();
        let kept = keep(&folder, &change.undo()).unwrap();
        assert_eq!(kept.done, Done::Unchanged);
        assert_eq!(kept.rules, rules(&[("chairs/", "Benches")]));

        // Someone who never stops is said, and nothing is left beside.
        let mut size = 0;
        fs::remove_file(&file).unwrap();
        let busy = keep_while(&folder, &change, || {
            size += 1;
            fs::write(&file, format!("a = {size}\n")).unwrap();
        });
        assert!(matches!(busy, Err(ProjectError::Busy)), "{busy:?}");
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
    }
}
