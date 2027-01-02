//! What the parts of a model are broken into, for a build and for whoever looks at the model: what is seen is
//! what an engine gets.

use std::cell::Cell;
use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, Scope};
use std::time::{Duration, SystemTime};
use std::{fmt, iter, mem};

use super::cut::{cut, flipped, is_occurrence, number_of};
use super::same::is_own_mirror;
use super::worn::described;
use super::{EngineError, dressed, identities_of, shapes, worn_of};
use crate::changes::{Changes, Looks, Piece, Places};
use crate::export::as_seen;
use crate::folder::Folder;
use crate::glb::pictures::Images;
use crate::made_of::{MadeOf, Source};
use crate::matters::{Breakable, NotBroken};
use crate::model::Surface;
use crate::report::quoted;
use crate::solids::{
    Axis, BrokenPart, Budget, Form, MOST_CELLS, Pieces, Pool, Refusal, SIGNS, Solid, Sources,
    grouped, pooled, seed_of,
};
use crate::threads::{self, Core, Panicked};
use crate::user_cache::{self, Store};
use crate::{Limits, Model, project, times};

/// The mark of the faces inside. No cut has one so high, and those of the signs come after it.
pub const INSIDE: u32 = SIGNS - 1;

/// What each bit of each piece draws, in their order: its surfaces, by their marks.
pub(super) type Drawn = Vec<Vec<(u32, Surface)>>;

/// How a part is broken in the output that an engine has of it. Nothing is broken before
/// [`Break::pieces`].
#[derive(Clone, Debug)]
pub struct Break {
    /// What its faces wear, those inside too.
    pub breakable: Arc<Breakable>,
    /// Those of [`Breakable::shapes`], where they are in their part: not in a mirror when the output is not.
    pub shapes: Vec<Solid>,
    pub size: f64,
    /// None for lumps.
    pub into: Option<Form>,
    pub seed: u64,
    /// See [`Solid::broken_from`]. That of several shapes counts each of them.
    pub from: [u8; 32],
    /// What it is a break of, for the cache of the user: the script of the model that holds the part, and its
    /// identity there. The entry of a younger break of the same stands for that of an older one, as the pieces of a
    /// part once its shape changed. Two settings of one model break the same.
    pub of: u64,
}

impl Break {
    /// Two that have the same have the same pieces to the last bit, whatever they wear.
    pub fn key(&self) -> [[u8; 32]; 2] {
        [self.from, BrokenPart::looks_from(&self.shapes)]
    }

    /// Breaks it, which may take seconds.
    pub fn pieces(&self) -> Result<BrokenPart, Refusal> {
        self.pieces_while(&|| true)
    }

    /// The same, for whoever may stop it: see [`Solid::broken_while`].
    pub fn pieces_while(&self, go_on: &dyn Fn() -> bool) -> Result<BrokenPart, Refusal> {
        Ok(self.drawn(&mut Budget::default(), go_on)?.0)
    }

    /// The same with what the pieces draw, which has to fit too. One piece is none: nothing of it can come off.
    pub(super) fn drawn(
        &self,
        budget: &mut Budget,
        go_on: &dyn Fn() -> bool,
    ) -> Result<(BrokenPart, Drawn), Refusal> {
        self.drawn_kept(budget, go_on, None).0
    }

    /// The same, with its pieces taken from `kept` when they are there and breaking it here would make them: what
    /// breaking it took is then taken from `budget`, and it gives true. Those that are made are kept there.
    fn drawn_kept(
        &self,
        budget: &mut Budget,
        go_on: &dyn Fn() -> bool,
        kept: Option<&KeptPieces>,
    ) -> (Result<(BrokenPart, Drawn), Refusal>, bool) {
        let entry = kept.and_then(|kept| kept.entry(self, go_on));
        self.drawn_with(budget, go_on, kept.zip(entry))
    }

    /// The same, with what `kept` holds for it, read already.
    fn drawn_with(
        &self,
        budget: &mut Budget,
        go_on: &dyn Fn() -> bool,
        kept: Option<(&KeptPieces, Entry)>,
    ) -> (Result<(BrokenPart, Drawn), Refusal>, bool) {
        let (kept, mut entry) = kept.unzip();
        let found = entry.as_mut().and_then(|entry| entry.found(budget));
        let kept = kept.zip(entry.as_ref().map(|entry| &entry.key[..]));
        // Neither what is kept nor breaking it is a refusal of the pool.
        let is_found = found
            .as_ref()
            .is_some_and(|it| !it.as_ref().is_err_and(|why| why.over_budget));
        let broken = match found {
            Some(found) => found,
            None => self.broken(budget, go_on, kept),
        };
        let drawn = broken.and_then(|broken| self.dressed(broken, budget, go_on));
        (drawn, is_found)
    }

    /// Breaks it, and keeps what it made in `kept`, under its key there, or why it made nothing when that is of
    /// its own: neither the budget, nor the others that are broken at once, nor a stop.
    fn broken(
        &self,
        budget: &mut Budget,
        go_on: &dyn Fn() -> bool,
        kept: Option<(&KeptPieces, &[u8])>,
    ) -> Result<BrokenPart, Refusal> {
        #[cfg(test)]
        tests::count(self);
        let (size, into) = (self.size, self.into);
        let before = budget.clone();
        let pieces = Pieces { size, into };
        // Whatever a stop makes it say.
        let is_stopped = Cell::new(false);
        let asked = || {
            let goes_on = go_on();
            is_stopped.set(is_stopped.get() || !goes_on);
            goes_on
        };
        let broken = BrokenPart::of(&self.shapes, pieces, self.seed, INSIDE, budget, &asked);
        // One that is stopped now ends without writing it.
        if let Some((kept, key)) = kept.filter(|_| !is_stopped.get() && go_on()) {
            let made = (&less(&before, budget), before.looks);
            match &broken {
                Ok(broken) => kept.keep(key, self, broken, made),
                Err(why) if !why.over_budget => kept.keep_refused(key, self, why, made),
                Err(_) => {}
            }
        }
        broken
    }

    /// Its pieces with what they draw, or why it gives none.
    fn dressed(
        &self,
        broken: BrokenPart,
        budget: &mut Budget,
        go_on: &dyn Fn() -> bool,
    ) -> Result<(BrokenPart, Drawn), Refusal> {
        let (size, into) = (self.size, self.into);
        let pieces = Pieces { size, into };
        let shapes = &self.shapes[..];
        if broken.pieces.len() == 1 {
            let why = match shapes {
                [shape] if shape.stays_whole(pieces) => NotBroken::too_large(shape, pieces),
                [_] => NotBroken::Joined(pieces),
                _ => NotBroken::Tied(pieces),
            };
            return Err(Refusal {
                what: why.to_string(),
                over_budget: false,
                shapes: Vec::new(),
            });
        }
        let drawn = broken.pieces.iter().flat_map(|piece| &piece.bits);
        let drawn = drawn.map(|bit| {
            if !go_on() {
                return Err(Refusal {
                    what: "it was stopped".to_owned(),
                    over_budget: false,
                    shapes: Vec::new(),
                });
            }
            let own = &self.breakable.shapes[bit.of as usize];
            // That of the faces under a sign, which may hide all of them.
            let pattern = |under: u32| {
                let mut faces = own.faces.iter();
                let found = faces.find(|it| bit.shape.under(it.mark) == under);
                found.and_then(|it| it.pattern)
            };
            bit.shape.surfaces(pattern, budget)
        });
        let drawn = drawn.collect::<Result<_, _>>()?;
        Ok((broken, drawn))
    }

    /// Why it does not fit in the whole of a budget: its shape is said when it takes most of it whatever the size
    /// of the pieces. Its triangles are looked at and drawn, and those that are not in one plane shared out and
    /// filled too, each time counted.
    fn blamed(&self, why: Refusal, whole: &Budget) -> Refusal {
        let own = self.shapes.iter().map(Solid::triangle_count).sum::<usize>() as u64;
        if own * 2 < whole.triangles {
            return why;
        }
        let (own, most) = (grouped(own), grouped(whole.triangles));
        let (has, it) = match self.shapes.len() {
            1 => ("its shape has", "it"),
            _ => ("its shapes have", "them"),
        };
        Refusal {
            what: format!(
                "{has} {own} triangles, and to break {it} counts each several times, up to {most} in \
                 all. Make {it} of fewer, as with a larger length in :divided"
            ),
            // The sentence says no shape by its place any more.
            shapes: Vec::new(),
            ..why
        }
    }

    /// How long it takes to be broken, to begin with the longest: its triangles, and its cells, which are each
    /// filled with some tens of them.
    fn weight(&self) -> f64 {
        let pieces = Pieces {
            size: self.size,
            into: self.into,
        };
        let shapes = self.shapes.iter();
        let each =
            shapes.map(|shape| shape.triangle_count() as f64 + 20.0 * shape.cell_count(pieces));
        each.sum()
    }
}

/// What a part is when nothing holds its pieces together, whatever hits it: a game drops all but one group at the first
/// blow. None when they are in one.
pub fn in_several(broken: &BrokenPart) -> Option<String> {
    let count = broken.group_count();
    (count > 1).then(|| {
        format!(
            "in {} that touch nowhere: a game has nothing that holds them together. Put a shape across them, or give each its own part and a fixing",
            grouped(count as u64)
        )
    })
}

/// What a part of several shapes is when one of its pieces is most of it, as they go through each other: a game has
/// a part that hardly breaks. None when it breaks well, or when that piece would be most of it anyway, as a shape
/// that stays whole: it is not that they go through each other.
pub fn hardly_breaks(broken: &BrokenPart) -> Option<String> {
    let whole: f64 = broken.pieces.iter().map(|piece| piece.volume).sum();
    let pieces = broken.pieces.iter();
    let most = pieces.max_by(|one, other| one.volume.total_cmp(&other.volume))?;
    // One shape may be in several bits of it, which making them touch would not part.
    let mut shapes: HashMap<u32, f64> = HashMap::new();
    for bit in &most.bits {
        *shapes.entry(bit.of).or_default() += bit.volume;
    }
    let alone = shapes.values().copied().fold(0.0, f64::max);
    let is_said = broken.pieces.len() > 1
        && shapes.len() > 1
        && most.volume > whole / 2.0
        && alone <= whole / 2.0;
    is_said.then(|| {
        format!(
            "breaks into {} pieces, but one is {}% of it: {} of its shapes go through each other. Make them touch, or give each a part of its own",
            grouped(broken.pieces.len() as u64),
            // Up, so that more than half is never said to be half; and the others are something.
            (most.volume / whole * 100.0).ceil().min(99.0),
            grouped(shapes.len() as u64)
        )
    })
}

/// How far the parts that are too much together went: `done` of `all` were broken before the one that is refused.
pub fn too_much(done: usize, all: usize) -> String {
    let Budget {
        triangles,
        bytes,
        looks,
    } = Budget::default();
    format!(
        "{} of its {} parts {} in the {} triangles, the {} GiB of memory and the {} looks at pieces that touch that they may take together",
        grouped(done as u64),
        grouped(all as u64),
        if done == 1 { "fits" } else { "fit" },
        grouped(triangles),
        bytes >> 30,
        grouped(looks)
    )
}

/// Why a part gives no pieces, among those that are broken together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unbroken {
    /// It cannot be broken, whatever is broken with it.
    Alone(Refusal),
    /// It is too much with those that were broken before it: nothing says which of them to leave out. What
    /// refused it there is not said: a part that is known to be too much is not broken to be told why.
    Together,
    /// It is too much, as many before it were alone, and it was not looked at alone: the sentence says it whole.
    Heavy(Refusal),
    /// Whoever asked for it stopped it.
    Stopped,
}

/// What is left for the parts that are broken together, those of an output or those that a command breaks: if
/// each had a whole budget, many of them would take any time and any memory.
#[derive(Clone, Debug)]
pub struct Together {
    whole: Budget,
    left: Budget,
    /// How many parts were too much alone.
    heavy: u32,
    /// Where the pieces that commands made before are found, and those that are made kept.
    kept: Option<Arc<KeptPieces>>,
    /// The parts whose pieces were taken from there.
    found: usize,
}

