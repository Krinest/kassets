//! An assembly in pieces: a model for each source, and a description that says where each of its
//! occurrences goes. `docs/pieces.md` says it for whoever reads it.
//!
//! It is cut from the model as it is seen, so that the pieces put together are the one file.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use glam::{Mat4, Vec3, Vec4};

use crate::changes::{Changes, Given, Target};
use crate::content::Number;
use crate::export::{Seen, maps_mut};
use crate::glb::WriteError;
use crate::kept;
use crate::made_of::MadeOf;
use crate::model::{Model, Part};
use crate::report::quoted;

/// The one of the description. It is raised when a field changes its meaning, and only then.
pub const VERSION: u32 = 1;

/// How the pieces are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Glb,
    Fbx,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Glb => "glb",
            Self::Fbx => "fbx",
        }
    }

    /// That of a file, by its extension.
    pub fn of_file(file: &str) -> Option<Self> {
        let extension = Path::new(file).extension()?.to_str()?;
        [Self::Glb, Self::Fbx]
            .into_iter()
            .find(|it| extension.eq_ignore_ascii_case(it.extension()))
    }
}

/// The pieces of a model, as they are written.
#[derive(Debug)]
pub struct Pieces {
    pub description: Vec<u8>,
    /// Each piece once, by its file from the folder of the description, in the order of the names.
    pub pieces: Vec<(String, Model)>,
}

/// The folder of the pieces, beside the description: `street_pieces`. None when the path names no
/// file.
pub fn folder_of(description: &Path) -> Option<String> {
    let stem = description.file_stem()?.to_string_lossy();
    Some(format!("{stem}_pieces"))
}

/// What the model was made of, and what was changed on it.
pub struct Of<'a> {
    /// The model the changes were put on, its zones included: that of [`Seen::became`].
    pub model: &'a Model,
    pub changes: &'a Changes,
    pub made_of: &'a MadeOf,
    /// The root of the project: the paths of the sources go from it.
    pub root: &'a Path,
}

