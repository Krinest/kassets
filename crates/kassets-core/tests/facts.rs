//! The facts of a model, as the command line and the window get them.

use std::path::Path;

use kassets_core::facts::Facts;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Material, Mesh, Model, Part, Surface};
use kassets_core::{Folder, ReadErrorKind, Reading};
use serde_json::{Value, json};

#[test]
fn paths_that_would_fill_the_memory_are_refused() {
    // Each part under the one before: the paths grow with the square of the depth.
    let parts = (0..10_000).map(|index: usize| Part {
        name: "part".into(),
        rank: 1,
        parent: index.checked_sub(1),
        local: Mat4::IDENTITY,
        world: Mat4::IDENTITY,
        mesh: None,
        volume: None,
    });
    let reading = Reading {
        model: Model {
            parts: parts.collect(),
            ..Model::default()
        },
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let error = Facts::of(Path::new("deep.glb"), &reading, &folder).unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::TooLarge);
}

/// Triangles whose corners each have a number of their own.
fn apart(material: usize, triangles: &[[Vec3; 3]]) -> Surface {
    let positions = triangles.concat();
    Surface {
        material: Some(material),
        normals: vec![Vec3::Y; positions.len()],
        triangles: (0..triangles.len() as u32)
            .map(|at| [3 * at, 3 * at + 1, 3 * at + 2])
            .collect(),
        positions,
        ..Surface::default()
    }
}

/// What is said of each part. They show the meshes of these indexes, one each.
fn same_corners(meshes: Vec<Vec<Surface>>, shown: &[usize]) -> Vec<Value> {
    let parts = shown.iter().zip(1..).map(|(&mesh, rank)| Part {
        name: "stool".into(),
        rank,
        parent: None,
        local: Mat4::IDENTITY,
        world: Mat4::IDENTITY,
        mesh: Some(mesh),
        volume: None,
    });
    let meshes = meshes.into_iter().map(|surfaces| Mesh {
        name: "stool".into(),
        surfaces,
    });
    let reading = Reading {
        model: Model {
            parts: parts.collect(),
            meshes: meshes.collect(),
            materials: vec![Material::default(); 2],
            ..Model::default()
        },
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let facts = Facts::of(Path::new("stool.glb"), &reading, &folder).unwrap();
    let facts = serde_json::to_value(&facts).unwrap();
    let parts = facts["parts"].as_array().unwrap().iter();
    parts.map(|part| part["same_corners"].clone()).collect()
}

#[test]
fn the_corners_are_told_by_their_place_not_by_their_number() {
    let [a, b, c, d] = [Vec3::ZERO, Vec3::Z, Vec3::X, Vec3::ONE];
    let count = |surfaces: Vec<Surface>| same_corners(vec![surfaces], &[0]).remove(0);

    // Whichever corner comes first, and whichever way the triangle turns.
    for other in [[a, b, c], [b, c, a], [a, c, b], [c, b, a]] {
        assert_eq!(count(vec![apart(0, &[[a, b, c], other])]), 1, "{other:?}");
    }
    // One place is left for three triangles.
    assert_eq!(count(vec![apart(0, &[[a, b, c], [c, b, a], [b, c, a]])]), 2);
    // Two materials are two surfaces of one mesh.
    let (one, other) = (apart(0, &[[a, b, c]]), apart(1, &[[a, c, b]]));
    assert_eq!(count(vec![one.clone(), other.clone()]), 1);
    // -0 is 0.
    let below = [-a, b, c];
    assert!(below[0].x.is_sign_negative());
    assert_eq!(count(vec![apart(0, &[[a, b, c], below])]), 1);

    // The same numbers, in two surfaces, are not the same places.
    let elsewhere = apart(1, &[[a, b, d]]);
    assert_eq!(elsewhere.triangles, one.triangles);
    assert_eq!(count(vec![one.clone(), elsewhere]), 0);
    // Nor are two places next to each other.
    let near = Vec3::new(1.0_f32.next_up(), 0.0, 0.0);
    assert_eq!(count(vec![apart(0, &[[a, b, c], [a, b, near]])]), 0);
    // Two corners in one place leave no triangle to compare.
    assert_eq!(count(vec![apart(0, &[[a, b, b], [a, b, b]])]), 0);

    // A mesh is said for each part that shows it, and two meshes are never compared.
    let meshes = vec![vec![one.clone(), other], vec![one]];
    assert_eq!(
        same_corners(meshes, &[0, 0, 1]),
        [json!(1), json!(1), json!(0)]
    );
}
