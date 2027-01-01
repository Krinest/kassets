//! What a project keeps of the files it exported: a record for each, in `kassets/exports/`, that says
//! what the file was made from. `docs/scripts.md` says what one holds.
//!
//! An export is out of date when the number of all that went in it is another one. That is told from the
//! files alone: no script is run, and no date is looked at.
//!
//! All of it asks the disk, and is for the background.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf, absolute};
use std::time::SystemTime;
use std::{fmt, mem, str};

use toml_edit::{Array, Item, Value};
use unicode_normalization::UnicodeNormalization;

use crate::by_hand::{self, is_by_hand, without_meant};
use crate::changes::text::{self, Read, TextError};
use crate::changes::{Changes, Choices};
use crate::content::{self, Number};
use crate::folder::{FolderError, read_at_most};
use crate::glb::disk::{Document, folder_of};
use crate::glb::{self, WriteError};
use crate::kept::{self, Files};
use crate::model::Volumes;
use crate::motions::Clip;
use crate::own_file::refusal;
use crate::project::Exported;
use crate::rewrite::{self, Step, Stopped, Why};
use crate::scripts::is_script;
use crate::solids::Detail;
use crate::variants::{VARIANTS, Variant, VariantError, Variants};
use crate::{Folder, Limits, Model, fbx, has_extension, is_fbx, is_model, project, trials};

pub use crate::kept::KeptError;

/// From the root of the project.
pub const EXPORTS: &str = "kassets/exports";

/// The version of what makes the files: the shapes, the changes put on them and the writing. It goes in
/// the number of each export, so raising it makes all of them out of date. It is raised when the same
/// script gives another file, and only then: two tests hold it to what is made, in `tests/solids.rs` and
/// `tests/exports.rs`.
pub const MADE_BY: u32 = 6;

const FILE: &str = "file";
const SCRIPT: &str = "script";
const VARIANT: &str = "variant";
const DETAIL: &str = "detail";
const MADE: &str = "made";
const CONTENT: &str = "content";
const SIZE: &str = "size";
const SOURCES: &str = "sources";
const PICTURES: &str = "pictures";
/// What a record of before 1.5 held: the names of the parts, each once.
const PARTS: &str = "parts";
const PART_PATHS: &str = "part_paths";
/// What a beta of 1.2 wrote for an export in pieces, which is no longer made.
const PIECES: &str = "pieces";

/// Where the pictures of an FBX are, beside it, in the folder of the models.
const TEXTURES: &str = "textures";

/// What the folder that a table names is called in an error.
const MODELS: &str = "the folder of the models";

const FINE: &str = "fine";
const LIGHT: &str = "light";

/// A record: some ten thousand paths.
const MOST_BYTES: usize = 1 << 20;
/// All the records of a project, which are held together.
const MOST_IN_ALL: usize = 64 << 20;

/// The exports of the project the opened folder is in.
#[derive(Clone, Debug)]
pub struct Exports {
    project: Folder,
    files: Files,
    /// The root of the project, and the opened folder.
    root: String,
    opened: String,
    /// Where the models that nobody names go, when the project says it, or why it cannot be.
    models: Result<Option<Models>, String>,
    /// The format of those models.
    is_fbx: bool,
    /// How every file of the project holds its volumes. Not when the table is not understood: none is
    /// then said out of date for it, nor written again without them.
    volumes: Result<Volumes, String>,
}

/// The folder of the models of a project.
#[derive(Clone, Debug)]
struct Models {
    /// As a record says it: from the root of the project, with `/`, and `..` when it is out of it.
    said: String,
    /// Its whole path, without `..` and through no link.
    whole: PathBuf,
    is_out: bool,
}

/// An export, as its record says it.
#[derive(Clone, Debug)]
pub struct Export {
    /// The name of its record, without `.toml`: what tells it from the others.
    pub record: String,
    /// Where it was written. Like all the paths here, it goes from the root of the project, with `/`
    /// between the folders, and does not leave it, but for the folder of the models: when that is out of
    /// the project, its path starts with `..`.
    pub file: String,
    pub script: String,
    /// The name of the file of its variant, without `.toml`.
    pub variant: Option<String>,
    /// Those that were given beside the variant.
    pub settings: Choices,
    pub detail: Detail,
    /// The number of all that went in.
    made: String,
    /// The one of the file that was written.
    content: String,
    size: Option<u64>,
    sources: BTreeSet<String>,
    /// Those that are beside the file, from its folder. They are looked for where the file is now.
    pictures: BTreeSet<String>,
    /// The names of the parts that were written, in a record of before 1.5. None in one of 1.1.
    parts: Option<BTreeSet<String>>,
    /// The paths of the parts that have a name, as an engine finds them. None in a record of before 1.5.
    paths: Option<BTreeSet<String>>,
    bytes: Vec<u8>,
}

impl Export {
    /// Its record, from the root of the project.
    pub fn record_path(&self) -> String {
        format!("{EXPORTS}/{}.toml", self.record)
    }
}

/// The records of a project.
#[derive(Debug, Default)]
pub struct Listed {
    /// By file.
    pub exports: Vec<Export>,
    /// Those that are not understood, by path, and why.
    pub unread: Vec<(PathBuf, KeptError)>,
    /// There are too many: some were not seen.
    pub cut: bool,
}

/// What there is to say of an export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// Whether it would be made the same now, and its pictures are there. Else, why nobody can tell.
    pub is_current: Result<bool, String>,
    pub place: Place,
}

/// Where the file of an export is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Where the record says, as it was written.
    There,
    /// There is a file there, which is not the one that was written.
    Changed,
    /// It is nowhere else than there.
    Moved(String),
    /// Each of these holds what was written: which one it is, nobody can tell.
    Several(Vec<String>),
    /// No file of the project holds it.
    Gone,
}

/// Files that are as they were exported, each with its script: whole paths.
pub type Filed = BTreeMap<PathBuf, PathBuf>;

/// The numbers of the files that were read, by their real paths. One is not read again as long as it has
/// the same size and the same date.
#[derive(Debug, Default)]
pub struct Numbers(HashMap<PathBuf, (Stamp, String)>);

type Stamp = (u64, Option<SystemTime>);

impl Numbers {
    /// Something wrote this file: its date may be the same.
    pub fn forget(&mut self, file: &Path) {
        self.0.remove(file);
    }

    /// The one of a file, by its real path. It is read when it is not known as it is now.
    pub(crate) fn of(&mut self, file: &Path) -> io::Result<String> {
        // Before it is read: one that changes meanwhile has another.
        let about = fs::metadata(file)?;
        let stamp = (about.len(), about.modified().ok());
        if let Some((_, number)) = self.0.get(file).filter(|(before, _)| *before == stamp) {
            return Ok(number.clone());
        }
        let number = content::of_file(file)?;
        self.0.insert(file.to_owned(), (stamp, number.clone()));
        Ok(number)
    }
}

/// What a model was made from.
#[derive(Debug)]
pub struct Inputs<'a> {
    /// The real path of the script.
    pub script: &'a Path,
    pub variant: Option<&'a Variant>,
    /// The settings that were given beside the variant.
    pub settings: &'a Choices,
    pub detail: Detail,
    /// The whole paths of the files the script went through, those it did not find included.
    pub files: &'a [PathBuf],
}

/// The same, numbered.
#[derive(Clone, Debug)]
pub struct Origin {
    script: String,
    variant: Option<String>,
    settings: Choices,
    detail: Detail,
    sources: BTreeSet<String>,
    made: String,
    /// The pictures of the variant that are not in the project. Nothing will tell that they changed.
    pub elsewhere: BTreeSet<String>,
}

impl Origin {
    /// Whether what they are made of was the same when each was numbered.
    pub fn is_as(&self, other: &Self) -> bool {
        self.made == other.made
    }
}

/// What was done of an export.
#[derive(Debug)]
pub struct Written {
    pub export: Export,
    /// Whether the file and its record were as they are already.
    pub is_unchanged: bool,
    /// What the file does not hold as the model does, one sentence each.
    pub lost: Vec<String>,
    pub undo: Undo,
    /// The paths of the parts that the file of before had and this one has not: what an engine added to
    /// them has nothing left to hold to. Those of a record of before 1.5 are their names, each once.
    /// Empty when its record did not say them.
    pub parts_gone: Vec<String>,
}

/// What it takes to put the disk back as it was before some exports. It holds what was in their files,
/// and what is there now.
#[derive(Clone, Debug, Default)]
pub struct Undo {
    steps: Vec<Step>,
    /// Those that were made for it, the outer ones first.
    folders: Vec<PathBuf>,
}

impl Undo {
    /// Adds what was done after it: both are taken back together.
    pub fn then(&mut self, later: Self) {
        for step in later.steps {
            match self.steps.iter_mut().find(|it| it.path == step.path) {
                Some(before) => before.after = step.after,
                None => self.steps.push(step),
            }
        }
        self.folders.extend(later.folders);
    }

    /// Nothing was written.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The bytes it holds.
    pub fn size(&self) -> usize {
        let held = self.steps.iter().flat_map(|it| [&it.before, &it.after]);
        held.flatten().map(Vec::len).sum()
    }
}

