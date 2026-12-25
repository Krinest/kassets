//! What a model takes on a graphics card, without one.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use kassets_core::facts::Memory;
use kassets_core::model::TextureSource;
use kassets_core::{Folder, Limits, Model};

use crate::pixels::{self, Header};
use crate::prepared::{Prepared, Shape, USUAL, is_tga, take, wanted};

/// The bytes that a [`Scene`](crate::Scene) of this model holds for its shapes and for its textures, as
/// [`Prepared`](crate::Prepared) lays them out. No picture is decoded: one whose size is right and
/// whose pixels are not counts as if it were shown. What every scene has, such as its light, is not
/// counted, nor what a card reduces because it is too large for it, nor the few bytes that say where the
/// colours of the corners of each piece are.
pub fn memory(folder: &Folder, model: &Model, limits: &Limits) -> Memory {
    let mut memory = Memory::default();
    for surface in model.meshes.iter().flat_map(|mesh| &mesh.surfaces) {
        if !surface.triangles.is_empty() {
            let material = surface.material.map(|at| &model.materials[at]);
            let normal_map = material.and_then(|material| material.normal_map.as_ref());
            // One at a time: they are as large as the model.
            memory.shapes += Shape::new(surface, normal_map).bytes();
        }
    }
    let mut left = limits.memory;
    for (texture, kinds) in wanted(&model.materials).0 {
        let texture = &model.textures[texture];
        let found = match &texture.source {
            TextureSource::Missing(_) => None,
            TextureSource::Embedded(bytes) => pixels::header(bytes, is_tga(&texture.name))
                .ok()
                .map(|header| (header, bytes.len() as u64)),
            TextureSource::File(path) => of_file(folder, path, limits.file),
        };
        // What is not shown takes nothing.
        let Some((header, size)) = found else {
            continue;
        };
        if take(&mut left, &header, size, kinds.len()).is_some() {
            memory.textures += header.on_card() * kinds.len() as u64;
        }
    }
    memory
}

impl Prepared {
    /// The same as [`memory`], for a model that is ready.
    pub fn on_card(&self) -> Memory {
        let pictures = self.pictures.iter().skip(USUAL);
        let levels = pictures.flat_map(|pixels| &pixels.levels);
        Memory {
            shapes: self.shapes.iter().map(Shape::bytes).sum(),
            textures: levels.map(|level| level.len() as u64).sum(),
        }
    }
}

/// The size of a picture of the folder, and the one of its file. Only its beginning is read when that
/// is enough.
fn of_file(folder: &Folder, path: &Path, largest: u64) -> Option<(Header, u64)> {
    let file = File::open(folder.locate(path).ok()?).ok()?;
    let size = file.metadata().ok()?.len();
    if size > largest {
        return None;
    }
    let header = pixels::header_in(BufReader::new(file), is_tga(&path.to_string_lossy()));
    Some((header.ok()?, size))
}

#[cfg(test)]
mod tests;
