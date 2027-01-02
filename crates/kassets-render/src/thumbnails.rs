//! A small picture of each model, made in the background and kept in the user's cache.
//!
//! The window says which models are in sight; what is known of them is there at once, and the rest
//! comes by itself, those in sight first. Two threads share the work:
//!
//! - one looks at what is known already: in memory, then on the disk. It is quick, and does not wait
//!   for the other;
//! - one makes what is missing, one model at a time: a model may take a gigabyte while it is read.
//!
//! As for the [`Loader`](crate::Loader), the lock they share is only held to move small values.

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};
use std::{io, mem};

use kassets_core::facts::Size;
use kassets_core::made_of::{ModelKind, Placed, Placing};
use kassets_core::scripts::is_script;
use kassets_core::{Folder, Limits, Sources};

use crate::freed;
use crate::loader::{panicked, spawn};
use crate::{Filter, Picture, Scripts, Shadows};

mod cache;
mod drawing;
mod reducing;

pub use cache::{Cache, Stamp, Version};
use drawing::{Device, Drawing};
use reducing::Reducing;

/// The size of a thumbnail in pixels: the largest tile of a grid, 185 x 139, on a screen of scale 2.
/// The other sizes are made from it.
pub const WIDTH: u32 = 384;
pub const HEIGHT: u32 = 288;

/// The longest side of the small picture of a texture: three of them side by side in the panel of the
/// window, on a screen of scale 2, take 168 pixels each.
pub const TEXTURE: u32 = 256;

/// The version of the pictures: raised when a model is no longer drawn, or read, as it was, so that
/// the pictures kept from before are made again. An image test fails when a kept picture changes and
/// this does not.
pub const VERSION: u32 = 5;

/// The bytes that may be kept on the disk. The one of the demo chair takes 12 KB: this is some
/// 20,000 pictures even at twice that.
const ON_DISK: u64 = 512 << 20;
/// The bytes of the pictures held in memory: some 200, several screens of tiles.
const IN_MEMORY: u64 = 96 << 20;
/// What drawing needs is kept this long once there is nothing left to draw.
const IDLE: Duration = Duration::from_secs(10);
/// A model whose picture ends so many times with a lost device is what loses it.
const MOST_LOST: u32 = 3;

/// What there is to show for a model. Cloning it costs nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thumbnail {
    /// Of [`WIDTH`] x [`HEIGHT`] pixels, or for a texture of its own shape, up to [`TEXTURE`].
    Picture(Arc<Picture>),
    /// There is no picture, and why, in a plain sentence.
    Unshown { reason: Reason, what: Arc<str> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The file holds an animation and no shape: it is not a model.
    AnimationOnly,
    /// The model has no triangle.
    NothingShown,
    /// It could not be read or drawn.
    Unreadable,
    /// It is a script, which was never run: its project was not said to be trusted.
    NotRun,
}

impl Thumbnail {
    fn unshown(reason: Reason, what: &str) -> Self {
        Self::Unshown {
            reason,
            what: what.into(),
        }
    }

    fn is_shapeless(&self) -> bool {
        use Reason::{AnimationOnly, NothingShown};
        matches!(
            self,
            Self::Unshown {
                reason: AnimationOnly | NothingShown,
                ..
            }
        )
    }

    fn is_unreadable(&self) -> bool {
        matches!(
            self,
            Self::Unshown {
                reason: Reason::Unreadable,
                ..
            }
        )
    }

    fn memory(&self) -> u64 {
        match self {
            Self::Picture(picture) => picture.rgba.len() as u64,
            Self::Unshown { .. } => 0,
        }
    }
}

/// Makes thumbnails, one after the other, in a thread of its own.
pub trait Maker: Send + 'static {
    /// `go_on` is asked between two steps: it waits while the model that is looked at is being
    /// read, and says whether the thumbnail is still wanted.
    fn make(
        &mut self,
        folder: &Folder,
        path: &Path,
        textures: Filter,
        go_on: &dyn Fn() -> bool,
    ) -> Made;

    /// What a model says of itself, for a picture that was kept without it: nothing is drawn. None
    /// inside when it cannot be read, and None when `go_on` said no.
    fn measure(
        &mut self,
        _folder: &Folder,
        _path: &Path,
        _go_on: &dyn Fn() -> bool,
    ) -> Option<Option<Measures>> {
        Some(None)
    }

    /// There is nothing to make for now, or the device is no longer the same: what is held is let
    /// go.
    fn rest(&mut self) {}
}

/// What is read of a model whose picture was kept before it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measures {
    /// The size that its file says. None when it shows nothing.
    pub size: Option<Size>,
    /// What it places itself.
    pub placed: Vec<Placed>,
    /// What its script says it is.
    pub kind: Option<ModelKind>,
    /// Whether its script says that it is of use alone.
    pub standalone: bool,
}

