//! One output of a build, cut from the model that was run: a model that stays in its script cannot be
//! run alone.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{Mat4, Vec3};

use crate::Model;
use crate::content::Number;
use crate::made_of::{MadeOf, PartKind};
use crate::model::{Dressed, Material, Part, Volume};

/// What a model holds itself. Where it places another one, there is a part that holds nothing.
pub(super) struct Cut {
    /// Its root is where it is made, whatever the place it is given.
    pub model: Model,
    /// For each of its parts, the one of the whole model.
    pub parts: Vec<usize>,
    /// For each part of the whole model from the root of this one, the one of here. None for what is held
    /// by another model.
    pub own: Vec<Option<usize>>,
    /// For each of its materials, the one of the whole model.
    pub materials: Vec<usize>,
}

/// The first part after `at` and all that it holds: a part comes just before what it holds.
pub(crate) fn end_of(model: &Model, at: usize) -> usize {
    let after = model.parts.iter().skip(at + 1);
    let held = after.take_while(|part| part.parent.is_some_and(|parent| parent >= at));
    at + 1 + held.count()
}

pub(super) fn is_occurrence(model: &Model, made_of: &MadeOf, part: usize) -> bool {
    made_of.kind_of(model, part) == PartKind::Occurrence
}

/// Cuts the model whose root is the part `at`, which its script called `name`.
pub(super) fn cut(whole: &Model, made_of: &MadeOf, at: usize, name: &str) -> Cut {
    let end = end_of(whole, at);
    let mut cut = Cut {
        model: Model::default(),
        parts: Vec::new(),
        own: Vec::with_capacity(end - at),
        materials: Vec::new(),
    };
    let mut meshes: HashMap<usize, usize> = HashMap::new();
    let mut materials: HashMap<usize, usize> = HashMap::new();
    let mut textures: HashMap<usize, usize> = HashMap::new();
    for index in at..end {
        let part = &whole.parts[index];
        let is_root = index == at;
        let parent = match part.parent.filter(|_| !is_root) {
            None => None,
            Some(parent) => {
                let is_other = parent != at && is_occurrence(whole, made_of, parent);
                let own = cut.own[parent - at].filter(|_| !is_other);
                if own.is_none() {
                    cut.own.push(None);
                    continue;
                }
                own
            }
        };
        let is_placed = !is_root && is_occurrence(whole, made_of, index);
        let mesh = part.mesh.filter(|_| !is_placed).map(|mesh| {
            *meshes.entry(mesh).or_insert_with(|| {
                let mut own = whole.meshes[mesh].clone();
                for surface in &mut own.surfaces {
                    surface.material = surface.material.map(|material| {
                        *materials.entry(material).or_insert_with(|| {
                            let own = with_textures(whole, material, &mut cut.model, &mut textures);
                            cut.model.materials.push(own);
                            cut.materials.push(material);
                            cut.materials.len() - 1
                        })
                    });
                }
                cut.model.meshes.push(own);
                cut.model.meshes.len() - 1
            })
        });
        let own = if is_root {
            Part {
                name: name.to_owned(),
                rank: 1,
                parent,
                local: Mat4::IDENTITY,
                world: Mat4::IDENTITY,
                mesh,
                volume: part.volume.clone(),
            }
        } else {
            let above = parent.map_or(Mat4::IDENTITY, |parent| cut.model.parts[parent].world);
            Part {
                parent,
                world: above * part.local,
                mesh,
                volume: part.volume.clone().filter(|_| !is_placed),
                ..part.clone()
            }
        };
        cut.own.push(Some(cut.parts.len()));
        cut.parts.push(index);
        cut.model.parts.push(own);
    }
    let dressed = whole.dressed.iter().filter(|it| it.part == at);
    let dressed = dressed.map(|it| Dressed {
        part: 0,
        keys: it
            .keys
            .iter()
            .filter_map(|(material, key)| Some((*materials.get(material)?, key.clone())))
            .collect(),
        ..it.clone()
    });
    cut.model.dressed = dressed.collect();
    cut
}

/// A material of a model with its pictures, which are put in another one, each once.
pub(super) fn with_textures(
    whole: &Model,
    material: usize,
    into: &mut Model,
    known: &mut HashMap<usize, usize>,
) -> Material {
    let mut own = whole.materials[material].clone();
    for map in crate::export::maps_mut(&mut own).into_iter().flatten() {
        map.texture = *known.entry(map.texture).or_insert_with(|| {
            into.textures.push(whole.textures[map.texture].clone());
            into.textures.len() - 1
        });
    }
    own
}

/// A place in the mirror across X that Kassets puts in the shapes: what is placed there is mirrored too.
pub(crate) fn flipped(local: Mat4) -> Mat4 {
    let flip = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    flip * local * flip
}

/// What tells an occurrence from another one of the same run: two of one number are the same to the
/// last bit, and one of them is enough. The place it is given does not count.
pub(super) fn number_of(whole: &Model, made_of: &MadeOf, at: usize) -> String {
    let mut number = Number::default();
    let parts = whole.parts.iter().enumerate();
    for (index, part) in parts.take(end_of(whole, at)).skip(at) {
        let volume = part.volume.as_ref().map(|volume| match volume {
            Volume::Box(sides) => format!("{:?}", sides.to_array().map(f32::to_bits)),
            Volume::Shape(shape) => format!("{:?}", Arc::as_ptr(shape)),
        });
        let text = |all: &[Option<Arc<str>>]| all.get(index).cloned().flatten();
        let ranks = made_of.parts.get(index).cloned().flatten();
        // Its pieces go by them, and the model says neither.
        let matter = (
            made_of.matter(index),
            made_of.not_broken.get(index).copied().flatten(),
        );
        // By the parts of this one: another one has them elsewhere in the model.
        let holds = made_of.fixing_of(index);
        let holds = holds.and_then(|it| it.moved(|part| part.checked_sub(at)));
        let holds = holds.map(|it| it.ends);
        let made = (part.mesh, volume, ranks, text(&made_of.made_as), matter);
        // Its tube does not say its metres to the last bit.
        let rope = made_of.ropes.get(index).cloned().flatten();
        let rope = rope.map(|rope| {
            rope.line
                .iter()
                .map(|it| it[3].to_bits())
                .collect::<Vec<_>>()
        });
        let made = (made, rope);
        let said = if index == at {
            format!("{made:?} {}", made_of.is_in_a_mirror(index))
        } else {
            let place = (
                part.parent.map(|parent| parent - at),
                part.local.to_cols_array().map(f32::to_bits),
            );
            let names = (
                &part.name,
                part.rank,
                text(&made_of.labels),
                text(&made_of.ids),
                text(&made_of.roles),
            );
            format!("{made:?} {place:?} {names:?} {holds:?}")
        };
        number.add(said.as_bytes());
        number.add(b"\n");
    }
    number.digits()
}
