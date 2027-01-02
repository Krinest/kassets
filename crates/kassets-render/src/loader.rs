//! Models read and prepared away from whoever asks. The last one asked for wins.
//!
//! Threads that live as long as the [`Loader`] share the work, so that nothing piles up:
//!
//! - one looks at what was asked for: which file it is, whether it was already seen, and whether it
//!   or a file it was read from changed since;
//! - [`READERS`] read and prepare. A reading that has begun cannot be stopped, but it is given up
//!   half way when another model is asked for. When all of them are held, the last model asked for
//!   waits for the first to be free, and those asked for before it are never begun. A model already
//!   seen still comes back at once;
//! - one frees the models that nobody holds any more: giving back a gigabyte takes time too;
//! - one notes the movements of the model that is shown, when it is asked to: see [`Loader::note`];
//! - one breaks it into its pieces, in the same way: see [`Loader::shatter`].
//!
//! Of all the models that are kept, only the last one that was given holds decoded pixels, until it is
//! on a card: see `packed.rs`.
//!
//! The lock they share is only held to move small values, never while a disk or a model is worked
//! on: this is what lets a window ask and look between two images.

mod shards;

use std::any::Any;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::ops::Deref;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, io, mem, thread};

use kassets_core::by_hand::is_by_hand;
use kassets_core::changes::{Given as Value, Places};
use kassets_core::checking::{Checking, KnownMeshes};
use kassets_core::facts::Facts;
use kassets_core::known_parts::KnownParts;
use kassets_core::limits::{Kind, Measures};
use kassets_core::model::TextureSource;
use kassets_core::motions::{Motion, Noted};
use kassets_core::project::{self, LeftOut, Modules};
use kassets_core::scripts::asking::not_asked;
use kassets_core::scripts::{is_luau, is_script};
use kassets_core::sizes::{Correction, SaidSize};
use kassets_core::{
    Finding, FindingKind, Folder, Limits, Model, ReadError, ReadErrorKind, Sources, same_pictures,
};
use kassets_script::Took;
use kassets_script::motions::Unnoted;

use crate::decoded::Decoded;
use crate::freed;
use crate::packed::Packed;
use crate::pixels::Pixels;
use crate::prepared::{Already, Shape};
use crate::script::{Given, How, Who};
use crate::thumbnails::{Stamp, Version as Files};
use crate::{Prepared, Scripted, Scripts, Unread, With, with_signs_shown};
use shards::ToBreak;
pub use shards::{Refused, Shards, Told};

/// How many models of one script are kept, each with its settings: what a hand just undid, and the
/// variants that are looked at in turn, come back without a run.
const OF_ONE_FILE: usize = 8;

/// Each may hold all the memory a model is allowed.
const READERS: usize = 3;

/// The one of a main thread, where the command line reads the same models.
const STACK: usize = 8 << 20;

/// How long no model has left for the memory of the last ones to go back to the system.
const QUIET: Duration = Duration::from_secs(2);

/// Reads models in the background. Dropping it waits for nothing: what is being read is given up.
pub struct Loader {
    shared: Arc<Shared>,
    scripts: Scripts,
}

/// What a reading gives.
pub struct Ready {
    pub prepared: Prepared,
    pub facts: Arc<Facts>,
    /// What the limits of the project ask of it beside its facts.
    pub measures: Arc<Measures>,
    /// What can be changed on it.
    pub places: Arc<Places>,
    /// What gave it its size, when it is not the one its file says.
    pub correction: Option<Correction>,
    pub script: Scripted,
    /// What its zones are put on, away from who draws. Without its textures, whose pictures are in what is
    /// prepared, but for one that is judged after: what is judged reads them.
    pub model: Arc<Model>,
    /// Where the time of the reading went, after that of its script.
    pub spent: Spent,
    /// The project asks how far its pieces are from each other, and that was left to whoever shows it:
    /// it may take seconds, and its picture does not wait for it.
    pub gaps_wait: bool,
    /// What is judged of a model that is looked at, which comes after its picture, once nothing moves.
    /// None when its facts and measures are whole.
    pub judging: Option<Judging>,
    /// What whoever shows it needs of it, when they [said how it is made](Loader::lay_out_with).
    pub laid_out: Option<LaidOut>,
}

/// What a window makes of a model that was read.
#[derive(Clone)]
pub struct LaidOut {
    /// The window knows what it is.
    pub what: Arc<dyn Any + Send + Sync>,
    /// About how many it takes: they are counted with those of the model.
    pub bytes: u64,
}

/// Makes it, of a model and its path.
pub type LayOut = dyn Fn(&Ready, &Path) -> LaidOut + Send + Sync;

/// The facts of a model once [checked](Facts::check), and its measures, with its gaps when the project
/// asks. They are found by whoever shows it, once: a model that comes back has them.
pub struct Judging {
    judged: OnceLock<Judged>,
    judge: Box<Judge>,
    /// What was found of the parts of the last one, the same for all those that are looked at. None for a file.
    parts: Option<Arc<KnownParts>>,
    /// What is said of the model when it cannot be judged, and its path.
    counted: Arc<Facts>,
    path: PathBuf,
}

/// What was judged of a model.
pub type Judged = (Arc<Facts>, Arc<Measures>);

/// None once the argument says that it is not wanted any more.
type Judge = dyn Fn(&dyn Fn() -> bool) -> Option<(Facts, Measures)> + Send + Sync;

impl Judging {
    /// It may take seconds: away from the window. None once `still_wanted` says no.
    pub fn judge(&self, still_wanted: &dyn Fn() -> bool) -> Option<Judged> {
        if let Some(judged) = self.judged.get() {
            return Some(judged.clone());
        }
        // Whoever asks has no thread to lose: a mistake is told, as that of a reader is.
        let judge = AssertUnwindSafe(|| (self.judge)(still_wanted));
        let (facts, measures) = match catch_unwind(judge) {
            Ok(judged) => judged?,
            Err(cause) => {
                let mut facts = Facts::clone(&self.counted);
                let what = panicked(&self.path, &*cause).what;
                let finding = Finding::new(FindingKind::NotRead, "", what);
                facts.findings.push(finding);
                (facts, Measures::default())
            }
        };
        let judged = (Arc::new(facts), Arc::new(measures));
        Some(self.judged.get_or_init(|| judged).clone())
    }
}

impl Ready {
    /// Its facts and its measures, whole. None as long as they are to be judged.
    pub fn judged(&self) -> Option<Judged> {
        match &self.judging {
            Some(judging) => judging.judged.get().cloned(),
            None => Some((self.facts.clone(), self.measures.clone())),
        }
    }
}

