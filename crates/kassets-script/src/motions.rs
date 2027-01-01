//! Notes the places of the parts along a movement: the script is run at several values of its
//! setting, and what changes from one to the other may only be places. How, and why so, is in
//! `docs/movements.md`.

use std::borrow::{Borrow, Cow};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::f64::consts::{E, FRAC_1_SQRT_2};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use kassets_core::Model;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Dressed, Mesh, Surface};
use kassets_core::motions::{Motion, Noted, ONE_PLACE, Place, Track};
use kassets_core::solids::grouped;
use kassets_core::threads::{Core, on_cores, spare_up_to};
use kassets_core::times;

use crate::settings::Given;
use crate::words::plain;
use crate::{Asked, Files, Made, ScriptError, ScriptErrorKind, Stop};

/// How far, in metres, a corner of a part may be from where the script puts it, between two moments
/// that are noted: as far as a round shape is from its true curve in the light detail.
pub const TOLERANCE: f32 = 0.001;

/// The most moments that are noted.
pub const MOST_MOMENTS: usize = 1000;

/// The places of parts that the runs of one movement may keep, those that are not where the model at
/// rest has them: 256 MiB.
pub const MOST_PLACES: usize = 4 << 20;

/// How long all the runs of one movement may take.
pub const LONGEST: Duration = Duration::from_secs(60);

/// What the runs of the movements that go at once may hold together, as [`held`] counts it: 4 GiB.
const MOST_HELD: u64 = 4 << 30;

/// The runs that go at once before one of them said what it holds: the model at rest may be lighter.
const FIRST_AT_ONCE: usize = 4;

/// The moments at first, evenly apart, after the start.
const FIRST: usize = 4;

/// Where the way between two moments is looked at, as shares of it: 1/e, a half and 1/√2. A part that
/// makes whole turns between two moments is at the same place at both: it is seen at one of these
/// unless it makes thousands of turns there (`docs/movements.md`).
const LOOKS: [f64; 3] = [1.0 / E, 0.5, FRAC_1_SQRT_2];

/// Moments closer than this share of the movement are one: what moves between them jumps.
const CLOSEST: f64 = 1e-5;

/// The cosine of a little less than a quarter turn, which is half of what a part may turn between two
/// moments: less than half a turn, by two degrees.
const LEAST_COSINE: f32 = 0.017_452_406;

/// From how many moments a movement is long: a fifth of the most there may be. A crank of 30 cm takes
/// half of it in a turn, and a part that turns two metres from its origin takes it all.
const MANY_MOMENTS: usize = 200;

/// How many times fewer moments there have to be without the circle of a pivot for it to be what makes
/// a movement long. The way the moments are cut takes up to twice what is needed by itself.
const TIMES_FEWER: usize = 4;

/// How many of the sets of files that runs read are compared with the one of a new run.
const LOOKED: usize = 4;

/// The sine of half the least turn that tells its axis: a degree or so.
const LEAST_SINE: f64 = 0.01;

/// Why a movement is not noted.
#[derive(Clone, Debug, PartialEq)]
pub enum Unnoted {
    /// The script gives no model at a value of the setting.
    Run {
        /// `open = 45`.
        with: String,
        error: ScriptError,
    },
    /// The movement is not one: a fault of the model, in a sentence.
    Refused(String),
    /// Its runs take longer than [`LONGEST`]: a sentence, that another machine may not say.
    TooLong(String),
    /// Someone asked for it.
    Stopped,
}

impl fmt::Display for Unnoted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run { with, error } => write!(f, "{error}, with {with}"),
            Self::Refused(what) | Self::TooLong(what) => f.write_str(what),
            Self::Stopped => f.write_str("it was stopped"),
        }
    }
}

impl std::error::Error for Unnoted {}

/// What the runs of the movements of one model gave, by the values of their settings: a value that was
/// run for one movement is not run again for another. One is for one model at rest, as it is asked.
pub struct Runs {
    /// How many go at once at most.
    threads: usize,
    /// What those that go at once may hold together, in bytes.
    held: u64,
    /// The most that one run held, of those that said it, the model at rest included.
    heaviest: u64,
    /// Whether a run said what it holds.
    is_weighed: bool,
    /// By setting, then by the bits of its value: what the noting reads of a run, and not its model, of
    /// which a thousand would not fit.
    seen: HashMap<String, HashMap<u64, Ran>>,
    /// The files that the runs of `seen` read, each set once: the runs of a movement almost always read the
    /// same, and share it.
    files: Vec<Arc<Files>>,
    /// The places of parts that `seen` holds, and the files of `files`, counted as places of their weight.
    places: usize,
}

impl Runs {
    /// `threads` at once at most, one at least.
    pub fn new(threads: usize) -> Self {
        Self::shared(threads, 1)
    }

    /// The same for one of `among` models that are made at once: each has its share of what they may hold.
    pub fn shared(threads: usize, among: usize) -> Self {
        Self {
            threads: threads.max(1),
            held: MOST_HELD / among.max(1) as u64,
            heaviest: 0,
            is_weighed: false,
            seen: HashMap::new(),
            files: Vec::new(),
            places: 0,
        }
    }

    /// The set of files known already that is the same as `files`, or `files`, counted: runs share it.
    fn share(&mut self, files: Arc<Files>) -> Arc<Files> {
        // The last ones first: a movement gives one set after the other. Past a few, one more set is held
        // rather than so many compared for each run.
        let mut known = self.files.iter().rev().take(LOOKED);
        if let Some(known) = known.find(|it| ***it == *files) {
            return known.clone();
        }
        self.places += files.weight().div_ceil(size_of::<(usize, Mat4)>());
        self.files.push(files.clone());
        files
    }

    /// How many go at once now: as many as what they may hold allows at the weight of the heaviest, and fewer
    /// before a run said what it holds. What is noted is the same with any number.
    fn at_once(&self) -> usize {
        let most = match self.is_weighed {
            true => self.threads,
            false => self.threads.min(FIRST_AT_ONCE),
        };
        let fit = self.held / self.heaviest.max(1);
        most.min(usize::try_from(fit).unwrap_or(usize::MAX)).max(1)
    }
}

/// What a run gave, as the noting reads it.
type Probe = Result<Seen, Fault>;

/// What a run gave, with the files that it read: a movement that takes what it gave was made from them too.
type Ran = (Probe, Arc<Files>);

/// A run that gives a model whose parts may have other places.
struct Seen {
    /// What it took, as [`Made::took`] says it.
    took: Duration,
    /// The points that only hold and that it has not.
    gone: Vec<usize>,
    /// The parts that are not where the model at rest has them, and where they are, relative to the
    /// part that holds them, in their order.
    moved: Vec<(usize, Mat4)>,
    /// Whether it puts each piece that a hand put somewhere elsewhere than at rest.
    placed: Vec<bool>,
}

