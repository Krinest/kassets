//! A model written as an FBX, and read again.

mod common;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use kassets_core::fbx;
use kassets_core::glam::{Affine2, DMat4, EulerRot, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use kassets_core::glb::{self, WriteError};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Model, Part, Ranks, Surface, Texture, TextureSource,
    Transparency, Volume, Volumes, Wrap,
};
use kassets_core::motions::{Clip, Noted, Place, Track};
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
            volume: None,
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
    let mut back = read(&path);
    // Their files go with the folder.
    for texture in &mut back.textures {
        if let TextureSource::File(path) = &texture.source {
            texture.source = TextureSource::Embedded(fs::read(path).unwrap().into());
        }
    }
    back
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
        volume: None,
    });
    model.parts.len() - 1
}

/// A material, and the corners of its triangles.
type Painted<'a> = (Option<usize>, Vec<(&'a Surface, usize)>);

/// The corners of the triangles of each material, in the order they come in. Two surfaces of the same
/// one are one in an FBX.
fn by_material(mesh: &Mesh) -> Vec<Painted<'_>> {
    let mut all: Vec<Painted> = Vec::new();
    for surface in mesh.surfaces.iter().filter(|s| !s.triangles.is_empty()) {
        let corners = surface.triangles.iter().flatten();
        let corners = corners.map(|&at| (surface, at as usize));
        match all.iter_mut().find(|(known, _)| *known == surface.material) {
            Some((_, known)) => known.extend(corners),
            None => all.push((surface.material, corners.collect())),
        }
    }
    all
}

/// What the corners hold, in their order: the vertices may have other numbers.
fn same_mesh((a_model, one): (&Model, &Mesh), (b_model, other): (&Model, &Mesh)) {
    assert_eq!(one.name, other.name);
    let sets = |mesh: &Mesh| mesh.surfaces.iter().map(|s| s.uv_sets.len()).max();
    assert_eq!(sets(one), sets(other), "{}", one.name);
    let (here, there) = (by_material(one), by_material(other));
    let sizes = |list: &[Painted]| -> Vec<(Option<usize>, usize)> {
        list.iter()
            .map(|(at, corners)| (*at, corners.len()))
            .collect()
    };
    assert_eq!(sizes(&here), sizes(&there), "{}", one.name);
    for ((material, here), (_, there)) in here.into_iter().zip(there) {
        // Where each picture is read, whether the material or the corners say it.
        let maps = |model: &Model| {
            let material = material.map(|at| model.materials[at].clone());
            material.map(|material| maps(&material).map(|map| map.cloned()))
        };
        let (here_maps, there_maps) = (maps(a_model), maps(b_model));
        let pairs: Vec<(Map, Map)> = here_maps
            .into_iter()
            .flatten()
            .zip(there_maps.into_iter().flatten())
            .filter_map(|(one, other)| Some((one?, other?)))
            .collect();
        for ((one, a), (other, b)) in here.into_iter().zip(there) {
            assert_eq!(one.positions[a], other.positions[b]);
            assert!(one.normals[a].abs_diff_eq(other.normals[b], 1e-5));
            // A surface without a set that another one has is all 0.
            let uv = |of: &Surface, set: usize, at: usize| {
                of.uv_sets.get(set).map_or(Vec2::ZERO, |s| s[at])
            };
            for set in 0..one.uv_sets.len().max(other.uv_sets.len()) {
                if pairs.iter().all(|(map, _)| map.uv_set != set) {
                    assert!(uv(one, set, a).abs_diff_eq(uv(other, set, b), 1e-6));
                }
            }
            for (here, there) in &pairs {
                let here = here.uv_transform.transform_point2(uv(one, here.uv_set, a));
                let there = there
                    .uv_transform
                    .transform_point2(uv(other, there.uv_set, b));
                let most = 2e-5 * (1.0 + here.abs().max_element());
                assert!(here.abs_diff_eq(there, most), "{here} is now {there}");
            }
        }
    }
}

fn maps(material: &Material) -> [Option<&Map>; 7] {
    let is_opaque = material.transparency == Transparency::Opaque;
    [
        material.base_color_map.as_ref(),
        material.opacity_map.as_ref().filter(|_| !is_opaque),
        material.metallic_map.as_ref(),
        material.roughness_map.as_ref(),
        material.normal_map.as_ref(),
        material.occlusion_map.as_ref(),
        material.emissive_map.as_ref(),
    ]
}

/// What a role gives at each pixel, its value and its picture together, a list for each number of
/// the value. Without a picture, it is one pixel.
fn given(model: &Model, map: Option<&Map>, value: &[f32], is_colour: bool) -> (u32, u32, Vec<f32>) {
    static LIGHT: LazyLock<Vec<f32>> = LazyLock::new(|| {
        let light = |byte: u16| f32::from(byte) / 65_535.0;
        let light = (0..=u16::MAX).map(light).map(|v| match v {
            v if v <= 0.04045 => v / 12.92,
            v => ((v + 0.055) / 1.055).powf(2.4),
        });
        light.collect()
    });
    let Some(map) = map else {
        return (1, 1, value.to_vec());
    };
    let bytes = match &model.textures[map.texture].source {
        TextureSource::Embedded(bytes) => bytes.to_vec(),
        TextureSource::File(path) => fs::read(path).unwrap(),
        TextureSource::Missing(name) => panic!("{name} is missing"),
    };
    let image = image::load_from_memory(&bytes).unwrap().into_rgba16();
    let pixels = image.pixels().flat_map(|pixel| {
        value.iter().enumerate().map(move |(at, value)| {
            let channel = match map.channel {
                Channel::Rgb => at,
                Channel::Red => 0,
                Channel::Green => 1,
                Channel::Blue => 2,
                Channel::Alpha => 3,
            };
            let there = pixel.0[channel];
            let there = match is_colour {
                true => LIGHT[usize::from(there)],
                false => f32::from(there) / 65_535.0,
            };
            there * value
        })
    });
    (image.width(), image.height(), pixels.collect())
}