/// Where the time of a reading goes once its script has given its model: see [`Scripted::took`] for
/// that of the script.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spent {
    /// The shapes laid out for the card.
    pub meshes: Duration,
    /// The pictures read and decoded, those that were not already.
    pub pictures: Duration,
    /// With its box. Only what is counted, for a model that is looked at: what is checked comes after its
    /// picture.
    pub facts: Duration,
    /// What the limits ask of it beside its facts. Nothing for a model that is looked at.
    pub measures: Duration,
    /// How far its pieces are from each other, when the project asks. Nothing for a model that is looked
    /// at.
    pub gaps: Duration,
}

/// Where the time of a pose went, from the value that was asked to its first image: the line that
/// `KASSETS_TIMES` writes. A model that was kept made nothing again, and spent nothing to be made.
#[derive(Clone, Copy, Debug, Default)]
pub struct Times {
    pub took: Took,
    pub spent: Spent,
    /// To the card.
    pub sent: Duration,
    pub all: Duration,
}

impl fmt::Display for Times {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms = |time: Duration| time.as_secs_f64() * 1e3;
        let (took, spent) = (self.took, self.spent);
        write!(
            f,
            "script {:.1}, shapes {:.1}, meshes {:.1}, pictures {:.1}, facts {:.1}, measures {:.1}, \
             gaps {:.1}, sent {:.1}, in all {:.1} ms",
            ms(took.script),
            ms(took.shapes),
            ms(spent.meshes),
            ms(spent.pictures),
            ms(spent.facts),
            ms(spent.measures),
            ms(spent.gaps),
            ms(self.sent),
            ms(self.all),
        )
    }
}

/// A model that was read. Cloning and dropping it cost nothing: the last one that holds it leaves
/// it to a thread that frees it.
#[derive(Clone)]
pub struct Loaded(Arc<Held>);

struct Held {
    /// None once dropped.
    ready: Option<(Ready, MadeOf)>,
    /// The bytes of what stays as long as it does: all but the pixels.
    memory: u64,
    freed: Sender<(Ready, MadeOf)>,
    /// What it was asked as, and its path.
    from: (Key, PathBuf),
    /// Those of a script that declares movements.
    notes: Option<Notes>,
}

/// What became of a movement of a model that was read: see [`Loader::note`].
#[derive(Clone, Debug, PartialEq)]
pub enum Noting {
    /// It was not asked for yet, or it was left for something else that was.
    Waits,
    /// Its places are being noted.
    Coming,
    Noted(Arc<Noted>),
    /// Why it is not, in a sentence. It is not noted again.
    Refused(String),
}

/// The movements that are waited for the most, by their names: see [`Loader::want`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    /// They are noted before the others, in this order.
    pub first: Vec<String>,
    /// A hand is on the setting of these. The others are not begun: they would be noted for a value
    /// that the hand is about to leave.
    pub is_held: bool,
}

/// The movements of a model, and what it was asked as: they are noted with its settings.
struct Notes {
    key: Key,
    folder: Folder,
    path: PathBuf,
    /// Each with what became of it, shared with the same model at other values of its setting.
    motions: Vec<(Motion, Arc<Mutex<Noting>>)>,
    /// The value of the setting of each, in the same order, when it is a number.
    values: Vec<Option<f64>>,
}

/// What a model was read from.
struct MadeOf {
    /// The model and the files it uses, and those of geometry that were not there.
    files: Files,
    /// The names pictures were looked for by. The pictures they give are only looked for if the
    /// folder is listed again: it may be long, and a model is given without waiting for it.
    names: Vec<String>,
    folder: Folder,
}

/// What a reading gave. An error is not freed elsewhere: it is small.
type Known = Result<Loaded, (Arc<MadeOf>, Unread)>;

/// Gives a model in the size that is said, or nothing when it stopped because the model was no longer
/// wanted: the last argument says whether it still is. The one beside the settings says whether the
/// user stopped its script. It says what the model is made of, even when it fails.
type Read = dyn Fn(
        Who,
        &Folder,
        &Path,
        (&SaidSize, &With, &dyn Fn() -> bool, Asked),
        &mut Sources,
        &dyn Fn() -> bool,
    ) -> Option<Result<Ready, Unread>>
    + Send
    + Sync;

/// What is asked of a reading beside its model.
#[derive(Clone, Copy, Default)]
struct Asked {
    /// The project asks how far its pieces are from each other.
    apart: bool,
    /// Its picture comes first: what is only judged of it is left to [`Ready::judging`].
    waits: bool,
    /// The shapes of what is broken of it are kept, for [`Loader::shatter`].
    breaks: bool,
}

type Wake = dyn Fn() + Send + Sync;

struct Shared {
    state: Mutex<State>,
    /// Something was asked for, is to be read, or the loader is dropped.
    changed: Condvar,
    read: Arc<Read>,
    /// See [`Loader::lay_out_with`].
    lay_out: OnceLock<Arc<LayOut>>,
    wake: Arc<Wake>,
    /// Whose scripts go first.
    who: Who,
    /// The bytes that the models seen may take.
    memory: u64,
    freed: Sender<(Ready, MadeOf)>,
}

#[derive(Default)]
struct State {
    want: Want,
    /// The same model with other settings, asked for once what is wanted now is answered.
    next: Option<Ask>,
    /// The user stopped the script of what is wanted, whether it runs yet or not.
    is_stopped: bool,
    /// How many times something was asked: a movement that is noted leaves for the next one.
    asked: u64,
    /// The model whose movements are to be noted, and when it was asked.
    to_note: Option<(Loaded, u64)>,
    /// The model that is to be broken: only the last one that was asked for.
    to_break: Option<ToBreak>,
    /// The movements that go before the others.
    wanted: Wanted,
    /// What was asked for last, when it is the model of before with other settings.
    followed: Option<Ask>,
    /// How many times the movements of a model were looked at.
    #[cfg(test)]
    looked: usize,
    /// Those that were begun, in their order.
    #[cfg(test)]
    tried: Vec<String>,
    /// The one of the last model asked for, until it is taken.
    answer: Option<Result<Loaded, Unread>>,
    /// What the readers are at, wanted or not, by the number of each reading. Those begun before a
    /// change are left out: they are of no use to who asks after it.
    running: Vec<(u64, Key)>,
    /// How many readings were begun.
    begun: u64,
    /// The first one goes first.
    seen: VecDeque<(Key, Loaded)>,
    /// The last one that was given. Whoever shows it still holds it, even when it is too large to be
    /// kept: it is not read again for them.
    given: Option<(Key, Weak<Held>)>,
    /// The last error that was given.
    failed: Option<(Key, Arc<MadeOf>, Unread)>,
    closed: bool,
}

/// What becomes of the last model asked for.
#[derive(Default)]
enum Want {
    /// Nothing was asked for, or it was answered.
    #[default]
    Nothing,
    Asked(Ask),
    /// Which file it is, and whether it was seen, is being looked for.
    Looking,
    ToRead(Box<(Ask, Key)>),
    Reading(u64),
}