/// Why an export is not written. What is on the disk is as it was, but for what [`Self::Stopped`] says.
#[derive(Debug)]
pub enum ExportError {
    Kept(KeptError),
    Model(WriteError),
    /// The file ends neither with `.glb` nor with `.fbx`.
    Format(String),
    /// Where the project puts its models cannot be, and why.
    Models(String),
    /// These two scripts, from the root of the project, would have their models in one folder.
    Same(String, String),
    /// Its folder is not there.
    Folder(PathBuf, io::Error),
    /// The file is the export of something else, or was made with other settings.
    Taken(Box<Export>),
    /// The file is no export of this project.
    Foreign(String),
    /// Something else has written the file since it was exported.
    NotAsWritten(String),
    /// A picture that is to be beside the file is there, and is not what was written.
    Picture(String),
    /// Another file has the same name but for its case: many disks hold only one of them.
    Case(String),
    /// Several records say the same file.
    Twice(String),
    /// This record says the file, or may say it, and is of a later version.
    Later(String, i64),
    /// There are too many records to know which file is the export of what.
    TooMany,
    /// What went in cannot be read.
    Source(String, io::Error),
    Stopped(Stopping),
}

/// What stopped the writing of the file and of its record.
#[derive(Debug)]
pub struct Stopping {
    pub path: PathBuf,
    /// None when something else has written it meanwhile.
    pub error: Option<io::Error>,
    /// What could not be put back as it was.
    pub left: Vec<PathBuf>,
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kept(error) => error.fmt(f),
            Self::Model(error) => error.fmt(f),
            Self::Format(_) => {
                f.write_str("only GLB and FBX are written: the name ends with .glb or .fbx")
            }
            Self::Models(why) => f.write_str(why),
            Self::Same(one, other) => write!(
                f,
                "{one} and {other} would have their models in one folder, letter case aside: one of \
                 them is to be renamed"
            ),
            Self::Folder(path, error) => write!(f, "the folder {}: {error}", path.display()),
            Self::Taken(by) => {
                write!(f, "it is the export of {}", by.script)?;
                if let Some(variant) = &by.variant {
                    write!(f, " with the variant {variant}.toml")?;
                }
                if !by.settings.is_empty() {
                    f.write_str(" with other settings")?;
                }
                write!(f, ", as {} says", by.record_path())
            }
            Self::Foreign(_) => {
                f.write_str("it is there already, and is no export of this project: it is left")
            }
            Self::NotAsWritten(_) => f.write_str(
                "something else has written it since it was exported: it is left. Take it away for \
                 it to be exported again",
            ),
            Self::Picture(path) => write!(
                f,
                "its picture {path} is there already, and is not the one that was written: it is \
                 left. Take it away for the file to be exported"
            ),
            Self::Case(there) => write!(
                f,
                "{there} has the same name but for its case, and many disks hold only one of them"
            ),
            Self::Twice(_) => {
                write!(f, "several records of {EXPORTS} say this file: keep one")
            }
            Self::Later(record, version) => {
                write!(f, "{record}, its record, is {}", text::later(*version))
            }
            Self::TooMany => write!(f, "there are too many records in {EXPORTS}"),
            Self::Source(path, error) => write!(f, "{path}, which it is made from: {error}"),
            Self::Stopped(stopping) => {
                write!(f, "{}: ", stopping.path.display())?;
                match &stopping.error {
                    Some(error) => write!(f, "it cannot be written: {}", refusal(error))?,
                    None => f.write_str("it was changed by something else")?,
                }
                for left in &stopping.left {
                    write!(f, ". {} could not be put back", left.display())?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ExportError {}

impl From<KeptError> for ExportError {
    fn from(error: KeptError) -> Self {
        Self::Kept(error)
    }
}

impl From<TextError> for ExportError {
    fn from(error: TextError) -> Self {
        Self::Kept(error.into())
    }
}

impl From<Stopped> for ExportError {
    fn from(stopped: Stopped) -> Self {
        Self::Stopped(Stopping {
            path: stopped.path,
            error: match stopped.why {
                Why::Changed => None,
                Why::Io(error) => Some(error),
            },
            left: stopped.left,
        })
    }
}

/// The word of a detail, in a record and in the name of a file.
pub fn detail_word(detail: Detail) -> &'static str {
    match detail {
        Detail::Fine => FINE,
        Detail::Light => LIGHT,
    }
}

/// Refuses a name whose format is not written.
pub fn check_format(file: &Path) -> Result<(), ExportError> {
    if ["glb", "fbx"].iter().any(|end| has_extension(file, end)) {
        Ok(())
    } else {
        Err(ExportError::Format(file.to_string_lossy().into_owned()))
    }
}

/// What an export puts on the disk. The paths go from the folder of its file.
struct Out {
    bytes: Vec<u8>,
    /// Their names hold a number of their content: they are never written over.
    pictures: Vec<(String, Vec<u8>)>,
    /// The names of its parts, as they are written.
    names: BTreeSet<String>,
    /// The paths of those that have a name.
    paths: BTreeSet<String>,
    lost: Vec<String>,
}

/// A model as an export writes it: the files beside it, by their names, and its clips.
pub type ToWrite<'a> = (&'a Model, &'a [(String, Vec<u8>)], &'a [Clip]);

impl Out {
    /// `pictures` is the folder of those of an FBX, beside it, where the files of `beside` go too.
    fn of_model(
        file: &Path,
        (model, more, clips): ToWrite<'_>,
        pictures: &str,
        volumes: Volumes,
    ) -> Result<Self, ExportError> {
        check_format(file)?;
        if volumes == Volumes::Meshes
            && let Some((_, what)) = model.same_volumes()
        {
            return Err(ExportError::Model(WriteError::Model(what)));
        }
        let made = if is_fbx(file) {
            fbx::document(model, pictures, volumes, clips)
        } else {
            glb::document(model, volumes, clips)
        };
        let Document {
            bytes,
            beside,
            lost,
        } = made.map_err(ExportError::Model)?;
        let mut beside = beside;
        for (name, bytes) in more {
            if beside.iter().all(|(known, _)| known != name) {
                beside.push((name.clone(), bytes.clone()));
            }
        }
        let beside = beside.into_iter();
        let beside = beside.map(|(name, bytes)| (format!("{pictures}/{name}"), bytes));
        // The writers keep the names as they are, those that two parts share too.
        let named = model.parts.iter().enumerate();
        let named = named.filter(|(_, part)| !part.name.is_empty());
        Ok(Self {
            bytes,
            pictures: beside.collect(),
            names: named.clone().map(|(_, part)| part.name.clone()).collect(),
            paths: named.map(|(at, _)| model.part_path(at)).collect(),
            lost,
        })
    }
}

impl Exports {
    /// Those of the project the opened folder is in: see [`project::root_of`]. Nothing is written.
    pub fn of(opened: &Folder) -> Result<Self, KeptError> {
        let project = project::open(opened)?;
        let whole = |folder: &Folder| folder.root().to_str().map(str::to_owned);
        let (models, is_fbx, volumes) = match project::exported(&project) {
            Ok(Exported {
                models,
                is_fbx,
                volumes,
            }) => {
                let models = models.map(|it| models_at(project.root(), MODELS, &it));
                (models.transpose(), is_fbx, Ok(volumes))
            }
            Err(error) => {
                let why = format!("{}: {error}", project::FILE);
                (Err(why.clone()), false, Err(why))
            }
        };
        Ok(Self {
            root: whole(&project).ok_or(KeptError::NotUtf8)?,
            opened: whole(opened).ok_or(KeptError::NotUtf8)?,
            files: Files::new(project.root(), EXPORTS, "export"),
            project,
            models,
            is_fbx,
            volumes,
        })
    }

    /// The root of the project.
    pub fn root(&self) -> &Path {
        self.project.root()
    }

    /// How the project says its files hold the volumes, or why nobody can tell.
    pub fn volumes(&self) -> Result<Volumes, String> {
        self.volumes.clone()
    }

    /// How the file of a model holds its volumes. When the table is not understood, one that has some is
    /// not written: as points, they would be lost.
    pub fn volumes_of(&self, model: &Model) -> Result<Volumes, ExportError> {
        match &self.volumes {
            Ok(volumes) => Ok(*volumes),
            Err(why) if model.parts.iter().any(|it| it.volume.is_some()) => {
                let why = format!("{why}: its volumes would be points, and it is not written");
                Err(ExportError::Models(why))
            }
            Err(_) => Ok(Volumes::default()),
        }
    }

    /// The whole path of a file that a record says: from the root of the project, or in the folder of
    /// the models when that is out of it.
    pub fn whole(&self, file: &str) -> PathBuf {
        match self.out_in_models(file) {
            Some((models, rest)) => models.whole.join(rest),
            None => self.root().join(file),
        }
    }

    /// The folder of the models, when it is out of the project, and the rest of the path of one of its
    /// files.
    fn out_in_models<'a>(&self, file: &'a str) -> Option<(&Models, &'a str)> {
        let models = self.models.as_ref().ok()?.as_ref()?;
        let rest = file.strip_prefix(&models.said)?.strip_prefix('/')?;
        models.is_out.then_some((models, rest))
    }

    /// How the folder of the models is said in a record, when it is out of the project: what the
    /// records may name out of it.
    fn out(&self) -> Option<&str> {
        let models = self.models.as_ref().ok()?.as_ref()?;
        models.is_out.then_some(models.said.as_str())
    }

