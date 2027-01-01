//! What a project gives an engine, whichever one: its models, their pictures, and a description that an
//! adapter reads without Kassets. `docs/engine.md` says the format.
//!
//! The models are run by whoever asks for the build. Each one that is given is cut in outputs, one for
//! each configuration that it is made of: see [`Source::key`]. Nothing here knows of Luau, of a command
//! nor of a window.

pub mod breaks;
mod cut;
mod disk;
mod held;
pub mod parts;
mod pieces;
pub mod plan;
mod rests;
mod same;
mod text;
mod tied;
mod worn;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fmt, fs, io, iter};

use glam::{Mat4, Quat, Vec3};

pub(crate) use self::cut::{end_of, flipped};
pub(crate) use self::disk::is_build;
pub use self::disk::{BUILD, Place, Written};

use self::breaks::{
    KeptPieces, Together, Unbroken, broken_as, changed_in, hardly_breaks, in_several, is_gone,
    is_symmetric, may_be_its_own_mirror, too_much,
};
use self::cut::{Cut, cut, is_occurrence, with_textures};
use self::held::Held;
use self::pieces::{Breaking, Pieces};
use self::plan::Work;
use self::same::{Worn, number_of};
use self::text::{Field, Holds, Number, document, line, numbers};
use self::tied::Tied;
use self::worn::{Described, Laid, Picture, described};
use crate::changes::{Changes, Given, Looks, Piece, Places};
use crate::content;
use crate::export::{as_seen, maps_mut};
use crate::exports::detail_word;
use crate::folder::Folder;
use crate::glb::WriteError;
use crate::glb::pictures::Images;
use crate::layout::Signs;
use crate::made_of::{MadeOf, PartKind, Source, encoded_path, own_identity, path_from};
use crate::matters::{NotBroken, SameSize};
use crate::model::{Material, Mesh, Part, Volume, Volumes};
use crate::motions::{Clip, Noted, Place as Placed, Track};
use crate::own_file::refusal;
use crate::report::quoted;
use crate::scripts::is_script;
use crate::solids::grouped;
use crate::{Limits, Model, fbx, project};

/// What the identity of a configuration ends with when its shapes are those of a mirror. No other key has
/// it but that of a variant called so, which is then refused beside it.
const MIRRORED: &str = "~mirrored";

/// The material of a surface that has none, and of one whose corners have colours: no name has a `~`.
const NEUTRAL: [&str; 2] = ["~neutral", "~coloured"];
/// What it is called.
const NO_MATERIAL: &str = "no material";

/// The bytes that the identities of the parts of one model may take: as many as its paths elsewhere.
const MOST_NAMES: usize = 16 << 20;

/// The bytes of one description: an adapter reads no more.
const MOST_TEXT: usize = 64 << 20;

/// A size is 1 when it is nearer than this, and a root is at the origin: it is what is left of the
/// numbers of a turn.
const ROUNDING: f32 = 1e-6;

/// Why there is no build.
#[derive(Debug)]
pub enum EngineError {
    /// A model, or two of them together, cannot be described: a sentence.
    Model(String),
    /// A movement is refused: a sentence.
    Movement(String),
    /// The folder of the build cannot be what the project says.
    Folder(String),
    /// Something else than a build is in its folder.
    Foreign(String),
    /// Whoever asked for it stopped: see [`Ran::go_on`].
    Stopped,
    Io(PathBuf, io::Error),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Model(what) | Self::Movement(what) | Self::Folder(what) => f.write_str(what),
            Self::Foreign(folder) => write!(
                f,
                "{folder} is there already, and holds no build of Kassets: it is left. Take away what is in it, or name another folder with `to` in `[engine]`"
            ),
            Self::Stopped => f.write_str("it was stopped"),
            Self::Io(path, error) => write!(f, "{}: {}", path.display(), refusal(error)),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<WriteError> for EngineError {
    fn from(error: WriteError) -> Self {
        match error {
            WriteError::Model(what) => Self::Model(what),
            WriteError::Foreign(path) => Self::Foreign(path.display().to_string()),
            WriteError::Io(path, error) => Self::Io(path, error),
        }
    }
}

/// A model that was run, as its file writes it.
pub struct Ran<'a> {
    /// Where the pictures of its variants are looked for.
    pub folder: &'a Folder,
    pub model: &'a Model,
    pub made_of: &'a MadeOf,
    /// Whether the project turns `destruction` on: the parts are then broken as their matters ask, those whose
    /// shapes are in [`MadeOf::breakable`].
    pub destruction: bool,
    /// The images that it lays with `:sign`, by their materials.
    pub signs: &'a Signs,
    /// The script and the line that placed a part, when they are known.
    pub line_of: &'a dyn Fn(usize) -> Option<(PathBuf, u32)>,
    /// Asked while its parts are broken, which may take long: false stops it, and stays false from then on.
    pub go_on: &'a dyn Fn() -> bool,
    /// The threads that break its parts at once, at most: a window keeps the others for what is seen.
    pub threads: usize,
    /// Where the pieces that commands made before are taken from, and those that it makes kept.
    pub kept: Option<Arc<KeptPieces>>,
}

/// The movements of a model, noted on this model alone.
pub struct Moves {
    /// Its parts at rest.
    pub rest: Vec<Part>,
    pub movements: Vec<Moving>,
}

/// A movement, of the parts of its model.
pub struct Moving {
    pub name: String,
    pub seconds: f64,
    pub noted: Noted,
    /// Whether it was taken from a command before: nothing ran for it.
    pub is_kept: bool,
}

/// Runs a source alone, and notes its movements. None when it cannot be run alone.
type Note<'a> = Arc<dyn Fn(&Source) -> Result<Option<Moves>, String> + Send + Sync + 'a>;

/// The movements that were noted, by key: a model that many place is run alone once.
type MovesByKey = Arc<Mutex<HashMap<String, Option<Arc<Moves>>>>>;

/// An output of a build, for whoever says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub id: String,
    /// To read: it identifies nothing.
    pub name: String,
    /// From the folder of the build.
    pub file: String,
    /// Its FBX. None when it draws nothing itself.
    pub model: Option<String>,
    /// The file of its pieces. None when it has none.
    pub pieces: Option<String>,
    /// Whether it was asked for: otherwise others place it.
    pub is_asked: bool,
    /// Those that place it.
    pub needed_by: Vec<String>,
    /// The model that it was made from, from the root of the project: a script, or the file it is.
    pub source: String,
    /// The variant that it was made with, by the name of its file without `.toml`.
    pub variant: Option<String>,
    /// Whether it is the model of that file, and not one that stays in a script, or that a helper gives.
    pub is_whole: bool,
    /// For each of its nodes that places another one, their identities.
    pub places: Vec<(String, String)>,
    /// What tells it from what it was, as the index says it.
    pub content: String,
    pub work: Work,
}

impl Output {
    /// Why it is in the build, in a word.
    pub fn asked(&self) -> &'static str {
        match self.is_asked {
            true => "always",
            false => "needed",
        }
    }
}

/// A build, before it is on the disk.
#[derive(Debug)]
pub struct Build {
    /// Each after those it places.
    pub outputs: Vec<Output>,
    /// What it does not say as the models do, one sentence each.
    pub lost: Vec<String>,
    /// All its files but the index, by their paths from its folder.
    files: BTreeMap<String, Vec<u8>>,
    index: Vec<u8>,
}

/// An output that was made.
#[derive(Clone, PartialEq)]
struct Made {
    name: String,
    text: String,
    fbx: Option<Vec<u8>>,
    pieces: Option<Vec<u8>>,
    /// Those that its parts are made of, by their identities, with their names.
    matters: BTreeMap<String, String>,
    /// Whether it has something to break, in a project that turns `destruction` off.
    is_left_out: bool,
    /// The same of a point that holds something.
    leaves_fixings: bool,
    /// Those that it places, each once.
    places: Vec<String>,
    /// The same, for each node that places one.
    nodes: Vec<(String, String)>,
    /// The model it was made from, and whether it is all that this one gives.
    source: (String, bool),
    variant: Option<String>,
    /// What tells it from another one that has its identity.
    number: String,
    /// Whether it is its own mirror.
    is_symmetric: bool,
    /// Whether it was cut from an occurrence in a mirror: the plain one is taken once it is there.
    is_folded: bool,
    /// The script and the line it is from, for an error.
    from: String,
    /// What it does not say as its model does, a sentence each, once it is in the build.
    lost: Vec<String>,
    work: Work,
}

impl Made {
    /// What its files take.
    fn bytes(&self) -> usize {
        let files = [&self.fbx, &self.pieces].into_iter().flatten();
        self.text.len() + files.map(Vec::len).sum::<usize>()
    }
}

/// What making a piece did to its build, in its order: what is done again to another one.
#[derive(Clone)]
enum Event {
    Made(String, Arc<Made>),
    /// A material, with its pictures and where it is said.
    Kept(Box<text::Material>, Vec<Arc<Picture>>, String),
    Lost(String),
}

/// What a model that is asked for adds to a build, with all that it places. It is made away from the
/// others, and is added again as it is, to another build too, while nothing that it was made from
/// changed: the build is then the one that adding the model would make, to the byte.
pub struct Added {
    events: Vec<Event>,
    /// The output of the model.
    asked: String,
}