#[derive(Clone)]
struct Ask {
    folder: Folder,
    path: PathBuf,
    with: With,
    /// Something changed on the disk, maybe not for this model.
    is_again: bool,
}

/// What makes two readings the same.
#[derive(Clone, PartialEq)]
struct Key {
    /// Textures are looked for in it.
    folder: PathBuf,
    /// The real path, or the one asked for when there is no such file.
    file: PathBuf,
    /// None when there is no such file.
    version: Option<Version>,
    /// What the project says of its size, asked again each time: a model whose correction changes is
    /// another one.
    size: SaidSize,
    /// The materials that the project leaves out of the checks, in the same way: the findings follow
    /// from them.
    left_out: Result<LeftOut, String>,
    /// The modules it turns on, in the same way.
    modules: Result<Modules, String>,
    /// Whether the project limits how far a piece may be from the others, in the same way: it is only
    /// measured then.
    apart: bool,
    with: With,
}

impl Key {
    /// Whether it is the same reading but for the value of a setting.
    fn is_same_but(&self, other: &Self, setting: &str) -> bool {
        self.folder == other.folder
            && self.file == other.file
            && self.version == other.version
            && self.size == other.size
            && self.left_out == other.left_out
            && self.modules == other.modules
            && self.apart == other.apart
            && is_with_but(&self.with, &other.with, setting)
    }

    /// Whether it is of the same file, whatever became of it.
    fn is_of(&self, other: &Self) -> bool {
        self.folder == other.folder && self.file == other.file
    }
}

/// Whether a script is run with the same but for the value of a setting.
fn is_with_but(one: &With, other: &With, setting: &str) -> bool {
    let without = |with: &With| {
        let mut kept = with.kept.clone();
        kept.put(setting, None, &[]);
        kept
    };
    one.detail == other.detail
        && one.typed == other.typed
        && one.placed == other.placed
        && without(one) == without(other)
}

/// The size of the file and its date, when the disk has dates.
type Version = (u64, Option<SystemTime>);

impl Loader {
    /// The models seen stay within `memory` bytes. One that is larger is given and not kept. No
    /// script is run.
    ///
    /// `wake` is called in another thread each time an answer is there: it should do no more than
    /// tell the window to call [`Self::take`].
    pub fn new(
        limits: Limits,
        memory: u64,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        Self::with_scripts(limits, memory, Scripts::default(), wake)
    }

    /// The same, with the scripts of the projects that are trusted.
    pub fn with_scripts(
        limits: Limits,
        memory: u64,
        scripts: Scripts,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let (theirs, decoded) = (scripts.clone(), Decoded::default());
        let read = move |who: Who,
                         folder: &Folder,
                         path: &Path,
                         as_asked: (&SaidSize, &With, &dyn Fn() -> bool, Asked),
                         sources: &mut Sources,
                         still_wanted: &dyn Fn() -> bool| {
            let how = (&limits, &theirs, &decoded);
            read((who, folder, path), how, as_asked, sources, still_wanted)
        };
        let (wake, read) = (Arc::new(wake), Arc::new(read));
        Self::with(memory, Who::Looked, scripts, wake, read)
    }

    /// Another one that reads in the same way and wakes the same window, for a model beside the one
    /// that is looked at. Neither takes the answer of the other. Its scripts let those of the first
    /// one go first, and begin again after them. The pictures that both models have are decoded once,
    /// and what it read is only held by who takes it.
    pub fn beside(&self) -> io::Result<Self> {
        let (wake, read) = (self.shared.wake.clone(), self.shared.read.clone());
        let beside = Self::with(0, Who::Small, self.scripts.clone(), wake, read)?;
        if let Some(lay_out) = self.shared.lay_out.get() {
            beside.lay_out_with(lay_out.clone());
        }
        Ok(beside)
    }

    /// What is made of each model in the thread that reads it, before its answer is given: it then comes
    /// with [the model](Ready::laid_out), and whoever takes it does not wait for that. It is said once, before
    /// anything is asked for.
    pub fn lay_out_with(&self, lay_out: Arc<LayOut>) {
        // A second one would find models that the first one laid out.
        let _ = self.shared.lay_out.set(lay_out);
    }

    /// With another way to read, so that a test holds it as long as it wants. It returns nothing
    /// only when its last argument, asked whether the model is still wanted, said no.
    pub fn with_reader(
        memory: u64,
        wake: impl Fn() + Send + Sync + 'static,
        read: impl Fn(
            &Folder,
            &Path,
            &mut Sources,
            &dyn Fn() -> bool,
        ) -> Option<Result<Ready, ReadError>>
        + Send
        + Sync
        + 'static,
    ) -> io::Result<Self> {
        let read = move |_: Who,
                         folder: &Folder,
                         path: &Path,
                         _: (&SaidSize, &With, &dyn Fn() -> bool, Asked),
                         sources: &mut Sources,
                         still_wanted: &dyn Fn() -> bool| {
            let read = read(folder, path, sources, still_wanted);
            read.map(|result| result.map_err(Unread::File))
        };
        let (wake, read) = (Arc::new(wake), Arc::new(read));
        Self::with(memory, Who::Looked, Scripts::default(), wake, read)
    }

    fn with(
        memory: u64,
        who: Who,
        scripts: Scripts,
        wake: Arc<Wake>,
        read: Arc<Read>,
    ) -> io::Result<Self> {
        let (freed, to_free) = mpsc::channel::<(Ready, MadeOf)>();
        // It ends with the last model, which may outlive the loader.
        spawn("free models", move || free(&to_free))?;
        // Made first: if a thread cannot be, dropping it ends the others.
        let loader = Self {
            shared: Arc::new(Shared {
                state: Mutex::default(),
                changed: Condvar::new(),
                read,
                lay_out: OnceLock::new(),
                wake,
                who,
                memory,
                freed,
            }),
            scripts,
        };
        let shared = loader.shared.clone();
        spawn("find models", move || shared.look())?;
        let (shared, scripts) = (loader.shared.clone(), loader.scripts.clone());
        spawn("note movements", move || shared.note(&scripts))?;
        let shared = loader.shared.clone();
        spawn("break models", move || shared.shatter())?;
        for _ in 0..READERS {
            let shared = loader.shared.clone();
            spawn("read models", move || shared.read())?;
        }
        Ok(loader)
    }

    /// Asks for a model of the folder, in place of the one asked for before: its answer will never
    /// be given. Never waits.
    ///
    /// It is read if it was not seen, or if it changed since: its own file, one it was read from, or
    /// one that was looked for and has come. Pictures that come are only seen by a folder that is
    /// [listed again](Folder::listed_again).
    pub fn ask(&self, folder: &Folder, path: &Path, with: &With) {
        self.ask_for(folder, path, with, false);
    }

