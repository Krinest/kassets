//! The models that scripts give, read as those of the files. A script runs only when the user said
//! that its project may: [`Trust`] is asked before each run.
//!
//! One script runs at a time. That of the model that is looked at goes first: one that runs for a
//! small picture is stopped, and is run again later.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use kassets_core::by_hand::standing::Stands;
use kassets_core::changes::{Changes, Choices, Known, PieceTried, Places};
use kassets_core::folder::FolderError;
use kassets_core::layout::{self, Signs};
use kassets_core::made_of::{MadeOf, ModelKind};
use kassets_core::motions::{Motion, Noted};
use kassets_core::project::root_of;
use kassets_core::scripts::is_script;
use kassets_core::solids::Detail;
use kassets_core::trust::{Answer, Question, Runnable, Trust, TrustError, Trusted};
use kassets_core::typed::Typed;
use kassets_core::{Folder, Limits, Model, ReadError, Reading, Sources, read_with_sources};
use kassets_script::motions::{Runs, Unnoted, note_reading};
use kassets_script::{
    Again, Asked, Chosen, Files, Inscribed, Inside, Instead, Lines, Made, PlacesText, PutByHand,
    Remembered, ScriptError, ScriptErrorKind, Sleeping, Stop, Took, Unmet, Untried, inscribe,
    model, model_after,
};

/// How often it is asked whether a model is still wanted.
const STEP: Duration = Duration::from_millis(10);

/// Runs the scripts of the projects that are trusted. Every clone shares the same turns.
#[derive(Clone, Default)]
pub struct Scripts(Arc<Inner>);

#[derive(Default)]
struct Inner {
    /// None when nothing can be trusted: no script is run.
    trust: Option<Trust>,
    limits: kassets_script::Limits,
    /// The shapes of the models that are looked at, for a hand that moves a setting.
    remembered: Remembered,
    /// See [`Scripts::note_with`].
    noter: OnceLock<Arc<dyn Noter>>,
    turns: Mutex<Turns>,
    /// A script has ended, or has to.
    changed: Condvar,
    /// How many runs came to their end to note movements.
    #[cfg(test)]
    noted: std::sync::atomic::AtomicUsize,
}

#[derive(Default)]
struct Turns {
    running: Option<(Who, Stop)>,
    /// Those of the models that are looked at, which wait or run.
    looked_at: Vec<u64>,
    /// How many of these there were.
    begun: u64,
}

/// What notes the movements of the window in place of [`note_reading`]: whoever runs the window gives it,
/// to take what a command noted and to keep what is noted for the next one.
pub trait Noter: Send + Sync {
    /// Notes a movement of the model at rest, of a script as it is asked, with `run`, as [`note_reading`]
    /// does. `rest` is that model with what its run read, and when it began.
    fn note(
        &self,
        of: (&Runnable, &Motion, &Asked),
        rest: (&Made, (&Files, SystemTime)),
        runs: &mut Runs,
        run: &Running<'_>,
    ) -> Result<Noted, Unnoted>;
}

/// Gives the model as it is asked, with the files that its run read.
pub type Running<'a> = dyn Fn(&Asked) -> Result<(Made, Files), ScriptError> + Sync + 'a;

/// The model at rest of the movements that are noted, what its run read and when it began, and the runs
/// of the movements.
pub(crate) struct Rest {
    made: Made,
    read: Files,
    began: SystemTime,
    runs: Runs,
}

/// Whom a script is run for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Who {
    /// The user looks at its model.
    Looked,
    /// A small picture or a file to write, which can wait.
    Small,
}

/// Why there is no model.
#[derive(Clone, Debug, PartialEq)]
pub enum Unread {
    File(ReadError),
    Script(ScriptError),
    /// It is a script, and its project was not said to be trusted.
    Untrusted(Untrusted),
}

/// The scripts of a project are not run.
#[derive(Clone, Debug)]
pub struct Untrusted {
    /// The folder that would be trusted. It may be above the opened one: it is to be shown.
    pub root: PathBuf,
    /// What is wrong, when the project is not merely one that nobody was asked about.
    pub why: Option<String>,
    question: Option<Arc<Question>>,
}

