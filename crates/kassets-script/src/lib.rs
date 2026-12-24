//! Runs a script in Luau, closed in, and takes the plain values it gives back. What closes it in is
//! in `docs/closed-scripts.md`.

mod error;
mod given;
mod maths;
mod scripts;
mod value;

use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use kassets_core::Folder;
use mlua::InterruptHandle;

pub use error::{ScriptError, ScriptErrorKind};
pub use value::Value;

use error::Said;
use scripts::Scripts;
use value::Taking;

/// The reader of Luau, and its machine when a call goes through one of ours, take a real stack.
const STACK: usize = 64 << 20;

/// How often it is looked whether a script has to stop.
const STEP: Duration = Duration::from_millis(10);

/// What a script that has to stop is given to do so. After that its thread is left to itself.
const GRACE: Duration = Duration::from_secs(2);

/// Threads left to themselves at once: no script is run while there are so many.
const MOST_LEFT: usize = 2;

static LEFT: AtomicUsize = AtomicUsize::new(0);

/// What a script may ask for before it is stopped.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Bytes of the values of the script, and of the texts it gives back.
    pub memory: usize,
    /// How long it may run, the scripts it asks for included.
    pub time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory: 256 << 20,
            time: Duration::from_secs(10),
        }
    }
}

/// Stops a script, from any thread: every clone stops the same one.
#[derive(Clone, Debug, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn is_asked(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Runs a script of the folder, and waits for what it gives back. It may ask for the others of the
/// folder, and for nothing else. `seed` is where its random numbers start: the same script with the
/// same seed gives the same value.
///
/// The answer comes in the time of the limits, and two seconds at most: see
/// `docs/closed-scripts.md` for what becomes of a script that no stop reaches.
pub fn run(
    folder: &Folder,
    path: &Path,
    seed: u32,
    limits: &Limits,
    stop: &Stop,
) -> Result<Value, ScriptError> {
    let error = |kind, what: &str| ScriptError {
        kind,
        file: path.strip_prefix(folder.root()).unwrap_or(path).to_owned(),
        line: None,
        what: what.to_owned(),
    };
    if LEFT.load(Ordering::SeqCst) >= MOST_LEFT {
        let what = "it is not started: scripts that were stopped have not ended yet";
        return Err(error(ScriptErrorKind::NotRun, what));
    }
    let start = Instant::now();
    let (sender, receiver) = mpsc::channel();
    let is_over = Arc::new(AtomicBool::new(false));
    let place = Arc::new(AtomicBool::new(false));
    let work = Work {
        folder: folder.clone(),
        path: path.to_owned(),
        seed,
        memory: limits.memory,
        is_over: Arc::clone(&is_over),
    };
    let end = End(Arc::clone(&place));
    let thread = thread::Builder::new()
        .name("script".into())
        .stack_size(STACK);
    let thread = thread.spawn(move || {
        let _end = end;
        let value = work.run(&sender);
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
enum Sent {
    /// The script can be stopped through this.
    Ready(InterruptHandle),
    Done(Result<Value, ScriptError>),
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
    path: PathBuf,
    seed: u32,
    memory: usize,
    is_over: Arc<AtomicBool>,
}

impl Work {
    /// The memory of the script is given back when this ends.
    fn run(self, sender: &Sender<Sent>) -> Result<Value, ScriptError> {
        let not_run = |error: mlua::Error| ScriptError {
            kind: ScriptErrorKind::NotRun,
            file: self.path.clone(),
            line: None,
            what: format!("Luau does not start: {error}"),
        };
        let (lua, given) = given::machine(self.seed).map_err(not_run)?;
        let scripts = Scripts::new(&lua, self.folder, given).map_err(not_run)?;
        // It is seen once, and a script can catch the error it gives: so it asks for the next one.
        let again = Rc::new(OnceCell::<InterruptHandle>::new());
        let own = Rc::clone(&again);
        let handle = lua.set_interrupt_oneshot(move |_| {
            if let Some(handle) = own.get() {
                handle.arm();
            }
            Err(Said::failed("it is stopped").into())
        });
        let _ = again.set(handle.clone());
        let _ = sender.send(Sent::Ready(handle));
        lua.set_memory_limit(self.memory).map_err(not_run)?;

        let value = scripts.run(&lua, &self.path);
        let value = value.map_err(|error| Said::of(&error));
        let value =
            value.and_then(|value| Taking::new(self.memory, &self.is_over).take(&value, ""));
        value.map_err(|said| scripts.named(said, &self.path))
    }
}
