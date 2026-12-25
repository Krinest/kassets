//! A model written as an FBX, and read again.

mod common;

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use kassets_core::fbx;
use kassets_core::glam::{EulerRot, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use kassets_core::glb::{self, WriteError};
use kassets_core::model::{Material, Mesh, Model, Part, Ranks, Surface};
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

/// The model once written and read again.
fn read_back(model: &Model) -> Model {
    let home = TempDir::new().unwrap();
    let path = home.path().join("model.fbx");
    fbx::write(model, &path, false).unwrap_or_else(|error| panic!("{error}"));
    common::keep_as_seed(&path, &fs::read(&path).unwrap());
    read(&path)
}

/// The same, as a GLB.
fn read_back_from_glb(model: &Model) -> Model {
    let home = TempDir::new().unwrap();
    let path = home.path().join("model.glb");
    glb::write(model, &path, &glb::Options::default()).unwrap();
    read(&path)
}

fn demo(name: &str) -> Model {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let folder = Folder::open(&folder).unwrap();
    let path = folder.root().join(name);
    let reading = read_model(&folder, &path, &Limits::default());
    reading.unwrap().model
}

/// Adds a part after the others, as a reader would.
fn add(
    model: &mut Model,
    name: &str,
    parent: Option<usize>,
    local: Mat4,
    mesh: Option<usize>,
) -> usize {
    let mut ranks = Ranks::default();
    for part in &model.parts {
        ranks.next(part.parent, &part.name);
    }
    model.parts.push(Part {
        name: name.into(),
        rank: ranks.next(parent, name),
        parent,
        local,
        world: parent.map_or(local, |at| model.parts[at].world * local),
        mesh,
    });
    model.parts.len() - 1
}

/// The corners of the triangles, one surface after the other: until the materials are written, what
/// is read has one surface only.
fn corners(mesh: &Mesh) -> impl Iterator<Item = (&Surface, usize)> {
    mesh.surfaces.iter().flat_map(|surface| {
        let corners = surface.triangles.iter().flatten();
        corners.map(move |&at| (surface, at as usize))
    })
}

/// What the corners hold, in their order: the vertices may have other numbers.
fn same_mesh(one: &Mesh, other: &Mesh) {
    assert_eq!(one.name, other.name);
    assert_eq!(one.triangle_count(), other.triangle_count(), "{}", one.name);
    let sets = |mesh: &Mesh| mesh.surfaces.iter().map(|s| s.uv_sets.len()).max();
    assert_eq!(sets(one), sets(other), "{}", one.name);
    for ((one, a), (other, b)) in corners(one).zip(corners(other)) {
        assert_eq!(one.positions[a], other.positions[b]);
        assert!(one.normals[a].abs_diff_eq(other.normals[b], 1e-5));
        for set in 0..one.uv_sets.len().max(other.uv_sets.len()) {
            // A surface without a set that another one has is all 0.
            let uv = |of: &Surface, at: usize| of.uv_sets.get(set).map_or(Vec2::ZERO, |s| s[at]);
            assert!(uv(one, a).abs_diff_eq(uv(other, b), 1e-6));
        }
    }
}

/// To a millionth of each axis, however small it is, and of a metre for the move.
fn same_place(one: Mat4, other: Mat4) -> bool {
    let (one, other) = (one.as_dmat4(), other.as_dmat4());
    (0..4).all(|at| {
        let (one, other) = (one.col(at), other.col(at));
        let most = one.length() * 1e-6 + if at == 3 { 1e-6 } else { 0.0 };
        (one - other).length() <= most
    })
}

fn same(one: &Model, other: &Model) {
    let paths = |model: &Model| -> Vec<String> {
        (0..model.parts.len())
            .map(|at| model.part_path(at))
            .collect()
    };
    assert_eq!(paths(one), paths(other));
    let (mut meshes, mut back) = (HashMap::new(), HashMap::new());
    for (at, (a, b)) in one.parts.iter().zip(&other.parts).enumerate() {
        let path = one.part_path(at);
        assert_eq!((&a.name, a.rank, a.parent), (&b.name, b.rank, b.parent));
        let (here, there) = (a.local, b.local);
        assert!(same_place(here, there), "{path}: {here} is now {there}");
        assert_eq!(a.is_mirrored(), b.is_mirrored(), "{path}");
        assert_eq!(a.mesh.is_some(), b.mesh.is_some(), "{path}");
        if let (Some(a), Some(b)) = (a.mesh, b.mesh) {
            // What is shared stays shared, and nothing else becomes it.
            assert_eq!(*meshes.entry(a).or_insert(b), b, "{path}");
            assert_eq!(*back.entry(b).or_insert(a), a, "{path}");
        }
    }
    for (a, b) in meshes {
        same_mesh(&one.meshes[a], &other.meshes[b]);
    }
    let (a, b) = (one.bounds(), other.bounds());
    assert_eq!(a.is_some(), b.is_some());
    if let (Some(a), Some(b)) = (a, b) {
        let near = a.min.abs_diff_eq(b.min, 1e-5) && a.max.abs_diff_eq(b.max, 1e-5);
        assert!(near, "{a:?} is now {b:?}");
    }
}

fn turn([x, y, z]: [f32; 3]) -> Quat {
    let [x, y, z] = [x, y, z].map(f32::to_radians);
    Quat::from_euler(EulerRot::ZYX, z, y, x)
}

/// The scenario of a whole tree: parts of the same name, without one, without a mesh, moved, turned,
/// sized and mirrored, two meshes that several parts use, one of them of two surfaces.
fn tree() -> Model {
    let mut model = one_box();
    let mut two = one_box().meshes.remove(0);
    two.name = "two surfaces".into();
    let mut second = two.surfaces[0].clone();
    for position in &mut second.positions {
        position.y += 2.0;
    }
    second.triangles.truncate(4);
    two.surfaces.push(second);
    model.meshes.push(two);
    model.parts.clear();

    let moved = |x, y, z| Mat4::from_translation(Vec3::new(x, y, z));
    let root = add(&mut model, "root", None, moved(0.0, 0.5, 0.0), None);
    let place = Mat4::from_scale_rotation_translation(
        Vec3::new(1.0, 2.0, 0.5),
        turn([20.0, -35.0, 110.0]),
        Vec3::new(1.0, 0.25, -3.0),
    );
    let arm = add(&mut model, "arm", Some(root), place, Some(1));
    for x in [1.0, 2.0, 3.0] {
        add(&mut model, "leg", Some(arm), moved(x, 0.0, 0.0), Some(0));
    }
    add(&mut model, "", Some(root), moved(0.0, 0.0, 1.5), Some(1));
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let mirrored = add(&mut model, "a/b#c~d é", Some(root), mirror, Some(0));
    add(&mut model, "leg", Some(mirrored), place, Some(0));
    // Places to put something at: nothing is shown there.
    add(&mut model, "socket", Some(mirrored), place, None);
    add(&mut model, "beside", None, moved(-4.0, 0.0, 0.0), Some(0));
    model
}

#[test]
fn one_box_reads_back() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("box.fbx");
    let model = one_box();
    let written = fbx::write(&model, &path, false).unwrap();
    assert_eq!(written.lost, [] as [String; 0]);
    common::keep_as_seed(&path, &fs::read(&path).unwrap());

    let back = read(&path);
    same(&model, &back);
    let bounds = back.bounds().unwrap();
    assert!(bounds.min.abs_diff_eq(Vec3::new(-0.1, 0.0, -0.98), 1e-6));
    assert!(bounds.max.abs_diff_eq(Vec3::new(0.3, 0.75, 0.32), 1e-6));

    // The same as the GLB of the same model.
    same(&read_back_from_glb(&model), &back);
}

