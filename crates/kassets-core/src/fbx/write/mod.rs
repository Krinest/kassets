//! Writes a model as an FBX, for the tools that read nothing else: binary, version 7400, without
//! compression, in centimetres, Y up and the front towards +Z.
//!
//! The pictures go in a folder beside, `<name>_textures`, as those of a GLB can. What the records are
//! is in `records`.

mod clips;
mod geometry;
mod materials;
pub(crate) mod pictures;
mod place;
mod records;

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use glam::Affine2;

use self::pictures::Known;
use self::records::{CREATION_TIME, FILE_ID, Record, VERSION, record};
use super::BINARY;
use crate::Model;
use crate::glb::disk::{self, Document, GENERATOR};
use crate::glb::materials::in_range;
use crate::glb::pictures::Images;
use crate::glb::{VOLUME_NAMED, WriteError, Written};
use crate::model::{DEEPEST, Material, Mesh, Part, Volume, VolumeShape, Volumes, too_deep};
use crate::motions::{Clip, Track};

/// In a metre. A unit of the file is one: it is what most tools take for granted.
const CENTIMETRES: f64 = 100.0;

/// The property of a `Null` that says its volume, in the unit of the file: see
/// [`Part::volume`](crate::model::Part::volume).
pub(crate) const VOLUME: &str = "KassetsVolume";

/// The object that holds those at the root. It is not in the file.
const ROOT: i64 = 0;
const DOCUMENT: i64 = 1;

/// The name of the material of the surfaces that have none.
const NEUTRAL: &str = "no material";

fn model(what: impl Into<String>) -> WriteError {
    WriteError::Model(what.into())
}

/// Writes a model as an FBX. The same model gives the same bytes.
///
/// The pictures are written first, in a folder beside, `<name>_textures`, under names that hold a
/// number of their content, so that the file of before keeps its own. The file is then written beside
/// and renamed: it is the one of before or the new one. A file that Kassets did not write is left,
/// unless `replace`.
pub fn write(model: &Model, path: &Path, replace: bool) -> Result<Written, WriteError> {
    write_volumes(model, path, replace, Volumes::Points)
}

/// The same, with the volumes held as it is said.
pub fn write_volumes(
    model: &Model,
    path: &Path,
    replace: bool,
    volumes: Volumes,
) -> Result<Written, WriteError> {
    write_beside(model, path, replace, volumes, &[], &[])
}

/// The same, with these files among its pictures, by their names: the distances of one picture. And
/// with these movements, each an animation stack under its name, of the parts of this model.
pub fn write_beside(
    model: &Model,
    path: &Path,
    replace: bool,
    volumes: Volumes,
    beside: &[(String, Vec<u8>)],
    clips: &[Clip],
) -> Result<Written, WriteError> {
    let make = |folder: &str| {
        let mut made = document(model, folder, volumes, clips)?;
        for (name, bytes) in beside {
            if made.beside.iter().all(|(known, _)| known != name) {
                made.beside.push((name.clone(), bytes.clone()));
            }
        }
        Ok(made)
    };
    disk::write(path, replace, is_ours, make, |_| Ok(()))
}

/// Whether the FBX there says that Kassets wrote it. It is said in the first records.
fn is_ours(path: &Path) -> bool {
    let mut start = Vec::new();
    let read = File::open(path).and_then(|file| file.take(1_024).read_to_end(&mut start));
    let mut creator = b"CreatorS".to_vec();
    creator.extend((GENERATOR.len() as u32).to_le_bytes());
    creator.extend(GENERATOR.as_bytes());
    let says = |bytes: &[u8]| bytes == creator;
    read.is_ok() && start.starts_with(BINARY) && start.windows(creator.len()).any(says)
}