pub enum Made {
    /// What the model gives until it changes, or one of the files it is made of, and the size that
    /// its file says. It is kept.
    Right(Thumbnail, Option<Size>, Sources),
    /// It failed, and may not another time: it is tried again when the folder is opened again.
    Failed(String),
    /// It is a script that may not run, and why. It is not kept: the user may say yes.
    NotRun(String),
    /// `go_on` said no.
    GivenUp,
    /// The model is made again once there is a device.
    DeviceLost,
}

/// Dropping it waits for nothing: what is being made is given up.
pub struct Thumbnails {
    shared: Arc<Shared>,
    device: Device,
}

/// While one is held, no thumbnail is made.
pub struct Hold(Arc<Shared>);

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    cache: Option<Cache>,
    /// The bytes that the pictures in memory may take.
    memory: u64,
    wake: Box<dyn Fn() + Send + Sync>,
}

/// The path of a model.
type Model = Arc<Path>;

struct State {
    folder: Option<Folder>,
    /// How textures look on the pictures.
    textures: Filter,
    /// How many times a folder was opened: what was right for one is looked at again for the next.
    round: u64,
    known: HashMap<Model, Known>,
    /// Those in sight, then all the others, as they were asked for.
    sight: Wanted,
    others: Wanted,
    /// Files that changed, and whether the models made of them are being looked for.
    touched: HashSet<PathBuf>,
    is_finding: bool,
    /// The model whose thumbnail is being looked for.
    looking: Option<Model>,
    /// Those of `known` that have no shape, and how many times they were others.
    shapeless: HashSet<Model>,
    shapes: u64,
    /// The bytes of the pictures in `known`.
    held: u64,
    /// Goes up each time what a model of `known` places is another than before.
    placed: u64,
    /// Goes up each time a picture is asked for, to know which was used last.
    uses: u64,
    holds: usize,
    /// How many devices were given, and whether there is one to draw with now.
    device: u64,
    drawable: bool,
    /// The maker has to let go of what it holds.
    to_rest: bool,
    /// Whether the last picture could be kept. Those out of sight are not made only to be lost.
    keeps: bool,
    closed: bool,
}

/// Models that are wanted. What is done meanwhile is only seen when its turn comes.
#[derive(Default)]
struct Wanted {
    all: Vec<Model>,
    set: HashSet<Model>,
    to_look: VecDeque<Model>,
    to_make: VecDeque<Model>,
}

/// What is known of a model.
#[derive(Default)]
struct Known {
    step: Step,
    /// The last one that was right, also while it is looked at again.
    thumbnail: Option<Thumbnail>,
    /// None when it is not known what it depends on.
    version: Option<Arc<Version>>,
    /// The size its file says, with the thumbnail that is there or was let go.
    size: Option<Size>,
    /// What it places itself, and what it says it is, the same. None when it is not known.
    placed: Option<Placing>,
    /// It is only for its size that it is to be made: its picture is right.
    to_measure: bool,
    /// When the folder was opened for this time, its size was looked for in vain.
    unmeasured: Option<u64>,
    used: u64,
    /// It changed while one of the threads worked on it.
    is_touched: bool,
    /// How many times the device was lost while it was made.
    lost: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    ToLook,
    Looking,
    ToMake,
    Making,
    /// It was right when the folder was opened for this time.
    Done(u64),
}

/// A model one of the threads works on.
struct Job {
    folder: Folder,
    path: Model,
    textures: Filter,
    round: u64,
    /// The device it is made with.
    device: u64,
    shown: bool,
    /// To look at it, the one that is known. To make it, the one of a picture that only lacks its size.
    version: Option<Arc<Version>>,
}

/// What the thread that makes has to do.
enum Work {
    Make(Job),
    Rest,
}

impl Thumbnails {
    /// `cache` is where they are kept: see [`Cache::folder`]. Without it they are only in memory.
    ///
    /// `wake` is called in another thread each time a thumbnail in sight begins to be made or is
    /// there, or has its [size](Self::size), and when [another file](Self::shapeless) is seen to have
    /// no shape: it should do no more than tell the window to look again. Nothing is drawn before
    /// [`Self::draw_with`], and no script is run.
    pub fn new(
        cache: Option<PathBuf>,
        limits: Limits,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        Self::with_scripts(cache, limits, Scripts::default(), wake)
    }

    /// The same, with the scripts of the projects that are trusted.
    pub fn with_scripts(
        cache: Option<PathBuf>,
        limits: Limits,
        scripts: Scripts,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let cache = cache.map(|folder| Cache::new(folder, ON_DISK, SystemTime::now));
        let device = Device::default();
        let maker = Drawing::new(limits, scripts, device.clone());
        Self::start(cache, IN_MEMORY, maker, device, wake)
    }

