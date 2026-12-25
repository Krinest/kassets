//! The pictures that were decoded for the models that are still there. The next model takes those
//! whose file did not change: they are neither read, nor decoded, nor sent to the card again.
//!
//! Nothing is held here: a picture leaves with the last model that has it. One whose pixels were let
//! go, since they are on the card, is taken all the same.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use kassets_core::Folder;

use crate::packed::Packed;
use crate::pixels::{Header, Kind};
use crate::thumbnails::Stamp;

/// By the real paths of their files.
#[derive(Default)]
pub(crate) struct Decoded(Mutex<HashMap<PathBuf, Known>>);

/// A file as it was when it was read.
#[derive(Clone)]
pub(crate) struct Source {
    pub file: PathBuf,
    pub stamp: Stamp,
    /// Its bytes.
    pub size: u64,
}

struct Known {
    source: Source,
    header: Header,
    made: Vec<Weak<Packed>>,
}

/// What a file gave, for each kind that was asked for, in their order.
pub(crate) struct Again {
    pub header: Header,
    pub size: u64,
    pub made: Vec<Arc<Packed>>,
}

impl Decoded {
    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, Known>> {
        // Nothing that can panic is done while it is held.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The pictures of a file that did not change and may still be read. None when one of them is not
    /// there: the file is then read, which says what is wrong with it.
    pub fn find(&self, folder: &Folder, path: &Path, kinds: &[Kind], most: u64) -> Option<Again> {
        // The disk is asked before the lock is taken.
        let file = folder.locate(path).ok()?;
        let stamp = Stamp::of(&file);
        let all = self.lock();
        let known = all.get(&file)?;
        if known.source.stamp != stamp || known.source.size > most {
            return None;
        }
        let of_kind = |kind: &Kind| {
            let mut made = known.made.iter().filter_map(Weak::upgrade);
            made.find(|picture| picture.kind == *kind)
        };
        Some(Again {
            header: known.header,
            size: known.source.size,
            made: kinds.iter().map(of_kind).collect::<Option<_>>()?,
        })
    }

    /// Remembers what a file gave, and forgets the files whose pictures all left.
    pub fn keep(&self, source: Source, header: Header, made: &[Arc<Packed>]) {
        let mut all = self.lock();
        all.retain(|_, known| known.made.iter().any(|made| made.strong_count() > 0));
        let known = Known {
            header,
            made: made.iter().map(Arc::downgrade).collect(),
            source,
        };
        all.insert(known.source.file.clone(), known);
    }
}