    /// The same, after something changed on the disk: a model that could not be read is not read
    /// again either, unless it is one that changed. What has not changed is given again.
    pub fn ask_again(&self, folder: &Folder, path: &Path, with: &With) {
        self.ask_for(folder, path, with, true);
    }

    /// Asks for the model that was asked for last with other settings, while a hand changes them.
    /// What is being made goes on, and its answer is given: otherwise a hand that does not stop would
    /// see nothing. Of all that is asked for meanwhile, only the last is then made.
    pub fn follow(&self, folder: &Folder, path: &Path, with: &With) {
        let ask = Ask {
            folder: folder.clone(),
            path: path.to_owned(),
            with: with.clone(),
            is_again: false,
        };
        let mut state = self.shared.lock();
        state.asked += 1;
        state.followed = Some(ask.clone());
        let is_running = match state.want {
            Want::Nothing | Want::Asked(_) | Want::ToRead(..) => false,
            Want::Looking => true,
            // One that was begun before a change is of no use.
            Want::Reading(number) => state.running.iter().any(|(it, _)| *it == number),
        };
        if is_running {
            state.next = Some(ask);
        } else {
            state.want = Want::Asked(ask);
            state.is_stopped = false;
            self.shared.changed.notify_all();
        }
    }

    /// Whether something that was asked for is still to be answered.
    pub fn is_awaited(&self) -> bool {
        let state = self.shared.lock();
        !matches!(state.want, Want::Nothing) || state.answer.is_some()
    }

    /// Nothing that was asked for is wanted any more.
    pub fn leave(&self) {
        let mut state = self.shared.lock();
        state.asked += 1;
        state.followed = None;
        state.want = Want::Nothing;
        state.next = None;
        state.is_stopped = false;
        state.answer = None;
    }

    /// Stops the script of what is wanted, whose answer says so, even when it does not run yet.
    /// Nothing follows it.
    pub fn stop(&self) {
        let mut state = self.shared.lock();
        state.asked += 1;
        state.followed = None;
        state.next = None;
        state.is_stopped = !matches!(state.want, Want::Nothing);
    }

    fn ask_for(&self, folder: &Folder, path: &Path, with: &With, is_again: bool) {
        let ask = Ask {
            folder: folder.clone(),
            path: path.to_owned(),
            with: with.clone(),
            is_again,
        };
        let mut state = self.shared.lock();
        state.asked += 1;
        state.followed = None;
        if is_again {
            state.running.clear();
        }
        state.want = Want::Asked(ask);
        state.next = None;
        state.is_stopped = false;
        state.answer = None;
        self.shared.changed.notify_all();
    }

    /// Notes the movements that a model declares, those that are not noted yet, one after the other,
    /// with its settings: the model it was given as is where each starts from. Those that are
    /// [wanted](Self::want) go first, then the others in the order of the script. It is for the model
    /// that is shown, once all that is seen of it is there, and it leaves as soon as anything else is
    /// asked for: a model, or a stop. Only the first that is wanted goes on while a hand
    /// [follows](Self::follow) its own setting. Never waits. What becomes of each is in
    /// [`Loaded::noting`].
    ///
    /// What is noted is kept with the model, and with the same one at any other value of the setting
    /// of each movement, as long as the script and what it reads are the same.
    pub fn note(&self, loaded: &Loaded) {
        let mut state = self.shared.lock();
        state.to_note = Some((loaded.clone(), state.asked));
        self.shared.changed.notify_all();
    }

    /// Says which movements are waited for the most, in place of those said before. It may be said at
    /// each move of a hand: nothing begins nor stops for it, the one that is on its way ends, and those
    /// that come after go by it. Never waits.
    pub fn want(&self, wanted: Wanted) {
        self.shared.lock().wanted = wanted;
    }

    /// How many times the movements of a model were looked at, and how many of them were begun.
    #[cfg(test)]
    pub(crate) fn notings(&self) -> [usize; 2] {
        let state = self.shared.lock();
        [state.looked, state.tried.len()]
    }

    /// The movements that were begun, in their order.
    #[cfg(test)]
    pub(crate) fn tried(&self) -> Vec<String> {
        self.shared.lock().tried.clone()
    }

    /// The answer to the last model asked for, once, when it is there. Never waits.
    pub fn take(&self) -> Option<Result<Loaded, Unread>> {
        self.shared.lock().answer.take()
    }

    /// How many models are kept for the next time, and the bytes they are counted for.
    #[doc(hidden)]
    pub fn kept(&self) -> (usize, u64) {
        let state = self.shared.lock();
        (state.seen.len(), held(&state.seen))
    }

    /// What runs the scripts it reads.
    pub fn scripts(&self) -> &Scripts {
        &self.scripts
    }

    /// The model a file gave last, whatever became of the file since. None when it is not kept any
    /// more. Never waits.
    pub fn last(&self, folder: &Folder, path: &Path) -> Option<Loaded> {
        let state = self.shared.lock();
        let is_it = |key: &Key| key.folder == folder.root() && key.file == path;
        let seen = state.seen.iter().rfind(|(key, _)| is_it(key));
        seen.map(|(_, loaded)| loaded.clone())
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        // A reader that is held keeps what is shared, and has no use for the models.
        *state = State {
            closed: true,
            ..State::default()
        };
        self.shared.changed.notify_all();
    }
}

pub(crate) fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    let thread = thread::Builder::new().name(name.into()).stack_size(STACK);
    thread.spawn(work).map(drop)
}

/// The thread that frees.
fn free(to_free: &Receiver<(Ready, MadeOf)>) {
    while let Ok(gone) = to_free.recv() {
        drop(gone);
        while let Ok(gone) = to_free.recv_timeout(QUIET) {
            drop(gone);
        }
        freed::give_back();
    }
}