    /// The same for textures, in place of models: their files are read and made smaller, one at a
    /// time, and nothing is drawn. They are kept in the same folder as the others, within the same
    /// limit.
    ///
    /// They are those of the opened folder. One that is out of it is read all the same: whoever asks
    /// for it was given it by the user.
    pub fn of_textures(
        cache: Option<PathBuf>,
        limits: Limits,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let cache = cache.map(|folder| Cache::new(folder, ON_DISK, SystemTime::now).of_textures());
        Self::with_maker(cache, IN_MEMORY, Reducing { limits }, wake)
    }

    /// With another way to make them, and with other limits. The maker is not asked for the device:
    /// it is taken to have one.
    pub fn with_maker(
        cache: Option<Cache>,
        memory: u64,
        maker: impl Maker,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let thumbnails = Self::start(cache, memory, maker, Device::default(), wake)?;
        thumbnails.shared.lock().drawable = true;
        thumbnails.shared.changed.notify_all();
        Ok(thumbnails)
    }

    fn start(
        cache: Option<Cache>,
        memory: u64,
        maker: impl Maker,
        device: Device,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let state = State {
            folder: None,
            textures: Filter::default(),
            round: 0,
            known: HashMap::new(),
            sight: Wanted::default(),
            others: Wanted::default(),
            touched: HashSet::new(),
            is_finding: false,
            looking: None,
            shapeless: HashSet::new(),
            shapes: 0,
            held: 0,
            placed: 0,
            uses: 0,
            holds: 0,
            device: 0,
            drawable: false,
            to_rest: false,
            keeps: cache.is_some(),
            closed: false,
        };
        // Made first: if a thread cannot be, dropping it ends the other.
        let thumbnails = Self {
            shared: Arc::new(Shared {
                state: Mutex::new(state),
                changed: Condvar::new(),
                cache,
                memory,
                wake: Box::new(wake),
            }),
            device,
        };
        let shared = thumbnails.shared.clone();
        spawn("find thumbnails", move || shared.look())?;
        let shared = thumbnails.shared.clone();
        spawn("make thumbnails", move || shared.make(maker))?;
        Ok(thumbnails)
    }

    /// The device that draws the windows now, or none while a lost one is being replaced: whoever
    /// has it says so each time it changes, and never gives one that is lost. The same one again
    /// costs nothing. What was asked for is not lost with a device. A light is drawn as finely as
    /// the window draws it.
    pub fn draw_with(&self, device: Option<(&wgpu::Device, &wgpu::Queue, Shadows)>) {
        let device =
            device.map(|(device, queue, shadows)| (device.clone(), queue.clone(), shadows));
        let drawable = device.is_some();
        let mut held = self.device.lock().unwrap_or_else(PoisonError::into_inner);
        let is_same = held.as_ref().map(|held| &held.0) == device.as_ref().map(|new| &new.0);
        *held = device;
        drop(held);
        let mut state = self.shared.lock();
        if is_same && state.drawable == drawable {
            return;
        }
        state.device += 1;
        state.drawable = drawable;
        // Nothing may hold a lost device while another one is made.
        state.to_rest |= !is_same;
        drop(state);
        self.shared.changed.notify_all();
    }

    /// The opened folder. The same one opened again, after a change in it, has everything looked at
    /// again; meanwhile the thumbnails are still given. Another one forgets what was asked for.
    pub fn open(&self, folder: &Folder) {
        let mut state = self.shared.lock();
        state.round += 1;
        let is_same = (state.folder.as_ref()).is_some_and(|old| old.root() == folder.root());
        state.folder = Some(folder.clone());
        // The disk may have room again.
        state.keeps = self.shared.cache.is_some();
        let mut forgotten = None;
        if is_same {
            state.look_at_all();
        } else {
            state.held = 0;
            state.shapeless.clear();
            state.shapes += 1;
            state.placed += 1;
            forgotten = Some((
                mem::take(&mut state.known),
                mem::take(&mut state.sight),
                mem::take(&mut state.others),
            ));
        }
        drop(state);
        self.shared.changed.notify_all();
        drop(forgotten);
    }

    /// How the textures of the models look from close, smooth until it is said. The pictures of the
    /// other way stay on the disk, and in sight until the new ones are there. Never waits.
    pub fn draw_textures(&self, textures: Filter) {
        let mut state = self.shared.lock();
        if state.textures == textures {
            return;
        }
        state.textures = textures;
        state.round += 1;
        state.look_at_all();
        for known in state.known.values_mut() {
            known.version = None;
            // It is being made the other way.
            known.is_touched |= matches!(known.step, Step::Looking | Step::Making);
        }
        drop(state);
        self.shared.changed.notify_all();
    }