    /// Whether a file, as a record says it, is in the folder of the models.
    fn is_in_models(&self, file: &str) -> bool {
        let models = self.models.as_ref().ok().and_then(Option::as_ref);
        let rest = models.and_then(|it| file.strip_prefix(&it.said)?.strip_prefix('/'));
        rest.is_some()
    }

    /// The numbers of the files that the records say.
    fn contents(&self) -> Contents<'_> {
        Contents::of(
            &self.project,
            self.models.as_ref().ok().and_then(Option::as_ref),
        )
    }

    /// All those of the project.
    pub fn list(&self) -> Result<Listed, KeptError> {
        let (mut paths, cut) = self.files.paths()?;
        paths.sort();
        let mut listed = Listed {
            cut,
            ..Listed::default()
        };
        let mut held = 0;
        for path in paths {
            if held > MOST_IN_ALL {
                listed.cut = true;
                break;
            }
            let read = kept::file_at(&path).and_then(|record| {
                let bytes = self.files.bytes_of(record)?;
                held += bytes.len();
                Ok(understood(record, bytes, self.out())?)
            });
            match read {
                Ok(export) => listed.exports.push(export),
                // Removed meanwhile.
                Err(KeptError::NotThere) => {}
                Err(why) => listed.unread.push((path, why)),
            }
        }
        listed.exports.sort_by(|a, b| {
            let [a, b] = [a, b].map(|it| (&it.file, &it.record));
            a.cmp(&b)
        });
        Ok(listed)
    }

    /// What there is to say of each export of a list, in its order. Nothing is run nor written.
    pub fn check(&self, listed: &Listed) -> Vec<Checked> {
        self.check_with(listed, &mut Numbers::default())
    }

    /// The same, for who looks again and again: a file that was read before is not read again as long
    /// as it has the same size and the same date, as [`Exports::filed`] does.
    pub fn check_with(&self, listed: &Listed, numbers: &mut Numbers) -> Vec<Checked> {
        let mut contents = Contents {
            before: mem::take(numbers),
            ..self.contents()
        };
        let all: Vec<&Export> = listed.exports.iter().collect();
        let checked = self.look_at(&all, &mut contents);
        let (current, mut places): (Vec<_>, Vec<_>) = checked
            .into_iter()
            .map(|it| (it.is_current, it.place))
            .unzip();
        self.find_moved(listed, &mut places, &mut contents);
        // Those of the files that are no longer looked at go.
        *numbers = contents.read;
        let checked = current.into_iter().zip(places).zip(&listed.exports);
        checked
            .map(|((is_current, place), export)| {
                let checked = Checked { is_current, place };
                self.with_pictures(export, checked)
            })
            .collect()
    }

    /// The files that are the exports of a script, and need not be shown beside it: each is as it was
    /// written, where its record says or where it was moved. Not one that several records say, nor one of
    /// several that are the same: whose it is, nobody can tell.
    pub fn filed(&self, listed: &Listed, numbers: &mut Numbers) -> Filed {
        let mut contents = Contents {
            before: mem::take(numbers),
            ..self.contents()
        };
        let places = listed.exports.iter();
        let places = places.map(|export| self.place_of(export, &mut contents));
        let mut places: Vec<Place> = places.collect();
        self.find_moved(listed, &mut places, &mut contents);
        // Those of the files that are no longer looked at go.
        *numbers = contents.read;
        self.one_by_one(listed, &places)
    }

    /// The same at a glance, for who cannot wait: no file is read, and one of the right size is taken for
    /// the one that was written.
    pub fn filed_by_size(&self, listed: &Listed) -> Filed {
        let places = listed.exports.iter().map(|export| {
            let known = fs::symlink_metadata(self.whole(&export.file));
            let is_it = known.is_ok_and(|known| {
                known.is_file() && export.size.is_none_or(|size| size == known.len())
            });
            if is_it { Place::There } else { Place::Changed }
        });
        self.one_by_one(listed, &places.collect::<Vec<_>>())
    }

    fn one_by_one(&self, listed: &Listed, places: &[Place]) -> Filed {
        // Without a script when it is not sure.
        let mut found: HashMap<String, Option<&str>> = HashMap::new();
        for (export, place) in listed.exports.iter().zip(places) {
            let (file, script) = match place {
                Place::There => (&export.file, Some(&*export.script)),
                Place::Moved(to) => (to, Some(&*export.script)),
                Place::Changed | Place::Several(_) | Place::Gone => (&export.file, None),
            };
            let known = found.entry(file.to_owned());
            known.and_modify(|it| *it = None).or_insert(script);
        }
        let found = found.into_iter();
        found
            .filter_map(|(file, script)| Some((self.whole(&file), self.whole(script?))))
            .collect()
    }

    /// The same for those of one script, which is a path of the project. What went in the others is not
    /// read, unless a file has to be looked for: it may be the one of another export.
    pub fn check_of(&self, listed: &Listed, script: &str) -> Vec<(Export, Checked)> {
        let mut contents = self.contents();
        let is_of_it = |export: &&Export| export.script == script;
        let mine: Vec<&Export> = listed.exports.iter().filter(is_of_it).collect();
        let checked = self.look_at(&mine, &mut contents);
        if checked.iter().any(|it| it.place == Place::Gone) {
            let all = listed.exports.iter().zip(self.check(listed));
            let mine = all.filter(|(export, _)| is_of_it(export));
            return mine.map(|(export, it)| (export.clone(), it)).collect();
        }
        let mine = mine.into_iter().zip(checked);
        mine.map(|(export, it)| {
            let it = self.with_pictures(export, it);
            (export.clone(), it)
        })
        .collect()
    }

    /// An export that lacks one of its pictures is to be made again. They are looked for beside the
    /// file, wherever it is now.
    fn with_pictures(&self, export: &Export, checked: Checked) -> Checked {
        let file = match &checked.place {
            Place::There => &export.file,
            Place::Moved(to) => to,
            Place::Changed | Place::Several(_) | Place::Gone => return checked,
        };
        let file = self.whole(file);
        let is_whole = export
            .pictures
            .iter()
            .all(|it| file.with_file_name(it).is_file());
        match checked.is_current {
            Ok(true) if !is_whole => Checked {
                is_current: Ok(false),
                ..checked
            },
            _ => checked,
        }
    }

    /// All but where a file went that is not in its place.
    fn look_at(&self, exports: &[&Export], contents: &mut Contents) -> Vec<Checked> {
        let variants = Variants::of(&self.project);
        let mut checked = Vec::new();
        for export in exports {
            checked.push(Checked {
                is_current: self.is_current(export, &variants, contents),
                place: self.place_of(export, contents),
            });
        }
        checked
    }

    fn is_current(
        &self,
        export: &Export,
        variants: &Result<Variants, VariantError>,
        contents: &mut Contents,
    ) -> Result<bool, String> {
        let script = self.project.locate(&self.whole(&export.script));
        let script = script.map_err(|error| format!("the script {}: {error}", export.script))?;
        let number = match &export.variant {
            None => None,
            Some(file) => {
                let said = |what: String| format!("the variant {file}.toml: {what}");
                let variants = variants.as_ref().map_err(|error| said(error.to_string()))?;
                let variant = variants.open(file).map_err(|why| said(why.to_string()))?;
                let model = self.project.locate(&variant.model);
                if model.ok().as_ref() != Some(&script) {
                    return Err(said(format!("it is not one of {}", export.script)));
                }
                Some(variant.number)
            }
        };
        let made = made(
            contents,
            number.as_deref(),
            &export.settings,
            export.detail,
            &export.sources,
            self.volumes.clone()?,
        );
        match made {
            Ok(made) => Ok(made == export.made),
            Err((path, error)) => Err(format!("{path}: {error}")),
        }
    }

    fn place_of(&self, export: &Export, contents: &mut Contents) -> Place {
        let path = self.whole(&export.file);
        let known = match fs::symlink_metadata(&path) {
            Ok(known) => known,
            Err(error) => match FolderError::from(error) {
                FolderError::NotFound => return Place::Gone,
                _ => return Place::Changed,
            },
        };
        // What a link leads to is not what was written there.
        let is_real = known.is_file() && fs::canonicalize(&path).is_ok_and(|real| real == path);
        let is_same = is_real
            && export.size.is_none_or(|size| size == known.len())
            && contents
                .number(&export.file)
                .is_ok_and(|number| number.as_ref() == Some(&export.content));
        if is_same {
            Place::There
        } else {
            Place::Changed
        }
    }

    /// Looks for the files that are not where they were, all of them at once. Those of the same size are
    /// read, and nothing else. When some of the project cannot be seen, nothing is found: another one may
    /// be there.
    fn find_moved(&self, listed: &Listed, places: &mut [Place], contents: &mut Contents) {
        if !places.contains(&Place::Gone) {
            return;
        }
        let all = listed.exports.iter().zip(&*places);
        let sizes: HashSet<u64> = all
            .clone()
            .filter(|(_, place)| **place == Place::Gone)
            .filter_map(|(export, _)| export.size)
            .collect();
        // The one of another export is not this one.
        let known: HashSet<&str> = all
            .filter(|(_, place)| **place == Place::There)
            .map(|(export, _)| export.file.as_str())
            .collect();
        if sizes.is_empty() {
            return;
        }
        let mut folders = vec![(self.project.listed_again(), None)];
        // People move files in an engine: one may be in the folder of the models, out of the project.
        let models = self.models.as_ref().ok().and_then(Option::as_ref);
        if let Some(models) = models.filter(|it| it.is_out) {
            let (entries, depth) = self.project.search_limits();
            if let Ok(folder) = Folder::open(&models.whole) {
                folders.push((folder.searching_at_most(entries, depth), Some(models)));
            }
        }
        let mut found: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (folder, out) in folders {
            let listed = folder.models();
            if listed.cut || !listed.unread.is_empty() {
                return;
            }
            for model in listed.files.iter().filter(|it| check_format(it).is_ok()) {
                // One that a link leads to is there twice.
                let Ok(real) = folder.locate(model) else {
                    continue;
                };
                let is_of_size = fs::metadata(&real).is_ok_and(|it| sizes.contains(&it.len()));
                let file = match out {
                    None => kept::path_in(self.root(), &real),
                    Some(models) => kept::path_in(&models.whole, &real)
                        .map(|it| format!("{}/{it}", models.said)),
                };
                let Some(file) = file.filter(|_| is_of_size) else {
                    continue;
                };
                if known.contains(file.as_str()) {
                    continue;
                }
                if let Ok(Some(number)) = contents.number(&file) {
                    found.entry(number).or_default().insert(file);
                }
            }
        }
        for (export, place) in listed.exports.iter().zip(places) {
            if *place != Place::Gone || export.size.is_none() {
                continue;
            }
            let files = found.get(&export.content).into_iter().flatten();
            let files: Vec<String> = files.cloned().collect();
            *place = match <[String; 1]>::try_from(files) {
                Ok([file]) => Place::Moved(file),
                Err(files) if files.is_empty() => Place::Gone,
                Err(files) => Place::Several(files),
            };
        }
    }

    /// What a model that was just made from a script came from. What it was made from is read here: it
    /// is to be called as soon as the script has run, and before its pictures are read. A change that
    /// comes later is then seen.
    pub fn origin(&self, inputs: &Inputs) -> Result<Origin, ExportError> {
        let mut sources = BTreeSet::new();
        for file in inputs
            .files
            .iter()
            .map(PathBuf::as_path)
            .chain([inputs.script])
        {
            let file = kept::path_in(self.root(), file).ok_or(KeptError::NotUtf8)?;
            sources.insert(file);
        }
        let mut elsewhere = BTreeSet::new();
        if let Some(variant) = inputs.variant {
            let changes = variant.changes.rebased(&self.opened, &self.root);
            for file in changes.pictures() {
                let into = if file.is_elsewhere() {
                    &mut elsewhere
                } else {
                    &mut sources
                };
                into.insert(file.path().to_owned());
            }
        }
        let made = made(
            &mut self.contents(),
            inputs.variant.map(|it| it.number.as_str()),
            inputs.settings,
            inputs.detail,
            &sources,
            // A model without volumes is written whatever the table says of them: see `write`.
            self.volumes.clone().unwrap_or_default(),
        );
        Ok(Origin {
            script: kept::path_in(self.root(), inputs.script).ok_or(KeptError::NotUtf8)?,
            variant: inputs.variant.map(|it| it.file.clone()),
            settings: inputs.settings.clone(),
            detail: inputs.detail,
            made: made.map_err(|(path, error)| ExportError::Source(path, error))?,
            sources,
            elsewhere,
        })
    }

    /// Where a script is exported when nothing else is said: beside it, `chair.glb`, or
    /// `chair-meeting-room-light.glb`. When the project says where its models go, in a folder of its
    /// own there, after the folders of the scripts: `<models>/parts/Tyre/Tyre.fbx`. The format is the one
    /// the project says, or GLB.
    pub fn default_file(
        &self,
        script: &Path,
        variant: Option<&Variant>,
        detail: Detail,
    ) -> Result<String, ExportError> {
        let name = self.default_name(script, variant, detail)?;
        let models = self
            .models
            .as_ref()
            .map_err(|why| ExportError::Models(why.clone()))?;
        let Some(models) = models else {
            let file = script.with_file_name(name);
            return Ok(kept::path_in(self.root(), &file).ok_or(KeptError::NotUtf8)?);
        };
        let listed = self.project.listed_again().models_and_scripts().files;
        let scripts: Vec<&PathBuf> = listed.iter().filter(|it| is_script(it)).collect();
        // A folder that has a script of its name takes the spelling of that script, for all that is
        // in it: two spellings would be two folders on one disk, and one on another.
        let mut spellings = HashMap::new();
        for other in &scripts {
            let path = kept::path_in(self.root(), other).unwrap_or_default();
            let (Some((folder, _)), Ok(name)) = (path.rsplit_once('/'), kept::file_at(other))
            else {
                continue;
            };
            let last = folder.rsplit('/').next().unwrap_or_default();
            if one_case(last) == one_case(name) {
                spellings.insert(folder.to_owned(), name.to_owned());
            }
        }
        let folder = self.model_folder(script, &spellings)?;
        let one = one_case(&folder);
        for other in scripts {
            let is_same = fs::canonicalize(other).is_ok_and(|it| it == script);
            if !is_same
                && self
                    .model_folder(other, &spellings)
                    .is_ok_and(|it| one_case(&it) == one)
            {
                let path = |it: &Path| kept::path_in(self.root(), it).unwrap_or_default();
                return Err(ExportError::Same(path(script), path(other)));
            }
        }
        let steps = [models.said.as_str(), &folder, &name];
        let steps = steps.into_iter().filter(|it| !it.is_empty());
        Ok(steps.collect::<Vec<_>>().join("/"))
    }

    /// The name of the file of [`Self::default_file`], without its folder.
    pub fn default_name(
        &self,
        script: &Path,
        variant: Option<&Variant>,
        detail: Detail,
    ) -> Result<String, ExportError> {
        let mut name = kept::file_at(script)?.to_owned();
        if let Some(variant) = variant {
            name.push('-');
            name.push_str(&kept::slug(&variant.name, "variant"));
        }
        if detail == Detail::Light {
            name.push_str("-light");
        }
        name.push_str(if self.is_fbx { ".fbx" } else { ".glb" });
        Ok(name)
    }

    /// The folder of the models of a script, from that of all the models: those of the script, each
    /// with the spelling it is given, then one of its name, unless the last one has it already, letter
    /// case aside.
    fn model_folder(
        &self,
        script: &Path,
        spellings: &HashMap<String, String>,
    ) -> Result<String, KeptError> {
        let name = kept::file_at(script)?;
        let path = kept::path_in(self.root(), script).ok_or(KeptError::NotUtf8)?;
        let mut folders: Vec<&str> = path.split('/').collect();
        folders.pop();
        let mut steps = Vec::new();
        for end in 1..=folders.len() {
            let folder = folders[..end].join("/");
            let step = spellings
                .get(&folder)
                .map_or(folders[end - 1], String::as_str);
            steps.push(step);
        }
        if steps
            .last()
            .is_some_and(|last| one_case(last) == one_case(name))
        {
            steps.pop();
        }
        steps.push(name);
        Ok(steps.join("/"))
    }

    /// The path in the project of a file that somebody named, which may not be there, or in the folder
    /// of its models. None when it is out of both: such a file has no record. No link leads out of the
    /// project.
    pub fn file_at(&self, path: &Path) -> Result<Option<String>, ExportError> {
        check_format(path)?;
        let whole = absolute(path).map_err(KeptError::from)?;
        let (Some(folder), Some(name)) = (whole.parent(), whole.file_name()) else {
            return Err(ExportError::Format(path.to_string_lossy().into_owned()));
        };
        let is_in = |at: &Path| fs::canonicalize(at).is_ok_and(|it| it.starts_with(self.root()));
        let mut at = PathBuf::new();
        for step in folder.components() {
            let from = at.clone();
            at.push(step);
            if at.is_symlink() && is_in(&from) && !is_in(&at) {
                return Err(KeptError::Link(at).into());
            }
        }
        let real = fs::canonicalize(folder);
        let real = real.map_err(|error| ExportError::Folder(folder.to_owned(), error))?;
        let real = real.join(name);
        if real.is_symlink() {
            return Err(KeptError::Link(real).into());
        }
        let out = self.models.as_ref().ok().and_then(Option::as_ref);
        let out = out.filter(|it| it.is_out && real.starts_with(&it.whole));
        let file = match out {
            Some(models) => {
                kept::path_in(&models.whole, &real).map(|it| format!("{}/{it}", models.said))
            }
            None if real.starts_with(self.root()) => kept::path_in(self.root(), &real),
            None => return Ok(None),
        };
        Ok(Some(file.ok_or(KeptError::NotUtf8)?))
    }

    /// The export that is to be written again when a model of this origin goes in this file. None when
    /// no export is there. One of another script or of another variant is an error. When the file was not
    /// named by a person, so is one that was made with other settings.
    pub fn before(
        &self,
        origin: &Origin,
        file: &str,
        is_named: bool,
    ) -> Result<Option<Export>, ExportError> {
        let Some(export) = claimed(self.list()?, file, self.out())? else {
            return Ok(None);
        };
        if !origin.takes_over(&export, is_named) {
            return Err(ExportError::Taken(Box::new(export)));
        }
        Ok(Some(export))
    }

    /// The same, with where the model goes: when the file of that export was moved, and nobody named
    /// another place, it goes where the file is now. So does a model for the moved file itself.
    pub fn target(
        &self,
        origin: &Origin,
        file: &str,
        is_named: bool,
    ) -> Result<(String, Option<Export>), ExportError> {
        let before = self.before(origin, file, is_named)?;
        let is_there = fs::symlink_metadata(self.whole(file)).is_ok();
        // Nothing was moved from there, nor to there. Else the project is looked through.
        if before.is_some() == is_there || (before.is_some() && is_named) {
            return Ok((file.to_owned(), before));
        }
        let listed = self.list()?;
        let checked = self.check(&listed);
        for (export, it) in listed.exports.into_iter().zip(checked) {
            let Place::Moved(at) = it.place else {
                continue;
            };
            let is_it = match &before {
                Some(before) => before.record == export.record,
                None => at == file && origin.takes_over(&export, is_named),
            };
            if is_it {
                return Ok((at, Some(export)));
            }
        }
        Ok((file.to_owned(), before))
    }

    /// Writes a model, its pictures when they are beside it, and its record: all of them, or none.
    /// `before` is the export that it takes the place of, wherever its file is now. A file is only
    /// replaced when it holds what was written there.
    ///
    /// The pictures take their places first, under names that hold a number of their content: those
    /// of the file of before stay, as something else may use them. Then the file takes its own. A
    /// machine that stops before the record leaves one that says another content than the one of the
    /// file: to export the same again mends it.
    pub fn write(
        &self,
        origin: &Origin,
        file: &str,
        before: Option<&Export>,
        model: &Model,
    ) -> Result<Written, ExportError> {
        self.write_with(origin, file, before, (model, &[], &[]), |_| {})
    }

    /// The same, with these files among its pictures beside it, by their names: the distances of
    /// one picture, which a GLB does not hold.
    pub fn write_beside(
        &self,
        origin: &Origin,
        file: &str,
        before: Option<&Export>,
        model: &Model,
        beside: &[(String, Vec<u8>)],
    ) -> Result<Written, ExportError> {
        self.write_with(origin, file, before, (model, beside, &[]), |_| {})
    }

    /// The same, with these movements too, each a clip of a GLB under its name, of the parts of this
    /// model. An FBX holds none.
    pub fn write_moving(
        &self,
        origin: &Origin,
        file: &str,
        before: Option<&Export>,
        (model, beside, clips): ToWrite<'_>,
    ) -> Result<Written, ExportError> {
        self.write_with(origin, file, before, (model, beside, clips), |_| {})
    }

    /// `meanwhile` is what happens just before a file takes its place: nothing, but for a test.
    fn write_with(
        &self,
        origin: &Origin,
        file: &str,
        before: Option<&Export>,
        (model, beside, clips): ToWrite<'_>,
        meanwhile: impl FnMut(&Path),
    ) -> Result<Written, ExportError> {
        // Beside each model, in the folder of the models, the pictures of all of them are in one: their
        // names hold a number of their content, and none takes the place of another.
        let is_in_models = self.is_in_models(file);
        let pictures = match is_in_models {
            true => TEXTURES.to_owned(),
            false => folder_of(Path::new(file)).unwrap_or_default(),
        };
        let Out {
            bytes,
            pictures: beside,
            names,
            paths,
            lost,
        } = Out::of_model(
            Path::new(file),
            (model, beside, clips),
            &pictures,
            self.volumes_of(model)?,
        )?;
        // From the folder of the file, then from the root of the project.
        let pictures: BTreeSet<String> = beside.iter().map(|(path, _)| path.clone()).collect();
        let from_root = |path: &str| {
            let path = Path::new(file).with_file_name(path);
            path.to_str().map(str::to_owned).ok_or(KeptError::NotUtf8)
        };
        let path = self.whole(file);
        let mut folders = vec![self.root().join(EXPORTS)];
        // Only the folder of the models is made: another file goes in a folder that is there.
        if is_in_models {
            folders.extend(path.parent().map(Path::to_owned));
        }
        for (name, _) in &beside {
            folders.extend(self.whole(&from_root(name)?).parent().map(Path::to_owned));
        }
        // Those above them too: the folder of the models may not be there yet.
        let made = kept::missing(&folders);
        let done = (|| -> Result<Written, ExportError> {
            let _lock = self.lock()?;
            self.is_still(before, file)?;
            if let Some(other) = before.filter(|it| !origin.is_of(it)) {
                return Err(ExportError::Taken(Box::new(other.clone())));
            }
            if !is_in_models {
                is_no_link(path.parent().unwrap_or(&path))?;
            }
            for folder in &folders[1..] {
                self.make_folder(folder)?;
            }
            let there = self.bytes_at(&path)?;
            match &there {
                None => is_alone(&path)?,
                Some(there) if *there == bytes => {}
                Some(there) => match before {
                    Some(before) if before.content == number_of(there) => {}
                    Some(_) => return Err(ExportError::NotAsWritten(file.to_owned())),
                    None => return Err(ExportError::Foreign(file.to_owned())),
                },
            }

            let mut steps = Vec::with_capacity(beside.len() + 2);
            for (name, picture) in beside {
                let at = from_root(&name)?;
                let picture_path = self.whole(&at);
                let there = self.bytes_at(&picture_path)?;
                if there.as_ref().is_some_and(|there| *there != picture) {
                    return Err(ExportError::Picture(at));
                }
                steps.push(Step {
                    path: picture_path,
                    before: there,
                    after: Some(picture),
                });
            }

            let text = text_of(origin, file, before, &bytes, &pictures, &paths)?;
            let record = match before {
                Some(before) => before.record.clone(),
                None => {
                    let stem = Path::new(file).file_stem().unwrap_or_default();
                    self.files.free(&stem.to_string_lossy())?
                }
            };
            // Before it is there: what would not be read again is not written.
            let export = understood(&record, text.into_bytes(), self.out())?;
            steps.extend([
                Step {
                    path: path.clone(),
                    before: there,
                    after: Some(bytes),
                },
                Step {
                    path: self.files.path_of(&record)?,
                    before: before.map(|it| it.bytes.clone()),
                    after: Some(export.bytes.clone()),
                },
            ]);
            let steps: Vec<Step> = steps
                .into_iter()
                .filter(|step| step.before != step.after)
                .collect();
            rewrite::all_with(&steps, meanwhile)?;
            // Nothing is said of them when the record cannot hold their paths. One of before holds their
            // names, which are compared as they are.
            let was = match before {
                Some(Export {
                    paths: Some(was), ..
                }) => Some((was, &paths)),
                Some(Export {
                    parts: Some(was), ..
                }) => Some((was, &names)),
                _ => None,
            };
            let was = was.filter(|_| export.paths.is_some());
            let gone = was.into_iter().flat_map(|(was, now)| was.difference(now));
            Ok(Written {
                export,
                is_unchanged: steps.is_empty(),
                lost,
                undo: Undo {
                    steps,
                    folders: made.clone(),
                },
                parts_gone: gone.cloned().collect(),
            })
        })();
        if done.is_err() {
            kept::remove_empty(&made);
        }
        done
    }

    /// Makes a folder where a file of an export goes, with those above it that are not there. The one
    /// that holds them is no link, nor are they once made.
    fn make_folder(&self, folder: &Path) -> Result<(), ExportError> {
        if let Some(there) = folder
            .ancestors()
            .find(|it| fs::symlink_metadata(it).is_ok())
        {
            is_no_link(there)?;
        }
        // A disk that is away leaves its place: what would be made there is taken for the project.
        fs::metadata(self.root()).map_err(KeptError::from)?;
        fs::create_dir_all(folder)
            .map_err(|error| ExportError::Folder(folder.to_owned(), error))?;
        is_no_link(folder)
    }

    /// When a model goes in the folder of the models, the exports of before of the same script and
    /// variant, with the same settings, that are elsewhere: beside the script, before the project said
    /// where its models go. They stay where they are. Only those whose file is there, from the root of
    /// the project. To be asked when the model goes there the first time: they are said once.
    pub fn elsewhere(&self, origin: &Origin, file: &str) -> Vec<String> {
        if !self.is_in_models(file) {
            return Vec::new();
        }
        let listed = self.list().unwrap_or_default();
        let others = listed.exports.into_iter();
        let others = others.filter(|it| it.file != file && origin.takes_over(it, false));
        let others = others.filter(|it| fs::symlink_metadata(self.whole(&it.file)).is_ok());
        others.map(|it| it.file).collect()
    }

    /// Puts the disk back as it was before some exports, to the byte: all of their files, or none. Those
    /// that something else wrote since are left, and so are then all the others.
    pub fn take_back(&self, undo: &Undo) -> Result<(), ExportError> {
        kept::or_no_folder(self.root(), &[EXPORTS], || {
            let _lock = self.lock()?;
            for step in &undo.steps {
                is_no_link(step.path.parent().unwrap_or(&step.path))?;
            }
            // In the folder of the models, the pictures are shared: one that another export lists
            // stays.
            let used = self.pictures_used(undo)?;
            let steps = undo.steps.iter().rev();
            let steps = steps.filter(|step| step.before.is_some() || !used.contains(&step.path));
            let steps: Vec<Step> = steps.map(Step::reversed).collect();
            rewrite::all(&steps).map_err(ExportError::from)
        })?;
        // Once the lock is no longer held in it. One where something else came stays.
        kept::remove_empty(&undo.folders);
        Ok(())
    }

    /// Takes the record of an export away, and never its file, nor its pictures: nothing would say any
    /// more that they are out of date. What puts the record back is given.
    pub fn forget(&self, export: &Export) -> Result<Undo, ExportError> {
        let _lock = self.lock()?;
        let step = Step {
            path: self.files.path_of(&export.record)?,
            before: Some(export.bytes.clone()),
            after: None,
        };
        // A record that something else wrote since is left.
        rewrite::all(std::slice::from_ref(&step))?;
        Ok(Undo {
            steps: vec![step],
            folders: Vec::new(),
        })
    }

    /// The pictures that the records list, by their whole paths, but for those of the records that an
    /// undo puts back.
    fn pictures_used(&self, undo: &Undo) -> Result<HashSet<PathBuf>, ExportError> {
        let listed = self.list()?;
        if listed.cut {
            return Err(ExportError::TooMany);
        }
        let touched: HashSet<&PathBuf> = undo.steps.iter().map(|it| &it.path).collect();
        let mut used = HashSet::new();
        for export in &listed.exports {
            if touched.contains(&self.files.path_of(&export.record)?) {
                continue;
            }
            let file = self.whole(&export.file);
            used.extend(export.pictures.iter().map(|it| file.with_file_name(it)));
        }
        Ok(used)
    }

    /// Says in the record where the file is now, as [`Place::Moved`] gives it. No other byte changes.
    pub fn follow(&self, export: &Export, file: &str) -> Result<Export, ExportError> {
        let _lock = self.lock()?;
        self.is_still(Some(export), file)?;
        let there = self.contents().number(file);
        if there.ok().flatten().as_ref() != Some(&export.content) {
            return Err(ExportError::NotAsWritten(file.to_owned()));
        }
        let text = utf8(&export.bytes)?;
        let text = text::with_values(text, &[(FILE, text::on_one_line(file))])?;
        let new = understood(&export.record, text.into_bytes(), self.out())?;
        self.files
            .replace(&export.record, &export.bytes, &new.bytes, || {})?;
        Ok(new)
    }

    /// One Kassets writes at a time: held as long as what it gives. A disk that has no lock still has the
    /// other checks, that each file is as it was read.
    fn lock(&self) -> Result<Option<File>, KeptError> {
        let folder = kept::make_folder(self.root(), EXPORTS)?;
        Ok(File::open(folder).ok().filter(|it| it.lock().is_ok()))
    }

    /// Whether the record is as it was read, and no other one says this file.
    fn is_still(&self, before: Option<&Export>, file: &str) -> Result<(), ExportError> {
        if let Some(before) = before {
            self.files.is_as_read(&before.record, &before.bytes)?;
        }
        match claimed(self.list()?, file, self.out())? {
            Some(by) if before.is_none_or(|it| it.record != by.record) => {
                Err(ExportError::Taken(Box::new(by)))
            }
            _ => Ok(()),
        }
    }

    /// What is in the file of an export, if it is there. No link is followed.
    fn bytes_at(&self, path: &Path) -> Result<Option<Vec<u8>>, ExportError> {
        is_no_link(path.parent().unwrap_or(path))?;
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(KeptError::from(error).into()),
            Ok(known) if known.is_symlink() => {
                return Err(KeptError::Link(path.to_owned()).into());
            }
            // Before it is opened: a pipe would wait for ever.
            Ok(known) if !known.is_file() => {
                return Err(KeptError::from(io::Error::other("it is not a file")).into());
            }
            Ok(_) => {}
        }
        match read_at_most(path, Limits::default().file) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) => Err(KeptError::from(io::Error::other(error.to_string())).into()),
        }
    }
}

