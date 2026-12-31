//! What a reader has to say: a finding when the model is still shown, an error when it is not.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Serialize, Serializer};

use crate::folder::FolderError;
use crate::limits::Over;
use crate::meets::Meeting;
use crate::model::Model;
use crate::solids::grouped;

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
    /// The texture that is left out, by its place in the model. For the window: the command line does
    /// not say it.
    #[serde(skip)]
    pub texture: Option<usize>,
    /// The limit of the project that the model goes over. None for anything else.
    pub limit: Option<Box<Over>>,
    /// What else there is to say of two faces in one plane. None for any other kind.
    pub conflict: Option<Box<Conflict>>,
    /// What a piece that a hand put meets, for the window to act on it: the sentence says it already. None
    /// for any other kind.
    #[serde(skip)]
    pub meeting: Option<Box<Meeting>>,
    /// The pieces that `--as-script` gives back for this not to be said any more, by their paths: the command line
    /// ends the sentence with it. Empty for any other kind.
    #[serde(skip)]
    pub gives_back: Vec<String>,
    /// A setting that the text of the places keeps for a piece and that its model does not have: `ka place --setting
    /// NAME=` takes it out, and the command line ends the sentence with it. None for anything else.
    #[serde(skip)]
    pub dead: Option<Box<DeadSetting>>,
}

