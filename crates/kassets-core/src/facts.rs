//! The facts of a model as data: what `ka inspect` writes and what the window shows.
//!
//! Their serialized form is the JSON of the command line, described in `docs/cli.md`: renaming or
//! removing a field is a new version of that document.

use std::collections::HashSet;
use std::path::Path;

use glam::Vec3;
use serde::Serialize;

use crate::folder::Folder;
use crate::model::{Found, Map, Material, Model, TextureSource, Transparency};
use crate::report::{Finding, ReadError, ReadErrorKind};
use crate::{Reading, checks, faces};

/// The bytes the paths of the parts and the names of their materials may take together. A path
/// holds every name above its part, so a small hostile file could ask for gigabytes of them.
const MOST_NAMES: usize = 16 << 20;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Facts {
    /// None when the model shows nothing.
    pub size_m: Option<Size>,
    /// Those that are shown: a mesh counts for each part that uses it.
    pub triangles: usize,
    /// Those of [the meshes that a file holds](Model::held_meshes), each once.
    pub unique_triangles: usize,
    /// How many meshes these are in.
    pub meshes: usize,
    pub parts: Vec<PartFacts>,
    pub materials: Vec<MaterialFacts>,
    pub textures: Vec<TextureFacts>,
    pub findings: Vec<Finding>,
}

/// The bytes that a model takes on a graphics card. Not one of the [`Facts`]: it takes as long as
/// preparing the shapes, and whoever draws the model knows it already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Memory {
    /// The corners of its triangles and their order.
    pub shapes: u64,
    /// Its pictures and their smaller copies.
    pub textures: u64,
}

/// The sides of the box around the model, in metres, to the micrometre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Size {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
}