/// What a break took of what was left, whether it gave pieces or not: see [`Together::again`].
#[derive(Clone, Debug)]
pub struct Taken {
    pub budget: Budget,
    /// It was too much alone.
    pub is_heavy: bool,
}

impl Default for Together {
    fn default() -> Self {
        Self::new(Budget::default())
    }
}

impl Together {
    /// The parts that are too much alone, at most. What they took is given back to the others, and looking at one
    /// takes as long as all that may be broken.
    const MOST_HEAVY: u32 = 8;

    pub fn new(whole: Budget) -> Self {
        Self {
            left: whole.clone(),
            whole,
            heavy: 0,
            kept: None,
            found: 0,
        }
    }

    /// With the whole budget, the pieces taken from `kept` when they are there, and those that are made kept
    /// there: what is said is the same, to the byte.
    pub fn keeping(kept: Option<Arc<KeptPieces>>) -> Self {
        Self {
            kept,
            ..Self::default()
        }
    }

    /// The parts that gave pieces taken from a command before.
    pub fn found(&self) -> usize {
        self.found
    }

    /// Breaks one more, which may take seconds. `go_on` is as in [`Solid::broken_while`].
    pub fn pieces(
        &mut self,
        own: &Break,
        go_on: &dyn Fn() -> bool,
    ) -> Result<BrokenPart, Unbroken> {
        Ok(self.drawn(own, go_on)?.0)
    }

    /// What was taken since it was as `before`.
    pub fn since(&self, before: &Self) -> Taken {
        Taken {
            budget: Budget {
                triangles: before.left.triangles - self.left.triangles,
                bytes: before.left.bytes - self.left.bytes,
                looks: before.left.looks - self.left.looks,
            },
            is_heavy: self.heavy > before.heavy,
        }
    }

    /// Takes again what a break took, for one that is not broken again: what is refused is then the same,
    /// whatever was broken before. False when that is not left, and nothing is taken: breaking it says why.
    pub fn again(&mut self, taken: &Taken) -> bool {
        let triangles = self.left.triangles.checked_sub(taken.budget.triangles);
        let bytes = self.left.bytes.checked_sub(taken.budget.bytes);
        let looks = self.left.looks.checked_sub(taken.budget.looks);
        let heavy = self.heavy + u32::from(taken.is_heavy);
        let (Some(triangles), Some(bytes), Some(looks)) = (triangles, bytes, looks) else {
            return false;
        };
        if heavy > Self::MOST_HEAVY {
            return false;
        }
        self.left = Budget {
            triangles,
            bytes,
            looks,
        };
        self.heavy = heavy;
        true
    }

    /// The same with what the pieces draw.
    pub(super) fn drawn(
        &mut self,
        own: &Break,
        go_on: &dyn Fn() -> bool,
    ) -> Result<(BrokenPart, Drawn), Unbroken> {
        let before = self.left.clone();
        let kept = self.kept.as_deref();
        let mut entry = kept.and_then(|kept| kept.entry(own, go_on));
        // What the pieces that are kept took does not fit: broken here, it would be refused. Only the sentence of
        // the last one that is too much alone needs it.
        let is_past = entry.as_ref().is_some_and(|entry| entry.is_past(&before));
        let why = match is_past && self.heavy < Self::MOST_HEAVY && before != self.whole {
            true => None,
            false => {
                let kept = kept.zip(entry.take());
                let (made, is_found) = own.drawn_with(&mut self.left, go_on, kept);
                // One that is refused here is tried alone, and counted there.
                if !made.as_ref().is_err_and(|why| why.over_budget) {
                    said_of(own, is_found);
                }
                self.found += usize::from(is_found && made.is_ok());
                match made {
                    Ok(made) => return Ok(made),
                    Err(_) if !go_on() => return Err(Unbroken::Stopped),
                    Err(why) if !why.over_budget => return Err(Unbroken::Alone(why)),
                    Err(why) if self.heavy == Self::MOST_HEAVY => {
                        let why = own.blamed(why, &self.whole);
                        let what = format!(
                            "{} of the parts before it are each too much to be broken, and no more of them are \
                             looked at. This one is too much too: {}",
                            Self::MOST_HEAVY,
                            why.what
                        );
                        return Err(Unbroken::Heavy(Refusal { what, ..why }));
                    }
                    Err(why) => Some(why),
                }
            }
        };
        self.left = before;
        let alone = match why {
            Some(why) if self.left == self.whole => why,
            _ => {
                // Read already, when that told that it does not fit.
                let entry = entry.or_else(|| kept.and_then(|kept| kept.entry(own, go_on)));
                let whole = &mut self.whole.clone();
                let (made, is_found) = own.drawn_with(whole, go_on, kept.zip(entry));
                said_of(own, is_found);
                match made {
                    Ok(_) => return Err(Unbroken::Together),
                    Err(_) if !go_on() => return Err(Unbroken::Stopped),
                    Err(alone) => alone,
                }
            }
        };
        self.heavy += 1;
        Err(Unbroken::Alone(own.blamed(alone, &self.whole)))
    }

    /// Breaks these on the cores that are spare, `most` threads at most, the longest first, and takes nothing from
    /// what is left: [`Self::drawn_ahead`] counts them in their order, and says what breaking them one after the
    /// other says, to the byte. `go_on` is asked on this thread alone, once for each time that a break asks, on any
    /// thread: it is heard by all of them within a second.
    pub fn ahead<'b>(
        &self,
        all: Vec<&'b Break>,
        go_on: &dyn Fn() -> bool,
        most: usize,
    ) -> Ahead<'b> {
        self.ahead_on(all, go_on, most, &threads::spare)
    }

    /// The same, each thread but this one on a core that `spare` gives.
    fn ahead_on<'b>(
        &self,
        all: Vec<&'b Break>,
        go_on: &dyn Fn() -> bool,
        most: usize,
        spare: &(dyn Fn() -> Option<Core> + Sync),
    ) -> Ahead<'b> {
        let done: Vec<Option<Done>> = all.iter().map(|_| None).collect();
        // A part that is made is what it makes alone, and one that is refused too much alone, only when each has
        // the whole budget, as every command gives it.
        let is_whole = self.left == self.whole;
        let first = most.min(all.len()).saturating_sub(1);
        let cores: Vec<Core> = iter::from_fn(spare).take(first).collect();
        // Alone, it is broken where it is counted: nothing would be gained.
        if cores.is_empty() {
            return Ahead {
                all,
                done,
                is_whole,
            };
        }
        let dealing = Dealing {
            all: &all,
            weights: all.iter().map(|own| own.weight()).collect(),
            state: Mutex::new(Dealt {
                next: (0..all.len()).collect(),
                later: Vec::new(),
                again: vec![false; all.len()],
                in_order: false,
                heavy: Vec::new(),
                last: usize::MAX,
                running: 0,
                helpers: cores.len(),
            }),
            ended: Condvar::new(),
            done: Mutex::new(done),
            is_whole,
            bound: self.left.clone(),
            pool: Arc::new(Pool::new(&self.left)),
            kept: self.kept.as_deref(),
            most,
            spare,
            stopped: AtomicBool::new(false),
            asked: AtomicUsize::new(0),
            panicked: Panicked::default(),
        };
        // As many times as the others asked: a stop comes no later than one after the other.
        let here = || {
            let mut asks = dealing.asked.swap(0, Ordering::Relaxed) + 1;
            while asks > 0 && !dealing.stopped.load(Ordering::Relaxed) {
                if !go_on() {
                    dealing.stopped.store(true, Ordering::Relaxed);
                }
                asks -= 1;
            }
            !dealing.stopped.load(Ordering::Relaxed)
        };
        dealing.sorted(&mut dealing.lock());
        thread::scope(|scope| {
            for core in cores {
                dealing.help(scope, core);
            }
            dealing.wait(scope, &here);
        });
        dealing.panicked.again();
        let done = dealing.done.into_inner();
        let done = done.unwrap_or_else(PoisonError::into_inner);
        Ahead {
            all,
            done,
            is_whole,
        }
    }

    /// What [`Self::drawn`] gives of the one at `at` among those that were broken ahead, as they are counted in
    /// their order. What it made is taken when it fits in what is left, as it is then what a break of it would
    /// make here: its bound was no less than what is left for the looks, which change what is made, and the
    /// triangles and the memory only refuse. A break here that asks the same as one ahead till it is refused is
    /// not made: it is refused, and the one ahead is what it is alone. Otherwise it is broken here, to say what it
    /// says here.
    pub(super) fn drawn_ahead(
        &mut self,
        ahead: &mut Ahead,
        at: usize,
        go_on: &dyn Fn() -> bool,
    ) -> Result<(BrokenPart, Drawn), Unbroken> {
        let own = ahead.all[at];
        // Only the sentence of the last one that is too much alone needs the break with what is left.
        let is_known = ahead.is_whole && self.left != self.whole && self.heavy < Self::MOST_HEAVY;
        match ahead.done[at].take() {
            Some(Done::Made {
                made, taken, found, ..
            }) if holds(&self.left, &taken) => {
                self.left = less(&self.left, &taken);
                said_of(own, found);
                self.found += usize::from(found && made.is_ok());
                return match made {
                    Ok(made) => Ok(made),
                    Err(_) if !go_on() => Err(Unbroken::Stopped),
                    Err(why) => Err(Unbroken::Alone(why)),
                };
            }
            Some(Done::Made {
                made: Ok(_), taken, ..
            }) if is_known && taken.looks <= self.left.looks => {
                return match go_on() {
                    true => Err(Unbroken::Together),
                    false => Err(Unbroken::Stopped),
                };
            }
            Some(Done::Heavy { why, looks }) if is_known && looks <= self.left.looks => {
                if !go_on() {
                    return Err(Unbroken::Stopped);
                }
                self.heavy += 1;
                return Err(Unbroken::Alone(own.blamed(why, &self.whole)));
            }
            _ => {}
        }
        ahead.let_go(at, &self.left);
        self.drawn(own, go_on)
    }

    /// The same as [`Self::pieces`], for one that was broken ahead.
    pub fn pieces_ahead(
        &mut self,
        ahead: &mut Ahead,
        at: usize,
        go_on: &dyn Fn() -> bool,
    ) -> Result<BrokenPart, Unbroken> {
        Ok(self.drawn_ahead(ahead, at, go_on)?.0)
    }
}

/// Says that a part has its pieces, taken from the cache of the user or not, as the plan counts them: one that is
/// broken in a moment is never kept, and not counted.
fn said_of(own: &Break, is_found: bool) {
    if KeptPieces::is_worth(own) {
        times::pieces_of_part(is_found);
    }
}

/// What is left of `one` once `other` is taken.
fn less(one: &Budget, other: &Budget) -> Budget {
    Budget {
        triangles: one.triangles - other.triangles,
        bytes: one.bytes - other.bytes,
        looks: one.looks - other.looks,
    }
}

/// Whether `left` holds all of `taken`.
fn holds(left: &Budget, taken: &Budget) -> bool {
    fits(left, taken) && taken.looks <= left.looks
}

/// Whether `left` holds the triangles and the memory of `taken`.
fn fits(left: &Budget, taken: &Budget) -> bool {
    taken.triangles <= left.triangles && taken.bytes <= left.bytes
}

/// The pieces that commands made before, kept in the cache folder of the user by all that they are made from:
/// see `docs/broken.md`. Nothing is read from the disk to prove an entry: its key is what the break reads, whole.
pub struct KeptPieces {
    store: Store,
    /// What tells this build of Kassets from another.
    program: Vec<u8>,
    /// The bytes of the entries that are being read, and made into pieces with some times as much, on all the
    /// threads: no more than [`Self::LARGEST`], which the limit of the parts does not count.
    reading: Mutex<u64>,
    sources: Sources,
}

impl fmt::Debug for KeptPieces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeptPieces")
    }
}