    /// The models in sight, the first ones first, in place of those that were: they go before all
    /// the others. Never waits.
    pub fn in_sight(&self, paths: &[PathBuf]) {
        let sight = Wanted::new(paths);
        let mut state = self.shared.lock();
        let old = mem::replace(&mut state.sight, sight);
        drop(state);
        self.shared.changed.notify_all();
        drop(old);
    }

    /// All the models of the folder, to be made when none in sight is left, in place of those given
    /// before. Never waits.
    pub fn in_folder(&self, paths: &[PathBuf]) {
        let others = Wanted::new(paths);
        let mut state = self.shared.lock();
        let old = mem::replace(&mut state.others, others);
        drop(state);
        self.shared.changed.notify_all();
        drop(old);
    }

    /// More models of the folder, after those that are there. Never waits.
    pub fn also(&self, paths: &[PathBuf]) {
        let mut state = self.shared.lock();
        for path in paths {
            state.others.add(path.as_path().into());
        }
        drop(state);
        self.shared.changed.notify_all();
    }

    /// Models that are not there any more: nothing is looked at nor made for them. What was made is
    /// still given. Never waits.
    pub fn without(&self, paths: &[PathBuf]) {
        let paths: HashSet<&Path> = paths.iter().map(PathBuf::as_path).collect();
        let mut state = self.shared.lock();
        state.sight.leave_out(&paths);
        state.others.leave_out(&paths);
        drop(state);
        self.shared.changed.notify_all();
    }

    /// Files of the folder that changed, models or what models are made of. Only the thumbnails made
    /// from them are looked at again, those in sight first; meanwhile the ones from before are still
    /// given. A file that comes or goes may be one that a model looks for by its name: it takes
    /// [`Self::open`]. Never waits.
    pub fn look_again(&self, paths: &[PathBuf]) {
        let mut state = self.shared.lock();
        state.touched.extend(paths.iter().cloned());
        drop(state);
        self.shared.changed.notify_all();
    }

    /// What there is to show for a model now. When the model changed, it is the one from before
    /// until the new one is there. None when it is not known yet, or was not in sight for long.
    /// Never waits.
    pub fn get(&self, path: &Path) -> Option<Thumbnail> {
        let mut state = self.shared.lock();
        state.uses += 1;
        let uses = state.uses;
        let known = state.known.get_mut(path)?;
        known.used = uses;
        known.thumbnail.clone()
    }

    /// The size that the file of a model says, also when the project corrects it. It comes with its
    /// thumbnail, and stays when the picture is let go. None when it is not known yet, or when nothing is
    /// shown of the model. Never waits.
    pub fn size(&self, path: &Path) -> Option<Size> {
        self.shared.lock().known.get(path)?.size
    }

    /// What each model places itself, and what it says it is, among those whose thumbnail was looked at
    /// or made, by their paths. A model that is not there is not known. None when it is what it was the
    /// last time, whose `round` is given back. Never waits.
    pub fn placed(&self, round: &mut Option<u64>) -> Option<HashMap<PathBuf, Placing>> {
        let state = self.shared.lock();
        if *round == Some(state.placed) {
            return None;
        }
        *round = Some(state.placed);
        let known = state.known.iter();
        let known =
            known.filter_map(|(path, known)| Some((path.to_path_buf(), known.placed.clone()?)));
        Some(known.collect())
    }

    /// The files that have no shape, among those looked at up to now: they are no models. None when
    /// they are those of the last time, whose `round` is given back. Never waits.
    pub fn shapeless(&self, round: &mut Option<u64>) -> Option<Vec<PathBuf>> {
        let state = self.shared.lock();
        if *round == Some(state.shapes) {
            return None;
        }
        *round = Some(state.shapes);
        Some(
            state
                .shapeless
                .iter()
                .map(|path| path.to_path_buf())
                .collect(),
        )
    }

    /// Whether the thumbnail of a model is being made now. Never waits.
    pub fn is_being_made(&self, path: &Path) -> bool {
        let state = self.shared.lock();
        let known = state.known.get(path);
        known.is_some_and(|known| known.step == Step::Making && !known.to_measure)
    }

    /// Held while the model that is looked at is being read, so that it does not wait for
    /// thumbnails.
    pub fn hold(&self) -> Hold {
        self.shared.lock().holds += 1;
        Hold(self.shared.clone())
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.0.lock().holds -= 1;
        self.0.changed.notify_all();
    }
}

impl Drop for Thumbnails {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.closed = true;
        let known = mem::take(&mut state.known);
        drop(state);
        self.shared.changed.notify_all();
        drop(known);
    }
}

