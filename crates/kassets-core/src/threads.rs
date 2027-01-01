//! The cores of the machine, shared by all that deals its work out to threads: a build deals out its models,
//! and each of them its parts to break. Never more threads work than there are cores, whoever starts them.
//!
//! `KASSETS_THREADS` in the environment says how many there are, in place of the machine: a test compares
//! one with eight, whatever it runs on.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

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
    let taken = BUSY.fetch_update(Ordering::Relaxed, Ordering::Relaxed, more);
    taken.ok().map(|_| Core { is_counted: true })
}

/// One more, whatever works: for a test that deals out to so many threads on any machine.
#[cfg(test)]
pub(crate) fn uncounted() -> Core {
    Core { is_counted: false }
}