impl KeptPieces {
    /// Their folder in the cache of the user.
    pub const KIND: &'static str = "pieces";
    /// Raised when what an entry holds changes its meaning.
    const VERSION: u32 = 2;
    /// The last byte of an entry that holds pieces.
    const PIECES: u8 = 0;
    /// That of an entry that holds why a part gives none.
    const REFUSED: u8 = 1;
    /// The words of a refusal, at most: some lines.
    const MOST_WORDS: usize = 4096;
    /// All the entries together: a wall of 192 pieces takes about a megabyte, by estimate.
    const LIMIT: u64 = 2 << 30;
    /// One entry: some million triangles of pieces, twice what the limit lets a part make.
    const LARGEST: u64 = 256 << 20;
    /// The [weight](Break::weight) under which a part is broken in some milliseconds: an entry would gain nothing,
    /// and it is neither looked for nor kept. About a hundred cells.
    const LEAST: f64 = 2_000.0;

    /// Whether a part is worth an entry: not one that is broken in some milliseconds, whose pieces are never kept.
    pub(super) fn is_worth(own: &Break) -> bool {
        let pieces = Pieces {
            size: own.size,
            into: own.into,
        };
        let cells = own.shapes.iter().map(|shape| shape.cell_count(pieces));
        // More are refused before anything is made: its key would be made for nothing.
        cells.sum::<f64>() <= MOST_CELLS && own.weight() >= Self::LEAST
    }

    /// Those of `folder`, for the build of Kassets that `program` tells.
    pub fn new(folder: PathBuf, program: Vec<u8>) -> Self {
        let sizes = (Self::LIMIT, Self::LARGEST);
        Self {
            store: Store::new(folder, Self::VERSION, sizes, SystemTime::now),
            program,
            reading: Mutex::new(0),
            sources: Sources::default(),
        }
    }

    /// What its pieces are made from: those of its shapes to the bit, with how their faces are put together,
    /// where they are and how they were made, the size, the way and the number of chance, how Kassets breaks
    /// them, and the mark of the faces inside. What they wear is drawn once they are read.
    fn key(&self, own: &Break) -> Vec<u8> {
        let mut key = self.program.clone();
        for number in own.key() {
            key.extend(number);
        }
        for shape in &own.shapes {
            key.extend(shape.whole_number(&self.sources));
        }
        key.extend(INSIDE.to_le_bytes());
        // Said again, without leaning on `from`, which whoever makes the break sets.
        key.extend(own.size.to_bits().to_le_bytes());
        key.extend(own.seed.to_le_bytes());
        key.push(match own.into {
            None => 0,
            Some(Form::Splinters) => 1,
        });
        key
    }

    /// Its entry, read. None for one that is not worth one. Nothing is kept for it when `go_on` says to stop, or when
    /// others are read meanwhile that leave no room for it: it is broken, which the pool counts.
    fn entry(&self, own: &Break, go_on: &dyn Fn() -> bool) -> Option<Entry> {
        if !Self::is_worth(own) || !go_on() {
            return None;
        }
        let key = self.key(own);
        let mut held = Reading(self, 0);
        let room = |size: u64| {
            let mut reading = self.reading();
            let is_room = *reading + size <= Self::LARGEST;
            if is_room {
                *reading += size;
                held.1 = size;
            }
            is_room
        };
        let bytes = self.store.find(own.of, &key, room);
        // Reading a large entry takes a while: the break that follows hears the stop at once.
        let kept = bytes
            .filter(|_| go_on())
            .and_then(|bytes| Self::read(&bytes, own, go_on));
        drop(held);
        Some(Entry { key, kept })
    }

    fn reading(&self) -> MutexGuard<'_, u64> {
        self.reading.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What an entry holds, as hostile as any file: its pieces, or the words of why it gives none, which are text
    /// and bounded, with what breaking it took and the looks that its budget had.
    fn read(bytes: &[u8], own: &Break, go_on: &dyn Fn() -> bool) -> Option<Kept> {
        let (&kind, bytes) = bytes.split_last()?;
        if kind == Self::PIECES {
            let (broken, taken, bound) = BrokenPart::from_kept(bytes, &own.shapes, INSIDE, go_on)?;
            return Some((Ok(broken), taken, bound));
        }
        let (numbers, words) = bytes.split_at_checked(32)?;
        let number = |at: usize| {
            let bytes = numbers.get(at * 8..at * 8 + 8)?;
            Some(u64::from_le_bytes(bytes.try_into().ok()?))
        };
        let taken = Budget {
            triangles: number(0)?,
            bytes: number(1)?,
            looks: number(2)?,
        };
        if kind != Self::REFUSED {
            return None;
        }
        let words = std::str::from_utf8(words).ok();
        let words = words.filter(|words| !words.is_empty() && words.len() <= Self::MOST_WORDS)?;
        Some((Err(words.to_owned()), taken, number(3)?))
    }

    /// Keeps what breaking it made, with what that took of a budget that had so many looks. A disk that is full or
    /// cannot be written keeps nothing.
    fn keep(&self, key: &[u8], own: &Break, broken: &BrokenPart, made: (&Budget, u64)) {
        if let Some(mut bytes) = broken.kept(&own.shapes, made) {
            bytes.push(Self::PIECES);
            self.store.keep(own.of, key, &bytes);
        }
    }

    /// Keeps why breaking it made nothing, the same way.
    fn keep_refused(&self, key: &[u8], own: &Break, why: &Refusal, (taken, bound): (&Budget, u64)) {
        if why.what.is_empty() || why.what.len() > Self::MOST_WORDS {
            return;
        }
        let mut bytes = Vec::new();
        for number in [taken.triangles, taken.bytes, taken.looks, bound] {
            bytes.extend(number.to_le_bytes());
        }
        bytes.extend(why.what.as_bytes());
        bytes.push(Self::REFUSED);
        self.store.keep(own.of, key, &bytes);
    }
}

/// What breaking a part made, or the words of why it made nothing, with what that took and the looks that its
/// budget had.
type Kept = (Result<BrokenPart, String>, Budget, u64);

/// The bytes of an entry that is being read, given back once it is, or once reading it panicked.
struct Reading<'k>(&'k KeptPieces, u64);

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        *self.0.reading() -= self.1;
    }
}

/// What the cache of the user holds for a break.
struct Entry {
    key: Vec<u8>,
    kept: Option<Kept>,
}

impl Entry {
    /// What breaking it with `budget` would give, when it is what is kept: what breaking it took is then taken from
    /// the budget, and from the pool of those that are broken at once.
    fn found(&mut self, budget: &mut Budget) -> Option<Result<BrokenPart, Refusal>> {
        // Taken out: what is not used is let go of before the break that follows.
        let (kept, taken, bound) = self.kept.take()?;
        // With more looks than it had, one that ran out of them would not, and its volume would be another.
        if budget.looks > bound {
            return None;
        }
        if !budget.take_again(&taken) {
            // The others that are broken at once took it: breaking it would be refused for them too, or go on
            // with what they give back meanwhile, and the pool is refused again once they end.
            let is_pooled = holds(budget, &taken);
            return is_pooled.then(|| {
                Err(Refusal {
                    what: "the others that are made at once took what is left".to_owned(),
                    over_budget: true,
                    shapes: Vec::new(),
                })
            });
        }
        Some(kept.map_err(|what| Refusal {
            what,
            over_budget: false,
            // Only its words are kept: the window, which shows the shapes, breaks without what is kept.
            shapes: Vec::new(),
        }))
    }

    /// Whether breaking it with `left` would be refused for its triangles or its memory: it goes the way the kept
    /// one went till then, as none of the looks that it asks is refused with no more than it had.
    fn is_past(&self, left: &Budget) -> bool {
        self.kept.as_ref().is_some_and(|(_, taken, bound)| {
            left.looks <= *bound && taken.looks <= left.looks && !fits(left, taken)
        })
    }
}

/// What [`Together::ahead`] broke, before it is counted.
pub struct Ahead<'b> {
    all: Vec<&'b Break>,
    /// None for one that is broken where it is counted: it went past what the others left, it was stopped, or it
    /// was not begun.
    done: Vec<Option<Done>>,
    /// Each had all of the budget: one that is made is what a break alone makes.
    is_whole: bool,
}

impl Ahead<'_> {
    /// Lets go of what was made for those after `at`, from the last, till it holds no more than `left`: what was
    /// counted, what is kept and the break of `at` are then no more than the limit and the part alone. Those are
    /// broken again in their turn.
    fn let_go(&mut self, at: usize, left: &Budget) {
        let after = self.done.iter().skip(at + 1);
        let mut held = after.fold([0, 0], |[triangles, bytes], done| match done {
            Some(Done::Made { from_pool, .. }) => [triangles + from_pool[0], bytes + from_pool[1]],
            _ => [triangles, bytes],
        });
        for done in self.done.iter_mut().skip(at + 1).rev() {
            if held[0] <= left.triangles && held[1] <= left.bytes {
                return;
            }
            if let Some(Done::Made { from_pool, .. }) = done {
                held = [held[0] - from_pool[0], held[1] - from_pool[1]];
                *done = None;
            }
        }
    }
}

/// One that was broken ahead.
enum Done {
    Made {
        /// Never refused for triangles or memory.
        made: Result<(BrokenPart, Drawn), Refusal>,
        taken: Budget,
        /// It was taken from the cache of the user.
        found: bool,
        /// The triangles and the bytes that it holds of the pool.
        from_pool: [u64; 2],
    },
    /// Refused with all of the budget, while the pool had enough: it is too much alone. `looks` is what it took.
    Heavy { why: Refusal, looks: u64 },
}

/// How long the thread that deals them out waits at most before it asks whether to go on.
const ASKED: Duration = Duration::from_millis(100);

/// The stack of each thread, as that of a main thread, where the same parts are broken.
const STACK: usize = 8 << 20;

/// Breaks dealt out to threads.
struct Dealing<'a, 'b> {
    all: &'a [&'b Break],
    /// How long each takes, by [`Break::weight`].
    weights: Vec<f64>,
    state: Mutex<Dealt>,
    /// Told each time one ends.
    ended: Condvar,
    done: Mutex<Vec<Option<Done>>>,
    /// The bound is the whole budget.
    is_whole: bool,
    /// What each may take: all that is left, the most that it may take where it is counted. Fewer looks would make
    /// other pieces, and the triangles and the memory only refuse.
    bound: Budget,
    /// The triangles and the memory that all of them take together, those that are kept included: no more than
    /// what is left. One that it refuses is begun again once, then broken again where it is counted.
    pool: Arc<Pool>,
    kept: Option<&'a KeptPieces>,
    most: usize,
    spare: &'a (dyn Fn() -> Option<Core> + Sync),
    stopped: AtomicBool,
    /// How many times the other threads asked whether to go on, since the first one last did.
    asked: AtomicUsize,
    panicked: Panicked,
}

struct Dealt {
    /// Those that are not begun, the next one last.
    next: Vec<usize>,
    /// Those that the pool has not enough for while others run, and those it refused once: they are looked at
    /// again when one gives back what it took.
    later: Vec<usize>,
    /// Those that were begun again once: the pool refused them, or what they made was given back to it.
    again: Vec<bool>,
    /// The pool refused one: the limit is likely past, and the parts before it are of more use than those after.
    in_order: bool,
    /// Those that were refused with the whole budget while the pool had enough: they are too much alone.
    heavy: Vec<usize>,
    /// The last that may be counted: past it, more parts are too much alone than are looked at.
    last: usize,
    running: usize,
    /// The threads besides the first one.
    helpers: usize,
}

/// One that is being broken: it ends when this is dropped, a panic too, so that the first thread does not wait for
/// ever.
struct Running<'d, 'a, 'b>(&'d Dealing<'a, 'b>);

impl Drop for Running<'_, '_, '_> {
    fn drop(&mut self) {
        self.0.lock().running -= 1;
        self.0.ended.notify_all();
    }
}

/// A thread beside the first one: it is no longer counted once this is dropped, so that another may take its place.
struct Helper<'d, 'a, 'b>(&'d Dealing<'a, 'b>);