impl Origin {
    /// Whether an export is of the same script and of the same variant.
    fn is_of(&self, export: &Export) -> bool {
        self.script == export.script && self.variant == export.variant
    }

    /// Other settings are for a file that somebody named.
    fn takes_over(&self, export: &Export, is_named: bool) -> bool {
        let is_as_asked = export.settings == self.settings && export.detail == self.detail;
        self.is_of(export) && (is_named || is_as_asked)
    }
}

/// The folder of the models that a project names, or that of its build for an engine, as `called` says,
/// from its root: in its Git repository, or in it when it is in none, and reached through no link.
/// Neither a folder of Git, nor one of another repository, nor the folder of Kassets of a project, nor
/// one that holds the project. It is judged again before each file is written, as a link may come
/// meanwhile.
fn models_at(root: &Path, called: &str, written: &str) -> Result<Models, String> {
    let refused = |why: &str| format!("{called}, {written}, {why}");
    let mut whole = root.to_owned();
    for step in Path::new(written).components() {
        match step {
            // A disk that passes over letter case takes `.GIT` for `.git`.
            Component::Normal(name) if one_case(&name.to_string_lossy()) == project::REPOSITORY => {
                return Err(refused("is in a folder of Git"));
            }
            Component::Normal(name) => whole.push(name),
            Component::CurDir => {}
            // Above the root of the disk is the root: out of the repository all the same.
            Component::ParentDir => {
                whole.pop();
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(refused(
                    "is written from the root of the project, not as a whole path",
                ));
            }
        }
    }
    // The same test as for the project: a repository of the home folder is none.
    let repository = project::repository_of(root);
    let within = repository.unwrap_or(root);
    if !whole.starts_with(within) {
        return Err(refused(match repository {
            Some(_) => "is out of the Git repository of the project",
            None => "is out of the project, which is in no Git repository",
        }));
    }
    // One file would have two names, and a record could name what is in `.git`.
    if root.starts_with(&whole) {
        return Err(refused(
            "is the project, or holds it: name a folder of its own, as `models`",
        ));
    }
    let name = |step: &Component| one_case(&step.as_os_str().to_string_lossy());
    let first = whole
        .strip_prefix(root)
        .ok()
        .and_then(|it| it.components().next());
    if first.is_some_and(|it| name(&it) == kept::FOLDER) {
        return Err(refused("is in the folder of Kassets of the project"));
    }
    let steps: Vec<Component> = whole
        .strip_prefix(within)
        .into_iter()
        .flat_map(Path::components)
        .collect();
    let mut at = within.to_owned();
    for (rank, step) in steps.iter().enumerate() {
        let above = at.clone();
        at.push(step);
        // What a link leads to is another place, which may be out of the repository by now.
        if at.is_symlink() {
            return Err(refused(&format!("goes through a link, {}", at.display())));
        }
        if fs::symlink_metadata(at.join(project::REPOSITORY)).is_ok() {
            return Err(refused(&format!(
                "is in another Git repository, {}",
                at.display()
            )));
        }
        // That of another project, whether what it keeps is there yet or not.
        let next = steps.get(rank + 1).map(name);
        let is_kept = |next: &str| {
            project::KEPT
                .iter()
                .any(|it| it.ends_with(&format!("/{next}")))
        };
        if name(step) == kept::FOLDER
            && (project::keeps_files(&above) || next.as_deref().is_some_and(is_kept))
        {
            return Err(refused(&format!(
                "is in the folder of Kassets of a project, {}",
                at.display()
            )));
        }
    }
    let mut base = root;
    let mut steps = Vec::new();
    while !whole.starts_with(base) {
        steps.push("..");
        base = base.parent().unwrap_or(base);
    }
    let rest = whole.strip_prefix(base).unwrap_or(Path::new(""));
    let rest = rest.to_str().ok_or_else(|| refused("is not UTF-8"))?;
    let is_out = !steps.is_empty();
    steps.extend(rest.split('/').filter(|it| !it.is_empty()));
    Ok(Models {
        said: steps.join("/"),
        whole,
        is_out,
    })
}