impl Untrusted {
    fn new(question: Question) -> Self {
        let can_be = matches!(question.why(), None | Some(TrustError::Damaged(_)));
        Self {
            root: question.root().to_owned(),
            why: question.why().map(ToString::to_string),
            question: can_be.then(|| Arc::new(question)),
        }
    }

    /// Whether a yes would change something.
    pub fn can_be_trusted(&self) -> bool {
        self.question.is_some()
    }
}

/// Two questions about the same folder are the same for whoever answers.
impl PartialEq for Untrusted {
    fn eq(&self, other: &Self) -> bool {
        let of = |it: &Self| (it.root.clone(), it.why.clone(), it.can_be_trusted());
        of(self) == of(other)
    }
}

impl From<ReadError> for Unread {
    fn from(error: ReadError) -> Self {
        Self::File(error)
    }
}

impl From<ScriptError> for Unread {
    fn from(error: ScriptError) -> Self {
        Self::Script(error)
    }
}

impl Unread {
    /// Whether the model itself is not there, and not a file it needs.
    pub fn is_not_there(&self) -> bool {
        matches!(self, Self::File(error) if error.is_not_there())
    }
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(error) => error.fmt(f),
            Self::Script(error) => error.fmt(f),
            Self::Untrusted(it) => {
                f.write_str("the scripts of this project are not run")?;
                (it.why.iter()).try_for_each(|why| write!(f, ": {why}"))
            }
        }
    }
}

impl std::error::Error for Unread {}

/// What a script is run with. Nothing for a file, nor for a script as it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct With {
    /// What a variant or a trial says of its settings.
    pub kept: Choices,
    /// What a trial says of single pieces of an assembly, by their keys.
    pub placed: BTreeMap<String, PieceTried>,
    pub detail: Detail,
    /// The texts that are not saved, which stand for those of the disk.
    pub typed: Typed,
}

impl Default for With {
    fn default() -> Self {
        Self {
            kept: Choices::default(),
            placed: BTreeMap::new(),
            detail: Detail::Fine,
            typed: Typed::default(),
        }
    }
}

/// What a script says beside its model. Empty for a file.
#[derive(Clone, Debug, Default)]
pub struct Scripted {
    pub with: With,
    /// All its settings, in its order.
    pub settings: Vec<Chosen>,
    /// What was kept of them, and that it does not take as it is.
    pub unmet: Vec<Unmet>,
    /// What came of each piece of [`With::placed`].
    pub tried: BTreeMap<String, Result<Again, Untried>>,
    /// The lines that led to each of its parts.
    pub lines: Arc<Lines>,
    /// The movements it declares, in its order: see [`Loader::note`](crate::Loader::note).
    pub motions: Vec<Motion>,
    /// Where its parts stand, for a hand to put its pieces elsewhere without another run.
    pub stands: Arc<Stands>,
    /// The text of the places given by hand. None when it asks for none.
    pub by_hand: Option<PlacesText>,
    /// What was put on its pieces from that text, as their models take it.
    pub placed: Arc<[PutByHand]>,
    /// What it says the model is. None when it does not say.
    pub kind: Option<ModelKind>,
    /// What its parts came from, and are made of: see [`Loader::shatter`](crate::Loader::shatter).
    pub made_of: Arc<MadeOf>,
    /// [`MadeOf::asks_for_destruction`], which looks at all of them, for who asks at each image.
    pub asks_for_destruction: bool,
    pub took: Took,
}

/// How a model is read.
#[derive(Clone, Copy)]
pub(crate) struct How<'a> {
    pub who: Who,
    pub with: &'a With,
    /// Whether the user stopped it. It may be so before it runs.
    pub is_stopped: &'a dyn Fn() -> bool,
    /// Whether what is broken of its parts is kept: see [`Asked::breaks`].
    pub breaks: bool,
}

/// A model that was read.
#[derive(Debug)]
pub(crate) struct Given {
    pub reading: Reading,
    /// Its textures are read from it: that of the project for a script, which may be above the
    /// opened one.
    pub textures: Folder,
    pub script: Scripted,
    /// What the script says the model is.
    pub kind: Option<ModelKind>,
    /// Whether the script says that the model is of use alone.
    pub standalone: bool,
    /// The images its signs lay, by their materials.
    pub signs: Signs,
    /// What its script asks of one picture. None when it asks none.
    pub picture: Option<layout::Asked>,
    /// See [`Made::mesh_numbers`] and [`Made::inside`]. Both empty for a file.
    pub numbers: Vec<String>,
    pub inside: Vec<Option<Inside>>,
}

