//! The cores of the machine, shared by all that deals its work out to threads: a build deals out its models,
//! and each of them the runs of its movements and its parts to break. Never more threads of Kassets' dealing
//! work than there are cores: a thread that deals out is not counted unless it was dealt out itself, and a
//! script runs on a thread of its own beside the one that waits for it.
//!
//! `KASSETS_THREADS` in the environment says how many there are, in place of the machine: a test compares
//! one with eight, whatever it runs on.

use std::any::Any;
use std::iter;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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

/// Up to `most` of them, as many as [`spare`] gives: a job is sized by the cores it has, not by those it asks.
pub fn spare_up_to(most: usize) -> Vec<Core> {
    iter::from_fn(spare).take(most).collect()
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
    let cores = spare_up_to(most.min(jobs.len()).saturating_sub(1));
    on_cores(jobs, cores, work)
}

/// Does each job on this thread and one more on each of `cores`, and gives what each gave, in their order. A panic
/// of one begins no other job, and goes on here once those that were begun end.
pub fn on_cores<J: Send, T: Send>(
    jobs: Vec<J>,
    mut cores: Vec<Core>,
    work: impl Fn(J) -> T + Sync,
) -> Vec<T> {
    let count = jobs.len();
    // Those that would find no job are given back at once.
    cores.truncate(count.saturating_sub(1));
    let dealt = times::jobs(cores.len() + 1);
    let jobs = Mutex::new(jobs.into_iter().enumerate());
    let done: Mutex<Vec<Option<T>>> = Mutex::new((0..count).map(|_| None).collect());
    let panicked = Panicked::default();
    let next = || match panicked.is_any() {
        true => None,
        false => jobs.lock().unwrap_or_else(PoisonError::into_inner).next(),
    };
    let run = || {
        while let Some((at, job)) = next() {
            let Some(one) = panicked.caught(|| times::job(dealt, at, || work(job))) else {
                return;
            };
            done.lock().unwrap_or_else(PoisonError::into_inner)[at] = Some(one);
        }
    };
    thread::scope(|scope| {
        for core in cores {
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
    panicked.again();
    let done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.into_iter().flatten().collect()
}

/// The first panic of work dealt out to threads: the others see it and begin nothing more, and it goes on, with
/// its own message, on the thread that dealt the work out, once they end.
#[derive(Default)]
pub(crate) struct Panicked {
    is_any: AtomicBool,
    first: Mutex<Option<Box<dyn Any + Send>>>,
}

impl Panicked {
    /// What `work` gives. None when it panicked.
    pub fn caught<T>(&self, work: impl FnOnce() -> T) -> Option<T> {
        match panic::catch_unwind(AssertUnwindSafe(work)) {
            Ok(done) => Some(done),
            Err(panic) => {
                self.is_any.store(true, Ordering::Relaxed);
                let mut first = self.first.lock().unwrap_or_else(PoisonError::into_inner);
                if first.is_none() {
                    *first = Some(panic);
                }
                None
            }
        }
    }

    pub fn is_any(&self) -> bool {
        self.is_any.load(Ordering::Relaxed)
    }

    /// Goes on with the first panic, when there was one.
    pub fn again(self) {
        let first = self.first.into_inner();
        if let Some(panic) = first.unwrap_or_else(PoisonError::into_inner) {
            panic::resume_unwind(panic);
        }
    }
}

/// One more, whatever works: for a test that deals out to so many threads on any machine.
#[cfg(test)]
pub(crate) fn uncounted() -> Core {
    Core { is_counted: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_that_panics_begins_no_other_and_its_panic_goes_on_here() {
        let begun = Mutex::new(Vec::new());
        // With no core, this thread takes the jobs in their order.
        let dealt = panic::catch_unwind(AssertUnwindSafe(|| {
            on_cores((0..5).collect(), Vec::new(), |at: usize| {
                begun.lock().unwrap().push(at);
                assert!(at < 2, "job {at}");
            })
        }));
        let panic = dealt.expect_err("it panicked");
        assert_eq!(panic.downcast_ref::<String>().unwrap(), "job 2");
        assert_eq!(*begun.lock().unwrap(), [0, 1, 2]);
    }
}
