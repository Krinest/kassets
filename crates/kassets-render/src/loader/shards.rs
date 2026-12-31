//! A model broken into its pieces, away from whoever asked and only once somebody did. See
//! [`Loader::shatter`].

use std::collections::HashMap;
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use kassets_core::Sources;
use kassets_core::changes::{Changes, Places};
use kassets_core::engine::breaks::{Break, Breaks, INSIDE};
use kassets_core::matters::Faces;
use kassets_core::zones::{self, Worked};

use super::{Asked, Loaded, Loader, Shared, lock, panicked, spawn};
use crate::script::Who;
use crate::{InPieces, Prepared};

/// What a break gives, or why it gives nothing, in a sentence.
type Broken = Result<Arc<InPieces>, String>;

/// The pieces of a model, on their way or there. Each clone is about the same ones.
#[derive(Clone, Default)]
pub struct Shards(Arc<Inner>);

#[derive(Default)]
struct Inner {
    is_stopped: AtomicBool,
    made: Mutex<Made>,
}

/// See [`Break::key`].
type Id = [[u8; 32]; 2];

#[derive(Default)]
struct Made {
    parts: Arc<[Option<Result<usize, String>>]>,
    breaks: Vec<Id>,
    /// Those of the model before too, until the end.
    known: HashMap<Id, Broken>,
    end: Option<Result<Arc<Prepared>, String>>,
}

/// How far the pieces of a model are.
#[derive(Clone, Default)]
pub struct Told {
    /// As those of [`Breaks`]. Empty until its script ran.
    pub parts: Arc<[Option<Result<usize, String>>]>,
    /// Each break, in their order. None as long as it is not made.
    pub breaks: Vec<Option<Broken>>,
    /// The model in its pieces, or why there is none. None as long as it is on its way.
    pub end: Option<Result<Arc<Prepared>, String>>,
}

/// What is to be broken.
pub(super) struct ToBreak {
    loaded: Loaded,
    changes: Changes,
    shards: Shards,
}

impl Loader {
    /// Breaks the parts of the model of a script, those that its project and their matters ask for, as they
    /// are with these changes. Never waits: what is made is in what this gives, and the window is woken
    /// each time there is more. Only the last model that was asked for is broken.
    ///
    /// The script runs once more, for the shapes that a model does not hold. What `before` has of the same
    /// shapes is not broken again.
    pub fn shatter(&self, loaded: &Loaded, changes: &Changes, before: Option<&Shards>) -> Shards {
        let shards = Shards::default();
        if let Some(before) = before {
            lock(&shards.0.made).known = lock(&before.0.made).known.clone();
        }
        let asked = ToBreak {
            loaded: loaded.clone(),
            changes: changes.clone(),
            shards: shards.clone(),
        };
        // Dropped once the lock is let go: it may hold a model.
        let _before = self.shared.lock().to_break.replace(asked);
        self.shared.changed.notify_all();
        shards
    }
}

impl Shards {
    /// Nobody wants them any more: nothing more is broken. What is made stays.
    pub fn stop(&self) {
        self.0.is_stopped.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.is_stopped.load(Ordering::Relaxed)
    }

    pub fn told(&self) -> Told {
        let made = lock(&self.0.made);
        let of = |key: &Id| made.known.get(key).cloned();
        Told {
            parts: made.parts.clone(),
            breaks: made.breaks.iter().map(of).collect(),
            end: made.end.clone(),
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let made = self.made.get_mut();
        let gone = mem::take(made.unwrap_or_else(|error| error.into_inner()));
        if !gone.known.is_empty() {
            // Thousands of shapes: not on the thread that draws. Without another one they are freed here.
            let _ = spawn("free pieces", move || drop(gone));
        }
    }
}

impl Shared {
    /// The thread that breaks models.
    pub(super) fn shatter(&self) {
        while let Some(asked) = self.wait(|state| state.to_break.take()) {
            let go_on = || {
                !asked.shards.is_stopped() && {
                    let state = self.lock();
                    state.to_break.is_none() && !state.closed
                }
            };
            let work = || self.in_pieces(&asked, &go_on);
            let path = &asked.loaded.0.from.1;
            let end = catch_unwind(AssertUnwindSafe(work))
                .unwrap_or_else(|cause| Some(Err(panicked(path, &*cause).to_string())));
            let Some(end) = end else { continue };
            {
                let mut made = lock(&asked.shards.0.made);
                let Made { breaks, known, .. } = &mut *made;
                known.retain(|key, _| breaks.contains(key));
                made.end = Some(end.map(Arc::new));
            }
            (self.wake)();
        }
    }