fn read(
    (who, folder, path): (Who, &Folder, &Path),
    (limits, scripts, decoded): (&Limits, &Scripts, &Decoded),
    (size, with, is_stopped, asked): (&SaidSize, &With, &dyn Fn() -> bool, Asked),
    sources: &mut Sources,
    still_wanted: &dyn Fn() -> bool,
) -> Option<Result<Ready, Unread>> {
    let Asked {
        apart,
        waits,
        breaks,
    } = asked;
    let how = How {
        who,
        with,
        is_stopped,
        breaks,
    };
    let began = SystemTime::now();
    let read = scripts.read(folder, path, limits, how, sources, still_wanted)?;
    let Given {
        mut reading,
        textures,
        script,
        signs,
        picture,
        numbers,
        inside,
        ..
    } = match read {
        Ok(given) => given,
        Err(error) => return Some(Err(error)),
    };
    // A script is written in metres: the size of a file that says it wrong is not its own.
    let mut correction = None;
    if !is_script(path) {
        (reading, correction) = reading.corrected(size.clone());
    }
    if !still_wanted() {
        return None;
    }
    let mut start = Instant::now();
    // The time since the last step.
    let mut lap = || {
        let now = Instant::now();
        now - mem::replace(&mut start, now)
    };
    let boxes = decoded.boxes(&reading.model, &numbers);
    let made_of = is_script(path).then_some(&*script.made_of);
    // The disk is only asked once the model is judged.
    let has_places = !is_script(path) || script.by_hand.is_some();
    let places_not_asked = move |folder: &Folder, path: &Path| match has_places {
        true => None,
        false => not_asked(folder, path),
    };
    let mut facts = Facts::counted(path, &reading.model, folder, made_of, &boxes);
    // What is only judged of a model that is looked at is not on the way to its picture.
    if !waits && let Ok(facts) = &mut facts {
        let checking = Checking {
            known: decoded.meshes(),
            // One that is only beside it is judged from nothing, and leaves what is known of the other.
            parts: &KnownParts::default(),
            numbers: &numbers,
            still_wanted,
        };
        let mut findings = reading.findings.clone();
        findings.extend(places_not_asked(folder, path));
        facts.check(&reading.model, findings, folder, &checking)?;
    }
    let mut spent = Spent {
        facts: lap(),
        ..Spent::default()
    };
    Some(facts.map_err(Unread::File).map(|facts| {
        let shown = (picture, &signs);
        let (prepared, pictures) = with_signs_shown(&mut reading.model, shown, limits, |model| {
            let already = Already {
                bounds: boxes.model,
                numbers: &numbers,
                inside: &inside,
                began,
            };
            Prepared::after(&textures, model, already, limits, decoded)
        });
        spent.meshes = lap().saturating_sub(pictures);
        spent.pictures = pictures;
        let mut measures = Measures::default();
        let places = Places::of(&reading.model);
        let mut model = reading.model;
        if !waits {
            measures =
                Measures::of(&model, &textures, prepared.on_card()).with_signs(&model, &signs);
            spent.measures = lap();
            if apart {
                measures.measure_apart(&model, &facts);
                spent.gaps = lap();
            }
            model.textures = Vec::new();
        }
        // The textures stay until it is judged: what is checked reads them.
        let (model, facts) = (Arc::new(model), Arc::new(facts));
        let judging = waits.then(|| {
            let (model, counted, folder) = (model.clone(), facts.clone(), folder.clone());
            let (findings, on_card) = (reading.findings, prepared.on_card());
            let asker = path.to_owned();
            let known = decoded.meshes().clone();
            let parts = (!numbers.is_empty()).then(|| decoded.parts());
            let of_script = parts.clone();
            // Nobody gives those of a file: the places of its meshes tell them apart in this one judgement, after
            // which nothing is kept.
            let numbers = match numbers.is_empty() {
                true => (0..model.meshes.len()).map(|at| at.to_string()).collect(),
                false => numbers,
            };
            let judging = move |still_wanted: &dyn Fn() -> bool| {
                // It may have waited for its turn.
                let mut facts = still_wanted().then(|| Facts::clone(&counted))?;
                let of_file = (KnownMeshes::default(), KnownParts::default());
                let (known, parts) = match &of_script {
                    Some(parts) => (&*known, &**parts),
                    None => (&of_file.0, &of_file.1),
                };
                let checking = Checking {
                    known,
                    parts,
                    numbers: &numbers,
                    still_wanted,
                };
                let mut findings = findings.clone();
                findings.extend(places_not_asked(&folder, &asker));
                facts.check(&model, findings, &folder, &checking)?;
                let measures = still_wanted()
                    .then(|| Measures::after(&model, &textures, on_card, &checking))??;
                let mut measures = measures.with_signs(&model, &signs);
                if apart && still_wanted() {
                    measures.measure_apart_after(&model, &facts, &checking);
                }
                still_wanted().then_some((facts, measures))
            };
            Judging {
                judged: OnceLock::new(),
                judge: Box::new(judging),
                parts,
                counted: facts.clone(),
                path: path.to_owned(),
            }
        });
        Ready {
            prepared,
            facts,
            measures: Arc::new(measures),
            places: Arc::new(places),
            correction,
            script,
            model,
            spent,
            gaps_wait: false,
            judging,
            laid_out: None,
        }
    }))
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Nothing that can panic is done while it is held.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for what `take` finds in the state. None when the loader is dropped.
    fn wait<T>(&self, take: impl Fn(&mut State) -> Option<T>) -> Option<T> {
        let mut state = self.lock();
        while !state.closed {
            if let Some(found) = take(&mut state) {
                return Some(found);
            }
            let woken = self.changed.wait(state);
            state = woken.unwrap_or_else(PoisonError::into_inner);
        }
        None
    }

    /// The thread that says what has to be read.
    fn look(&self) {
        while let Some(ask) = self.wait(State::next_asked) {
            // The disk may take its time.
            let key = Key::of(&ask);
            let known = self.lock().known(&key, ask.is_again);
            let known = known.into_iter().find(|known| {
                let made_of = match known {
                    Ok(loaded) => loaded.made_of(),
                    Err((made_of, _)) => made_of,
                };
                made_of.is_current(&ask.folder, &key.file)
            });
            let mut state = self.lock();
            // Something else was asked for meanwhile, or the loader was dropped.
            if !matches!(state.want, Want::Looking) {
                continue;
            }
            let reading = state.running.iter().find(|(_, running)| *running == key);
            let reading = reading.map(|(number, _)| *number);
            if let Some(known) = known {
                if let Ok(loaded) = &known {
                    state.see_again(&key, loaded);
                }
                state.answer(Some(known.map_err(|(_, error)| error)));
                self.changed.notify_all();
                drop(state);
                (self.wake)();
            } else if let Some(number) = reading {
                state.want = Want::Reading(number);
            } else {
                state.want = Want::ToRead(Box::new((ask, key)));
                self.changed.notify_all();
            }
        }
    }

    /// A thread that reads.
    fn read(&self) {
        while let Some((ask, key, number)) = self.wait(State::next_to_read) {
            let is_wanted = |state: &State| matches!(state.want, Want::Reading(n) if n == number);
            let still_wanted = || {
                let state = self.lock();
                // What was just asked for may be this one again.
                is_wanted(&state) || matches!(state.want, Want::Asked(_) | Want::Looking)
            };
            let is_stopped = || {
                let state = self.lock();
                is_wanted(&state) && state.is_stopped
            };
            let asked = Asked {
                apart: key.apart,
                // One that is only beside it is not judged by whoever shows it.
                waits: self.who == Who::Looked,
                breaks: false,
            };
            loop {
                let mut sources = Sources::default();
                let (model, began) = (Stamp::of(&key.file), SystemTime::now());
                let read = || {
                    let read = (self.read)(
                        self.who,
                        &ask.folder,
                        &ask.path,
                        (&key.size, &key.with, &is_stopped, asked),
                        &mut sources,
                        &still_wanted,
                    );
                    read.map(|read| {
                        read.map(|mut ready| {
                            let lay_out = self.lay_out.get();
                            ready.laid_out = lay_out.map(|lay_out| lay_out(&ready, &ask.path));
                            ready
                        })
                    })
                };
                let result = match catch_unwind(AssertUnwindSafe(read)) {
                    Ok(result) => result,
                    Err(cause) => Some(Err(panicked(&ask.path, &*cause).into())),
                };
                let result: Option<Known> = result.map(|result| {
                    let names = mem::take(&mut sources.names);
                    let made_of = MadeOf {
                        files: Files::new(&ask.folder, &key.file, model, sources, began),
                        names,
                        folder: ask.folder.clone(),
                    };
                    match result {
                        Ok(mut ready) => {
                            ready.gaps_wait = key.apart && !ready.measures.is_measured_apart();
                            Ok(self.hold(ready, made_of, (&key, &ask.path)))
                        }
                        Err(error) => Err((Arc::new(made_of), error)),
                    }
                });

                // Dropped once the lock is let go: one may be the last to hold a long list of files,
                // and to free pixels takes time.
                let _before;
                let _pixels;
                let mut state = self.lock();
                let wanted = is_wanted(&state);
                if result.is_none() && wanted {
                    // Asked for again just after it was given up.
                    continue;
                }
                state.running.retain(|(running, _)| *running != number);
                match &result {
                    Some(Ok(loaded)) => {
                        if wanted {
                            state.given = Some((key.clone(), Arc::downgrade(&loaded.0)));
                        }
                        _pixels = state.let_go(loaded);
                        state.keep(&key, loaded, wanted, self.memory);
                    }
                    // The user may say yes anywhere, and no file of the model tells it.
                    Some(Err((_, Unread::Untrusted(_)))) => {}
                    Some(Err((made_of, error))) if wanted => {
                        let failed = (key.clone(), made_of.clone(), error.clone());
                        _before = state.failed.replace(failed);
                    }
                    _ => {}
                }
                if wanted {
                    state.answer(result.map(|known| known.map_err(|(_, error)| error)));
                    self.changed.notify_all();
                    drop(state);
                    (self.wake)();
                }
                break;
            }
        }
    }

    fn hold(&self, ready: Ready, made_of: MadeOf, (key, path): (&Key, &Path)) -> Loaded {
        let motions = &ready.script.motions;
        let notes = (!motions.is_empty()).then(|| {
            let state = self.lock();
            let value_of = |motion: &Motion| {
                let mut settings = ready.script.settings.iter();
                let chosen = settings.find(|chosen| chosen.setting.name == motion.setting)?;
                match chosen.value {
                    Value::Number(value) => Some(value),
                    _ => None,
                }
            };
            let values: Vec<_> = motions.iter().map(value_of).collect();
            let motions = motions.iter().zip(&values).map(|(motion, value)| {
                let known =
                    state.noting_of(key, (ready.model.as_ref(), &made_of), (motion, *value));
                (
                    motion.clone(),
                    known.unwrap_or_else(|| Arc::new(Mutex::new(Noting::Waits))),
                )
            });
            Notes {
                key: key.clone(),
                folder: made_of.folder.clone(),
                path: path.to_owned(),
                motions: motions.collect(),
                values,
            }
        });
        let laid_out = ready.laid_out.as_ref().map_or(0, |laid_out| laid_out.bytes);
        Loaded(Arc::new(Held {
            memory: ready.prepared.lasting() + held_by(&ready.model, &ready.prepared) + laid_out,
            ready: Some((ready, made_of)),
            freed: self.freed.clone(),
            from: (key.clone(), path.to_owned()),
            notes,
        }))
    }

    /// The thread that notes movements.
    fn note(&self, scripts: &Scripts) {
        while let Some((loaded, asked)) = self.wait(|state| state.to_note.take()) {
            if let Some(notes) = &loaded.0.notes {
                self.note_all(scripts, notes, asked);
            }
            #[cfg(test)]
            {
                self.lock().looked += 1;
            }
        }
    }

    /// Notes the movements of a model, from one run of it at rest.
    fn note_all(&self, scripts: &Scripts, notes: &Notes, asked: u64) {
        let mut rest = None;
        while let Some(at) = self.next_to_note(notes, asked) {
            let (motion, noting) = &notes.motions[at];
            *lock(noting) = Noting::Coming;
            #[cfg(test)]
            {
                self.lock().tried.push(motion.name.clone());
            }
            let from = (&notes.folder, notes.path.as_path(), &notes.key.with);
            let go_on = || self.lock().still_notes((notes, asked), at);
            let now = match scripts.note(from, motion, &mut rest, &go_on) {
                Ok(noted) => Noting::Noted(Arc::new(noted)),
                Err(Unnoted::Stopped) => Noting::Waits,
                Err(Unnoted::Run { with, error }) => Noting::Refused(format!(
                    "the movement {} gives no model with {with}: {error}",
                    motion.name
                )),
                Err(other) => Noting::Refused(other.to_string()),
            };
            *lock(noting) = now;
            (self.wake)();
        }
    }

    /// The place of the movement to note now: the first that is wanted among those that wait, or the
    /// first of the script. None when none is to be begun.
    fn next_to_note(&self, notes: &Notes, asked: u64) -> Option<usize> {
        let wanted = {
            let state = self.lock();
            if state.closed || state.asked != asked {
                return None;
            }
            state.wanted.clone()
        };
        let motions = &notes.motions;
        let place = |name: &String| motions.iter().position(|(it, _)| it.name == *name);
        let first = wanted.first.iter().filter_map(place);
        let others = (0..motions.len()).filter(|_| !wanted.is_held);
        let mut all = first.chain(others);
        all.find(|at| *lock(&motions[*at].1) == Noting::Waits)
    }
}