/// The same thing to see, wherever each part of it is said.
fn same_material((a, one): (&Model, &Material), (b, other): (&Model, &Material)) {
    let name = &one.name;
    assert_eq!((name, one.rank), (&other.name, other.rank));
    assert_eq!(one.transparency, other.transparency, "{name}");
    assert_eq!(one.double_sided, other.double_sided, "{name}");
    assert!(
        (one.transmission - other.transmission).abs() < 1e-6,
        "{name}"
    );
    let (here, there) = (maps(one), maps(other));
    let strong = one.emissive.max_element().max(1.0);
    let values = |m: &Material| {
        let is_opaque = m.transparency == Transparency::Opaque;
        [
            m.base_color.to_array().to_vec(),
            vec![if is_opaque { 1.0 } else { m.opacity }],
            vec![m.metallic],
            vec![m.roughness],
            vec![1.0; 3],
            vec![1.0],
            (m.emissive / strong).to_array().to_vec(),
        ]
    };
    let roles = [
        "colour",
        "opacity",
        "metal",
        "roughness",
        "bumps",
        "occlusion",
        "light",
    ];
    for (at, role) in roles.into_iter().enumerate() {
        let (one, other) = (&values(one)[at], &values(other)[at]);
        if (here[at], there[at]) == (None, None) {
            let near = one.iter().zip(other).all(|(a, b)| (a - b).abs() < 1e-6);
            assert!(near, "{name}, {role}: {one:?} is now {other:?}");
            continue;
        }
        let is_colour = matches!(role, "colour" | "light");
        let (width, height, one) = given(a, here[at], one, is_colour);
        let (as_wide, as_high, other) = given(b, there[at], other, is_colour);
        let is_one = |width, height| (width, height) == (1, 1);
        assert!(
            (width, height) == (as_wide, as_high)
                || is_one(width, height)
                || is_one(as_wide, as_high),
            "{name}, {role}: another size"
        );
        let count = one.len().max(other.len());
        let one = one.iter().cycle().take(count);
        // The steps of a picture of 8 bits.
        let far = one
            .zip(other.iter().cycle())
            .find(|(a, b)| (*a - *b).abs() > 0.006);
        assert_eq!(far, None, "{name}, {role}");
    }
    for at in 0..here.len() {
        if let (Some(here), Some(there)) = (here[at], there[at]) {
            assert_eq!(here.uv_set, there.uv_set, "{name}, {}", roles[at]);
            assert_eq!(here.wrap, there.wrap, "{name}, {}", roles[at]);
        }
    }
    if here[4].is_some() {
        assert!((one.normal_scale - other.normal_scale).abs() < 1e-6);
    }
    if here[5].is_some() {
        assert!((one.occlusion_strength - other.occlusion_strength).abs() < 1e-6);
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
        same_mesh((one, &one.meshes[a]), (other, &other.meshes[b]));
    }
    assert_eq!(one.materials.len(), other.materials.len());
    for (here, there) in one.materials.iter().zip(&other.materials) {
        same_material((one, here), (other, there));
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

/// The numbers of every property of that name, in the order of the file, as they are there: our
/// reader could be wrong in the way the file is.
fn every(file: &[u8], name: &str) -> Vec<Vec<f64>> {
    let mut start = (name.len() as u32).to_le_bytes().to_vec();
    start.extend(name.as_bytes());
    let mut all = Vec::new();
    let mut from = 0;
    while let Some(found) = file[from..]
        .windows(start.len())
        .position(|bytes| bytes == start)
    {
        let mut at = from + found + start.len();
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
                _ => break,
            }
        }
        all.push(numbers);
        // The name is written twice in a property: the second is read already.
        from = at;
    }
    all
}

/// The numbers of the first property of that name.
fn property(file: &[u8], name: &str) -> Vec<f64> {
    let first = every(file, name).into_iter().next();
    first.unwrap_or_else(|| panic!("there is no {name}"))
}