/// What some pieces hold, each once: an output that two models place, or a picture that two materials
/// wear, is held by one of them for all.
#[derive(Default)]
pub struct Common {
    outputs: HashMap<String, Vec<Arc<Made>>>,
    pictures: HashMap<String, Vec<Arc<Picture>>>,
}

impl Common {
    /// Notes what a piece holds, and has it hold what was noted before in its place.
    pub fn take(&mut self, piece: &mut Added) {
        for event in &mut piece.events {
            match event {
                Event::Made(id, made) => one_of(self.outputs.entry(id.clone()).or_default(), made),
                Event::Kept(_, pictures, _) => {
                    for picture in pictures {
                        let all = self.pictures.entry(picture.id.clone()).or_default();
                        one_of(all, picture);
                    }
                }
                Event::Lost(_) => {}
            }
        }
    }

    /// Notes what a piece that others hold already holds.
    pub fn hold(&mut self, piece: &Added) {
        for event in &piece.events {
            match event {
                Event::Made(id, made) => {
                    let all = self.outputs.entry(id.clone()).or_default();
                    if !all.iter().any(|known| Arc::ptr_eq(known, made)) {
                        all.push(Arc::clone(made));
                    }
                }
                Event::Kept(_, pictures, _) => {
                    for picture in pictures {
                        let all = self.pictures.entry(picture.id.clone()).or_default();
                        if !all.iter().any(|known| Arc::ptr_eq(known, picture)) {
                            all.push(Arc::clone(picture));
                        }
                    }
                }
                Event::Lost(_) => {}
            }
        }
    }

    /// The bytes that are held.
    pub fn bytes(&self) -> u64 {
        let outputs = self.outputs.values().flatten();
        let outputs = outputs.map(|made| made.bytes());
        let pictures = self.pictures.values().flatten();
        let pictures = pictures.map(|picture| picture.bytes.len());
        outputs.chain(pictures).map(|bytes| bytes as u64).sum()
    }
}

/// The files that a piece was made from, by what they hold: while each holds the same, the piece is the
/// same. A date says nothing when a file is put back as it was, nor a size when it changes in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeFrom(Vec<(PathBuf, Option<String>)>);

impl MadeFrom {
    /// Of these files, which were read after `began`. None when one of them changed since then: which of
    /// the two was read is not known.
    pub fn of<'p>(files: impl IntoIterator<Item = &'p PathBuf>, began: SystemTime) -> Option<Self> {
        let mut all: Vec<(PathBuf, Option<String>)> = Vec::new();
        for path in files {
            if all.iter().any(|(known, _)| known == path) {
                continue;
            }
            // One that is not there now holds nothing: it is made again once it comes.
            let number = content::of_file(path).ok();
            if is_changed_since(path, began) {
                return None;
            }
            all.push((path.clone(), number));
        }
        Some(Self(all))
    }

    /// Whether each file holds what it held. `known` has what the files hold now, by their paths: a
    /// picture that many models wear is read once.
    pub fn is_current(&self, known: &mut HashMap<PathBuf, Option<String>>) -> bool {
        let mut files = self.0.iter();
        files.all(|(path, number)| {
            let now = known.entry(path.clone());
            *now.or_insert_with(|| content::of_file(path).ok()) == *number
        })
    }
}

/// Whether a file changed in any way, or was put in the place of another one, after `began`, or just
/// before: the clock of the files may be late.
fn is_changed_since(path: &Path, began: SystemTime) -> bool {
    const LATE: Duration = Duration::from_millis(20);
    let Ok(about) = fs::metadata(path) else {
        return false;
    };
    let changed = Duration::new(
        about.ctime().max(0) as u64,
        about.ctime_nsec().max(0) as u32,
    );
    let began = began.duration_since(UNIX_EPOCH).unwrap_or_default();
    changed + LATE >= began
}

/// Has `one` be the one of `all` that is the same, or adds it there.
fn one_of<T: PartialEq>(all: &mut Vec<Arc<T>>, one: &mut Arc<T>) {
    match all.iter().find(|known| ***known == **one) {
        Some(known) => *one = Arc::clone(known),
        None => all.push(Arc::clone(one)),
    }
}

/// The outputs of a project, as its models are given.
pub struct Building<'a> {
    /// The root of the project: the paths go from it.
    root: PathBuf,
    note: Note<'a>,
    outputs: HashMap<String, Arc<Made>>,
    /// With where each is said.
    materials: BTreeMap<String, (text::Material, String)>,
    pictures: BTreeMap<String, Arc<Picture>>,
    /// Shared with the pieces that it makes.
    moves: MovesByKey,
    asked: BTreeSet<String>,
    lost: Vec<String>,
    /// The same, to find one: there may be one for each output.
    said_lost: BTreeSet<String>,
    /// The bytes that its files may still take.
    left: u64,
    /// What was done, while a piece is made.
    events: Vec<Event>,
}

/// One model while it is cut.
struct Cutting<'a> {
    ran: &'a Ran<'a>,
    identities: Vec<String>,
    /// None when no variant is placed.
    looks: Option<Looks>,
    /// For each part, whether a variant that is placed may change it, or something in it.
    is_dressed: Vec<bool>,
    /// The outputs of its occurrences, by their numbers: those that are the same are made once.
    known: HashMap<String, String>,
    /// Those that are being made, each in the one before, with where they are from.
    around: Vec<(String, String)>,
}

/// What is left of one once its variants are put on it.
struct Shown {
    model: Model,
    /// For each of its parts, the one of the model that was run.
    whole: Vec<usize>,
    /// For each part of the cut, the one it became.
    became: Vec<Option<usize>>,
    /// For each of its materials: its identity, and whether it wears a picture.
    worn: Vec<(String, bool)>,
    /// For each of them, how its pictures lie.
    laid: Vec<Option<Laid>>,
    lost: Vec<String>,
}

impl<'a> Building<'a> {
    /// `root` is that of the project, a real path. `note` runs a model alone for its movements: an error
    /// of it is a sentence, and stops the build.
    pub fn new(
        root: &Path,
        note: impl Fn(&Source) -> Result<Option<Moves>, String> + Send + Sync + 'a,
    ) -> Self {
        Self::with(root.to_owned(), Arc::new(note), MovesByKey::default())
    }

    fn with(root: PathBuf, note: Note<'a>, moves: MovesByKey) -> Self {
        Self {
            root,
            note,
            outputs: HashMap::new(),
            materials: BTreeMap::new(),
            pictures: BTreeMap::new(),
            moves,
            asked: BTreeSet::new(),
            lost: Vec::new(),
            said_lost: BTreeSet::new(),
            left: Limits::default().memory,
            events: Vec::new(),
        }
    }

    /// Adds a model that is asked for, with all that it places.
    pub fn add(&mut self, ran: &Ran) -> Result<(), EngineError> {
        let piece = self.piece(ran)?;
        self.put(&piece)
    }

    /// What a model that is asked for adds, with all that it places, made away from what was added
    /// already: pieces of several models may be made at once.
    pub fn piece(&self, ran: &Ran) -> Result<Added, EngineError> {
        let (note, moves) = (Arc::clone(&self.note), Arc::clone(&self.moves));
        let mut alone = Self::with(self.root.clone(), note, moves);
        let asked = alone.cut_asked(ran)?;
        Ok(Added {
            events: alone.events,
            asked,
        })
    }

    /// Adds a piece, as adding its model would.
    pub fn put(&mut self, piece: &Added) -> Result<(), EngineError> {
        for event in &piece.events {
            match event {
                Event::Made(id, made) => self.put_output(id, made)?,
                Event::Kept(material, pictures, place) => {
                    self.hold(material.as_ref().clone(), pictures, place.clone())?;
                }
                Event::Lost(what) => self.lose(what.clone()),
            }
        }
        self.asked.insert(piece.asked.clone());
        Ok(())
    }

    /// Adds an output that was made, unless one of its identity is there: the plain one is taken once
    /// it is there.
    fn put_output(&mut self, id: &str, made: &Arc<Made>) -> Result<(), EngineError> {
        if let Some(known) = self.outputs.get(id) {
            if known.number != made.number {
                return Err(two_of(id, &known.from, &made.from));
            }
            if !known.is_folded || made.is_folded {
                return Ok(());
            }
        }
        self.take(made.bytes())?;
        for what in &made.lost {
            self.lose(what.clone());
        }
        self.outputs.insert(id.to_owned(), Arc::clone(made));
        Ok(())
    }

    /// Cuts the model of a piece. Gives the identity of its output.
    fn cut_asked(&mut self, ran: &Ran) -> Result<String, EngineError> {
        let identities = identities_of(ran.model, ran.made_of)?;
        let is_dressed = !ran.model.dressed.is_empty();
        let looks = is_dressed.then(|| Places::of(ran.model).looks(&Changes::default()));
        let mut cutting = Cutting {
            ran,
            identities,
            looks,
            is_dressed: dressed(ran.model),
            known: HashMap::new(),
            around: Vec::new(),
        };
        let id = self.output(&mut cutting, 0)?;
        let place = ran.model.parts[0].local;
        if !place.abs_diff_eq(Mat4::IDENTITY, ROUNDING) {
            let what = format!(
                "{id}: its script moves or turns its root, and the root of an output is at the origin. That is left out: hold what is moved in a part"
            );
            self.events.push(Event::Lost(what.clone()));
            self.lose(what);
        }
        self.asked.insert(id.clone());
        Ok(id)
    }