/// Why a run gives no moment, without the movement, which its sentence names.
enum Fault {
    Run(ScriptError),
    /// The path of the rope that it pulls.
    Rope(String),
    /// What it does, in a few words.
    Refused(String),
}

/// Notes the places of the parts along a movement of `rest`, the model as `asked`: `run` gives the
/// model with other settings, on as many threads at once as `runs` says. The other settings stay as
/// they are asked.
///
/// The moments are those that runs one after the other would find, and so are the error, the value
/// where it is and a limit that is reached, whatever the threads: the runs go in waves, as many as there
/// are cores to spare and as what they hold allows, and what a wave gave is judged in that order before
/// the next one is asked for. A run after one of its wave that gives no moment is not begun; one that
/// the order would not have reached, past a limit, is thrown away unseen: a wave less one at worst, with
/// the runs on the way of a latch that goes, which the wave before may not have known.
pub fn note(
    motion: &Motion,
    rest: &Made,
    asked: &Asked,
    stop: &Stop,
    runs: &mut Runs,
    run: impl Fn(&Asked) -> Result<Made, ScriptError> + Sync,
) -> Result<Noted, Unnoted> {
    let run = |asked: &Asked| run(asked).map(|made| (made, Files::default()));
    let (noted, _, _) = note_reading(motion, rest, asked, stop, runs, run)?;
    Ok(noted)
}

/// The same, where `run` gives the files that it read too, with the files of the runs that the movement took,
/// those that another movement ran included, and no other, and their work added up: what it would read, and
/// cost, alone.
pub fn note_reading(
    motion: &Motion,
    rest: &Made,
    asked: &Asked,
    stop: &Stop,
    runs: &mut Runs,
    run: impl Fn(&Asked) -> Result<(Made, Files), ScriptError> + Sync,
) -> Result<(Noted, Files, Duration), Unnoted> {
    let mut asked = asked.clone();
    // What is typed comes over all the rest.
    asked.typed.remove(&motion.setting);
    let model = &rest.reading.model;
    let corners = corners(model);
    let placed = placed(rest);
    runs.heaviest = runs.heaviest.max(held(rest));
    // A movement and its way back run the same values: those of the one that goes up the setting.
    let (low, high) = (motion.from.min(motion.to), motion.from.max(motion.to));
    let up = Motion {
        from: low,
        to: high,
        ..motion.clone()
    };
    // From the start of the movement, which is the top of the setting for one that goes down: the tasks
    // are taken from the end.
    let firsts = (0..=FIRST).map(|at| at as f64 / FIRST as f64);
    let firsts: Vec<f64> = match motion.from < motion.to {
        true => firsts.rev().collect(),
        false => firsts.collect(),
    };
    let mut noting = Noting {
        motion,
        up: &up,
        rest,
        stop,
        seen: runs.seen.remove(&motion.setting).unwrap_or_default(),
        read: Files::default(),
        merged: Vec::new(),
        spent: Duration::ZERO,
        corners: &corners,
        worst: None,
        gone: BTreeSet::new(),
        kept: 0,
        placed: placed.clone(),
        moments: Vec::new(),
        tasks: firsts.into_iter().map(Task::First).collect(),
    };
    let (mut count, mut work) = (0, Duration::ZERO);
    let noted = loop {
        match noting.go() {
            Ok(true) => break noting.noted(&noting.moments),
            Ok(false) => {}
            Err(error) => break Err(error),
        }
        // The wave is as large as the cores it has.
        let cores = spare_up_to(runs.at_once() - 1);
        let wave = noting.ahead(1 + cores.len());
        let runs_of = |value: f64| {
            let began = Instant::now();
            let gave = times::run_of_motion(|| {
                if stop.is_asked() {
                    return None;
                }
                let mut asked = asked.clone();
                asked
                    .settings
                    .insert(motion.setting.clone(), Given::Number(value));
                match run(&asked) {
                    Err(error) if error.kind == ScriptErrorKind::Stopped => None,
                    Err(error) => Some((Err(Fault::Run(error)), None, Arc::default())),
                    // Let go of at once: the others of the wave may be as large.
                    Ok((made, files)) => {
                        let probe = probe(rest, &placed, &made);
                        Some((probe, Some(held(&made)), Arc::new(files)))
                    }
                }
            });
            (gave, began.elapsed())
        };
        let is_fault = |(gave, _): &(Option<(Probe, _, _)>, _)| {
            gave.as_ref().is_some_and(|(probe, _, _)| probe.is_err())
        };
        let done = until_fault(wave, cores, runs_of, is_fault);
        count += done.len();
        work += done.iter().map(|(_, (_, took))| *took).sum::<Duration>();
        let mut is_stopped = false;
        for (value, (gave, _)) in done {
            // What was stopped gives nothing to keep: the stop is for all the runs of the movement.
            let Some((probe, held, files)) = gave else {
                is_stopped = true;
                continue;
            };
            // A run that gave no model did not say what one holds.
            if let Some(held) = held {
                runs.heaviest = runs.heaviest.max(held);
                runs.is_weighed = true;
            }
            runs.places += probe.as_ref().map_or(0, |seen| seen.moved.len());
            let files = runs.share(files);
            noting.seen.insert(value.to_bits(), (probe, files));
        }
        if is_stopped {
            break Err(Unnoted::Stopped);
        }
    };
    // A run that was not started, or took too long, says what happened to it, not what the value gives: another
    // movement runs it again.
    noting.seen.retain(|_, (probe, _)| match probe {
        Err(Fault::Run(error)) => !matches!(
            error.kind,
            ScriptErrorKind::NotRun | ScriptErrorKind::TooLong
        ),
        _ => true,
    });
    runs.seen.insert(motion.setting.clone(), noting.seen);
    times::ran(count, work);
    // Each movement may keep as much, but not all of them together.
    if runs.places > MOST_PLACES {
        runs.seen.clear();
        runs.files.clear();
        runs.places = 0;
    }
    Ok((noted?, noting.read, noting.spent))
}

/// Does each of `wave` on this thread and on `cores`, and gives what each gave, in their order. The first that
/// `is_fault` says gives no moment ends what the movement reads of the wave: none after it in that order is begun.
fn until_fault<T: Send>(
    wave: Vec<f64>,
    cores: Vec<Core>,
    run: impl Fn(f64) -> T + Sync,
    is_fault: impl Fn(&T) -> bool + Sync,
) -> Vec<(f64, T)> {
    let fault = AtomicUsize::new(usize::MAX);
    let wave: Vec<(usize, f64)> = wave.into_iter().enumerate().collect();
    let done = on_cores(wave, cores, |(at, value)| {
        if at > fault.load(Ordering::Relaxed) {
            return None;
        }
        let gave = run(value);
        if is_fault(&gave) {
            fault.fetch_min(at, Ordering::Relaxed);
        }
        Some((value, gave))
    });
    done.into_iter().flatten().collect()
}

