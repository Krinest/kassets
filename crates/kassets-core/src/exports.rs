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
use std::path::{Path, PathBuf, absolute};
use std::time::SystemTime;
use std::{fmt, mem, str};

use toml_edit::{Array, InlineTable, Item, Value};
use unicode_normalization::UnicodeNormalization;

use crate::changes::text::{self, Read, TextError};
use crate::changes::{Changes, Choices};
use crate::content::{self, Number};
use crate::export::Seen;
use crate::folder::{FolderError, read_at_most};
use crate::glb::disk::{Document, folder_of};
use crate::glb::{self, WriteError};
use crate::kept::{self, Files};
use crate::own_file::refusal;
use crate::pieces::{self, Format, Pieces};
use crate::rewrite::{self, Step, Stopped, Why};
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
const PIECES: &str = "pieces";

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
}

/// An export, as its record says it.
#[derive(Clone, Debug)]
pub struct Export {
    /// The name of its record, without `.toml`: what tells it from the others.
    pub record: String,
    /// Where it was written. Like all the paths here, it goes from the root of the project, with `/`
    /// between the folders, and does not leave it.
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
    /// Those of an export in pieces, from the folder of its description, with their contents.
    pieces: BTreeMap<String, String>,
    bytes: Vec<u8>,
}

impl Export {
    /// Its record, from the root of the project.
    pub fn record_path(&self) -> String {
        format!("{EXPORTS}/{}.toml", self.record)
    }

    /// The files of its pieces, from the root of the project.
    pub fn piece_files(&self) -> Vec<String> {
        let file = Path::new(&self.file);
        let all = self.pieces.keys().map(|it| file.with_file_name(it));
        all.map(|it| it.to_string_lossy().into_owned()).collect()
    }