/// Whether two models have the same parts at the same places among them.
fn has_same_parts(one: &Model, other: &Model) -> bool {
    let mut both = one.parts.iter().zip(&other.parts);
    one.parts.len() == other.parts.len()
        && both.all(|(a, b)| (&a.name, a.rank, a.parent) == (&b.name, b.rank, b.parent))
}

/// Whether a value of the setting of a movement is between its ends.
fn is_within(motion: &Motion, value: Option<f64>) -> bool {
    let (low, high) = (motion.from.min(motion.to), motion.from.max(motion.to));
    value.is_some_and(|value| low <= value && value <= high)
}

/// Nothing that can panic is done while one is held.
fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    /// What was asked for is answered, and what follows it is asked for.
    fn answer(&mut self, answer: Option<Result<Loaded, Unread>>) {
        self.answer = answer;
        self.want = self.next.take().map_or(Want::Nothing, Want::Asked);
        self.is_stopped = false;
    }

    fn next_asked(&mut self) -> Option<Ask> {
        match mem::replace(&mut self.want, Want::Looking) {
            Want::Asked(ask) => Some(ask),
            other => {
                self.want = other;
                None
            }
        }
    }

    fn next_to_read(&mut self) -> Option<(Ask, Key, u64)> {
        match mem::take(&mut self.want) {
            Want::ToRead(asked) => {
                let (ask, key) = *asked;
                self.begun += 1;
                self.want = Want::Reading(self.begun);
                self.running.push((self.begun, key.clone()));
                Some((ask, key, self.begun))
            }
            other => {
                self.want = other;
                None
            }
        }
    }

    /// What was last read of a model, and why it could not be the last time. A file it was read from
    /// may have changed since: the first one that is still right is the answer.
    fn known(&self, key: &Key, is_again: bool) -> Vec<Known> {
        let seen = self.seen.iter().find(|(seen, _)| seen == key);
        let given = || {
            let given = self.given.as_ref().filter(|(given, _)| given == key);
            given?.1.upgrade().map(Loaded)
        };
        let loaded = seen.map(|(_, loaded)| loaded.clone()).or_else(given);
        let failed = || {
            let failed = self.failed.as_ref();
            let (_, made_of, error) = failed.filter(|(failed, ..)| is_again && failed == key)?;
            Some(Err((made_of.clone(), error.clone())))
        };
        loaded.map(Ok).into_iter().chain(failed()).collect()
    }

    /// Whether the movement at this place, which is being noted, still is to be: nothing was asked for
    /// since, or only other values of its own setting, for a hand that waits for it. What is noted is
    /// then that of these values too: see [`Self::noting_of`].
    fn still_notes(&self, (notes, asked): (&Notes, u64), at: usize) -> bool {
        let (motion, _) = &notes.motions[at];
        let is_along = || {
            self.wanted.first.first() == Some(&motion.name)
                && is_within(motion, notes.values[at])
                && self.followed.as_ref().is_some_and(|ask| {
                    notes.key.folder == ask.folder.root()
                        && notes.path == ask.path
                        && is_with_but(&notes.key.with, &ask.with, &motion.setting)
                })
        };
        !self.closed && (self.asked == asked || is_along())
    }

    /// What became of a movement of the same model that differs at most by the value of its setting,
    /// read from the same files, when both values are between the ends of the movement: a part that
    /// moves only past an end is not where the other value has it. Neither when one has a latch that the other
    /// has not: what is noted says the parts by their places. None when there is none.
    fn noting_of(
        &self,
        key: &Key,
        (model, made_of): (&Model, &MadeOf),
        (motion, value): (&Motion, Option<f64>),
    ) -> Option<Arc<Mutex<Noting>>> {
        if !is_within(motion, value) {
            return None;
        }
        let given = self.given.as_ref().and_then(|(_, given)| given.upgrade());
        let seen = self.seen.iter().map(|(_, seen)| &seen.0);
        let mut known = seen.chain(given.as_ref());
        known.find_map(|held| {
            let notes = held.notes.as_ref()?;
            let (ready, other) = held.ready.as_ref()?;
            let is_same = notes.key.is_same_but(key, &motion.setting)
                && other.files == made_of.files
                && has_same_parts(&ready.model, model);
            let mut motions = (notes.motions.iter().zip(&notes.values)).filter(|_| is_same);
            let ((_, noting), _) =
                motions.find(|((it, _), value)| it == motion && is_within(it, **value))?;
            Some(noting.clone())
        })
    }

    /// This one is given again: it goes last.
    fn see_again(&mut self, key: &Key, loaded: &Loaded) {
        if let Some(at) = self.seen.iter().position(|(seen, _)| seen == key)
            && let Some(entry) = self.seen.remove(at)
        {
            self.seen.push_back(entry);
        }
        self.given = Some((key.clone(), Arc::downgrade(&loaded.0)));
    }

    /// Lets go of the pixels of the models that were seen, and of the one that was just read, but for
    /// those of the last one that was given: it is the only one that is on its way to a card. The
    /// others that have some were left before they were there.
    fn let_go(&self, read: &Loaded) -> Vec<Arc<Pixels>> {
        let given = self.given.as_ref().and_then(|(_, given)| given.upgrade());
        let given = given.map(Loaded);
        let is_given = |picture: &Arc<Packed>| {
            let mut given = given.iter().flat_map(|given| &given.prepared.pictures);
            given.any(|given| Arc::ptr_eq(given, picture))
        };
        let seen = self.seen.iter().map(|(_, seen)| seen);
        let pictures = seen.chain([read]).flat_map(|it| &it.prepared.pictures);
        let pictures = pictures.filter(|picture| !is_given(picture));
        pictures.filter_map(|picture| picture.let_go()).collect()
    }

    /// Keeps a model within the memory allowed. One that was read for nothing is kept too, in case
    /// it is asked for again, but goes before all those that were seen.
    fn keep(&mut self, key: &Key, loaded: &Loaded, wanted: bool, memory: u64) {
        let known = self.seen.iter().any(|(seen, _)| seen.is_of(key));
        if self.closed || (known && !wanted) {
            return;
        }
        // What the file was before it changed is of no use, and neither is this one of before.
        let is_other = |seen: &Key| seen.with != key.with;
        let is_as_now = |seen: &Key| {
            seen.version == key.version
                && seen.size == key.size
                && seen.left_out == key.left_out
                && seen.modules == key.modules
                && seen.apart == key.apart
        };
        (self.seen).retain(|(seen, _)| !seen.is_of(key) || is_other(seen) && is_as_now(seen));
        while self.seen.iter().filter(|(seen, _)| seen.is_of(key)).count() >= OF_ONE_FILE {
            let oldest = self.seen.iter().position(|(seen, _)| seen.is_of(key));
            oldest.and_then(|oldest| self.seen.remove(oldest));
        }
        if key.version.is_none() || loaded.0.memory() > memory {
            return;
        }
        let entry = (key.clone(), loaded.clone());
        if wanted {
            self.seen.push_back(entry);
        } else {
            self.seen.push_front(entry);
        }
        while held(&self.seen) > memory {
            self.seen.pop_front();
        }
    }
}

