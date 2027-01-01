//! Runs a script in Luau, closed in, and takes the model it gives back: the same as the one of a file.
//! What a script may write is in `docs/scripts.md`, and what closes it in is in
//! `docs/closed-scripts.md`.

pub mod api;
mod assemble;
mod by_hand;
mod check;
mod error;
mod files;
mod fixed;
mod given;
mod instead;
mod library;
mod lines;
mod maths;
pub mod motions;
mod points;
mod remembered;
mod scripts;
mod settings;
mod shared;
mod shelf;
mod sleeping;
mod sources;
mod things;
mod value;
mod words;
mod writing;

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use kassets_core::by_hand::standing::Stands;
use kassets_core::changes::Choices;
use kassets_core::layout;
use kassets_core::made_of::{Fixing, MadeOf, ModelKind};
use kassets_core::motions::Motion;
use kassets_core::report::{Finding, FindingKind};
use kassets_core::solids::{Budget, Detail, grouped};
use kassets_core::trust::Runnable;
use kassets_core::typed::Typed;
use kassets_core::{Folder, Reading};
use mlua::InterruptHandle;

pub use assemble::Inside;
pub use by_hand::{PlacesText, PutByHand};
pub use error::{ScriptError, ScriptErrorKind};
pub use files::{Files, Stamp};
pub use fixed::Fixed;
pub use instead::{Again, Instead, Untried};
pub use lines::{Calls, Line, Lines, RanScript};
pub use remembered::Remembered;
pub use settings::{Chosen, Given, Setting, SettingKind, Unmet, choose, choose_placed, put_placed};
pub use shared::{InPicture, Shared, Shown};
pub use sleeping::Sleeping;
pub use value::Value;
pub use words::{nearest, or_which, plain};
pub use writing::{Inscribed, inscribe};

use by_hand::ByHand;
use check::Bench;
use error::Said;
use files::Used;
use instead::{Emptied, Tries, Trying};
use scripts::Scripts;
use value::Taking;
use words::quoted;

/// Where the random numbers of a script start. It is always there: the same script gives the same
/// model.
const SEED: u32 = 7;

/// The reader of Luau, and its machine when a call goes through one of ours, take a real stack.
const STACK: usize = 64 << 20;

/// How often it is looked whether a script has to stop.
const STEP: Duration = Duration::from_millis(10);

/// What a script that has to stop is given to do so. After that its thread is left to itself.
const GRACE: Duration = Duration::from_secs(2);

/// Threads left to themselves at once: no script is run while there are so many.
const MOST_LEFT: usize = 2;

static LEFT: AtomicUsize = AtomicUsize::new(0);

/// The triangles that a model may show, those of a mesh each time a part shows it. All that holds this
/// number is made from here.
///
/// What a part that is there again costs is its place, and what goes by the triangles that are shown:
/// the light, which draws each of them in 192 maps, the box of the model, how its pictures lie, and the
/// search for the same parts. The masks and the faces that share a plane have a limit of their own, of
/// four million, past which they are left out and said. A file may show fifty million: one that a script
/// gives is always read.
const MOST_SHOWN: u64 = 10_000_000;

/// What a script may ask for before it is stopped.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Bytes of the values that Luau holds for the script.
    pub memory: usize,
    /// How long it may run, the scripts it asks for included.
    pub time: Duration,
    /// What the shapes may take, and what the parts and the materials hold. Its triangles are also
    /// the most that the meshes of a model hold.
    pub shapes: Budget,
    /// The triangles that a model may show: a mesh counts as many times as it is used.
    pub shown: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory: 256 << 20,
            time: Duration::from_secs(5),
            shapes: Budget::default(),
            shown: MOST_SHOWN,
        }
    }
}

/// Stops a script, from any thread: every clone stops the same one.
#[derive(Clone, Debug, Default)]
pub struct Stop {
    is_asked: Arc<AtomicBool>,
    above: Option<Arc<Self>>,
}

impl Stop {
    /// Another one, which is asked as soon as this one is, and not the other way round.
    pub fn under(&self) -> Self {
        Self {
            is_asked: Arc::default(),
            above: Some(Arc::new(self.clone())),
        }
    }