/// The bytes of the FBX of a model.
fn written(model: &Model) -> Vec<u8> {
    let home = TempDir::new().unwrap();
    let path = home.path().join("model.fbx");
    fbx::write(model, &path, false).unwrap_or_else(|error| panic!("{error}"));
    fs::read(&path).unwrap()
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

/// Half a turn around that axis, exactly: around X, Y or Z, its matrix holds only 0, 1 and -1, as
/// a reader gives it.
fn half_turn(axis: Vec3) -> Quat {
    let axis = axis.normalize();
    Quat::from_xyzw(axis.x, axis.y, axis.z, 0.0)
}

fn vec3(numbers: &[f64]) -> Vec3 {
    let numbers: Vec<f32> = numbers.iter().map(|&number| number as f32).collect();
    Vec3::from_slice(&numbers)
}

/// An engine that reads the turn alone, as the forward of an object, would see nothing turned.
#[test]
fn half_a_turn_is_written_as_a_turn() {
    let size = Vec3::new(1.0, 2.0, 3.0);
    for axis in [
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::ONE,
    ] {
        let half = half_turn(axis);
        let mut model = one_box();
        model.parts.clear();
        let local = Mat4::from_scale_rotation_translation(size, half, Vec3::X);
        add(&mut model, "turned", None, local, Some(0));
        let file = written(&model);
        let sizes = vec3(&property(&file, "Lcl Scaling"));
        assert!(
            sizes.abs_diff_eq(size, 1e-5),
            "{axis}: the sizes are {sizes}"
        );
        let angles = vec3(&property(&file, "Lcl Rotation"));
        let turned = Mat3::from_quat(turn(angles.to_array()));
        let what = format!("{axis}: the turn is {angles}");
        assert!(turned.abs_diff_eq(Mat3::from_quat(half), 1e-5), "{what}");
        same(&model, &read_back(&model));
    }
}

/// One size below 0, whatever the others and the turn.
#[test]
fn a_mirror_is_still_a_size_below_0() {
    let sized = |x, y, z| Mat4::from_scale(Vec3::new(x, y, z));
    let turned = Mat4::from_quat(turn([30.0, 40.0, 50.0]));
    let half = Mat4::from_quat(half_turn(Vec3::Y));
    let mirrors = [
        sized(-1.0, 1.0, 1.0),
        sized(1.0, -2.0, 1.0),
        sized(-1.0, -2.0, -3.0),
        half * sized(1.0, 2.0, -3.0),
        turned * sized(1.0, 0.5, -3.0),
    ];
    for local in mirrors {
        let mut model = one_box();
        model.parts.clear();
        add(&mut model, "mirrored", None, local, Some(0));
        let sizes = property(&written(&model), "Lcl Scaling");
        let below = sizes.iter().filter(|&&size| size < 0.0).count();
        assert_eq!(below, 1, "{local}: the sizes are {sizes:?}");
        same(&model, &read_back(&model));
    }
}

/// Half turns, turns near one, and at 90 degrees on Y where the two others turn around the same
/// axis, with another size on each axis: on a part whose parent is turned too, a mirror, a point, a
/// volume and a mesh that several parts use.
#[test]
fn what_is_read_again_is_at_the_same_place() {
    let size = Vec3::new(1.0, 2.0, 3.0);
    let axes = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(1.0, 1.0, 0.0)];
    let mut turns: Vec<Quat> = axes.map(half_turn).to_vec();
    let angles = [
        [179.999, 0.0, 0.0],
        [0.0, -179.999, 0.0],
        [0.0, 0.0, 180.0],
        [180.0, 0.0, 180.0],
        [180.0, 90.0, 0.0],
        [-180.0, -90.0, 180.0],
        [0.0, 90.0, 179.999],
    ];
    turns.extend(angles.map(turn));
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let volume = Vec3::new(0.2, 0.3, 0.4);
    let mut model = one_box();
    model.parts.clear();
    for turn in turns {
        let place = Mat4::from_scale_rotation_translation(size, turn, Vec3::Y);
        let parent = add(&mut model, "parent", None, place, Some(0));
        add(&mut model, "turned", Some(parent), place, Some(0));
        add(
            &mut model,
            "mirrored",
            Some(parent),
            place * mirror,
            Some(0),
        );
        add(&mut model, "point", Some(parent), place, None);
        let at = add(&mut model, "volume", Some(parent), place, None);
        model.parts[at].volume = Some(Volume::Box(volume));
    }

    let all = every(&written(&model), "Lcl Scaling");
    assert_eq!(all.len(), model.parts.len());
    let below = |sizes: &Vec<f64>| sizes.iter().filter(|&&size| size < 0.0).count();
    assert!(all.iter().all(|sizes| below(sizes) <= 1), "{all:?}");
    let mirrored = model
        .parts
        .iter()
        .filter(|part| part.local.determinant() < 0.0);
    assert_eq!(all.iter().map(below).sum::<usize>(), mirrored.count());

    let back = read_back(&model);
    same(&model, &back);
    for (at, (one, other)) in model.parts.iter().zip(&back.parts).enumerate() {
        let near = match (&one.volume, &other.volume) {
            (Some(Volume::Box(one)), Some(Volume::Box(other))) => one.abs_diff_eq(*other, 1e-6),
            (one, other) => one == other,
        };
        assert!(near, "{at}: {:?} is now {:?}", one.volume, other.volume);
    }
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

/// In a mesh of two materials, one of which has no colours.
#[test]
fn the_colours_of_the_corners_are_read_back() {
    let mut model = one_box();
    let mesh = &mut model.meshes[0];
    let mut second = mesh.surfaces[0].clone();
    for place in &mut second.positions {
        place.x += 1.0;
    }
    second.material = Some(1);
    let first = &mut mesh.surfaces[0];
    first.material = Some(0);
    let count = first.positions.len();
    let colour = |at: usize| {
        let share = at as f32 / count as f32;
        Vec4::new(share, 1.0 - share, share * 0.01, 0.5)
    };
    first.colours = (0..count).map(colour).collect();
    mesh.surfaces.push(second);
    model.materials = ["wood", "metal"]
        .map(|name| Material {
            name: name.into(),
            ..Material::default()
        })
        .to_vec();
    for back in [read_back(&model), read_back_from_glb(&model)] {
        same_mesh((&model, &model.meshes[0]), (&back, &back.meshes[0]));
        let (here, there) = (by_material(&model.meshes[0]), by_material(&back.meshes[0]));
        for ((_, here), (_, there)) in here.into_iter().zip(there) {
            for ((one, a), (other, b)) in here.into_iter().zip(there) {
                match (one.colours.get(a), other.colours.get(b)) {
                    (Some(one), Some(other)) => assert!(one.abs_diff_eq(*other, 1e-6)),
                    (one, other) => assert_eq!(one, other),
                }
            }
        }
    }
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

/// Every kind of material, the last one on nothing.
fn materials() -> Vec<Material> {
    let named = |name: &str| Material {
        name: name.into(),
        ..Material::default()
    };
    let mut all = vec![
        Material {
            base_color: Vec3::new(0.8, 0.25, 0.05),
            roughness: 0.35,
            ..named("paint")
        },
        Material {
            base_color: Vec3::new(0.9, 0.7, 0.3),
            metallic: 1.0,
            roughness: 0.0,
            ..named("brass é")
        },
        Material {
            opacity: 0.25,
            transparency: Transparency::Blend,
            ..named("veil")
        },
        // Seen through by its picture only, or not at all.
        Material {
            transparency: Transparency::Blend,
            ..named("clear")
        },
        Material {
            opacity: 0.0,
            transparency: Transparency::Blend,
            ..named("nothing")
        },
        Material {
            opacity: 0.75,
            transparency: Transparency::Cutout(0.3),
            ..named("leaf")
        },
        Material {
            transmission: 0.9,
            roughness: 1.0,
            ..named("glass")
        },
        Material {
            emissive: Vec3::new(12.0, 6.0, 0.5),
            ..named("lamp")
        },
        Material {
            emissive: Vec3::new(0.1, 0.0, 0.5),
            metallic: 0.4,
            ..named("ember")
        },
        Material {
            double_sided: true,
            base_color: Vec3::ZERO,
            ..named("cloth")
        },
        // Another one of the same name, one without a name, and one that nothing uses.
        Material {
            base_color: Vec3::ONE,
            ..named("paint")
        },
        named(""),
        named("unused"),
    ];
    let mut ranks = Ranks::default();
    for material in &mut all {
        material.rank = ranks.next(None, &material.name);
    }
    all
}

/// A mesh with a surface of two triangles for each of these.
fn mesh_of(name: &str, materials: &[Option<usize>]) -> Mesh {
    let surface = one_box().meshes.remove(0).surfaces.remove(0);
    let surfaces = materials.iter().enumerate().map(|(at, &material)| {
        let mut surface = surface.clone();
        surface.triangles = surface.triangles[at % 5..][..2].to_vec();
        for position in &mut surface.positions {
            position.y += at as f32;
        }
        Surface {
            material,
            ..surface
        }
    });
    Mesh {
        name: name.into(),
        surfaces: surfaces.collect(),
    }
}

/// Parts that share a mesh of several materials, others with the same materials in another order,
/// and one without any.
fn painted() -> Model {
    let mut model = one_box();
    model.materials = materials();
    let several = [5, 0, 10, 1, 5, 3, 0].map(Some);
    let all: Vec<_> = (0..model.materials.len() - 1).rev().map(Some).collect();
    model.meshes = vec![
        mesh_of("several", &several),
        mesh_of("all", &all),
        mesh_of("bare", &[None, None]),
        mesh_of("one", &[Some(9)]),
    ];
    // Without a triangle, it is not in the file: nothing is said of its material.
    model.meshes[3].surfaces.push(Surface {
        material: Some(12),
        ..Surface::default()
    });
    model.parts.clear();
    for (at, mesh) in [0, 1, 0, 2, 3, 0, 3].into_iter().enumerate() {
        let place = Mat4::from_translation(Vec3::X * at as f32);
        let parent = at.checked_sub(3);
        add(&mut model, "part", parent, place, Some(mesh));
    }
    // The order of a reader: what a part holds comes after it.
    let order = [0, 3, 6, 1, 4, 2, 5];
    let parts = order.map(|at| {
        let part = model.parts[at].clone();
        let parent = part.parent.map(|at| order.iter().position(|&o| o == at));
        Part {
            parent: parent.map(Option::unwrap),
            ..part
        }
    });
    model.parts = parts.to_vec();
    model
}

#[test]
fn each_surface_has_its_material() {
    // The large chair is the one its script makes.
    let [chair, simple] = ["chair.glb", "chair_simple.glb"].map(demo);
    assert_eq!([&chair, &simple].map(|model| model.materials.len()), [5, 1]);
    for (name, model) in [("painted", painted()), ("chair", chair), ("simple", simple)] {
        println!("{name}");
        let back = read_back(&model);
        same(&model, &back);
        // The same as the GLB of the same model.
        same(&read_back_from_glb(&model), &back);
    }
}

/// What a tool reads that knows nothing of the properties of Kassets.
#[test]
fn another_tool_reads_the_usual_values() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("painted.fbx");
    let model = painted();
    fbx::write(&model, &path, false).unwrap();
    let mut file = fs::read(&path).unwrap();
    for at in 0..file.len() - 7 {
        if &file[at..at + 7] == b"Kassets" {
            file[at..at + 7].copy_from_slice(b"Another");
        }
    }
    fs::write(&path, &file).unwrap();

    let back = read(&path);
    assert_eq!(back.materials.len(), model.materials.len());
    for (one, other) in model.materials.iter().zip(&back.materials) {
        let name = &one.name;
        assert_eq!(name, &other.name);
        assert!(one.base_color.abs_diff_eq(other.base_color, 1e-6), "{name}");
        assert!(one.emissive.abs_diff_eq(other.emissive, 1e-5), "{name}");
        assert!((one.roughness - other.roughness).abs() < 1e-6, "{name}");
        assert!((one.opacity - other.opacity).abs() < 1e-6, "{name}");
        let blends = other.transparency == Transparency::Blend;
        assert_eq!(blends, one.opacity < 1.0, "{name}");
    }
}

#[test]
fn a_surface_without_a_material_beside_others_is_neutral() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("mixed.fbx");
    let mut model = one_box();
    model.materials = materials();
    model.meshes[0] = mesh_of("mixed", &[Some(1), None, Some(0), None]);
    let written = fbx::write(&model, &path, false).unwrap();
    let [.., said] = &written.lost[..] else {
        panic!("nothing is said")
    };
    assert!(said.contains("without a material"), "{said}");

    // Otherwise they would take the first material of the mesh.
    model.materials.push(Material {
        name: "no material".into(),
        ..Material::default()
    });
    let neutral = Some(model.materials.len() - 1);
    for at in [1, 3] {
        model.meshes[0].surfaces[at].material = neutral;
    }
    same(&model, &read(&path));
}

