//! Where the time of a command goes, for who asks with `KASSETS_TIMES`: each piece of work notes how long it
//! took, what it was and the model it was for, and the command says it all at its end. Nothing is noted
//! until a command [starts](start) it: a window, which says its times otherwise, keeps nothing.
//!
//! Work noted inside other work is taken out of it: each piece says its own time, and their sum is what
//! was noted at all. A global, and not a value given down: the work is done from fifty functions deep,
//! in three crates, and on several threads.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The kinds of work, as a command says them.
pub const READ: &str = "read";
pub const SCRIPT: &str = "script";
pub const MOTION: &str = "motion";
pub const MEETS: &str = "meets";
pub const DISTANCES: &str = "distances";
pub const PLANES: &str = "planes";
pub const CHECKS: &str = "checks";
pub const PIECES: &str = "pieces";
pub const PREPARED: &str = "prepared";
pub const PICTURE: &str = "picture";
pub const WRITTEN: &str = "written";

/// A piece of work that was done.
#[derive(Clone, Debug)]
pub struct Spent {
    /// Its own time: what was noted inside it is not in it.
    pub took: Duration,
    /// One of the kinds above.
    pub kind: &'static str,
    /// The model and its configuration, in few words. Not escaped.
    pub of: String,
    /// What more is said of it, as the runs of a movement. Not escaped.
    pub more: String,
    /// Its place in the order of the work: the same from a run to the next, with threads too.
    order: (u64, usize, u64),
}

static IS_ON: AtomicBool = AtomicBool::new(false);
static ON_THREADS: AtomicBool = AtomicBool::new(false);
static NEXT: AtomicU64 = AtomicU64::new(0);
static SPENT: Mutex<Vec<Spent>> = Mutex::new(Vec::new());

thread_local! {
    /// The work that is being done on this thread, the innermost last.
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
    /// The model that the work of this thread is for, as the last one that was made says it.
    static OF: RefCell<String> = const { RefCell::new(String::new()) };
    /// The job of this thread, among those that were dealt out: see [`jobs`].
    static JOB: Cell<Option<(u64, usize)>> = const { Cell::new(None) };
}

struct Open {
    kind: &'static str,
    more: String,
    /// The model when it began, given back when it ends.
    of: String,
    order: (u64, usize, u64),
    began: Instant,
    /// What was noted inside it.
    inside: Duration,
    /// The runs of a script that it counts: those of a movement.
    runs: usize,
    /// Their time added up, which threads make more than its own.
    work: Duration,
    /// Whether a movement was taken from the cache of the user, without a run.
    kept: bool,
    /// How many parts had their pieces made or taken, and how many of them from the cache of the user, without a
    /// break.
    pieces: usize,
    pieces_kept: usize,
}

/// Notes the work from now on.
pub fn start() {
    IS_ON.store(true, Ordering::Relaxed);
}

pub fn is_on() -> bool {
    IS_ON.load(Ordering::Relaxed)
}

/// Says that the work from now on, on this thread, is for this model.
pub fn making(of: impl FnOnce() -> String) {
    if is_on() {
        OF.set(of());
    }
}

/// Does `work` for other models: what comes after it is for the model of before.
pub fn aside<T>(work: impl FnOnce() -> T) -> T {
    if !is_on() {
        return work();
    }
    let of = OF.with_borrow(String::clone);
    let done = work();
    OF.set(of);
    done
}

/// Does `work`, and notes its own time as `kind`.
pub fn spent<T>(kind: &'static str, work: impl FnOnce() -> T) -> T {
    spent_with(kind, String::new, work)
}

/// The same, with what more is said of it.
pub fn spent_with<T>(
    kind: &'static str,
    more: impl FnOnce() -> String,
    work: impl FnOnce() -> T,
) -> T {
    // A movement is said as a whole: what its runs do is in it.
    let in_motion = || OPEN.with_borrow(|all| all.last().is_some_and(|last| last.kind == MOTION));
    if !is_on() || in_motion() {
        return work();
    }
    let open = Open {
        kind,
        more: more(),
        of: OF.with_borrow(String::clone),
        order: order(),
        began: Instant::now(),
        inside: Duration::ZERO,
        runs: 0,
        work: Duration::ZERO,
        kept: false,
        pieces: 0,
        pieces_kept: 0,
    };
    OPEN.with_borrow_mut(|all| all.push(open));
    let done = work();
    close();
    done
}

