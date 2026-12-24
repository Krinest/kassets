//! What is worth knowing about a model that was read, whatever file it comes from. Each check is a
//! warning: the model is shown all the same.

use crate::facts::Size;
use crate::model::{Map, Material, Model};
use crate::report::{Finding, FindingKind, Findings, quoted};

/// A model whose longest side is under this, in metres, was most likely exported in a wrong unit.
const SMALLEST: f64 = 0.01;
/// The same, over this.
const BIGGEST: f64 = 1000.0;

/// `size` is the one of the model as it is said, so that a finding never contradicts it.
pub(crate) fn of(model: &Model, size: Option<Size>) -> Vec<Finding> {
    let mut findings = Findings::default();
    match size {
        None if model.animated && model.meshes.is_empty() => {
            let what = "it holds an animation and no mesh";
            findings.add(FindingKind::AnimationOnly, "", what);
        }
        None => findings.add(FindingKind::NothingShown, "", "nothing is shown"),
        Some(size) => {
            let longest = size.width.max(size.depth).max(size.height);
            if longest < SMALLEST {
                let what = "the model is under a centimetre: if its unit is wrong, `ka size set` corrects it";
                findings.add(FindingKind::TooSmall, "", what);
            } else if longest > BIGGEST {
                let what = "the model is over a kilometre: if its unit is wrong, `ka size set` corrects it";
                findings.add(FindingKind::TooBig, "", what);
            }
        }
    }
    without_uvs(model, &mut findings);
    findings.into_vec()
}

/// The surfaces that are shown and lack the coordinates a picture of their material is put with.
fn without_uvs(model: &Model, findings: &mut Findings) {
    let mut shown = vec![false; model.meshes.len()];
    for mesh in model.parts.iter().filter_map(|part| part.mesh) {
        shown[mesh] = true;
    }
    let meshes = model.meshes.iter().zip(shown);
    for surface in meshes.filter(|m| m.1).flat_map(|m| &m.0.surfaces) {
        let Some(material) = surface.material else {
            continue;
        };
        let sets = surface.uv_sets.len();
        let lacks = maps(&model.materials[material]).any(|map| map.uv_set >= sets);
        if lacks && !surface.triangles.is_empty() {
            let key = quoted(&model.material_key(material));
            let what = format!("the material {key} has a picture, and no texture coordinates");
            findings.add(FindingKind::NoUvs, "", what);
        }
    }
}

fn maps(material: &Material) -> impl Iterator<Item = &Map> {
    [
        &material.base_color_map,
        &material.opacity_map,
        &material.metallic_map,
        &material.roughness_map,
        &material.normal_map,
        &material.occlusion_map,
        &material.emissive_map,
    ]
    .into_iter()
    .flatten()
}