impl Wanted {
    fn new(paths: &[PathBuf]) -> Self {
        let all: Vec<Model> = paths.iter().map(|path| path.as_path().into()).collect();
        Self {
            set: all.iter().cloned().collect(),
            to_look: all.iter().cloned().collect(),
            to_make: VecDeque::new(),
            all,
        }
    }

    fn add(&mut self, model: Model) {
        if self.set.insert(model.clone()) {
            self.to_look.push_back(model.clone());
            self.all.push(model);
        }
    }

    fn leave_out(&mut self, paths: &HashSet<&Path>) {
        let stays = |model: &Model| !paths.contains(&**model);
        self.all.retain(stays);
        self.set.retain(stays);
        self.to_look.retain(stays);
        self.to_make.retain(stays);
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Nothing that can panic is done while it is held.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        let woken = self.changed.wait(state);
        woken.unwrap_or_else(PoisonError::into_inner)
    }

    /// The thread that looks at what is known.
    fn look(&self) {
        loop {
            let mut state = self.lock();
            let job = loop {
                if state.closed {
                    return;
                }
                if !state.touched.is_empty() {
                    state = self.find_touched(state);
                    continue;
                }
                if let Some(job) = state.next_to_look() {
                    break job;
                }
                // It may have found some that are to be made.
                self.changed.notify_all();
                state = self.wait(state);
            };
            drop(state);

            let Job { folder, path, .. } = &job;
            // The one in memory first, which also holds what could not be kept.
            let known = job.version.as_ref();
            let is_current = known.is_some_and(|version| version.is_current(folder, path));
            let found = if is_current {
                Some(None)
            } else {
                let cache = self.cache.as_ref();
                cache
                    .and_then(|cache| cache.find(folder, path, job.textures, job.shown))
                    .map(Some)
            };

            let mut state = self.lock();
            state.looking = None;
            if !state.is_for(&job) {
                drop(state);
                self.changed.notify_all();
                continue;
            }
            let is_found = found.is_some();
            let shapes = state.shapes;
            let is_other = state.textures != job.textures;
            let placed = state.placed;
            let mut old = None;
            if let Some(Some((version, thumbnail))) = found {
                state.know_placed(&job.path, version.placed.clone());
                let known = state.known.entry(job.path.clone()).or_default();
                known.size = version.size;
                known.version = (!is_other).then(|| Arc::new(version));
                // The one that is there may be of another version.
                old = state.show(&job.path, thumbnail);
            }
            let known = state.known.entry(job.path.clone()).or_default();
            let is_touched = mem::take(&mut known.is_touched);
            known.to_measure = is_found && known.lacks(&job.path, job.round);
            known.step = match is_found {
                true if is_touched => Step::ToLook,
                true if known.to_measure => Step::ToMake,
                true => Step::Done(job.round),
                false if is_other => Step::ToLook,
                false => Step::ToMake,
            };
            let more = state.settle(&job.path, self.memory);
            let is_seen = is_found && state.sight.set.contains(&job.path);
            let is_seen = is_seen || state.shapes != shapes || state.placed != placed;
            drop(state);
            self.changed.notify_all();
            drop((old, more));
            if is_seen {
                (self.wake)();
            }
        }
    }