/// A run of the movement that is noted, on whichever thread: it says no line of its own, and the
/// movement says it with the others, by [`ran`].
pub fn run_of_motion<T>(work: impl FnOnce() -> T) -> T {
    if !is_on() {
        return work();
    }
    let open = Open {
        kind: MOTION,
        more: String::new(),
        of: String::new(),
        order: (0, 0, 0),
        began: Instant::now(),
        inside: Duration::ZERO,
        runs: 0,
        work: Duration::ZERO,
        kept: false,
        pieces: 0,
        pieces_kept: 0,
    };
    OPEN.with_borrow_mut(|all| all.push(open));
    let done = work();
    // Its time is in the movement, which waited for it or did it.
    OPEN.with_borrow_mut(Vec::pop);
    done
}

/// Says how many runs the movement that is noted on this thread had, and their time added up.
pub fn ran(runs: usize, work: Duration) {
    if !is_on() {
        return;
    }
    OPEN.with_borrow_mut(|all| {
        if let Some(last) = all.last_mut().filter(|last| last.kind == MOTION) {
            last.runs = runs;
            last.work = work;
        }
    });
}

/// Says that the movement that is noted on this thread was kept by a command before: it ran nothing.
pub fn kept() {
    if !is_on() {
        return;
    }
    OPEN.with_borrow_mut(|all| {
        if let Some(last) = all.last_mut().filter(|last| last.kind == MOTION) {
            last.kept = true;
        }
    });
}

/// Says that a part whose pieces are made on this thread had them, or why it has none, made or taken from the
/// cache of the user.
pub fn pieces_of_part(is_kept: bool) {
    if !is_on() {
        return;
    }
    OPEN.with_borrow_mut(|all| {
        if let Some(open) = all.iter_mut().rev().find(|open| open.kind == PIECES) {
            open.pieces += 1;
            open.pieces_kept += usize::from(is_kept);
        }
    });
}

/// A run of a script for the model `of`. Inside a movement, it is one of its runs, which the movement
/// counts, and the model stays the one at rest.
pub fn script<T>(of: impl FnOnce() -> String, work: impl FnOnce() -> T) -> T {
    let in_motion =
        is_on() && OPEN.with_borrow(|all| all.last().is_some_and(|last| last.kind == MOTION));
    if in_motion {
        return work();
    }
    making(of);
    spent(SCRIPT, work)
}

fn close() {
    let Some(done) = OPEN.with_borrow_mut(Vec::pop) else {
        return;
    };
    let took = done.began.elapsed();
    OPEN.with_borrow_mut(|all| {
        if let Some(outer) = all.last_mut() {
            outer.inside += took;
        }
    });
    let more = match (done.kind, done.runs) {
        (MOTION, _) if done.kept => format!("{}, kept", done.more),
        (PIECES, _) if done.pieces_kept > 0 => {
            let kept = format!("{} of {} kept", done.pieces_kept, done.pieces);
            match done.more.is_empty() {
                true => kept,
                false => format!("{}, {kept}", done.more),
            }
        }
        // Its own time is that on the wall: its runs may go on several threads at once.
        (MOTION, runs) => {
            let runs = match runs {
                1 => "1 run".to_owned(),
                runs => format!("{runs} runs"),
            };
            let work = done.work.as_secs_f64() * 1000.0;
            format!("{}, {runs}, {work:.0} ms of work", done.more)
        }
        _ => done.more,
    };
    OF.set(done.of.clone());
    let spent = Spent {
        took: took.saturating_sub(done.inside),
        kind: done.kind,
        of: done.of,
        more,
        order: done.order,
    };
    SPENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(spent);
}

fn order() -> (u64, usize, u64) {
    let now = NEXT.fetch_add(1, Ordering::Relaxed);
    match JOB.get() {
        Some((dealt, at)) => (dealt, at, now),
        None => (now, 0, now),
    }
}

/// Before jobs are dealt out between `threads`: gives what each of them is to be done [with](job).
pub fn jobs(threads: usize) -> u64 {
    if is_on() && threads > 1 {
        ON_THREADS.store(true, Ordering::Relaxed);
    }
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Does the job `at` of those that were `dealt`: what it notes goes in the order of the jobs, whatever
/// thread did it and when.
pub fn job<T>(dealt: u64, at: usize, work: impl FnOnce() -> T) -> T {
    if !is_on() {
        return work();
    }
    let before = JOB.replace(Some((dealt, at)));
    let of = OF.take();
    let done = work();
    JOB.set(before);
    OF.set(of);
    done
}

/// All that was noted, in the order of the work, and whether some of it was done on several threads at
/// once.
pub fn taken() -> (Vec<Spent>, bool) {
    let mut all = std::mem::take(&mut *SPENT.lock().unwrap_or_else(PoisonError::into_inner));
    all.sort_by_key(|spent| spent.order);
    (all, ON_THREADS.load(Ordering::Relaxed))
}