/// The folder of a build for an engine that a project names, as that of its models: how it is said from
/// the root of the project, and its whole path.
pub(crate) fn build_at(root: &Path, written: &str) -> Result<(String, PathBuf), String> {
    let Models { said, whole, .. } = models_at(root, "the folder of the build", written)?;
    Ok((said, whole))
}

/// Refuses a folder that is not there, or that a link leads to.
pub(crate) fn is_no_link(folder: &Path) -> Result<(), ExportError> {
    let real = fs::canonicalize(folder);
    let real = real.map_err(|error| ExportError::Folder(folder.to_owned(), error))?;
    if real == folder {
        Ok(())
    } else {
        Err(KeptError::Link(folder.to_owned()).into())
    }
}

/// The export whose record says this file. One of a later version is not passed over: the file would
/// get a second record, and a later Kassets could then write it for neither.
fn claimed(listed: Listed, file: &str, out: Option<&str>) -> Result<Option<Export>, ExportError> {
    if listed.cut {
        return Err(ExportError::TooMany);
    }
    let one = one_case(file);
    for (path, why) in &listed.unread {
        if let KeptError::Text(TextError::Newer(version)) = why
            && file_said_in(path, out).is_none_or(|said| one_case(&said) == one)
        {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            return Err(ExportError::Later(format!("{EXPORTS}/{name}"), *version));
        }
    }
    let all = listed.exports.into_iter();
    let mut of_it = all.filter(|it| one_case(&it.file) == one);
    match (of_it.next(), of_it.next()) {
        (None, _) => Ok(None),
        (Some(export), None) if export.file == file => Ok(Some(export)),
        (Some(export), None) => Err(ExportError::Case(export.file)),
        (Some(_), Some(_)) => Err(ExportError::Twice(file.to_owned())),
    }
}