#[test]
fn the_tree_reads_back() {
    // The large chair is the one its script makes.
    let [chair, simple] = ["chair.glb", "chair_simple.glb"].map(demo);
    for (name, model) in [("tree", tree()), ("chair", chair), ("simple", simple)] {
        println!("{name}");
        let back = read_back(&model);
        same(&model, &back);
        // The same as the GLB of the same model.
        same(&read_back_from_glb(&model), &back);
    }
}

/// Whether every triangle of a part is seen from outside, and lit there.
fn looks_out(model: &Model, part: usize) -> bool {
    let bounds = model.part_bounds(part).unwrap();
    let centre = (bounds.min + bounds.max) / 2.0;
    let part = &model.parts[part];
    let for_normals = Mat3::from_mat4(part.world).inverse().transpose();
    let side = if part.is_mirrored() { -1.0 } else { 1.0 };
    model.meshes[part.mesh.unwrap()]
        .surfaces
        .iter()
        .all(|surface| {
            surface.triangles.iter().all(|triangle| {
                let [a, b, c] = triangle
                    .map(|at| surface.positions[at as usize])
                    .map(|at| part.world.transform_point3(at));
                let face = (b - a).cross(c - a) * side;
                let normals = triangle.map(|at| for_normals * surface.normals[at as usize]);
                face.dot((a + b + c) / 3.0 - centre) > 0.0
                    && normals.iter().all(|normal| normal.dot(face) > 0.0)
            })
        })
}

