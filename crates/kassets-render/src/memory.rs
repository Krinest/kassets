//! What a model takes on a graphics card, without one.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use kassets_core::facts::Memory;
use kassets_core::model::{Material, TextureSource};
use kassets_core::pictures::on_card;
use kassets_core::{Folder, Limits, Model};

use crate::pixels::{self, Header};
use crate::prepared::{Prepared, Shape, USUAL, is_tga, take, wanted};

/// The bytes that a [`Scene`](crate::Scene) of this model holds for its shapes and for its textures, as
/// [`Prepared`](crate::Prepared) lays them out. No picture is decoded: one whose size is right and
/// whose pixels are not counts as if it were shown. What every scene has, such as its light, is not
/// counted, nor what a card reduces because it is too large for it, nor the few bytes that say where the
/// colours of the corners of each piece are.
pub fn memory(folder: &Folder, model: &Model, limits: &Limits) -> Memory {
    Memory {
        shapes: shapes(model),
        textures: textures(folder, model, &model.materials, limits),
    }
}

/// The bytes of the pictures of some materials of a model.
fn textures(folder: &Folder, model: &Model, materials: &[Material], limits: &Limits) -> u64 {
    let mut bytes = 0;
    let mut left = limits.memory;
    for (texture, kinds) in wanted(materials).0 {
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
            bytes += header.on_card() * kinds.len() as u64;
        }
    }
    bytes
}

/// The same for the model of a script that asks for one picture, as its export holds it: its three
/// pictures of `width` x `height`, the colour, the normals, and the occlusion, roughness and metal,
/// each read as one kind (see `one::dress`), in place of those of its materials, but for a material that
/// is kept apart, which has its own. The pictures are
/// not painted: their size is enough. The corners that the export splits for the distances are not
/// counted.
pub fn memory_in_picture(
    folder: &Folder,
    model: &Model,
    (width, height): (u32, u32),
    limits: &Limits,
) -> Memory {
    let apart = model.materials.iter().filter(|it| it.is_apart);
    let apart: Vec<Material> = apart.cloned().collect();
    Memory {
        shapes: shapes(model),
        textures: 3 * on_card((width, height)) + textures(folder, model, &apart, limits),
    }
}

/// The bytes of the shapes of a model, as [`Shape`] lays them out.
fn shapes(model: &Model) -> u64 {
    let mut bytes = 0;
    for surface in model.meshes.iter().flat_map(|mesh| &mesh.surfaces) {
        if !surface.triangles.is_empty() {
            let material = surface.material.map(|at| &model.materials[at]);
            let normal_map = material.and_then(|material| material.normal_map.as_ref());
            // One at a time: they are as large as the model.
            bytes += Shape::new(surface, normal_map).bytes();
        }
    }
    bytes
}

impl Prepared {
    /// The same as [`memory`], for a model that is ready.
    pub fn on_card(&self) -> Memory {
        let pictures = self.pictures.iter().skip(USUAL);
        Memory {
            shapes: self.shapes.iter().map(|shape| shape.bytes()).sum(),
            textures: pictures.map(|picture| picture.on_card).sum(),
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