    /// Makes the output of a part that `:make` gave, and those that it places. Gives its identity.
    fn output(&mut self, cutting: &mut Cutting, at: usize) -> Result<String, EngineError> {
        let ran = cutting.ran;
        let (model, made_of) = (ran.model, ran.made_of);
        let ranks = made_of.parts.get(at).and_then(Option::as_ref);
        let source = ranks.and_then(|ranks| made_of.sources.get(*ranks.first()?));
        let (Some(ranks), Some(source)) = (ranks, source) else {
            let what = "a model that no script made is in no build";
            return Err(EngineError::Model(what.to_owned()));
        };
        let number = (!cutting.is_dressed[at]).then(|| cut::number_of(model, made_of, at));
        if let Some(known) = number.as_ref().and_then(|it| cutting.known.get(it)) {
            return Ok(known.clone());
        }
        let key = source.key(&self.root);
        let is_mirrored = made_of.is_in_a_mirror(at);
        let asked_as = match is_mirrored {
            true => format!("{key}{MIRRORED}"),
            false => key.clone(),
        };
        let from = self.from(ran, at, source);
        // Whoever asked for the model names it before what is refused.
        let of = match at {
            0 => String::new(),
            _ => format!("{from}: "),
        };
        // One in itself would never end: they are two models of one key.
        if let Some((_, other)) = cutting.around.iter().find(|(id, _)| *id == asked_as) {
            return Err(two_of(&asked_as, other, &from));
        }

        let name = own_name(ran, at);
        let cut = cut(model, made_of, at, &name);
        if cut.model.parts[0].volume.is_some() {
            let what = format!("{of}its root is a volume: hold it in a part");
            return Err(EngineError::Model(what));
        }
        let looks = Places::of(&cut.model).looks(&Changes::default());
        if is_changed(cutting, &cut, &looks) {
            return Err(changed_from_above(cutting, at));
        }
        let variants = ranks.iter().filter_map(|&rank| made_of.sources.get(rank));
        let variants: Vec<&str> = variants.filter_map(|it| it.variant.as_deref()).collect();
        let mut shown = self.shown(cutting, &cut, &looks, &variants, &from)?;
        if shown.model.parts.is_empty() {
            let what = format!("{of}its variant hides all of it");
            return Err(EngineError::Model(what));
        }

        cutting.around.push((asked_as.clone(), from.clone()));
        let mut placed: Vec<Option<String>> = vec![None; shown.whole.len()];
        for (part, &whole) in shown.whole.iter().enumerate().skip(1) {
            if is_occurrence(model, made_of, whole) {
                placed[part] = Some(self.output(cutting, whole)?);
            }
        }
        cutting.around.pop();

        let is_symmetric = may_be_its_own_mirror(source, made_of, shown.whole.iter().copied())
            && self.is_symmetric(&shown, &placed);
        let is_folded = is_mirrored && is_symmetric;
        let id = if is_folded { key.clone() } else { asked_as };
        let identities = &cutting.identities;
        let moves = (source, key.as_str(), is_mirrored);
        let (clips, movements, mut work) =
            self.movements(ran, at, moves, &cut, &mut shown, identities)?;

        let has_model = !clips.is_empty() || shapes(&shown.model).next().is_some();
        let file = has_model.then(|| model_file(&id));
        let mut label = source.label(&self.root);
        if is_mirrored && !is_folded {
            label.push_str(", mirrored");
        }
        let (breaking, mut not_broken) =
            to_break(ran, &cut, &looks, &mut shown, identities, is_folded);
        let is_left_out = !ran.destruction && leaves_out(ran, &cut, &mut shown);
        let mut held = match ran.destruction {
            true => Held::of(cutting, &cut, at, &of, &mut shown.lost)?,
            false => Held::default(),
        };
        let left_out = match ran.destruction {
            true => None,
            false => held::left_out(cutting, &cut, at),
        };
        let leaves_fixings = left_out.is_some();
        shown.lost.extend(left_out);
        let mut said = Vec::new();
        let tied = Tied::of(cutting, (&cut, at), (&shown, &placed[..]), &of, &mut said)?;
        shown.lost.extend(said);
        let is_said = |part: usize| ran.destruction && placed[part].is_none();
        let matters = shown.whole.iter().enumerate();
        let matters = matters.filter(|(part, _)| is_said(*part));
        let matters = matters.filter_map(|(_, &whole)| made_of.matter(whole));
        let matters = matters.map(|it| (it.id.clone(), it.name.clone()));
        let matters: BTreeMap<String, String> = matters.collect();
        let whole = (model, name.as_str(), ran.destruction);
        let nodes = nodes(made_of, &shown, &placed, identities, whole)?;
        let mut fields = vec![
            ("version", Field::One(text::VERSION.to_string())),
            ("id", Field::One(line(&id)?)),
            ("name", Field::One(line(&label)?)),
            ("source", Field::One(line(&self.source_line(source))?)),
            ("model", Field::One(line(&file)?)),
            ("nodes", Field::List(nodes)),
            ("movements", Field::List(movements)),
        ];
        held.say(&mut fields)?;
        tied.say(&mut fields);
        let described = |fields: &[(&str, Field)]| {
            let text = document(fields);
            if text.len() > MOST_TEXT {
                let what = format!(
                    "{of}its description takes more than {} bytes",
                    grouped(MOST_TEXT as u64)
                );
                return Err(EngineError::Model(what));
            }
            Ok(text)
        };
        let mut text = described(&fields)?;

        let mut own_number = content::Number::default();
        own_number.add(text.as_bytes());
        let worn = worn_of(&shown.worn);
        for mesh in shapes(&shown.model) {
            own_number.add(number_of(mesh, &worn, false).as_bytes());
        }
        // What the pieces are made from tells them, and they are only made for an output that is not there.
        for part in &breaking {
            own_number.add(&part.made.from);
            own_number.add(format!("{:?}", part.matter.inside).as_bytes());
        }
        let own_number = own_number.digits();
        if let Some(known) = self.outputs.get(&id) {
            if known.number != own_number {
                return Err(two_of(&id, &known.from, &from));
            }
            if !known.is_folded || is_folded {
                if let Some(number) = number {
                    cutting.known.insert(number, id.clone());
                }
                return Ok(id);
            }
        }
        let pieces = self.pieces(
            ran,
            &breaking,
            (&mut shown, &mut not_broken),
            (from.as_str(), of.as_str()),
            &mut work,
        )?;
        if let Some(bytes) = &pieces {
            let mut number = content::Number::default();
            number.add(bytes);
            let said = line(&text::PiecesLine {
                file: &pieces_file(&id),
                content: &number.digits(),
            })?;
            let after = fields.iter().position(|(field, _)| *field == "nodes");
            let after = after.unwrap_or(fields.len());
            fields.insert(after, ("pieces", Field::One(said)));
        }
        let of_nodes = shown.whole.iter().zip(&placed);
        let of_nodes = of_nodes.filter_map(|(&whole, output)| {
            Some((cutting.identities[whole].as_str(), output.as_deref()?))
        });
        let of_nodes: HashMap<&str, &str> = of_nodes.collect();
        let own = pieces.as_deref();
        if held.is_there() {
            held.carry(self, cutting, own, &of_nodes, &of, &mut shown.lost)?;
            held.say(&mut fields)?;
            tied.say(&mut fields);
        }
        let rests = match ran.destruction {
            true => rests::of(self, cutting, at, own, &of_nodes, &of)?,
            false => Vec::new(),
        };
        let has_rests = !rests.is_empty();
        if has_rests {
            let after = fields
                .iter()
                .rposition(|(field, _)| field.starts_with("fixings"));
            let after =
                after.or_else(|| fields.iter().position(|(field, _)| *field == "movements"));
            let at = after.map_or(fields.len(), |after| after + 1);
            fields.insert(at, ("rests", Field::List(rests)));
        }
        if !not_broken.is_empty() {
            // In the order of the nodes: those refused as they are broken were added after the others.
            let ranks = shown.whole.iter().enumerate();
            let ranks = ranks.map(|(at, &whole)| match at {
                0 => ("", at),
                _ => (identities[whole].as_str(), at),
            });
            let ranks: HashMap<&str, usize> = ranks.collect();
            not_broken.sort_by_key(|id| ranks.get(id.as_str()).copied());
            fields.push(("not_broken", Field::One(line(&not_broken)?)));
        }
        if pieces.is_some() || held.is_there() || has_rests || !not_broken.is_empty() {
            text = described(&fields)?;
        }
        let fbx = if has_model {
            flatten(&mut shown.model);
            let written = fbx::document(&shown.model, "", Volumes::Meshes, &clips)?;
            shown.lost.extend(written.lost);
            Some(written.bytes)
        } else {
            None
        };
        let lost = shown.lost.iter().map(|what| format!("{id}: {what}"));
        let lost = lost.collect();
        // An assembly may place thousands of them.
        let mut places: Vec<String> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut nodes: Vec<(String, String)> = Vec::new();
        for (part, one) in placed.into_iter().enumerate() {
            let Some(one) = one else {
                continue;
            };
            nodes.push((cutting.identities[shown.whole[part]].clone(), one.clone()));
            if seen.insert(one.clone()) {
                places.push(one);
            }
        }
        let made = Made {
            name: label,
            text,
            fbx,
            pieces,
            matters,
            is_left_out,
            leaves_fixings,
            places,
            nodes,
            source: self.path_of(source),
            variant: source.variant.clone(),
            number: own_number,
            is_symmetric,
            is_folded,
            from,
            lost,
            work,
        };
        let made = Arc::new(made);
        self.events.push(Event::Made(id.clone(), Arc::clone(&made)));
        self.put_output(&id, &made)?;
        if let Some(number) = number {
            cutting.known.insert(number, id.clone());
        }
        Ok(id)
    }