/// Cuts the model as it is seen in pieces. `folder` is that of the pieces, from the folder of the
/// description. The same model gives the same bytes and the same names.
pub fn cut(of: &Of, seen: &Seen, folder: &str, format: Format) -> Result<Pieces, WriteError> {
    let model = of.model;
    let shown = &seen.model;
    // What each part was in the model, by the part it became.
    let mut was = vec![None; shown.parts.len()];
    for (before, became) in seen.became.iter().enumerate() {
        if let Some(now) = *became {
            was[now] = Some(before);
        }
    }
    // Ownership is found in the model, where a part that is hidden is still under its occurrence.
    let is_occurrence: Vec<bool> = (0..model.parts.len())
        .map(|part| {
            model.parts[part].parent.is_none()
                || of.made_of.parts.get(part).is_some_and(Option::is_some)
        })
        .collect();
    let mut owner = vec![0; model.parts.len()];
    for (index, part) in model.parts.iter().enumerate() {
        owner[index] = match part.parent {
            Some(parent) if !is_occurrence[index] => owner[parent],
            _ => index,
        };
    }
    let paths: Vec<String> = (0..model.parts.len())
        .map(|part| model.part_path(part))
        .collect();
    let reached = reached(of, &paths, &owner);

    // The occurrences that are there, and the parts of each piece, in the order of the parts.
    let mut regions: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (now, before) in was.iter().enumerate() {
        let before = before.ok_or_else(|| WriteError::Model("a part came from nowhere".into()))?;
        let seen_owner = seen.became[owner[before]];
        let seen_owner = seen_owner.ok_or_else(|| {
            WriteError::Model("a part is there without the occurrence that holds it".into())
        })?;
        regions.entry(seen_owner).or_default().push(now);
    }

    // What makes each piece, then what is in it.
    let numbers = mesh_numbers(shown);
    let mut identities: Vec<(usize, String)> = Vec::new();
    for &occurrence in regions.keys() {
        let before = was[occurrence].unwrap_or_default();
        let mut identity = source_text(of, before);
        let reaching: BTreeSet<&str> = reached
            .iter()
            .filter(|(_, reaches)| reaches.contains(&before))
            .map(|(path, _)| path.as_str())
            .collect();
        for path in reaching {
            identity.push_str(&format!("changed {}\n", one_line(path)));
        }
        identities.push((occurrence, identity));
    }
    // One that its source does not always give the same is told apart by its first occurrence.
    let mut contents: HashMap<String, Vec<(Vec<Step>, String)>> = HashMap::new();
    for (occurrence, identity) in identities.iter_mut() {
        let occurrence = *occurrence;
        let content = steps(shown, &regions[&occurrence], &numbers);
        let known = contents.entry(identity.clone()).or_default();
        match known.iter().position(|(it, _)| *it == content) {
            Some(0) => {}
            Some(at) => identity.push_str(&known[at].1),
            None if known.is_empty() => known.push((content, String::new())),
            None => {
                let first = format!("first {}\n", one_line(&shown.part_path(occurrence)));
                identity.push_str(&first);
                known.push((content, first));
            }
        }
    }

    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut pieces = Vec::new();
    let mut piece_of: HashMap<usize, String> = HashMap::new();
    for (occurrence, identity) in &identities {
        let before = was[*occurrence].unwrap_or_default();
        let mut number = Number::default();
        number.add(identity.as_bytes());
        let digits = number.digits();
        let name = format!("{}-{}", stem(of, before), &digits[..8]);
        let file = format!("{folder}/{name}.{}", format.extension());
        match names.get(&name) {
            Some(known) if known == identity => {}
            Some(_) => {
                let what = format!("two pieces would have the name {name}");
                return Err(WriteError::Model(what));
            }
            None => {
                names.insert(name.clone(), identity.clone());
                pieces.push((file.clone(), piece(shown, &regions[occurrence], &name)));
            }
        }
        piece_of.insert(*occurrence, file);
    }
    pieces.sort_by(|(a, _), (b, _)| a.cmp(b));

    let mut text = format!("{{\n  \"version\": {VERSION},\n  \"occurrences\": [");
    for (rank, &occurrence) in regions.keys().enumerate() {
        let part = &shown.parts[occurrence];
        let before = was[occurrence].unwrap_or_default();
        let holder = part.parent.map(|parent| {
            let mut at = parent;
            while let (false, Some(parent)) = (regions.contains_key(&at), shown.parts[at].parent) {
                at = parent;
            }
            shown.part_path(at)
        });
        let label = of.made_of.labels.get(before).cloned().flatten();
        let (position, rotation, scale) = place(part)?;
        let word = |text: Option<&str>| match text {
            Some(text) => serde_json::Value::from(text).to_string(),
            None => "null".to_owned(),
        };
        if rank > 0 {
            text.push(',');
        }
        text.push_str(&format!(
            "\n    {{\n      \"path\": {},\n      \"key\": {},\n      \"label\": {},\n      \
             \"piece\": {},\n      \"holder\": {},\n      \"position\": {},\n      \
             \"rotation\": {},\n      \"scale\": {}\n    }}",
            word(Some(&shown.part_path(occurrence))),
            word(Some(&part.name)),
            word(label.as_deref()),
            word(Some(&piece_of[&occurrence])),
            word(holder.as_deref()),
            numbers_text(&position),
            numbers_text(&rotation),
            numbers_text(&scale),
        ));
    }
    text.push_str("\n  ]\n}\n");
    Ok(Pieces {
        description: text.into_bytes(),
        pieces,
    })
}

/// For each path that a change is on, the parts of the model whose pieces it reaches: by their
/// occurrences, which are the parts that own them.
fn reached(of: &Of, paths: &[String], owner: &[usize]) -> Vec<(String, BTreeSet<usize>)> {
    let model = of.model;
    let by_path: HashMap<&str, usize> = paths
        .iter()
        .enumerate()
        .map(|(part, path)| (path.as_str(), part))
        .collect();
    // An object reaches what holds it and what it holds; the material or the zone of one object
    // reaches its own piece.
    let mut said: Vec<(String, bool, Option<usize>)> = Vec::new();
    let mut targets =
        |changes: &Changes, rebased: &dyn Fn(&str) -> Option<String>, at: Option<usize>| {
            let all = changes.iter().map(|(target, _)| target.clone());
            let all = all.chain(changes.zones().map(|(target, _)| target.clone()));
            for target in all {
                let (object, whole) = match &target {
                    Target::Object(object) => (Some(object.as_str()), true),
                    Target::MaterialOf { object, .. } | Target::Zone { object, .. } => {
                        (Some(object.as_str()), false)
                    }
                    Target::Model | Target::Material(_) => (None, true),
                };
                let path = match object {
                    Some(object) => rebased(object),
                    None => at.map(|part| paths[part].clone()),
                };
                if let Some(path) = path {
                    said.push((path, whole, at));
                }
            }
        };
    targets(of.changes, &|object| Some(object.to_owned()), None);
    for dressed in &model.dressed {
        let base = &paths[dressed.part];
        let first = crate::model::key(&dressed.name, 1);
        let rebased = |object: &str| {
            if dressed.holder {
                return Some(format!("{base}/{object}"));
            }
            if object == first {
                return Some(base.clone());
            }
            let rest = object.strip_prefix(&first)?.strip_prefix('/')?;
            Some(format!("{base}/{rest}"))
        };
        targets(&dressed.changes, &rebased, Some(dressed.part));
    }

    // Those under a path are side by side once sorted.
    let mut occurrences: Vec<(&str, usize)> = (0..paths.len())
        .filter(|&part| owner[part] == part)
        .map(|part| (paths[part].as_str(), part))
        .collect();
    occurrences.sort_unstable();
    let mut reached: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for (path, whole, dressed) in said {
        let mut reaches = BTreeSet::new();
        if let Some(&part) = by_path.get(path.as_str()) {
            reaches.insert(owner[part]);
        }
        if whole {
            let under = format!("{path}/");
            let from = occurrences.partition_point(|(other, _)| *other < under.as_str());
            let inside = occurrences[from..].iter();
            let inside = inside.take_while(|(other, _)| other.starts_with(&under));
            reaches.extend(inside.map(|(_, part)| *part));
        }
        // A variant placed on an occurrence is in what makes it already.
        if let Some(dressed) = dressed {
            reaches.remove(&dressed);
        }
        if !reaches.is_empty() {
            reached.entry(path).or_default().extend(reaches);
        }
    }
    reached.into_iter().collect()
}

