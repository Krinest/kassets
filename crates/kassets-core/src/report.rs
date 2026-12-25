//! What a reader has to say: a finding when the model is still shown, an error when it is not.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Serialize, Serializer};

use crate::folder::FolderError;
use crate::limits::Over;
use crate::model::Model;

/// Something to know about a model that was read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    pub kind: FindingKind,
    /// Where in the file, in its own words: `meshes[2].primitives[0]`. The first place when the
    /// same thing is true of several. Empty when the reader knows none.
    #[serde(serialize_with = "or_null")]
    pub place: String,
    /// A plain sentence.
    #[serde(rename = "message")]
    pub what: String,
    /// In how many places.
    pub count: usize,
    /// The part it is about, by its path, the first one when there are several. None when it is about
    /// something else, or when the place does not tell which one it is.
    pub object: Option<String>,
    /// The material it is about, by its key. With `object`, the material of that part.
    pub material: Option<String>,
    /// The limit of the project that the model goes over. None for anything else.
    pub limit: Option<Box<Over>>,
    /// What else there is to say of two faces in one plane. None for any other kind.
    pub conflict: Option<Box<Conflict>>,
}

/// A material of a part, by their places in the model.
pub type Side = (usize, Option<usize>);

/// The faces that share a plane with those a finding is about.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Conflict {
    /// Those of the finding, then these.
    #[serde(skip)]
    pub sides: [Side; 2],
    /// The path of their part, which may be the one of the finding.
    pub object: String,
    /// The key of their material.
    pub material: Option<String>,
    /// What both cover, in square metres.
    pub area_m2: f64,
    /// A place that both cover, in metres, in the model.
    pub at_m: [f64; 3],
    /// The lines of the scripts that led to each of the two, in the order of `sides`. None when no
    /// script did, or when it was not asked.
    pub lines: Option<[Vec<ScriptLine>; 2]>,
}

/// A line of a script.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScriptLine {
    /// The script, as an error names it.
    pub file: String,
    /// From 1.
    pub line: u32,
}

impl Finding {
    /// One that is true in one place, about no part and no material.
    pub fn new(kind: FindingKind, place: impl Into<String>, what: impl Into<String>) -> Self {
        Self {
            kind,
            place: place.into(),
            what: what.into(),
            count: 1,
            object: None,
            material: None,
            limit: None,
            conflict: None,
        }
    }

    pub fn about(self, object: Option<String>, material: Option<String>) -> Self {
        Self {
            object,
            material,
            ..self
        }
    }
}

fn or_null<S: Serializer>(place: &str, serializer: S) -> Result<S::Ok, S::Error> {
    (!place.is_empty()).then_some(place).serialize(serializer)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// The file uses something Kassets does not read. The rest is shown.
    NotRead,
    /// A texture is outside the opened folder, or on the network. It was not opened.
    Outside,
    /// A texture was not found where the model says it is.
    NotFound,
    /// A value makes no sense. It was replaced or left out.
    Damaged,
    /// The model has no normals: they were computed.
    NoNormals,
    /// Several files could be a texture: none is used.
    Ambiguous,
    /// The search for textures reached a limit before it saw the whole folder.
    SearchStopped,
    /// A material has a picture, and a surface has no texture coordinates to put it with.
    NoUvs,
    /// Triangles of a part show their back where their front should be.
    InsideOut,
    /// Two faces are in one plane, one over a part of the other.
    FacesInConflict,
    /// The model is under a centimetre.
    TooSmall,
    /// The model is over a kilometre.
    TooBig,
    /// The project corrects the size of the model, or may, and it could not be done.
    NotCorrected,
    /// The file holds an animation and no mesh: nothing to show, and nothing wrong with it.
    AnimationOnly,
    /// No triangle is shown.
    NothingShown,
    /// What is kept of the model is for a part it does not have.
    PartGone,
    /// Parts that a script gives one name in one place.
    SameName,
    /// A variant says something of the settings that the script does not take as it is.
    SettingUnmet,
    /// Not all the settings of a script were tried.
    NotTried,
    /// The model goes over a limit of its project.
    OverLimit,
}

impl FindingKind {
    /// Whether this is an error of the model rather than a warning. A finding goes with a model that
    /// is shown, so only what the project forbids is one: what stops a model from being shown is a
    /// [`ReadError`]. Every command asks here, and a new kind has to answer.
    pub fn is_error(self) -> bool {
        match self {
            Self::NotRead
            | Self::Outside
            | Self::NotFound
            | Self::Damaged
            | Self::NoNormals
            | Self::Ambiguous
            | Self::SearchStopped
            | Self::NoUvs
            | Self::InsideOut
            | Self::FacesInConflict
            | Self::TooSmall
            | Self::TooBig
            | Self::NotCorrected
            | Self::AnimationOnly
            | Self::NothingShown
            | Self::PartGone
            | Self::SameName
            | Self::SettingUnmet
            | Self::NotTried => false,
            Self::OverLimit => true,
        }
    }
}

/// Why a model could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    /// The model, as it was asked for.
    pub file: PathBuf,
    pub kind: ReadErrorKind,
    /// Where in the file. Empty when it is the file as a whole.
    pub place: String,
    /// A plain sentence.
    pub what: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadErrorKind {
    /// A file is missing or cannot be opened.
    Unreadable,
    /// What is in the file is cut, wrong or contradicts itself.
    Damaged,
    /// The file is of a kind, or needs a feature, that Kassets does not read.
    NotRead,
    /// The geometry is outside the opened folder, or on the network.
    Outside,
    /// The file asks for more than the limits.
    TooLarge,
}

