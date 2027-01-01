//! What is worth knowing about a model that was read, whatever file it comes from. Each check is a
//! warning: the model is shown all the same.

use std::collections::HashMap;

use crate::Folder;
use crate::checking::Checking;
use crate::conflicts;
use crate::faces::{self, Steps, Turned};
use crate::facts::{PartFacts, Size, SourceFacts};
use crate::known_parts::Kept;
use crate::limits::header_of;
use crate::model::{Channel, Map, Material, Model, Transparency};
use crate::project::FILE;
use crate::report::{Conflict, Finding, FindingKind, Findings, MOST_NAMES, quoted};
use crate::solids::grouped;
use crate::stretch::{self, Worn};
use crate::times;

/// A model whose longest side is under this, in metres, was most likely exported in a wrong unit.
pub(crate) const SMALLEST: f64 = 0.01;
/// The same, over this.
pub(crate) const BIGGEST: f64 = 1000.0;

impl Size {
    /// What is said of a model that is so small or so large. None for the others.
    pub fn finding(&self) -> Option<Finding> {
        let longest = self.longest();
        let (kind, what) = if longest < SMALLEST {
            let what =
                "the model is under a centimetre: if its unit is wrong, `ka size set` corrects it";
            (FindingKind::TooSmall, what)
        } else if longest > BIGGEST {
            let what =
                "the model is over a kilometre: if its unit is wrong, `ka size set` corrects it";
            (FindingKind::TooBig, what)
        } else {
            return None;
        };
        Some(Finding::new(kind, "", what))
    }
}

/// `size` and `parts` are those of the model as they are said, so that a finding never contradicts
/// them. None once it is given up.
pub(crate) fn of(
    model: &Model,
    size: Option<Size>,
    parts: &[PartFacts],
    folder: &Folder,
    checking: &Checking,
) -> Option<Vec<Finding>> {
    let mut findings = Findings::default();
    match size {
        None if model.animated && model.meshes.is_empty() => {
            let what = "it holds an animation and no mesh";
            findings.add(FindingKind::AnimationOnly, "", what);
        }
        None => findings.add(FindingKind::NothingShown, "", "nothing is shown"),
        Some(size) => {
            if let Some(finding) = size.finding() {
                findings.push(finding);
            }
        }
    }
    without_uvs(model, &mut findings);
    inside_out(model, parts, checking, &mut findings)?;
    checking.go_on()?;
    times::spent(times::PLANES, || {
        in_conflict(model, parts, checking, &mut findings)
    })?;
    checking.go_on()?;
    pictures(model, parts, (folder, checking), &mut findings)?;
    cut_without_holes(model, folder, &mut findings);
    Some(findings.into_vec())
}

/// The parts of a script that only their order tells apart: a change on one of them goes to another when
/// the script gives them otherwise. In a file, the tool that wrote it keeps their order.
pub(crate) fn same_names(parts: &[PartFacts], sources: &[SourceFacts]) -> Vec<Finding> {
    let mut names: HashMap<_, SameName> = HashMap::new();
    // Whatever their settings.
    let model = |part: &PartFacts| {
        let source = &sources[part.source?];
        Some((source.script.as_str(), source.line))
    };
    for (at, part) in parts.iter().enumerate() {
        let of_name = names.entry((part.parent.as_deref(), part.name.as_str()));
        let of_name = of_name.or_insert(SameName {
            first: at,
            count: 0,
            are_occurrences: true,
            are_of_one: true,
        });
        of_name.count += 1;
        of_name.are_occurrences &= part.source.is_some();
        of_name.are_of_one &= model(part) == model(&parts[of_name.first]);
    }
    let several = names.into_values().filter(|it| it.count > 1);
    let mut several: Vec<_> = several.collect();
    several.sort_unstable_by_key(|it| it.first);
    // The path of a script may be long, and be in as many findings as there are parts.
    let mut left = MOST_NAMES;
    let finding = |it: SameName| {
        let (first, count) = (&parts[it.first], it.count);
        let source = first.source.filter(|_| it.are_of_one);
        let name = source.map(|at| sources[at].name()).filter(|name| {
            let after = left.checked_sub(name.len());
            left = after.unwrap_or(left);
            after.is_some()
        });
        let what = if it.are_occurrences {
            let of = name.map(|name| format!(" of {name}")).unwrap_or_default();
            format!(
                "{} occurrences{of} have this name here: give each its own with :named",
                grouped(count as u64)
            )
        } else {
            format!(
                "{} parts have this name here: only their order tells them apart",
                grouped(count as u64)
            )
        };
        let path = first.path.clone();
        Finding::new(FindingKind::SameName, path.clone(), what).about(Some(path), None)
    };
    several.into_iter().map(finding).collect()
}