impl Drop for Helper<'_, '_, '_> {
    fn drop(&mut self) {
        self.0.lock().helpers -= 1;
    }
}

impl Dealing<'_, '_> {
    fn lock(&self) -> MutexGuard<'_, Dealt> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Breaks the next one till none is left, with one more thread for each core that is spare meanwhile.
    fn work<'s>(&'s self, scope: &'s Scope<'s, '_>, go_on: &dyn Fn() -> bool) {
        while let Some(at) = self.begun() {
            let running = Running(self);
            self.more(scope);
            let mut budget = self.bound.clone();
            let kept = self.kept;
            let drawn = || self.all[at].drawn_kept(&mut budget, go_on, kept);
            let ((made, found), from) = pooled(&self.pool, drawn);
            let taken = less(&self.bound, &budget);
            let is_stopped = self.stopped.load(Ordering::Relaxed);
            let is_refused = matches!(&made, Err(why) if why.over_budget);
            if is_stopped || is_refused {
                self.pool.give(from.taken);
            }
            let is_heavy = is_refused && !from.is_short && self.is_whole && !is_stopped;
            let done = match made {
                _ if is_stopped => None,
                Err(why) if is_heavy => Some(Done::Heavy {
                    why,
                    looks: taken.looks,
                }),
                _ if is_refused => None,
                made => Some(Done::Made {
                    made,
                    taken,
                    found,
                    from_pool: from.taken,
                }),
            };
            self.done.lock().unwrap_or_else(PoisonError::into_inner)[at] = done;
            drop(running);
            let mut state = self.lock();
            if is_stopped || is_refused {
                self.given(&mut state);
            }
            if is_heavy {
                Self::heavy(&mut state, at);
            } else if is_refused && from.is_short && !is_stopped {
                self.short(&mut state, at);
            }
            drop(state);
            self.ended.notify_all();
        }
    }

    /// Puts back those that waited for the pool, as something was given back to it.
    fn given(&self, state: &mut Dealt) {
        let later = mem::take(&mut state.later);
        state.next.extend(later);
        self.sorted(state);
    }

    /// Notes one that is too much alone: the count ends at the one past those that are looked at, and nothing
    /// after it is begun.
    fn heavy(state: &mut Dealt, at: usize) {
        state.heavy.push(at);
        let most = Together::MOST_HEAVY as usize;
        if state.heavy.len() > most {
            state.heavy.sort_unstable();
            state.last = state.heavy[most];
        }
    }

    /// Puts back one that the pool refused, as the others took what is left: once, when something is given back
    /// to the pool, or never. The limit is then likely past: the others are begun in their order, and what was made
    /// for those after it is given back, to be made again once those before it are.
    fn short(&self, state: &mut Dealt, at: usize) {
        let mut is_given = false;
        state.in_order = true;
        let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        for (after, its) in done.iter_mut().enumerate().skip(at + 1) {
            // Begun twice at most, as any other.
            if state.again[after] {
                continue;
            }
            if let Some(Done::Made { from_pool, .. }) = its {
                self.pool.give(*from_pool);
                *its = None;
                state.again[after] = true;
                state.next.push(after);
                is_given = true;
            }
        }
        drop(done);
        if is_given {
            self.given(state);
        }
        if !state.again[at] {
            state.again[at] = true;
            match (is_given, state.running) {
                (true, _) => state.next.push(at),
                (false, 0) => {}
                (false, _) => state.later.push(at),
            }
        }
        self.sorted(state);
    }

    /// Puts those that are not begun in the order they are begun: the longest first, and of those that are as
    /// long, the first, as a part that comes after the one that goes past the limit is of no use; once the pool
    /// refused one, in their order.
    fn sorted(&self, state: &mut Dealt) {
        let weights = &self.weights;
        match state.in_order {
            true => state.next.sort_unstable_by(|one, other| other.cmp(one)),
            false => state.next.sort_by(|&one, &other| {
                weights[one]
                    .total_cmp(&weights[other])
                    .then(other.cmp(&one))
            }),
        }
    }

    /// Does `work`, and stops the others when it panics: the panic goes on once they end.
    fn work_or_stop(&self, work: impl FnOnce()) {
        if self.panicked.caught(work).is_none() {
            self.stopped.store(true, Ordering::Relaxed);
        }
    }

    /// The next one, once it is counted as running. None when none is left, or it was stopped. One whose faces
    /// alone are more than what the others left waits while they run, and is not begun once none does; one past
    /// the last that may be counted is not begun.
    fn begun(&self) -> Option<usize> {
        let mut state = self.lock();
        while !self.stopped.load(Ordering::Relaxed) {
            let at = state.next.pop()?;
            if at > state.last {
                continue;
            }
            let least = self.all[at].shapes.iter().map(Solid::triangle_count);
            // It waits for what the others give back, while something runs that may.
            if self.pool.triangles() < least.sum::<usize>() as u64 {
                if state.running > 0 {
                    state.later.push(at);
                }
                continue;
            }
            state.running += 1;
            return Some(at);
        }
        None
    }

    /// A thread for each core that is spare, while some are not begun.
    fn more<'s>(&'s self, scope: &'s Scope<'s, '_>) {
        loop {
            let core = {
                let mut state = self.lock();
                let core = match !state.next.is_empty() && state.helpers + 1 < self.most {
                    true => (self.spare)(),
                    false => None,
                };
                let Some(core) = core else {
                    return;
                };
                state.helpers += 1;
                core
            };
            if !self.help(scope, core) {
                return;
            }
        }
    }

    /// A thread on `core` that breaks beside this one, counted among the helpers already. False when it does not
    /// begin.
    fn help<'s>(&'s self, scope: &'s Scope<'s, '_>, core: Core) -> bool {
        let builder = thread::Builder::new()
            .name("pieces".into())
            .stack_size(STACK);
        // Its core and its count are given back with it, when it does not begin too.
        let helper = Helper(self);
        let helps = move || {
            let (_core, _helper) = (core, helper);
            self.work_or_stop(|| self.work(scope, &|| self.asks()));
        };
        builder.spawn_scoped(scope, helps).is_ok()
    }

    /// Whether to go on, on a thread that cannot ask: the first one asks for it.
    fn asks(&self) -> bool {
        self.asked.fetch_add(1, Ordering::Relaxed);
        !self.stopped.load(Ordering::Relaxed)
    }

    /// Breaks with the others till all that is begun ends, asking `go_on` all along: those that wait may be put
    /// back when one ends.
    fn wait<'s>(&'s self, scope: &'s Scope<'s, '_>, go_on: &dyn Fn() -> bool) {
        loop {
            self.work_or_stop(|| self.work(scope, go_on));
            loop {
                let state = self.lock();
                if !state.next.is_empty() && !self.stopped.load(Ordering::Relaxed) {
                    break;
                }
                if state.running == 0 {
                    return;
                }
                let waited = self.ended.wait_timeout(state, ASKED);
                drop(waited.unwrap_or_else(PoisonError::into_inner));
                go_on();
            }
        }
    }
}

/// How a part is broken, or why it is not. None when nothing asks for it. `id` is its identity in its output,
/// `changed` what [`changed_in`] says, and `is_folded` whether the output is in a mirror that is itself.
pub(super) fn broken_as(
    (model, made_of): (&Model, &MadeOf),
    part: usize,
    id: &str,
    changed: Option<String>,
    is_folded: impl FnOnce() -> bool,
) -> Option<Result<Break, String>> {
    if let Some(why) = made_of.not_broken.get(part).copied().flatten() {
        return Some(Err(why.to_string()));
    }
    let breakable = made_of.breakable.get(part)?.as_ref()?;
    let matter = made_of.matter(part)?;
    let pieces = matter.breaks_into()?;
    if let Some(changed) = changed {
        return Some(Err(changed));
    }
    // The plain one is taken in its place once it is there: the two have the same pieces.
    let is_folded = is_folded();
    let shapes = breakable.shapes.iter().map(|own| match is_folded {
        true => own.shape.mirrored(Axis::X),
        false => own.shape.clone(),
    });
    let shapes: Vec<Solid> = shapes.collect();
    let seed = seed_of(matter.seed.unwrap_or_default(), id);
    let script = made_of.script_around(model, part);
    let script = script.map(|it| it.as_os_str().as_bytes());
    Some(Ok(Break {
        from: BrokenPart::made_from(&shapes, pieces, seed),
        of: user_cache::number_of(&[script.unwrap_or_default(), id.as_bytes()]),
        breakable: Arc::clone(breakable),
        shapes,
        size: pieces.size,
        into: pieces.into,
        seed,
    }))
}

/// What a variant changes of a part that its pieces cannot show, and what to do. `materials` are those of the
/// model that the part wears. None when they can show all.
pub(super) fn changed_in(
    looks: &Looks,
    part: usize,
    mut materials: impl Iterator<Item = Option<usize>>,
    model: &Model,
) -> Option<String> {
    materials.find_map(|material| {
        let look = looks.of(Piece { part, material });
        let on = || match material {
            Some(at) => format!("the material {}", quoted(&model.materials[at].name)),
            None => "its faces without a material".to_owned(),
        };
        if look.hidden {
            return Some(format!(
                "a variant hides {}, and the pieces would show it. Give what is hidden its own part",
                on()
            ));
        }
        look.texture.is_some().then(|| {
            format!(
                "a variant puts a texture on {}, and the pieces would not show it. Give the texture in the \
                 script, or a colour in the variant",
                on()
            )
        })
    })
}

/// Whether a part that has faces shows none, as a variant hides each of the materials that it wears: it is not
/// there, and nothing is to be said of it.
pub(crate) fn is_gone(
    looks: &Looks,
    part: usize,
    materials: impl Iterator<Item = Option<usize>>,
) -> bool {
    let mut materials = materials.peekable();
    materials.peek().is_some()
        && materials.all(|material| looks.of(Piece { part, material }).hidden)
}

/// Whether an output may be its own mirror, whatever its shapes are. `parts` are those that it shows, by their
/// places in the whole model.
pub(super) fn may_be_its_own_mirror(
    source: &Source,
    made_of: &MadeOf,
    mut parts: impl Iterator<Item = usize>,
) -> bool {
    // A mirror may exchange the ends of a line whose shape is the same.
    source.motions == 0 && !parts.any(|part| made_of.is_rope(part))
}

/// Whether nothing tells an output from its mirror: neither its shapes, nor the places in it. `worn` are its
/// materials, each with whether it wears a picture, and `is_so` says the same of what a part of it places.
pub(super) fn is_symmetric(
    model: &Model,
    worn: &[(String, bool)],
    mut is_so: impl FnMut(usize) -> bool,
) -> bool {
    let worn = worn_of(worn);
    let mut parts = model.parts.iter().enumerate();
    parts.all(|(at, part)| flipped(part.local) == part.local && is_so(at))
        && shapes(model).all(|mesh| is_own_mirror(mesh, &worn))
}

/// What the parts of a model that a script made break into, as [a build](super) breaks them.
#[derive(Clone, Debug)]
pub struct Breaks {
    /// For each part: its break, or why it is not broken. None when nothing asks for it, and for one that is
    /// hidden.
    pub parts: Vec<Option<Result<OfPart, String>>>,
    /// Each once: the parts that share one have the same pieces to the last bit.
    pub breaks: Vec<Break>,
    /// For each part, the one that is the root of its output: each output of a build has a limit of its own.
    pub outputs: Vec<usize>,
}

/// The break of a part.
#[derive(Clone, Debug)]
pub struct OfPart {
    /// Its place among [`Breaks::breaks`].
    pub at: usize,
    /// What its own faces wear: a wall that is painted otherwise breaks alike.
    pub breakable: Arc<Breakable>,
}