#[test]
fn what_an_fbx_does_not_hold_is_said_once() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("box.fbx");
    let mut model = painted();
    model.textures.push(Texture {
        name: "red".into(),
        found: None,
        source: TextureSource::Missing("red.png".into()),
    });
    let map = Map {
        texture: 0,
        channel: Channel::Rgb,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    };
    for at in [0, 1] {
        model.materials[at].base_color_map = Some(map.clone());
    }
    model.materials[0].base_color = Vec3::new(1.5, 2.0, -1.0);
    for surface in &mut model.meshes[0].surfaces {
        surface.tangents = vec![Vec4::ONE; surface.positions.len()];
    }
    let written = fbx::write(&model, &path, false).unwrap();
    let said = [
        "the colour of the material \"paint\" is brought between 0 and 1",
        "the picture \"red.png\" is missing",
        "only Kassets reads in an FBX that the material \"leaf\" is cut out",
        "only Kassets reads in an FBX that the material \"glass\" lets light through",
        "only Kassets reads in an FBX that the material \"cloth\" is seen from both sides",
        "the tangents are not written",
    ];
    assert_eq!(written.lost, said);
    assert_eq!(
        read(&path).materials[0].base_color,
        Vec3::new(1.0, 1.0, 0.0)
    );
}

#[test]
fn what_cannot_be_right_is_not_written_in_an_fbx() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("box.fbx");
    let wrong: [fn(&mut Model); 18] = [
        |m| m.meshes[0].surfaces[0].positions[0].x = f32::NAN,
        |m| m.meshes[0].surfaces[0].normals[0].y = f32::INFINITY,
        |m| m.meshes[0].surfaces[0].uv_sets[0][0].y = f32::NAN,
        |m| m.meshes[0].surfaces[0].triangles[0][0] = 1_000,
        |m| m.meshes[0].surfaces[0].colours.push(Vec4::ONE),
        |m| m.parts[0].name.push('\0'),
        |m| m.parts[0].mesh = Some(1),
        // It would hold itself.
        |m| m.parts[0].parent = Some(0),
        |m| m.parts[0].local.w_axis.x = f32::NAN,
        |m| m.parts[0].local.w_axis.w = 2.0,
        // Sheared: an FBX has a turn and a size.
        |m| m.parts[0].local.y_axis.x = 0.5,
        |m| m.parts[0].local.y_axis.x = 0.001,
        |m| m.meshes[0].surfaces[0].material = Some(1),
        |m| m.materials[0].name.push('\0'),
        |m| m.materials[0].base_color.y = f32::NAN,
        |m| m.materials[0].roughness = f32::INFINITY,
        |m| m.materials[0].emissive.z = f32::NAN,
        |m| m.materials[0].transparency = Transparency::Cutout(f32::NAN),
    ];
    for (at, change) in wrong.into_iter().enumerate() {
        let mut model = one_box();
        model.materials.push(Material::default());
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

// ------------------------------------------------------------------------------------- the pictures

fn png(width: u32, height: u32, color: ExtendedColorType, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(pixels, width, height, color)
        .unwrap();
    bytes
}

fn map(texture: usize, channel: Channel) -> Option<Map> {
    Some(Map {
        texture,
        channel,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    })
}

/// The same map, laid otherwise.
fn laid(map: Option<Map>, uv_set: usize, uv_transform: Affine2, wrap: [Wrap; 2]) -> Option<Map> {
    map.map(|map| Map {
        uv_set,
        uv_transform,
        wrap,
        ..map
    })
}

/// Pictures in every role: as they are, packed in one, with a value over them, and put in several
/// ways on the surface.
fn pictured() -> Model {
    let ramp = |count: u8, from: u8| (0..count).map(|at| from + at * 3).collect::<Vec<u8>>();
    let mut jpeg = Vec::new();
    JpegEncoder::new(&mut jpeg)
        .write_image(&ramp(48, 60), 4, 4, ExtendedColorType::Rgb8)
        .unwrap();
    let pictures = [
        ("wood", jpeg),
        ("bark é", png(4, 4, ExtendedColorType::Rgb8, &ramp(48, 100))),
        ("leaf", png(4, 4, ExtendedColorType::Rgba8, &ramp(64, 20))),
        ("grey", png(4, 4, ExtendedColorType::L8, &ramp(16, 90))),
        ("packed", png(4, 4, ExtendedColorType::Rgb8, &ramp(48, 80))),
        ("bumps", png(2, 2, ExtendedColorType::Rgb8, &ramp(12, 120))),
    ];
    let textures = pictures.into_iter().map(|(name, bytes)| Texture {
        name: name.into(),
        source: TextureSource::Embedded(bytes.into()),
        found: None,
    });
    let named = |name: &str| Material {
        name: name.into(),
        base_color: Vec3::ONE,
        ..Material::default()
    };
    let as_is = [Wrap::Repeat; 2];
    let four = Affine2::from_scale(Vec2::splat(4.0));
    let turned =
        Affine2::from_scale_angle_translation(Vec2::new(2.0, -2.0), 0.7, Vec2::new(0.3, -0.2));
    let materials = vec![
        Material {
            base_color_map: map(0, Channel::Rgb),
            roughness: 1.0,
            roughness_map: map(3, Channel::Red),
            normal_map: map(5, Channel::Rgb),
            normal_scale: 0.4,
            ..named("as they are")
        },
        // As a script gives them: a tint, a pattern, three roles in one picture.
        Material {
            base_color: Vec3::new(0.8, 0.3, 0.1),
            base_color_map: laid(map(1, Channel::Rgb), 0, four, as_is),
            roughness: 0.5,
            roughness_map: laid(map(4, Channel::Green), 0, four, as_is),
            metallic: 1.0,
            metallic_map: laid(map(4, Channel::Blue), 0, four, as_is),
            occlusion_map: laid(map(4, Channel::Red), 0, four, as_is),
            occlusion_strength: 0.7,
            ..named("packed")
        },
        Material {
            base_color_map: map(2, Channel::Rgb),
            opacity_map: map(2, Channel::Alpha),
            transparency: Transparency::Cutout(0.3),
            ..named("leaf")
        },
        // Its picture has an opacity that is not looked at.
        Material {
            base_color_map: map(2, Channel::Rgb),
            ..named("not a leaf")
        },
        Material {
            base_color: Vec3::new(0.2, 0.4, 0.6),
            opacity: 0.5,
            opacity_map: map(3, Channel::Red),
            transparency: Transparency::Blend,
            ..named("veil")
        },
        Material {
            emissive: Vec3::new(3.0, 1.5, 0.3),
            emissive_map: map(1, Channel::Rgb),
            ..named("lamp")
        },
        // Two ways on the same coordinates, and a third on others.
        Material {
            base_color_map: laid(map(1, Channel::Rgb), 1, turned, [Wrap::Clamp, Wrap::Repeat]),
            roughness: 1.0,
            roughness_map: laid(map(3, Channel::Red), 1, four, as_is),
            normal_map: laid(map(5, Channel::Rgb), 0, turned, [Wrap::Clamp; 2]),
            ..named("several ways")
        },
    ];
    let all: Vec<_> = (0..materials.len()).map(Some).collect();
    let mut model = one_box();
    model.textures = textures.collect();
    model.materials = materials;
    model.meshes[0] = mesh_of("pictured", &all);
    for surface in &mut model.meshes[0].surfaces {
        let other = surface.uv_sets[0].iter().map(|uv| *uv * 1.5 + 0.25);
        let other = other.collect();
        surface.uv_sets.push(other);
    }
    model
}

/// The names of the files of a folder, sorted.
fn names(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort();
    names
}

/// Where each picture of a model that was read is.
fn files_of(model: &Model) -> Vec<PathBuf> {
    let file = |texture: &Texture| match &texture.source {
        TextureSource::File(path) => path.clone(),
        other => panic!("{other:?} is no file"),
    };
    model.textures.iter().map(file).collect()
}

#[test]
fn the_pictures_are_found_from_the_file() {
    let [chair, simple] = ["chair.glb", "chair_simple.glb"].map(demo);
    for (name, model) in [
        ("pictured", pictured()),
        ("chair", chair),
        ("simple", simple),
    ] {
        println!("{name}");
        let home = TempDir::new().unwrap();
        let made = home.path().join("made here");
        fs::create_dir(&made).unwrap();
        fbx::write(&model, &made.join("a chair é.fbx"), false).unwrap();
        // No path of the machine is in the file, which goes elsewhere with its folder.
        let file = fs::read(made.join("a chair é.fbx")).unwrap();
        let holds = |what: &str| file.windows(what.len()).any(|it| it == what.as_bytes());
        let whole = fs::canonicalize(home.path()).unwrap();
        assert!(!holds(home.path().to_str().unwrap()) && !holds(whole.to_str().unwrap()));
        assert!(!holds("made here") && !holds("_textures\\"));
        assert!(holds("a chair é_textures/"));
        let there = home.path().join("elsewhere");
        fs::rename(&made, &there).unwrap();

        let path = there.join("a chair é.fbx");
        let back = read(&path);
        let folder = fs::canonicalize(there.join("a chair é_textures")).unwrap();
        let files = files_of(&back);
        assert!(!files.is_empty());
        assert!(files.iter().all(|file| file.parent() == Some(&folder)));
        // Each is written once, and none for nothing.
        assert_eq!(files.len(), names(&folder).len());
        assert_eq!(names(&there), ["a chair é.fbx", "a chair é_textures"]);
        same(&model, &back);
        // The same as the GLB of the same model.
        same(&read_back_from_glb(&model), &back);
    }
}

/// Many tools take a picture in place of the value, and do not read how it lies.
#[test]
fn what_a_picture_shows_is_in_it() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("model.fbx");
    fbx::write(&pictured(), &path, false).unwrap();
    let back = read(&path);
    let named = |name: &str| back.materials.iter().find(|it| it.name == name).unwrap();
    for material in &back.materials[..5] {
        assert!(material.base_color.abs_diff_eq(Vec3::ONE, 1e-6));
        for map in maps(material).into_iter().flatten() {
            assert_eq!(map.uv_transform, Affine2::IDENTITY, "{}", material.name);
        }
    }
    let packed = named("packed");
    assert_eq!((packed.roughness, packed.metallic), (1.0, 1.0));
    assert_eq!(named("veil").opacity, 1.0);
    // A picture that shows what it is worn for keeps its bytes.
    let model = pictured();
    let same_bytes = |map: &Option<Map>, texture: usize| {
        let TextureSource::Embedded(bytes) = &model.textures[texture].source else {
            unreachable!()
        };
        let file = files_of(&back)[map.as_ref().unwrap().texture].clone();
        fs::read(file).unwrap() == **bytes
    };
    let plain = named("as they are");
    assert!(same_bytes(&plain.base_color_map, 0));
    assert!(same_bytes(&plain.roughness_map, 3));
    assert!(same_bytes(&plain.normal_map, 5));
    assert!(same_bytes(&named("leaf").base_color_map, 2));
    // Its opacity would be taken for holes.
    assert!(!same_bytes(&named("not a leaf").base_color_map, 2));
}