/// A model that was made to be written in a file.
#[derive(Debug)]
pub struct ToWrite {
    pub made: Made,
    /// What it was made from.
    pub files: Files,
    /// The real path of the script.
    pub script: PathBuf,
    /// The root of its project: what it was read from.
    pub folder: Folder,
}

/// The turn of a script, which ends when it is dropped.
struct Turn<'a> {
    inner: &'a Inner,
    /// None for a small picture.
    number: Option<u64>,
    is_running: bool,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut turns = self.inner.lock();
        if self.is_running {
            turns.running = None;
        }
        turns
            .looked_at
            .retain(|number| Some(*number) != self.number);
        drop(turns);
        self.inner.changed.notify_all();
    }
}

impl Scripts {
    /// The bytes of the shapes and the meshes kept for the next runs.
    #[doc(hidden)]
    pub fn remembered(&self) -> u64 {
        self.0.remembered.weight()
    }

    pub fn new(trust: Option<Trust>) -> Self {
        Self(Arc::new(Inner {
            trust,
            ..Inner::default()
        }))
    }

    /// The yes of the user: the scripts of this project may run from now on, in the next windows
    /// too. It writes on the disk, so it is for the background.
    pub fn trust(&self, project: &Untrusted) -> Result<(), String> {
        let (Some(trust), Some(question)) = (&self.0.trust, &project.question) else {
            return Err("nothing can be trusted here".to_owned());
        };
        let trusted = trust.trust(question);
        trusted.map(drop).map_err(|error| error.to_string())
    }

    /// Whether the scripts of the project of a folder may run. It asks the disk.
    pub fn may_run(&self, folder: &Folder) -> bool {
        let answer = self.0.trust.as_ref().map(|trust| trust.ask(folder));
        matches!(answer, Some(Answer::Trusted(_)))
    }

    /// The project of a folder when its scripts may run, or what has to be asked first. It asks the
    /// disk, each time: a project may be taken from the list meanwhile.
    pub fn ask(&self, folder: &Folder) -> Result<Trusted, Untrusted> {
        let Some(trust) = &self.0.trust else {
            return Err(Untrusted {
                root: root_of(folder).to_owned(),
                why: Some("there is no folder to keep the list of the trusted projects in".into()),
                question: None,
            });
        };
        match trust.ask(folder) {
            Answer::Trusted(trusted) => Ok(trusted),
            Answer::Not(question) => Err(Untrusted::new(question)),
        }
    }

    /// What notes the movements from now on, in place of [`note_reading`]. It is said once, before
    /// anything is noted.
    pub fn note_with(&self, noter: Arc<dyn Noter>) {
        let _ = self.0.noter.set(noter);
    }

    /// Does with a script what can wait. It lets the models that are looked at go first, and begins
    /// again when one of them comes meanwhile. None once `stop` is asked. The work ends as soon as the
    /// stop it is given is asked.
    pub fn aside<T>(&self, stop: &Stop, mut work: impl FnMut(&Stop) -> T) -> Option<T> {
        while !stop.is_asked() {
            let own = stop.under();
            if let Some(_turn) = self.0.turn(Who::Small, &own, &|| !stop.is_asked()) {
                let done = work(&own);
                if !own.is_asked() {
                    return Some(done);
                }
            }
        }
        None
    }