    /// What a node of an output places, by their identities.
    fn placed_by(&self, output: &str, node: &str) -> Option<&str> {
        let nodes = &self.outputs.get(output)?.nodes;
        let found = nodes.iter().find(|(id, _)| id == node);
        found.map(|(_, output)| output.as_str())
    }

    /// What each node of an output places, by their identities, as [`Self::placed_by`] finds it.
    fn nodes_of(&self, output: &str) -> HashMap<&str, &str> {
        let Some(made) = self.outputs.get(output) else {
            return HashMap::new();
        };
        // The first of an identity is the one that is kept.
        let nodes = made.nodes.iter().rev();
        nodes.map(|(id, it)| (id.as_str(), it.as_str())).collect()
    }

    /// The file of the pieces of an output that was made.
    fn pieces_of(&self, output: &str) -> Option<&[u8]> {
        self.outputs.get(output)?.pieces.as_deref()
    }

    /// The path of what a source was made from, and whether it is what that file gives back.
    fn path_of(&self, source: &Source) -> (String, bool) {
        match &source.file {
            Some(file) => (path_from(&self.root, file), true),
            None => {
                let is_whole = source.line.is_none() && is_script(&source.script);
                (path_from(&self.root, &source.script), is_whole)
            }
        }
    }

    /// Says what is lost, once.
    fn lose(&mut self, what: String) {
        if self.said_lost.insert(what.clone()) {
            self.lost.push(what);
        }
    }

    /// Where a model is from, and where it is placed, for an error.
    fn from(&self, ran: &Ran, at: usize, source: &Source) -> String {
        let line = |script: &Path, line: u32| format!("{}:{line}", path_from(&self.root, script));
        let made = match (&source.file, source.line) {
            (Some(file), _) => path_from(&self.root, file),
            (None, Some(at)) => line(&source.script, at),
            (None, None) => path_from(&self.root, &source.script),
        };
        if at == 0 {
            return made;
        }
        let path = quoted(&ran.model.part_path(at));
        match (ran.line_of)(at) {
            Some((script, at)) => format!("{made}, placed as {path} at {}", line(&script, at)),
            None => format!("{made}, placed as {path}"),
        }
    }

    /// The model of an output as it is seen, with its materials and its pictures, which are noted for the
    /// project.
    fn shown(
        &mut self,
        cutting: &Cutting,
        cut: &Cut,
        looks: &Looks,
        variants: &[&str],
        from: &str,
    ) -> Result<Shown, EngineError> {
        let ran = cutting.ran;
        let seen = as_seen(&cut.model, looks, ran.folder, &Limits::default())?;
        let (mut model, mut lost) = (seen.model, seen.lost);
        let mut held: Vec<(String, String, String)> = Vec::with_capacity(model.materials.len());
        // How many looks each material of the script has here.
        let mut faces: HashMap<Option<usize>, usize> = HashMap::new();
        for origin in &seen.origins {
            *faces.entry(origin.of).or_default() += 1;
        }
        for (index, origin) in seen.origins.iter().enumerate() {
            let whole = origin.of.map(|material| cut.materials[material]);
            let (mut id, mut name) = match whole {
                Some(whole) => {
                    let name = ran.model.materials[whole].name.clone();
                    (self.material_id(ran, whole), name)
                }
                None => (NEUTRAL[0].to_owned(), NO_MATERIAL.to_owned()),
            };
            let is_as_it_was = origin
                .of
                .is_some_and(|of| is_same_material((&model, index), (&cut.model, of)));
            if !is_as_it_was {
                // By the variant, which says the same of it in every output that has it, and by the part
                // when only some of them look so: as the output names it, wherever it is placed. Its root
                // has no name there.
                for variant in variants {
                    id.push_str(&format!("~{}", encoded_path(variant)));
                    name.push_str(&format!(", {variant}"));
                }
                if faces[&origin.of] > 1 && !origin.is_usual && origin.part > 0 {
                    let part = &cutting.identities[cut.parts[origin.part]];
                    id.push_str(&format!("~{part}"));
                    name.push_str(&format!(", {part}"));
                }
            }
            held.push((id, name, self.line_of_material(ran, whole, from)));
        }
        for id in with_neutral(&mut model) {
            held.push((id.to_owned(), NO_MATERIAL.to_owned(), from.to_owned()));
        }

        let mut images = Images::new(&model);
        let mut laid = Vec::with_capacity(held.len());
        let mut worn = Vec::with_capacity(held.len());
        let mut named = Vec::with_capacity(held.len());
        for (at, (id, name, place)) in held.into_iter().enumerate() {
            let known = described(&mut images, (&model, at), (&id, &name), &self.root)?;
            let Described {
                material,
                pictures,
                laid: own,
            } = known;
            named.push(Material {
                name,
                base_color: Vec3::from_array([0, 1, 2].map(|at| material.color[at].0)),
                metallic: material.metallic.0,
                roughness: material.roughness.0,
                // What is seen through it, and its light, are for the description to say.
                ..Material::default()
            });
            laid.push(own);
            // The engine gives a sign its picture: it has a left and a right too.
            worn.push((id, own.is_some() || model.materials[at].is_apart));
            self.keep(material, pictures, place)?;
        }
        lost.append(&mut images.lost);
        drop(images);

        let mut is_coloured = false;
        let mut is_cut_off = false;
        for surface in model.meshes.iter_mut().flat_map(|mesh| &mut mesh.surfaces) {
            // Those of a file are of its own coordinates, and an engine makes them again.
            surface.tangents = Vec::new();
            is_coloured |= !surface.colours.is_empty();
            let own = surface.material.and_then(|at| laid[at]);
            let Some(own) = own else {
                continue;
            };
            let uvs = own.on(surface);
            let is_out = |v: f32| !(-1e-3..=1.001).contains(&v);
            is_cut_off |= !own.is_repeated && uvs.iter().any(|uv| is_out(uv.x) || is_out(uv.y));
            surface.uv_sets = match uvs.is_empty() {
                true => Vec::new(),
                false => vec![uvs],
            };
        }
        if is_coloured {
            let what = "the colours of corners are in its FBX alone: no material says them";
            lost.push(what.to_owned());
        }
        if is_cut_off {
            let what = "a picture goes past its edges, and is not repeated there in the model: an engine repeats it";
            lost.push(what.to_owned());
        }
        model.materials = named;
        model.textures = Vec::new();
        let mut whole = vec![0; model.parts.len()];
        for (before, now) in seen.became.iter().enumerate() {
            if let Some(now) = now {
                whole[*now] = cut.parts[before];
            }
        }
        Ok(Shown {
            model,
            whole,
            became: seen.became,
            worn,
            laid,
            lost,
        })
    }

    /// Where a material is said, for an error: `from` when nothing says it.
    fn line_of_material(&self, ran: &Ran, material: Option<usize>, from: &str) -> String {
        let line = material.and_then(|at| ran.made_of.material_lines.get(at)?.as_ref());
        match line {
            Some((script, line)) => format!("{}:{line}", path_from(&self.root, script)),
            None => from.to_owned(),
        }
    }

