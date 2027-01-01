//! What is checked of a mesh is kept from a model to the next: by count, never by a time, and what is said is
//! that of a check that knows nothing.

use std::cell::Cell;
use std::path::Path;

use kassets_core::boxes::Boxes;
use kassets_core::checking::{Checking, KnownMeshes};
use kassets_core::facts::Facts;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::known_parts::KnownParts;
use kassets_core::model::{Material, Mesh, Model, Part, Surface};
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Folder, Reading};

/// A box of one material.
fn a_box(name: &str, size: f64, material: usize) -> Mesh {
    let budget = &mut Budget::default();
    let solid = cuboid([size; 3], 0.0, Detail::Fine, budget).unwrap();
    Mesh {
        name: name.into(),
        surfaces: vec![Surface {
            material: Some(material),
            ..solid.surface(None, budget).unwrap()
        }],
    }
}

/// With its triangles turned over.
fn inside_out(mut mesh: Mesh) -> Mesh {
    for surface in &mut mesh.surfaces {
        surface.triangles.iter_mut().for_each(|it| it.swap(1, 2));
        surface.normals.iter_mut().for_each(|it| *it = -*it);
    }
    mesh
}

/// With its first triangle twice.
fn doubled(mut mesh: Mesh) -> Mesh {
    let first = mesh.surfaces[0].triangles[0];
    mesh.surfaces[0].triangles.push(first);
    mesh
}

fn put(name: &str, mesh: usize, x: f32) -> Part {
    let world = Mat4::from_translation(Vec3::X * x);
    Part {
        name: name.into(),
        rank: 1,
        parent: None,
        local: world,
        world,
        mesh: Some(mesh),
        volume: None,
    }
}

/// A crate that is inside out, a lamp that has a triangle twice, and a plank.
fn yard() -> Model {
    let material = |name: &str| Material {
        name: name.into(),
        ..Material::default()
    };
    Model {
        parts: vec![
            put("crate", 0, 0.0),
            put("lamp", 1, 4.0),
            put("plank", 2, 8.0),
        ],
        meshes: vec![
            inside_out(a_box("crate", 1.0, 0)),
            doubled(a_box("lamp", 0.5, 1)),
            a_box("plank", 2.0, 0),
        ],
        materials: vec![material("wood"), material("metal")],
        ..Model::default()
    }
}

fn folder() -> Folder {
    Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// What is checked of a model, as text, and how many times a mesh was gone through for it.
fn checked(model: &Model, known: &KnownMeshes) -> (String, u64) {
    let (file, folder) = (Path::new("yard.kasset"), folder());
    let numbers: Vec<String> = model.meshes.iter().map(Mesh::number).collect();
    let checking = Checking {
        known,
        parts: &KnownParts::default(),
        numbers: &numbers,
        still_wanted: &|| true,
    };
    let before = known.looked();
    let mut facts = Facts::counted(file, model, &folder, None, &Boxes::of(model)).unwrap();
    let done = facts.check(model, Vec::new(), &folder, &checking);
    assert!(done.is_some());

    let reading = Reading {
        model: model.clone(),
        findings: Vec::new(),
    };
    let whole = Facts::of(file, &reading, &folder).unwrap();
    let [said, whole] = [facts, whole].map(|it| serde_json::to_string_pretty(&it).unwrap());
    assert_eq!(said, whole);
    (said, known.looked() - before)
}

#[test]
fn a_mesh_that_did_not_change_is_not_checked_again() {
    let known = KnownMeshes::default();
    let mut model = yard();
    // Each mesh twice: for its triangles that are there again, and for the way they look.
    let (first, looked) = checked(&model, &known);
    assert_eq!(looked, 6);
    assert!(
        first.contains("the part \\\"crate\\\" is inside out"),
        "{first}"
    );
    assert!(first.contains("\"same_corners\": 1"), "{first}");
    assert_eq!(checked(&model, &known), (first, 0));

    // One part more, of a mesh that is known.
    model.parts.push(put("crate_2", 0, -4.0));
    let (said, looked) = checked(&model, &known);
    assert!(
        said.contains("the part \\\"crate_2\\\" is inside out"),
        "{said}"
    );
    assert_eq!(looked, 0);

    // Another name.
    model.parts[0].name = "chest".into();
    let (said, looked) = checked(&model, &known);
    assert!(
        said.contains("the part \\\"chest\\\" is inside out"),
        "{said}"
    );
    assert_eq!(looked, 0);

    // Another place, where a face of the lamp is in the plane of one of the plank: it goes by the model.
    let is_in_conflict = |said: &str| said.contains("share a plane");
    assert!(!is_in_conflict(&said));
    model.parts[1] = put("lamp", 1, 8.75);
    let (said, looked) = checked(&model, &known);
    assert!(is_in_conflict(&said), "{said}");
    assert_eq!(looked, 0);

    // Another mesh, and that one alone.
    model.meshes[1] = inside_out(a_box("lamp", 0.4, 1));
    let (said, looked) = checked(&model, &known);
    assert!(
        said.contains("the part \\\"lamp\\\" is inside out"),
        "{said}"
    );
    assert_eq!(looked, 2);

    // Its number does not say that a material is drawn on both sides: how the two that have it are turned is
    // looked for again, and nothing else.
    model.materials[0].double_sided = true;
    assert_eq!(checked(&model, &known).1, 2);
}

#[test]
fn a_check_that_is_not_wanted_ends_between_two_meshes() {
    let (model, folder, known) = (yard(), folder(), KnownMeshes::default());
    let numbers: Vec<String> = model.meshes.iter().map(Mesh::number).collect();
    let asked = Cell::new(0);
    let still_wanted = || {
        asked.set(asked.get() + 1);
        asked.get() < 3
    };
    let checking = Checking {
        known: &known,
        parts: &KnownParts::default(),
        numbers: &numbers,
        still_wanted: &still_wanted,
    };
    let file = Path::new("yard.kasset");
    let mut facts = Facts::counted(file, &model, &folder, None, &Boxes::of(&model)).unwrap();
    let done = facts.check(&model, Vec::new(), &folder, &checking);
    assert!(done.is_none());
    assert_eq!(known.looked(), 2);
    // What was found is not lost.
    assert_eq!(checked(&model, &known).1, 4);
}