    /// Reads a model, from a file or from a script, in the size it says. None when `go_on` said no
    /// on the way, or when a small picture has to wait.
    pub(crate) fn read(
        &self,
        folder: &Folder,
        path: &Path,
        limits: &Limits,
        how: How<'_>,
        sources: &mut Sources,
        go_on: &dyn Fn() -> bool,
    ) -> Option<Result<Given, Unread>> {
        if !is_script(path) {
            let reading = read_with_sources(folder, path, limits, sources);
            let given = reading.map(|reading| Given {
                reading,
                textures: folder.clone(),
                script: Scripted::default(),
                kind: None,
                standalone: false,
                signs: Signs::new(),
                picture: None,
                numbers: Vec::new(),
                inside: Vec::new(),
            });
            return Some(given.map_err(Unread::File));
        }
        let script = match self.runnable(folder, path) {
            Ok(script) => script.with(how.with.typed.clone()),
            Err(error) => return Some(Err(error)),
        };
        let asked = Asked {
            kept: how.with.kept.clone(),
            placed: Instead::of_trial(&how.with.placed),
            detail: how.with.detail,
            breaks: how.breaks,
            ..Asked::default()
        };
        let (made, files) = self.run(&script, how.who, &asked, (how.is_stopped, go_on))?;
        *sources = sources_of(files, script.path());
        let given = made.map(|mut made| Given {
            reading: {
                made.reading.model.dressed_for(script.folder(), folder);
                made.reading
            },
            textures: script.folder().clone(),
            script: Scripted {
                with: how.with.clone(),
                settings: made.settings,
                unmet: made.unmet,
                tried: made.tried,
                lines: Arc::new(made.lines),
                motions: made.motions,
                stands: made.stands,
                by_hand: made.by_hand,
                placed: made.placed.into(),
                kind: made.kind,
                asks_for_destruction: made.made_of.asks_for_destruction(),
                made_of: Arc::new(made.made_of),
                took: made.took,
            },
            kind: made.kind,
            standalone: made.standalone,
            signs: made.signs,
            picture: made.picture,
            numbers: made.mesh_numbers,
            inside: made.inside,
        });
        Some(given.map_err(Unread::Script))
    }

    /// Reads the model of what is shown again, for what is not held of it: its materials and the
    /// pictures inside it. It waits for the models that are looked at, and begins again when one of
    /// them comes meanwhile.
    pub fn read_again(&self, folder: &Folder, path: &Path, with: &With) -> Result<Model, Unread> {
        let how = How {
            who: Who::Small,
            with,
            is_stopped: &|| false,
            breaks: false,
        };
        let limits = Limits::default();
        loop {
            let mut sources = Sources::default();
            if let Some(given) = self.read(folder, path, &limits, how, &mut sources, &|| true) {
                return given.map(|given| given.reading.model);
            }
        }
    }

    /// What a script is known to give, for the changes whose part is not in what is shown: see
    /// [`Sleeping::known_for`]. None when a model that is looked at goes first, which it always
    /// does, or when the script is not run. What was learnt on the way is not lost.
    pub fn known_for(
        &self,
        folder: &Folder,
        (path, typed): (&Path, &Typed),
        sleeping: &mut Sleeping,
        shown: &Places,
        all: &[Changes],
    ) -> Option<Known> {
        let script = self.runnable(folder, path).ok()?.with(typed.clone());
        let stop = Stop::default();
        let _turn = self.0.turn(Who::Small, &stop, &|| true)?;
        let known = sleeping.known_for(&script, shown, all, &self.0.limits, &stop);
        (!stop.is_asked()).then_some(known)
    }

    /// Makes the model of a script to write it in a file. It waits for the models that are looked at,
    /// and begins again when one of them comes meanwhile. None once `go_on` says no.
    pub fn make(
        &self,
        folder: &Folder,
        path: &Path,
        asked: &Asked,
        go_on: &dyn Fn() -> bool,
    ) -> Option<Result<ToWrite, Unread>> {
        while go_on() {
            // Asked each time: a script that waited may not be trusted any more.
            let script = match self.runnable(folder, path) {
                Ok(script) => script,
                Err(error) => return Some(Err(error)),
            };
            let Some((made, files)) = self.run(&script, Who::Small, asked, (&|| false, go_on))
            else {
                continue;
            };
            let to_write = made.map(|made| ToWrite {
                made,
                files,
                script: script.path().to_owned(),
                folder: script.folder().clone(),
            });
            return Some(to_write.map_err(Unread::Script));
        }
        None
    }

