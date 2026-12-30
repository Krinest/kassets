//! The pictures that were decoded for the models that are still there, and the shapes that were laid
//! out for them. The next model takes those whose file, or whose mesh, did not change: they are neither
//! read, nor decoded, nor laid out, nor sent to the card again.
//!
//! Nothing is held here: a picture or a shape leaves with the last model that has it. One whose pixels
//! were let go, since they are on the card, is taken all the same.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use kassets_core::Folder;
use kassets_core::coordinates::Coordinates;

use crate::packed::Packed;
use crate::pixels::{Header, Kind};
use crate::prepared::{MeasuredKey, Shape, ShapeKey};
use crate::thumbnails::Stamp;

/// The most pieces whose coordinates are remembered: what moves is somewhere else at each pose, and its
/// shape stays. It is some megabytes, and a hundred poses where all moves.
const MOST_MEASURED: usize = 40_000;

/// The pictures by the real paths of their files, and the shapes by what they were laid out from.
#[derive(Default)]
pub(crate) struct Decoded {
    pictures: Mutex<HashMap<PathBuf, Known>>,
    shapes: Mutex<HashMap<ShapeKey, Weak<Shape>>>,
    /// What the coordinates of the pieces were found worth, as long as their shapes are there.
    measured: Mutex<HashMap<MeasuredKey, (Weak<Shape>, Coordinates)>>,
}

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
        self.pictures.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn shapes(&self) -> MutexGuard<'_, HashMap<ShapeKey, Weak<Shape>>> {
        // The same.
        self.shapes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The shapes that the models still there have, laid out from the same: None for one that has to
    /// be.
    pub fn find_shapes(&self, keys: &[ShapeKey]) -> Vec<Option<Arc<Shape>>> {
        let all = self.shapes();
        let find = |key: &ShapeKey| all.get(key).and_then(Weak::upgrade);
        keys.iter().map(find).collect()
    }

    /// What the coordinates of pieces were found worth on the models still there: None for a piece
    /// whose shape, place or coordinates were not there.
    pub fn find_measured(&self, keys: &[MeasuredKey]) -> Vec<Option<Coordinates>> {
        // Nothing that can panic is done while it is held.
        let all = self.measured.lock().unwrap_or_else(PoisonError::into_inner);
        let find = |key: &MeasuredKey| all.get(key).map(|(_, measured)| *measured);
        keys.iter().map(find).collect()
    }

    /// Remembers them, up to [`MOST_MEASURED`], and forgets those whose shapes all the models let go.
    pub fn keep_measured(&self, new: Vec<(MeasuredKey, Weak<Shape>, Coordinates)>) {
        if new.is_empty() {
            return;
        }
        let mut all = self.measured.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|_, (shape, _)| shape.strong_count() > 0);
        // All of them: those that are of use are found again at the next pose, once.
        if all.len() + new.len() > MOST_MEASURED {
            all.clear();
        }
        let new = new
            .into_iter()
            .map(|(key, shape, measured)| (key, (shape, measured)));
        all.extend(new);
    }

    /// Remembers the shapes that were laid out, and forgets those that all the models let go.
    pub fn keep_shapes(&self, laid: Vec<(ShapeKey, &Arc<Shape>)>) {
        if laid.is_empty() {
            return;
        }
        let mut all = self.shapes();
        all.retain(|_, shape| shape.strong_count() > 0);
        all.extend(
            laid.into_iter()
                .map(|(key, shape)| (key, Arc::downgrade(shape))),
        );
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

#[cfg(test)]
mod tests {
    use super::*;
    use kassets_core::glam::Vec3;

    /// A model that turns whole is somewhere else at each pose, with the same shapes.
    #[test]
    fn what_moves_for_long_is_not_remembered_for_ever() {
        let decoded = Decoded::default();
        let shape = Arc::new(Shape {
            vertices: Vec::new(),
            colours: Vec::new(),
            triangles: Vec::new(),
            around: [Vec3::ZERO; 2],
        });
        for pose in 0..5_u16 {
            let places = (0..MOST_MEASURED / 2).map(|place| {
                let x = f32::from(pose) * 1e6 + place as f32;
                let key = MeasuredKey::at(&shape, x);
                (key, Arc::downgrade(&shape), Coordinates::None)
            });
            let new: Vec<_> = places.collect();
            let last = new[0].0;
            decoded.keep_measured(new);
            assert!(decoded.measured.lock().unwrap().len() <= MOST_MEASURED);
            assert!(decoded.find_measured(&[last])[0].is_some());
        }
    }
}