    /// Breaks the parts of an output. Gives the file of their pieces, or None when there are none. One that is
    /// refused is said, is added to those that are not broken, and leaves no other out. What all of them take
    /// has a limit, and the one that goes past it with the others stops the build: nothing says which of them
    /// to leave out. `work` gets those that were broken, and those whose pieces were taken.
    fn pieces(
        &mut self,
        ran: &Ran,
        breaking: &[Breaking],
        (shown, refused): (&mut Shown, &mut Vec<String>),
        (from, of): (&str, &str),
        work: &mut Work,
    ) -> Result<Option<Vec<u8>>, EngineError> {
        let mut pieces = Pieces::default();
        let mut together = Together::keeping(ran.kept.clone());
        let all = breaking.iter().map(|part| &part.made).collect();
        let mut ahead = together.ahead(all, ran.go_on, ran.threads);
        // Those that gave pieces, and those of them whose pieces are worth keeping.
        let (mut done, mut worth) = (0, 0);
        // By what is said of those that are in several, or that hardly break: the first of them, and how many.
        let mut several_ones: BTreeMap<String, (String, usize)> = BTreeMap::new();
        // Those that the output has inside alone: no variant changes them.
        let mut alone: BTreeMap<Option<usize>, pieces::Worn> = BTreeMap::new();
        for (at, part) in breaking.iter().enumerate() {
            // First: what is only inside one that is refused is not in the build.
            let (broken, drawn) = match together.drawn_ahead(&mut ahead, at, ran.go_on) {
                Ok(made) => made,
                Err(Unbroken::Stopped) => return Err(EngineError::Stopped),
                Err(Unbroken::Heavy(why)) => {
                    let path = quoted(&part.path);
                    return Err(EngineError::Model(format!("{of}{path}: {why}")));
                }
                Err(Unbroken::Together) => {
                    let (path, why) = (quoted(&part.path), too_much(done, breaking.len()));
                    return Err(EngineError::Model(format!(
                        "{of}its parts are broken into too many pieces, all together: {why}, and {path} goes past them. A larger size makes fewer pieces, and a part that is a model of its own is counted alone"
                    )));
                }
                Err(Unbroken::Alone(why)) => {
                    shown.lost.push(not_broken(&part.path, &why));
                    refused.push(part.id.clone());
                    continue;
                }
            };
            done += 1;
            worth += usize::from(KeptPieces::is_worth(&part.made));
            let several = in_several(&broken).map(|it| format!("is {it}"));
            for said in several.into_iter().chain(hardly_breaks(&broken)) {
                let first = several_ones.entry(said);
                first.or_insert_with(|| (quoted(&part.path), 0)).1 += 1;
            }
            let breakable = &part.made.breakable;
            let mut worn = Vec::with_capacity(breakable.shapes.len());
            for own in &breakable.shapes {
                let materials = own.faces.iter().map(|it| it.material);
                let inside = breakable.inside.or(own.paint);
                let mut faces = Vec::with_capacity(own.faces.len() + 1);
                for (at, material) in materials.chain([inside]).enumerate() {
                    let is_said = at == own.faces.len() && breakable.inside.is_some();
                    let mut seen = part.worn.iter().filter(|_| !is_said);
                    if let Some(&(_, own)) = seen.find(|(of, _)| *of == material) {
                        faces.push((shown.worn[own].0.clone(), shown.laid[own]));
                        continue;
                    }
                    let known = match alone.entry(material) {
                        Entry::Occupied(known) => known.into_mut(),
                        Entry::Vacant(place) => {
                            place.insert(self.alone(ran, material, &mut shown.lost, from)?)
                        }
                    };
                    faces.push(known.clone());
                }
                if let Some(inside) = faces.pop() {
                    worn.push(pieces::WornShape { faces, inside });
                }
            }
            pieces.add(part, (&broken, drawn), &worn);
        }
        let several_ones = several_ones.into_iter();
        shown
            .lost
            .extend(several_ones.map(|(several, (path, count))| {
                in_places(format!("the part {path} {several}"), count)
            }));
        work.pieces_kept = together.found();
        // One that is broken in a moment is never kept: broken again at each build, it is not said.
        work.broken = worth.saturating_sub(work.pieces_kept);
        Ok((!pieces.is_empty()).then(|| pieces.bytes()))
    }

    /// Notes for the project a material that no surface of the model wears, as its script says it.
    fn alone(
        &mut self,
        ran: &Ran,
        material: Option<usize>,
        lost: &mut Vec<String>,
        from: &str,
    ) -> Result<pieces::Worn, EngineError> {
        let mut model = Model::default();
        let (id, name) = match material {
            Some(at) => {
                let own = with_textures(ran.model, at, &mut model, &mut HashMap::new());
                let name = own.name.clone();
                model.materials.push(own);
                (self.material_id(ran, at), name)
            }
            None => {
                model.materials.push(Material::default());
                (NEUTRAL[0].to_owned(), NO_MATERIAL.to_owned())
            }
        };
        let mut images = Images::new(&model);
        let known = described(&mut images, (&model, 0), (&id, &name), &self.root)?;
        lost.append(&mut images.lost);
        let place = self.line_of_material(ran, material, from);
        self.keep(known.material, known.pictures, place)?;
        Ok((id, known.laid))
    }

    /// What an engine holds a material of a model by. That of an image that `:sign` lays says the image
    /// and what is under it: its name is given to others too.
    fn material_id(&self, ran: &Ran, material: usize) -> String {
        let Some(signed) = ran.signs.get(&material) else {
            return ran
                .made_of
                .material_identity(ran.model, material, &self.root);
        };
        let under = signed
            .under
            .map(|under| ran.made_of.material_identity(ran.model, under, &self.root));
        let image = encoded_path(&path_from(&self.root, &signed.image));
        format!("{}~{image}", under.unwrap_or_default())
    }

    /// Notes a material for the whole project, with its pictures.
    fn keep(
        &mut self,
        material: text::Material,
        pictures: Vec<Picture>,
        place: String,
    ) -> Result<(), EngineError> {
        // Many outputs wear one picture: what is noted of each holds the first.
        let pictures = pictures.into_iter().map(|picture| {
            let known = self.pictures.get(&picture.id);
            let known = known.filter(|known| known.bytes == picture.bytes);
            known.map_or_else(|| Arc::new(picture), Arc::clone)
        });
        let pictures: Vec<Arc<Picture>> = pictures.collect();
        let event = Event::Kept(Box::new(material.clone()), pictures.clone(), place.clone());
        self.events.push(event);
        self.hold(material, &pictures, place)
    }

    /// The same, of a material that was noted for a piece.
    fn hold(
        &mut self,
        material: text::Material,
        pictures: &[Arc<Picture>],
        place: String,
    ) -> Result<(), EngineError> {
        let mut is_same = true;
        for picture in pictures {
            match self.pictures.get(&picture.id) {
                Some(known) if known.is_of_file && known.bytes != picture.bytes => {
                    let id = quoted(&picture.id);
                    let what =
                        format!("the picture {id} changed while the build was made: make it again");
                    return Err(EngineError::Model(what));
                }
                Some(known) => is_same &= known.bytes == picture.bytes,
                None => {
                    self.take(picture.bytes.len())?;
                    self.pictures
                        .insert(picture.id.clone(), Arc::clone(picture));
                }
            }
        }
        let (known, other) = match self.materials.entry(material.id.clone()) {
            Entry::Vacant(vacant) => {
                vacant.insert((material, place));
                return Ok(());
            }
            Entry::Occupied(occupied) => occupied.into_mut(),
        };
        if !is_same || !is_alike(known, &material) {
            let id = quoted(&material.id);
            return Err(EngineError::Model(format!(
                "two materials have the identity {id} and are not the same: {} at {other} and {} at {place}. One of them says another with id, or both say the same",
                quoted(&known.name),
                quoted(&material.name)
            )));
        }
        // Its name is the first of them, whatever the order the models are given in.
        if material.name < known.name {
            known.name = material.name;
        }
        Ok(())
    }

    /// Whether nothing tells an output from its mirror: neither its shapes, nor the places in it.
    fn is_symmetric(&self, shown: &Shown, placed: &[Option<String>]) -> bool {
        is_symmetric(&shown.model, &shown.worn, |part| {
            let other = placed[part].as_ref().and_then(|id| self.outputs.get(id));
            other.is_none_or(|other| other.is_symmetric)
        })
    }