    /// Has the thumbnails made from the files that changed looked at again. The lock is not held
    /// while they are looked for: there may be many.
    fn find_touched<'a>(&'a self, mut state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        let touched = mem::take(&mut state.touched);
        let Some(folder) = state.folder.clone() else {
            return state;
        };
        state.is_finding = true;
        let mut all = Vec::with_capacity(state.known.len());
        for (path, known) in &mut state.known {
            // What it is being made of is not known yet.
            known.is_touched |= matches!(known.step, Step::Looking | Step::Making);
            all.push((path.clone(), known.version.clone()));
        }
        drop(state);
        let inside = touched.iter();
        let inside: HashSet<&Path> = inside
            .filter_map(|path| path.strip_prefix(folder.root()).ok())
            .collect();
        all.retain(|(path, version)| {
            let uses = |version: &Arc<Version>| version.uses(&inside);
            touched.contains(&**path) || version.as_ref().is_some_and(uses)
        });
        let mut state = self.lock();
        state.is_finding = false;
        for (path, _) in &all {
            state.look_at(path);
        }
        self.changed.notify_all();
        state
    }

    /// The thread that makes.
    fn make(&self, mut maker: impl Maker) {
        let mut rests = true;
        while let Some(work) = self.next_work(rests) {
            rests = matches!(work, Work::Rest);
            let Work::Make(job) = work else {
                maker.rest();
                // One after the other, the models left holes everywhere in what the process has.
                freed::give_back();
                continue;
            };
            if job.shown && job.version.is_none() {
                (self.wake)();
            }
            let go_on = || {
                let mut state = self.lock();
                loop {
                    let is_wanted =
                        state.sight.set.contains(&job.path) || state.others.set.contains(&job.path);
                    if !state.is_for(&job) || !is_wanted {
                        return false;
                    }
                    if state.holds == 0 {
                        return true;
                    }
                    state = self.wait(state);
                }
            };
            if let Some(version) = &job.version {
                self.measure(&job, version, &mut maker, &go_on);
                continue;
            }
            let Job { folder, path, .. } = &job;
            let model = Stamp::of(path);
            let began = SystemTime::now();
            let make = || maker.make(folder, path, job.textures, &go_on);
            let made = catch_unwind(AssertUnwindSafe(make))
                .unwrap_or_else(|cause| Made::Failed(panicked(path, &*cause).what));
            let (mut keeps, mut is_on_disk) = (None, false);
            let (thumbnail, version) = match made {
                Made::Right(thumbnail, size, sources) => {
                    let mut version = Version::new(folder, path, model, sources, began);
                    version.size = size;
                    if thumbnail.is_unreadable() {
                        // Nobody can tell what it places: that is not to place nothing.
                        version.placed = None;
                    }
                    let cache = self.cache.as_ref();
                    keeps = cache
                        .map(|cache| cache.keep(folder, path, job.textures, &version, &thumbnail));
                    // One that may be of a file that changed meanwhile is not taken from there.
                    is_on_disk = keeps == Some(true) && version.is_current(folder, path);
                    (thumbnail, Some(Arc::new(version)))
                }
                Made::Failed(what) => (Thumbnail::unshown(Reason::Unreadable, &what), None),
                Made::NotRun(what) => (Thumbnail::unshown(Reason::NotRun, &what), None),
                Made::GivenUp => {
                    self.not_made(&job, false);
                    continue;
                }
                Made::DeviceLost => {
                    self.not_made(&job, true);
                    continue;
                }
            };

            let mut state = self.lock();
            state.keeps = keeps.unwrap_or(state.keeps);
            if !state.is_for(&job) {
                continue;
            }
            let is_other = state.textures != job.textures;
            let placed = state.placed;
            let its = version.as_ref().and_then(|version| version.placed.clone());
            state.know_placed(&job.path, its);
            let known = state.known.entry(job.path.clone()).or_default();
            known.step = match mem::take(&mut known.is_touched) {
                true => Step::ToLook,
                false => Step::Done(job.round),
            };
            known.size = version.as_ref().and_then(|version| version.size);
            known.version = version.filter(|_| !is_other);
            known.lost = 0;
            let shapes = state.shapes;
            // Out of sight, a picture stays on the disk, where it is found once it is looked at.
            let is_unseen = !state.sight.set.contains(&job.path) && thumbnail.memory() > 0;
            let (thumbnail, _unseen) = match is_on_disk && is_unseen {
                true => (None, Some(thumbnail)),
                false => (Some(thumbnail), None),
            };
            let old = state.show(&job.path, thumbnail);
            let more = state.settle(&job.path, self.memory);
            let is_seen = state.sight.set.contains(&job.path) || state.shapes != shapes;
            let is_seen = is_seen || state.placed != placed;
            drop(state);
            self.changed.notify_all();
            drop((old, more));
            if is_seen {
                (self.wake)();
            }
        }
    }

    /// Gives its size, and what it places, to a model whose picture was kept without them. The picture
    /// stays, whatever happens.
    fn measure(
        &self,
        job: &Job,
        version: &Version,
        maker: &mut impl Maker,
        go_on: &dyn Fn() -> bool,
    ) {
        let Job { folder, path, .. } = job;
        let measure = || maker.measure(folder, path, go_on);
        let measured = catch_unwind(AssertUnwindSafe(measure)).unwrap_or(Some(None));
        let Some(measures) = measured else {
            self.not_made(job, false);
            return;
        };
        // What was read may be another model than the one of the picture.
        let is_current = version.is_current(folder, path);
        let measures = measures.filter(|_| is_current);
        let mut keeps = None;
        let version = measures.map(|measures| {
            let mut version = version.clone();
            version.size = measures.size.or(version.size);
            version.placed = Some(Placing {
                placed: measures.placed.into(),
                kind: measures.kind,
                standalone: measures.standalone,
            });
            let cache = self.cache.as_ref();
            keeps = cache.map(|cache| cache.keep_measures(folder, path, job.textures, &version));
            Arc::new(version)
        });
        let size = version.as_ref().and_then(|version| version.size);

        let mut state = self.lock();
        state.keeps = keeps.unwrap_or(state.keeps);
        if !state.is_for(job) {
            return;
        }
        let is_other = state.textures != job.textures;
        let placed = state.placed;
        if let Some(version) = &version {
            state.know_placed(&job.path, version.placed.clone());
        }
        let known = state.known.entry(job.path.clone()).or_default();
        known.to_measure = false;
        known.step = match mem::take(&mut known.is_touched) || !is_current {
            true => Step::ToLook,
            false => Step::Done(job.round),
        };
        if let Some(version) = version {
            known.size = size;
            known.version = (!is_other).then_some(version);
        }
        if size.is_none() {
            known.unmeasured = Some(job.round);
        }
        let more = state.settle(&job.path, self.memory);
        let is_seen = size.is_some() && state.sight.set.contains(&job.path);
        let is_seen = is_seen || state.placed != placed;
        drop(state);
        self.changed.notify_all();
        drop(more);
        if is_seen {
            (self.wake)();
        }
    }

    /// Puts a model back among those to make, if it is still wanted.
    fn not_made(&self, job: &Job, device_lost: bool) {
        let mut state = self.lock();
        // Another one may have been given since.
        if device_lost && state.device == job.device {
            state.drawable = false;
        }
        if !state.is_for(job) {
            return;
        }
        let known = state.known.entry(job.path.clone()).or_default();
        known.step = Step::ToMake;
        known.lost += u32::from(device_lost);
        let mut old = None;
        let is_told = known.lost >= MOST_LOST;
        if is_told {
            known.lost = 0;
            known.step = Step::Done(job.round);
            known.version = None;
            let what = "the graphics device was lost each time it was drawn";
            let unshown = Thumbnail::unshown(Reason::Unreadable, what);
            old = state.show(&job.path, Some(unshown));
        } else {
            let State { sight, others, .. } = &mut *state;
            for wanted in [sight, others] {
                if wanted.set.contains(&job.path) {
                    wanted.to_make.push_front(job.path.clone());
                }
            }
        }
        drop(state);
        self.changed.notify_all();
        drop(old);
        if is_told {
            (self.wake)();
        }
    }

    /// `rests` when the maker holds nothing. None when the thumbnails are dropped.
    fn next_work(&self, rests: bool) -> Option<Work> {
        let mut state = self.lock();
        let mut is_late = false;
        loop {
            if state.closed {
                return None;
            }
            // Before anything is made with another device.
            if mem::take(&mut state.to_rest) {
                return Some(Work::Rest);
            }
            if state.drawable
                && state.holds == 0
                && let Some(job) = state.next_to_make()
            {
                return Some(Work::Make(job));
            }
            if is_late {
                return Some(Work::Rest);
            }
            state = if rests {
                self.wait(state)
            } else {
                let woken = self.changed.wait_timeout(state, IDLE);
                let (state, waited) = woken.unwrap_or_else(PoisonError::into_inner);
                is_late = waited.timed_out();
                state
            };
        }
    }
}