impl MadeOf {
    /// Whether the model would be read the same now. It costs a question to the disk for each file.
    fn is_current(&self, folder: &Folder, file: &Path) -> bool {
        self.files.is_current(folder, file)
            && same_pictures(&self.folder, folder, file, &self.names)
    }
}

impl Loaded {
    fn held(&self) -> &(Ready, MadeOf) {
        let held = self.0.ready.as_ref();
        held.expect("only taken when it is dropped")
    }

    fn made_of(&self) -> &MadeOf {
        &self.held().1
    }

    /// What became of the movement of this name, as [`Loader::note`] leaves it. None when the model
    /// declares no such movement.
    pub fn noting(&self, motion: &str) -> Option<Noting> {
        let notes = self.0.notes.as_ref()?;
        let (_, noting) = notes.motions.iter().find(|(it, _)| it.name == motion)?;
        Some(lock(noting).clone())
    }

    /// The modules that its project turned on when it was read, or what is wrong in what it says of them.
    pub fn modules(&self) -> &Result<Modules, String> {
        &self.0.from.0.modules
    }

    /// The scripts that the one of this model read while it ran, by their real paths, itself aside.
    pub fn scripts(&self) -> Vec<PathBuf> {
        self.read_with(is_luau)
    }

    /// The texts of places given by hand that it read, by their real paths: its own, and those of the
    /// models that it places.
    pub fn places(&self) -> Vec<PathBuf> {
        self.read_with(is_by_hand)
    }