/// The file that a record says, when nothing else of it is understood.
fn file_said_in(record: &Path, out: Option<&str>) -> Option<String> {
    let bytes = trials::bytes_of(record).ok()??;
    let document = text::parsed(utf8(&bytes).ok()?).ok()?;
    file_inside(document.get(FILE)?.as_str()?, out)
}

/// The file that a record says, as [`kept::inside`] takes it, or in the folder of the models when that
/// is out of the project: nothing else out of it.
fn file_inside(written: &str, out: Option<&str>) -> Option<String> {
    if let Some(inside) = kept::inside(written) {
        return Some(inside);
    }
    let out = out?;
    let rest = written.strip_prefix(out)?.strip_prefix('/')?;
    Some(format!("{out}/{}", kept::inside(rest)?))
}

/// A name as the disks take it that mind neither the case nor how an accent is stored.
fn one_case(name: &str) -> String {
    name.nfc().flat_map(char::to_lowercase).collect()
}

/// Refuses a new file beside one that only differs by its case.
fn is_alone(path: &Path) -> Result<(), ExportError> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Ok(());
    };
    let name = one_case(&name.to_string_lossy());
    for entry in fs::read_dir(folder).map_err(KeptError::from)? {
        let there = entry.map_err(KeptError::from)?.file_name();
        let there = there.to_string_lossy();
        if one_case(&there) == name {
            return Err(ExportError::Case(there.into_owned()));
        }
    }
    Ok(())
}

