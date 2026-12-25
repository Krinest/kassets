//! A model written as an FBX, and read again.

mod common;

use std::fs;
use std::path::Path;

use kassets_core::fbx;
use kassets_core::glam::{Mat4, Vec2, Vec3, Vec4};
use kassets_core::glb::{self, WriteError};
use kassets_core::model::{Material, Mesh, Model, Part, Surface};
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Folder, Limits, read_model};
use tempfile::TempDir;

/// Another length along each axis, and nearer to one side than to the other: a turn, a mirror or a
/// unit that is wrong is seen.
fn one_box() -> Model {
    let budget = &mut Budget::default();
    let solid = cuboid([0.4, 0.75, 1.3], 0.0, Detail::Fine, budget).unwrap();
    let solid = solid.moved([0.1, 0.375, -0.33]).unwrap();
    Model {
        parts: vec![Part {
            name: "boîte".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
        }],
        meshes: vec![Mesh {
            name: "a box".into(),
            surfaces: vec![solid.surface(None, budget).unwrap()],
        }],
        ..Model::default()
    }
}

fn read(path: &Path) -> Model {
    let folder = Folder::open(path.parent().unwrap()).unwrap();
    let path = folder.root().join(path.file_name().unwrap());
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(reading.findings, [], "{}", path.display());
    reading.model
}

/// What the corners of the triangles hold, in their order: the vertices may have other numbers.
fn same_surface(one: &Surface, other: &Surface) {
    assert_eq!(one.triangles.len(), other.triangles.len());
    assert_eq!(one.uv_sets.len(), other.uv_sets.len());
    for (a, b) in one.triangles.iter().zip(&other.triangles) {
        for (&a, &b) in a.iter().zip(b) {
            let (a, b) = (a as usize, b as usize);
            assert_eq!(one.positions[a], other.positions[b]);
            assert!(one.normals[a].abs_diff_eq(other.normals[b], 1e-6));
            for (one, other) in one.uv_sets.iter().zip(&other.uv_sets) {
                assert!(one[a].abs_diff_eq(other[b], 1e-6));
            }
        }
    }
}

fn same(one: &Model, other: &Model) {
    let ([a], [b]) = (&one.parts[..], &other.parts[..]) else {
        panic!("{} parts and {}", one.parts.len(), other.parts.len());
    };
    assert_eq!((&a.name, a.rank, a.parent), (&b.name, b.rank, b.parent));
    assert!(a.local.abs_diff_eq(b.local, 1e-6), "{}", b.local);
    let (a, b) = (&one.meshes[a.mesh.unwrap()], &other.meshes[b.mesh.unwrap()]);
    assert_eq!(a.name, b.name);
    let ([a], [b]) = (&a.surfaces[..], &b.surfaces[..]) else {
        panic!("{} surfaces and {}", a.surfaces.len(), b.surfaces.len());
    };
    same_surface(a, b);
}

#[test]
fn one_box_reads_back() {
    let home = TempDir::new().unwrap();
    let (path, glb) = (home.path().join("box.fbx"), home.path().join("box.glb"));
    let model = one_box();
    let written = fbx::write(&model, &path, false).unwrap();
    assert_eq!(written.lost, [] as [String; 0]);
    common::keep_as_seed(&path, &fs::read(&path).unwrap());

    let text = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        fs::read(&path).unwrap(),
    );
    println!("BOX {text}");
    let back = read(&path);
    same(&model, &back);
    let bounds = back.bounds().unwrap();
    assert!(bounds.min.abs_diff_eq(Vec3::new(-0.1, 0.0, -0.98), 1e-6));
    assert!(bounds.max.abs_diff_eq(Vec3::new(0.3, 0.75, 0.32), 1e-6));

    // The same as the GLB of the same model.
    glb::write(&model, &glb, &glb::Options::default()).unwrap();
    same(&read(&glb), &back);
}

#[test]
fn the_same_box_gives_the_same_bytes() {
    let home = TempDir::new().unwrap();
    let paths = ["one.fbx", "other.fbx"].map(|name| home.path().join(name));
    for path in &paths {
        fbx::write(&one_box(), path, false).unwrap();
    }
    let [one, other] = paths.map(|path| fs::read(path).unwrap());
    assert!(one == other);
}

#[test]
fn every_set_of_places_on_the_picture_reads_back() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("box.fbx");
    let mut model = one_box();
    let surface = &mut model.meshes[0].surfaces[0];
    let second = surface.uv_sets[0].iter().map(|uv| *uv * 0.5 + Vec2::X);
    let second = second.collect();
    surface.uv_sets.push(second);
    fbx::write(&model, &path, false).unwrap();
    same(&model, &read(&path));

    model.meshes[0].surfaces[0].uv_sets.clear();
    fbx::write(&model, &path, false).unwrap();
    same(&model, &read(&path));
}

#[test]
fn what_an_fbx_does_not_hold_yet_is_said() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("box.fbx");
    let mut model = one_box();
    model.materials.push(Material::default());
    let surface = &mut model.meshes[0].surfaces[0];
    surface.material = Some(0);
    surface.tangents = vec![Vec4::ONE; surface.positions.len()];
    let written = fbx::write(&model, &path, false).unwrap();
    let said = [
        "the materials are not written",
        "the tangents are not written",
    ];
    assert_eq!(written.lost, said);
}

#[test]
fn what_cannot_be_right_is_not_written_in_an_fbx() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("box.fbx");
    let wrong: [fn(&mut Model); 8] = [
        |m| m.meshes[0].surfaces[0].positions[0].x = f32::NAN,
        |m| m.meshes[0].surfaces[0].normals[0].y = f32::INFINITY,
        |m| m.meshes[0].surfaces[0].uv_sets[0][0].y = f32::NAN,
        |m| m.meshes[0].surfaces[0].triangles[0][0] = 1_000,
        |m| m.meshes[0].surfaces[0].triangles.clear(),
        |m| m.parts[0].name.push('\0'),
        // The tree is not written yet: nothing is put at a place that is not its own.
        |m| m.parts[0].local = Mat4::from_translation(Vec3::X),
        |m| m.parts.push(m.parts[0].clone()),
    ];
    for (at, change) in wrong.into_iter().enumerate() {
        let mut model = one_box();
        change(&mut model);
        let refused = fbx::write(&model, &path, false);
        assert!(matches!(refused, Err(WriteError::Model(_))), "{at}");
        assert!(!path.exists(), "{at}");
    }
}

#[test]
fn an_fbx_of_another_tool_is_replaced_only_when_told() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("box.fbx");
    let theirs = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files/blender.fbx");
    fs::copy(&theirs, &path).unwrap();
    let refused = fbx::write(&one_box(), &path, false);
    assert!(matches!(refused, Err(WriteError::Foreign(_))));
    assert!(fs::read(&path).unwrap() == fs::read(&theirs).unwrap());

    fbx::write(&one_box(), &path, true).unwrap();
    // What Kassets wrote is replaced without asking.
    let mut other = one_box();
    other.parts[0].name = "other".into();
    fbx::write(&other, &path, false).unwrap();
    same(&other, &read(&path));
}