    /// How its pieces are written, for an export in pieces.
    pub fn pieces(&self) -> Option<Format> {
        let first = self.pieces.keys().next()?;
        Some(Format::of_file(first).unwrap_or(Format::Glb))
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
    /// The file is where the record says, as it was written, and this piece of it, from the root of the
    /// project, is not.
    Piece(String),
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
    /// How the pieces are written, for an export in pieces.
    pieces: Option<Format>,
    /// The pictures of the variant that are not in the project. Nothing will tell that they changed.
    pub elsewhere: BTreeSet<String>,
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
    /// The pieces of before that are no longer used and were taken away, from the root of the project.
    pub removed: Vec<String>,
    /// Those that are no longer used and were left, as somebody changed them.
    pub left: Vec<String>,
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
    /// A piece that is to be written is there, and is not what was written.
    Piece(String),
    /// The description of an export in pieces does not end with `.json`.
    Description(String),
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
            Self::Piece(path) => write!(
                f,
                "its piece {path} is there already, and is not the one that was written: it is \
                 left. Take it away for the pieces to be exported"
            ),
            Self::Description(_) => f.write_str("the description of the pieces ends with .json"),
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

/// Refuses a description whose name does not end with `.json`.
pub fn check_description(file: &Path) -> Result<(), ExportError> {
    if has_extension(file, "json") {
        Ok(())
    } else {
        Err(ExportError::Description(
            file.to_string_lossy().into_owned(),
        ))
    }
}

/// What an export puts on the disk. The paths go from the folder of its file.
struct Out {
    bytes: Vec<u8>,
    /// Their names hold a number of their content: they are never written over.
    pictures: Vec<(String, Vec<u8>)>,
    /// Their names last: they are written over while they are as they were written.
    pieces: Vec<(String, Vec<u8>)>,
    lost: Vec<String>,
    /// The memory that what was on the disk may still take, as it is held until all is written.
    left: u64,
}

impl Out {
    fn of_model(file: &Path, model: &Model) -> Result<Self, ExportError> {
        let Document {
            bytes,
            beside,
            lost,
        } = document(file, model)?;
        let folder = folder_of(file).unwrap_or_default();
        let pictures = beside.into_iter();
        let pictures = pictures.map(|(name, bytes)| (format!("{folder}/{name}"), bytes));
        Ok(Self {
            bytes,
            pictures: pictures.collect(),
            pieces: Vec::new(),
            lost,
            left: u64::MAX,
        })
    }

    /// The pieces are made one by one, and what they become is held until all is written: so many
    /// pictures worn by so many sources can ask for more than there is. `left` bounds it, with what
    /// is on the disk before.
    fn of_pieces(pieces: &Pieces, left: u64) -> Result<Self, ExportError> {
        let mut out = Self {
            bytes: pieces.description.clone(),
            pictures: Vec::new(),
            pieces: Vec::new(),
            lost: Vec::new(),
            left,
        };
        out.take(out.bytes.len())?;
        for (file, model) in pieces.each() {
            let file = Path::new(file);
            let Document {
                bytes,
                beside,
                lost,
            } = document(file, &model)?;
            out.take(bytes.len())?;
            let folder = file.with_file_name(folder_of(file).unwrap_or_default());
            let folder = folder.to_str().ok_or(KeptError::NotUtf8)?;
            for (name, picture) in beside {
                let path = format!("{folder}/{name}");
                if out.pictures.iter().all(|(known, _)| *known != path) {
                    out.take(picture.len())?;
                    out.pictures.push((path, picture));
                }
            }
            for what in lost {
                if !out.lost.contains(&what) {
                    out.lost.push(what);
                }
            }
            let file = file.to_str().ok_or(KeptError::NotUtf8)?;
            out.pieces.push((file.to_owned(), bytes));
        }
        Ok(out)
    }

    /// Counts bytes that are held until all is written.
    fn take(&mut self, bytes: usize) -> Result<(), ExportError> {
        self.left = self
            .left
            .checked_sub(bytes as u64)
            .ok_or_else(too_much_at_once)?;
        Ok(())
    }
}

fn too_much_at_once() -> ExportError {
    ExportError::Model(WriteError::Model(
        "the pieces, their pictures and what they take the place of need more memory than allowed \
         to be written all at once: fewer pictures, or smaller, or fewer pieces"
            .to_owned(),
    ))
}

/// The model in the format of a file: a GLB holds its pictures, an FBX has them beside.
fn document(file: &Path, model: &Model) -> Result<Document, ExportError> {
    check_format(file)?;
    let made = if is_fbx(file) {
        fbx::document(model, &folder_of(file).unwrap_or_default())
    } else {
        glb::document(model)
    };
    made.map_err(ExportError::Model)
}

impl Exports {
    /// Those of the project the opened folder is in: see [`project::root_of`]. Nothing is written.
    pub fn of(opened: &Folder) -> Result<Self, KeptError> {
        let project = project::open(opened)?;
        let whole = |folder: &Folder| folder.root().to_str().map(str::to_owned);
        Ok(Self {
            root: whole(&project).ok_or(KeptError::NotUtf8)?,
            opened: whole(opened).ok_or(KeptError::NotUtf8)?,
            files: Files::new(project.root(), EXPORTS, "export"),
            project,
        })
    }

    /// The root of the project.
    pub fn root(&self) -> &Path {
        self.project.root()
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
                Ok(understood(record, bytes)?)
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
        let mut contents = Contents::of(&self.project);
        let all: Vec<&Export> = listed.exports.iter().collect();
        let checked = self.look_at(&all, &mut contents);
        let (current, mut places): (Vec<_>, Vec<_>) = checked
            .into_iter()
            .map(|it| (it.is_current, it.place))
            .unzip();
        self.find_moved(listed, &mut places, &mut contents);
        let checked = current.into_iter().zip(places).zip(&listed.exports);
        checked
            .map(|((is_current, place), export)| {
                let checked = Checked { is_current, place };
                self.with_pictures(export, checked, &mut contents)
            })
            .collect()
    }

    /// The files that are the exports of a script, and need not be shown beside it: each is as it was
    /// written, where its record says or where it was moved. Not one that several records say, nor one of
    /// several that are the same: whose it is, nobody can tell.
    pub fn filed(&self, listed: &Listed, numbers: &mut Numbers) -> Filed {
        let mut contents = Contents {
            before: mem::take(numbers),
            ..Contents::of(&self.project)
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
                Place::There | Place::Piece(_) => (&export.file, Some(&*export.script)),
                Place::Moved(to) => (to, Some(&*export.script)),
                Place::Changed | Place::Several(_) | Place::Gone => (&export.file, None),
            };
            // Its pieces are exports as it is.
            let pieces = export.pieces.keys().filter_map(|piece| {
                let piece = Path::new(file).with_file_name(piece);
                piece.to_str().map(str::to_owned)
            });
            let pieces: Vec<String> = pieces.collect();
            for file in [file.to_owned()].into_iter().chain(pieces) {
                let known = found.entry(file);
                known.and_modify(|it| *it = None).or_insert(script);
            }
        }
        let found = found.into_iter();
        found
            .filter_map(|(file, script)| Some((self.whole(&file), self.whole(script?))))
            .collect()
    }

    /// The same for those of one script, which is a path of the project. What went in the others is not
    /// read, unless a file has to be looked for: it may be the one of another export.
    pub fn check_of(&self, listed: &Listed, script: &str) -> Vec<(Export, Checked)> {
        let mut contents = Contents::of(&self.project);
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
            let it = self.with_pictures(export, it, &mut contents);
            (export.clone(), it)
        })
        .collect()
    }

    /// An export that lacks one of its pictures or of its pieces is to be made again. They are looked
    /// for beside the file, wherever it is now. A piece that is not what was written is left, and
    /// said.
    fn with_pictures(&self, export: &Export, checked: Checked, contents: &mut Contents) -> Checked {
        let file = match &checked.place {
            Place::There => &export.file,
            Place::Moved(to) => to,
            Place::Changed | Place::Several(_) | Place::Gone | Place::Piece(_) => return checked,
        };
        let beside = |it: &str| Path::new(file).with_file_name(it);
        let beside = |it: &str| beside(it).to_str().map(str::to_owned);
        let mut is_whole = true;
        for (piece, content) in &export.pieces {
            let Some(piece) = beside(piece) else {
                continue;
            };
            match contents.number(&piece) {
                Ok(Some(number)) if number == *content => {}
                // Written again, it says why it cannot be.
                Ok(None) | Err(_) => is_whole = false,
                Ok(Some(_)) => {
                    return Checked {
                        place: Place::Piece(piece),
                        ..checked
                    };
                }
            }
        }
        let file = self.whole(file);
        is_whole &= export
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
            export.pieces(),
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
        let models = self.project.listed_again().models();
        if sizes.is_empty() || models.cut || !models.unread.is_empty() {
            return;
        }
        let mut found: HashMap<String, BTreeSet<String>> = HashMap::new();
        for model in models.files.iter().filter(|it| check_format(it).is_ok()) {
            // One that a link leads to is there twice.
            let Ok(real) = self.project.locate(model) else {
                continue;
            };
            let is_of_size = fs::metadata(&real).is_ok_and(|it| sizes.contains(&it.len()));
            let Some(file) = kept::path_in(self.root(), &real).filter(|_| is_of_size) else {
                continue;
            };
            if known.contains(file.as_str()) {
                continue;
            }
            if let Ok(Some(number)) = contents.number(&file) {
                found.entry(number).or_default().insert(file);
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
        self.origin_with(inputs, None)
    }

    /// The same, for an export in pieces.
    pub fn origin_in_pieces(&self, inputs: &Inputs, format: Format) -> Result<Origin, ExportError> {
        self.origin_with(inputs, Some(format))
    }

    fn origin_with(&self, inputs: &Inputs, pieces: Option<Format>) -> Result<Origin, ExportError> {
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
            &mut Contents::of(&self.project),
            inputs.variant.map(|it| it.number.as_str()),
            inputs.settings,
            inputs.detail,
            &sources,
            pieces,
        );
        Ok(Origin {
            script: kept::path_in(self.root(), inputs.script).ok_or(KeptError::NotUtf8)?,
            variant: inputs.variant.map(|it| it.file.clone()),
            settings: inputs.settings.clone(),
            detail: inputs.detail,
            made: made.map_err(|(path, error)| ExportError::Source(path, error))?,
            sources,
            pieces,
            elsewhere,
        })
    }

    /// Where a script is exported when nothing else is said: beside it, `chair.glb`, or
    /// `chair-meeting-room-light.glb`.
    pub fn default_file(
        &self,
        script: &Path,
        variant: Option<&Variant>,
        detail: Detail,
    ) -> Result<String, KeptError> {
        let mut name = kept::file_at(script)?.to_owned();
        if let Some(variant) = variant {
            name.push('-');
            name.push_str(&kept::slug(&variant.name, "variant"));
        }
        if detail == Detail::Light {
            name.push_str("-light");
        }
        let file = script.with_file_name(format!("{name}.glb"));
        kept::path_in(self.root(), &file).ok_or(KeptError::NotUtf8)
    }

    /// The path in the project of a file that somebody named, which may not be there. None when it is
    /// out of the project: such a file has no record. No link leads out of the project.
    pub fn file_at(&self, path: &Path) -> Result<Option<String>, ExportError> {
        check_format(path)?;
        self.path_at(path)
    }

    /// The same for the description of an export in pieces.
    pub fn description_at(&self, path: &Path) -> Result<Option<String>, ExportError> {
        check_description(path)?;
        self.path_at(path)
    }

    fn path_at(&self, path: &Path) -> Result<Option<String>, ExportError> {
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
        if !real.starts_with(self.root()) {
            return Ok(None);
        }
        let file = kept::path_in(self.root(), &real);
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
        let Some(export) = claimed(self.list()?, file)? else {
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
        self.write_with(origin, file, before, model, |_| {})
    }

    /// The same for an export in pieces: the model as it is seen is cut in pieces, its description is
    /// the file, and its pieces are written with it. A piece is only replaced when it holds what was
    /// written there. Those of before that are no longer used are taken away when they are as they
    /// were written, and left otherwise.
    pub fn write_in_pieces(
        &self,
        origin: &Origin,
        file: &str,
        before: Option<&Export>,
        (of, seen): (&pieces::Of, &Seen),
    ) -> Result<Written, ExportError> {
        let format = origin.pieces.unwrap_or(Format::Glb);
        check_description(Path::new(file))?;
        let folder = pieces::folder_of(Path::new(file));
        let folder = folder.ok_or_else(|| ExportError::Description(file.to_owned()))?;
        let pieces = pieces::cut(of, seen, &folder, format).map_err(ExportError::Model)?;
        self.write_pieces(
            origin,
            file,
            before,
            &pieces,
            Limits::default().memory,
            |_| {},
        )
    }

    fn write_pieces(
        &self,
        origin: &Origin,
        file: &str,
        before: Option<&Export>,
        pieces: &Pieces,
        memory: u64,
        meanwhile: impl FnMut(&Path),
    ) -> Result<Written, ExportError> {
        let out = Out::of_pieces(pieces, memory)?;
        self.write_out(origin, file, before, out, meanwhile)
    }

    /// `meanwhile` is what happens just before a file takes its place: nothing, but for a test.
    fn write_with(
        &self,
        origin: &Origin,
        file: &str,
        before: Option<&Export>,
        model: &Model,
        meanwhile: impl FnMut(&Path),
    ) -> Result<Written, ExportError> {
        let out = Out::of_model(Path::new(file), model)?;
        self.write_out(origin, file, before, out, meanwhile)
    }

    fn write_out(
        &self,
        origin: &Origin,
        file: &str,
        before: Option<&Export>,
        out: Out,
        meanwhile: impl FnMut(&Path),
    ) -> Result<Written, ExportError> {
        let Out {
            bytes,
            pictures: beside,
            pieces,
            lost,
            mut left,
        } = out;
        // What is on the disk is held too, to be put back.
        let mut held = move |there: Option<&Vec<u8>>| {
            let bytes = there.map_or(0, Vec::len) as u64;
            left = left.checked_sub(bytes).ok_or_else(too_much_at_once)?;
            Ok::<(), ExportError>(())
        };
        // From the folder of the file, then from the root of the project.
        let pictures: BTreeSet<String> = beside.iter().map(|(path, _)| path.clone()).collect();
        let from_root = |path: &str| Path::new(file).with_file_name(path);
        let mut folders = BTreeSet::new();
        for (path, _) in beside.iter().chain(&pieces) {
            let folder = from_root(path);
            let folder = folder.parent().and_then(Path::to_str);
            folders.insert(folder.ok_or(KeptError::NotUtf8)?.to_owned());
        }
        let mut to_make = vec![EXPORTS];
        to_make.extend(folders.iter().map(String::as_str));
        let folders = kept::not_there(self.root(), &to_make);
        kept::or_no_folder(self.root(), &to_make, || {
            let _lock = self.lock()?;
            self.is_still(before, file)?;
            if let Some(other) = before.filter(|it| !origin.is_of(it)) {
                return Err(ExportError::Taken(Box::new(other.clone())));
            }
            let path = self.whole(file);
            let there = self.bytes_at(&path)?;
            held(there.as_ref())?;
            match &there {
                None => is_alone(&path)?,
                Some(there) if *there == bytes => {}
                Some(there) => match before {
                    Some(before) if before.content == number_of(there) => {}
                    Some(_) => return Err(ExportError::NotAsWritten(file.to_owned())),
                    None => return Err(ExportError::Foreign(file.to_owned())),
                },
            }

            let mut steps = Vec::with_capacity(beside.len() + pieces.len() + 2);
            for (name, picture) in beside {
                let at = from_root(&name);
                let at = at.to_str().ok_or(KeptError::NotUtf8)?;
                let (folder, _) = at.rsplit_once('/').unwrap_or(("", at));
                let path = kept::make_folder(self.root(), folder)?.join(file_name(at));
                let there = self.bytes_at(&path)?;
                held(there.as_ref())?;
                if there.as_ref().is_some_and(|there| *there != picture) {
                    return Err(ExportError::Picture(at.to_owned()));
                }
                steps.push(Step {
                    path,
                    before: there,
                    after: Some(picture),
                });
            }
            let ours = before.map(|it| &it.pieces);
            let mut written = BTreeMap::new();
            for (name, piece) in pieces {
                let at = from_root(&name);
                let at = at.to_str().ok_or(KeptError::NotUtf8)?;
                let (folder, _) = at.rsplit_once('/').unwrap_or(("", at));
                let path = kept::make_folder(self.root(), folder)?.join(file_name(at));
                let there = self.bytes_at(&path)?;
                held(there.as_ref())?;
                if let Some(there) = there.as_ref().filter(|there| **there != piece) {
                    let said = ours.and_then(|ours| ours.get(&name));
                    if said != Some(&number_of(there)) {
                        return Err(ExportError::Piece(at.to_owned()));
                    }
                }
                written.insert(name, number_of(&piece));
                steps.push(Step {
                    path,
                    before: there,
                    after: Some(piece),
                });
            }
            let (mut removed, mut left) = (Vec::new(), Vec::new());
            for (name, content) in ours.into_iter().flatten() {
                if written.contains_key(name) {
                    continue;
                }
                let at = from_root(name);
                let at = at.to_str().ok_or(KeptError::NotUtf8)?.to_owned();
                let path = self.whole(&at);
                // Gone with its folder already.
                if !path.parent().is_some_and(Path::is_dir) {
                    continue;
                }
                match self.bytes_at(&path)? {
                    None => {}
                    Some(there) if number_of(&there) == *content => {
                        held(Some(&there))?;
                        removed.push(at);
                        steps.push(Step {
                            path,
                            before: Some(there),
                            after: None,
                        });
                    }
                    Some(_) => left.push(at),
                }
            }

            let text = text_of(origin, file, before, &bytes, &pictures, &written)?;
            if text.len() > MOST_BYTES && !written.is_empty() {
                let what = format!(
                    "the record of its {} pieces would be larger than a record may be, {} KiB: fewer \
                     sources, or fewer changes on one occurrence, make fewer pieces",
                    written.len(),
                    MOST_BYTES >> 10
                );
                return Err(ExportError::Model(WriteError::Model(what)));
            }
            let record = match before {
                Some(before) => before.record.clone(),
                None => {
                    let stem = Path::new(file).file_stem().unwrap_or_default();
                    self.files.free(&stem.to_string_lossy())?
                }
            };
            // Before it is there: what would not be read again is not written.
            let export = understood(&record, text.into_bytes())?;
            steps.extend([
                Step {
                    path,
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
            Ok(Written {
                export,
                is_unchanged: steps.is_empty(),
                lost,
                undo: Undo { steps, folders },
                removed,
                left,
            })
        })
    }

    /// Puts the disk back as it was before some exports, to the byte: all of their files, or none. Those
    /// that something else wrote since are left, and so are then all the others.
    pub fn take_back(&self, undo: &Undo) -> Result<(), ExportError> {
        kept::or_no_folder(self.root(), &[EXPORTS], || {
            let _lock = self.lock()?;
            for step in &undo.steps {
                is_no_link(step.path.parent().unwrap_or(&step.path))?;
            }
            let steps: Vec<Step> = undo.steps.iter().rev().map(Step::reversed).collect();
            rewrite::all(&steps).map_err(ExportError::from)
        })?;
        // Once the lock is no longer held in it. One where something else came stays.
        kept::remove_empty(&undo.folders);
        Ok(())
    }

    /// Says in the record where the file is now, as [`Place::Moved`] gives it. No other byte changes.
    pub fn follow(&self, export: &Export, file: &str) -> Result<Export, ExportError> {
        let _lock = self.lock()?;
        self.is_still(Some(export), file)?;
        let there = Contents::of(&self.project).number(file);
        if there.ok().flatten().as_ref() != Some(&export.content) {
            return Err(ExportError::NotAsWritten(file.to_owned()));
        }
        let text = utf8(&export.bytes)?;
        let text = text::with_values(text, &[(FILE, text::on_one_line(file))])?;
        let new = understood(&export.record, text.into_bytes())?;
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
        match claimed(self.list()?, file)? {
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

    fn whole(&self, file: &str) -> PathBuf {
        self.root().join(file)
    }
}

impl Origin {
    /// Whether an export is of the same script and of the same variant.
    fn is_of(&self, export: &Export) -> bool {
        let is_same_kind = self.pieces.is_some() == export.pieces().is_some();
        self.script == export.script && self.variant == export.variant && is_same_kind
    }

    /// Other settings are for a file that somebody named.
    fn takes_over(&self, export: &Export, is_named: bool) -> bool {
        let is_as_asked = export.settings == self.settings && export.detail == self.detail;
        self.is_of(export) && (is_named || is_as_asked)
    }
}

/// Refuses a folder that is not there, or that a link leads to.
fn is_no_link(folder: &Path) -> Result<(), ExportError> {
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
fn claimed(listed: Listed, file: &str) -> Result<Option<Export>, ExportError> {
    if listed.cut {
        return Err(ExportError::TooMany);
    }
    let one = one_case(file);
    for (path, why) in &listed.unread {
        if let KeptError::Text(TextError::Newer(version)) = why
            && file_said_in(path).is_none_or(|said| one_case(&said) == one)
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
fn file_said_in(record: &Path) -> Option<String> {
    let bytes = trials::bytes_of(record).ok()??;
    let document = text::parsed(utf8(&bytes).ok()?).ok()?;
    kept::inside(document.get(FILE)?.as_str()?)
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
    known: HashMap<String, Option<String>>,
    /// What was read another time, and what is now.
    before: Numbers,
    read: Numbers,
}

impl<'a> Contents<'a> {
    fn of(project: &'a Folder) -> Self {
        Self {
            project,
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
        if let Some(number) = self.of_variant(file) {
            self.known.insert(file.to_owned(), Some(number.clone()));
            return Ok(Some(number));
        }
        let number = match self.project.locate(&self.project.root().join(file)) {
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

/// A number made from all that goes in an export, and from nothing of the machine: no date, no whole
/// path, and no order of a folder. A file that is not there counts too: the script may have looked for
/// it. An error gives the file that cannot be read.
fn made(
    contents: &mut Contents,
    variant: Option<&str>,
    settings: &Choices,
    detail: Detail,
    sources: &BTreeSet<String>,
    pieces: Option<Format>,
) -> Result<String, (String, io::Error)> {
    let mut own = Changes::default();
    own.put_choices(settings.clone());
    let mut heading = vec![
        format!("kassets {MADE_BY}"),
        format!("detail {}", detail_word(detail)),
        format!("variant {}", variant.unwrap_or("-")),
        format!("settings {}", text::number_of(&own)),
    ];
    // Only then: the number of an export in one file is the one of before.
    if let Some(format) = pieces {
        heading.push(format!("pieces {}", format.extension()));
    }
    let mut number = Number::default();
    for line in heading {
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
    pieces: &BTreeMap<String, String>,
) -> Result<String, TextError> {
    let read = match before {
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
    let had_pieces = before.is_some_and(|it| !it.pieces.is_empty());
    let pieces = if pieces.is_empty() {
        had_pieces.then(|| Array::new().into())
    } else {
        Some(pieces_by_line(pieces))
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
        (PIECES, pieces),
    ];
    let own = own
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)));
    let own: Vec<(&str, Value)> = own.collect();
    let mut changes = read.changes.clone();
    changes.put_choices(origin.settings.clone());
    let text = text::write_whole(&changes, &read.unknown, &own)?;
    Ok(text::with_ends_of(before.map(|it| &*it.bytes), &text))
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

/// The pieces, a file and its content on each line.
fn pieces_by_line(pieces: &BTreeMap<String, String>) -> Value {
    let mut list = Array::new();
    for (file, content) in pieces {
        let mut piece = InlineTable::new();
        piece.insert(FILE, text::on_one_line(file));
        piece.insert(CONTENT, text::on_one_line(content));
        piece.fmt();
        let mut piece = Value::InlineTable(piece);
        piece.decor_mut().set_prefix("\n  ");
        list.push_formatted(piece);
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

/// The last step of a path with `/` between its folders.
fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn utf8(bytes: &[u8]) -> Result<&str, TextError> {
    str::from_utf8(bytes).map_err(|_| TextError::NotUnderstood("it is not UTF-8".to_owned()))
}

fn understood(record: &str, bytes: Vec<u8>) -> Result<Export, TextError> {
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
    let export = Export {
        record: record.to_owned(),
        file: path(FILE)?,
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
        pieces: match item(PIECES) {
            None => BTreeMap::new(),
            Some(pieces) => {
                let wrong = || {
                    wrong(format!(
                        "`{PIECES}` is not a list of files with their contents"
                    ))
                };
                let all = pieces.as_array().ok_or_else(wrong)?;
                let mut known = BTreeMap::new();
                for piece in all {
                    let piece = piece.as_inline_table().ok_or_else(wrong)?;
                    let file = piece
                        .get(FILE)
                        .and_then(Value::as_str)
                        .and_then(kept::inside);
                    let content = piece.get(CONTENT).and_then(Value::as_str);
                    let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
                    let content = content.filter(|it| it.len() == 64 && it.bytes().all(is_digit));
                    let (Some(file), Some(content)) = (file, content) else {
                        return Err(wrong());
                    };
                    known.insert(file, content.to_owned());
                }
                known
            }
        },
        bytes,
    };
    if let Some(what) = out_of_its_pieces(&export) {
        return Err(wrong(what));
    }
    Ok(export)
}

/// What of an export in pieces is not where its pieces are: they are directly in `<stem>_pieces/`
/// beside the description, each with the extension of a piece, and their pictures in a folder of
/// each beside it. A record that says another file would have it written over, or taken away.
fn out_of_its_pieces(export: &Export) -> Option<String> {
    let first = export.pieces.keys().next()?;
    let file = Path::new(&export.file);
    let folder = crate::pieces::folder_of(file).filter(|_| has_extension(file, "json"));
    let Some(folder) = folder else {
        return Some(format!("`{FILE}` of pieces is not a description"));
    };
    let format = Format::of_file(first);
    let mut stems = HashSet::new();
    for piece in export.pieces.keys() {
        let Some(stem) = piece_stem(piece, &folder, format) else {
            return Some(format!(
                "`{PIECES}` says {piece}, which is not one of its pieces"
            ));
        };
        stems.insert(stem);
    }
    let is_picture = |picture: &str| {
        let rest = picture.strip_prefix(&folder)?.strip_prefix('/')?;
        let (beside, name) = rest.split_once('/')?;
        let stem = beside.strip_suffix("_textures")?;
        (stems.contains(stem) && !name.is_empty() && !name.contains('/')).then_some(())
    };
    let wrong = export
        .pictures
        .iter()
        .find(|it| is_picture(it.as_str()).is_none());
    wrong.map(|picture| format!("`{PICTURES}` says {picture}, which is not one of its pieces"))
}

/// The name of a piece without its extension, when it is directly in its folder with that of its
/// format.
fn piece_stem<'a>(piece: &'a str, folder: &str, format: Option<Format>) -> Option<&'a str> {
    let name = piece.strip_prefix(folder)?.strip_prefix('/')?;
    let stem = name.strip_suffix(format?.extension())?.strip_suffix('.')?;
    (!stem.is_empty() && !name.contains('/')).then_some(stem)
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;
    use crate::model::Part;
    use crate::pieces::{Piece, Region};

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
        let script = root.join("chair.luau");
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
                exports.write_with(origin, "chair.glb", before.as_ref(), model, |_| {
                    placed += 1;
                    assert!(placed <= rank, "cut");
                })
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

    /// All the files under a folder, with what they hold.
    fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut next = vec![root.to_owned()];
        while let Some(folder) = next.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    next.push(path);
                } else {
                    found.insert(path.clone(), fs::read(&path).unwrap());
                }
            }
        }
        found
    }

    /// A street whose parts are each a piece of these names.
    fn street() -> Model {
        let mut street = named("street");
        for name in ["lamp", "bench", "tree"] {
            street.parts.push(Part {
                parent: Some(0),
                ..named(name).parts.remove(0)
            });
        }
        street
    }

    fn pieces_of<'a>(model: &'a Model, names: &[&str], description: &str) -> Pieces<'a> {
        let all = names.iter().enumerate().map(|(at, name)| Piece {
            file: format!("street_pieces/{name}.glb"),
            name: (*name).to_owned(),
            region: Region::of(model, vec![at]),
        });
        Pieces {
            description: description.as_bytes().to_vec(),
            model,
            pieces: all.collect(),
        }
    }

    #[test]
    fn a_failure_among_the_pieces_leaves_all_as_it_was() {
        let home = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(home.path()).unwrap();
        let script = root.join("street.luau");
        fs::write(&script, "one").unwrap();
        let exports = Exports::of(&Folder::open(&root).unwrap()).unwrap();
        let inputs = Inputs {
            script: &script,
            variant: None,
            settings: &Choices::default(),
            detail: Detail::Fine,
            files: &[],
        };
        let origin = exports.origin_in_pieces(&inputs, Format::Glb).unwrap();
        let model = street();
        let first = pieces_of(&model, &["street", "lamp", "bench"], "{}\n");
        let one = exports.write_pieces(&origin, "street.json", None, &first, u64::MAX, |_| {});
        let one = one.unwrap().export;
        let before = files(&root);
        let record = root.join(one.record_path());

        // Another piece, one less, and another description: somebody writes the record meanwhile.
        let second = pieces_of(&model, &["street", "lamp", "tree"], "{ }\n");
        let written = exports.write_pieces(
            &origin,
            "street.json",
            Some(&one),
            &second,
            u64::MAX,
            |path| {
                if path == record {
                    fs::write(path, "mine").unwrap();
                }
            },
        );
        assert!(
            matches!(written, Err(ExportError::Stopped(_))),
            "{written:?}"
        );
        let mut now = files(&root);
        assert_eq!(now.remove(&record).unwrap(), b"mine");
        let mut was = before;
        was.remove(&record);
        assert_eq!(now, was);
    }

    #[test]
    fn what_the_pieces_hold_at_once_is_bounded() {
        let home = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(home.path()).unwrap();
        let script = root.join("street.luau");
        fs::write(&script, "one").unwrap();
        let exports = Exports::of(&Folder::open(&root).unwrap()).unwrap();
        let inputs = Inputs {
            script: &script,
            variant: None,
            settings: &Choices::default(),
            detail: Detail::Fine,
            files: &[],
        };
        let origin = exports.origin_in_pieces(&inputs, Format::Glb).unwrap();
        let model = street();
        let pieces = pieces_of(&model, &["street", "lamp", "bench", "tree"], "{}\n");
        let written = exports.write_pieces(&origin, "street.json", None, &pieces, 64, |_| {});
        let Err(ExportError::Model(WriteError::Model(why))) = written else {
            panic!("{written:?}");
        };
        assert!(why.contains("memory"), "{why}");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }

    #[test]
    fn what_somebody_writes_meanwhile_is_theirs() {
        let home = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(home.path()).unwrap();
        let script = root.join("chair.luau");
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
        let written = exports.write_with(&origin, "chair.glb", None, &named("one"), |_| {
            fs::write(&file, "mine").unwrap();
        });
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
        let written = exports.write_with(&origin, "chair.glb", Some(&one), &two, |path| {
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
