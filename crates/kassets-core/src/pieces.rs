//! An assembly in pieces: a model for each source, and a description that says where each of its
//! occurrences goes. Nothing writes them in a project: it is kept for the adapters of the engines, which
//! will place them.
//!
//! It is cut from the model as it is seen, so that the pieces put together are the one file.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use glam::{Mat4, Vec3, Vec4};

use crate::changes::{Changes, Given, Target};
use crate::content::Number;
use crate::export::{Seen, maps_mut};
use crate::glb::WriteError;
use crate::kept;
use crate::made_of::MadeOf;
use crate::model::{Model, Part, Ranks, TextureSource, Volume, VolumeShape, key};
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
}

/// The pieces of a model, as they are written. Each one is made when it is asked for: they are never
/// held all together.
#[derive(Debug)]
pub struct Pieces<'a> {
    pub description: Vec<u8>,
    /// The model as it is seen, which they are cut from.
    pub(crate) model: &'a Model,
    /// Each piece once, in the order of their files.
    pub(crate) pieces: Vec<Piece>,
}

#[derive(Debug)]
pub(crate) struct Piece {
    /// From the folder of the description.
    pub file: String,
    pub name: String,
    pub region: Region,
}

impl Pieces<'_> {
    /// Each piece with its file, made in its turn.
    pub fn each(&self) -> impl Iterator<Item = (&str, Model)> {
        let all = self.pieces.iter();
        all.map(|it| (it.file.as_str(), piece(self.model, &it.region, &it.name)))
    }
}

/// The parts of a piece in the model as it is seen, its root first, in their order.
#[derive(Debug, Default)]
pub(crate) struct Region {
    pub parts: Vec<usize>,
    /// The rank of each among those of its name under the same parent, in the piece: a reader of its
    /// file counts them so.
    ranks: Vec<usize>,
    /// The place of each part in `parts`.
    index_of: HashMap<usize, usize>,
}

impl Region {
    pub(crate) fn of(model: &Model, parts: Vec<usize>) -> Self {
        let index_of: HashMap<usize, usize> =
            parts.iter().enumerate().map(|(i, p)| (*p, i)).collect();
        let mut counted = Ranks::default();
        let ranks = parts.iter().enumerate().map(|(at, &part)| {
            let parent = model.parts[part].parent;
            let parent = parent.and_then(|it| index_of.get(&it).copied());
            if at == 0 {
                1
            } else {
                counted.next(parent, &model.parts[part].name)
            }
        });
        Self {
            ranks: ranks.collect(),
            parts,
            index_of,
        }
    }

    /// The parent of one of its parts, in it. None for the root.
    fn parent(&self, model: &Model, at: usize) -> Option<usize> {
        if at == 0 {
            return None;
        }
        let parent = model.parts[self.parts[at]].parent?;
        self.index_of.get(&parent).copied()
    }