/// What the source of an occurrence is, as a text that holds nothing of the machine.
fn source_text(of: &Of, part: usize) -> String {
    let given = of.made_of.parts.get(part).cloned().flatten();
    let Some(source) = given.and_then(|it| of.made_of.sources.get(*it.first()?).cloned()) else {
        return "source -\n".to_owned();
    };
    let in_project = |path: &Path| kept::path_in(of.root, path).unwrap_or_default();
    let mut text = format!("source {}\n", one_line(&in_project(&source.script)));
    let line = source.line.map_or("-".to_owned(), |line| line.to_string());
    text.push_str(&format!("line {line}\n"));
    let file = source.file.as_deref().map(in_project);
    text.push_str(&format!(
        "file {}\n",
        one_line(file.as_deref().unwrap_or("-"))
    ));
    let variant = source.variant.as_deref().unwrap_or("-");
    text.push_str(&format!("variant {}\n", one_line(variant)));
    let mut settings: Vec<(String, String)> = source
        .settings
        .iter()
        .map(|(name, given)| {
            let value = match given {
                Given::Number(number) => serde_json::Value::from(*number).to_string(),
                Given::Switch(switch) => switch.to_string(),
                Given::Word(word) => serde_json::Value::from(word.as_str()).to_string(),
            };
            (name.clone(), value)
        })
        .collect();
    settings.sort();
    for (name, value) in settings {
        text.push_str(&format!(
            "setting {} {}\n",
            one_line(&name),
            one_line(&value)
        ));
    }
    text
}

/// The name of the source of an occurrence, made one for a file.
fn stem(of: &Of, part: usize) -> String {
    let given = of.made_of.parts.get(part).cloned().flatten();
    let source = given.and_then(|it| of.made_of.sources.get(*it.first()?).cloned());
    let path = source.map(|it| it.file.unwrap_or(it.script));
    let stem = path.as_deref().and_then(Path::file_stem);
    kept::slug(&stem.unwrap_or_default().to_string_lossy(), "piece")
}

