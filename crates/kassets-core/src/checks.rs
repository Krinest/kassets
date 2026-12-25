//! What is worth knowing about a model that was read, whatever file it comes from. Each check is a
//! warning: the model is shown all the same.

use std::collections::HashMap;

use crate::faces::{self, Turned};
use crate::facts::{PartFacts, Size};
use crate::model::{Map, Material, Model};
use crate::report::{Finding, FindingKind, Findings, quoted};

/// A model whose longest side is under this, in metres, was most likely exported in a wrong unit.
const SMALLEST: f64 = 0.01;
/// The same, over this.
const BIGGEST: f64 = 1000.0;

/// `size` and `parts` are those of the model as they are said, so that a finding never contradicts
/// them.
pub(crate) fn of(model: &Model, size: Option<Size>, parts: &[PartFacts]) -> Vec<Finding> {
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
    inside_out(model, parts, &mut findings);
    findings.into_vec()
}

/// The parts of a script that only their order tells apart: a change on one of them goes to another when
/// the script gives them otherwise. In a file, the tool that wrote it keeps their order.
pub fn same_names(parts: &[PartFacts]) -> Vec<Finding> {
    // The first of each name, and how many there are.
    let mut names: HashMap<_, (usize, usize)> = HashMap::new();
    for (at, part) in parts.iter().enumerate() {
        let of_name = names.entry((part.parent.as_deref(), part.name.as_str()));
        of_name.or_insert((at, 0)).1 += 1;
    }
    let several = names.into_values().filter(|(_, count)| *count > 1);
    let mut several: Vec<_> = several.collect();
    several.sort_unstable();
    let finding = |(first, count): (usize, usize)| {
        let path = parts[first].path.clone();
        let what = format!("{count} parts have this name here: only their order tells them apart");
        Finding::new(FindingKind::SameName, path.clone(), what).about(Some(path), None)
    };
    several.into_iter().map(finding).collect()
}

/// The parts whose triangles show their back. A mesh is judged once, whatever the parts that show it:
/// a mirrored part is drawn with its triangles turned over, so that its front is the one of the mesh.
fn inside_out(model: &Model, parts: &[PartFacts], findings: &mut Findings) {
    let both_sides = |material: Option<usize>| {
        material.is_some_and(|material| model.materials[material].double_sided)
    };
    let mut steps = faces::STEPS;
    let mut known: Vec<Option<Option<Turned>>> = vec![None; model.meshes.len()];
    for (part, facts) in model.parts.iter().zip(parts) {
        // One that is made flat has no inside.
        let mesh = part.mesh.filter(|_| part.world.determinant() != 0.0);
        let Some(mesh) = mesh else { continue };
        let judge = || faces::turned(&model.meshes[mesh], both_sides, &mut steps);
        let Some(Turned { triangles, of }) = *known[mesh].get_or_insert_with(judge) else {
            continue;
        };
        let name = quoted(&facts.path);
        let what = if triangles == of {
            format!("the part {name} is inside out")
        } else {
            format!("{triangles} of the {of} triangles of the part {name} are inside out")
        };
        let finding = Finding::new(FindingKind::InsideOut, "", what);
        findings.push(finding.about(Some(facts.path.clone()), None));
    }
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
            let key = model.material_key(material);
            let name = quoted(&key);
            let what = format!("the material {name} has a picture, and no texture coordinates");
            let finding = Finding::new(FindingKind::NoUvs, "", what);
            findings.push(finding.about(None, Some(key)));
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