    /// The movements that a model declares, as the clips of its FBX and as its description says them, with how
    /// many of them were noted and taken.
    fn movements(
        &mut self,
        ran: &Ran,
        at: usize,
        (source, key, is_mirrored): (&Source, &str, bool),
        cut: &Cut,
        shown: &mut Shown,
        identities: &[String],
    ) -> Result<(Vec<Clip>, Vec<String>, Work), EngineError> {
        let nothing = (Vec::new(), Vec::new(), Work::default());
        if source.motions == 0 {
            return Ok(nothing);
        }
        let known = (self.moves.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned();
        let moves = match known {
            Some(known) => known,
            None => {
                // Two pieces that are made at once may both run it: it gives the same.
                let noted = (self.note)(source).map_err(EngineError::Movement)?;
                let noted = noted.map(Arc::new);
                let mut known = self.moves.lock().unwrap_or_else(PoisonError::into_inner);
                known.insert(key.to_owned(), noted.clone());
                noted
            }
        };
        let Some(moves) = moves else {
            let what = "its movements are left out: a model that stays in the script of another one is not run alone. Give it a script of its own";
            shown.lost.push(what.to_owned());
            return Ok(nothing);
        };
        if !is_at_rest(ran.model, at, is_mirrored, &moves.rest) {
            let what = "its movements are left out: made alone, its parts are not those that are placed here";
            shown.lost.push(what.to_owned());
            return Ok(nothing);
        }
        // The root is where the output is placed: an engine would put it back there at each moment.
        let became: Vec<Option<usize>> = (cut.own.iter().enumerate())
            .map(|(rank, own)| own.filter(|_| rank > 0).and_then(|own| shown.became[own]))
            .collect();
        let (mut clips, mut lines, mut work) = nothing;
        for moving in &moves.movements {
            let name = quoted(&moving.name);
            let mut noted = moving.noted.of_parts(&became);
            for track in &moving.noted.tracks {
                let what = match cut.own.get(track.part) {
                    _ if track.part == 0 => {
                        "moves the whole model, which an engine places: hold what moves in a part"
                    }
                    Some(None) => "moves what the model places, which is of another output",
                    _ => continue,
                };
                let what = format!("the movement {name} {what}. That is left out");
                if !shown.lost.contains(&what) {
                    shown.lost.push(what);
                }
            }
            if is_mirrored {
                noted.tracks.iter_mut().for_each(flip);
            }
            let mut tracks = Vec::with_capacity(noted.tracks.len());
            for track in noted.tracks {
                if fbx::moves(&shown.model.parts[track.part], &track)? {
                    tracks.push(track);
                }
            }
            noted.tracks = tracks;
            if noted.tracks.is_empty() {
                let what = format!("the movement {name} moves nothing of its own: it is left out");
                shown.lost.push(what);
                continue;
            }
            let nodes = noted.tracks.iter();
            let nodes = nodes.map(|track| identities[shown.whole[track.part]].as_str());
            lines.push(line(&text::MovementLine {
                name: &moving.name,
                seconds: Number(moving.seconds as f32),
                clip: &moving.name,
                nodes: nodes.collect(),
            })?);
            clips.push(Clip {
                name: moving.name.clone(),
                noted,
            });
            match moving.is_kept {
                true => work.movements_kept += 1,
                false => work.noted += 1,
            }
        }
        Ok((clips, lines, work))
    }

    fn source_line<'s>(&self, source: &'s Source) -> text::SourceLine<'s> {
        let made_with = &source.made_with;
        let settings = made_with.settings.iter().zip(&made_with.values);
        let settings = settings.filter(|(_, made)| made.is_read);
        let settings = settings.map(|(setting, made)| {
            let value: serde_json::Value = match &made.value {
                Given::Switch(value) => (*value).into(),
                Given::Word(word) => word.as_str().into(),
                // Its digits are those of a number.
                Given::Number(_) => {
                    serde_json::from_str(&setting.kind.on_grid(&made.value)).unwrap_or_default()
                }
            };
            (setting.name.as_str(), value)
        });
        let file = source.file.as_ref().map(|file| path_from(&self.root, file));
        let script = match file {
            Some(_) => None,
            None => Some(own_identity(&self.root, &source.script)),
        };
        text::SourceLine {
            script,
            file,
            variant: source.variant.as_deref(),
            settings: settings.collect(),
            detail: detail_word(source.detail),
        }
    }

    /// Counts what is held before it is written.
    fn take(&mut self, bytes: usize) -> Result<(), EngineError> {
        self.left = self.left.checked_sub(bytes as u64).ok_or_else(|| {
            let most = Limits::default().memory;
            EngineError::Model(format!("the build takes more than {} bytes", grouped(most)))
        })?;
        Ok(())
    }

    /// All that was added, ready to be written. `made_by` is the version of Kassets.
    pub fn end(mut self, made_by: &str) -> Result<Build, EngineError> {
        let order = self.order();
        let mut needed_by: HashMap<&str, Vec<String>> = HashMap::new();
        for id in &order {
            for placed in &self.outputs[id].places {
                needed_by.entry(placed).or_default().push(id.clone());
            }
        }
        let mut needed_by: HashMap<String, Vec<String>> = needed_by
            .into_iter()
            .map(|(id, all)| (id.to_owned(), all))
            .collect();

        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut put = |name: &str, bytes: Vec<u8>| match files.insert(name.to_owned(), bytes) {
            None => Ok(()),
            Some(_) => {
                let what = format!("two files of the build would be {name}: rename a script");
                Err(EngineError::Model(what))
            }
        };
        let (mut outputs, mut output_lines) = (Vec::new(), Vec::new());
        let mut matters: BTreeMap<String, String> = BTreeMap::new();
        let (mut left_out, mut left_fixings): (Vec<String>, Vec<String>) = Default::default();
        for id in order {
            let Some(made) = self.outputs.remove(&id) else {
                continue;
            };
            // A piece that is kept holds it too.
            let made = Arc::try_unwrap(made).unwrap_or_else(|made| (*made).clone());
            let mut number = content::Number::default();
            number.add(made.text.as_bytes());
            number.add(made.fbx.as_deref().unwrap_or_default());
            let content = number.digits();
            let mut needed_by = needed_by.remove(&id).unwrap_or_default();
            needed_by.sort();
            let (source, is_whole) = made.source;
            let output = Output {
                name: made.name,
                file: output_file(&id),
                model: made.fbx.is_some().then(|| model_file(&id)),
                pieces: made.pieces.is_some().then(|| pieces_file(&id)),
                is_asked: self.asked.contains(&id),
                needed_by,
                source,
                variant: made.variant,
                is_whole,
                places: made.nodes,
                content,
                work: made.work,
                id,
            };
            output_lines.push(line(&text::OutputLine {
                id: &output.id,
                file: &output.file,
                content: &output.content,
                asked: output.asked(),
                needed_by: &output.needed_by,
            })?);
            put(&output.file, made.text.into_bytes())?;
            if let (Some(name), Some(bytes)) = (&output.model, made.fbx) {
                put(name, bytes)?;
            }
            if let (Some(name), Some(bytes)) = (&output.pieces, made.pieces) {
                put(name, bytes)?;
            }
            for (id, name) in made.matters {
                // Its name is the first of them, as that of a material.
                let known = matters.entry(id).or_insert_with(|| name.clone());
                if name < *known {
                    *known = name;
                }
            }
            if made.is_left_out {
                left_out.push(output.id.clone());
            }
            if made.leaves_fixings {
                left_fixings.push(output.id.clone());
            }
            outputs.push(output);
        }

        // Those that are made for a material, and are the same as that of another one, are one: by the
        // first identity.
        let mut firsts: HashMap<(String, Holds), String> = HashMap::new();
        let mut one_for: HashMap<String, String> = HashMap::new();
        let mut picture_lines = Vec::new();
        for (id, picture) in std::mem::take(&mut self.pictures) {
            let picture = Arc::try_unwrap(picture).unwrap_or_else(|picture| (*picture).clone());
            let mut number = content::Number::default();
            number.add(&picture.bytes);
            let content = number.digits();
            if !picture.is_of_file {
                let first = firsts.entry((content.clone(), picture.holds));
                let first = first.or_insert_with(|| id.clone());
                if *first != id {
                    one_for.insert(id, first.clone());
                    continue;
                }
            }
            let name = text::picture_name(&id, picture.extension);
            let file = format!("{}/{name}", disk::PICTURES);
            picture_lines.push(line(&text::PictureLine {
                id: &id,
                file: &file,
                content: &content,
                holds: picture.holds,
            })?);
            put(&file, picture.bytes)?;
        }
        let mut material_lines = Vec::new();
        for (mut material, _) in std::mem::take(&mut self.materials).into_values() {
            let maps = &mut material.maps;
            for map in [
                &mut maps.color,
                &mut maps.normal,
                &mut maps.orm,
                &mut maps.emissive,
            ] {
                if let Some(other) = map.as_ref().and_then(|id| one_for.get(id)) {
                    *map = Some(other.clone());
                }
            }
            material_lines.push(line(&material)?);
        }
        let mut fields = vec![
            ("version", Field::One(text::VERSION.to_string())),
            ("made_by", Field::One(line(&made_by)?)),
            ("outputs", Field::List(output_lines)),
            ("materials", Field::List(material_lines)),
            ("pictures", Field::List(picture_lines)),
        ];
        // A project that breaks nothing has the build that it had before Kassets broke anything.
        if !matters.is_empty() {
            let lines = matters.iter();
            let lines = lines.map(|(id, name)| line(&text::MatterLine { id, name }));
            let lines = lines.collect::<Result<Vec<String>, _>>()?;
            fields.push(("matters", Field::List(lines)));
        }
        if !left_out.is_empty() || !left_fixings.is_empty() {
            let said = line(&text::LeftOutLine {
                destruction: &left_out,
                fixings: &left_fixings,
            })?;
            fields.push(("left_out", Field::One(said)));
        }
        let index = document(&fields);
        if index.len() > MOST_TEXT {
            let what = format!(
                "the index of the build takes more than {} bytes",
                grouped(MOST_TEXT as u64)
            );
            return Err(EngineError::Model(what));
        }
        Ok(Build {
            outputs,
            lost: self.lost,
            files,
            index: index.into_bytes(),
        })
    }

    /// The outputs, each after those it places: those that are asked for by their identities, whatever
    /// the order they were given in.
    fn order(&self) -> Vec<String> {
        let mut order: Vec<String> = Vec::with_capacity(self.outputs.len());
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        // Those to look at, the next one last: with whether what it places is there already.
        let mut next: Vec<(&str, bool)> = Vec::new();
        for id in &self.asked {
            next.push((id, false));
            while let Some((id, is_ready)) = next.pop() {
                if is_ready {
                    order.push(id.to_owned());
                    continue;
                }
                if !seen.insert(id) {
                    continue;
                }
                next.push((id, true));
                let places = self
                    .outputs
                    .get(id)
                    .map_or(&[][..], |made| made.places.as_slice());
                next.extend(places.iter().rev().map(|placed| (placed.as_str(), false)));
            }
        }
        order
    }
}