/// A text on one line, whatever it holds.
fn one_line(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// The meshes by what they are: two of one number are the same.
fn mesh_numbers(model: &Model) -> Vec<usize> {
    let mut known: HashMap<String, usize> = HashMap::new();
    let all = model.meshes.iter().enumerate();
    all.map(|(index, mesh)| *known.entry(mesh.number()).or_insert(index))
        .collect()
}

/// A part of a piece, as it tells it from another: what holds it, its name, its place and what it
/// shows. The root has no name nor place of its own: those are of its occurrence.
#[derive(PartialEq)]
struct Step {
    parent: Option<usize>,
    name: String,
    local: [u32; 16],
    mesh: Option<usize>,
}

fn steps(model: &Model, region: &[usize], numbers: &[usize]) -> Vec<Step> {
    let index_of: HashMap<usize, usize> = region.iter().enumerate().map(|(i, p)| (*p, i)).collect();
    region
        .iter()
        .enumerate()
        .map(|(at, &part)| {
            let part = &model.parts[part];
            let is_root = at == 0;
            Step {
                parent: part
                    .parent
                    .and_then(|parent| index_of.get(&parent).copied()),
                name: if is_root {
                    String::new()
                } else {
                    part.name.clone()
                },
                local: if is_root {
                    [0; 16]
                } else {
                    part.local.to_cols_array().map(f32::to_bits)
                },
                mesh: part.mesh.map(|mesh| numbers[mesh]),
            }
        })
        .collect()
}

/// The parts of a piece, the root at the origin under the name of the piece, with only what they use.
fn piece(model: &Model, region: &[usize], name: &str) -> Model {
    let mut piece = Model::default();
    let mut index_of: HashMap<usize, usize> = HashMap::new();
    let mut meshes: HashMap<usize, usize> = HashMap::new();
    let mut materials: HashMap<usize, usize> = HashMap::new();
    let mut textures: HashMap<usize, usize> = HashMap::new();
    for (at, &index) in region.iter().enumerate() {
        let part = &model.parts[index];
        let is_root = at == 0;
        let parent = if is_root {
            None
        } else {
            part.parent
                .and_then(|parent| index_of.get(&parent).copied())
        };
        let local = if is_root { Mat4::IDENTITY } else { part.local };
        let world = parent.map_or(local, |parent| piece.parts[parent].world * local);
        let mesh = part.mesh.map(|mesh| match meshes.get(&mesh) {
            Some(&known) => known,
            None => {
                let mut copy = model.meshes[mesh].clone();
                for surface in &mut copy.surfaces {
                    surface.material = surface.material.map(|material| {
                        own_material(model, &mut piece, material, &mut materials, &mut textures)
                    });
                }
                piece.meshes.push(copy);
                meshes.insert(mesh, piece.meshes.len() - 1);
                piece.meshes.len() - 1
            }
        });
        piece.parts.push(Part {
            name: if is_root {
                name.to_owned()
            } else {
                part.name.clone()
            },
            rank: if is_root { 1 } else { part.rank },
            parent,
            local,
            world,
            mesh,
        });
        index_of.insert(index, piece.parts.len() - 1);
    }
    piece
}

/// The place of a material of the model in a piece, which takes it with its textures the first time.
fn own_material(
    model: &Model,
    piece: &mut Model,
    material: usize,
    materials: &mut HashMap<usize, usize>,
    textures: &mut HashMap<usize, usize>,
) -> usize {
    if let Some(&known) = materials.get(&material) {
        return known;
    }
    let mut copy = model.materials[material].clone();
    for map in maps_mut(&mut copy).into_iter().flatten() {
        map.texture = match textures.get(&map.texture) {
            Some(&known) => known,
            None => {
                piece.textures.push(model.textures[map.texture].clone());
                textures.insert(map.texture, piece.textures.len() - 1);
                piece.textures.len() - 1
            }
        };
    }
    piece.materials.push(copy);
    materials.insert(material, piece.materials.len() - 1);
    piece.materials.len() - 1
}

/// Where a part is from the one that holds it: a position, a turn whose last number is not below
/// 0, and a size. One that is sheared is refused, as in a GLB.
fn place(part: &Part) -> Result<([f32; 3], [f32; 4], [f32; 3]), WriteError> {
    let wrong = |what: &str| {
        let name = quoted(&part.name);
        WriteError::Model(format!("the place of the part {name} {what}"))
    };
    let local = part.local;
    if !local.is_finite() {
        return Err(wrong("is not a number"));
    }
    if !local.row(3).abs_diff_eq(Vec4::W, 1e-5) {
        return Err(wrong("is not one of a place, a turn and a size"));
    }
    let [x, y, z] = [local.x_axis, local.y_axis, local.z_axis].map(Vec4::truncate);
    let across = |a: Vec3, b: Vec3| a.dot(b).abs() <= 1e-4 * a.length() * b.length();
    if [x, y, z].contains(&Vec3::ZERO) || !(across(x, y) && across(y, z) && across(z, x)) {
        return Err(wrong(
            "is sheared or flattened, which a description cannot say",
        ));
    }
    let (scale, rotation, position) = local.to_scale_rotation_translation();
    let rotation = if rotation.w < 0.0 {
        -rotation
    } else {
        rotation
    };
    Ok((position.to_array(), rotation.to_array(), scale.to_array()))
}

/// Numbers in the fewest digits that read them again, without a -0.
fn numbers_text(numbers: &[f32]) -> String {
    let all = numbers.iter().map(|&number| {
        let number: f32 = if number == 0.0 { 0.0 } else { number };
        // As an f32, which the shortest digits of its own read again.
        serde_json::to_string(&number).unwrap_or_default()
    });
    format!("[{}]", all.collect::<Vec<_>>().join(", "))
}