impl Size {
    /// The longest side.
    pub fn longest(&self) -> f64 {
        self.width.max(self.depth).max(self.height)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PartFacts {
    /// See [`Model::part_path`].
    pub path: String,
    pub name: String,
    pub parent: Option<String>,
    /// Its own, without those of the parts under it.
    pub triangles: usize,
    /// Those of them that have the same three corners as one before them. It is no fault.
    /// None when there are too many triangles to look at.
    pub same_corners: Option<usize>,
    /// The keys of the materials of its surfaces. A surface without one is not listed.
    pub materials: Vec<String>,
    /// The box around its own triangles, in the coordinates that the places of a zone are in. None when
    /// it has none.
    #[serde(rename = "box")]
    pub own_box: Option<OwnBox>,
    /// Whether it has such a surface. For the window: the command line does not say it.
    #[serde(skip)]
    pub is_partly_bare: bool,
}

/// Two opposite corners of a box, `[x, y, z]` in the space of a part, to the millionth.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct OwnBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct MaterialFacts {
    /// See [`Model::material_key`].
    pub key: String,
    pub name: String,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub opacity: f32,
    pub transparency: &'static str,
    pub alpha_cutoff: Option<f32>,
    pub transmission: f32,
    pub emissive: [f32; 3],
    pub double_sided: bool,
    pub textures: Roles,
}

/// The texture of each role, by its index.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Roles {
    pub base_color: Option<usize>,
    pub metallic: Option<usize>,
    pub roughness: Option<usize>,
    pub normal: Option<usize>,
    pub occlusion: Option<usize>,
    pub opacity: Option<usize>,
    pub emissive: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TextureFacts {
    pub index: usize,
    pub name: String,
    /// `embedded`, `file` or `missing`.
    pub source: &'static str,
    /// The file, from the opened folder.
    pub path: Option<String>,
    /// What the model names when there is nothing to read there.
    pub named: Option<String>,
    /// How its file was found: `path`, `name` or `role`.
    pub found: Option<&'static str>,
}

impl Facts {
    /// `file` is the model as it was asked for, to name it in the error.
    pub fn of(file: &Path, reading: &Reading, folder: &Folder) -> Result<Self, ReadError> {
        let model = &reading.model;
        let parts = parts(model).ok_or_else(|| ReadError {
            file: file.to_owned(),
            kind: ReadErrorKind::TooLarge,
            place: String::new(),
            what: format!("the paths of its parts take more than {MOST_NAMES} bytes"),
        })?;
        let textures = model.textures.iter().enumerate();
        let textures = textures.map(|(index, texture)| {
            let (source, path, named) = match &texture.source {
                TextureSource::Embedded(_) => ("embedded", None, None),
                TextureSource::File(path) => ("file", Some(relative(folder, path)), None),
                TextureSource::Missing(named) => {
                    let named = (!named.is_empty()).then(|| named.clone());
                    ("missing", None, named)
                }
            };
            TextureFacts {
                index,
                name: texture.name.clone(),
                source,
                path,
                named,
                found: texture.found.map(|found| match found {
                    Found::Path => "path",
                    Found::Name => "name",
                    Found::Role => "role",
                }),
            }
        });
        let size_m = model.bounds().map(|bounds| size(bounds.size()));
        let mut findings = reading.findings.clone();
        findings.extend(checks::of(model, size_m, &parts, folder));
        let held = model.held_meshes().map(|mesh| mesh.triangle_count());
        let held: Vec<usize> = held.collect();
        Ok(Self {
            size_m,
            triangles: model.triangle_count(),
            unique_triangles: held.iter().sum(),
            meshes: held.len(),
            parts,
            materials: (0..model.materials.len())
                .map(|index| material(model, index))
                .collect(),
            textures: textures.collect(),
            findings,
        })
    }
}

/// A file of the opened folder, from that folder, with `/`. What is not UTF-8 is replaced.
pub fn relative(folder: &Folder, file: &Path) -> String {
    let inside = file.strip_prefix(folder.root()).unwrap_or(file);
    let steps: Vec<_> = inside.iter().map(|step| step.to_string_lossy()).collect();
    steps.join("/")
}

/// The sides of a box, from its size along X, Y and Z.
pub fn size(size: Vec3) -> Size {
    Size {
        width: to_millionth(size.x),
        depth: to_millionth(size.z),
        height: to_millionth(size.y),
    }
}

fn to_millionth(value: f32) -> f64 {
    (f64::from(value) * 1e6).round() / 1e6
}

/// None when their names take too much room.
fn parts(model: &Model) -> Option<Vec<PartFacts>> {
    let keys: Vec<String> = (0..model.materials.len())
        .map(|index| model.material_key(index))
        .collect();
    // Once for each mesh: many parts may share one of many surfaces.
    let of_meshes: Vec<Vec<usize>> = model
        .meshes
        .iter()
        .map(|mesh| {
            let mut seen = HashSet::new();
            let used = mesh.surfaces.iter().filter_map(|s| s.material);
            used.filter(|&material| seen.insert(material)).collect()
        })
        .collect();
    let boxes = model.meshes.iter().map(|mesh| {
        let bounds = mesh.bounds()?;
        Some(OwnBox {
            min: bounds.min.to_array().map(to_millionth),
            max: bounds.max.to_array().map(to_millionth),
        })
    });
    let boxes: Vec<Option<OwnBox>> = boxes.collect();
    let same_corners: Vec<Option<usize>> = model.meshes.iter().map(faces::same_corners).collect();

    let mut left = MOST_NAMES;
    let mut parts: Vec<PartFacts> = Vec::with_capacity(model.parts.len());
    for part in &model.parts {
        // A part comes after its parent, whose path is then known.
        let parent = part.parent.map(|parent| parts[parent].path.as_str());
        let step = model.part_step(part);
        let length = parent.map_or(0, |parent| 2 * parent.len() + 1) + step.len();
        left = left.checked_sub(length)?;
        let path = match parent {
            Some(parent) => format!("{parent}/{step}"),
            None => step,
        };
        let used = part.mesh.map_or(&[][..], |mesh| &of_meshes[mesh]);
        let mut materials = Vec::with_capacity(used.len());
        for &material in used {
            left = left.checked_sub(keys[material].len())?;
            materials.push(keys[material].clone());
        }
        let surfaces = part
            .mesh
            .map_or(&[][..], |mesh| &model.meshes[mesh].surfaces);
        let parent = parent.map(str::to_owned);
        parts.push(PartFacts {
            path,
            name: part.name.clone(),
            parent,
            triangles: part
                .mesh
                .map_or(0, |mesh| model.meshes[mesh].triangle_count()),
            same_corners: part.mesh.map_or(Some(0), |mesh| same_corners[mesh]),
            materials,
            own_box: part.mesh.and_then(|mesh| boxes[mesh]),
            is_partly_bare: surfaces.iter().any(|surface| surface.material.is_none()),
        });
    }
    Some(parts)
}

fn material(model: &Model, index: usize) -> MaterialFacts {
    let material: &Material = &model.materials[index];
    let texture = |map: &Option<Map>| map.as_ref().map(|map| map.texture);
    let (transparency, alpha_cutoff) = match material.transparency {
        Transparency::Opaque => ("opaque", None),
        Transparency::Cutout(cutoff) => ("cutout", Some(cutoff)),
        Transparency::Blend => ("blend", None),
    };
    MaterialFacts {
        key: model.material_key(index),
        name: material.name.clone(),
        base_color: material.base_color.to_array(),
        metallic: material.metallic,
        roughness: material.roughness,
        opacity: material.opacity,
        transparency,
        alpha_cutoff,
        transmission: material.transmission,
        emissive: material.emissive.to_array(),
        double_sided: material.double_sided,
        textures: Roles {
            base_color: texture(&material.base_color_map),
            metallic: texture(&material.metallic_map),
            roughness: texture(&material.roughness_map),
            normal: texture(&material.normal_map),
            occlusion: texture(&material.occlusion_map),
            opacity: texture(&material.opacity_map),
            emissive: texture(&material.emissive_map),
        },
    }
}