    fn read_with(&self, is_one: fn(&Path) -> bool) -> Vec<PathBuf> {
        let made_of = self.made_of();
        let files = made_of.files.files().filter(|file| is_one(file));
        let root = made_of.folder.root();
        files.map(|file| root.join(file)).collect()
    }
}

impl Key {
    fn of(ask: &Ask) -> Self {
        let found = ask.folder.locate(&ask.path).ok().and_then(|file| {
            let about = fs::metadata(&file).ok()?;
            Some((file, (about.len(), about.modified().ok())))
        });
        // The reader will say what is wrong with one that is not found.
        let (file, version) = match found {
            Some((file, version)) => (file, Some(version)),
            None => (ask.path.clone(), None),
        };
        Self {
            folder: ask.folder.root().to_owned(),
            size: project::size_of(&ask.folder, &file),
            left_out: project::left_out(&ask.folder).map_err(|error| error.to_string()),
            modules: project::modules(&ask.folder).map_err(|error| error.to_string()),
            apart: project::limits(&ask.folder)
                .is_ok_and(|limits| limits.iter().any(|line| line.kind == Kind::Apart)),
            file,
            version,
            with: ask.with.clone(),
        }
    }
}

/// A reader that panics is a mistake of Kassets, told as an error of the file it was reading.
pub fn panicked(file: &Path, cause: &(dyn Any + Send)) -> ReadError {
    let text = cause.downcast_ref::<String>().map(String::as_str);
    let text = text.or_else(|| cause.downcast_ref::<&str>().copied());
    // It may hold text of the file.
    let text: String = text
        .unwrap_or("no reason given")
        .chars()
        .take(200)
        .collect();
    let text = text.replace(|c: char| c.is_control(), " ");
    ReadError {
        file: file.to_owned(),
        kind: ReadErrorKind::Damaged,
        place: String::new(),
        what: format!("Kassets failed while reading it: {text}"),
    }
}

impl Deref for Loaded {
    type Target = Ready;

    fn deref(&self) -> &Ready {
        &self.held().0
    }
}

impl AsRef<Prepared> for Loaded {
    fn as_ref(&self) -> &Prepared {
        &self.prepared
    }
}

impl Held {
    /// The bytes it takes now: its pixels leave once a card has them.
    fn memory(&self) -> u64 {
        let ready = self.ready.as_ref();
        self.memory + ready.map_or(0, |(ready, _)| ready.prepared.decoded())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(ready) = self.ready.take() {
            // The thread that frees lasts as long as someone can send to it.
            let _ = self.freed.send(ready);
        }
    }
}

/// The bytes of the models that are kept, whose pixels may have been let go since they were read. A
/// shape that several have counts once, and so does what was found of their parts.
fn held(seen: &VecDeque<(Key, Loaded)>) -> u64 {
    let mut counted: HashSet<*const Shape> = HashSet::new();
    let mut held = 0;
    for (_, seen) in seen {
        held += seen.0.memory();
        let own = seen.prepared.shapes.iter();
        let own: HashMap<_, _> = own
            .map(|shape| (Arc::as_ptr(shape), shape.held()))
            .collect();
        let theirs = own.iter().filter(|(shape, _)| counted.contains(*shape));
        held -= theirs.map(|(_, bytes)| bytes).sum::<u64>();
        counted.extend(own.into_keys());
    }
    let mut judging = seen.iter().filter_map(|(_, seen)| seen.judging.as_ref());
    let parts = judging.find_map(|judging| judging.parts.as_ref());
    held + parts.map_or(0, |parts| parts.bytes())
}

/// The bytes of the geometry of a model, and of the pictures inside it, which stay for what is judged: but for
/// those that what is prepared of it counts already.
fn held_by(model: &Model, prepared: &Prepared) -> u64 {
    let surfaces = model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
    let bytes = surfaces.map(|it| {
        let uvs = it.uv_sets.iter().map(|uvs| size_of_val(&**uvs));
        size_of_val(&*it.positions)
            + size_of_val(&*it.normals)
            + size_of_val(&*it.tangents)
            + uvs.sum::<usize>()
            + size_of_val(&*it.colours)
            + size_of_val(&*it.triangles)
    });
    let pictures = model.textures.iter().map(|it| match &it.source {
        TextureSource::Embedded(bytes) => {
            let is_counted = prepared.pictures.iter().any(|it| it.shares(bytes));
            if is_counted { 0 } else { bytes.len() }
        }
        TextureSource::File(_) | TextureSource::Missing(_) => 0,
    });
    (bytes.sum::<usize>() + pictures.sum::<usize>()) as u64
}

impl Prepared {
    /// The bytes it holds now.
    #[cfg(test)]
    fn memory(&self) -> u64 {
        self.lasting() + self.decoded()
    }

    /// The bytes held by the geometry and by the files of the pictures, which stay once the pixels are
    /// let go. A file that is read as two kinds of pixels counts for each.
    fn lasting(&self) -> u64 {
        fn of<T>(list: &Vec<T>) -> usize {
            list.capacity() * size_of::<T>()
        }
        // One that it has twice counts once.
        let mut seen = HashSet::new();
        let shapes = self
            .shapes
            .iter()
            .filter(|shape| seen.insert(Arc::as_ptr(*shape)));
        let files = self.pictures.iter().map(|picture| picture.packed());
        let lists = of(&self.shapes) + of(&self.places) + of(&self.pieces) + of(&self.materials);
        let tree = of(&self.tree.parents) + of(&self.tree.locals);
        (lists + tree) as u64 + shapes.map(|shape| shape.held()).sum::<u64>() + files.sum::<u64>()
    }
}

#[cfg(test)]
mod tests;
