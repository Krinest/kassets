//! The zones of the changes of a model, put on it away from the window. The model that is shown is another one
//! for each set of zones: what does not change of it is shared or copied, never read again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use gpui_kit::Task;
use kassets_core::changes::{Changes, Target};
use kassets_core::zones::{self, Steps, Unfound, Worked};
use kassets_render::Prepared;

use super::said::Model;

/// What makes the zones of some changes, in their order. What is set on them, whether they are hidden
/// included, asks for nothing of the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted(Vec<(Target, Steps)>);

impl Wanted {
    pub fn of(changes: Option<&Changes>) -> Self {
        let zones = changes.into_iter().flat_map(Changes::zones);
        Self(
            zones
                .map(|(zone, steps)| (zone.clone(), steps.clone()))
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether these are the same zones under other names.
    pub fn is_renamed(&self, other: &Self) -> bool {
        let steps = |wanted: &Self| -> Vec<Steps> {
            wanted.0.iter().map(|(_, steps)| steps.clone()).collect()
        };
        self != other && steps(self) == steps(other)
    }
}

/// The zones that a model was given.
#[derive(Default)]
pub struct Zones {
    pub wanted: Wanted,
    /// What was not found of them.
    pub unfound: Vec<Unfound>,
    /// The number of the model as it was read.
    pub read: u64,
}

/// What is worked out once for a model that was read, whatever is asked of its zones.
pub type Shared = Arc<Mutex<Worked>>;

pub fn lock(worked: &Mutex<Worked>) -> MutexGuard<'_, Worked> {
    // What a mistake left half done is only a guess of what was worked out: it is checked against what is
    // asked.
    worked.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The model with these zones, in place of those it had. It may take seconds: away from the window. None once
/// it is not wanted, or for a model that nobody read.
pub fn put(
    model: &Model,
    wanted: Wanted,
    worked: &Mutex<Worked>,
    still_wanted: &dyn Fn() -> bool,
) -> Option<Model> {
    let loaded = model.read.as_ref()?;
    let mut changes = Changes::default();
    for (zone, steps) in &wanted.0 {
        changes.put_zone(zone.clone(), Some(steps.clone()));
    }
    let mut zoned = (*loaded.model).clone();
    let unfound = zones::put(&mut zoned, &changes, &mut lock(worked), still_wanted)?;
    if !still_wanted() {
        return None;
    }
    let prepared = loaded.prepared.with_zones(&zoned);
    let looked = wanted.0.iter().map(|(zone, _)| zone.clone()).collect();
    let zones = Zones {
        wanted,
        unfound,
        read: loaded.prepared.id,
    };
    Some(model.with_zones(&zoned, Apart(Some(prepared)), (zones, looked)))
}

/// Something that is found away from the window. Dropped, it is given up.
pub struct Way {
    is_wanted: Wish,
    _task: Task<()>,
}

/// Whether it still is, for who works.
#[derive(Clone)]
pub struct Wish(Arc<AtomicBool>);

impl Default for Wish {
    fn default() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }
}

impl Wish {
    pub fn is_there(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl Way {
    pub fn new(is_wanted: Wish, task: Task<()>) -> Self {
        Self {
            is_wanted,
            _task: task,
        }
    }
}

impl Drop for Way {
    fn drop(&mut self) {
        self.is_wanted.0.store(false, Ordering::Relaxed);
    }
}

/// A model with its zones. It is freed by a thread of its own, as whoever draws never frees one.
pub struct Apart(Option<Prepared>);

impl AsRef<Prepared> for Apart {
    fn as_ref(&self) -> &Prepared {
        self.0.as_ref().expect("only taken when it is dropped")
    }
}

impl Drop for Apart {
    fn drop(&mut self) {
        if let Some(prepared) = self.0.take() {
            // Without a thread it is freed here.
            let _ = thread::Builder::new()
                .name("free zones".into())
                .spawn(move || drop(prepared));
        }
    }
}
