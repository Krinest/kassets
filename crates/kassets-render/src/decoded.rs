//! The pictures that were decoded for the models that are still there, and the shapes that were laid
//! out for them. The next model takes those whose file, or whose mesh, did not change: they are neither
//! read, nor decoded, nor laid out, nor sent to the card again. A picture inside a file that a script
//! places is known by that file and its place in it.
//!
//! None of these is held here: a picture or a shape leaves with the last model that has it. One whose pixels
//! were let go, since they are on the card, is taken all the same. What was found of the parts where they stand
//! leaves with the last model that is looked at too. The boxes of the meshes, and what was checked of each, are kept
//! beside them, within a number of them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::SystemTime;

use kassets_core::boxes::{Boxes, KnownBoxes};
use kassets_core::checking::KnownMeshes;
use kassets_core::coordinates::Coordinates;
use kassets_core::known_parts::KnownParts;
use kassets_core::model::Mesh;
use kassets_core::{Folder, Model};
use kassets_script::Inside;

use crate::packed::Packed;
use crate::pixels::{Header, Kind};
use crate::prepared::{MeasuredKey, Shape, ShapeKey};
use crate::thumbnails::Stamp;

/// The most pieces whose coordinates are remembered: what moves is somewhere else at each pose, and its
/// shape stays. It is some megabytes, and a hundred poses where all moves.
const MOST_MEASURED: usize = 40_000;

/// The pictures by where they come from, and the shapes by what they were laid out from.
#[derive(Default)]
pub(crate) struct Decoded {
    pictures: Mutex<HashMap<Origin, Known>>,
    shapes: Mutex<HashMap<ShapeKey, Weak<Shape>>>,
    /// What the coordinates of the pieces were found worth, as long as their shapes are there.
    measured: Mutex<HashMap<MeasuredKey, (Weak<Shape>, Coordinates)>>,
    boxes: Mutex<KnownBoxes>,
    /// Shared with what is judged of a model after its picture.
    meshes: Arc<KnownMeshes>,
    /// Held by the models that are looked at.
    parts: Mutex<Weak<KnownParts>>,
    /// How many pictures were decoded.
    made: AtomicU64,
    /// How many meshes had their number looked for.
    numbered: AtomicU64,
}

/// Where a picture comes from.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Origin {
    /// The real path of its file, or of the model that holds it.
    file: PathBuf,
    /// The place of its texture in that model. None for a file of its own.
    at: Option<usize>,
}

/// A picture as it was when it was read.
#[derive(Clone)]
pub(crate) struct Source {
    of: Origin,
    /// What it was read from.
    files: Vec<(PathBuf, Stamp)>,
    /// Its bytes.
    size: u64,
}

impl Source {
    /// A file that was read after `began`.
    pub fn of_file(file: PathBuf, began: SystemTime, size: u64) -> Self {
        Self {
            files: vec![(file.clone(), Stamp::of_read(&file, began))],
            of: Origin { file, at: None },
            size,
        }
    }

    /// One inside a model that was read after `began`. None when nobody knows what that one was read from.
    pub fn inside(inside: &Inside, began: SystemTime, size: u64) -> Option<Self> {
        let files = inside.files.iter();
        let files = files.map(|file| (file.clone(), Stamp::of_read(file, began)));
        Some(Self {
            of: Origin::of(inside)?,
            files: files.collect(),
            size,
        })
    }
}

impl Origin {
    fn of(inside: &Inside) -> Option<Self> {
        Some(Self {
            file: inside.files.first()?.clone(),
            at: Some(inside.at),
        })
    }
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
    /// The boxes of a model, those that were found before without their triangles. `numbers` are those of
    /// its meshes: none for a file, of which nothing is remembered.
    pub fn boxes(&self, model: &Model, numbers: &[String]) -> Boxes {
        if numbers.is_empty() {
            return Boxes::of(model);
        }
        // What it holds is right whatever stopped who had it.
        let mut known = self.boxes.lock().unwrap_or_else(PoisonError::into_inner);
        Boxes::after(model, numbers, &mut known)
    }

    /// What was checked of the meshes of the models before.
    pub fn meshes(&self) -> &Arc<KnownMeshes> {
        &self.meshes
    }

    /// What was found of the parts of the last model that was judged, for one more that is looked at to hold.
    pub fn parts(&self) -> Arc<KnownParts> {
        // Nothing that can panic is done while it is held.
        let mut held = self.parts.lock().unwrap_or_else(PoisonError::into_inner);
        held.upgrade().unwrap_or_else(|| {
            let parts = Arc::default();
            *held = Arc::downgrade(&parts);
            parts
        })
    }

    /// The [number](Mesh::number) of a mesh that nobody gave one.
    pub fn number(&self, mesh: &Mesh) -> Arc<str> {
        self.numbered.fetch_add(1, Ordering::Relaxed);
        mesh.number().into()
    }

    /// How many times the triangles of a mesh were gone through for a box, how many meshes had their number
    /// looked for, and how many pictures were decoded.
    #[cfg(test)]
    pub fn counts(&self) -> [u64; 3] {
        let boxes = self.boxes.lock().unwrap().found();
        let [numbered, made] = [&self.numbered, &self.made].map(|it| it.load(Ordering::Relaxed));
        [boxes, numbered, made]
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Origin, Known>> {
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
        let file = folder.locate(path).ok()?;
        self.find_of(&Origin { file, at: None }, kinds, most)
    }

    /// The same for one that is inside a file that is placed, when nothing that this one was read from
    /// changed.
    pub fn find_inside(&self, inside: &Inside, kinds: &[Kind]) -> Option<Again> {
        self.find_of(&Origin::of(inside)?, kinds, u64::MAX)
    }

    fn find_of(&self, of: &Origin, kinds: &[Kind], most: u64) -> Option<Again> {
        // The disk is asked out of the lock.
        let files = self.lock().get(of)?.source.files.clone();
        if files.iter().any(|(file, stamp)| Stamp::of(file) != *stamp) {
            return None;
        }
        let all = self.lock();
        // Another model may have put it there again since.
        let known = all.get(of).filter(|it| it.source.files == files)?;
        if known.source.size > most {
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

    /// One more picture is decoded.
    pub fn decodes(&self) {
        self.made.fetch_add(1, Ordering::Relaxed);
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
        all.insert(known.source.of.clone(), known);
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