impl Known {
    /// Whether its picture is right and was kept without its size, or a script without what it places,
    /// which was not looked for since the folder was opened for this time.
    fn lacks(&self, path: &Path, round: u64) -> bool {
        let is_unshown = matches!(self.thumbnail, Some(Thumbnail::Unshown { .. }));
        let version = self.version.as_ref();
        let lacks = |version: &Arc<Version>| {
            version.size.is_none() || (version.placed.is_none() && is_script(path))
        };
        !is_unshown && version.is_some_and(lacks) && self.unmeasured != Some(round)
    }
}

impl State {
    /// What a model places is this now. A file places nothing, also when it was kept before that was
    /// said.
    fn know_placed(&mut self, path: &Model, placed: Option<Placing>) {
        let placed = placed.or_else(|| (!is_script(path)).then(Placing::nothing));
        let known = self.known.entry(path.clone()).or_default();
        if known.placed != placed {
            known.placed = placed;
            self.placed += 1;
        }
    }

    /// Whether what was done for a job still means something.
    fn is_for(&self, job: &Job) -> bool {
        let folder = self.folder.as_ref();
        !self.closed && folder.is_some_and(|folder| folder.root() == job.folder.root())
    }

    /// All that is wanted is looked at again.
    fn look_at_all(&mut self) {
        for wanted in [&mut self.sight, &mut self.others] {
            // One that was to be made is looked at first: it may be right again.
            wanted.to_look = wanted.all.iter().cloned().collect();
            wanted.to_make.clear();
        }
        for known in self.known.values_mut() {
            if known.step == Step::ToMake {
                known.step = Step::ToLook;
            }
        }
    }

    /// What is known of a model may no longer be right.
    fn look_at(&mut self, path: &Model) {
        // Another folder may have been opened meanwhile.
        let Some(known) = self.known.get_mut(path) else {
            return;
        };
        // The others are looked at, or made, after the change.
        if !matches!(known.step, Step::Done(_)) {
            return;
        }
        known.step = Step::ToLook;
        for wanted in [&mut self.sight, &mut self.others] {
            if wanted.set.contains(path) {
                wanted.to_look.push_back(path.clone());
            }
        }
    }