fn output_file(id: &str) -> String {
    format!("{}/{}.json", disk::OUTPUTS, text::file_name(id))
}

/// It has the name of its output: the file of one says where the other is.
fn model_file(id: &str) -> String {
    format!("{}/{}.fbx", disk::MODELS, text::file_name(id))
}

/// It has the name of its output too.
fn pieces_file(id: &str) -> String {
    format!("{}/{}.pieces", disk::PIECES, text::file_name(id))
}

/// That a part of an output is not broken as its matter asks.
fn not_broken(path: &str, why: &dyn fmt::Display) -> String {
    let path = quoted(path);
    format!("the part {path} is not broken into pieces: {why}")
}

/// The parts of an output that are broken, and the identities of those that are asked for and are not. Why
/// is added to what is lost.
fn to_break<'a>(
    ran: &Ran<'a>,
    cut: &Cut,
    looks: &Looks,
    shown: &mut Shown,
    identities: &[String],
    is_folded: bool,
) -> (Vec<Breaking<'a>>, Vec<String>) {
    let made_of = ran.made_of;
    let (mut breaking, mut refused) = (Vec::new(), Vec::new());
    // By the size of the pieces that are too large: the first of the parts that they leave whole, and how many.
    let mut whole_ones: BTreeMap<SameSize, (String, usize)> = BTreeMap::new();
    if !ran.destruction {
        return (breaking, refused);
    }
    for (own, &whole) in cut.parts.iter().enumerate() {
        let Some(now) = shown.became[own] else {
            continue;
        };
        let path = shown.model.part_path(now);
        let id = match own {
            0 => String::new(),
            _ => identities[whole].clone(),
        };
        // What is placed says why in its own output, but for a file: it has none of the matter of what holds it.
        let is_placed = own > 0 && is_occurrence(ran.model, made_of, whole);
        let why = made_of.not_broken.get(whole).copied().flatten();
        if is_placed != (why == Some(NotBroken::File)) {
            continue;
        }
        let mesh = |model: &Model, part: usize| model.parts[part].mesh;
        let before = mesh(&cut.model, own).map(|mesh| &cut.model.meshes[mesh].surfaces);
        let before = before.into_iter().flatten();
        let before = before.filter(|surface| !surface.triangles.is_empty());
        let before: Vec<Option<usize>> = before.map(|surface| surface.material).collect();
        // One that holds others is still there.
        if is_gone(looks, own, before.iter().copied()) {
            continue;
        }
        let changed = changed_in(looks, own, before.iter().copied(), &cut.model);
        let made = match broken_as((ran.model, made_of), whole, &id, changed, || is_folded) {
            None => continue,
            Some(Ok(made)) => made,
            Some(Err(said)) => {
                refused.push(id);
                match why.and_then(NotBroken::same_size) {
                    Some(same) => {
                        let first = whole_ones.entry(same);
                        first.or_insert((not_broken(&path, &said), 0)).1 += 1;
                    }
                    // A game cuts it where it chooses: nothing is lost.
                    None if why == Some(NotBroken::Rope) => {}
                    None => shown.lost.push(not_broken(&path, &said)),
                }
                continue;
            }
        };
        let Some(matter) = made_of.matter(whole) else {
            continue;
        };
        // The surfaces of the mesh are still there, in their order.
        let after = mesh(&shown.model, now).map(|mesh| &shown.model.meshes[mesh].surfaces);
        let after = after.into_iter().flatten();
        let worn = before.into_iter().zip(after);
        let worn = worn.filter_map(|(material, surface)| {
            let whole = material.map(|material| cut.materials[material]);
            Some((whole, surface.material?))
        });
        let worn = worn.collect();
        breaking.push(Breaking {
            id,
            path,
            matter,
            made,
            worn,
        });
    }
    let whole_ones = whole_ones.into_values();
    shown
        .lost
        .extend(whole_ones.map(|(what, count)| in_places(what, count)));
    (breaking, refused)
}

/// What is said once for so many parts, at the first of them.
fn in_places(what: String, count: usize) -> String {
    match count {
        1 => what,
        count => format!("{what} (in {} places)", grouped(count as u64)),
    }
}

/// Whether an output has something to break, for a project that turns `destruction` off: it is said.
fn leaves_out(ran: &Ran, cut: &Cut, shown: &mut Shown) -> bool {
    let made_of = ran.made_of;
    let parts = cut.parts.iter().enumerate();
    let mut parts = parts.filter_map(|(own, &whole)| {
        let now = shown.became[own]?;
        shown.model.parts[now].mesh?;
        made_of.matter(whole)?.pieces?;
        let is_whole = made_of.not_broken.get(whole).copied().flatten().is_none();
        is_whole.then_some(now)
    });
    let Some(first) = parts.next() else {
        return false;
    };
    let first = quoted(&shown.model.part_path(first));
    let count = match parts.count() {
        0 => format!("the part {first} is"),
        more => format!("{} parts, {first} first, are", grouped(more as u64 + 1)),
    };
    let what = format!(
        "{count} not broken into pieces, as {} says destruction = false",
        project::FILE
    );
    shown.lost.push(what);
    true
}

/// What an engine holds each part of a model by: see [`MadeOf::identities`].
fn identities_of(model: &Model, made_of: &MadeOf) -> Result<Vec<String>, EngineError> {
    let mut left = MOST_NAMES;
    let identities = made_of.identities(model, &mut left);
    identities.ok_or_else(|| {
        EngineError::Model(format!(
            "the identities of its parts take more than {} bytes",
            grouped(MOST_NAMES as u64)
        ))
    })
}

/// For each part, whether a variant is on it, on what holds it or on something that it holds.
fn dressed(model: &Model) -> Vec<bool> {
    let mut is_under = vec![false; model.parts.len()];
    for dressed in &model.dressed {
        is_under[dressed.part] = true;
    }
    let mut holds = is_under.clone();
    // A part comes after the one that holds it.
    let parents = || model.parts.iter().map(|part| part.parent).enumerate();
    for (at, parent) in parents() {
        is_under[at] |= parent.is_some_and(|parent| is_under[parent]);
    }
    for (at, parent) in parents().rev() {
        if let Some(parent) = parent {
            holds[parent] |= holds[at];
        }
    }
    let both = is_under.into_iter().zip(holds);
    both.map(|(under, holds)| under || holds).collect()
}

/// The name that its model gave to a part, wherever it is placed.
fn own_name(ran: &Ran, at: usize) -> String {
    let name = ran.made_of.made_as.get(at).cloned().flatten();
    name.map_or_else(|| ran.model.parts[at].name.clone(), |name| name.to_string())
}

/// Whether a variant of what places an occurrence changes it: an output is the same wherever it is
/// placed. `alone` is what its own variant makes of it.
fn is_changed(cutting: &Cutting, cut: &Cut, alone: &Looks) -> bool {
    let Some(looks) = &cutting.looks else {
        return false;
    };
    let ran = cutting.ran;
    cut.parts.iter().enumerate().any(|(own, &whole)| {
        if own > 0 && is_occurrence(ran.model, ran.made_of, whole) {
            return false;
        }
        let mesh = cut.model.parts[own].mesh.map(|it| &cut.model.meshes[it]);
        let mut worn = mesh.into_iter().flat_map(|mesh| &mesh.surfaces);
        let is_same = looks.hides(whole) == alone.hides(own)
            && worn.all(|surface| {
                let here = Piece {
                    part: own,
                    material: surface.material,
                };
                let there = Piece {
                    part: whole,
                    material: surface.material.map(|material| cut.materials[material]),
                };
                looks.of(there) == alone.of(here)
            });
        !is_same
    })
}

/// The variants that what holds a part was given, the nearest first.
fn variants_above<'a>(ran: &Ran<'a>, at: usize) -> Vec<&'a str> {
    let (model, made_of) = (ran.model, ran.made_of);
    let mut variants: Vec<&str> = Vec::new();
    let mut above = model.parts[at].parent;
    while let Some(part) = above {
        let ranks = made_of.parts.get(part).and_then(Option::as_ref);
        let ranks = ranks.into_iter().flat_map(|ranks| ranks.iter());
        for source in ranks.filter_map(|&rank| made_of.sources.get(rank)) {
            if let Some(variant) = source.variant.as_deref()
                && !variants.contains(&variant)
            {
                variants.push(variant);
            }
        }
        above = model.parts[part].parent;
    }
    variants
}