impl Breaks {
    /// Finds them, and breaks nothing. `made_of` holds the shapes, which a run gives when it is asked:
    /// see [`MadeOf::breakable`]. `looks` is what the parts of this very model look like. `go_on` is asked for
    /// each part, whose shape is hashed whole: false gives [`EngineError::Stopped`].
    pub fn of(
        model: &Model,
        made_of: &MadeOf,
        looks: &Looks,
        folder: &Folder,
        go_on: &dyn Fn() -> bool,
    ) -> Result<Self, EngineError> {
        let identities = identities_of(model, made_of)?;
        let mut mirrors = Mirrors::new(model, made_of, folder);
        let mut all = Self {
            parts: Vec::with_capacity(model.parts.len()),
            breaks: Vec::new(),
            outputs: Vec::with_capacity(model.parts.len()),
        };
        let mut known = HashMap::new();
        for (at, part) in model.parts.iter().enumerate() {
            if !go_on() {
                return Err(EngineError::Stopped);
            }
            let holder = part.parent.filter(|_| !is_occurrence(model, made_of, at));
            let root = holder.map_or(at, |holder| all.outputs[holder]);
            all.outputs.push(root);
            if looks.hides(at) {
                all.parts.push(None);
                continue;
            }
            let id = match root == at {
                true => "",
                false => identities[at].as_str(),
            };
            let surfaces = part.mesh.map(|mesh| &model.meshes[mesh].surfaces);
            let surfaces = surfaces.into_iter().flatten();
            let surfaces = surfaces.filter(|surface| !surface.triangles.is_empty());
            let materials = surfaces.map(|surface| surface.material);
            if is_gone(looks, at, materials.clone()) {
                all.parts.push(None);
                continue;
            }
            let changed = changed_in(looks, at, materials, model);
            let own = broken_as((model, made_of), at, id, changed, || {
                mirrors.is_folded(root)
            });
            all.parts.push(own.map(|own| {
                let own = own?;
                let next = all.breaks.len();
                let place = *known.entry(own.key()).or_insert(next);
                let breakable = Arc::clone(&own.breakable);
                if place == next {
                    all.breaks.push(own);
                }
                Ok(OfPart {
                    at: place,
                    breakable,
                })
            }));
        }
        Ok(all)
    }
}

/// The occurrences of a model that are in a mirror.
struct Mirrors<'a> {
    model: &'a Model,
    made_of: &'a MadeOf,
    folder: &'a Folder,
    /// That of the project.
    root: &'a Path,
    /// For each part, whether a variant that is placed may change it, or something in it.
    is_dressed: Vec<bool>,
    /// Whether an occurrence is its own mirror, by its number.
    known: HashMap<String, bool>,
    /// The same, by its root: all the parts that it holds ask.
    by_root: HashMap<usize, bool>,
    /// How many occurrences were looked at.
    #[cfg(test)]
    looked_at: usize,
}

impl<'a> Mirrors<'a> {
    fn new(model: &'a Model, made_of: &'a MadeOf, folder: &'a Folder) -> Self {
        Self {
            model,
            made_of,
            folder,
            root: project::root_of(folder),
            is_dressed: dressed(model),
            known: HashMap::new(),
            by_root: HashMap::new(),
            #[cfg(test)]
            looked_at: 0,
        }
    }

    /// Whether the output of an occurrence is the plain one, though it is placed in a mirror.
    fn is_folded(&mut self, at: usize) -> bool {
        self.made_of.is_in_a_mirror(at) && self.is_symmetric(at)
    }

    fn is_symmetric(&mut self, at: usize) -> bool {
        if let Some(&known) = self.by_root.get(&at) {
            return known;
        }
        #[cfg(test)]
        {
            self.looked_at += 1;
        }
        let is_symmetric = self.looked_at_once(at);
        self.by_root.insert(at, is_symmetric);
        is_symmetric
    }

    fn looked_at_once(&mut self, at: usize) -> bool {
        let number = (!self.is_dressed[at]).then(|| number_of(self.model, self.made_of, at));
        if let Some(&known) = number.as_ref().and_then(|number| self.known.get(number)) {
            return known;
        }
        // One that cannot be said has no build either.
        let is_symmetric = self.compared(at).unwrap_or(false);
        if let Some(number) = number {
            self.known.insert(number, is_symmetric);
        }
        is_symmetric
    }