/// The file and its pictures, which it looks for in `folder`, beside it, with its movements.
pub(crate) fn document(
    model: &Model,
    folder: &str,
    volumes: Volumes,
    clips: &[Clip],
) -> Result<Document, WriteError> {
    let mut tree = Tree::of(model, folder, volumes)?;
    // After all the others: they are numbered as without them.
    let animations = clips::animations(clips, model, &tree.numbers, &mut tree.last)?;
    let beside = tree.beside();
    let mut lost = tree.images.lost;
    let mut surfaces = model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
    if surfaces.any(|surface| !surface.tangents.is_empty()) {
        lost.push("the tangents are not written".to_owned());
    }
    // Two materials of the same name say the same.
    let mut said = HashSet::new();
    lost.retain(|what| said.insert(what.clone()));
    lost.extend(animations.lost);
    let kinds = [
        ("NodeAttribute", &tree.points),
        ("Geometry", &tree.shapes),
        ("Model", &tree.parts),
        ("Material", &tree.materials),
        ("Texture", &tree.textures),
        ("Video", &tree.videos),
        ("AnimationStack", &animations.stacks),
        ("AnimationLayer", &animations.layers),
        ("AnimationCurveNode", &animations.nodes),
        ("AnimationCurve", &animations.curves),
    ];
    // A file that fits its 4 GiB has fewer objects than this number can say.
    let kinds = kinds.map(|(kind, objects)| (kind, objects.len() as i32));
    let bytes = records::file(&[
        header(),
        record("FileId").value(FILE_ID),
        record("CreationTime").value(CREATION_TIME),
        record("Creator").value(GENERATOR),
        settings(),
        documents(DOCUMENT),
        record("References"),
        definitions(&kinds),
        record("Objects")
            .holds(tree.points)
            .holds(tree.shapes)
            .holds(tree.parts)
            .holds(tree.materials)
            .holds(tree.textures)
            .holds(tree.videos)
            .holds(animations.stacks)
            .holds(animations.layers)
            .holds(animations.nodes)
            .holds(animations.curves),
        record("Connections")
            .holds(tree.links)
            .holds(animations.links),
    ])?;
    Ok(Document {
        bytes,
        beside,
        lost,
    })
}

/// Whether the clip of a movement moves this part in the file.
pub(crate) fn moves(part: &Part, track: &Track) -> Result<bool, WriteError> {
    Ok(clips::is_moving(track, &place::values(part)?))
}

/// A mesh in the file.
struct Shape {
    number: i64,
    /// The numbers of its materials, in the order its polygons know them by. They are put on each
    /// part that uses the mesh: an FBX has no other place for them.
    materials: Vec<i64>,
}

/// The objects of the parts, and what holds what.
struct Tree<'a> {
    /// What a part without a mesh has in its place.
    points: Vec<Record>,
    shapes: Vec<Record>,
    /// In the order of the model: those that one part holds are read in the order of the file.
    parts: Vec<Record>,
    /// The number of each of them.
    numbers: Vec<i64>,
    /// Those of the model, in its order, then the one of the surfaces that have none.
    materials: Vec<Record>,
    /// What corners do to their coordinates, by set, for each material of the model.
    laid: Vec<Vec<(usize, Affine2)>>,
    textures: Vec<Record>,
    videos: Vec<Record>,
    links: Vec<Record>,
    /// The folder of the pictures.
    folder: &'a str,
    /// The pictures, and all that the files do not hold.
    images: Images<'a>,
    /// The textures that are written.
    known: Vec<Known>,
    /// By picture: its number, and its path from the file.
    files: HashMap<usize, (i64, String)>,
    /// The number of the last object. They are counted, and not drawn: the same model has the same
    /// ones.
    last: i64,
}

impl<'a> Tree<'a> {
    fn of(model: &'a Model, folder: &'a str, volumes: Volumes) -> Result<Self, WriteError> {
        let mut tree = Self {
            points: Vec::new(),
            shapes: Vec::new(),
            parts: Vec::with_capacity(model.parts.len()),
            numbers: Vec::with_capacity(model.parts.len()),
            materials: Vec::with_capacity(model.materials.len()),
            laid: Vec::with_capacity(model.materials.len()),
            textures: Vec::new(),
            videos: Vec::new(),
            links: Vec::new(),
            folder,
            images: Images::new(model),
            known: Vec::new(),
            files: HashMap::new(),
            last: DOCUMENT,
        };
        // One that nothing uses is written too, as in a GLB.
        let mut materials = Vec::with_capacity(model.materials.len());
        for material in &model.materials {
            materials.push(tree.material(material)?);
        }
        let mut neutral = [None; 2];
        // The number of each part, and how many are around it with itself.
        let mut parts: Vec<(i64, u32)> = Vec::with_capacity(model.parts.len());
        // By mesh of the model: it is written once, however many parts use it.
        let mut shapes: Vec<Option<Shape>> = model.meshes.iter().map(|_| None).collect();
        // The same for the shapes of the volumes, which several parts may share.
        let mut volume_shapes: HashMap<*const VolumeShape, i64> = HashMap::new();
        for part in &model.parts {
            let (parent, around) = match part.parent {
                None => (ROOT, 0),
                Some(at) => *parts
                    .get(at)
                    .ok_or_else(|| self::model("a part comes before the one that holds it"))?,
            };
            if around >= DEEPEST {
                return Err(self::model(too_deep()));
            }
            let mesh = part.mesh.map(|at| {
                let what = || format!("a part uses mesh {at}, which does not exist");
                let mesh = model.meshes.get(at).ok_or_else(|| self::model(what()));
                mesh.map(|mesh| (at, mesh))
            });
            // One without a triangle is not written, as in a GLB.
            let mesh = mesh.transpose()?.filter(|(_, mesh)| has_triangles(mesh));
            let volume = match (&part.volume, volumes) {
                (Some(volume), Volumes::Meshes) if part.mesh.is_none() => Some(volume),
                (Some(Volume::Shape(_)), _) if part.mesh.is_none() => {
                    let what = VOLUME_NAMED.to_owned();
                    if !tree.images.lost.contains(&what) {
                        tree.images.lost.push(what);
                    }
                    None
                }
                _ => None,
            };
            let volume_mesh = volume.map(|volume| volume.mesh(&part.name));
            let volume_mesh = volume_mesh.filter(|mesh| has_triangles(mesh));
            let (kind, held, painted) = match (mesh, volume_mesh) {
                (None, Some(shape)) => {
                    let key = match part.volume.as_ref() {
                        Some(Volume::Shape(it)) => Some(Arc::as_ptr(it)),
                        _ => None,
                    };
                    let number = match key.and_then(|key| volume_shapes.get(&key)) {
                        Some(&known) => known,
                        // Without a material: none of its polygons asks for one.
                        None => tree.shape(&shape, &materials, &mut neutral)?.number,
                    };
                    if let Some(key) = key {
                        volume_shapes.insert(key, number);
                    }
                    ("Mesh", number, &[][..])
                }
                (None, None) => ("Null", tree.point(part)?, &[][..]),
                (Some((at, mesh)), _) => {
                    if shapes[at].is_none() {
                        shapes[at] = Some(tree.shape(mesh, &materials, &mut neutral)?);
                    }
                    let shape = shapes[at].as_ref();
                    let shape = shape.expect("it was just made");
                    ("Mesh", shape.number, &shape.materials[..])
                }
            };
            let object = tree.next();
            let is_volume = kind == "Mesh" && part.mesh.is_none();
            tree.parts.push(object_of(part, object, kind, is_volume)?);
            tree.numbers.push(object);
            tree.links
                .extend([link(object, parent), link(held, object)]);
            tree.links
                .extend(painted.iter().map(|&material| link(material, object)));
            parts.push((object, around + 1));
        }
        Ok(tree)
    }