/// Refuses the occurrence `first`, that a variant of what places it changes, and names with it the others
/// that the same one does: each needs a variant of its own.
fn changed_from_above(cutting: &Cutting, first: usize) -> EngineError {
    /// The pieces that are named.
    const SHOWN: usize = 3;
    let ran = cutting.ran;
    let (model, made_of) = (ran.model, ran.made_of);
    let variants = variants_above(ran, first);
    let is_hidden = |at: usize| cutting.looks.as_ref().is_some_and(|looks| looks.hides(at));
    let others = (0..model.parts.len()).filter(|&at| {
        at != first
            && cutting.is_dressed[at]
            && is_occurrence(model, made_of, at)
            && !is_hidden(at)
            && variants_above(ran, at) == variants
            && {
                let cut = cut(model, made_of, at, &own_name(ran, at));
                let looks = Places::of(&cut.model).looks(&Changes::default());
                is_changed(cutting, &cut, &looks)
            }
    });
    let pieces: Vec<usize> = iter::once(first).chain(others).collect();
    let named = pieces.iter().take(SHOWN);
    let named: Vec<String> = named.map(|&at| quoted(&model.part_path(at))).collect();
    let more = match pieces.len() - named.len() {
        0 => String::new(),
        more => format!(" and {} more", grouped(more as u64)),
    };
    let (are, them, place) = match pieces.len() {
        1 => ("is", "it", "place it"),
        _ => ("are", "them", "place each of them"),
    };
    let variants: Vec<String> = variants.into_iter().map(quoted).collect();
    EngineError::Model(format!(
        "{}{more} {are} changed by the variant {} of what places {them}, and a model is one output for the whole project: {place} with a variant of its own",
        named.join(", "),
        variants.join(" or ")
    ))
}

/// Two models that an engine would hold one for the other.
fn two_of(key: &str, one: &str, other: &str) -> EngineError {
    EngineError::Model(format!(
        "two models have the key {} and are not the same: {one}, and {other}. An engine would hold one for the other: say an id in the ka.model of one of them, or make them the same",
        quoted(key)
    ))
}

fn worn_of(worn: &[(String, bool)]) -> Vec<Worn<'_>> {
    let worn = worn.iter();
    worn.map(|(id, is_pictured)| Worn {
        id,
        is_pictured: *is_pictured,
    })
    .collect()
}

/// The shapes that the parts of a model draw or carry, in their order.
fn shapes(model: &Model) -> impl Iterator<Item = &Mesh> {
    model.parts.iter().filter_map(|part| match &part.volume {
        Some(Volume::Shape(shape)) => Some(&shape.mesh),
        _ => part.mesh.map(|mesh| &model.meshes[mesh]),
    })
}

/// Whether two materials of the project are one: a name identifies nothing.
fn is_alike(one: &text::Material, other: &text::Material) -> bool {
    let named = text::Material {
        name: one.name.clone(),
        ..other.clone()
    };
    *one == named
}

/// Whether a material is the one it was made from, with the same pictures, whatever it is called.
fn is_same_material((now, at): (&Model, usize), (before, of): (&Model, usize)) -> bool {
    let (mut one, mut other) = (now.materials[at].clone(), before.materials[of].clone());
    (one.name, one.rank) = (String::new(), 1);
    (other.name, other.rank) = (String::new(), 1);
    let both = maps_mut(&mut one).into_iter().zip(maps_mut(&mut other));
    for (one, other) in both {
        if let (Some(one), Some(other)) = (one, other) {
            if now.textures[one.texture] != before.textures[other.texture] {
                return false;
            }
            one.texture = other.texture;
        }
    }
    one == other
}

/// Gives a material to the surfaces that have none: a reader finds one for each piece of a mesh. Gives
/// the identities of those that were added, in their order.
fn with_neutral(model: &mut Model) -> Vec<&'static str> {
    let mut added: Vec<&'static str> = Vec::new();
    let mut places: [Option<usize>; 2] = [None; 2];
    let Model {
        meshes, materials, ..
    } = model;
    for surface in meshes.iter_mut().flat_map(|mesh| &mut mesh.surfaces) {
        if surface.material.is_some() {
            continue;
        }
        let kind = usize::from(!surface.colours.is_empty());
        let place = *places[kind].get_or_insert_with(|| {
            let material = match kind {
                0 => Material::default(),
                _ => Material::under_colours(),
            };
            materials.push(material);
            added.push(NEUTRAL[kind]);
            materials.len() - 1
        });
        surface.material = Some(place);
    }
    added
}

/// Whether the parts of a model that was made alone are those from `at` on in the whole one, at the same
/// places. Its root is wherever it is placed.
pub fn is_at_rest(whole: &Model, at: usize, is_mirrored: bool, rest: &[Part]) -> bool {
    let end = end_of(whole, at);
    let here = &whole.parts[at..end];
    here.len() == rest.len()
        && here.iter().zip(rest).skip(1).all(|(here, alone)| {
            let local = match is_mirrored {
                true => flipped(alone.local),
                false => alone.local,
            };
            here.name == alone.name
                && here.parent.map(|parent| parent - at) == alone.parent
                && here.local == local
        })
}

/// The track of a part in the mirror that is put in the shapes: see [`flipped`].
fn flip(track: &mut Track) {
    for moved in &mut track.translations {
        moved.x = -moved.x;
    }
    for turn in &mut track.rotations {
        *turn = Quat::from_xyzw(turn.x, -turn.y, -turn.z, turn.w);
    }
}

/// Makes the names in a file those of the paths of its parts: two that have one name under one holder
/// are told apart. A box is said by the description, and needs no mesh.
fn flatten(model: &mut Model) {
    let steps: Vec<String> = model.parts.iter().map(|it| model.part_step(it)).collect();
    for (part, step) in model.parts.iter_mut().zip(steps) {
        part.name = step;
        if matches!(part.volume, Some(Volume::Box(_))) {
            part.volume = None;
        }
    }
}

/// The lines of the nodes of an output.
fn nodes(
    made_of: &MadeOf,
    shown: &Shown,
    placed: &[Option<String>],
    identities: &[String],
    (whole, root, has_matters): (&Model, &str, bool),
) -> Result<Vec<String>, EngineError> {
    let model = &shown.model;
    let text_of =
        |all: &'_ [Option<std::sync::Arc<str>>], at: usize| all.get(at).cloned().flatten();
    let mut lines = Vec::with_capacity(model.parts.len());
    for (at, part) in model.parts.iter().enumerate() {
        let of = shown.whole[at];
        let id = |at: usize| match at {
            0 => "",
            at => identities[shown.whole[at]].as_str(),
        };
        let kind = match at {
            0 => PartKind::Part,
            _ => made_of.kind_of(whole, of),
        };
        let path = model.part_path(at);
        let place = Placed::of(&part.local).filter(|it| it.scale.min_element() > 0.0);
        let place = place.ok_or_else(|| {
            let what = "is sheared, flat or mirrored: it is no place, turn and size";
            EngineError::Model(format!("the place of the part {} {what}", quoted(&path)))
        })?;
        let step = model.part_step(part);
        let name = match (at, part.name.as_str()) {
            (0, _) => root,
            (_, "") => step.as_str(),
            (_, name) => name,
        };
        // Where it is placed is for what places it to say.
        let label = text_of(&made_of.labels, of).filter(|_| at > 0);
        let role = text_of(&made_of.roles, of);
        let has_role = matches!(kind, PartKind::Point | PartKind::Volume);
        let matter = made_of.matter(of);
        let matter = matter.filter(|_| has_matters && kind == PartKind::Part);
        let sides = match &part.volume {
            Some(Volume::Box(sides)) => Some(numbers(sides.to_array())),
            _ => None,
        };
        let shape = match (&part.volume, part.mesh) {
            (Some(Volume::Shape(shape)), _) => Some(&shape.mesh),
            (None, Some(mesh)) => Some(&model.meshes[mesh]),
            _ => None,
        };
        let shape = shape.filter(|mesh| mesh.triangle_count() > 0);
        let mesh = shape.map(|mesh| text::MeshLine {
            node: &path,
            materials: materials_of(mesh, &shown.worn),
            bounds: mesh.bounds().map(|it| {
                let [min, max] = [it.min, it.max];
                numbers([min.x, min.y, min.z, max.x, max.y, max.z])
            }),
        });
        lines.push(line(&text::Node {
            id: id(at),
            parent: part.parent.map(id),
            name,
            fbx_name: (step != name).then_some(step.as_str()),
            label: label.as_deref(),
            kind,
            role: has_role.then_some(role.as_deref()),
            output: placed[at].as_deref(),
            matter: matter.map(|it| it.id.as_str()),
            position: numbers(place.translation.to_array()),
            rotation: numbers(one_way(place.rotation).to_array()),
            scale: numbers(place.scale.to_array().map(rounded)),
            mesh,
            sides,
        })?);
    }
    Ok(lines)
}

/// Those of the pieces of a mesh, in the order that an FBX has them.
fn materials_of<'a>(mesh: &Mesh, worn: &'a [(String, bool)]) -> Vec<&'a str> {
    let mut seen: Vec<usize> = Vec::new();
    let drawn = mesh.surfaces.iter().filter(|it| !it.triangles.is_empty());
    for material in drawn.filter_map(|surface| surface.material) {
        if !seen.contains(&material) {
            seen.push(material);
        }
    }
    seen.into_iter().map(|at| worn[at].0.as_str()).collect()
}

fn rounded(size: f32) -> f32 {
    if (size - 1.0).abs() < ROUNDING {
        1.0
    } else {
        size
    }
}

/// A turn is said by two quaternions, one against the other: the one whose last number is not below 0,
/// or else whose first number that is not 0 is above it.
pub(crate) fn one_way(turn: Quat) -> Quat {
    let all = [turn.w, turn.x, turn.y, turn.z];
    let first = all.into_iter().find(|it| *it != 0.0);
    if first.is_some_and(|it| it < 0.0) {
        -turn
    } else {
        turn
    }
}