    /// None when its output cannot be said.
    fn compared(&mut self, at: usize) -> Option<bool> {
        let (model, made_of) = (self.model, self.made_of);
        let ranks = made_of.parts.get(at)?.as_ref()?;
        let source = made_of.sources.get(*ranks.first()?)?;
        let cut = cut(model, made_of, at, "");
        let looks = Places::of(&cut.model).looks(&Changes::default());
        let seen = as_seen(&cut.model, &looks, self.folder, &Limits::default()).ok()?;
        let mut whole = vec![at; seen.model.parts.len()];
        for (before, now) in seen.became.iter().enumerate() {
            if let Some(now) = now {
                whole[*now] = cut.parts[before];
            }
        }
        if !may_be_its_own_mirror(source, made_of, whole.iter().copied()) {
            return Some(false);
        }
        let mut images = Images::new(&seen.model);
        let mut worn = Vec::with_capacity(seen.origins.len());
        for (index, origin) in seen.origins.iter().enumerate() {
            let whole = origin.of.map(|material| cut.materials[material]);
            let id = whole.map(|whole| made_of.material_identity(model, whole, self.root));
            let id = id.unwrap_or_default();
            let known = described(&mut images, (&seen.model, index), (&id, &id), self.root).ok()?;
            let is_pictured = known.laid.is_some() || seen.model.materials[index].is_apart;
            worn.push((id, is_pictured));
        }
        Some(is_symmetric(&seen.model, &worn, |part| {
            let placed = whole[part];
            placed == at || !is_occurrence(model, made_of, placed) || self.is_symmetric(placed)
        }))
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat4;

    use std::fs;
    use std::ptr;
    use std::sync::LazyLock;
    use std::time::Instant;

    use super::*;
    use crate::matters::Painted;
    use crate::model::Part;
    use crate::solids::{Bit, Detail, PartPiece, Sign, cuboid, turned};

    /// How many times each break that a test counts was made, by its place in memory, where the test that holds it
    /// keeps it. Those of the other tests are not counted, nor held up.
    static BROKEN: LazyLock<Mutex<HashMap<usize, usize>>> = LazyLock::new(Mutex::default);

    pub(super) fn count(own: &Break) {
        let at = ptr::from_ref(own) as usize;
        let mut broken = BROKEN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = broken.get_mut(&at) {
            *count += 1;
        }
    }

    /// How many times each of these was made since this was last asked of it: the first time, they begin to be
    /// counted.
    fn breaks(all: &[Break]) -> Vec<usize> {
        let mut broken = BROKEN.lock().unwrap_or_else(PoisonError::into_inner);
        let each = all.iter().map(|own| {
            let at = ptr::from_ref(own) as usize;
            broken.insert(at, 0).unwrap_or(0)
        });
        each.collect()
    }

    /// A cube of a metre, in pieces of this size.
    fn cube(size: f64) -> Break {
        let shape = cuboid([1.0; 3], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
        broken_into(shape, size.into())
    }

    fn broken_into(shape: Solid, pieces: Pieces) -> Break {
        let Pieces { size, into } = pieces;
        Break {
            breakable: Arc::new(Breakable {
                shapes: vec![Painted {
                    shape: shape.clone(),
                    faces: Vec::new(),
                    paint: None,
                }],
                inside: None,
            }),
            from: shape.broken_from(pieces, 1),
            of: 0,
            shapes: vec![shape],
            size,
            into,
            seed: 1,
        }
    }

    /// As much as so many of these take.
    fn enough_for(count: u64, own: &Break) -> Budget {
        let (whole, mut left) = (Budget::default(), Budget::default());
        own.drawn(&mut left, &|| true).unwrap();
        Budget {
            triangles: (whole.triangles - left.triangles) * count,
            bytes: (whole.bytes - left.bytes) * count,
            ..whole
        }
    }

    /// A part in pieces, each of bits given as their shapes and volumes.
    fn in_pieces(pieces: &[&[(u32, f64)]]) -> BrokenPart {
        let shape = cuboid([0.1; 3], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
        let pieces = pieces.iter().map(|bits| PartPiece {
            bits: bits
                .iter()
                .map(|&(of, volume)| Bit {
                    of,
                    shape: shape.clone(),
                    volume,
                    inside: Vec::new(),
                })
                .collect(),
            envelope: Surface::default(),
            volume: bits.iter().map(|&(_, volume)| volume).sum(),
            centre: [0.0; 3],
        });
        let pieces = pieces.collect();
        BrokenPart {
            pieces,
            contacts: Vec::new(),
        }
    }

    #[test]
    fn a_wall_of_one_shape_is_never_said_to_hardly_break() {
        // A bit too small went with the piece that is most of it.
        let wall = in_pieces(&[&[(0, 0.3), (0, 0.5)], &[(0, 0.1)], &[(0, 0.1)]]);
        assert_eq!(hardly_breaks(&wall), None);
        // Both sides of its hollow are one piece, as an envelope has none.
        let hollow = in_pieces(&[&[(0, 0.45), (0, 0.45)], &[(0, 0.1)]]);
        assert_eq!(hardly_breaks(&hollow), None);
        // Two shapes that are one piece together, and none of them alone.
        let through = in_pieces(&[&[(0, 0.45), (1, 0.45)], &[(1, 0.1)]]);
        let said = "breaks into 2 pieces, but one is 90% of it: 2 of its shapes go through each other. Make them touch, or give each a part of its own";
        assert_eq!(hardly_breaks(&through).as_deref(), Some(said));
        // One of them is most of it whatever is done.
        let whole = in_pieces(&[&[(0, 0.6), (1, 0.3)], &[(1, 0.1)]]);
        assert_eq!(hardly_breaks(&whole), None);
    }

    #[test]
    fn one_shape_in_several_bits_that_is_most_of_it_is_not_said_to_hardly_break() {
        // Its bits are most of it together: the joining left them apart, and touching would not part them.
        let beam = in_pieces(&[&[(0, 0.3), (0, 0.3), (1, 0.3)], &[(1, 0.1)]]);
        assert_eq!(hardly_breaks(&beam), None);
    }

    #[test]
    fn a_piece_of_a_little_more_than_half_is_never_said_to_be_half() {
        let through = in_pieces(&[&[(0, 0.252), (1, 0.252)], &[(1, 0.496)]]);
        let said = hardly_breaks(&through).unwrap_or_default();
        assert!(said.contains("but one is 51% of it"), "{said}");
    }

    #[test]
    fn how_many_parts_fit_is_said_of_one_and_of_several() {
        for (done, wanted) in [
            (1, "1 of its 3 parts fits in the 2,000,000 triangles"),
            (2, "2 of its 3 parts fit in the 2,000,000 triangles"),
        ] {
            let said = too_much(done, 3);
            assert!(said.starts_with(wanted), "{said}");
        }
    }

    #[test]
    fn a_part_that_is_too_much_alone_takes_nothing_from_the_others() {
        let (light, heavy) = (cube(0.5), cube(0.2));
        let whole = enough_for(2, &light);
        let go_on = || true;
        let is_alone = |found: Result<BrokenPart, Unbroken>| matches!(found, Err(Unbroken::Alone(why)) if why.over_budget);
        let mut together = Together::new(whole.clone());
        // The first, and after another one: it is the same part.
        assert!(is_alone(together.pieces(&heavy, &go_on)));
        assert!(together.pieces(&light, &go_on).is_ok());
        assert!(is_alone(together.pieces(&heavy, &go_on)));
        assert!(together.pieces(&light, &go_on).is_ok());
        // This one is as light as those before it: it is all of them that are too much.
        let third = together.pieces(&light, &go_on);
        assert!(matches!(third, Err(Unbroken::Together)));

        // They are not looked at for ever.
        let mut together = Together::new(whole);
        for _ in 0..Together::MOST_HEAVY {
            assert!(is_alone(together.pieces(&heavy, &go_on)));
        }
        let last = together.pieces(&heavy, &go_on);
        assert!(
            matches!(last, Err(Unbroken::Heavy(why)) if why.what.starts_with("8 of the parts"))
        );
    }

    #[test]
    fn what_is_kept_takes_its_part_of_the_limit_again() {
        let (light, heavy) = (cube(0.5), cube(0.2));
        let go_on = || true;
        let mut together = Together::new(enough_for(2, &light));
        let taken = |together: &mut Together, own: &Break| {
            let before = together.clone();
            let is_broken = together.pieces(own, &go_on).is_ok();
            (is_broken, together.since(&before))
        };
        let (is_broken, of_light) = taken(&mut together, &light);
        assert!(is_broken && !of_light.is_heavy);
        // The second takes all that is left, as if it was broken.
        assert!(together.again(&of_light));
        assert!(!together.again(&of_light));
        let third = together.pieces(&light, &go_on);
        assert!(matches!(third, Err(Unbroken::Together)));

        // One that is too much alone takes nothing, and is counted.
        let mut together = Together::new(enough_for(2, &light));
        let (is_broken, of_heavy) = taken(&mut together, &heavy);
        assert!(!is_broken && of_heavy.is_heavy);
        for _ in 1..Together::MOST_HEAVY {
            assert!(together.again(&of_heavy));
        }
        assert!(!together.again(&of_heavy));
        assert!(together.again(&of_light) && together.again(&of_light));
    }

    #[test]
    fn a_shape_that_is_too_heavy_is_said_and_not_its_pieces() {
        let own = cube(0.5);
        let refused = |triangles: u64| {
            let whole = Budget {
                triangles,
                ..Budget::default()
            };
            match Together::new(whole).pieces(&own, &|| true) {
                Err(Unbroken::Alone(why)) if why.over_budget => why.what,
                other => panic!("{other:?}"),
            }
        };
        // It has twelve triangles: whatever the size of its pieces, most of these go for them.
        let why = refused(24);
        assert!(why.starts_with("its shape has 12 triangles"), "{why}");
        assert!(
            why.contains("up to 24") && why.contains(":divided"),
            "{why}"
        );
        assert!(!refused(25).contains("its shape"));
    }

    #[test]
    fn one_piece_is_no_break() {
        let whole = cube(3.0);
        let shape = &whole.shapes[0];
        assert!(shape.stays_whole(3.0) && !shape.stays_whole(0.5));
        // Whoever breaks it without having looked is told too.
        let Err(Unbroken::Alone(why)) = Together::default().pieces(&whole, &|| true) else {
            panic!("it is broken");
        };
        assert!(!why.over_budget && why.what.starts_with("pieces of 3 m are too large"));
    }

    /// A long pole on a disc: in two cells along it, one of which has some of the pole alone.
    #[test]
    fn what_stays_in_one_says_what_it_was_asked() {
        let line = [
            [0.0, 0.0, 0.0],
            [0.2, 0.0, 0.0],
            [0.2, 0.3, 0.0],
            [0.005, 0.3, 0.0],
            [0.005, 9.0, 0.0],
            [0.0, 9.0, 0.0],
        ];
        let pole = turned(&line, Some(8.0), Detail::Fine, &mut Budget::default()).unwrap();
        for (into, size, says) in [
            (None, 5.0, "in pieces of 5 m, what would come off"),
            (
                Some(Form::Splinters),
                0.5,
                "in splinters of 0.5 m, what would come off",
            ),
        ] {
            let asked = Pieces { size, into };
            assert!(!pole.stays_whole(asked), "{asked:?}");
            let one = broken_into(pole.clone(), asked);
            let Err(Unbroken::Alone(why)) = Together::default().pieces(&one, &|| true) else {
                panic!("it is broken: {asked:?}");
            };
            assert!(why.what.starts_with(says), "{}", why.what);
        }
    }

    /// Each two of them would be clipped by each other: eighty thousand pairs.
    #[test]
    fn shapes_at_one_place_are_refused_in_time() {
        let line = [[0.1, 0.0, 0.0], [0.1, 1.0, 0.0]];
        let rod = turned(&line, Some(70.0), Detail::Light, &mut Budget::default()).unwrap();
        let one = broken_into(rod.clone(), Pieces::from(5.0));
        let heap = Break {
            breakable: Arc::new(Breakable {
                shapes: vec![one.breakable.shapes[0].clone(); 400],
                inside: None,
            }),
            shapes: vec![rod; 400],
            ..one
        };
        let start = Instant::now();
        // Without a count of what it takes, it is stopped here.
        let go_on = || start.elapsed().as_secs() < 90;
        // Few shapes and a small part of what is allowed: a slow machine takes more than that time for all of it.
        let mut together = Together::new(Budget {
            looks: 1_000_000,
            ..Budget::default()
        });
        let Err(Unbroken::Alone(why)) = together.pieces(&heap, &go_on) else {
            panic!("it is refused, and by no clock");
        };
        let wanted = "it takes too long to part its 400 pieces from each other, as too many of them are at one place: ";
        assert!(why.over_budget && why.what.starts_with(wanted), "{why}");
        // The others are broken all the same, as if it had not been there.
        assert!(together.pieces(&cube(0.5), &|| true).is_ok());
        assert_eq!(together.heavy, 1);
    }

    #[test]
    fn what_is_broken_together_can_be_stopped() {
        let stopped = Together::default().pieces(&cube(0.5), &|| false);
        assert!(matches!(stopped, Err(Unbroken::Stopped)));
    }

    #[test]
    fn what_the_pieces_draw_can_be_stopped() {
        let own = cube(0.5);
        let asked = std::cell::Cell::new(0_usize);
        let count = || {
            asked.set(asked.get() + 1);
            true
        };
        let shape = &own.shapes[0];
        shape
            .broken_while(own.size, own.seed, INSIDE, &mut Budget::default(), &count)
            .unwrap();
        // The pieces are made, and nothing of them is drawn.
        let left = std::cell::Cell::new(asked.get());
        let stopped = Together::default().pieces(&own, &|| {
            let goes_on = left.get() > 0;
            left.set(left.get().saturating_sub(1));
            goes_on
        });
        assert!(matches!(stopped, Err(Unbroken::Stopped)));
    }

    #[test]
    fn looking_for_what_breaks_can_be_stopped() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let model = Model {
            parts: vec![Part {
                name: "crate".to_owned(),
                rank: 1,
                parent: None,
                local: Mat4::IDENTITY,
                world: Mat4::IDENTITY,
                mesh: None,
                volume: None,
            }],
            ..Model::default()
        };
        let looks = Places::of(&model).looks(&Changes::default());
        let found =
            |go_on: bool| Breaks::of(&model, &MadeOf::default(), &looks, &folder, &|| go_on);
        assert_eq!(found(true).unwrap().parts.len(), 1);
        assert!(matches!(found(false), Err(EngineError::Stopped)));
    }

    #[test]
    fn an_occurrence_in_a_mirror_is_looked_at_once() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let model = Model {
            parts: vec![Part {
                name: "gate".to_owned(),
                rank: 1,
                parent: None,
                local: Mat4::IDENTITY,
                world: Mat4::IDENTITY,
                mesh: None,
                volume: None,
            }],
            ..Model::default()
        };
        let made_of = MadeOf {
            mirrored: vec![true],
            made_mirrored: vec![false],
            ..MadeOf::default()
        };
        let mut mirrors = Mirrors::new(&model, &made_of, &folder);
        // As each of the parts that it holds does.
        for _ in 0..3 {
            assert!(!mirrors.is_folded(0));
        }
        assert_eq!(mirrors.looked_at, 1);
    }

    /// A part of these shapes, in pieces of this size, by this number of chance.
    fn part_of(shapes: Vec<Solid>, size: f64, seed: u64) -> Break {
        let pieces = Pieces::from(size);
        let painted = shapes.iter().map(|shape| Painted {
            shape: shape.clone(),
            faces: Vec::new(),
            paint: None,
        });
        Break {
            breakable: Arc::new(Breakable {
                shapes: painted.collect(),
                inside: None,
            }),
            from: BrokenPart::made_from(&shapes, pieces, seed),
            of: 0,
            shapes,
            size,
            into: None,
            seed,
        }
    }

    fn block(sides: [f64; 3]) -> Solid {
        cuboid(sides, 0.0, Detail::Fine, &mut Budget::default()).unwrap()
    }

    /// What breaking them says, counted in their order once they are broken ahead on so many threads, till one
    /// ends it, and what is left then.
    fn counted(whole: &Budget, all: &[Break], count: usize) -> Vec<String> {
        counted_by(Together::new(whole.clone()), all, count)
    }

    /// The same, from `together`.
    fn counted_by(together: Together, all: &[Break], count: usize) -> Vec<String> {
        counted_then(together, all, count, || ())
    }

    /// The same, with how many times each was broken ahead, and then where it is counted.
    fn counted_each(
        whole: &Budget,
        all: &[Break],
        count: usize,
    ) -> (Vec<String>, Vec<usize>, Vec<usize>) {
        breaks(all);
        let mut ahead = Vec::new();
        let said = counted_then(Together::new(whole.clone()), all, count, || {
            ahead = breaks(all);
        });
        (said, ahead, breaks(all))
    }

    /// The same as [`counted_by`], doing `then` once they are broken ahead.
    fn counted_then(
        mut together: Together,
        all: &[Break],
        count: usize,
        then: impl FnOnce(),
    ) -> Vec<String> {
        let given = AtomicUsize::new(1);
        let spare = || (given.fetch_add(1, Ordering::Relaxed) < count).then(threads::uncounted);
        let go_on = || true;
        let mut ahead = together.ahead_on(all.iter().collect(), &go_on, count, &spare);
        then();
        // Not all of them go past what they may take ahead, to be broken again where they are counted.
        let kept = ahead.done.iter().flatten().count();
        assert!(count == 1 || kept > 0, "{kept}");
        // What is kept ahead is no more than the limit: the pool held it.
        let held = ahead.done.iter().flatten().map(|done| match done {
            Done::Made { from_pool, .. } => *from_pool,
            Done::Heavy { .. } => [0, 0],
        });
        let held = held.fold([0, 0], |[triangles, bytes], [its_triangles, its_bytes]| {
            [triangles + its_triangles, bytes + its_bytes]
        });
        assert!(
            held[0] <= together.whole.triangles && held[1] <= together.whole.bytes,
            "{held:?}"
        );
        let mut said = Vec::new();
        for at in 0..all.len() {
            let made = together.drawn_ahead(&mut ahead, at, &go_on);
            let is_end = matches!(
                made,
                Err(Unbroken::Together | Unbroken::Heavy(_) | Unbroken::Stopped)
            );
            said.push(format!("{made:?}"));
            if is_end {
                break;
            }
        }
        // How many were taken from a cache is no part of what is said.
        together.found = 0;
        said.push(format!("{together:?}"));
        said
    }

    #[test]
    fn what_is_broken_ahead_is_what_is_broken_one_after_the_other() {
        // Walls that each break their own way, and a crate whose boards go through its battens, which takes looks.
        let mut all: Vec<Break> = (1..=9_u32)
            .map(|at| {
                let wall = block([0.5 + f64::from(at) * 0.2, 1.0, 0.2]);
                part_of(vec![wall], 0.25, u64::from(at))
            })
            .collect();
        let batten = block([0.1, 1.0, 1.0]);
        let battens = [-0.3, 0.3].map(|x| batten.moved([x, 0.0, 0.0]).unwrap());
        let shapes = [vec![block([1.0, 0.1, 1.0])], battens.to_vec()].concat();
        all.push(part_of(shapes, 0.3, 10));
        let whole = Budget::default();
        // One thread breaks each where it is counted, as before.
        let one = counted(&whole, &all, 1);
        let broken = one.iter().filter(|said| said.starts_with("Ok(")).count();
        assert!(broken >= 9, "{one:#?}");
        for _ in 0..3 {
            assert!(counted(&whole, &all, 8) == one);
        }
    }

    #[test]
    fn what_is_too_much_ahead_is_what_is_too_much_one_after_the_other() {
        let (light, heavy) = (cube(0.5), cube(0.2));
        // Enough for ten, which eight threads take from together.
        let whole = enough_for(10, &light);
        let mut all = vec![light.clone(), heavy];
        all.extend(vec![light; 11]);
        let one = counted(&whole, &all, 1);
        let is_heavy = one[1].starts_with("Err(Alone(") && one[1].contains("over_budget: true");
        assert!(is_heavy, "{}", one[1]);
        // Ten fit, the heavy one apart; then what is left.
        assert_eq!(one.len(), 13, "{one:#?}");
        assert_eq!(one[11], "Err(Together)", "{one:#?}");
        for _ in 0..3 {
            assert!(counted(&whole, &all, 8) == one);
        }
    }

    /// Twelve parts, five light ones, one that is broken in far smaller pieces and takes half of the limit at
    /// least, and six light ones, with the limit, past which the last goes by half of a light one when it is
    /// `is_past`.
    fn light_and_heavy(is_past: bool) -> (Vec<Break>, Budget) {
        let (light, heavy) = (cube(0.5), cube(0.2));
        let (one, lights) = (enough_for(1, &light), enough_for(10, &light));
        let heavy_one = enough_for(1, &heavy);
        let limit = |one: u64, lights: u64, heavy: u64| match is_past {
            true => heavy + lights + one / 2,
            false => heavy + heavy.max(lights + one),
        };
        let whole = Budget {
            triangles: limit(one.triangles, lights.triangles, heavy_one.triangles),
            bytes: limit(one.bytes, lights.bytes, heavy_one.bytes),
            ..Budget::default()
        };
        let mut all = vec![light.clone(); 5];
        all.push(heavy);
        all.extend(vec![light; 6]);
        (all, whole)
    }

    #[test]
    fn a_part_that_takes_half_of_the_limit_is_broken_once_on_one_thread_and_on_eight() {
        let (all, whole) = light_and_heavy(false);
        breaks(&all);
        let one = counted(&whole, &all, 1);
        assert!(one[..12].iter().all(|it| it.starts_with("Ok(")), "{one:#?}");
        assert_eq!(breaks(&all), vec![1; 12]);
        // The pool is enough for all of them together: none goes past it, nor is broken again.
        for _ in 0..3 {
            assert!(counted(&whole, &all, 8) == one);
            assert_eq!(breaks(&all), vec![1; 12]);
        }
    }

    #[test]
    fn the_last_part_that_goes_past_the_limit_is_broken_four_times_at_most() {
        let (all, whole) = light_and_heavy(true);
        breaks(&all);
        let one = counted(&whole, &all, 1);
        assert_eq!(one[11], "Err(Together)", "{one:#?}");
        // Alone it fits: it is broken with what is left, then alone.
        let mut alone = vec![1; 11];
        alone.push(2);
        assert_eq!(breaks(&all), alone);
        for _ in 0..3 {
            assert!(counted(&whole, &all, 8) == one);
            // One that the others left too little is begun again once when one gives back, and broken again where
            // it is counted; the last one, when it was made ahead, is not.
            let each = breaks(&all);
            assert!(each[..11].iter().all(|it| (1..=3).contains(it)), "{each:?}");
            assert!((1..=4).contains(&each[11]), "{each:?}");
        }
    }

    #[test]
    fn a_heavy_part_among_light_ones_leaves_them_to_the_threads() {
        let (light, heavy) = (cube(0.5), cube(0.2));
        // Enough for ten light ones: the heavy one takes all that the others leave before it is refused.
        let whole = enough_for(10, &light);
        let mut all = vec![light.clone(), heavy];
        all.extend(vec![light; 8]);
        let (one, _, alone) = counted_each(&whole, &all, 1);
        let is_heavy = one[1].starts_with("Err(Alone(") && one[1].contains("over_budget: true");
        assert!(is_heavy, "{}", one[1]);
        let mut each = vec![1; 10];
        each[1] = 2;
        assert_eq!(alone, each);
        for _ in 0..3 {
            let (said, ahead, here) = counted_each(&whole, &all, 8);
            assert!(said == one);
            // None waits for ever while the heavy one holds the pool: each is begun ahead, and broken here only
            // when the pool refused it twice.
            for at in (0..10).filter(|&at| at != 1) {
                let is_left = ahead[at] >= 1 && ahead[at] + here[at] <= 3;
                assert!(is_left, "{at}: {ahead:?} {here:?}");
            }
            assert!(ahead[1] + here[1] <= 4, "{ahead:?} {here:?}");
        }
    }

    /// Seventy parts of very unequal sizes, as the walls, the floors and the beams of a building, with the limit,
    /// which the 61st goes past.
    fn building() -> (Vec<Break>, Budget) {
        // From eight cells to a hundred and twenty-five.
        let sizes = [0.5, 0.33, 0.25, 0.2];
        let kind = |at: usize| match at {
            _ if at % 10 == 3 => 3,
            _ if at % 5 == 1 => 2,
            _ if at.is_multiple_of(3) => 1,
            _ => 0,
        };
        let each = sizes.map(|size| enough_for(1, &cube(size)));
        let all = (0..70).map(|at| cube(sizes[kind(at)])).collect();
        let mut whole = Budget {
            triangles: each[kind(60)].triangles / 2,
            bytes: each[kind(60)].bytes / 2,
            ..Budget::default()
        };
        for at in 0..60 {
            whole.triangles += each[kind(at)].triangles;
            whole.bytes += each[kind(at)].bytes;
        }
        (all, whole)
    }

    #[test]
    fn a_building_that_goes_past_the_limit_near_its_end_is_broken_on_its_threads() {
        let (all, whole) = building();
        let (one, _, alone) = counted_each(&whole, &all, 1);
        assert_eq!(one.len(), 62, "{one:#?}");
        assert!(one[60].starts_with("Err(Together"), "{}", one[60]);
        let mut each = vec![1; 60];
        each.push(2);
        each.extend([0; 9]);
        assert_eq!(alone, each);
        let count: usize = alone.iter().sum();
        println!("1 thread: {count} breaks, all where they are counted");
        // What is said, and how many are broken on the threads, then one after the other where they are counted.
        for threads in [4, 16] {
            for _ in 0..3 {
                let (said, ahead, here) = counted_each(&whole, &all, threads);
                assert!(said == one);
                let (ahead, here): (usize, usize) = (ahead.iter().sum(), here.iter().sum());
                println!(
                    "{threads} threads: {} breaks, {here} where they are counted",
                    ahead + here
                );
            }
        }
    }

    #[test]
    fn past_the_ninth_part_that_is_too_much_alone_none_is_begun() {
        // Crates whose boards go through their battens, with too few looks to part them, then light ones.
        let batten = block([0.1, 1.0, 1.0]);
        let battens = [-0.3, 0.3].map(|x| batten.moved([x, 0.0, 0.0]).unwrap());
        let shapes = [vec![block([1.0, 0.1, 1.0])], battens.to_vec()].concat();
        let mut all: Vec<Break> = (0..20).map(|at| part_of(shapes.clone(), 0.3, at)).collect();
        all.extend(vec![cube(0.5); 4]);
        let whole = Budget {
            looks: 10,
            ..Budget::default()
        };
        let (one, _, alone) = counted_each(&whole, &all, 1);
        let is_heavy =
            |said: &String| said.starts_with("Err(Alone(") && said.contains("over_budget: true");
        assert!(one[..8].iter().all(is_heavy), "{one:#?}");
        assert!(one[8].starts_with("Err(Heavy("), "{one:#?}");
        assert!(alone[9..].iter().all(|it| *it == 0), "{alone:?}");
        for _ in 0..3 {
            let (said, ahead, _) = counted_each(&whole, &all, 8);
            assert!(said == one);
            // The light ones come last, once the crates are all begun and most of them refused.
            assert_eq!(ahead[20..], [0; 4], "{ahead:?}");
        }
    }

    #[test]
    fn a_build_that_is_stopped_stops_the_parts_that_are_being_broken() {
        let all = vec![cube(0.2); 16];
        let calls = Cell::new(0_u32);
        let counting = || {
            calls.set(calls.get() + 1);
            true
        };
        Together::default().pieces(&all[0], &counting).unwrap();
        // Stopped once as much was asked as for one of them, on any thread: all of them are being broken.
        let (one, asked, stopped) = (calls.get(), Cell::new(0_u32), Cell::new(None));
        let go_on = || {
            asked.set(asked.get() + 1);
            let goes_on = asked.get() < one;
            if !goes_on && stopped.get().is_none() {
                stopped.set(Some(Instant::now()));
            }
            goes_on
        };
        let mut together = Together::default();
        let given = AtomicUsize::new(1);
        let spare = || (given.fetch_add(1, Ordering::Relaxed) < 8).then(threads::uncounted);
        let mut ahead = together.ahead_on(all.iter().collect(), &go_on, 8, &spare);
        let heard = stopped.get().expect("it is stopped").elapsed();
        assert!(heard < Duration::from_secs(1), "{heard:?}");
        let broken = ahead.done.iter().flatten().count();
        assert!(broken < all.len(), "{broken}");
        let first = together.pieces_ahead(&mut ahead, 0, &go_on);
        assert!(matches!(first, Err(Unbroken::Stopped)));
    }

    /// The cache of the user in `folder`, for the build of Kassets that `program` tells.
    fn kept_in(folder: &Path, program: &str) -> Arc<KeptPieces> {
        let program = program.as_bytes().to_vec();
        Arc::new(KeptPieces::new(folder.join("pieces"), program))
    }

    /// A wall that is worth an entry, in pieces of 20 cm: some 150 cells.
    fn wall(height: f64, seed: u64) -> Break {
        part_of(vec![block([3.0, height, 0.2])], 0.2, seed)
    }

    #[test]
    fn pieces_that_did_not_change_are_not_made_again() {
        let folder = tempfile::tempdir().unwrap();
        // Three walls, and a cube that is broken in less time than an entry is read: it is not kept.
        let mut all: Vec<Break> = (1..=3_u32)
            .map(|at| wall(1.5 + f64::from(at) * 0.2, u64::from(at)))
            .collect();
        all.push(part_of(vec![block([1.0; 3])], 0.5, 4));
        breaks(&all);
        let made = counted_by(
            Together::keeping(Some(kept_in(folder.path(), "one"))),
            &all,
            4,
        );
        assert_eq!(breaks(&all), [1, 1, 1, 1]);
        let entries = fs::read_dir(folder.path().join("pieces/2")).unwrap();
        assert_eq!(entries.count(), 3);
        // What is made, what is refused and what is left, to the last bit, as without a cache.
        let plain = counted(&Budget::default(), &all, 4);
        assert_eq!(breaks(&all), [1, 1, 1, 1]);
        assert_eq!(
            made.join("\n").replace("Some(KeptPieces)", "None"),
            plain.join("\n")
        );
        // The next command, on one thread and on four.
        for threads in [1, 4] {
            let kept = Together::keeping(Some(kept_in(folder.path(), "one")));
            let said = counted_by(kept, &all, threads).join("\n");
            assert_eq!(said, made.join("\n"), "{threads}");
            assert_eq!(breaks(&all), [0, 0, 0, 1], "{threads}");
        }
    }

    #[test]
    fn a_part_refused_for_its_own_fault_is_refused_again_without_being_broken() {
        let folder = tempfile::tempdir().unwrap();
        // A pole of 200 sides, each piece of which has the corners of both of its ends, whatever is broken with it,
        // beside a wall that breaks.
        let line = [0.0, 40.0].map(|end| [0.2, end, 0.0]);
        let pole = turned(&line, Some(200.0), Detail::Light, &mut Budget::default()).unwrap();
        let all = vec![part_of(vec![pole], 0.5, 1), wall(2.0, 2)];
        let plain = counted(&Budget::default(), &all, 1);
        let is_own =
            plain[0].starts_with("Err(Alone(Refusal { what: \"the envelope of a piece has ");
        assert!(
            is_own && plain[0].contains("over_budget: false"),
            "{}",
            plain[0]
        );
        let kept = || Together::keeping(Some(kept_in(folder.path(), "one")));
        breaks(&all);
        let made = counted_by(kept(), &all, 1);
        assert_eq!(breaks(&all), [1, 1]);
        // The same words, to the byte, as without a cache.
        assert_eq!(
            made.join("\n").replace("Some(KeptPieces)", "None"),
            plain.join("\n")
        );
        for threads in [1, 4] {
            assert_eq!(counted_by(kept(), &all, threads), made, "{threads}");
            assert_eq!(breaks(&all), [0, 0], "{threads}");
        }
    }

    #[test]
    fn the_part_that_goes_past_the_limit_is_not_broken_again_the_next_time() {
        let folder = tempfile::tempdir().unwrap();
        let all: Vec<Break> = (1..=3).map(|at| wall(2.0, at)).collect();
        let each: Vec<Budget> = all.iter().map(|own| enough_for(1, own)).collect();
        // The third goes past it by half of itself.
        let whole = Budget {
            triangles: each[0].triangles + each[1].triangles + each[2].triangles / 2,
            bytes: each[0].bytes + each[1].bytes + each[2].bytes / 2,
            ..Budget::default()
        };
        let plain = counted(&whole, &all, 1).join("\n");
        assert!(plain.contains("Err(Together)"), "{plain}");
        let keeping = || Together {
            kept: Some(kept_in(folder.path(), "one")),
            ..Together::new(whole.clone())
        };
        let said = |threads| {
            let said = counted_by(keeping(), &all, threads).join("\n");
            said.replace("Some(KeptPieces)", "None")
        };
        breaks(&all);
        assert_eq!(said(1), plain);
        // With what is left, then alone, which is kept.
        assert_eq!(breaks(&all), [1, 1, 2]);
        for threads in [1, 4] {
            assert_eq!(said(threads), plain, "{threads}");
            assert_eq!(breaks(&all), [0, 0, 0], "{threads}");
        }
    }

    #[test]
    fn a_stop_and_a_limit_that_ran_out_keep_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let all = vec![wall(2.0, 1)];
        let kept = Some(kept_in(folder.path(), "one"));
        // A stop makes a break say that it was stopped, which is not why it gives nothing.
        let stopped = Together::keeping(kept.clone()).pieces(&all[0], &|| false);
        assert!(matches!(stopped, Err(Unbroken::Stopped)), "{stopped:?}");
        // What the limit refuses, that left to it or that the others took at once, is refused the same way.
        let little = Budget {
            triangles: 1_000,
            ..Budget::default()
        };
        let mut together = Together {
            kept: kept.clone(),
            ..Together::new(little)
        };
        let refused = together.pieces(&all[0], &|| true);
        assert!(
            matches!(&refused, Err(Unbroken::Alone(why)) if why.over_budget),
            "{refused:?}"
        );
        let is_empty = match fs::read_dir(folder.path().join("pieces/2")) {
            Ok(mut entries) => entries.next().is_none(),
            Err(_) => true,
        };
        assert!(is_empty);
        // The next command breaks it, and gives its pieces.
        breaks(&all);
        assert!(Together::keeping(kept).pieces(&all[0], &|| true).is_ok());
        assert_eq!(breaks(&all), [1]);
    }