    pub fn stop(&self) {
        self.is_asked.store(true, Ordering::Relaxed);
    }

    pub fn is_asked(&self) -> bool {
        let above = self.above.as_ref();
        self.is_asked.load(Ordering::Relaxed) || above.is_some_and(|above| above.is_asked())
    }
}

/// What a model is asked with.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    /// What a variant or a trial says of the settings. What the script does not take is told in
    /// [`Made::unmet`], and is no error: it may have changed since.
    pub kept: Choices,
    /// The values of the settings that are not as the script says, by their names. They come over
    /// those that were kept. One that the script does not take is an error.
    pub settings: BTreeMap<String, Given>,
    /// The same as someone types them, `0.7` or `true`: the kind of the setting says how each is read.
    /// They come over all the others.
    pub typed: BTreeMap<String, String>,
    pub detail: Detail,
    /// For a build for an engine: each value of a setting, that of a model that is placed too, is the one
    /// that its key says. See [`Setting::on_step`].
    pub on_grid: bool,
    /// The variant that the model is made with, by the name of its file without `.toml`, as when another
    /// script places it: its changes are then in the model, and its settings come under all those above.
    pub placed_with: Option<String>,
    /// To break what a project that turns `destruction` on breaks, in a build or to count it: the shapes of the
    /// parts that are broken are kept in [`MadeOf::breakable`], and the materials that their matters have
    /// inside are in the model, after the others.
    pub breaks: bool,
    /// What is tried on some of its occurrences, by their keys, the paths of their parts. What the script
    /// computed from the settings it gave them stays. What came of each is told in [`Made::tried`]: one
    /// that is not there is no error.
    pub placed: BTreeMap<String, Instead>,
}

impl Default for Asked {
    /// As written.
    fn default() -> Self {
        Self {
            kept: Choices::default(),
            settings: BTreeMap::new(),
            typed: BTreeMap::new(),
            detail: Detail::Fine,
            on_grid: false,
            placed_with: None,
            breaks: false,
            placed: BTreeMap::new(),
        }
    }
}

/// A model, and what a file does not say of it.
#[derive(Clone, Debug)]
pub struct Made {
    /// As a reader gives it.
    pub reading: Reading,
    /// All the settings of the script, in its order.
    pub settings: Vec<Chosen>,
    /// What was kept of the settings, and that the script does not take as it is.
    pub unmet: Vec<Unmet>,
    /// The lines that led to each part.
    pub lines: Lines,
    /// What each part came from, and its label.
    pub made_of: MadeOf,
    /// What the script says the model is. None when it says nothing.
    pub kind: Option<ModelKind>,
    /// The path that the script says the model is held by, from the root of the project and without
    /// its extension, when it is not that of the script.
    pub id: Option<String>,
    /// Whether the script says that the model is of use alone, though others place it.
    pub standalone: bool,
    /// What it asks of its one picture. None when it asks none.
    pub picture: Option<layout::Asked>,
    /// The settings that share that picture, as `picture.settings` writes them.
    pub sharing: Vec<BTreeMap<String, Given>>,
    /// What its materials are for the shader of an engine, by their keys: see
    /// [`Material::key`](kassets_core::model::Material::key). Those that say nothing are not there.
    pub numbers: BTreeMap<String, f32>,
    /// The [number](kassets_core::model::Mesh::number) of each mesh of the model, in their order: two runs
    /// that give the same one give the same mesh.
    pub mesh_numbers: Vec<String>,
    /// Where its textures that are inside a file that it places come from, by their places in the model. Those
    /// after the last one of them are not there.
    pub inside: Vec<Option<Inside>>,
    /// The movements it declares, in their order, checked against its settings: they are noted only
    /// when it is asked, by [`motions::note`].
    pub motions: Vec<Motion>,
    /// Whether an export writes its movements as clips in the file of the model: `clips = "file"`.
    pub clips: bool,
    /// The images that it lays with `:sign`, by the materials of their faces.
    pub signs: layout::Signs,
    /// What came of each key of [`Asked::placed`].
    pub tried: BTreeMap<String, Result<Again, Untried>>,
    /// What a hand placed in it, in the order of its text. What is in a model that it places is of that
    /// one, and is not there.
    pub placed: Vec<PutByHand>,
    /// The text of these places. None when the script asks for none.
    pub by_hand: Option<PlacesText>,
    /// Where its parts stand, to put its pieces elsewhere without another run: see
    /// [`Placer`](kassets_core::by_hand::standing::Placer).
    pub stands: Arc<Stands>,
    pub took: Took,
}