    /// The path of one of its parts, as a reader of the file of the piece finds it: from the root,
    /// which has the name of the piece.
    fn path(&self, model: &Model, part: usize, name: &str) -> Option<String> {
        let mut steps = Vec::new();
        let mut at = *self.index_of.get(&part)?;
        while at > 0 {
            steps.push(key(&model.parts[self.parts[at]].name, self.ranks[at]));
            at = self.parent(model, at)?;
        }
        steps.push(key(name, 1));
        steps.reverse();
        Some(steps.join("/"))
    }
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
pub fn cut<'a>(
    of: &Of,
    seen: &'a Seen,
    folder: &str,
    format: Format,
) -> Result<Pieces<'a>, WriteError> {
    let model = of.model;
    let shown = &seen.model;
    if shown.parts.is_empty() {
        let what = "everything is hidden: there is no piece to write";
        return Err(WriteError::Model(what.to_owned()));
    }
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
    let mut parts_of: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut region_of = vec![0; shown.parts.len()];
    for (now, before) in was.iter().enumerate() {
        let before = before.ok_or_else(|| WriteError::Model("a part came from nowhere".into()))?;
        let seen_owner = seen.became[owner[before]];
        let seen_owner = seen_owner.ok_or_else(|| {
            WriteError::Model("a part is there without the occurrence that holds it".into())
        })?;
        parts_of.entry(seen_owner).or_default().push(now);
        region_of[now] = seen_owner;
    }
    let regions: BTreeMap<usize, Region> = parts_of
        .into_iter()
        .map(|(occurrence, parts)| (occurrence, Region::of(shown, parts)))
        .collect();

    // What makes each piece: its source, whether it is mirrored, and the changes that reach it.
    let mut identities: Vec<(usize, String)> = Vec::new();
    for &occurrence in regions.keys() {
        let before = was[occurrence].unwrap_or_default();
        let mut identity = source_text(of, before);
        if of.made_of.mirrored.get(before).copied().unwrap_or_default() {
            identity.push_str("mirrored\n");
        }
        let reaching: BTreeSet<&str> = reached
            .iter()
            .filter(|(_, reaches)| reaches.contains(&before))
            .map(|(said, _)| said.as_str())
            .collect();
        for said in reaching {
            identity.push_str(&format!("changed {said}\n"));
        }
        identities.push((occurrence, identity));
    }
    // A source that does not always give the same: each of what it gives is told by its content, so
    // that a name never says another object, whatever the order of the occurrences.
    let mut contents = Contents::of(shown, of.root);
    let mut given: HashMap<&str, BTreeSet<String>> = HashMap::new();
    let mut content_of = Vec::with_capacity(identities.len());
    for (occurrence, identity) in &identities {
        let content = contents.of_region(&regions[occurrence]);
        given
            .entry(identity.as_str())
            .or_default()
            .insert(content.clone());
        content_of.push(content);
    }
    let several: HashSet<String> = given
        .into_iter()
        .filter(|(_, contents)| contents.len() > 1)
        .map(|(identity, _)| identity.to_owned())
        .collect();
    for ((_, identity), content) in identities.iter_mut().zip(content_of) {
        if several.contains(identity.as_str()) {
            identity.push_str(&format!("content {content}\n"));
        }
    }

    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut pieces = Vec::new();
    let mut piece_of: HashMap<usize, (String, String)> = HashMap::new();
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
                pieces.push((file.clone(), name.clone(), *occurrence));
            }
        }
        piece_of.insert(*occurrence, (file, name));
    }
    pieces.sort_by(|(a, ..), (b, ..)| a.cmp(b));

    let mut text = format!("{{\n  \"version\": {VERSION},\n  \"occurrences\": [");
    for (rank, &occurrence) in regions.keys().enumerate() {
        let part = &shown.parts[occurrence];
        let before = was[occurrence].unwrap_or_default();
        // The piece that holds it, and the part of that piece it is under.
        let (holder, parent) = match part.parent {
            Some(parent) => {
                let holder = region_of[parent];
                let (_, name) = &piece_of[&holder];
                let path = regions[&holder].path(shown, parent, name);
                let path = path.ok_or_else(|| {
                    WriteError::Model("a part is under no part of the piece that holds it".into())
                })?;
                (Some(shown.part_path(holder)), Some(path))
            }
            None => (None, None),
        };
        let label = of.made_of.labels.get(before).cloned().flatten();
        let (position, rotation, scale) = place(part)?;
        let word = |text: Option<&str>| match text {
            Some(text) => serde_json::Value::from(text).to_string(),
            None => "null".to_owned(),
        };
        if rank > 0 {
            text.push(',');
        }
        let numbers = |numbers: &[f32]| numbers_text(numbers, &part.name);
        text.push_str(&format!(
            "\n    {{\n      \"path\": {},\n      \"key\": {},\n      \"label\": {},\n      \
             \"piece\": {},\n      \"holder\": {},\n      \"parent\": {},\n      \
             \"position\": {},\n      \"rotation\": {},\n      \"scale\": {}\n    }}",
            word(Some(&shown.part_path(occurrence))),
            word(Some(&part.name)),
            word(label.as_deref()),
            word(Some(&piece_of[&occurrence].0)),
            word(holder.as_deref()),
            word(parent.as_deref()),
            numbers(&position)?,
            numbers(&rotation)?,
            numbers(&scale)?,
        ));
    }
    text.push_str(&format!(
        "\n  ],\n  \"volumes\": {}\n}}\n",
        volumes(shown, &regions, &pieces)?
    ));
    let mut regions = regions;
    let pieces = pieces.into_iter().map(|(file, name, occurrence)| Piece {
        file,
        name,
        region: regions.remove(&occurrence).unwrap_or_default(),
    });
    Ok(Pieces {
        description: text.into_bytes(),
        model: shown,
        pieces: pieces.collect(),
    })
}

/// The volumes of each piece, once however many times it is placed: the part that carries each, by its
/// path in the piece, and its box in the space of that part.
fn volumes(
    model: &Model,
    regions: &BTreeMap<usize, Region>,
    pieces: &[(String, String, usize)],
) -> Result<String, WriteError> {
    let mut all = Vec::new();
    for (file, name, occurrence) in pieces {
        let region = &regions[occurrence];
        for &part in &region.parts {
            // Another shape is in the file of the piece alone.
            let Some(Volume::Box(volume)) = model.parts[part].volume else {
                continue;
            };
            let path = region.path(model, part, name).unwrap_or_default();
            all.push(format!(
                "\n    {{\n      \"piece\": {},\n      \"path\": {},\n      \"box\": {}\n    }}",
                one_line(file),
                one_line(&path),
                numbers_text(&volume.to_array(), &model.parts[part].name)?,
            ));
        }
    }
    Ok(match all.is_empty() {
        true => "[]".to_owned(),
        false => format!("[{}\n  ]", all.join(",")),
    })
}