    #[test]
    fn another_seed_makes_them_again() {
        let folder = tempfile::tempdir().unwrap();
        let broken = |own: &Break, program: &str| {
            let kept = Together::keeping(Some(kept_in(folder.path(), program)));
            breaks(std::slice::from_ref(own));
            counted_by(kept, std::slice::from_ref(own), 1);
            breaks(std::slice::from_ref(own))
        };
        let one = wall(2.0, 1);
        assert_eq!(broken(&one, "one"), [1]);
        assert_eq!(broken(&one, "one"), [0]);
        let shape = block([3.0, 2.0, 0.2]);
        // Each changes one thing that the pieces are made from, alone.
        let longer = block([3.0, f64::from_bits(2.0_f64.to_bits() + 1), 0.2]);
        // Long as they are, fewer of them: in the size of the one before, to be worth an entry.
        let splinters = Pieces {
            size: 0.1,
            into: Some(Form::Splinters),
        };
        let others = [
            ("the seed", wall(2.0, 2), "one"),
            ("the size", part_of(vec![shape.clone()], 0.1, 1), "one"),
            ("the way", broken_into(shape.clone(), splinters), "one"),
            (
                "a point, by its last bit",
                part_of(vec![longer], 0.2, 1),
                "one",
            ),
            (
                "where the shape is",
                part_of(vec![shape.turned(Axis::Y, 90.0).unwrap()], 0.2, 1),
                "one",
            ),
            ("the build of Kassets", wall(2.0, 1), "two"),
        ];
        for (what, other, program) in &others {
            assert_eq!(broken(other, program), [1], "{what}");
            assert_eq!(broken(other, program), [0], "{what}");
        }
        // Each has its own entry: the first is still there.
        assert_eq!(broken(&one, "one"), [0]);
    }