#[test]
fn a_picture_that_somebody_changed_is_left_beside_an_fbx() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("model.fbx");
    let folder = home.path().join("model_textures");
    let model = pictured();
    fbx::write(&model, &path, false).unwrap();
    let before = fs::read(&path).unwrap();
    let all = names(&folder);
    let theirs = folder.join(all.last().unwrap());
    fs::write(&theirs, "theirs").unwrap();
    // One that is missing would be made again.
    fs::remove_file(folder.join(&all[0])).unwrap();

    let mut other = model.clone();
    other.parts[0].name = "other".into();
    let refused = fbx::write(&other, &path, false);
    let Err(WriteError::Foreign(file)) = &refused else {
        panic!("{refused:?}")
    };
    assert_eq!(file.file_name(), theirs.file_name());
    assert_eq!(fs::read(&theirs).unwrap(), b"theirs");
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(names(&folder), all[1..]);

    fbx::write(&other, &path, true).unwrap();
    assert_eq!(names(&folder), all);
    same(&other, &read(&path));
}

/// A file of another tool is dressed by the names of the files around it. One of Kassets says all.
#[test]
fn a_material_without_a_picture_takes_none_from_the_folder() {
    let home = TempDir::new().unwrap();
    let mut model = one_box();
    model.materials.push(Material {
        name: "wood".into(),
        ..Material::default()
    });
    model.meshes[0].surfaces[0].material = Some(0);
    let grey = png(1, 1, ExtendedColorType::L8, &[90]);
    fs::write(home.path().join("wood_roughness.png"), grey).unwrap();
    let path = home.path().join("box.fbx");
    fbx::write(&model, &path, false).unwrap();
    let back = read(&path);
    assert_eq!(back.textures.len(), 0);
    same(&model, &back);
}