impl ReadError {
    /// A model whose own file is not read.
    pub fn of_file(file: &Path, error: FolderError) -> Self {
        let Problem { kind, place, what } = Problem::file("", error);
        Self {
            file: file.to_owned(),
            kind,
            place,
            what,
        }
    }

    /// Whether the model itself is not there, and not a file it needs.
    pub fn is_not_there(&self) -> bool {
        self.place.is_empty() && self.what == FolderError::NotFound.to_string()
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.file.display())?;
        if !self.place.is_empty() {
            write!(f, "{}: ", self.place)?;
        }
        f.write_str(&self.what)
    }
}

impl std::error::Error for ReadError {}

/// An error of a reader, before the name of the file is put on it.
#[derive(Debug)]
pub(crate) struct Problem {
    pub kind: ReadErrorKind,
    pub place: String,
    pub what: String,
}

impl Problem {
    pub fn new(kind: ReadErrorKind, place: impl Into<String>, what: impl Into<String>) -> Self {
        Self {
            kind,
            place: place.into(),
            what: what.into(),
        }
    }

    pub fn damaged(place: impl Into<String>, what: impl Into<String>) -> Self {
        Self::new(ReadErrorKind::Damaged, place, what)
    }

    pub fn file(place: impl Into<String>, error: FolderError) -> Self {
        let kind = match error {
            FolderError::Address | FolderError::Outside => ReadErrorKind::Outside,
            FolderError::TooLarge { .. } => ReadErrorKind::TooLarge,
            FolderError::NotFound | FolderError::NotAFile | FolderError::Io(_) => {
                ReadErrorKind::Unreadable
            }
        };
        Self::new(kind, place, error.to_string())
    }
}

/// The different sentences a reading may say: a file can name a million textures that are not
/// there.
const MOST_FINDINGS: usize = 100_000;

/// The bytes the names of the parts and of the materials may take in the findings of a reading: a
/// thousand of them may be about one material whose name is as long as the file.
pub(crate) const MOST_NAMES: usize = 16 << 20;

/// What a place of a file is in the model, by its index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum About {
    Part(usize),
    Material(usize),
}

/// Tells what a place is, if it is one thing of the model.
pub(crate) type Naming = Box<dyn Fn(&str) -> Option<About> + Send>;

/// The findings of a reading: the same sentence is kept once, with its count.
#[derive(Default)]
pub(crate) struct Findings {
    list: Vec<Finding>,
    known: HashMap<(FindingKind, String), usize>,
}

/// What the places of a file are in the model, for those that have one name each.
#[derive(Default)]
pub(crate) struct Named(HashMap<String, (u32, Option<About>)>);

impl Named {
    /// `id` is the one of the thing in the file. Two things of one name cannot be told apart, and
    /// one that is at several places of the model is at the first.
    pub fn add(&mut self, place: String, id: u32, about: About) {
        match self.0.entry(place) {
            Entry::Vacant(new) => {
                new.insert((id, Some(about)));
            }
            Entry::Occupied(mut known) if known.get().0 != id => known.get_mut().1 = None,
            Entry::Occupied(_) => {}
        }
    }

    pub fn get(&self, place: &str) -> Option<About> {
        self.0.get(place)?.1
    }
}

impl Findings {
    pub fn add(&mut self, kind: FindingKind, place: impl Into<String>, what: impl Into<String>) {
        self.push(Finding::new(kind, place, what));
    }

    /// The same for one that says what it is about.
    pub fn push(&mut self, mut finding: Finding) {
        let mut key = (finding.kind, finding.what.clone());
        if self.list.len() >= MOST_FINDINGS && !self.known.contains_key(&key) {
            let what = "what else there is to say is not listed";
            finding = Finding::new(FindingKind::NotRead, "", what);
            key = (finding.kind, finding.what.clone());
        }
        if let Some(&at) = self.known.get(&key) {
            self.list[at].count += 1;
            return;
        }
        self.known.insert(key, self.list.len());
        self.list.push(finding);
    }

    /// Says which part, or which material, each of them is about, by its place.
    pub fn name(&mut self, model: &Model, about: impl Fn(&str) -> Option<About>) {
        let mut left = MOST_NAMES;
        for finding in &mut self.list {
            let (name, named) = match about(&finding.place) {
                Some(About::Part(part)) => (model.part_path(part), &mut finding.object),
                Some(About::Material(at)) => (model.material_key(at), &mut finding.material),
                None => continue,
            };
            let Some(after) = left.checked_sub(name.len()) else {
                return;
            };
            left = after;
            *named = Some(name);
        }
    }

    /// Puts others after these. No two readings of one thing say the same sentence.
    pub fn append(&mut self, others: Findings) {
        for finding in others.list {
            let key = (finding.kind, finding.what.clone());
            self.known.insert(key, self.list.len());
            self.list.push(finding);
        }
    }

    pub fn into_vec(self) -> Vec<Finding> {
        self.list
    }
}

/// A text made by a library, that may hold a whole string of the file.
pub(crate) fn shortened(text: &str) -> String {
    const LONGEST: usize = 300;
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// A name written in a file, fit for a sentence: quoted, short, and without the characters that
/// would act on a terminal.
pub(crate) fn quoted(name: &str) -> String {
    const LONGEST: usize = 200;
    match name.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{:?}…", &name[..end]),
        None => format!("{name:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_without_end_are_counted_and_not_kept() {
        let mut findings = Findings::default();
        for index in 0..MOST_FINDINGS + 5 {
            findings.add(FindingKind::NotFound, "", format!("texture {index}"));
        }
        findings.add(FindingKind::NotFound, "", "texture 0");
        let list = findings.into_vec();
        assert_eq!(list.len(), MOST_FINDINGS + 1);
        assert_eq!((list[0].count, list[MOST_FINDINGS].count), (2, 5));
    }
}