    #[test]
    fn a_part_that_changed_alone_is_broken_again_alone() {
        let folder = tempfile::tempdir().unwrap();
        let broken = |all: &[Break]| {
            let kept = Together::keeping(Some(kept_in(folder.path(), "one")));
            breaks(all);
            counted_by(kept, all, 4);
            breaks(all)
        };
        let mut all: Vec<Break> = (1..=3_u32).map(|at| wall(2.0, u64::from(at))).collect();
        assert_eq!(broken(&all), [1, 1, 1]);
        all[1] = wall(2.2, 2);
        assert_eq!(broken(&all), [0, 1, 0]);
        // What it was before is still kept.
        all[1] = wall(2.0, 2);
        assert_eq!(broken(&all), [0, 0, 0]);
    }

    /// A crate whose battens go through its board: its pieces take looks to be parted and counted once.
    fn crate_of(board: Solid) -> Break {
        let batten = block([0.1, 1.0, 1.0]);
        let battens = [-0.3, 0.3].map(|x| batten.moved([x, 0.0, 0.0]).unwrap());
        // Some 150 cells: worth an entry.
        part_of([vec![board], battens.to_vec()].concat(), 0.15, 10)
    }

    /// The looks that breaking it takes.
    fn looks_of(own: &Break) -> u64 {
        let mut left = Budget::default();
        own.drawn(&mut left, &|| true).unwrap();
        breaks(std::slice::from_ref(own));
        Budget::default().looks - left.looks
    }

    /// What breaking it with so many looks says, with what is left then, and how many times it was broken.
    fn said_with(own: &Break, looks: u64, kept: Option<Arc<KeptPieces>>) -> (String, usize) {
        let whole = Budget {
            looks,
            ..Budget::default()
        };
        let mut together = Together {
            kept,
            ..Together::new(whole)
        };
        let made = together.pieces(own, &|| true);
        let said = format!("{made:?} {:?}", together.left);
        (said, breaks(std::slice::from_ref(own))[0])
    }

    #[test]
    fn kept_pieces_are_taken_with_fewer_looks_that_are_enough() {
        let folder = tempfile::tempdir().unwrap();
        let own = crate_of(block([1.0, 0.1, 1.0]));
        let looks = looks_of(&own);
        assert!(looks > 0);
        let all = Budget::default().looks;
        assert_eq!(
            said_with(&own, all, Some(kept_in(folder.path(), "one"))).1,
            1
        );
        // What was taken with all of them is what those that it took make: it takes them again.
        let (plain, _) = said_with(&own, looks, None);
        let kept = Some(kept_in(folder.path(), "one"));
        assert_eq!(said_with(&own, looks, kept), (plain, 0));
    }

    #[test]
    fn kept_pieces_are_broken_again_with_fewer_looks_than_they_took() {
        let folder = tempfile::tempdir().unwrap();
        let own = crate_of(block([1.0, 0.1, 1.0]));
        let looks = looks_of(&own);
        let all = Budget::default().looks;
        assert_eq!(
            said_with(&own, all, Some(kept_in(folder.path(), "one"))).1,
            1
        );
        let (plain, _) = said_with(&own, looks - 1, None);
        let kept = Some(kept_in(folder.path(), "one"));
        assert_eq!(said_with(&own, looks - 1, kept), (plain, 1));
    }

    #[test]
    fn pieces_kept_with_too_few_looks_are_broken_again_with_all() {
        let folder = tempfile::tempdir().unwrap();
        let own = crate_of(block([1.0, 0.1, 1.0]));
        let looks = looks_of(&own);
        // One less: what the last piece shares is not counted once, and it is kept so.
        let (fewer, count) = said_with(&own, looks - 1, Some(kept_in(folder.path(), "one")));
        assert!(fewer.starts_with("Ok("), "{fewer}");
        assert_eq!(count, 1);
        let all = Budget::default().looks;
        let (plain, _) = said_with(&own, all, None);
        let kept = Some(kept_in(folder.path(), "one"));
        assert_eq!(said_with(&own, all, kept), (plain, 1));
    }

    #[test]
    fn shapes_that_go_into_each_other_with_a_sign_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let sign = Sign {
            point: [0.0, 0.05, 0.0],
            way: [0.0, 1.0, 0.0],
            size: [0.2, 0.2],
            turn: 0.0,
        };
        let board = block([1.0, 0.1, 1.0]).sign(sign, &mut Budget::default());
        let own = crate_of(board.unwrap());
        breaks(std::slice::from_ref(&own));
        let all = Budget::default().looks;
        let (made, count) = said_with(&own, all, Some(kept_in(folder.path(), "one")));
        assert!(made.starts_with("Ok("), "{made}");
        assert_eq!(count, 1);
        let kept = Some(kept_in(folder.path(), "one"));
        assert_eq!(said_with(&own, all, kept), (made, 0));
    }

    #[test]
    fn a_piece_whose_faces_hold_more_places_than_it_has_corners_is_taken() {
        let folder = tempfile::tempdir().unwrap();
        // A pole of 100 sides, long enough to be worth an entry: each piece has the 200 corners of both of its ends,
        // and each face of its envelope its own copy of those that it has, with its normal.
        let line = [0.0, 50.0].map(|end| [0.2, end, 0.0]);
        let pole = turned(&line, Some(100.0), Detail::Light, &mut Budget::default()).unwrap();
        let own = part_of(vec![pole], 0.5, 1);
        assert!(KeptPieces::is_worth(&own));
        let broken = own.pieces().unwrap();
        let places = broken.pieces.iter().map(|it| it.envelope.positions.len());
        assert!(places.max().unwrap() > crate::model::MOST_CORNERS);
        breaks(std::slice::from_ref(&own));
        let all = Budget::default().looks;
        let (made, count) = said_with(&own, all, Some(kept_in(folder.path(), "one")));
        assert!(made.starts_with("Ok("), "{made}");
        assert_eq!(count, 1);
        let kept = Some(kept_in(folder.path(), "one"));
        assert_eq!(said_with(&own, all, kept), (made, 0));
    }

    #[test]
    fn a_damaged_entry_is_not_taken() {
        let folder = tempfile::tempdir().unwrap();
        let own = wall(2.0, 1);
        breaks(std::slice::from_ref(&own));
        let kept = kept_in(folder.path(), "one");
        let all = Budget::default().looks;
        let (made, count) = said_with(&own, all, Some(Arc::clone(&kept)));
        assert_eq!(count, 1);
        let key = kept.key(&own);
        let whole = kept.store.find(own.of, &key, |_| true).unwrap();
        let cut = whole[..whole.len() - 1].to_vec();
        let longer = [&whole[..], &[0]].concat();
        let mut changed = whole.clone();
        // The shape of the first bit of the first piece, after what it took and the two counts: the wall has one.
        changed[40] = 1;
        for (what, damaged) in [("cut", cut), ("longer", longer), ("changed", changed)] {
            // Under the number that says it is whole: it is what it says that is not taken.
            assert!(kept.store.keep(own.of, &key, &damaged), "{what}");
            let said = said_with(&own, all, Some(Arc::clone(&kept)));
            assert_eq!(said, (made.clone(), 1), "{what}");
        }
        // Broken again, it was kept whole.
        assert_eq!(said_with(&own, all, Some(kept)), (made, 0));
    }
}