#[test]
fn a_mirrored_part_looks_out() {
    let mut model = one_box();
    model.parts.clear();
    let sized = |x, y, z| Mat4::from_scale(Vec3::new(x, y, z));
    let turned = Mat4::from_quat(turn([30.0, 40.0, 50.0]));
    let mirrors = [
        sized(-1.0, 1.0, 1.0),
        sized(1.0, -2.0, 1.0),
        sized(-1.0, -1.0, -1.0),
        turned * sized(-1.0, 1.0, 1.0),
        turned * sized(1.0, 0.5, -3.0),
    ];
    for local in mirrors {
        let part = add(&mut model, "mirrored", None, local, Some(0));
        // Seen in two mirrors, it is no more in one.
        add(&mut model, "twice", Some(part), mirrors[0], Some(0));
    }
    let back = read_back(&model);
    same(&model, &back);
    for (at, part) in back.parts.iter().enumerate() {
        assert_eq!(part.is_mirrored(), part.parent.is_none(), "{at}");
        assert!(looks_out(&back, at), "{at}");
    }
}

/// The numbers of the first property of that name, as they are in the file: our reader could be wrong
/// in the way the file is.
fn property(file: &[u8], name: &str) -> Vec<f64> {
    let mut start = (name.len() as u32).to_le_bytes().to_vec();
    start.extend(name.as_bytes());
    let found = file.windows(start.len()).position(|bytes| bytes == start);
    let mut at = found.unwrap_or_else(|| panic!("there is no {name}")) + start.len();
    let mut numbers = Vec::new();
    loop {
        match file[at] {
            b'S' => {
                let length = u32::from_le_bytes(file[at + 1..at + 5].try_into().unwrap());
                at += 5 + length as usize;
            }
            b'D' => {
                numbers.push(f64::from_le_bytes(file[at + 1..at + 9].try_into().unwrap()));
                at += 9;
            }
            _ => return numbers,
        }
    }
}

#[test]
fn a_metre_is_a_metre() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("metre.fbx");
    let budget = &mut Budget::default();
    let cube = cuboid([1.0; 3], 0.0, Detail::Fine, budget).unwrap();
    let mut model = one_box();
    model.meshes[0].surfaces = vec![cube.surface(None, budget).unwrap()];
    model.parts.clear();
    let moved = Mat4::from_translation(Vec3::new(1.0, 2.0, 0.0));
    let holder = add(&mut model, "holder", None, moved, None);
    add(&mut model, "cube", Some(holder), moved, Some(0));
    fbx::write(&model, &path, false).unwrap();

    // A unit of the file is a centimetre, on the parts as in the shapes.
    let file = fs::read(&path).unwrap();
    assert_eq!(property(&file, "UnitScaleFactor"), [1.0]);
    assert_eq!(property(&file, "Lcl Translation"), [100.0, 200.0, 0.0]);
    assert_eq!(property(&file, "Lcl Scaling"), [1.0; 3]);
    let corner = [50.0_f64; 3].map(f64::to_le_bytes).concat();
    assert!(file.windows(corner.len()).any(|bytes| bytes == corner));

    let back = read(&path);
    same(&model, &back);
    let bounds = back.bounds().unwrap();
    assert!(bounds.size().abs_diff_eq(Vec3::ONE, 1e-6));
    assert!(bounds.min.abs_diff_eq(Vec3::new(1.5, 3.5, -0.5), 1e-6));
}

#[test]
fn any_turn_reads_back() {
    let mut model = one_box();
    model.parts.clear();
    // Around 90 degrees on Y, the two others turn around the same axis.
    let angles = [-180.0, -90.0, -30.0, 0.0, 0.01, 45.0, 89.99, 90.0, 135.0];
    for x in angles {
        for y in angles {
            for z in angles {
                let size = Vec3::new(1.0, 2.0, 3.0);
                let local = Mat4::from_scale_rotation_translation(size, turn([x, y, z]), Vec3::X);
                add(&mut model, &format!("{x} {y} {z}"), None, local, Some(0));
            }
        }
    }
    same(&model, &read_back(&model));
}

/// The reader finds out in which axes and in which unit the tool of a file works, by the parts at the
/// root. A file of Kassets says it.
#[test]
fn a_large_or_turned_model_keeps_its_places() {
    let turned = Mat4::from_quat(turn([-90.0, 0.0, 0.0]));
    for local in [turned, Mat4::from_scale(Vec3::splat(100.0))] {
        let mut model = one_box();
        model.parts.clear();
        add(&mut model, "root", None, local, Some(0));
        same(&model, &read_back(&model));
    }
}