/// For each change, as a text, the parts of the model whose pieces it reaches: by their occurrences,
/// which are the parts that own them. A change of the model is said by its path; one of a variant
/// placed on an occurrence by its path from there and the source of that occurrence, so that it says
/// the same wherever the occurrence is.
fn reached(of: &Of, paths: &[String], owner: &[usize]) -> Vec<(String, BTreeSet<usize>)> {
    let model = of.model;
    let by_path: HashMap<&str, usize> = paths
        .iter()
        .enumerate()
        .map(|(part, path)| (path.as_str(), part))
        .collect();
    // An object reaches what holds it and what it holds; the material or the zone of one object
    // reaches its own piece. Each is said with its path, the text that tells it, and the occurrence
    // that wears it, if it is a placed variant.
    let mut said: Vec<(String, String, bool, Option<usize>)> = Vec::new();
    let mut targets =
        |changes: &Changes, within: &dyn Fn(&str) -> Option<String>, dressed: Option<usize>| {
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
                // From the part that wears the changes.
                let relative = match object {
                    Some(object) => within(object),
                    None => dressed.map(|_| String::new()),
                };
                let Some(relative) = relative else {
                    continue;
                };
                let (path, text) = match dressed {
                    None => (relative.clone(), one_line(&relative)),
                    Some(part) => {
                        let base = &paths[part];
                        let path = match relative.as_str() {
                            "" => base.clone(),
                            relative => format!("{base}/{relative}"),
                        };
                        let source = one_line(&source_text(of, part));
                        (path, format!("{} from {source}", one_line(&relative)))
                    }
                };
                said.push((path, text, whole, dressed));
            }
        };
    targets(of.changes, &|object| Some(object.to_owned()), None);
    for dressed in &model.dressed {
        let first = key(&dressed.name, 1);
        let within = |object: &str| {
            if dressed.holder {
                return Some(object.to_owned());
            }
            if object == first {
                return Some(String::new());
            }
            let rest = object.strip_prefix(&first)?.strip_prefix('/')?;
            Some(rest.to_owned())
        };
        targets(&dressed.changes, &within, Some(dressed.part));
    }

    // Those under a path are side by side once sorted.
    let mut occurrences: Vec<(&str, usize)> = (0..paths.len())
        .filter(|&part| owner[part] == part)
        .map(|part| (paths[part].as_str(), part))
        .collect();
    occurrences.sort_unstable();
    let mut reached: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for (path, text, whole, dressed) in said {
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
            reached.entry(text).or_default().extend(reaches);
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

/// What the parts of a piece are, as a number that holds nothing of where its occurrence is, nor of
/// the order of the model: each is known once.
struct Contents<'a> {
    model: &'a Model,
    root: &'a Path,
    meshes: HashMap<usize, String>,
    materials: HashMap<usize, String>,
    textures: HashMap<usize, String>,
    /// Those of the shapes of the volumes, which many parts may share.
    shapes: HashMap<*const VolumeShape, String>,
}

impl<'a> Contents<'a> {
    fn of(model: &'a Model, root: &'a Path) -> Self {
        Self {
            model,
            root,
            meshes: HashMap::new(),
            materials: HashMap::new(),
            textures: HashMap::new(),
            shapes: HashMap::new(),
        }
    }

    /// That of a piece. Its root has no name nor place of its own: those are of its occurrence.
    fn of_region(&mut self, region: &Region) -> String {
        let mut number = Number::default();
        for (at, &index) in region.parts.iter().enumerate() {
            let part = &self.model.parts[index];
            let mesh = part.mesh.map_or("-".to_owned(), |mesh| self.mesh(mesh));
            // A box as before a volume could be another shape.
            let volume = match &part.volume {
                None => "None".to_owned(),
                Some(Volume::Box(sides)) => {
                    format!("Some({:?})", sides.to_array().map(f32::to_bits))
                }
                Some(Volume::Shape(shape)) => {
                    let number = self.shapes.entry(Arc::as_ptr(shape));
                    let number = number.or_insert_with(|| shape.mesh.number());
                    format!("Some(shape {number})")
                }
            };
            let line = match region.parent(self.model, at) {
                None => format!("root {mesh} {volume}\n"),
                Some(parent) => {
                    let local = part.local.to_cols_array().map(f32::to_bits);
                    let name = one_line(&key(&part.name, region.ranks[at]));
                    format!("part {parent} {name} {local:?} {mesh} {volume}\n")
                }
            };
            number.add(line.as_bytes());
        }
        number.digits()
    }

