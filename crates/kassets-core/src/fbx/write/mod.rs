//! Writes a model as an FBX, for the tools that read nothing else: binary, version 7400, without
//! compression, in centimetres, Y up and the front towards +Z.
//!
//! One part, for now, without its materials. What the records are is in `records`.

mod geometry;
mod records;

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use glam::Mat4;

use self::records::{CREATION_TIME, FILE_ID, Record, VERSION, record};
use super::BINARY;
use crate::Model;
use crate::glb::disk::{self, GENERATOR};
use crate::glb::{WriteError, Written};
use crate::model::{Mesh, Part};

/// In a metre. A unit of the file is one: it is what most tools take for granted.
const CENTIMETRES: f64 = 100.0;

/// The object that holds those at the root. It is not in the file.
const ROOT: i64 = 0;

fn model(what: impl Into<String>) -> WriteError {
    WriteError::Model(what.into())
}

/// Writes a model as an FBX. The same model gives the same bytes.
///
/// The file is written beside, then renamed: it is the one of before or the new one. One that
/// Kassets did not write is left, unless `replace`.
pub fn write(model: &Model, path: &Path, replace: bool) -> Result<Written, WriteError> {
    // A link stays a link.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let was_there = path.exists();
    if was_there && !replace && !is_ours(&path) {
        return Err(WriteError::Foreign(path));
    }
    let (bytes, lost) = bytes(model)?;
    disk::place(&path, &bytes, !was_there && !replace, &mut |_| Ok(()))?;
    Ok(Written { lost })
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

/// The bytes of the file, and what it does not hold as the model does.
fn bytes(model: &Model) -> Result<(Vec<u8>, Vec<String>), WriteError> {
    let (part, mesh) = only_part(model)?;
    let mut lost = Vec::new();
    if !model.materials.is_empty() {
        lost.push("the materials are not written".to_owned());
    }
    if mesh.surfaces.iter().any(|s| !s.tangents.is_empty()) {
        lost.push("the tangents are not written".to_owned());
    }

    // Counted, and not drawn: the same model has the same ones.
    let (document, shape, object) = (1, 2, 3);
    let objects = vec![
        named("Geometry", shape, &mesh.name, "Mesh")?
            .holds(geometry::records(mesh, model.materials.len())?),
        named("Model", object, &part.name, "Mesh")?.holds([
            record("Version").value(232),
            properties([
                property("DefaultAttributeIndex", "int", "Integer").value(0),
                // Turned, then sized, as a matrix does it.
                property("InheritType", "enum", "").value(1),
            ]),
            record("Shading").value(true),
            record("Culling").value("CullingOff"),
        ]),
    ];
    let connections = [link(object, ROOT), link(shape, object)];
    let bytes = records::file(&[
        header(),
        record("FileId").value(FILE_ID),
        record("CreationTime").value(CREATION_TIME),
        record("Creator").value(GENERATOR),
        settings(),
        documents(document),
        record("References"),
        definitions(&[("Geometry", 1), ("Model", 1)]),
        record("Objects").holds(objects),
        record("Connections").holds(connections),
    ])?;
    Ok((bytes, lost))
}

/// The one part of a model that can be written.
fn only_part(model: &Model) -> Result<(&Part, &Mesh), WriteError> {
    let [part] = &model.parts[..] else {
        return Err(self::model("an FBX is written with one part only, for now"));
    };
    if part.local != Mat4::IDENTITY {
        return Err(self::model(
            "an FBX is written of a part that is not moved, for now",
        ));
    }
    let mesh = part.mesh.and_then(|at| model.meshes.get(at));
    let mesh = mesh.filter(|mesh| mesh.surfaces.iter().any(|s| !s.triangles.is_empty()));
    let mesh = mesh.ok_or_else(|| self::model("the part has no triangle"))?;
    Ok((part, mesh))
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
    if name.contains('\0') {
        return Err(model(
            "a name of the model holds a zero, which ends it in an FBX",
        ));
    }
    let name = format!("{name}\0\x01{kind}");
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