#[test]
fn sizes_of_nothing_or_nearly_read_back() {
    let sizes = [
        Vec3::ZERO,
        Vec3::new(0.0, 1.0, 1.0),
        Vec3::new(1.0, 0.0, 2.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(3.0, 0.0, 0.0),
        Vec3::new(0.0, 3.0, 0.0),
        Vec3::new(0.0, 0.0, 3.0),
        Vec3::splat(1e-6),
        Vec3::new(1e-12, -1.0, 1e-6),
    ];
    let mut model = one_box();
    model.parts.clear();
    for size in sizes {
        for turn in [Quat::IDENTITY, turn([10.0, 20.0, 30.0])] {
            let local = Mat4::from_scale_rotation_translation(size, turn, Vec3::Y);
            let part = add(&mut model, "part", None, local, Some(0));
            let moved = Mat4::from_translation(Vec3::X);
            add(&mut model, "child", Some(part), moved, Some(0));
        }
    }
    same(&model, &read_back(&model));
}

#[test]
fn two_parts_of_the_same_name_stay_two_parts() {
    let mut model = one_box();
    for x in [1.0, 2.0] {
        let local = Mat4::from_translation(Vec3::X * x);
        add(&mut model, "boîte", None, local, Some(0));
    }
    let back = read_back(&model);
    // Their names are the same in the file: their order tells them apart.
    let paths = [0, 1, 2].map(|at| back.part_path(at));
    assert_eq!(paths, ["boîte", "boîte#2", "boîte#3"]);
    let places = [0, 1, 2].map(|at| back.parts[at].pivot().x);
    assert_eq!(places, [0.0, 1.0, 2.0]);
}

#[test]
fn a_part_that_shows_nothing_is_a_point() {
    let mut model = one_box();
    model.meshes[0].surfaces[0].triangles.clear();
    let place = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
    add(&mut model, "socket", Some(0), place, None);
    let back = read_back(&model);
    // As in a GLB, a mesh without a triangle is not written.
    assert_eq!(back.parts.iter().filter_map(|part| part.mesh).count(), 0);
    assert_eq!(back.part_path(1), "boîte/socket");
    assert!(same_place(back.parts[1].local, place));
    same(&read_back_from_glb(&model), &back);

    assert_eq!(read_back(&Model::default()).parts.len(), 0);
}

#[test]
fn a_tree_is_as_deep_as_the_reader_allows() {
    let chain = |deep: usize| {
        let mut model = one_box();
        let part = model.parts.remove(0);
        model.parts = (0..deep)
            .map(|at| Part {
                parent: at.checked_sub(1),
                mesh: (at + 1 == deep).then_some(0),
                ..part.clone()
            })
            .collect();
        model
    };
    let model = chain(1_000);
    let back = read_back(&model);
    assert_eq!(back.parts.len(), 1_000);
    assert_eq!(back.parts[999].parent, Some(998));

    let home = TempDir::new().unwrap();
    let refused = fbx::write(&chain(1_001), &home.path().join("deep.fbx"), false);
    let error = refused.unwrap_err().to_string();
    assert!(error.contains("inside each other"), "{error}");
}

#[test]
fn the_same_tree_gives_the_same_bytes() {
    let home = TempDir::new().unwrap();
    let paths = ["one.fbx", "other.fbx"].map(|name| home.path().join(name));
    for path in &paths {
        fbx::write(&tree(), path, false).unwrap();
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
    let wrong: [fn(&mut Model); 11] = [
        |m| m.meshes[0].surfaces[0].positions[0].x = f32::NAN,
        |m| m.meshes[0].surfaces[0].normals[0].y = f32::INFINITY,
        |m| m.meshes[0].surfaces[0].uv_sets[0][0].y = f32::NAN,
        |m| m.meshes[0].surfaces[0].triangles[0][0] = 1_000,
        |m| m.parts[0].name.push('\0'),
        |m| m.parts[0].mesh = Some(1),
        // It would hold itself.
        |m| m.parts[0].parent = Some(0),
        |m| m.parts[0].local.w_axis.x = f32::NAN,
        |m| m.parts[0].local.w_axis.w = 2.0,
        // Sheared: an FBX has a turn and a size.
        |m| m.parts[0].local.y_axis.x = 0.5,
        |m| m.parts[0].local.y_axis.x = 0.001,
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