    fn next_to_look(&mut self) -> Option<Job> {
        let folder = self.folder.as_ref()?;
        for (wanted, shown) in [(&mut self.sight, true), (&mut self.others, false)] {
            while let Some(path) = wanted.to_look.pop_front() {
                let known = self.known.entry(path.clone()).or_default();
                let is_there = !shown || known.thumbnail.is_some();
                match known.step {
                    // Whoever works on it sees where it goes next.
                    Step::Looking | Step::Making => continue,
                    // One that lacks its size has a picture to show meanwhile.
                    Step::ToMake if is_there || !known.to_measure => {
                        wanted.to_make.push_back(path);
                        continue;
                    }
                    Step::Done(round) if round == self.round && is_there => continue,
                    Step::Done(_) | Step::ToLook | Step::ToMake => {}
                }
                known.step = Step::Looking;
                self.looking = Some(path.clone());
                return Some(Job {
                    folder: folder.clone(),
                    textures: self.textures,
                    round: self.round,
                    device: self.device,
                    shown,
                    // Without its picture, it is on the disk that it has to be found.
                    version: known.version.clone().filter(|_| is_there),
                    path,
                });
            }
        }
        None
    }

    fn next_to_make(&mut self) -> Option<Job> {
        let folder = self.folder.as_ref()?;
        // One in sight may be about to be found missing.
        let looking = self.looking.as_ref();
        let is_sight_known = self.sight.to_look.is_empty()
            && self.touched.is_empty()
            && !self.is_finding
            && !looking.is_some_and(|path| self.sight.set.contains(path));
        let others = is_sight_known && self.keeps;
        for (wanted, shown, is_time) in [
            (&mut self.sight, true, true),
            (&mut self.others, false, others),
        ] {
            while is_time && let Some(path) = wanted.to_make.pop_front() {
                // It may have been in both lists.
                let known = self.known.get_mut(&path);
                let Some(known) = known.filter(|known| known.step == Step::ToMake) else {
                    continue;
                };
                known.step = Step::Making;
                let version = known.version.clone().filter(|_| known.to_measure);
                return Some(Job {
                    folder: folder.clone(),
                    textures: self.textures,
                    round: self.round,
                    device: self.device,
                    shown,
                    version,
                    path,
                });
            }
        }
        None
    }

    /// Puts a thumbnail in the place of the one that is known, which is given back: freeing it is
    /// not done under the lock.
    fn show(&mut self, path: &Path, thumbnail: Option<Thumbnail>) -> Option<Thumbnail> {
        let known = self.known.get_mut(path)?;
        let memory =
            |thumbnail: &Option<Thumbnail>| thumbnail.as_ref().map_or(0, Thumbnail::memory);
        self.held += memory(&thumbnail);
        self.held -= memory(&known.thumbnail);
        // One let go was a picture, and one found without it is a picture too.
        let has_changed = match thumbnail.as_ref().is_some_and(Thumbnail::is_shapeless) {
            true => self.shapeless.insert(path.into()),
            false => self.shapeless.remove(path),
        };
        self.shapes += u64::from(has_changed);
        mem::replace(&mut known.thumbnail, thumbnail)
    }

    /// Says where a model that was just worked on goes next: it may have been asked for meanwhile,
    /// or the folder opened again. The pictures that no longer fit in memory are given back.
    fn settle(&mut self, path: &Path, memory: u64) -> Vec<Thumbnail> {
        let known = &self.known[path];
        let (is_right, is_there) = match known.step {
            Step::Done(round) => (round == self.round, known.thumbnail.is_some()),
            _ => (false, false),
        };
        let to_make = known.step == Step::ToMake;
        for (wanted, is_done) in [
            (&mut self.sight, is_right && is_there),
            (&mut self.others, is_right),
        ] {
            if is_done || !wanted.set.contains(path) {
                continue;
            }
            let list = if to_make {
                &mut wanted.to_make
            } else {
                &mut wanted.to_look
            };
            list.push_back(path.into());
        }

        let mut gone = Vec::new();
        while self.held > memory {
            // Never one in sight, however large the screen: nothing would ask for it again. Then the
            // one asked for the longest ago.
            let held = self.known.iter().filter(|(of, known)| {
                let thumbnail = known.thumbnail.as_ref();
                ***of != *path
                    && !self.sight.set.contains(*of)
                    && thumbnail.is_some_and(|thumbnail| thumbnail.memory() > 0)
            });
            let oldest = held.min_by_key(|(_, known)| known.used);
            let Some(oldest) = oldest.map(|(of, _)| of.clone()) else {
                break;
            };
            gone.extend(self.show(&oldest, None));
        }
        gone
    }
}

#[cfg(test)]
mod tests;
