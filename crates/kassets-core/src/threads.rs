//! The cores of the machine, shared by all that deals its work out to threads: a build deals out its models,
//! and each of them the runs of its movements and its parts to break. Never more threads work than there are
//! cores, whoever starts them.
//!
//! `KASSETS_THREADS` in the environment says how many there are, in place of the machine: a test compares
//! one with eight, whatever it runs on.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread;

use crate::times;

/// The threads that work, the first one of the program included.
static BUSY: AtomicUsize = AtomicUsize::new(1);

/// A core that a thread works on: it is given back when this is dropped.
#[derive(Debug)]
pub struct Core {
    /// Among [`BUSY`]: one that a test gives is not.
    is_counted: bool,
}

impl Drop for Core {
    fn drop(&mut self) {
        if self.is_counted {
            BUSY.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// How many there are.
pub fn cores() -> usize {
    static ALL: OnceLock<usize> = OnceLock::new();
    *ALL.get_or_init(|| {
        let said = std::env::var("KASSETS_THREADS").ok();
        let said = said.and_then(|said| said.parse::<usize>().ok());
        let machine = || thread::available_parallelism().map_or(1, usize::from);
        said.filter(|&count| count > 0).unwrap_or_else(machine)
    })
}

/// One that no thread works on, for one more thread. None when all of them work: it never waits, so no
/// thread waits for another one to give its core back.
pub fn spare() -> Option<Core> {
    let all = cores();
    let more = |busy: usize| (busy < all).then_some(busy + 1);
    let taken = BUSY.try_update(Ordering::Relaxed, Ordering::Relaxed, more);
    taken.ok().map(|_| Core { is_counted: true })
}

/// The stack of each, as that of a main thread, where a command runs the same scripts.
const STACK: usize = 8 << 20;

/// Does each job on `most` threads at once at most, as many as there are [cores to spare](spare), and gives what
/// each gave, in their order.
pub fn on_threads<J: Send, T: Send>(
    jobs: Vec<J>,
    most: usize,
    work: impl Fn(J) -> T + Sync,
) -> Vec<T> {
    let count = jobs.len();
    let dealt = times::jobs(most.min(count));
    let jobs = Mutex::new(jobs.into_iter().enumerate());
    let done: Mutex<Vec<Option<T>>> = Mutex::new((0..count).map(|_| None).collect());
    let next = || jobs.lock().unwrap_or_else(PoisonError::into_inner).next();
    let run = || {
        while let Some((at, job)) = next() {
            let one = times::job(dealt, at, || work(job));
            done.lock().unwrap_or_else(PoisonError::into_inner)[at] = Some(one);
        }
    };
    thread::scope(|scope| {
        for _ in 1..most.min(count) {
            // Each on a core of its own: what a job deals out in its turn takes those that are left.
            let Some(core) = spare() else {
                break;
            };
            let builder = thread::Builder::new()
                .name("dealt out".into())
                .stack_size(STACK);
            // Those that do not begin leave their jobs to the others.
            let _ = builder.spawn_scoped(scope, move || {
                run();
                drop(core);
            });
        }
        run();
    });
    let done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.into_iter().flatten().collect()
}

/// One more, whatever works: for a test that deals out to so many threads on any machine.
#[cfg(test)]
pub(crate) fn uncounted() -> Core {
    Core { is_counted: false }
}