    /// None once it is not wanted. It is asked between two breaks.
    fn in_pieces(
        &self,
        asked: &ToBreak,
        go_on: &dyn Fn() -> bool,
    ) -> Option<Result<Prepared, String>> {
        let ToBreak {
            loaded,
            changes,
            shards,
        } = asked;
        let (key, path) = &loaded.0.from;
        let folder = &loaded.made_of().folder;
        // What is judged of the model is there already.
        let how = Asked {
            is_held: true,
            breaks: true,
            ..Asked::default()
        };
        let read = loop {
            if !go_on() {
                return None;
            }
            let as_asked = (&key.size, &key.with, &(|| false) as &dyn Fn() -> bool, how);
            let mut sources = Sources::default();
            // Nothing when a model that is looked at goes first.
            if let Some(read) = (self.read)(Who::Small, folder, path, as_asked, &mut sources, go_on)
            {
                break read;
            }
        };
        let ready = match read {
            Ok(ready) => ready,
            Err(error) => return Some(Err(error.to_string())),
        };
        let mut prepared = ready.prepared;
        let mut zoned = ready.model.clone();
        if changes.zones().next().is_some() {
            zones::put(
                Arc::make_mut(&mut zoned),
                changes,
                &mut Worked::default(),
                go_on,
            )?;
            prepared = prepared.with_zones(&zoned);
        }
        let looks = Places::of(&zoned).looks(changes);
        let all = match Breaks::of(&ready.model, &ready.script.made_of, &looks, folder) {
            Ok(all) => all,
            Err(error) => return Some(Err(error.to_string())),
        };
        {
            let mut made = lock(&shards.0.made);
            made.parts = all.parts.as_slice().into();
            made.breaks = all.breaks.iter().map(Break::key).collect();
        }
        (self.wake)();

        let mut broken = Vec::with_capacity(all.breaks.len());
        for own in &all.breaks {
            if !go_on() {
                return None;
            }
            let known = lock(&shards.0.made).known.get(&own.key()).cloned();
            let made = match known {
                Some(Ok(pieces)) => match dressed_as(&pieces, own) {
                    Some(pieces) => Ok(Arc::new(pieces)),
                    None => Ok(pieces),
                },
                Some(Err(why)) => Err(why),
                None => InPieces::of(own)
                    .map(Arc::new)
                    .map_err(|refusal| refusal.to_string()),
            };
            lock(&shards.0.made).known.insert(own.key(), made.clone());
            broken.push(made);
            (self.wake)();
        }
        if !go_on() {
            return None;
        }
        let parts = all.parts.iter().enumerate();
        let parts = parts.filter_map(|(part, own)| {
            let at = own.as_ref()?.as_ref().ok()?;
            Some((part, broken[*at].clone().ok()?))
        });
        let parts: Vec<(usize, Arc<InPieces>)> = parts.collect();
        if parts.is_empty() {
            return Some(Err("none of its parts can be broken".to_owned()));
        }
        let in_pieces = prepared.with_pieces(&zoned, &parts);
        Some(in_pieces.map_err(|refusal| refusal.to_string()))
    }
}

/// The pieces of another break of the same [key](Break::key), without breaking it: what wears them may be
/// another material, or have another place in another model. None when they are these.
fn dressed_as(pieces: &InPieces, made: &Break) -> Option<InPieces> {
    let worn = &made.breakable;
    // As `InPieces::of`.
    let inside = Faces {
        mark: INSIDE,
        material: worn.inside.or(worn.paint),
        pattern: None,
        cover: None,
    };
    let faces: Vec<Faces> = worn.faces.iter().copied().chain([inside]).collect();
    let seen = |it: &Faces| (it.mark, it.material, it.pattern, it.cover);
    let is_same = faces.iter().map(seen).eq(pieces.faces.iter().map(seen));
    (!is_same).then(|| InPieces {
        broken: pieces.broken.clone(),
        inside: INSIDE,
        faces,
    })
}