/// The parts of one name in one place.
struct SameName {
    first: usize,
    count: usize,
    /// Whether `:make` gave them all.
    are_occurrences: bool,
    /// Whether the same model did.
    are_of_one: bool,
}

/// The parts whose triangles show their back. A mesh is judged once, whatever the parts that show it:
/// a mirrored part is drawn with its triangles turned over, so that its front is the one of the mesh. None
/// once it is given up.
fn inside_out(
    model: &Model,
    parts: &[PartFacts],
    checking: &Checking,
    findings: &mut Findings,
) -> Option<()> {
    let both_sides = |material: Option<usize>| {
        material.is_some_and(|material| model.materials[material].double_sided)
    };
    let mut steps = Steps::of(faces::STEPS);
    let mut known: Vec<Option<Option<Turned>>> = vec![None; model.meshes.len()];
    for (part, facts) in model.parts.iter().zip(parts) {
        // One that is made flat has no inside.
        let mesh = part.mesh.filter(|_| part.world.determinant() != 0.0);
        let Some(mesh) = mesh else { continue };
        let turned = match known[mesh] {
            Some(turned) => turned,
            None => {
                checking.go_on()?;
                let turned = checking.turned(mesh, &model.meshes[mesh], both_sides, &mut steps);
                *known[mesh].insert(turned)
            }
        };
        let Some(Turned { triangles, of }) = turned else {
            continue;
        };
        let name = quoted(&facts.path);
        let what = if triangles == of {
            format!("the part {name} is inside out")
        } else {
            format!(
                "{} of the {} triangles of the part {name} are inside out",
                grouped(triangles as u64),
                grouped(of as u64)
            )
        };
        let finding = Finding::new(FindingKind::InsideOut, "", what);
        findings.push(finding.about(Some(facts.path.clone()), None));
    }
    Some(())
}

/// The parts whose picture is stretched, or is laid on coordinates that hold no surface. None once it is
/// given up.
fn pictures(
    model: &Model,
    parts: &[PartFacts],
    with: (&Folder, &Checking),
    findings: &mut Findings,
) -> Option<()> {
    let say = |worn: &Worn, part: &str, material: &Material| -> Vec<Finding> {
        let names = || (quoted(part), quoted(&material.key()));
        let stretched = worn.stretched().map(|(times, share)| {
            let ((part, wood), times, share) = (names(), times_said(times), percent(share));
            let what = format!(
                "the part {part} has the picture of {wood} stretched {times} times on {share}% of its \
                 surface: its texture coordinates do not follow its shape"
            );
            Finding::new(FindingKind::Stretched, "", what)
        });
        let flat = worn.flat().map(|share| {
            let ((part, wood), share) = (names(), percent(share));
            let what = format!(
                "the part {part} has texture coordinates without a surface on {share}% of its surface, \
                 under the picture of {wood}: the picture is drawn there as lines"
            );
            Finding::new(FindingKind::FlatUvs, "", what)
        });
        stretched.into_iter().chain(flat).collect()
    };
    let found = stretch::find(model, with, parts, say)?;
    for finding in found.findings {
        findings.push(finding);
    }
    if let Some(why) = found.not_left_out {
        let what = format!("no material is left out of the checks: {FILE}: {why}");
        findings.add(FindingKind::NotLeftOut, "", what);
    }
    Some(())
}