/// What a run holds until it is judged, as far as it is bounded: the meshes of its model, what its shapes took of
/// their budget, and all that Luau may hold for it.
fn held(made: &Made) -> u64 {
    let surfaces = made
        .reading
        .model
        .meshes
        .iter()
        .flat_map(|mesh| &mesh.surfaces);
    let bytes = surfaces.map(|it| {
        let sets: usize = it
            .uv_sets
            .iter()
            .map(|set| size_of_val(set.as_slice()))
            .sum();
        size_of_val(it.positions.as_slice())
            + size_of_val(it.normals.as_slice())
            + size_of_val(it.tangents.as_slice())
            + size_of_val(it.colours.as_slice())
            + size_of_val(it.triangles.as_slice())
            + sets
    });
    bytes.sum::<usize>() as u64 + made.took.held
}

/// What the noting reads of a run, given the model at rest and the pieces that a hand put somewhere in it.
fn probe(rest: &Made, placed: &[Placed], made: &Made) -> Probe {
    let took = made.took.script + made.took.shapes;
    let alike = alike(rest, made);
    if let Some(path) = pulled_rope(rest, made, &alike) {
        return Err(Fault::Rope(path));
    }
    if let Some(what) = differs(rest, made, &alike) {
        return Err(Fault::Refused(what));
    }
    let (rest_model, model) = (&rest.reading.model, &made.reading.model);
    let [were, are] = &alike;
    let is_there = |part: &usize| were.binary_search_by_key(part, |(it, _)| *it).is_ok();
    let gone = (0..rest_model.parts.len()).filter(|part| !is_there(part));
    let mut moved = Vec::new();
    for ((part, path), (now, _)) in were.iter().zip(are) {
        let (part, now) = (*part, &model.parts[*now]);
        if now.local != rest_model.parts[part].local {
            if Place::of(&now.local).is_none() {
                let what = format!("gives {path} a place that no move, turn and size give");
                return Err(Fault::Refused(what));
            }
            moved.push((part, now.local));
        }
    }
    let placed = placed.iter().map(|piece| {
        // Once a latch has gone, the piece has another rank in the run.
        let at = were.binary_search_by_key(&piece.part, |(it, _)| *it);
        let now = at.ok().and_then(|at| given(made, are[at].0));
        now.is_some_and(|now| !now.abs_diff_eq(piece.given, ONE_PLACE))
    });
    Ok(Seen {
        took,
        gone: gone.collect(),
        moved,
        placed: placed.collect(),
    })
}

/// The pieces that a hand put somewhere, and where the script puts them. One that is only turned goes on with it.
fn placed(rest: &Made) -> Vec<Placed> {
    let there = rest.placed.iter();
    let there = there.filter(|it| it.is_fixed && it.given.is_some());
    let there: HashSet<&str> = there.map(|it| it.key.as_str()).collect();
    if there.is_empty() {
        return Vec::new();
    }
    let parts = 0..rest.stands.parts.len();
    let placed = parts.filter_map(|part| {
        let given = given(rest, part)?;
        let is_there = there.contains(rest.reading.model.part_path(part).as_str());
        is_there.then_some(Placed {
            part,
            given,
            is_moved: false,
        })
    });
    placed.collect()
}

/// Where the script puts a piece, whatever a hand did with it, and however it is turned there: a hand that gives
/// a place gives no more. None for a part that is none.
fn given(made: &Made, part: usize) -> Option<Vec3> {
    let given = made.stands.parts.get(part)?.given.as_deref()?;
    Some(given.before.place.matrix().w_axis.truncate())
}

/// What shows where each part is, in its own space.
fn corners(model: &Model) -> Vec<Vec<Vec3>> {
    let corners = model.parts.iter().map(|part| match part.mesh {
        Some(mesh) => corners_of(&model.meshes[mesh]),
        None => vec![Vec3::ZERO],
    });
    corners.collect()
}

/// The corners of the box around a mesh, in its own space. Its pivot when it shows nothing.
fn corners_of(mesh: &Mesh) -> Vec<Vec3> {
    let Some(bounds) = mesh.bounds() else {
        return vec![Vec3::ZERO];
    };
    let (min, max) = (bounds.min, bounds.max);
    let pick = |bit: usize, axis: usize| if bit == 0 { min[axis] } else { max[axis] };
    let corner = |at: usize| Vec3::new(pick(at & 1, 0), pick((at >> 1) & 1, 1), pick(at >> 2, 2));
    (0..8).map(corner).collect()
}

/// A value of the setting on the way, to three decimals, or to a thousandth of a movement shorter than 1:
/// nobody typed its digits. The ends are as they were typed.
fn short(motion: &Motion, value: f64) -> String {
    if value == motion.from || value == motion.to {
        return plain(value);
    }
    let length = (motion.to - motion.from).abs();
    let decimals = 3 + (-length.log10()).ceil().max(0.0) as usize;
    let rounded = format!("{value:.decimals$}").parse().unwrap_or(value);
    // No minus before a zero.
    plain(rounded + 0.0)
}

/// The runs of a movement judged in the order of one after the other, from what they gave: it waits where
/// a run is not known yet.
struct Noting<'a> {
    motion: &'a Motion,
    /// The same movement, going up its setting, whose values are run.
    up: &'a Motion,
    rest: &'a Made,
    stop: &'a Stop,
    /// What the runs gave, by the bits of the value.
    seen: HashMap<u64, Ran>,
    /// What the runs that it took read.
    read: Files,
    /// The sets of files that are in `read` already: each is merged once.
    merged: Vec<Arc<Files>>,
    /// The time of the runs it read, without what they wait for: the models that are looked at go first.
    /// Added up as they are read, whatever thread ran them and when: it is what the movement costs, the
    /// same with more cores.
    spent: Duration,
    /// What shows where each part is, in its own space.
    corners: &'a [Vec<Vec3>],
    /// The part that last left its way, and the value of the setting there.
    worst: Option<(usize, f64)>,
    /// The points that only hold and that a run has not: nothing is noted of them.
    gone: BTreeSet<usize>,
    /// The places that the runs gave, of parts that are not where they are at rest.
    kept: usize,
    placed: Vec<Placed>,
    /// The moments that are noted, in their order.
    moments: Vec<Moment>,
    /// What is left to do, the next last.
    tasks: Vec<Task>,
}

/// What is left to do of a movement.
#[derive(Clone)]
enum Task {
    /// One of the moments at first, at this share of the way up the setting.
    First(f64),
    /// What is between the last moment that is noted and `next`, then `next`, with the looks between them
    /// that are known.
    Between { next: Moment, looks: Vec<Moment> },
}

/// A piece that a hand put somewhere.
#[derive(Clone)]
struct Placed {
    part: usize,
    /// Where the script puts it, in the model at rest.
    given: Vec3,
    /// Whether the script puts it elsewhere at another value of the setting.
    is_moved: bool,
}