/// The numbers of the files of a project, each read once.
struct Contents<'a> {
    project: &'a Folder,
    /// The folder of the models: what is out of the project is read there only.
    models: Option<&'a Models>,
    known: HashMap<String, Option<String>>,
    /// What was read another time, and what is now.
    before: Numbers,
    read: Numbers,
}

impl<'a> Contents<'a> {
    fn of(project: &'a Folder, models: Option<&'a Models>) -> Self {
        Self {
            project,
            models,
            known: HashMap::new(),
            before: Numbers::default(),
            read: Numbers::default(),
        }
    }

    /// None for a file that is not there, or that is out of the project.
    fn number(&mut self, file: &str) -> io::Result<Option<String>> {
        if let Some(known) = self.known.get(file) {
            return Ok(known.clone());
        }
        if let Some(number) = self.of_variant(file).or_else(|| self.of_places(file)) {
            self.known.insert(file.to_owned(), Some(number.clone()));
            return Ok(Some(number));
        }
        let out = self.models.filter(|it| it.is_out);
        let rest = out.and_then(|it| Some((it, file.strip_prefix(&it.said)?.strip_prefix('/')?)));
        let located = match rest {
            Some((models, rest)) => located_in(&models.whole, &models.whole.join(rest)),
            None => self.project.locate(&self.project.root().join(file)),
        };
        let number = match located {
            Ok(real) => Some(self.number_at(real)?),
            Err(FolderError::Io(error)) => return Err(error),
            Err(_) => None,
        };
        self.known.insert(file.to_owned(), number.clone());
        Ok(number)
    }

    /// The number of a variant that a script places: that of what is put on, and of the model it is of. Its
    /// name, its comments and its zones change nothing of an export. None for any other file, and for one that is
    /// not understood, which goes by its bytes.
    fn of_variant(&self, file: &str) -> Option<String> {
        let name = file.strip_prefix(VARIANTS)?.strip_prefix('/')?;
        let name = name.strip_suffix(".toml")?;
        let variant = Variants::of(self.project).ok()?.open(name).ok()?;
        let model = kept::path_in(self.project.root(), &variant.model);
        Some(format!(
            "{} {}",
            variant.placed_number(),
            model.unwrap_or_default()
        ))
    }

    /// The number of places given by hand without what they say is meant, which changes nothing of an
    /// export. None for any other file, and for a text that says none, which goes by its bytes.
    fn of_places(&self, file: &str) -> Option<String> {
        let path = self.project.root().join(file);
        if !is_by_hand(&path) {
            return None;
        }
        let bytes = self.project.read(&path, by_hand::MOST_BYTES).ok()?;
        let rest = without_meant(str::from_utf8(&bytes).ok()?)?;
        Some(number_of(rest.as_bytes()))
    }

    /// The factor that the project gives to a model, `-` without one, and `?` when it cannot be read.
    fn size(&self, file: &str) -> String {
        match project::size_of(self.project, &self.project.root().join(file)) {
            Ok(Some(correction)) => correction.factor.to_string(),
            Ok(None) => "-".to_owned(),
            Err(_) => "?".to_owned(),
        }
    }

    fn number_at(&mut self, real: PathBuf) -> io::Result<String> {
        // Before it is read: one that changes meanwhile has another.
        let known = fs::metadata(&real)?;
        let stamp = (known.len(), known.modified().ok());
        let number = match self.before.0.remove(&real) {
            Some((before, number)) if before == stamp => number,
            _ => content::of_file(&real)?,
        };
        self.read.0.insert(real, (stamp, number.clone()));
        Ok(number)
    }
}

/// The real path of a file in a folder that is out of the project, as [`Folder::locate`] gives one in it.
fn located_in(folder: &Path, path: &Path) -> Result<PathBuf, FolderError> {
    let real = fs::canonicalize(path)?;
    if !real.starts_with(folder) {
        return Err(FolderError::Outside);
    }
    if !real.is_file() {
        return Err(FolderError::NotAFile);
    }
    Ok(real)
}

/// A number made from all that goes in an export, and from nothing of the machine: no date, no whole
/// path, and no order of a folder. A file that is not there counts too: the script may have looked for
/// it. An error gives the file that cannot be read.
fn made(
    contents: &mut Contents,
    variant: Option<&str>,
    settings: &Choices,
    detail: Detail,
    sources: &BTreeSet<String>,
    volumes: Volumes,
) -> Result<String, (String, io::Error)> {
    let mut own = Changes::default();
    own.put_choices(settings.clone());
    let heading = [
        format!("kassets {MADE_BY}"),
        format!("detail {}", detail_word(detail)),
        format!("variant {}", variant.unwrap_or("-")),
        format!("settings {}", text::number_of(&own)),
    ];
    // Only with the line: the exports of before keep their number.
    let volumes = (volumes == Volumes::Meshes).then(|| "volumes meshes".to_owned());
    let mut number = Number::default();
    for line in heading.into_iter().chain(volumes) {
        number.add(line.as_bytes());
        number.add(b"\n");
    }
    for source in sources {
        let content = contents.number(source);
        let content = content.map_err(|error| (source.clone(), error))?;
        let content = content.as_deref().unwrap_or("-");
        // On one line, whatever the name holds.
        let line = text::on_one_line(source).to_string();
        number.add(format!("{content}  {}\n", line.trim()).as_bytes());
        // A file that a script places has the size that the project gives it, and nothing else of
        // the project goes in the export.
        if is_model(Path::new(source)) {
            let size = contents.size(source);
            number.add(format!("size {size}  {}\n", line.trim()).as_bytes());
        }
    }
    Ok(number.digits())
}

/// The text of a record. What is not known of the one before is kept, with its comments.
fn text_of(
    origin: &Origin,
    file: &str,
    before: Option<&Export>,
    written: &[u8],
    pictures: &BTreeSet<String>,
    paths: &BTreeSet<String>,
) -> Result<String, TextError> {
    let mut read = match before {
        Some(before) => text::read(utf8(&before.bytes)?)?,
        None => Read::default(),
    };
    let mut content = Number::default();
    content.add(written);
    let is_same = before.is_some_and(|it| it.sources == origin.sources);
    let as_before = read.unknown.item(SOURCES).and_then(Item::as_value);
    let sources = match as_before.filter(|_| is_same) {
        Some(sources) => sources.clone(),
        None => one_by_line(&origin.sources),
    };
    let had_some = before.is_some_and(|it| !it.pictures.is_empty());
    let listed = if pictures.is_empty() {
        had_some.then(|| Array::new().into())
    } else {
        Some(one_by_line(pictures))
    };
    let word = |text: &str| Some(text::on_one_line(text));
    let own = [
        (FILE, word(file)),
        (SCRIPT, word(&origin.script)),
        (VARIANT, origin.variant.as_deref().and_then(word)),
        (DETAIL, word(detail_word(origin.detail))),
        (MADE, word(&origin.made)),
        (CONTENT, word(&content.digits())),
        (SIZE, i64::try_from(written.len()).ok().map(Value::from)),
        (SOURCES, Some(sources)),
        (PICTURES, listed),
        (PART_PATHS, paths_of(before, paths)),
    ];
    // They are compared once, and the paths take their place.
    read.unknown.remove(PARTS);
    let own = own
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)));
    let mut own: Vec<(&str, Value)> = own.collect();
    let mut changes = read.changes.clone();
    changes.put_choices(origin.settings.clone());
    let mut text = text::write_whole(&changes, &read.unknown, &own);
    let is_large = match &text {
        Ok(text) => text.len() > MOST_BYTES,
        Err(error) => *error == TextError::TooLarge,
    };
    // A record that would not be read back goes without the paths of the parts: nothing is said of
    // them then.
    if is_large && own.iter().any(|(key, _)| *key == PART_PATHS) {
        own.retain(|(key, _)| *key != PART_PATHS);
        read.unknown.remove(PART_PATHS);
        text = text::write_whole(&changes, &read.unknown, &own);
    }
    Ok(text::with_ends_of(before.map(|it| &*it.bytes), &text?))
}