#[test]
fn what_the_pictures_lose_in_an_fbx_is_said() {
    let home = TempDir::new().unwrap();
    let mut model = pictured();
    let sheared = Affine2::from_cols_array(&[1.0, 0.0, 0.5, 1.0, 0.0, 0.0]);
    let several = &mut model.materials[6];
    several.base_color_map = laid(map(1, Channel::Rgb), 1, sheared, [Wrap::Mirror; 2]);
    let veil = &mut model.materials[4];
    veil.base_color_map = laid(
        map(1, Channel::Rgb),
        1,
        Affine2::IDENTITY,
        [Wrap::Repeat; 2],
    );
    let written = fbx::write(&model, &home.path().join("model.fbx"), false).unwrap();
    for said in [
        "only Kassets reads in an FBX that the material \"packed\" has an occlusion picture",
        "the opacity picture of the material \"veil\" is not placed as its colour: it is left out",
        "a picture of the material \"several ways\" is sheared: it is put straight",
        "a picture of the material \"several ways\" is mirrored past its edges: it is repeated",
    ] {
        let count = written.lost.iter().filter(|it| *it == said).count();
        assert_eq!(count, 1, "{said}: {:#?}", written.lost);
    }
    // What is no number is refused, and nothing is written.
    let path = home.path().join("other.fbx");
    let map = model.materials[6].base_color_map.as_mut().unwrap();
    map.uv_transform.translation.x = f32::NAN;
    let refused = fbx::write(&model, &path, false);
    assert!(matches!(refused, Err(WriteError::Model(_))), "{refused:?}");
    assert_eq!(names(home.path()), ["model.fbx", "model_textures"]);
}