    /// Notes the places of the parts along a movement of the model of a script, with the settings of
    /// `with`: see [`note_reading`], or the [`Noter`] that was given. `rest` is the model as it is shown,
    /// from which each of its movements goes, and what their runs gave: the first of them makes it, and
    /// the others find it there. Its runs wait for the models that are looked at, one at a time, and it
    /// is given up as soon as `go_on` says no.
    pub(crate) fn note(
        &self,
        (folder, path, with): (&Folder, &Path, &With),
        motion: &Motion,
        rest: &mut Option<Rest>,
        go_on: &(dyn Fn() -> bool + Sync),
    ) -> Result<Noted, Unnoted> {
        let script = self.runnable(folder, path);
        let script = script.map_err(|error| Unnoted::Refused(error.to_string()))?;
        let script = script.with(with.typed.clone());
        let run = |asked: &Asked| {
            while go_on() {
                if let Some((made, files)) =
                    self.run(&script, Who::Small, asked, (&|| false, go_on))
                {
                    #[cfg(test)]
                    {
                        let noted = &self.0.noted;
                        noted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    return made.map(|made| (made, files));
                }
            }
            Err(ScriptError {
                kind: ScriptErrorKind::Stopped,
                file: script.path().to_owned(),
                line: None,
                what: "it was stopped".to_owned(),
                placed: None,
            })
        };
        let asked = Asked {
            kept: with.kept.clone(),
            placed: Instead::of_trial(&with.placed),
            detail: with.detail,
            ..Asked::default()
        };
        let made = match rest.take() {
            Some(made) => made,
            None => {
                let began = SystemTime::now();
                let (made, read) = run(&asked).map_err(|error| match error.kind {
                    ScriptErrorKind::Stopped => Unnoted::Stopped,
                    _ => Unnoted::Refused(error.to_string()),
                })?;
                Rest {
                    made,
                    read,
                    began,
                    // The window keeps the other cores for what is seen.
                    runs: Runs::new(1),
                }
            }
        };
        let rest = rest.insert(made);
        let Some(noter) = self.0.noter.get() else {
            let stop = Stop::default();
            let noted = note_reading(motion, &rest.made, &asked, &stop, &mut rest.runs, run)?;
            return Ok(noted.0);
        };
        let of = (&script, motion, &asked);
        let read = (&rest.made, (&rest.read, rest.began));
        noter.note(of, read, &mut rest.runs, &run)
    }

    /// Puts the settings that are tried in the text of a script, which stands for what its file holds:
    /// see [`inscribe`]. The other texts are those of `with`. It waits for the models that are looked
    /// at, and begins again when one of them comes meanwhile. No file is written.
    pub fn inscribe(
        &self,
        folder: &Folder,
        (path, text): (&Path, &Arc<str>),
        with: &With,
    ) -> Result<Inscribed, Unread> {
        loop {
            // Asked each time: a script that waited may not be trusted any more.
            let script = self.runnable(folder, path)?.with(with.typed.clone());
            let stop = Stop::default();
            let Some(_turn) = self.0.turn(Who::Small, &stop, &|| true) else {
                continue;
            };
            let done = inscribe(&script, text, &with.kept, &self.0.limits, &stop);
            if !stop.is_asked() {
                return done.map_err(Unread::Script);
            }
        }
    }

    /// The places given by hand that a script asks for, with these texts in the place of those of the disk. It
    /// waits for the models that are looked at, and begins again when one of them comes meanwhile.
    pub fn asks_for_places(
        &self,
        folder: &Folder,
        path: &Path,
        typed: &Typed,
    ) -> Result<Option<PathBuf>, Unread> {
        loop {
            // Asked each time: a script that waited may not be trusted any more.
            let script = self.runnable(folder, path)?.with(typed.clone());
            let asked = Asked::default();
            if let Some((made, _)) = self.run(&script, Who::Small, &asked, (&|| false, &|| true)) {
                let made = made.map_err(Unread::Script)?;
                return Ok(made.by_hand.map(|asked| asked.path));
            }
        }
    }

    fn runnable(&self, folder: &Folder, path: &Path) -> Result<Runnable, Unread> {
        let unread = |error: FolderError| Unread::File(ReadError::of_file(path, error));
        // One that is gone is said to be, whether it could run or not.
        folder.locate(path).map_err(unread)?;
        let trusted = self.ask(folder).map_err(Unread::Untrusted)?;
        trusted.script(path).map_err(unread)
    }

    /// Runs a script in its turn. None when it is not wanted any more, or has to wait.
    fn run(
        &self,
        script: &Runnable,
        who: Who,
        asked: &Asked,
        (is_stopped, go_on): (&dyn Fn() -> bool, &dyn Fn() -> bool),
    ) -> Option<(Result<Made, ScriptError>, Files)> {
        let stop = Stop::default();
        let turn = self.0.turn(who, &stop, go_on)?;
        if is_stopped() {
            stop.stop();
        }
        let limits = &self.0.limits;
        // The small pictures would push those of the model that is looked at out of it, and a file is written
        // from a model that is made from nothing.
        let remembered = (who == Who::Looked).then_some(&self.0.remembered);
        thread::scope(|scope| {
            let (sender, answer) = mpsc::channel();
            let theirs = stop.clone();
            let work = move || {
                let mut files = Files::default();
                let made = match remembered {
                    Some(remembered) => {
                        model_after(script, asked, limits, &theirs, &mut files, remembered)
                    }
                    None => model(script, asked, limits, &theirs, &mut files),
                };
                // Before it is told: `go_on` may hold whoever hears it, for a model that waits for
                // this turn.
                drop(turn);
                // Nobody listens any more when it failed.
                let _ = sender.send((made, files));
            };
            let thread = thread::Builder::new().name("run a script".into());
            if let Err(error) = thread.spawn_scoped(scope, work) {
                let error = ScriptError {
                    kind: ScriptErrorKind::NotRun,
                    file: script.path().to_owned(),
                    line: None,
                    what: format!("it is not started: {error}"),
                    placed: None,
                };
                return Some((Err(error), Files::default()));
            }
            let mut is_wanted = true;
            loop {
                match answer.recv_timeout(STEP) {
                    Ok((made, files)) => {
                        let is_stopped = made
                            .as_ref()
                            .is_err_and(|error| error.kind == ScriptErrorKind::Stopped);
                        // Only one that is looked at is stopped by the user.
                        let has_to_wait = who == Who::Small && is_stopped;
                        return (is_wanted && !has_to_wait).then_some((made, files));
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if is_stopped() {
                            stop.stop();
                        }
                        if is_wanted && !go_on() {
                            is_wanted = false;
                            stop.stop();
                        }
                    }
                    // It panicked, and so does the scope.
                    Err(RecvTimeoutError::Disconnected) => return None,
                }
            }
        })
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Turns> {
        // Nothing that can panic is done while it is held.
        self.turns.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until no other script runs. None when `go_on` said no meanwhile.
    fn turn(&self, who: Who, stop: &Stop, go_on: &dyn Fn() -> bool) -> Option<Turn<'_>> {
        let mut turn = Turn {
            inner: self,
            number: None,
            is_running: false,
        };
        if who == Who::Looked {
            let mut turns = self.lock();
            turns.begun += 1;
            turn.number = Some(turns.begun);
            let mine = turns.begun;
            turns.looked_at.push(mine);
            if let Some((Who::Small, small)) = &turns.running {
                small.stop();
            }
        }
        loop {
            {
                let mut turns = self.lock();
                let is_free = turns.running.is_none();
                if is_free && (who == Who::Looked || turns.looked_at.is_empty()) {
                    turns.running = Some((who, stop.clone()));
                    turn.is_running = true;
                    drop(turns);
                    return Some(turn);
                }
                let woken = self.changed.wait_timeout(turns, STEP);
                drop(woken.unwrap_or_else(PoisonError::into_inner));
            }
            // Out of the lock: it may wait for the model that is looked at.
            if !go_on() {
                return None;
            }
        }
    }
}

/// What a run used, as a reader says it.
pub fn sources_of(files: Files, script: &Path) -> Sources {
    let from = script.parent().unwrap_or(script);
    let read = files.read().chain(&files.project);
    Sources {
        files: read.filter(|it| *it != script).cloned().collect(),
        missing: files
            .missing
            .iter()
            .filter_map(|it| address(from, it))
            .collect(),
        names: Vec::new(),
        placed: Vec::new(),
        kind: None,
        standalone: false,
    }
}

/// The address of a file from a folder, as a model may write it: [`Folder::find_uri`] finds it.
fn address(from: &Path, file: &Path) -> Option<String> {
    let alike = from.components().zip(file.components());
    let alike = alike.take_while(|(a, b)| a == b).count();
    let mut written = ".".to_owned();
    for _ in from.components().skip(alike) {
        written.push_str("/..");
    }
    for step in file.components().skip(alike) {
        let Component::Normal(step) = step else {
            return None;
        };
        written.push('/');
        written.push_str(&step.to_str()?.replace('%', "%25"));
    }
    Some(written)
}

#[cfg(test)]
mod tests;