/// How long a model took to make, and what its run held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Took {
    /// The scripts, without the shapes.
    pub script: Duration,
    /// The shapes, with the functions that `:warp` calls, and what the model holds of them.
    pub shapes: Duration,
    /// The bytes that it may have held while it ran, besides the meshes of its model: what its shapes took of
    /// their budget, and all that Luau may hold for it, as what it held is not told once it ended.
    pub held: u64,
}

/// Runs a script that may run, and waits for its model. It may ask for the others of the project, and
/// name its textures: nothing else is read. `files` is replaced by what it used, whatever happens.
///
/// The answer comes in the time of the limits, and two seconds at most: see
/// `docs/closed-scripts.md` for what becomes of a script that no stop reaches.
pub fn model(
    script: &Runnable,
    asked: &Asked,
    limits: &Limits,
    stop: &Stop,
    files: &mut Files,
) -> Result<Made, ScriptError> {
    model_of(script, asked, (limits, stop), files, None)
}

/// The same model, sooner: the shapes that the runs before made from the same numbers are not made again,
/// and those of this one are left for the next.
pub fn model_after(
    script: &Runnable,
    asked: &Asked,
    limits: &Limits,
    stop: &Stop,
    files: &mut Files,
    remembered: &Remembered,
) -> Result<Made, ScriptError> {
    let remembered = Some(remembered.clone());
    model_of(script, asked, (limits, stop), files, remembered)
}

fn model_of(
    script: &Runnable,
    asked: &Asked,
    (limits, stop): (&Limits, &Stop),
    files: &mut Files,
    remembered: Option<Remembered>,
) -> Result<Made, ScriptError> {
    let used = Used::default();
    let work = Work {
        on_grid: asked.on_grid,
        is_trying: !asked.placed.is_empty(),
        remembered,
        ..Work::new(script, limits, asked.detail, used.clone())
    };
    let asked = asked.clone();
    let made = watched(work, limits, stop, move |ran| ran.model(asked));
    *files = used.so_far();
    if files.scripts.is_empty() {
        // Not even started.
        files.scripts.push(script.path().to_owned());
    }
    made
}

/// The same for a script that gives back plain values.
pub fn run(script: &Runnable, limits: &Limits, stop: &Stop) -> Result<Value, ScriptError> {
    let work = Work::new(script, limits, Detail::Fine, Used::default());
    watched(work, limits, stop, |ran| ran.value())
}

/// Runs in a thread of its own what is done of a script, and looks at the time and at the stop.
fn watched<T: Send + 'static>(
    work: Work,
    limits: &Limits,
    stop: &Stop,
    take: impl FnOnce(Ran) -> Result<T, Said> + Send + 'static,
) -> Result<T, ScriptError> {
    let file = work.path.strip_prefix(work.folder.root());
    let file = file.unwrap_or(&work.path).to_owned();
    let error = |kind, what: &str| ScriptError {
        kind,
        file: file.clone(),
        line: None,
        what: what.to_owned(),
        placed: None,
    };
    if LEFT.load(Ordering::SeqCst) >= MOST_LEFT {
        let what = "it is not started: scripts that were stopped have not ended yet";
        return Err(error(ScriptErrorKind::NotRun, what));
    }
    let start = Instant::now();
    let (sender, receiver) = mpsc::channel();
    let is_over = Arc::clone(&work.is_over);
    let place = Arc::new(AtomicBool::new(false));
    let end = End(Arc::clone(&place));
    let thread = thread::Builder::new()
        .name("script".into())
        .stack_size(STACK);
    let thread = thread.spawn(move || {
        let _end = end;
        let value = work.run(&sender, take);
        let _ = sender.send(Sent::Done(value));
    });
    if let Err(refused) = thread {
        let what = format!("it is not started: {refused}");
        return Err(error(ScriptErrorKind::NotRun, &what));
    }

    let mut handle: Option<InterruptHandle> = None;
    // Why it has to stop, and since when.
    let mut over: Option<(ScriptErrorKind, &str, Instant)> = None;
    loop {
        match receiver.recv_timeout(STEP) {
            Ok(Sent::Ready(ready)) => {
                if over.is_some() {
                    ready.arm();
                }
                handle = Some(ready);
            }
            Ok(Sent::Done(value)) => {
                let Some((kind, what, _)) = over else {
                    return value;
                };
                // Where it was when it stopped.
                let at = value.err().unwrap_or_else(|| error(kind, what));
                let what = what.to_owned();
                return Err(ScriptError { kind, what, ..at });
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let what = "Kassets failed while it ran the script";
                return Err(error(ScriptErrorKind::NotRun, what));
            }
        }
        if let Some((kind, what, since)) = over {
            if since.elapsed() > GRACE {
                leave(&place);
                return Err(error(kind, what));
            }
        } else {
            let (kind, what) = if stop.is_asked() {
                (ScriptErrorKind::Stopped, "it was stopped")
            } else if start.elapsed() > limits.time {
                (ScriptErrorKind::TooLong, "it takes longer than allowed")
            } else {
                continue;
            };
            over = Some((kind, what, Instant::now()));
            is_over.store(true, Ordering::Relaxed);
            if let Some(handle) = &handle {
                handle.arm();
            }
        }
    }
}