/// A box of these sides, nearer to one end than to the other, as a mesh of its own.
fn boxed(name: &str, sides: [f64; 3]) -> Mesh {
    let budget = &mut Budget::default();
    let solid = cuboid(sides, 0.0, Detail::Fine, budget).unwrap();
    let solid = solid.moved(sides.map(|side| side / 3.0)).unwrap();
    Mesh {
        name: name.into(),
        surfaces: vec![solid.surface(None, budget).unwrap()],
    }
}

/// A part of `machine`, at a share of its movement.
type Way = fn(f32) -> Mat4;

/// A base, and on it: a hinge, a slide, a turn on three axes, a wheel of three turns, a turn that
/// goes through the pole of the angles, a mirrored part that turns and moves, and an arm that holds
/// a leaf that turns its own way.
fn machine() -> (Model, Vec<(usize, Way)>) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let parts: [(&str, Option<usize>, [f64; 3], Way); 9] = [
        ("base", None, [1.0, 0.1, 1.0], |_| Mat4::IDENTITY),
        ("hinge", Some(0), [0.8, 2.0, 0.04], |t| {
            Mat4::from_translation(Vec3::new(0.5, 0.0, 0.0)) * Mat4::from_rotation_y(-t * FRAC_PI_2)
        }),
        ("slide", Some(0), [0.5, 0.2, 0.5], |t| {
            Mat4::from_translation(Vec3::new(0.0, 0.2, t * 0.5))
        }),
        ("spin", Some(0), [1.5, 0.3, 0.6], |t| {
            let axis = Vec3::new(1.0, 2.0, 3.0).normalize();
            let rest = Quat::from_rotation_x(0.4);
            Mat4::from_rotation_translation(
                Quat::from_axis_angle(axis, t * 5.0 * FRAC_PI_2) * rest,
                Vec3::new(-1.0, 0.5, 0.0),
            )
        }),
        ("wheel", Some(0), [0.05, 0.6, 0.6], |t| {
            Mat4::from_translation(Vec3::new(0.0, 0.3, -1.0)) * Mat4::from_rotation_x(t * 3.0 * TAU)
        }),
        ("pole", Some(0), [1.2, 0.2, 0.4], |t| {
            // Half a turn around this axis takes X to -Z: a quarter turn around Y.
            let axis = Vec3::new(1.0, 0.0, -1.0).normalize();
            Mat4::from_quat(Quat::from_axis_angle(axis, t * 1.5 * PI))
        }),
        ("mirror", Some(0), [0.6, 0.4, 0.2], |t| {
            Mat4::from_translation(Vec3::new(1.0, t, 0.0))
                * Mat4::from_rotation_z(t * 2.0)
                * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0))
        }),
        ("arm", Some(0), [2.0, 0.05, 0.05], |t| {
            Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)) * Mat4::from_rotation_z(t * FRAC_PI_2)
        }),
        ("leaf", Some(7), [1.0, 0.02, 0.4], |t| {
            Mat4::from_translation(Vec3::new(2.0, 0.0, 0.0))
                * Mat4::from_rotation_y(t * PI)
                * Mat4::from_rotation_x(t * 0.7)
        }),
    ];
    let mut model = Model::default();
    let mut ways = Vec::new();
    for (at, (name, parent, sides, way)) in parts.into_iter().enumerate() {
        let local = way(0.0);
        let world = parent.map_or(Mat4::IDENTITY, |it| model.parts[it].world) * local;
        model.meshes.push(boxed(name, sides));
        model.parts.push(Part {
            name: name.into(),
            rank: 1,
            parent,
            local,
            world,
            mesh: Some(at),
            volume: None,
        });
        if at > 0 {
            ways.push((at, way));
        }
    }
    (model, ways)
}

/// The places of `ways` noted at `count` even moments of `seconds`, as the noting gives them: each
/// turn on the side of the one before.
fn noted(ways: &[(usize, Way)], count: usize, seconds: f32) -> Noted {
    let shares: Vec<f32> = (0..count)
        .map(|at| at as f32 / (count - 1) as f32)
        .collect();
    let tracks = ways.iter().map(|&(part, way)| {
        let places: Vec<Place> = shares
            .iter()
            .map(|&t| Place::of(&way(t)).unwrap())
            .collect();
        let mut rotations: Vec<Quat> = Vec::with_capacity(count);
        for place in &places {
            let rotation = match rotations.last() {
                Some(before) if before.dot(place.rotation) < 0.0 => -place.rotation,
                _ => place.rotation,
            };
            rotations.push(rotation);
        }
        Track {
            part,
            translations: places.iter().map(|it| it.translation).collect(),
            rotations,
            scales: places.iter().map(|it| it.scale).collect(),
        }
    });
    Noted {
        times: shares.iter().map(|it| it * seconds).collect(),
        values: shares.iter().map(|&it| f64::from(it)).collect(),
        tracks: tracks.collect(),
        stays: Vec::new(),
    }
}

fn dmat4(m: &ufbx::Matrix) -> DMat4 {
    DMat4::from_cols_array(&[
        m.m00, m.m10, m.m20, 0.0, //
        m.m01, m.m11, m.m21, 0.0, //
        m.m02, m.m12, m.m22, 0.0, //
        m.m03, m.m13, m.m23, 1.0,
    ])
}

/// The index of a node of that name.
fn node(scene: &ufbx::Scene, name: &str) -> usize {
    let found = scene.nodes.iter().position(|it| it.element.name == name);
    found.unwrap_or_else(|| panic!("{name}"))
}

/// The scene of an FBX, as ufbx reads it, without a change of unit or axes.
fn scene_of(path: &Path) -> ufbx::SceneRoot {
    let bytes = fs::read(path).unwrap();
    ufbx::load_memory(&bytes, ufbx::LoadOpts::default()).unwrap_or_else(|error| {
        panic!("{}", error.description);
    })
}