/// The materials cut out by the alpha of a picture that has none. Only the beginning of the picture is
/// read: a format without alpha says it there.
fn cut_without_holes(model: &Model, folder: &Folder, findings: &mut Findings) {
    for (at, material) in model.materials.iter().enumerate() {
        if !matches!(material.transparency, Transparency::Cutout(_)) {
            continue;
        }
        let holes = material.opacity_map.as_ref();
        let Some(holes) = holes.filter(|map| map.channel == Channel::Alpha) else {
            continue;
        };
        let texture = model.textures.get(holes.texture);
        let Some(header) = texture.and_then(|texture| header_of(folder, texture)) else {
            continue;
        };
        if header.alpha {
            continue;
        }
        let key = model.material_key(at);
        let what = format!(
            "the material {} is cut out by a picture without alpha: nothing is cut",
            quoted(&key)
        );
        let finding = Finding::new(FindingKind::CutsNothing, "", what);
        findings.push(finding.about(None, Some(key)));
    }
}

/// `5`, `5.2`, and no digit after the point from 10 up.
fn times_said(times: f64) -> String {
    if times < 9.95 {
        let said = format!("{times:.1}");
        said.trim_end_matches(".0").to_owned()
    } else {
        grouped(times.round() as u64)
    }
}

/// A share, as a whole number of hundredths.
pub(crate) fn percent(share: f64) -> f64 {
    (share * 100.0).round().min(100.0)
}

/// The materials, and the parts, that have faces in one plane: which one is seen changes with the view. None
/// once it is given up.
fn in_conflict(
    model: &Model,
    parts: &[PartFacts],
    checking: &Checking,
    findings: &mut Findings,
) -> Option<()> {
    let look = |known: &mut Kept| conflicts::of(model, checking, &mut known.planes);
    let Ok(all) = checking.parts.with(look)? else {
        let most = grouped(conflicts::MOST_TRIANGLES as u64);
        let what = format!(
            "faces that share a plane are not looked for: the model shows more than {most} triangles"
        );
        findings.add(FindingKind::NotRead, "", what);
        return Some(());
    };
    let mut left = MOST_NAMES;
    for found in all {
        let [(part, material), (other_part, other_material)] = found.sides;
        let key = |material: Option<usize>| material.map(|it| model.material_key(it));
        let (material, other_material) = (key(material), key(other_material));
        let (object, other_object) = (&parts[part].path, &parts[other_part].path);
        let keys = [&material, &other_material].into_iter().flatten();
        let names = object.len() + other_object.len() + keys.map(String::len).sum::<usize>();
        // Two long names may be in as many findings as there are parts.
        let Some(after) = left.checked_sub(names) else {
            return Some(());
        };
        left = after;

        let of = |key: &Option<String>| match key {
            Some(key) => format!("(material {})", quoted(key)),
            None => "(no material)".to_owned(),
        };
        let one = format!("the part {} {}", quoted(object), of(&material));
        let other = match other_part == part {
            true => format!("the same part {}", of(&other_material)),
            false => format!("the part {} {}", quoted(other_object), of(&other_material)),
        };
        let least = if found.is_cut { "at least " } else { "" };
        let area = square_metres(found.area);
        // To the millimetre. Adding 0 makes -0 a 0.
        let [x, y, z] = found.at.to_array().map(|v| (v * 1e3).round() / 1e3 + 0.0);
        let what = format!(
            "faces of {one} and of {other} share a plane on {least}{area} m², around ({x}, {y}, {z}): \
             they flicker"
        );
        let conflict = Conflict {
            sides: found.sides,
            object: other_object.clone(),
            material: other_material,
            area_m2: (found.area * 1e6).round() / 1e6,
            at_m: [x, y, z],
            lines: None,
        };
        let finding = Finding::new(FindingKind::FacesInConflict, "", what);
        findings.push(Finding {
            conflict: Some(Box::new(conflict)),
            ..finding.about(Some(object.clone()), material)
        });
    }
    Some(())
}

/// An area with the three digits that tell something.
fn square_metres(area: f64) -> String {
    let decimals = (2.0 - area.log10().floor()).clamp(0.0, 6.0) as usize;
    format!("{area:.decimals$}")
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

/// The pictures of a material, that of its colour first.
pub(crate) fn maps(material: &Material) -> impl Iterator<Item = &Map> {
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