    fn next(&mut self) -> i64 {
        self.last += 1;
        self.last
    }

    fn point(&mut self, part: &Part) -> Result<i64, WriteError> {
        let number = self.next();
        let point = named("NodeAttribute", number, &part.name, "Null")?;
        self.points
            .push(point.holds([record("TypeFlags").value("Null")]));
        Ok(number)
    }

    fn material(&mut self, material: &Material) -> Result<i64, WriteError> {
        let number = self.next();
        let material = in_range(material, &mut self.images.lost)?;
        let dressed = pictures::dressed(&mut self.images, material)?;
        let object = materials::object(&dressed, number, &mut self.images.lost)?;
        self.materials.push(object);
        self.laid.push(dressed.laid);
        self.wear(&dressed.worn, number)?;
        Ok(number)
    }

    /// `materials` are the numbers of those of the model, and `neutral` the ones of the surfaces that
    /// have none, without colours on their corners and with some, once they are made.
    fn shape(
        &mut self,
        mesh: &Mesh,
        materials: &[i64],
        neutral: &mut [Option<i64>; 2],
    ) -> Result<Shape, WriteError> {
        let number = self.next();
        let slots = geometry::slots(mesh);
        let shape = named("Geometry", number, &mesh.name, "Mesh")?;
        // This is where a material that does not exist is refused.
        let records = geometry::records(mesh, materials.len(), &slots, &self.laid)?;
        self.shapes.push(shape.holds(records));
        let mut painted = Vec::with_capacity(slots.len());
        // A polygon chooses from the materials of its object: beside others, one without a material
        // would take the first of them.
        if slots.iter().any(Option::is_some) {
            let mut bare = mesh.surfaces.iter().filter(|s| s.material.is_none());
            let is_coloured = bare.any(|surface| !surface.colours.is_empty());
            let neutral = &mut neutral[usize::from(is_coloured)];
            for slot in slots {
                painted.push(match (slot, *neutral) {
                    (Some(at), _) => materials[at],
                    (None, Some(known)) => known,
                    (None, None) => *neutral.insert(self.neutral(is_coloured)?),
                });
            }
        }
        Ok(Shape {
            number,
            materials: painted,
        })
    }

    fn neutral(&mut self, is_coloured: bool) -> Result<i64, WriteError> {
        let what =
            "a surface without a material, beside others that have one, is given a neutral one";
        self.images.lost.push(format!("{what}, {NEUTRAL:?}"));
        let material = if is_coloured {
            Material::under_colours()
        } else {
            Material::default()
        };
        self.material(&Material {
            name: NEUTRAL.into(),
            ..material
        })
    }
}

fn has_triangles(mesh: &Mesh) -> bool {
    mesh.surfaces.iter().any(|s| !s.triangles.is_empty())
}

