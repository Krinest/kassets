//! The checks of a model that was read, on both sides of each of their limits.

use std::path::Path;

use kassets_core::facts::Facts;
use kassets_core::glam::{Affine2, Mat4, Vec2, Vec3};
use kassets_core::model::{Channel, Map, Material, Mesh, Model, Part, Surface, Wrap};
use kassets_core::{Finding, FindingKind, Folder, Reading};

/// One triangle, as wide as given, with a material that has a picture if asked, and so many sets
/// of texture coordinates.
fn model(width: f32, picture: Option<usize>, uv_sets: usize) -> Model {
    let map = |uv_set| Map {
        texture: 0,
        channel: Channel::Rgb,
        uv_set,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    };
    let surface = Surface {
        material: Some(0),
        positions: vec![Vec3::ZERO, Vec3::X * width, Vec3::Y * width / 2.0],
        normals: vec![Vec3::Z; 3],
        uv_sets: vec![vec![Vec2::ZERO; 3]; uv_sets],
        triangles: vec![[0, 1, 2]],
        ..Surface::default()
    };
    Model {
        parts: vec![Part {
            name: "part".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        meshes: vec![Mesh {
            surfaces: vec![surface],
            ..Mesh::default()
        }],
        materials: vec![Material {
            name: "wood".into(),
            base_color_map: picture.map(map),
            ..Material::default()
        }],
        ..Model::default()
    }
}

fn findings(model: Model) -> Vec<Finding> {
    let reading = Reading {
        model,
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let facts = Facts::of(Path::new("model.glb"), &reading, &folder).unwrap();
    for finding in &facts.findings {
        assert!(!finding.kind.is_error(), "{finding:?}");
    }
    facts.findings
}

fn kinds(model: Model) -> Vec<FindingKind> {
    findings(model).iter().map(|it| it.kind).collect()
}

#[test]
fn a_model_under_a_centimetre_is_too_small() {
    assert_eq!(kinds(model(0.0099, None, 0)), [FindingKind::TooSmall]);
    assert_eq!(kinds(model(0.01, None, 0)), []);
}

#[test]
fn a_model_over_a_kilometre_is_too_big() {
    assert_eq!(kinds(model(1000.0, None, 0)), []);
    assert_eq!(kinds(model(1000.1, None, 0)), [FindingKind::TooBig]);
}

#[test]
fn a_model_without_a_triangle_shows_nothing() {
    let mut empty = model(1.0, None, 0);
    empty.meshes[0].surfaces[0].triangles.clear();
    assert_eq!(kinds(empty), [FindingKind::NothingShown]);
    assert_eq!(kinds(Model::default()), [FindingKind::NothingShown]);
}

#[test]
fn an_animation_without_a_mesh_is_said_as_such() {
    let animation = Model {
        animated: true,
        ..Model::default()
    };
    assert_eq!(kinds(animation), [FindingKind::AnimationOnly]);
    // With a mesh that shows nothing, something else is wrong.
    let mut empty = model(1.0, None, 0);
    empty.meshes[0].surfaces[0].triangles.clear();
    empty.animated = true;
    assert_eq!(kinds(empty), [FindingKind::NothingShown]);
}

#[test]
fn a_picture_without_texture_coordinates_is_reported() {
    assert_eq!(kinds(model(1.0, Some(0), 0)), [FindingKind::NoUvs]);
    let named = &findings(model(1.0, Some(0), 0))[0];
    assert_eq!(named.material.as_deref(), Some("wood"));
    assert_eq!((named.object.as_deref(), named.place.as_str()), (None, ""));
    assert_eq!(kinds(model(1.0, Some(0), 1)), []);
    // The picture asks for a second set, and there is one only.
    assert_eq!(kinds(model(1.0, Some(1), 1)), [FindingKind::NoUvs]);
    assert_eq!(kinds(model(1.0, None, 0)), []);
}