#[test]
fn the_fbx_clip_read_again_is_what_is_noted() {
    let (model, ways) = machine();
    let noted = noted(&ways, 9, 2.0);
    let clip = Clip {
        name: "go".into(),
        noted: noted.clone(),
    };
    let home = TempDir::new().unwrap();
    let path = home.path().join("machine.fbx");
    let volumes = Volumes::Points;
    fbx::write_beside(&model, &path, false, volumes, &[], &[clip]).unwrap();
    let scene = scene_of(&path);
    let stacks: Vec<String> = scene
        .anim_stacks
        .iter()
        .map(|it| it.element.name.to_string())
        .collect();
    assert_eq!(stacks, ["go"]);
    let stack = &scene.anim_stacks[0];
    assert_eq!((stack.time_begin, stack.time_end), (0.0, 2.0));

    // The wheel keeps its turns: its angle around X goes on, three whole turns.
    let layer = &stack.layers[0];
    let wheel = &scene.nodes[node(&scene, "wheel")];
    let turned = ufbx::find_anim_prop(layer, &wheel.element, "Lcl Rotation").unwrap();
    let curve = turned.anim_value.curves[0].as_ref().unwrap();
    let keys = &curve.keyframes;
    let (first, last) = (keys[0].value, keys[keys.len() - 1].value);
    assert!(
        ((last - first).abs() - 1080.0).abs() < 1e-3,
        "{first} to {last}"
    );
    assert!(
        keys.iter()
            .all(|key| key.interpolation == ufbx::Interpolation::Linear)
    );
    assert_eq!(keys[keys.len() - 1].time, 2.0);
    // The base does not move: nothing of it is written.
    let base = &scene.nodes[node(&scene, "base")];
    assert!(ufbx::find_anim_props(layer, &base.element).is_empty());

    // In the space of the model: each corner of each box where the noting puts it, to a tenth of a
    // millimetre and what 32 bits lose, at the moments, between them, before and after.
    let corners_of = |mesh: &Mesh| -> Vec<Vec3> {
        let bounds = mesh.bounds().unwrap();
        let (min, max) = (bounds.min, bounds.max);
        let pick = |bit: usize, axis: usize| if bit == 0 { min[axis] } else { max[axis] };
        (0..8)
            .map(|at| Vec3::new(pick(at & 1, 0), pick((at >> 1) & 1, 1), pick(at >> 2, 2)))
            .collect()
    };
    const STEPS: usize = 397;
    let mut worst = 0.0_f64;
    for step in 0..=STEPS {
        let seconds = -0.1 + 2.2 * step as f32 / STEPS as f32;
        let mut locals: Vec<Mat4> = model.parts.iter().map(|part| part.local).collect();
        for (part, local) in noted.at(seconds) {
            locals[part] = local;
        }
        let mut worlds: Vec<Mat4> = Vec::with_capacity(locals.len());
        for (part, local) in model.parts.iter().zip(&locals) {
            let above = part.parent.map_or(Mat4::IDENTITY, |it| worlds[it]);
            worlds.push(above * *local);
        }
        let options = ufbx::EvaluateOpts::default();
        let posed = ufbx::evaluate_scene(&scene, &stack.anim, f64::from(seconds), options).unwrap();
        for (at, part) in model.parts.iter().enumerate() {
            let read = dmat4(&posed.nodes[node(&posed, &part.name)].node_to_world);
            for corner in corners_of(&model.meshes[part.mesh.unwrap()]) {
                let wanted = worlds[at].transform_point3(corner).as_dvec3();
                let found = read.transform_point3(corner.as_dvec3() * 100.0) / 100.0;
                let far = wanted.distance(found);
                worst = worst.max(far);
                assert!(far <= 1.5e-4, "{} at {seconds} s: {far} m", part.name);
            }
        }
    }
    println!("at most {worst} m from what is noted");
}

/// A kilometre away, the last bits of a turn alone are a tenth of a millimetre: they ask for no key.
#[test]
fn a_very_long_part_that_turns_takes_no_more_keys() {
    let way: Way = |t| Mat4::from_rotation_y(-t * std::f32::consts::FRAC_PI_2);
    let mut model = Model::default();
    model.meshes.push(boxed("boom", [2000.0, 1.0, 1.0]));
    model.parts.push(Part {
        name: "boom".into(),
        rank: 1,
        parent: None,
        local: Mat4::IDENTITY,
        world: Mat4::IDENTITY,
        mesh: Some(0),
        volume: None,
    });
    let clip = Clip {
        name: "go".into(),
        noted: noted(&[(0, way)], 5, 2.0),
    };
    let home = TempDir::new().unwrap();
    let path = home.path().join("boom.fbx");
    fbx::write_beside(&model, &path, false, Volumes::Points, &[], &[clip]).unwrap();
    let scene = scene_of(&path);
    let boom = &scene.nodes[node(&scene, "boom")];
    let layer = &scene.anim_stacks[0].layers[0];
    let turned = ufbx::find_anim_prop(layer, &boom.element, "Lcl Rotation").unwrap();
    let curve = turned.anim_value.curves[1].as_ref().unwrap();
    assert_eq!(curve.keyframes.len(), 5);
}

/// Unity finds no movement in a file whose empty layer is not written as a block, where other readers
/// see nothing wrong: thirteen zeros end it.
#[test]
fn the_layer_of_an_fbx_clip_is_a_block() {
    let (model, ways) = machine();
    let clip = Clip {
        name: "go".into(),
        noted: noted(&ways, 3, 2.0),
    };
    let home = TempDir::new().unwrap();
    let path = home.path().join("machine.fbx");
    fbx::write_beside(&model, &path, false, Volumes::Points, &[], &[clip]).unwrap();
    let bytes = fs::read(&path).unwrap();
    // The name of the record, after its length: the one of the definitions is a text, after four bytes.
    let name = b"\x0eAnimationLayer";
    let found = bytes.windows(name.len()).position(|it| it == name).unwrap();
    let end = u32::from_le_bytes(bytes[found - 12..found - 8].try_into().unwrap()) as usize;
    assert_eq!(bytes[end - 13..end], [0; 13]);
}