/// `is_volume` for the mesh of a volume, which a switch marks.
fn object_of(part: &Part, number: i64, kind: &str, is_volume: bool) -> Result<Record, WriteError> {
    let settings = [
        property("DefaultAttributeIndex", "int", "Integer").value(0),
        // Turned, then sized, as a matrix does it.
        property("InheritType", "enum", "").value(1),
    ];
    // In centimetres, as the shapes are. It is a property of the user's, as a tool lets one add.
    let volume = match &part.volume {
        _ if is_volume => {
            let head = [VOLUME, "bool", "", "U"];
            Some(head.into_iter().fold(record("P"), Record::value).value(1))
        }
        Some(Volume::Box(sides)) if kind == "Null" => {
            let sides = sides.as_dvec3() * CENTIMETRES;
            let head = [VOLUME, "Vector3D", "Vector", "U"];
            let volume = head.into_iter().fold(record("P"), Record::value);
            Some(sides.to_array().into_iter().fold(volume, Record::value))
        }
        _ => None,
    };
    let all = place::place(part)?
        .into_iter()
        .chain(settings)
        .chain(volume);
    Ok(named("Model", number, &part.name, kind)?.holds([
        record("Version").value(232),
        properties(all),
        record("Shading").value(true),
        record("Culling").value("CullingOff"),
    ]))
}

/// The date is no date: the file would be another each time. It is the one of [`CREATION_TIME`].
fn header() -> Record {
    let date = [
        ("Version", 1000),
        ("Year", 1970),
        ("Month", 1),
        ("Day", 1),
        ("Hour", 10),
        ("Minute", 0),
        ("Second", 0),
        ("Millisecond", 0),
    ];
    record("FBXHeaderExtension").holds([
        record("FBXHeaderVersion").value(1003),
        record("FBXVersion").value(VERSION),
        record("EncryptionType").value(0),
        record("CreationTimeStamp").holds(date.map(|(name, value)| record(name).value(value))),
        record("Creator").value(GENERATOR),
    ])
}

/// Y up, the front towards +Z, +X on the right of who looks at the front: the space of the model.
fn settings() -> Record {
    let axes = [
        ("UpAxis", 1),
        ("UpAxisSign", 1),
        ("FrontAxis", 2),
        ("FrontAxisSign", 1),
        ("CoordAxis", 0),
        ("CoordAxisSign", 1),
    ];
    let axes = axes.map(|(name, value)| property(name, "int", "Integer").value(value));
    // In centimetres.
    let units = ["UnitScaleFactor", "OriginalUnitScaleFactor"];
    let units = units.map(|name| property(name, "double", "Number").value(1.0));
    record("GlobalSettings").holds([
        record("Version").value(1000),
        properties(axes.into_iter().chain(units)),
    ])
}

fn documents(id: i64) -> Record {
    let scene = record("Document").value(id).value("Scene").value("Scene");
    record("Documents").holds([
        record("Count").value(1),
        scene.holds([record("RootNode").value(ROOT)]),
    ])
}

/// How many objects of each kind there are. What a kind holds when an object does not say it is left
/// to who reads.
fn definitions(kinds: &[(&'static str, i32)]) -> Record {
    let kinds = kinds.iter().filter(|(_, count)| *count > 0);
    let kinds = [("GlobalSettings", 1)].iter().chain(kinds);
    let all = kinds.clone().map(|(_, count)| count).sum::<i32>();
    record("Definitions")
        .holds([record("Version").value(100), record("Count").value(all)])
        .holds(kinds.map(|&(kind, count)| {
            let count = record("Count").value(count);
            record("ObjectType").value(kind).holds([count])
        }))
}

/// An object of `Objects`: its name is followed by its kind.
fn named(kind: &'static str, id: i64, name: &str, of: &str) -> Result<Record, WriteError> {
    named_as(kind, kind, id, name, of)
}

/// The same, of a kind that its name says another way: an `AnimationStack` is an `AnimStack`.
fn named_as(
    kind: &'static str,
    said: &str,
    id: i64,
    name: &str,
    of: &str,
) -> Result<Record, WriteError> {
    if name.contains('\0') {
        return Err(model(
            "a name of the model holds a zero, which ends it in an FBX",
        ));
    }
    let name = format!("{name}\0\x01{said}");
    Ok(record(kind).value(id).value(name).value(of))
}

fn properties(list: impl IntoIterator<Item = Record>) -> Record {
    record("Properties70").holds(list)
}

/// A property, before its value.
fn property(name: &str, kind: &str, label: &str) -> Record {
    [name, kind, label, ""]
        .into_iter()
        .fold(record("P"), Record::value)
}

/// `child` is in `parent`.
fn link(child: i64, parent: i64) -> Record {
    record("C").value("OO").value(child).value(parent)
}