/// A setting that the text of the places keeps for a piece, and that its model does not have any more.
#[derive(Clone, Debug, PartialEq)]
pub struct DeadSetting {
    /// The script that asks for that text, as the errors say it: the one that `ka place` is given.
    pub script: String,
    /// The path of the piece.
    pub key: String,
    pub name: String,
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
            texture: None,
            limit: None,
            conflict: None,
            meeting: None,
            gives_back: Vec::new(),
            dead: None,
        }
    }

    pub(crate) fn without(self, texture: usize) -> Self {
        Self {
            texture: Some(texture),
            ..self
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

/// The sentence of a finding in two, for a line that has no room for all of it: what is wrong, then what
/// is said after the colon, which is why, or what can be done.
pub fn in_two(what: &str) -> (&str, Option<&str>) {
    // A name of the file may hold anything, but it is quoted.
    let (mut is_quoted, mut is_escaped) = (false, false);
    for (at, letter) in what.char_indices() {
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' if is_quoted => is_escaped = true,
            '"' => is_quoted = !is_quoted,
            ':' if !is_quoted && what[at..].starts_with(": ") => {
                return (&what[..at], Some(&what[at + 2..]));
            }
            _ => {}
        }
    }
    (what, None)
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
    /// The picture of a material is far longer one way than the other on a part.
    Stretched,
    /// The texture coordinates of a part are on lines of its picture.
    FlatUvs,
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
    /// The project leaves materials out of the checks, or may, and which ones is not known.
    NotLeftOut,
    /// The file holds an animation and no mesh: nothing to show, and nothing wrong with it.
    AnimationOnly,
    /// No triangle is shown.
    NothingShown,
    /// What is kept of the model is for a part it does not have.
    PartGone,
    /// A variant says how long a pattern is where no texture of a change is worn: nothing changes.
    PatternAlone,
    /// Parts that a script gives one name in one place.
    SameName,
    /// A variant says something of the settings that the script does not take as it is.
    SettingUnmet,
    /// A place that a hand gave to a piece is not put on: the piece is not there, or is not one that the
    /// script places, or the place makes no sense.
    NotPlaced,
    /// The script puts a piece elsewhere since a hand moved it, turned it or took it away.
    MovedSince,
    /// A piece that a hand put goes through another thing of the model.
    GoesThrough,
    /// A piece that a hand put is near nothing.
    TouchesNothing,
    /// A piece that a hand put stands where a movement moves a part.
    InTheWay,
    /// A change of a variant has a key that is not known: it changes nothing.
    UnknownKey,
    /// A piece that a hand put stays there, where the script goes on moving it along a movement.
    OutOfMotion,
    /// Not all the settings of a script were tried.
    NotTried,
    /// An open skin of a script goes through the flat piece that closes it: its outside may be its
    /// inside.
    SideNotSure,
    /// A material is cut out by the alpha of a picture that has none: nothing is cut.
    CutsNothing,
    /// A part is to be broken into pieces, and cannot be: a shape of it is open, it is a file, it has no shape, or
    /// it is smaller than its pieces.
    CannotBreak,
    /// The pieces of a part are in several groups that touch nowhere, before anything hits it.
    InSeveral,
    /// One piece of a part of several shapes is most of it, as they go through each other: it hardly breaks.
    HardlyBreaks,
    /// A fixing is too far from a part that it holds: it holds nothing.
    HoldsNothing,
    /// A fixing is as near to two pieces of a part, or nearly: a hair decides which one it goes with.
    BetweenPieces,
    /// A fixing is left out, as what it holds is hidden, or its point, or as a hand moved a part of it or took it away.
    FixingLeftOut,
    /// A fixing is as near to two bits of a rope that comes back on itself: the first is taken.
    TwoPlaces,
    /// A script asks for a module, and the project does not say whether it is on, or what it says is not
    /// understood.
    ModuleNotSaid,
    /// The model goes over a limit of its project.
    OverLimit,
    /// A script says that its model is an asset, or an assembly, and it is not.
    WrongKind,
    /// A movement that a script declares cannot be noted: it changes more than places, goes too fast,
    /// or the script gives no model on its way.
    MotionRefused,
    /// A movement that a script declares moves no part: it has no clip.
    MovesNothing,
    /// A movement that a script declares moves what a model that is placed holds: a build for an engine, which
    /// the project asks for, leaves that out.
    MotionLeftOut,
    /// A part turns around an axis that is far from its own origin, and its movement takes many moments
    /// for it.
    FarPivot,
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
            | Self::Stretched
            | Self::FlatUvs
            | Self::InsideOut
            | Self::FacesInConflict
            | Self::TooSmall
            | Self::TooBig
            | Self::NotCorrected
            | Self::NotLeftOut
            | Self::AnimationOnly
            | Self::NothingShown
            | Self::PartGone
            | Self::PatternAlone
            | Self::SameName
            | Self::SettingUnmet
            | Self::NotPlaced
            | Self::MovedSince
            | Self::GoesThrough
            | Self::TouchesNothing
            | Self::InTheWay
            | Self::OutOfMotion
            | Self::UnknownKey
            | Self::NotTried
            | Self::SideNotSure
            | Self::CutsNothing
            | Self::CannotBreak
            | Self::InSeveral
            | Self::HardlyBreaks
            | Self::BetweenPieces
            | Self::FixingLeftOut
            | Self::TwoPlaces
            | Self::ModuleNotSaid
            | Self::MovesNothing
            | Self::MotionLeftOut
            | Self::FarPivot => false,
            Self::OverLimit | Self::WrongKind | Self::HoldsNothing | Self::MotionRefused => true,
        }
    }

    /// What is said at once of so many findings of this kind: the same thing, true of several parts,
    /// materials or textures. None for a kind whose findings are each something else.
    pub fn of_several(self, count: usize) -> Option<String> {
        let what = match self {
            Self::InsideOut => "parts are inside out: in whole or in part",
            Self::FacesInConflict => "places have two faces in one plane: they flicker",
            Self::Stretched => {
                "parts have a stretched picture: their texture coordinates do not follow their shape"
            }
            Self::FlatUvs => {
                "parts have a picture drawn as lines: their texture coordinates hold no surface"
            }
            Self::NoUvs => "materials have a picture: their surfaces have no texture coordinates",
            Self::SameName => "names are those of several parts: only their order tells them apart",
            Self::PartGone => {
                "parts are not in the model any more: what is set on them is not drawn"
            }
            Self::NotFound => "textures are not found: put them back, or choose others",
            Self::Outside => "textures are out of the opened folder: open one that holds them all",
            Self::Ambiguous => "textures are left out: several files could be each of them",
            Self::GoesThrough => {
                "times, a piece put by hand goes through something: move it, or say that it is meant"
            }
            Self::TouchesNothing => {
                "pieces put by hand touch nothing: move them, or say that it is meant"
            }
            Self::InTheWay => {
                "times, a piece put by hand is in the way of what moves: move it, or say that it is meant"
            }
            Self::OutOfMotion => {
                "times, a piece put by hand does not go along a movement any more: give it back to its script, or say that it is meant"
            }
            Self::CannotBreak => {
                "parts cannot be broken into pieces: each is to be of closed shapes that a script makes, larger than its pieces"
            }
            Self::InSeveral => {
                "parts are in several that touch nowhere: put a shape across each, or give each its own part and a fixing"
            }
            Self::HardlyBreaks => {
                "parts hardly break, as one of their pieces is most of each: make their shapes touch, or give each a part of its own"
            }
            Self::HoldsNothing => {
                "fixings hold nothing: each is to be on its parts, or 0.01 m from them at most"
            }
            Self::NotRead
            | Self::Damaged
            | Self::NoNormals
            | Self::SearchStopped
            | Self::TooSmall
            | Self::TooBig
            | Self::NotCorrected
            | Self::NotLeftOut
            | Self::AnimationOnly
            | Self::NothingShown
            | Self::PatternAlone
            | Self::SettingUnmet
            | Self::NotPlaced
            | Self::MovedSince
            | Self::UnknownKey
            | Self::NotTried
            | Self::SideNotSure
            | Self::CutsNothing
            | Self::BetweenPieces
            | Self::FixingLeftOut
            | Self::TwoPlaces
            | Self::ModuleNotSaid
            | Self::OverLimit
            | Self::WrongKind
            | Self::MotionRefused
            | Self::MovesNothing
            | Self::MotionLeftOut
            | Self::FarPivot => return None,
        };
        Some(format!("{} {what}", grouped(count as u64)))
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

/// The letters of a name that a sentence has.
pub(crate) const LONGEST_NAME: usize = 200;

/// A name written in a file, fit for a sentence: quoted, short, and without the characters that
/// would act on a terminal.
pub(crate) fn quoted(name: &str) -> String {
    match name.char_indices().nth(LONGEST_NAME) {
        Some((end, _)) => format!("{:?}…", &name[..end]),
        None => format!("{name:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_is_cut_at_its_colon_and_never_in_a_name() {
        let cut = |what: &str| {
            let (what, more) = in_two(what);
            (what.to_owned(), more.map(str::to_owned))
        };
        let whole = |what: &str| (what.to_owned(), None);
        let two = |what: &str, more: &str| (what.to_owned(), Some(more.to_owned()));
        assert_eq!(cut("it is cut"), whole("it is cut"));
        assert_eq!(cut("too small: a: b"), two("too small", "a: b"));
        assert_eq!(cut("at 1:2"), whole("at 1:2"));
        let named = format!("the part {} is out", quoted("a\": b"));
        assert_eq!(cut(&format!("{named}: turn it")), two(&named, "turn it"));
    }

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
