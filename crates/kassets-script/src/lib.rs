//! Runs a script in Luau, closed in, and takes the plain values it gives back. What closes it in is
//! in `docs/closed-scripts.md`.

mod error;
mod value;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use kassets_core::Folder;

pub use error::{ScriptError, ScriptErrorKind};
pub use value::Value;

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
pub fn run(
    _folder: &Folder,
    path: &Path,
    _seed: u32,
    _limits: &Limits,
    stop: &Stop,
) -> Result<Value, ScriptError> {
    let _ = stop.is_asked();
    Err(ScriptError {
        kind: ScriptErrorKind::NotRun,
        file: path.to_owned(),
        line: None,
        what: "no script is run yet".into(),
    })
}