/// The paths of the parts in a record. When there are none any more, an empty list takes the place of
/// those that the record said, or of their names: they would be said gone again at each export.
fn paths_of(before: Option<&Export>, paths: &BTreeSet<String>) -> Option<Value> {
    if !paths.is_empty() {
        return Some(one_by_line(paths));
    }
    let had = before.is_some_and(|it| it.paths.is_some() || it.parts.is_some());
    had.then(|| Array::new().into())
}

/// So that two people who each add a source change two lines.
fn one_by_line(sources: &BTreeSet<String>) -> Value {
    let mut list = Array::new();
    for source in sources {
        let mut source = text::on_one_line(source);
        source.decor_mut().set_prefix("\n  ");
        list.push_formatted(source);
    }
    list.set_trailing_comma(true);
    list.set_trailing("\n");
    list.into()
}

/// The number of what a file holds, as a record says it.
fn number_of(bytes: &[u8]) -> String {
    let mut number = Number::default();
    number.add(bytes);
    number.digits()
}

fn utf8(bytes: &[u8]) -> Result<&str, TextError> {
    str::from_utf8(bytes).map_err(|_| TextError::NotUnderstood("it is not UTF-8".to_owned()))
}

/// `out` is the folder of the models, as a record says it, when it is out of the project.
fn understood(record: &str, bytes: Vec<u8>, out: Option<&str>) -> Result<Export, TextError> {
    if bytes.len() > MOST_BYTES {
        return Err(TextError::TooLarge);
    }
    let read = trials::read(&bytes)?;
    let wrong = |what: String| TextError::NotUnderstood(what);
    // A setting that is left out would make another model.
    if let Some(first) = read.wrong.first() {
        return Err(wrong(first.to_string()));
    }
    let item = |key: &str| read.unknown.item(key);
    let word = |key: &str| {
        let word = item(key).and_then(Item::as_str);
        word.ok_or_else(|| wrong(format!("`{key}` is not a text")))
    };
    let path = |key: &str| {
        let path = item(key).and_then(Item::as_str).and_then(kept::inside);
        path.ok_or_else(|| wrong(format!("`{key}` is not a path from the project")))
    };
    let number = |key: &str| {
        let number = word(key)?;
        let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        if number.len() != 64 || !number.bytes().all(is_digit) {
            return Err(wrong(format!("`{key}` is not 64 digits")));
        }
        Ok(number.to_owned())
    };
    let paths = |key: &str, from: &str| {
        let paths = item(key).and_then(Item::as_array);
        let paths = paths.and_then(|all| {
            let all = all.iter().map(|it| it.as_str().and_then(kept::inside));
            all.collect::<Option<BTreeSet<String>>>()
        });
        paths.ok_or_else(|| wrong(format!("`{key}` is not a list of paths from {from}")))
    };
    // Its files are left as they are: nothing of it is understood, so nothing is written on its word.
    if item(PIECES).is_some() {
        let what = "it is of an export in pieces, which is no longer made";
        return Err(wrong(what.to_owned()));
    }
    let file = item(FILE).and_then(Item::as_str);
    let file = file.and_then(|it| file_inside(it, out));
    let file = file.ok_or_else(|| wrong(format!("`{FILE}` is not a path from the project")))?;
    let names = |key: &str| {
        let names = item(key).and_then(Item::as_array);
        let names = names.and_then(|all| {
            let all = all.iter().map(|it| it.as_str().map(str::to_owned));
            all.collect::<Option<BTreeSet<String>>>()
        });
        names.ok_or_else(|| wrong(format!("`{key}` is not a list of names")))
    };
    let export = Export {
        record: record.to_owned(),
        file,
        script: path(SCRIPT)?,
        variant: match item(VARIANT) {
            None => None,
            Some(_) => Some(word(VARIANT)?.to_owned()),
        },
        settings: read.changes.choices().clone(),
        detail: match word(DETAIL)? {
            FINE => Detail::Fine,
            LIGHT => Detail::Light,
            _ => return Err(wrong(format!("`{DETAIL}` is neither {FINE} nor {LIGHT}"))),
        },
        made: number(MADE)?,
        content: number(CONTENT)?,
        size: item(SIZE)
            .and_then(Item::as_integer)
            .and_then(|size| u64::try_from(size).ok()),
        sources: paths(SOURCES, "the project")?,
        // A GLB has none, nor has the record of an older Kassets.
        pictures: match item(PICTURES) {
            None => BTreeSet::new(),
            Some(_) => paths(PICTURES, "the folder of the file")?,
        },
        parts: match item(PARTS) {
            None => None,
            Some(_) => Some(names(PARTS)?),
        },
        paths: match item(PART_PATHS) {
            None => None,
            Some(_) => Some(names(PART_PATHS)?),
        },
        bytes,
    };
    Ok(export)
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;
    use crate::model::Part;

    fn named(name: &str) -> Model {
        Model {
            parts: vec![Part {
                name: name.into(),
                rank: 1,
                parent: None,
                local: glam::Mat4::IDENTITY,
                world: glam::Mat4::IDENTITY,
                mesh: None,
                volume: None,
            }],
            ..Model::default()
        }
    }

    #[test]
    fn a_cut_between_the_two_files_is_mended_by_the_next_export() {
        let home = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(home.path()).unwrap();
        let script = root.join("chair.kasset");
        fs::write(&script, "one").unwrap();
        let exports = Exports::of(&Folder::open(&root).unwrap()).unwrap();
        let origin = || {
            let inputs = Inputs {
                script: &script,
                variant: None,
                settings: &Choices::default(),
                detail: Detail::Fine,
                files: &[],
            };
            exports.origin(&inputs).unwrap()
        };
        let state = || {
            let listed = exports.list().unwrap();
            let checked = exports.check(&listed);
            checked
                .into_iter()
                .map(|it| (it.is_current, it.place))
                .collect::<Vec<_>>()
        };
        // Stops just before the file of this rank takes its place.
        let cut = |origin: &Origin, model: &Model, rank: usize| {
            let before = exports.before(origin, "chair.glb", true).unwrap();
            let mut placed = 0;
            let cut = catch_unwind(AssertUnwindSafe(|| {
                exports.write_with(
                    origin,
                    "chair.glb",
                    before.as_ref(),
                    (model, &[], &[]),
                    |_| {
                        placed += 1;
                        assert!(placed <= rank, "cut");
                    },
                )
            }));
            assert!(cut.is_err());
        };
        let write = |origin: &Origin, model: &Model| {
            let before = exports.before(origin, "chair.glb", true).unwrap();
            exports
                .write(origin, "chair.glb", before.as_ref(), model)
                .unwrap()
        };

        // The first time: nothing, then a file without a record.
        cut(&origin(), &named("one"), 0);
        assert!(!root.join("chair.glb").exists() && state().is_empty());
        cut(&origin(), &named("one"), 1);
        assert!(root.join("chair.glb").exists() && state().is_empty());
        write(&origin(), &named("one"));
        assert_eq!(state(), [(Ok(true), Place::There)]);

        // Then: all as before, or a record that says another content.
        fs::write(&script, "two").unwrap();
        cut(&origin(), &named("two"), 0);
        assert_eq!(state(), [(Ok(false), Place::There)]);
        cut(&origin(), &named("two"), 1);
        assert_eq!(state(), [(Ok(false), Place::Changed)]);
        write(&origin(), &named("two"));
        assert_eq!(state(), [(Ok(true), Place::There)]);
        // Nothing is left beside: the script, the file, and the folder of the records.
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
        assert_eq!(fs::read_dir(root.join(EXPORTS)).unwrap().count(), 1);
    }

    #[test]
    fn what_somebody_writes_meanwhile_is_theirs() {
        let home = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(home.path()).unwrap();
        let script = root.join("chair.kasset");
        fs::write(&script, "one").unwrap();
        let exports = Exports::of(&Folder::open(&root).unwrap()).unwrap();
        let inputs = Inputs {
            script: &script,
            variant: None,
            settings: &Choices::default(),
            detail: Detail::Fine,
            files: &[],
        };
        let origin = exports.origin(&inputs).unwrap();
        let file = root.join("chair.glb");
        let written = exports.write_with(
            &origin,
            "chair.glb",
            None,
            (&named("one"), &[], &[]),
            |_| {
                fs::write(&file, "mine").unwrap();
            },
        );
        assert!(
            matches!(written, Err(ExportError::Stopped(_))),
            "{written:?}"
        );
        assert_eq!(fs::read(&file).unwrap(), b"mine");
        assert!(!root.join("kassets").exists());
        fs::remove_file(&file).unwrap();

        // The record is changed once the file is new: the file of before comes back.
        let one = exports
            .write(&origin, "chair.glb", None, &named("one"))
            .unwrap()
            .export;
        let before = fs::read(&file).unwrap();
        let record = root.join(one.record_path());
        let two = named("two");
        let written =
            exports.write_with(&origin, "chair.glb", Some(&one), (&two, &[], &[]), |path| {
                if path == record {
                    fs::write(path, "mine").unwrap();
                }
            });
        assert!(
            matches!(written, Err(ExportError::Stopped(_))),
            "{written:?}"
        );
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(fs::read(&record).unwrap(), b"mine");
    }
}