/// What the thread of a script says.
enum Sent<T> {
    /// The script can be stopped through this.
    Ready(InterruptHandle),
    Done(Result<T, ScriptError>),
}

/// Does `work` in a thread of its own, for `time` at most. Past it, the thread is left to itself as a
/// script that does not stop is, and it keeps scripts from starting with them until it ends.
pub(crate) fn bounded<T: Send + 'static>(
    time: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, &'static str> {
    let failed = "Kassets failed while it read the file";
    let (sender, receiver) = mpsc::channel();
    let place = Arc::new(AtomicBool::new(false));
    let end = End(Arc::clone(&place));
    let thread = thread::Builder::new().name("bounded".into());
    let thread = thread.spawn(move || {
        let _end = end;
        let _ = sender.send(work());
    });
    thread.map_err(|_| failed)?;
    match receiver.recv_timeout(time) {
        Ok(done) => Ok(done),
        Err(RecvTimeoutError::Timeout) => {
            leave(&place);
            Err("it takes longer than the time left to the run")
        }
        Err(RecvTimeoutError::Disconnected) => Err(failed),
    }
}

/// Taken by the thread as it ends, or by whoever leaves it: the second to come knows of the other.
fn leave(place: &AtomicBool) {
    LEFT.fetch_add(1, Ordering::SeqCst);
    if place.swap(true, Ordering::SeqCst) {
        LEFT.fetch_sub(1, Ordering::SeqCst);
    }
}

struct End(Arc<AtomicBool>);