/// The model at one value of the setting.
#[derive(Clone)]
struct Moment {
    /// Of the movement, from 0 to 1.
    share: f64,
    /// Of the way up the setting, from 0 to 1: the share of a movement that goes up.
    along: f64,
    value: f64,
    /// The parts that are not where the model at rest has them, and where they are, relative to the
    /// part that holds them.
    moved: Vec<(usize, Mat4)>,
}

impl Noting<'_> {
    /// `open = 45`.
    fn with(&self, value: f64) -> String {
        format!("{} = {}", self.motion.setting, short(self.motion, value))
    }

    fn refused(&self, what: &str, value: f64) -> Unnoted {
        let (name, with) = (&self.motion.name, self.with(value));
        Unnoted::Refused(format!("the movement {name} {what} at {with}"))
    }

    fn is_up(&self) -> bool {
        self.motion.from < self.motion.to
    }

    /// Goes on in the order of the runs one after the other, as long as what they gave is known: false
    /// when it waits for one.
    fn go(&mut self) -> Result<bool, Unnoted> {
        while let Some(task) = self.tasks.pop() {
            let goes_on = match task {
                Task::First(along) => match self.moment(along)? {
                    None => {
                        self.tasks.push(Task::First(along));
                        false
                    }
                    Some(moment) if self.moments.is_empty() => {
                        self.moments.push(moment);
                        true
                    }
                    Some(next) => self.between(next, Vec::new())?,
                },
                Task::Between { next, looks } => self.between(next, looks)?,
            };
            if !goes_on {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The moment at `along` of the way up the setting. None when it was not run yet.
    fn moment(&mut self, along: f64) -> Result<Option<Moment>, Unnoted> {
        if self.stop.is_asked() {
            return Err(Unnoted::Stopped);
        }
        if self.spent > LONGEST {
            let (name, seconds) = (&self.motion.name, LONGEST.as_secs());
            return Err(Unnoted::TooLong(format!(
                "the movement {name} is not noted in {seconds} s: the script takes too long to be run at so many values of {}",
                self.motion.setting
            )));
        }
        let value = self.up.value_at(along);
        let Some((probe, files)) = self.seen.get(&value.to_bits()) else {
            return Ok(None);
        };
        if !self.merged.iter().any(|it| Arc::ptr_eq(it, files)) {
            self.read.also(files);
            self.merged.push(files.clone());
        }
        let seen = match probe {
            Ok(seen) => seen,
            Err(Fault::Run(error)) => {
                let (with, error) = (self.with(value), error.clone());
                return Err(Unnoted::Run { with, error });
            }
            Err(Fault::Rope(path)) => {
                let (name, with) = (&self.motion.name, self.with(value));
                return Err(Unnoted::Refused(format!(
                    "the movement {name} pulls the rope {path} at {with}: a movement that changes a rope is not noted yet. Hold the rope to parts that it does not move"
                )));
            }
            Err(Fault::Refused(what)) => return Err(self.refused(what, value)),
        };
        let moment = self.moment_of(along, value, seen);
        self.spent += seen.took;
        self.gone.extend(seen.gone.iter().copied());
        for (piece, is_moved) in self.placed.iter_mut().zip(&seen.placed) {
            piece.is_moved |= *is_moved;
        }
        self.kept += seen.moved.len();
        if self.kept > MOST_PLACES {
            let what = format!(
                "moves too many parts to be noted: more than {} places",
                grouped(MOST_PLACES as u64)
            );
            return Err(self.refused(&what, value));
        }
        Ok(Some(moment))
    }

    fn moment_of(&self, along: f64, value: f64, seen: &Seen) -> Moment {
        let share = match self.is_up() {
            true => along,
            false => 1.0 - along,
        };
        Moment {
            share,
            along,
            value,
            moved: seen.moved.clone(),
        }
    }

    /// Where the way between two moments is looked at, along the way up the setting whichever way the
    /// movement goes, so that its way back runs nothing again, and in the order of the movement.
    fn looks(&self, one: &Moment, other: &Moment) -> [f64; 3] {
        let (low, high) = match one.along < other.along {
            true => (one.along, other.along),
            false => (other.along, one.along),
        };
        let mut looks = LOOKS.map(|share| low + (high - low) * share);
        if !self.is_up() {
            looks.reverse();
        }
        looks
    }

    /// Notes what is between the last moment that is noted and `next`, then `next`, with the `looks`
    /// between them that are known: false when it waits for a run.
    fn between(&mut self, mut next: Moment, mut looks: Vec<Moment>) -> Result<bool, Unnoted> {
        let last = self.moments.last().map_or(0.0, |it| it.share);
        if self.moments.len() >= MOST_MOMENTS || next.share - last < CLOSEST {
            let (part, value) = self.worst.unwrap_or((0, next.value));
            let path = self.rest.reading.model.part_path(part);
            let what = if self.moments.len() >= MOST_MOMENTS {
                format!(
                    "moves {path} too fast to be noted: more than {} moments",
                    grouped(MOST_MOMENTS as u64)
                )
            } else {
                format!("makes {path} jump")
            };
            return Err(self.refused(&what, value));
        }
        let start = self
            .moments
            .last()
            .ok_or_else(|| Unnoted::Refused("no start".into()))?;
        let all = self.looks(start, &next);
        while let Some(along) = all.get(looks.len()) {
            match self.moment(*along)? {
                Some(look) => looks.push(look),
                None => {
                    self.tasks.push(Task::Between { next, looks });
                    return Ok(false);
                }
            }
        }
        // A point that goes may have moved before: it does not jump back.
        let all = self.moments.last_mut().into_iter().chain([&mut next]);
        for moment in all.chain(&mut looks) {
            moment.moved.retain(|(part, _)| !self.gone.contains(part));
        }
        let start = self
            .moments
            .last()
            .ok_or_else(|| Unnoted::Refused("no start".into()))?;
        let model = &self.rest.reading.model;
        match fits(model, self.corners, &BTreeMap::new(), start, &next, &looks) {
            None => self.moments.push(next),
            Some(worst) => {
                self.worst = Some(worst);
                // The ways between them in their order: the last one is done first.
                self.tasks.push(Task::Between {
                    next,
                    looks: Vec::new(),
                });
                for look in looks.into_iter().rev() {
                    self.tasks.push(Task::Between {
                        next: look,
                        looks: Vec::new(),
                    });
                }
            }
        }
        Ok(true)
    }

    /// The values to run now: the one that it waits for, then those that it would ask for after it as far
    /// as what is known tells, `most` at most. Nothing of it changes, and what it reads is not copied.
    fn ahead(&self, most: usize) -> Vec<f64> {
        if most == 1 {
            return self.waited().into_iter().collect();
        }
        let mut wanted = Vec::new();
        // The tasks are read from the end; the ways that it cuts are its own, the next last.
        let (mut stacked, mut cut) = (self.tasks.iter().rev(), Vec::new());
        let mut last = self.moments.last().map(Cow::Borrowed);
        let mut gone = self.gone.clone();
        while wanted.len() < most {
            let (mut next, mut looks): (Cow<Moment>, Vec<Cow<Moment>>) = match cut.pop() {
                Some(next) => (Cow::Owned(next), Vec::new()),
                None => match stacked.next() {
                    None => break,
                    Some(Task::Between { next, looks }) => (
                        Cow::Borrowed(next),
                        looks.iter().map(Cow::Borrowed).collect(),
                    ),
                    Some(Task::First(along)) => match self.peek(*along, &mut wanted, &mut gone) {
                        // Past an error, nothing is run.
                        Err(()) => break,
                        Ok(None) => {
                            last = None;
                            continue;
                        }
                        Ok(Some(moment)) if last.is_none() => {
                            last = Some(Cow::Owned(moment));
                            continue;
                        }
                        Ok(Some(next)) => (Cow::Owned(next), Vec::new()),
                    },
                },
            };
            // A way whose start is not known yet is not looked at: its end is the start of the next one.
            let Some(mut start) = last.take() else {
                last = Some(next);
                continue;
            };
            let all = self.looks(&start, &next);
            let mut is_known = true;
            for along in &all[looks.len()..] {
                match self.peek(*along, &mut wanted, &mut gone) {
                    Err(()) => {
                        wanted.truncate(most);
                        return wanted;
                    }
                    Ok(None) => is_known = false,
                    Ok(Some(look)) => looks.push(Cow::Owned(look)),
                }
            }
            if !is_known {
                last = Some(next);
                continue;
            }
            for moment in [&mut start, &mut next].into_iter().chain(&mut looks) {
                if moment.moved.iter().any(|(part, _)| gone.contains(part)) {
                    moment
                        .to_mut()
                        .moved
                        .retain(|(part, _)| !gone.contains(part));
                }
            }
            let model = &self.rest.reading.model;
            match fits(model, self.corners, &BTreeMap::new(), &start, &next, &looks) {
                None => last = Some(next),
                Some(_) => {
                    last = Some(start);
                    cut.push(next.into_owned());
                    cut.extend(looks.into_iter().rev().map(Cow::into_owned));
                }
            }
        }
        // The looks of one way are asked for together.
        wanted.truncate(most);
        wanted
    }

    /// The value that [`Self::go`] waits for, that of the task where it stopped: nothing else is looked at.
    fn waited(&self) -> Option<f64> {
        let along = match self.tasks.last()? {
            Task::First(along) => *along,
            Task::Between { next, looks } => {
                let start = self.moments.last()?;
                *self.looks(start, next).get(looks.len())?
            }
        };
        Some(self.up.value_at(along))
    }

    /// The moment at `along` as far as what is known tells: None when it was not run yet, and it is
    /// wanted; an error when it gives none.
    fn peek(
        &self,
        along: f64,
        wanted: &mut Vec<f64>,
        gone: &mut BTreeSet<usize>,
    ) -> Result<Option<Moment>, ()> {
        let value = self.up.value_at(along);
        match self.seen.get(&value.to_bits()).map(|(probe, _)| probe) {
            None => {
                if !wanted.contains(&value) {
                    wanted.push(value);
                }
                Ok(None)
            }
            Some(Err(_)) => Err(()),
            Some(Ok(seen)) => {
                gone.extend(seen.gone.iter().copied());
                Ok(Some(self.moment_of(along, value, seen)))
            }
        }
    }

    /// The moments, and the places of the parts that move.
    fn noted(&self, moments: &[Moment]) -> Result<Noted, Unnoted> {
        let seconds = self.motion.seconds;
        let times: Vec<f32> = moments
            .iter()
            .map(|it| (it.share * seconds) as f32)
            .collect();
        if !times.windows(2).all(|two| two[0] < two[1]) {
            let what = "has moments too close to be told apart";
            return Err(self.refused(what, self.motion.to));
        }
        let moving: BTreeSet<usize> = moments
            .iter()
            .flat_map(|it| it.moved.iter().map(|(part, _)| *part))
            .filter(|part| !self.gone.contains(part))
            .collect();
        let parts = &self.rest.reading.model.parts;
        let mut tracks = Vec::with_capacity(moving.len());
        for part in moving {
            let mut track = Track {
                part,
                translations: Vec::with_capacity(moments.len()),
                rotations: Vec::with_capacity(moments.len()),
                scales: Vec::with_capacity(moments.len()),
            };
            for moment in moments {
                // They are in the order of the parts.
                let found = moment.moved.binary_search_by_key(&part, |(it, _)| *it);
                let local = found.map_or(parts[part].local, |at| moment.moved[at].1);
                let Some(place) = Place::of(&local) else {
                    let path = self.rest.reading.model.part_path(part);
                    let what = format!("gives {path} a place that no move, turn and size give");
                    return Err(self.refused(&what, self.motion.from));
                };
                let mut rotation = place.rotation;
                // On the side of the one before, so that no reader turns it the long way.
                if track
                    .rotations
                    .last()
                    .is_some_and(|it| it.dot(rotation) < 0.0)
                {
                    rotation = -rotation;
                }
                track.translations.push(place.translation);
                track.rotations.push(rotation);
                track.scales.push(place.scale);
            }
            if track.scales.iter().all(|it| *it == track.scales[0]) {
                track.scales.truncate(1);
            }
            tracks.push(track);
        }
        let stays = self.placed.iter().filter(|piece| piece.is_moved);
        Ok(Noted {
            times,
            values: moments.iter().map(|it| it.value).collect(),
            stays: stays.map(|piece| piece.part).collect(),
            tracks,
        })
    }
}

/// Where each part is relative to the part that holds it.
fn locals(model: &Model, moment: &Moment) -> Vec<Mat4> {
    let mut locals: Vec<Mat4> = model.parts.iter().map(|part| part.local).collect();
    for (part, local) in &moment.moved {
        locals[*part] = *local;
    }
    locals
}

/// Whether the places between two moments are those that the script gives at the looks: the part
/// that is not, and the value where it is not, when one is not. `corners` are those of each part.
/// `axes` has, for the parts that are taken as turned by a part around them, a place of the axis in
/// their own space: it goes in a straight line, in place of their origin.
fn fits(
    model: &Model,
    corners: &[Vec<Vec3>],
    axes: &BTreeMap<usize, Vec3>,
    start: &Moment,
    end: &Moment,
    looks: &[impl Borrow<Moment>],
) -> Option<(usize, f64)> {
    let parts = &model.parts;
    let (from, to) = (locals(model, start), locals(model, end));
    let mut ways: Vec<Option<(Place, Place)>> = Vec::with_capacity(parts.len());
    for (part, (one, other)) in from.iter().zip(&to).enumerate() {
        if one == other {
            ways.push(None);
            continue;
        }
        let (Some(mut first), Some(mut last)) = (Place::of(one), Place::of(other)) else {
            return Some((part, end.value));
        };
        // By the shortest way, it turns the other way past half a turn.
        if first.rotation.dot(last.rotation).abs() < LEAST_COSINE {
            return Some((part, end.value));
        }
        if let Some(axis) = axes.get(&part) {
            first.translation = one.transform_point3(*axis);
            last.translation = other.transform_point3(*axis);
        }
        ways.push(Some((first, last)));
    }
    for look in looks {
        let look = Borrow::<Moment>::borrow(look);
        let share = ((look.share - start.share) / (end.share - start.share)) as f32;
        let truth = locals(model, look);
        let mut seen: Vec<Mat4> = Vec::with_capacity(parts.len());
        let mut given: Vec<Mat4> = Vec::with_capacity(parts.len());
        for (part, it) in parts.iter().enumerate() {
            let local = match (&ways[part], axes.get(&part)) {
                (Some((one, other)), None) => one.towards(other, share).matrix(),
                (Some((one, other)), Some(axis)) => {
                    one.towards(other, share).matrix() * Mat4::from_translation(-*axis)
                }
                (None, _) => from[part],
            };
            let (above_seen, above_given) = match it.parent {
                Some(parent) => (seen[parent], given[parent]),
                None => (Mat4::IDENTITY, Mat4::IDENTITY),
            };
            let (shown, made) = (above_seen * local, above_given * truth[part]);
            seen.push(shown);
            given.push(made);
            let far = corners[part].iter().map(|corner| {
                shown
                    .transform_point3(*corner)
                    .distance(made.transform_point3(*corner))
            });
            if far.fold(0.0_f32, f32::max) > TOLERANCE {
                return Some((part, look.value));
            }
        }
    }
    None
}

/// A part that turns around an axis away from its own origin, for which its movement takes most of its
/// moments.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarPivot {
    /// Its index among the parts of the model.
    pub part: usize,
    /// How far its origin is from the axis, in metres.
    pub far: f64,
}

/// The part that makes a movement of `model` long by the place of its pivot, when one does: its origin
/// goes along a circle, that the straight lines of a clip follow with many moments, where a part around
/// it, with its origin on the axis, would only turn. Several may do so: it is the one that costs the
/// most. The script is not run: what was noted says it.
pub fn far_pivot(model: &Model, noted: &Noted) -> Option<FarPivot> {
    let count = noted.times.len();
    if count < MANY_MOMENTS {
        return None;
    }
    let mut axes = BTreeMap::new();
    let mut worst: Option<(f64, FarPivot)> = None;
    for track in &noted.tracks {
        let Some((axis, far)) = axis_of(track) else {
            continue;
        };
        axes.insert(track.part, axis);
        // The moments that a circle asks for grow with its turns, and with the root of its radius.
        let turned = track.rotations.windows(2);
        let turned: f32 = turned.map(|two| two[0].angle_between(two[1])).sum();
        let cost = f64::from(turned) * far.sqrt();
        if worst.is_none_or(|(most, _)| cost > most) {
            let part = track.part;
            worst = Some((cost, FarPivot { part, far }));
        }
    }
    let (_, worst) = worst?;
    let moments = noted.values.iter().enumerate().map(|(at, value)| Moment {
        // The setting goes evenly: its value says how far a moment is.
        share: *value,
        along: *value,
        value: *value,
        moved: (noted.tracks.iter())
            .map(|track| (track.part, track.place(at, 0.0).matrix()))
            .collect(),
    });
    let moments: Vec<Moment> = moments.collect();
    let least = ways(model, &corners(model), &axes, &moments) + 1;
    (least * TIMES_FEWER <= count).then_some(worst)
}

/// How many ways between two moments are enough among these, cut in two as long as one does not fit.
fn ways(
    model: &Model,
    corners: &[Vec<Vec3>],
    axes: &BTreeMap<usize, Vec3>,
    moments: &[Moment],
) -> usize {
    let [start, looks @ .., end] = moments else {
        return 0;
    };
    if looks.is_empty() || fits(model, corners, axes, start, end, looks).is_none() {
        return 1;
    }
    let half = moments.len() / 2;
    ways(model, corners, axes, &moments[..=half]) + ways(model, corners, axes, &moments[half..])
}

/// The place, in the space of a part, that stays where it is while the part turns, the nearest to its
/// origin, and how far it is from it in metres. None when there is none, or when it is the origin.
fn axis_of(track: &Track) -> Option<(Vec3, f64)> {
    let start = track.place(0, 0.0);
    // The moment where it is turned the most from the start tells the axis the best.
    let apart = |at: &usize| track.rotations[*at].dot(start.rotation).abs();
    let most = (0..track.rotations.len()).min_by(|a, b| apart(a).total_cmp(&apart(b)))?;
    let (one, other) = (start.rotation.as_dquat(), track.rotations[most].as_dquat());
    let turn = (other * one.inverse()).normalize();
    let sine = turn.xyz().length();
    if sine < LEAST_SINE {
        return None;
    }
    let axis = turn.xyz() / sine;
    let from = start.translation.as_dvec3();
    let shift = track.translations[most].as_dvec3() - turn * from;
    let across = shift - axis * axis.dot(shift);
    // What the turn and the shift leave in its place, then along the axis up to the origin of the part.
    let still = (across + axis.cross(across) * (turn.w / sine)) / 2.0;
    let still = still + axis * axis.dot(from - still);
    let far = still.distance(from);
    let within = f64::from(TOLERANCE);
    let own = start.matrix().as_dmat4().inverse().transform_point3(still);
    let is_still = |at: usize| {
        let now = track.place(at, 0.0).matrix().as_dmat4();
        now.transform_point3(own).distance(still) <= within
    };
    let is_axis = far > within && (0..track.rotations.len()).all(is_still);
    is_axis.then(|| (own.as_vec3(), far))
}

/// Some parts of a model, by their places and their paths.
type Paths = Vec<(usize, String)>;

/// The parts of the model at rest and those of a run, without the points that only hold and that the other one has
/// not: a latch is there while the door is closed.
fn alike(rest: &Made, made: &Made) -> [Paths; 2] {
    let paths = |made: &Made| -> Paths {
        let model = &made.reading.model;
        let parts = 0..model.parts.len();
        parts.map(|part| (part, model.part_path(part))).collect()
    };
    let (mut were, mut are) = (paths(rest), paths(made));
    if were != are {
        let set = |all: &Paths| -> HashSet<String> { all.iter().map(|it| it.1.clone()).collect() };
        let (were_set, are_set) = (set(&were), set(&are));
        let only_holds = |made: &Made, part| made.made_of.only_holds(&made.reading.model, part);
        were.retain(|(part, path)| are_set.contains(path) || !only_holds(rest, *part));
        are.retain(|(part, path)| were_set.contains(path) || !only_holds(made, *part));
    }
    [were, are]
}

/// The first rope whose line a run changes, by its path: only the line at rest is written. Another part in its
/// place is no change of it: [`differs`] says which one came or went.
fn pulled_rope(rest: &Made, made: &Made, [were, are]: &[Paths; 2]) -> Option<String> {
    let line = |made: &Made, part: usize| made.made_of.ropes.get(part).cloned().flatten();
    let mut both = were.iter().zip(are).filter(|(was, is)| was.1 == is.1);
    let pulled = both.find(|((was, _), (is, _))| {
        let was = line(rest, *was);
        was.is_some() && was != line(made, *is)
    });
    pulled.map(|((_, path), _)| path.clone())
}

/// What a run changes of the model at rest, other than places, in a few words. None when it changes
/// only places.
fn differs(rest: &Made, made: &Made, [rest_parts, parts]: &[Paths; 2]) -> Option<String> {
    let (one, other) = (&rest.reading.model, &made.reading.model);
    let paths = |all: &Paths| -> Vec<String> { all.iter().map(|it| it.1.clone()).collect() };
    let (were, are) = (paths(rest_parts), paths(parts));
    if were != are {
        let (were_set, are_set): (HashSet<&String>, HashSet<&String>) =
            (were.iter().collect(), are.iter().collect());
        let first = were.iter().zip(&are).find(|(was, is)| was != is);
        if let Some((was, is)) = first.filter(|_| were.len() == are.len()) {
            let parent = |path: &str| path.rsplit_once('/').map(|(above, _)| above.to_owned());
            let is_renamed = !are_set.contains(was) && !were_set.contains(is);
            if is_renamed && parent(was) == parent(is) {
                let name = is.rsplit('/').next().unwrap_or(is);
                return Some(format!("renames {was} as {name}"));
            }
        }
        if let Some(gone) = were.iter().find(|it| !are_set.contains(it)) {
            return Some(format!("makes {gone} go"));
        }
        if let Some(come) = are.iter().find(|it| !were_set.contains(it)) {
            return Some(format!("makes {come} come"));
        }
        let first = first.map_or("", |(was, _)| was.as_str());
        return Some(format!("changes the order of the parts, from {first}"));
    }
    let mut compared = HashSet::new();
    for ((rest_part, path), (part, _)) in rest_parts.iter().zip(parts) {
        let (was, is) = (&one.parts[*rest_part], &other.parts[*part]);
        if was.volume != is.volume {
            return Some(format!("changes what {path} carries"));
        }
        if rest.made_of.matter(*rest_part) != made.made_of.matter(*part) {
            return Some(format!("changes the matter of {path}"));
        }
        let (was, is) = match (was.mesh, is.mesh) {
            (None, None) => continue,
            (Some(was), Some(is)) => (was, is),
            _ => return Some(format!("changes the shape of {path}")),
        };
        // Many pieces have one mesh: what was found for the first of them holds for the others.
        if !compared.insert((was, is)) {
            continue;
        }
        let has_same_number = rest.mesh_numbers[was] == made.mesh_numbers[is];
        let (was, is) = (&one.meshes[was], &other.meshes[is]);
        let same_surfaces = has_same_number
            || (was.surfaces.len() == is.surfaces.len()
                && was.surfaces.iter().zip(&is.surfaces).all(same_shape));
        if !same_surfaces {
            return Some(format!("changes the shape of {path}"));
        }
        let material = |model: &Model, surface: &Surface| {
            surface.material.map(|it| model.materials[it].clone())
        };
        let mut surfaces = was.surfaces.iter().zip(&is.surfaces);
        if !surfaces.all(|(a, b)| material(one, a) == material(other, b)) {
            return Some(format!("changes the material of {path}"));
        }
        if was.name != is.name {
            return Some(format!("renames the mesh of {path}"));
        }
    }
    let same_materials = one.materials == other.materials
        && one.textures == other.textures
        && rest.numbers == made.numbers;
    if !same_materials {
        return Some("changes the materials".to_owned());
    }
    // A variant says its part by its rank, which a latch that went changes.
    let is_alike = |(was, is): (&Dressed, &Dressed)| {
        let at = rest_parts.binary_search_by_key(&was.part, |(it, _)| *it);
        at.is_ok_and(|at| parts[at].0 == is.part)
            && *was
                == Dressed {
                    part: was.part,
                    ..is.clone()
                }
    };
    let mut dressed = one.dressed.iter().zip(&other.dressed);
    if one.dressed.len() != other.dressed.len() || !dressed.all(is_alike) {
        return Some("changes the variants it places".to_owned());
    }
    None
}

#[cfg(test)]
thread_local! {
    /// How many surfaces were compared, point by point.
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether two surfaces have the same shape, whatever their materials, to the last bit.
fn same_shape((one, other): (&Surface, &Surface)) -> bool {
    #[cfg(test)]
    {
        COMPARED.set(COMPARED.get() + 1);
    }
    // Whole: a field that is added has to be compared to compile.
    let Surface {
        material: _,
        positions,
        normals,
        tangents,
        uv_sets,
        colours,
        triangles,
    } = one;
    *positions == other.positions
        && *normals == other.normals
        && *tangents == other.tangents
        && *uv_sets == other.uv_sets
        && *colours == other.colours
        && *triangles == other.triangles
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Mutex;

    use kassets_core::Folder;
    use kassets_core::trust::Runnable;

    use super::*;
    use crate::{Files, Limits, model};

    /// Forty crates of one shape, and ten lamps of another.
    const YARD: &str = "return ka.model({ version = 1, make = function(s)
        local crate = ka.part('crate', { ka.box(1, 1, 1) })
        local lamp = ka.part('lamp', { ka.box(0.2, 3, 0.2) })
        local all = {}
        for i = 1, 40 do table.insert(all, crate:move(i * 2, 0, 0):named('crate_' .. i)) end
        for i = 1, 10 do table.insert(all, lamp:move(i * 2, 0, 4):named('lamp_' .. i)) end
        return ka.part('yard', all)
    end })";

    /// A hatch and its way back, which runs nothing that the first one did not.
    const HATCH: &str = "return ka.model({ version = 1,
        settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
        motions = {
            ka.motion('open', 'open', 0, 90, { seconds = 1 }),
            ka.motion('close', 'open', 90, 0, { seconds = 1 }),
        },
        make = function(s)
            local lid = ka.part('lid', { ka.box(1, 0.04, 1):move(0, 0, 0.5) }):turn('x', -s.open)
            return ka.part('hatch', { ka.part('frame', { ka.box(1.1, 0.3, 0.05) }), lid })
        end })";

    #[test]
    fn a_movement_costs_the_work_of_the_runs_that_it_took() {
        let around = tempfile::tempdir().unwrap();
        fs::write(around.path().join("hatch.kasset"), HATCH).unwrap();
        let folder = Folder::open(around.path()).unwrap();
        let script = Runnable::named(&folder, &folder.root().join("hatch.kasset")).unwrap();
        let (asked, limits, stop) = (Asked::default(), Limits::default(), Stop::default());
        let rest = model(&script, &asked, &limits, &stop, &mut Files::default()).unwrap();
        let ran = AtomicUsize::new(0);
        let run = |asked: &Asked| -> Result<(Made, Files), ScriptError> {
            ran.fetch_add(1, Ordering::Relaxed);
            let mut files = Files::default();
            let made = model(&script, asked, &limits, &stop, &mut files)?;
            Ok((made, files))
        };
        let runs = &mut Runs::new(1);
        let (_, _, open) = note_reading(&rest.motions[0], &rest, &asked, &stop, runs, run).unwrap();
        let first = ran.load(Ordering::Relaxed);
        let (_, _, close) =
            note_reading(&rest.motions[1], &rest, &asked, &stop, runs, run).unwrap();
        // The way back ran nothing, and would cost as much alone.
        assert_eq!(ran.load(Ordering::Relaxed), first);
        assert!(open > Duration::ZERO);
        assert_eq!(close, open);
    }

    #[test]
    fn the_runs_that_read_the_same_files_hold_them_once() {
        let around = tempfile::tempdir().unwrap();
        fs::write(around.path().join("hatch.kasset"), HATCH).unwrap();
        let folder = Folder::open(around.path()).unwrap();
        let script = Runnable::named(&folder, &folder.root().join("hatch.kasset")).unwrap();
        let (asked, limits, stop) = (Asked::default(), Limits::default(), Stop::default());
        let rest = model(&script, &asked, &limits, &stop, &mut Files::default()).unwrap();
        let run = |asked: &Asked| -> Result<(Made, Files), ScriptError> {
            let mut files = Files::default();
            let made = model(&script, asked, &limits, &stop, &mut files)?;
            Ok((made, files))
        };
        let runs = &mut Runs::new(1);
        let (_, read, _) = note_reading(&rest.motions[0], &rest, &asked, &stop, runs, run).unwrap();
        note_reading(&rest.motions[1], &rest, &asked, &stop, runs, run).unwrap();
        let ran = || runs.seen.values().flat_map(|it| it.values());
        let sets: Vec<&Arc<Files>> = ran().map(|(_, files)| files).collect();
        assert!(sets.len() > 5, "{}", sets.len());
        let distinct = sets.iter().filter(|it| !Arc::ptr_eq(**it, sets[0])).count();
        assert_eq!(distinct, 0, "of {} runs", sets.len());
        assert_eq!(read.scripts, sets[0].scripts);
        // Counted once, as places of its weight.
        let moved = ran().map(|(probe, _)| probe.as_ref().map_or(0, |seen| seen.moved.len()));
        let weight = sets[0].weight().div_ceil(size_of::<(usize, Mat4)>());
        assert!(weight > 1);
        assert_eq!(runs.places, moved.sum::<usize>() + weight);
    }

    #[test]
    fn as_many_runs_go_at_once_as_what_they_hold_allows() {
        let mut runs = Runs::new(16);
        // Before a run said what it holds.
        assert_eq!(runs.at_once(), 4);
        runs.is_weighed = true;
        assert_eq!(runs.at_once(), 16);
        runs.heaviest = 1 << 30;
        assert_eq!(runs.at_once(), 4);
        runs.heaviest = 8 << 30;
        assert_eq!(runs.at_once(), 1);
        // Four models that are made at once share it.
        let mut shared = Runs::shared(16, 4);
        shared.is_weighed = true;
        shared.heaviest = 512 << 20;
        assert_eq!(shared.at_once(), 2);
    }

    #[test]
    fn a_run_is_weighed_by_its_values_and_its_shapes_beside_its_meshes() {
        let around = tempfile::tempdir().unwrap();
        fs::write(around.path().join("yard.kasset"), YARD).unwrap();
        let folder = Folder::open(around.path()).unwrap();
        let script = Runnable::named(&folder, &folder.root().join("yard.kasset")).unwrap();
        let (asked, limits, stop) = (Asked::default(), Limits::default(), Stop::default());
        let made = model(&script, &asked, &limits, &stop, &mut Files::default()).unwrap();
        // Luau may hold all of its limit, and the shapes took something of theirs.
        assert!(made.took.held > limits.memory as u64, "{}", made.took.held);
        // Light runs go some fifteen at once, not as many as their meshes alone would let.
        let mut runs = Runs::new(16);
        runs.is_weighed = true;
        runs.heaviest = held(&made);
        assert_eq!(runs.at_once(), 15);
    }

    #[test]
    fn a_run_after_one_of_its_wave_that_gives_no_moment_is_not_begun() {
        for fault in [0.0, 1.0, 2.0] {
            let begun = Mutex::new(Vec::new());
            let run = |value: f64| {
                begun.lock().unwrap().push(value);
                value
            };
            let wave = vec![0.0, 1.0, 2.0, 3.0];
            // With no core, this thread takes them in their order.
            let done = until_fault(wave.clone(), Vec::new(), run, |value| *value == fault);
            let wanted: Vec<f64> = wave.into_iter().filter(|value| *value <= fault).collect();
            assert_eq!(*begun.lock().unwrap(), wanted);
            assert_eq!(done.len(), wanted.len());
        }
    }

    #[test]
    fn a_shape_is_compared_once_however_many_pieces_have_it() {
        let around = tempfile::tempdir().unwrap();
        fs::write(around.path().join("yard.kasset"), YARD).unwrap();
        let folder = Folder::open(around.path()).unwrap();
        let script = Runnable::named(&folder, &folder.root().join("yard.kasset")).unwrap();
        let yard = || {
            let (asked, limits, stop) = (Asked::default(), Limits::default(), Stop::default());
            let made = model(&script, &asked, &limits, &stop, &mut Files::default());
            made.unwrap_or_else(|error| panic!("{error}"))
        };
        let rest = yard();
        let shown = rest.reading.model.parts.iter();
        assert_eq!(shown.filter(|part| part.mesh.is_some()).count(), 50);
        assert_eq!(rest.reading.model.meshes.len(), 2);
        let compared = |made: &Made| {
            COMPARED.set(0);
            assert_eq!(differs(&rest, made, &alike(&rest, made)), None);
            COMPARED.get()
        };
        // The number of a mesh says that it is the same.
        assert_eq!(compared(&yard()), 0);

        // 0 and -0 are two numbers and one place: the points say it, once for each shape.
        let mut made = yard();
        let meshes = made.reading.model.meshes.iter_mut();
        for (mesh, number) in meshes.zip(&mut made.mesh_numbers) {
            let normals = mesh.surfaces.iter_mut().flat_map(|it| &mut it.normals);
            let turned = |it: f32| if it == 0.0 { -0.0 } else { it };
            normals.for_each(|normal| *normal = normal.to_array().map(turned).into());
            *number = mesh.number();
        }
        assert_ne!(made.mesh_numbers, rest.mesh_numbers);
        assert_eq!(compared(&made), 2);
    }
}