    fn mesh(&mut self, mesh: usize) -> String {
        if let Some(known) = self.meshes.get(&mesh) {
            return known.clone();
        }
        // The materials by what they are, and not by their place in the model.
        let mut bare = self.model.meshes[mesh].clone();
        let mut materials = Vec::new();
        for surface in &mut bare.surfaces {
            let material = surface.material.take();
            materials.push(material.map_or("-".to_owned(), |it| self.material(it)));
        }
        let mut number = Number::default();
        number.add(bare.number().as_bytes());
        number.add(materials.join(" ").as_bytes());
        let digits = number.digits();
        self.meshes.insert(mesh, digits.clone());
        digits
    }

    fn material(&mut self, material: usize) -> String {
        if let Some(known) = self.materials.get(&material) {
            return known.clone();
        }
        let mut bare = self.model.materials[material].clone();
        let mut textures = Vec::new();
        for map in maps_mut(&mut bare).into_iter().flatten() {
            textures.push(self.texture(map.texture));
            map.texture = 0;
        }
        let mut number = Number::default();
        number.add(format!("{bare:?} {textures:?}").as_bytes());
        let digits = number.digits();
        self.materials.insert(material, digits.clone());
        digits
    }

    fn texture(&mut self, texture: usize) -> String {
        if let Some(known) = self.textures.get(&texture) {
            return known.clone();
        }
        let it = &self.model.textures[texture];
        let source = match &it.source {
            TextureSource::Embedded(bytes) => {
                let mut number = Number::default();
                number.add(bytes);
                format!("held {}", number.digits())
            }
            TextureSource::File(path) => {
                let file = kept::path_in(self.root, path);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                format!(
                    "file {}",
                    one_line(&file.unwrap_or_else(|| name.into_owned()))
                )
            }
            TextureSource::Missing(said) => format!("missing {}", one_line(said)),
        };
        let text = format!("{} {source}", one_line(&it.name));
        self.textures.insert(texture, text.clone());
        text
    }
}

/// The parts of a piece, the root at the origin under the name of the piece, with only what they use.
fn piece(model: &Model, region: &Region, name: &str) -> Model {
    let mut piece = Model::default();
    let mut meshes: HashMap<usize, usize> = HashMap::new();
    let mut materials: HashMap<usize, usize> = HashMap::new();
    let mut textures: HashMap<usize, usize> = HashMap::new();
    for (at, &index) in region.parts.iter().enumerate() {
        let part = &model.parts[index];
        let parent = region.parent(model, at);
        let is_root = at == 0;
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
            rank: region.ranks[at],
            parent,
            local,
            world,
            mesh,
            volume: part.volume.clone(),
        });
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

/// A position, a turn as a quaternion, and a size.
type Placed = ([f32; 3], [f32; 4], [f32; 3]);

/// Where a part is from the one that holds it: a position, a turn whose last number is not below
/// 0, and a size. One that is sheared or mirrored is refused: the mirrors are in the shapes.
fn place(part: &Part) -> Result<Placed, WriteError> {
    let local = part.local;
    if !local.is_finite() {
        return Err(not_a_place(&part.name, "is not a number"));
    }
    if !local.row(3).abs_diff_eq(Vec4::W, 1e-5) {
        return Err(not_a_place(
            &part.name,
            "is not one of a place, a turn and a size",
        ));
    }
    let [x, y, z] = [local.x_axis, local.y_axis, local.z_axis].map(Vec4::truncate);
    let across = |a: Vec3, b: Vec3| a.dot(b).abs() <= 1e-4 * a.length() * b.length();
    if [x, y, z].contains(&Vec3::ZERO) || !(across(x, y) && across(y, z) && across(z, x)) {
        return Err(not_a_place(
            &part.name,
            "is sheared or flattened, which a description cannot say",
        ));
    }
    if x.cross(y).dot(z) < 0.0 {
        return Err(not_a_place(
            &part.name,
            "is mirrored, which a description does not say",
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

fn not_a_place(name: &str, what: &str) -> WriteError {
    WriteError::Model(format!("the place of the part {} {what}", quoted(name)))
}

/// Numbers in the fewest digits that read them again, without a -0. One that is not a number, or
/// that is too large to be one in an f32, is refused.
fn numbers_text(numbers: &[f32], name: &str) -> Result<String, WriteError> {
    let mut all = Vec::with_capacity(numbers.len());
    for &number in numbers {
        if !number.is_finite() {
            return Err(not_a_place(name, "is not a number"));
        }
        let number: f32 = if number == 0.0 { 0.0 } else { number };
        // As an f32, which the shortest digits of its own read again.
        all.push(serde_json::to_string(&number).unwrap_or_default());
    }
    Ok(format!("[{}]", all.join(", ")))
}