impl Drop for End {
    fn drop(&mut self) {
        if self.0.swap(true, Ordering::SeqCst) {
            LEFT.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// What the thread of a script does.
struct Work {
    folder: Folder,
    typed: Typed,
    path: PathBuf,
    memory: usize,
    shapes: Budget,
    shown: u64,
    time: Duration,
    detail: Detail,
    on_grid: bool,
    /// Whether something is tried on an occurrence.
    is_trying: bool,
    remembered: Option<Remembered>,
    used: Used,
    is_over: Arc<AtomicBool>,
}

/// A script that ended, before what it gave is taken.
struct Ran<'a> {
    value: mlua::Value,
    bench: &'a Bench,
    /// The bytes that the shapes had at the start.
    shapes: u64,
    folder: &'a Folder,
    scripts: &'a Rc<Scripts>,
    memory: usize,
    start: Instant,
}

impl Work {
    fn new(script: &Runnable, limits: &Limits, detail: Detail, used: Used) -> Self {
        Self {
            folder: script.folder().clone(),
            typed: script.typed().clone(),
            path: script.path().to_owned(),
            memory: limits.memory,
            shapes: limits.shapes.clone(),
            shown: limits.shown,
            time: limits.time,
            detail,
            on_grid: false,
            is_trying: false,
            remembered: None,
            used,
            is_over: Arc::default(),
        }
    }

    /// The memory of the script is given back when this ends.
    fn run<T>(
        self,
        sender: &Sender<Sent<T>>,
        take: impl FnOnce(Ran) -> Result<T, Said>,
    ) -> Result<T, ScriptError> {
        let start = Instant::now();
        let not_run = |error: mlua::Error| ScriptError {
            kind: ScriptErrorKind::NotRun,
            file: self.path.clone(),
            line: None,
            what: format!("Luau does not start: {error}"),
            placed: None,
        };
        let (lua, given) = given::machine(SEED).map_err(not_run)?;
        let shapes = self.shapes.bytes;
        let mut bench = Bench::new(self.shapes, self.shown, self.detail, self.is_over);
        bench.until.set(start.checked_add(self.time));
        bench.on_grid.set(self.on_grid);
        bench.trying = self.is_trying.then(Trying::default);
        bench.remembered = self.remembered;
        let bench = Rc::new(bench);
        // The functions that it keeps go before the machine, whatever way this ends.
        let _emptied = Emptied(Rc::clone(&bench));
        let scripts = Scripts::new(
            &lua,
            (self.folder.clone(), self.typed),
            given,
            Rc::clone(&bench),
            self.used,
        );
        let scripts = scripts.map_err(not_run)?;
        // It is seen once, and a script can catch the error it gives: so it asks for the next one.
        let again = Rc::new(OnceCell::<InterruptHandle>::new());
        let own = Rc::clone(&again);
        let handle = lua.set_interrupt_oneshot(move |lua| {
            if let Some(handle) = own.get() {
                handle.arm();
            }
            Err(Said::stopped(lua).into())
        });
        let _ = again.set(handle.clone());
        let _ = sender.send(Sent::Ready(handle));
        lua.set_memory_limit(self.memory).map_err(not_run)?;

        let value = scripts.run(&lua, &self.path);
        let value = value.map_err(|error| Said::of(&error)).and_then(|value| {
            take(Ran {
                value,
                bench: &bench,
                folder: &self.folder,
                scripts: &scripts,
                memory: self.memory,
                shapes,
                start,
            })
        });
        value.map_err(|said| ScriptError {
            placed: bench.trying.as_ref().and_then(Trying::now),
            ..scripts.named(said, &self.path)
        })
    }
}

/// The image of each sign, with the margin that one picture lays around it, fits in it.
fn fits_one_picture(signs: &layout::Signs) -> Result<(), String> {
    let margin = layout::MARGIN as u32;
    let most = layout::LONGEST - 2 * margin;
    for signed in signs.values() {
        let [width, height] = signed.pixels;
        if width.max(height) > most {
            let name = signed.image.file_name().unwrap_or_default();
            return Err(format!(
                "the image {} has {} x {} pixels: {} on a side at most in one \
                 picture, which lays {margin} texels around it",
                quoted(&name.to_string_lossy()),
                grouped(width.into()),
                grouped(height.into()),
                grouped(most.into())
            ));
        }
    }
    Ok(())
}

impl Ran<'_> {
    fn value(self) -> Result<Value, Said> {
        Taking::new(self.memory, &self.bench.is_over).take(&self.value)
    }

    fn model(self, asked: Asked) -> Result<Made, Said> {
        let Some(things::Model(making)) = things::held(&self.value) else {
            let is = words::kind_of(&self.value);
            return Err(Said::failed(format!(
                "the script gives back {is}, and no model: it ends with return ka.model({{ … }})"
            )));
        };
        let settings: Vec<&Setting> = making.settings.iter().map(|it| &**it).collect();
        let (mut given, unmet) = settings::met(&settings, &asked.kept);
        let over = settings::asked(&settings, asked.settings, asked.typed);
        given.extend(over.map_err(|why| Said {
            kind: ScriptErrorKind::Refused,
            ..Said::failed(why)
        })?);
        let variant = asked.placed_with.as_deref();
        let variant = variant.map(|file| self.scripts.variant(self.bench, &making, file));
        let (part, values) =
            library::part_of_model(self.bench, &making, given, None, variant.transpose()?, None)?;
        let by_hand = making.by_hand.as_ref();
        let placed = by_hand.map(ByHand::put).unwrap_or_default();
        let pieces = by_hand.map(ByHand::pieces).unwrap_or_default();
        let by_hand = by_hand.map(|it| it.text().clone());
        // Those of an occurrence that is made again are in the time of what follows.
        let shapes = self.bench.shaping.get();
        let assembling = Instant::now();
        let is_trying = !asked.placed.is_empty();
        let mut tries =
            is_trying.then(|| Tries::new(self.scripts.shelf(), asked.placed, &part.content));
        let (
            model,
            leads,
            noted,
            parts,
            numbers,
            signs,
            looks,
            matters,
            fixings,
            mesh_numbers,
            inside,
        ) = assemble::model(&part, self.bench, asked.breaks, tries.as_mut())?;
        if making.picture.is_some() {
            let refused = |what: String| Said {
                at: making.home.at,
                ..Said::failed(what)
            };
            fits_one_picture(&signs).map_err(refused)?;
        }
        let left = self.bench.left().map_or(0, |left| left.bytes);
        let took = Took {
            script: (assembling - self.start).saturating_sub(shapes),
            shapes: shapes + assembling.elapsed(),
            held: self.shapes.saturating_sub(left) + self.memory as u64,
        };
        let settings = making.settings.iter().zip(values.iter());
        let settings = settings.map(|(setting, valued)| Chosen {
            setting: Setting::clone(setting),
            value: valued.value.clone(),
            is_read: valued.is_read.get(),
        });
        let ran = self.scripts.ran();
        let mut made_of = sources::made_of(&noted, &ran, self.bench)?;
        let line_of = |at: Option<(usize, u32)>| -> Option<(Arc<Path>, u32)> {
            let (script, line) = at?;
            Some((Arc::from(ran.get(script)?.path.as_path()), line))
        };
        for (matter, at) in matters {
            made_of.matters.push(matter);
            made_of.matter_lines.push(line_of(at));
        }
        for fixed in fixings {
            let assemble::Fixed {
                point,
                ends,
                at,
                by_hand,
            } = fixed;
            let Some(ends) = ends else {
                made_of.emptied.push(point);
                continue;
            };
            let line = line_of(at);
            made_of.fixings.push(Fixing {
                point,
                ends,
                line,
                by_hand,
            });
        }
        for look in looks {
            made_of.materials.push(look.id);
            made_of.material_files.push(look.of_file);
            made_of.material_lines.push(line_of(look.at));
        }
        let tried = match tries {
            Some(tries) => tries.end(&model, &noted, &made_of, self.bench)?,
            None => BTreeMap::new(),
        };
        let root = self.folder.root();
        let unlike = making
            .kind
            .and_then(|kind| made_of.unlike(kind, &model, root));
        let mut reading = Reading::made(model, self.folder);
        reading.findings.extend(self.scripts.left(&noted));
        let paths: Vec<PathBuf> = ran.iter().map(|ran| ran.path.clone()).collect();
        let found = |kind, said: Said| {
            let ScriptError {
                file, line, what, ..
            } = said.named(&paths, root);
            let place = match line {
                Some(line) => format!("{}:{line}", file.display()),
                None => file.display().to_string(),
            };
            Finding::new(kind, place, what)
        };
        for (kind, said) in self.bench.warnings() {
            reading.findings.push(found(kind, said));
        }
        if let Some((what, part)) = unlike {
            // On the line of ka.model.
            let said = Said {
                at: making.home.at,
                ..Said::failed(what)
            };
            let finding = found(FindingKind::WrongKind, said);
            reading.findings.push(finding.about(Some(part), None));
        }
        let ropes = made_of.ropes.iter().map(Option::is_some).collect();
        Ok(Made {
            reading,
            settings: settings.collect(),
            unmet,
            lines: Lines::new(ran, leads),
            made_of,
            kind: making.kind,
            id: making.id.as_deref().map(str::to_owned),
            standalone: making.standalone,
            picture: making.picture,
            sharing: making.sharing.clone(),
            numbers,
            mesh_numbers,
            inside,
            motions: making.motions.clone(),
            clips: making.clips,
            signs,
            tried,
            placed,
            by_hand,
            stands: Arc::new(Stands {
                parts,
                pieces,
                ropes,
            }),
            took,
        })
    }
}
