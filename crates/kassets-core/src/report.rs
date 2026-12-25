//! What a reader has to say: a finding when the model is still shown, an error when it is not.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Serialize, Serializer};

use crate::folder::FolderError;

/// Something to know about a model that was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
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
}

impl FindingKind {
    /// Whether this is an error of the model rather than a warning. A finding goes with a model
    /// that is shown, so none is today: what stops a model from being shown is a [`ReadError`].
    /// Every command asks here, and a new kind has to answer.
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
            | Self::TooSmall
            | Self::TooBig
            | Self::NotCorrected
            | Self::AnimationOnly
            | Self::NothingShown
            | Self::PartGone
            | Self::SameName
            | Self::SettingUnmet
            | Self::NotTried => false,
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

/// The findings of a reading: the same sentence is kept once, with its count.
#[derive(Default)]
pub(crate) struct Findings {
    list: Vec<Finding>,
    known: HashMap<(FindingKind, String), usize>,
}

impl Findings {
    pub fn add(&mut self, kind: FindingKind, place: impl Into<String>, what: impl Into<String>) {
        let mut key = (kind, what.into());
        if self.list.len() >= MOST_FINDINGS && !self.known.contains_key(&key) {
            key = (
                FindingKind::NotRead,
                "what else there is to say is not listed".into(),
            );
        }
        if let Some(&at) = self.known.get(&key) {
            self.list[at].count += 1;
            return;
        }
        let (kind, what) = key;
        self.known.insert((kind, what.clone()), self.list.len());
        self.list.push(Finding {
            kind,
            place: place.into(),
            what,
            count: 1,
        });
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
