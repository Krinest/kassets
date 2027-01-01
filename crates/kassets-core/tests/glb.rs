//! A model written as a GLB, and read again.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use image::codecs::png::PngEncoder;
use image::codecs::tga::TgaEncoder;
use image::{ExtendedColorType, ImageBuffer, ImageEncoder, ImageFormat, Rgba};
use kassets_core::changes::{Places, text};
use kassets_core::export::as_seen;
use kassets_core::glam::{Affine2, Mat4, Quat, Vec2, Vec3};
use kassets_core::glb::{self, Options, Pictures, Volumes, WriteError, Written};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Model, Part, Surface, Texture, TextureSource, Transparency, Wrap,
};
use kassets_core::motions::{Clip, Noted, Track};
use kassets_core::{Folder, Limits, read_model};
use serde_json::{Value, json};
use tempfile::TempDir;

type Rgba16Image = ImageBuffer<Rgba<u16>, Vec<u16>>;

const INSIDE: Options = Options {
    pictures: Pictures::Inside,
    replace: false,
    volumes: Volumes::Points,
};
const BESIDE: Options = Options {
    pictures: Pictures::Beside,
    replace: false,
    volumes: Volumes::Points,
};

fn read(path: &Path) -> Model {
    let folder = Folder::open(path.parent().unwrap()).unwrap();
    let path = folder.root().join(path.file_name().unwrap());
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(reading.findings, [], "{}", path.display());
    reading.model
}

fn demo(name: &str) -> Model {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let folder = Folder::open(&folder).unwrap();
    let path = folder.root().join(name);
    read_model(&folder, &path, &Limits::default())
        .unwrap()
        .model
}

fn write(model: &Model, path: &Path, options: &Options) -> Written {
    let written = glb::write(model, path, options).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(written.lost, [] as [String; 0]);
    written
}

// ---------------------------------------------------------------- what is the same

fn picture(model: &Model, texture: usize) -> Vec<u8> {
    match &model.textures[texture].source {
        TextureSource::Embedded(bytes) => bytes.to_vec(),
        TextureSource::File(path) => fs::read(path).unwrap(),
        TextureSource::Missing(name) => panic!("{name} is missing"),
    }
}

fn pixels(model: &Model, texture: usize) -> Rgba16Image {
    let bytes = picture(model, texture);
    let decoded = image::load_from_memory(&bytes)
        .or_else(|_| image::load_from_memory_with_format(&bytes, ImageFormat::Tga));
    decoded.unwrap().to_rgba16()
}

/// The values a map gives, a list for each pixel.
fn seen(model: &Model, map: &Map) -> (u32, u32, Vec<u16>) {
    let image = pixels(model, map.texture);
    let values = image.pixels().flat_map(|pixel| match map.channel {
        Channel::Rgb => pixel.0[..3].to_vec(),
        Channel::Red => vec![pixel.0[0]],
        Channel::Green => vec![pixel.0[1]],
        Channel::Blue => vec![pixel.0[2]],
        Channel::Alpha => vec![pixel.0[3]],
    });
    (image.width(), image.height(), values.collect())
}

fn same_map(a: &Model, b: &Model, one: &Option<Map>, other: &Option<Map>, place: &str) {
    match (one, other) {
        (None, None) => {}
        // A picture that says 1 everywhere says nothing.
        (None, Some(other)) => {
            let values = seen(b, other).2;
            assert!(values.iter().all(|&v| v == u16::MAX), "{place}");
        }
        (Some(_), None) => panic!("{place}: the picture is gone"),
        (Some(one), Some(other)) => {
            assert!(seen(a, one) == seen(b, other), "{place}: other values");
            assert_eq!(one.uv_set, other.uv_set, "{place}");
            assert_eq!(one.wrap, other.wrap, "{place}");
            assert!(
                one.uv_transform.abs_diff_eq(other.uv_transform, 1e-5),
                "{place}"
            );
        }
    }
}

fn same_material(a: &Model, b: &Model, one: &Material, other: &Material) {
    let name = &one.name;
    assert_eq!((&one.name, one.rank), (&other.name, other.rank));
    assert_eq!(one.transparency, other.transparency, "{name}");
    assert_eq!(one.double_sided, other.double_sided, "{name}");
    assert!(one.base_color.abs_diff_eq(other.base_color, 1e-6), "{name}");
    assert!(one.emissive.abs_diff_eq(other.emissive, 1e-5), "{name}");
    let numbers = |m: &Material| {
        [
            m.opacity,
            m.transmission,
            m.metallic,
            m.roughness,
            if m.normal_map.is_some() {
                m.normal_scale
            } else {
                1.0
            },
            if m.occlusion_map.is_some() {
                m.occlusion_strength
            } else {
                1.0
            },
        ]
    };
    assert_eq!(numbers(one), numbers(other), "{name}");
    let maps = |m: &Material| {
        [
            m.base_color_map.clone(),
            m.opacity_map.clone(),
            m.metallic_map.clone(),
            m.roughness_map.clone(),
            m.normal_map.clone(),
            m.occlusion_map.clone(),
            m.emissive_map.clone(),
        ]
    };
    for (role, (x, y)) in maps(one).iter().zip(&maps(other)).enumerate() {
        // What is multiplied by 0 says nothing, whatever it holds.
        if role == 2 && one.metallic == 0.0 && x.is_none() {
            continue;
        }
        same_map(a, b, x, y, &format!("{name}, map {role}"));
    }
}

/// What the corners of the triangles hold: a written model may number its vertices otherwise.
fn same_surface(one: &Surface, other: &Surface) {
    assert_eq!(one.material, other.material);
    assert_eq!(one.triangles.len(), other.triangles.len());
    for (a, b) in one.triangles.iter().zip(&other.triangles) {
        for (&a, &b) in a.iter().zip(b) {
            let (a, b) = (a as usize, b as usize);
            assert_eq!(one.positions[a], other.positions[b]);
            assert!(one.normals[a].abs_diff_eq(other.normals[b], 1e-6));
            for (set, uvs) in one.uv_sets.iter().enumerate() {
                assert_eq!(uvs[a], other.uv_sets[set][b]);
            }
            if !one.tangents.is_empty() {
                assert!(one.tangents[a].abs_diff_eq(other.tangents[b], 1e-6));
            }
        }
    }
}

fn same(a: &Model, b: &Model) {
    assert_eq!(a.parts.len(), b.parts.len());
    let mut meshes = HashMap::new();
    let mut back = HashMap::new();
    for (index, (one, other)) in a.parts.iter().zip(&b.parts).enumerate() {
        assert_eq!(a.part_path(index), b.part_path(index));
        assert_eq!((&one.name, one.parent), (&other.name, other.parent));
        assert!(one.local.abs_diff_eq(other.local, 1e-5), "{}", one.name);
        assert_eq!(one.is_mirrored(), other.is_mirrored(), "{}", one.name);
        assert_eq!(one.mesh.is_some(), other.mesh.is_some(), "{}", one.name);
        let (Some(x), Some(y)) = (one.mesh, other.mesh) else {
            continue;
        };
        // What is shared stays shared, and nothing else becomes it.
        assert_eq!(*meshes.entry(x).or_insert(y), y);
        assert_eq!(*back.entry(y).or_insert(x), x);
    }
    for (&x, &y) in &meshes {
        let (one, other) = (&a.meshes[x], &b.meshes[y]);
        assert_eq!(one.name, other.name);
        assert_eq!(one.surfaces.len(), other.surfaces.len(), "{}", one.name);
        for (one, other) in one.surfaces.iter().zip(&other.surfaces) {
            same_surface(one, other);
        }
    }
    assert_eq!(a.materials.len(), b.materials.len());
    for (one, other) in a.materials.iter().zip(&b.materials) {
        same_material(a, b, one, other);
    }
    assert_eq!(a.bounds(), b.bounds());
}

// ---------------------------------------------------------------- the models

fn png(width: u32, height: u32, color: ExtendedColorType, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(pixels, width, height, color)
        .unwrap();
    bytes
}

fn texture(name: &str, bytes: Vec<u8>) -> Texture {
    Texture {
        name: name.to_owned(),
        source: TextureSource::Embedded(bytes.into()),
        found: None,
    }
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

fn square(material: Option<usize>, side: f32) -> Surface {
    let corners = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    Surface {
        material,
        positions: corners.map(|c| (c * side).extend(0.0)).to_vec(),
        normals: vec![Vec3::Z; 4],
        tangents: Vec::new(),
        uv_sets: vec![corners.map(|c| Vec2::new(c.x, 1.0 - c.y)).to_vec()],
        colours: Vec::new(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    }
}

/// Parts, each after its parent, with the ranks a reader would give.
struct Tree(Vec<Part>, HashMap<(Option<usize>, String), usize>);

impl Tree {
    fn add(
        &mut self,
        name: &str,
        parent: Option<usize>,
        local: Mat4,
        mesh: Option<usize>,
    ) -> usize {
        let rank = self.1.entry((parent, name.to_owned())).or_default();
        *rank += 1;
        let world = parent.map_or(local, |p| self.0[p].world * local);
        self.0.push(Part {
            name: name.to_owned(),
            rank: *rank,
            parent,
            local,
            world,
            mesh,
            volume: None,
        });
        self.0.len() - 1
    }
}

/// A thousand parts: names that are the same or empty, meshes that several parts use, places that
/// are moved, turned, stretched and mirrored.
fn thousand() -> Model {
    let grey = png(2, 2, ExtendedColorType::Rgb8, &[128; 12]);
    let materials = vec![
        Material {
            name: "plain".into(),
            base_color: Vec3::new(0.1, 0.2, 0.3),
            double_sided: true,
            ..Material::default()
        },
        Material {
            name: "plain".into(),
            rank: 2,
            emissive: Vec3::new(4.0, 2.0, 0.5),
            transmission: 0.5,
            base_color_map: map(0, Channel::Rgb),
            ..Material::default()
        },
        Material {
            transparency: Transparency::Cutout(0.25),
            opacity: 0.75,
            ..Material::default()
        },
    ];
    let meshes = (0..7)
        .map(|at| Mesh {
            name: if at % 3 == 0 {
                String::new()
            } else {
                format!("mesh {at}")
            },
            surfaces: vec![
                square(Some(at % 3), 0.1 + at as f32 * 0.01),
                square(None, 0.05),
            ],
        })
        .collect();
    let mut tree = Tree(Vec::new(), HashMap::new());
    let root = tree.add("root", None, Mat4::IDENTITY, None);
    for group in 0..10 {
        let turned = Mat4::from_rotation_translation(
            Quat::from_rotation_y(group as f32 * 0.3),
            Vec3::new(group as f32, 0.0, 0.0),
        );
        let group = tree.add("group", Some(root), turned, None);
        for at in 0..99 {
            let name = ["leg", "leg", "", "a/b#c~d", "é"][at % 5];
            let place = Vec3::new(0.0, at as f32 * 0.1, 0.0);
            let scale = match at % 4 {
                0 => Vec3::ONE,
                1 => Vec3::new(-1.0, 1.0, 1.0),
                2 => Vec3::new(2.0, 0.5, 1.0),
                _ => Vec3::splat(1.0),
            };
            let turn = if at % 7 == 0 { 0.4 } else { 0.0 };
            let local =
                Mat4::from_scale_rotation_translation(scale, Quat::from_rotation_z(turn), place);
            tree.add(name, Some(group), local, Some(at % 7));
        }
    }
    Model {
        parts: tree.0,
        meshes,
        materials,
        textures: vec![texture("grey", grey)],
        animated: false,
        zones: None,
        dressed: Vec::new(),
    }
}

/// Pictures that glTF wants in another form: roughness and metal apart, an opacity of its own, a
/// normal map on a surface without tangents.
fn apart() -> Model {
    let ramp = |from: u8| (0..16).map(|at| from + at * 8).collect::<Vec<u8>>();
    let grey = |from| png(4, 4, ExtendedColorType::L8, &ramp(from));
    let colour = png(4, 4, ExtendedColorType::Rgb8, &[90; 48]);
    let flat = png(4, 4, ExtendedColorType::Rgb8, &[128, 128, 255].repeat(16));
    let material = Material {
        name: "apart".into(),
        base_color: Vec3::ONE,
        base_color_map: map(0, Channel::Rgb),
        opacity_map: map(1, Channel::Red),
        transparency: Transparency::Blend,
        metallic: 1.0,
        metallic_map: map(2, Channel::Red),
        roughness: 1.0,
        roughness_map: map(3, Channel::Red),
        occlusion_map: map(4, Channel::Red),
        normal_map: map(5, Channel::Rgb),
        ..Material::default()
    };
    let mut tree = Tree(Vec::new(), HashMap::new());
    tree.add("square", None, Mat4::IDENTITY, Some(0));
    Model {
        parts: tree.0,
        meshes: vec![Mesh {
            name: "square".into(),
            surfaces: vec![square(Some(0), 1.0)],
        }],
        materials: vec![material],
        textures: vec![
            texture("colour", colour),
            texture("opacity", grey(1)),
            texture("metal", grey(2)),
            texture("rough", grey(3)),
            texture("ao", grey(4)),
            texture("normal", flat),
        ],
        animated: false,
        zones: None,
        dressed: Vec::new(),
    }
}

/// The files of a folder and of those under it, with what they hold.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut next = vec![folder.to_owned()];
    while let Some(at) = next.pop() {
        for entry in fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                next.push(path);
            } else {
                let bytes = fs::read(&path).unwrap();
                found.insert(path.strip_prefix(folder).unwrap().to_owned(), bytes);
            }
        }
    }
    found
}

/// The demo chair with changes, as it is exported.
fn changed() -> Model {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let folder = Folder::open(&folder).unwrap();
    let chair = demo("chair.glb");
    let changes = r##"
version = 1

[[change]]
on = { material = "painted_metal" }
texture = { color = "textures/fabric_basecolor.png", roughness = "textures/fabric_roughness.png", normal = "textures/fabric_normal.png" }
pattern = 0.1

[[change]]
on = { material = "plastic" }
tint = "#a03020"

[[change]]
on = { object = "chair/frame/seat" }
tint = "#2e5e8c"
roughness = 0.4
"##;
    let changes = text::read(changes).unwrap().changes;
    let looks = Places::of(&chair).looks(&changes);
    assert_eq!(looks.waiting(), []);
    let seen = as_seen(&chair, &looks, &folder, &Limits::default()).unwrap();
    assert_eq!(seen.lost, [] as [String; 0]);
    seen.model
}

fn models() -> [(&'static str, Model); 6] {
    [
        ("chair", demo("chair.glb")),
        ("chair_simple", demo("chair_simple.glb")),
        ("chair_fbx", demo("chair.fbx")),
        ("thousand", thousand()),
        ("apart", apart()),
        ("changed", changed()),
    ]
}

// ---------------------------------------------------------------- the scenarios

#[test]
fn a_model_written_and_read_again_is_the_same() {
    for (name, model) in models() {
        let home = TempDir::new().unwrap();
        let path = home.path().join(format!("{name}.glb"));
        write(&model, &path, &INSIDE);
        let again = read(&path);
        same(&model, &again);
    }
}

/// An engine that reads a size below 0 gives it to what it puts under the part, as a collider.
#[test]
fn half_a_turn_is_written_as_a_turn_in_a_glb() {
    let turns = [
        (Vec3::X, [1.0, 0.0, 0.0, 0.0]),
        (Vec3::Y, [0.0, 1.0, 0.0, 0.0]),
        (Vec3::Z, [0.0, 0.0, 1.0, 0.0]),
    ];
    let sizes = [Vec3::ONE, Vec3::new(1.0, 2.0, 3.0)];
    let mut tree = Tree(Vec::new(), HashMap::new());
    for (axis, _) in turns {
        for size in sizes {
            // Exactly, as a script gives it: 0, 1 and -1 alone.
            let half = Mat4::from_scale(axis * 2.0 - Vec3::ONE);
            let local = Mat4::from_translation(Vec3::X) * half * Mat4::from_scale(size);
            let name = format!("half_{}", tree.0.len());
            tree.add(&name, None, local, Some(0));
        }
    }
    let model = Model {
        parts: tree.0,
        meshes: vec![Mesh {
            name: "square".into(),
            surfaces: vec![square(None, 1.0)],
        }],
        ..Model::default()
    };

    let home = TempDir::new().unwrap();
    let path = home.path().join("half.glb");
    write(&model, &path, &INSIDE);
    let bytes = fs::read(&path).unwrap();
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let file: Value = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
    let file = file["nodes"].as_array().unwrap();
    for (rank, node) in file.iter().enumerate() {
        let (axis, turn) = turns[rank / sizes.len()];
        let size = sizes[rank % sizes.len()];
        assert_eq!(node["rotation"], json!(turn), "{axis}: {node}");
        let written = node.get("scale").cloned();
        let written = written.unwrap_or(json!([1.0, 1.0, 1.0]));
        assert_eq!(written, json!(size.to_array()), "{axis}: {node}");
    }
    assert_eq!(file.len(), model.parts.len());
    same(&model, &read(&path));
}

#[test]
fn the_pictures_are_inside_or_beside() {
    let chair = demo("chair.glb");
    let used = |model: &Model| {
        let mut pictures: Vec<Vec<u8>> = (0..model.textures.len())
            .map(|at| picture(model, at))
            .collect();
        pictures.sort();
        pictures
    };

    let home = TempDir::new().unwrap();
    let path = home.path().join("chair.glb");
    write(&chair, &path, &INSIDE);
    assert_eq!(files(home.path()).len(), 1);
    let inside = read(&path);
    let is_inside = |t: &Texture| matches!(t.source, TextureSource::Embedded(_));
    assert!(inside.textures.iter().all(is_inside));
    // The bytes of a PNG are copied as they are.
    assert_eq!(used(&inside), used(&chair));

    let home = TempDir::new().unwrap();
    let path = home.path().join("a chair %.glb");
    write(&chair, &path, &BESIDE);
    let beside = read(&path);
    let folder = fs::canonicalize(home.path())
        .unwrap()
        .join("a chair %_textures");
    for texture in &beside.textures {
        let TextureSource::File(file) = &texture.source else {
            panic!("{} is not a file", texture.name);
        };
        assert_eq!(file.parent(), Some(folder.as_path()));
    }
    assert_eq!(used(&beside), used(&chair));
    assert_eq!(files(home.path()).len(), 1 + chair.textures.len());
    same(&chair, &beside);
}

#[test]
fn the_validator_has_nothing_to_say() {
    let Some(validator) = env::var_os("KASSETS_GLTF_VALIDATOR") else {
        // CI installs it: tools/gltf-validator.sh.
        assert!(env::var_os("CI").is_none(), "the validator is not there");
        return;
    };
    // Notes, not faults: what a model holds and nothing uses is kept on purpose, and pictures
    // beside were asked for.
    const KEPT: [&str; 6] = [
        "ACCESSOR_INDEX_TRIANGLE_DEGENERATE",
        "IMAGE_NPOT_DIMENSIONS",
        "MESH_PRIMITIVE_UNUSED_TEXCOORD",
        "UNUSED_MESH_TANGENT",
        "UNUSED_OBJECT",
        "URI_GLB",
    ];
    for (name, model) in models() {
        for options in [INSIDE, BESIDE] {
            let home = TempDir::new().unwrap();
            let path = home.path().join(format!("{name}.glb"));
            write(&model, &path, &options);
            let said = Command::new(&validator)
                .arg("--stdout")
                .arg(&path)
                .output()
                .unwrap();
            let report: Value = serde_json::from_slice(&said.stdout).unwrap();
            let issues = &report["issues"];
            let messages = issues["messages"].as_array().unwrap();
            let wrong: Vec<&Value> = messages
                .iter()
                .filter(|m| !KEPT.contains(&m["code"].as_str().unwrap()))
                .collect();
            assert!(wrong.is_empty(), "{name}: {wrong:#?}");
            assert_eq!(issues["numErrors"], 0, "{name}");
            assert_eq!(issues["numWarnings"], 0, "{name}");
        }
    }
}

/// A lid turned on its box, which a clip opens and slides: its node has a matrix at rest.
fn lid() -> (Model, Clip) {
    let mut tree = Tree(Vec::new(), HashMap::new());
    let turned = Mat4::from_rotation_translation(Quat::from_rotation_z(0.3), Vec3::Y);
    tree.add("box", None, Mat4::IDENTITY, Some(0));
    tree.add("lid", Some(0), turned, Some(0));
    let model = Model {
        parts: tree.0,
        meshes: vec![Mesh {
            name: "square".into(),
            surfaces: vec![square(None, 1.0)],
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        animated: false,
        zones: None,
        dressed: Vec::new(),
    };
    let turn = |angle: f32| Quat::from_rotation_z(0.3) * Quat::from_rotation_x(angle);
    let clip = Clip {
        name: "open".into(),
        noted: Noted {
            times: vec![0.0, 0.5, 1.5],
            values: vec![0.0, 45.0, 90.0],
            tracks: vec![Track {
                part: 1,
                translations: vec![Vec3::Y, Vec3::Y, Vec3::new(0.0, 1.0, 0.2)],
                rotations: vec![turn(0.0), turn(0.8), turn(1.6)],
                scales: vec![Vec3::ONE],
            }],
            stays: Vec::new(),
        },
    };
    (model, clip)
}

#[test]
fn a_clip_is_written_as_glb_says_it() {
    let (model, clip) = lid();
    let home = TempDir::new().unwrap();
    let path = home.path().join("lid.glb");
    glb::write_beside(&model, &path, &INSIDE, &[], &[clip]).unwrap();
    let bytes = fs::read(&path).unwrap();
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let json: Value = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
    let lid = &json["nodes"][1];
    assert!(
        lid.get("matrix").is_none() && lid["rotation"].is_array(),
        "{lid}"
    );
    let animation = &json["animations"][0];
    assert_eq!(animation["name"], "open");
    // What changes, and nothing else: the size stays.
    let channels = animation["channels"].as_array().unwrap().iter();
    let paths: Vec<&str> = channels
        .map(|it| it["target"]["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["translation", "rotation"]);
    let Some(validator) = env::var_os("KASSETS_GLTF_VALIDATOR") else {
        assert!(env::var_os("CI").is_none(), "the validator is not there");
        return;
    };
    let said = Command::new(&validator)
        .arg("--stdout")
        .arg(&path)
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&said.stdout).unwrap();
    let issues = &report["issues"];
    assert_eq!(issues["numErrors"], 0, "{issues:#}");
    assert_eq!(issues["numWarnings"], 0, "{issues:#}");
}

#[test]
fn the_same_model_gives_the_same_bytes() {
    for options in [INSIDE, BESIDE] {
        let written: Vec<_> = (0..2)
            .map(|_| {
                let home = TempDir::new().unwrap();
                for (name, model) in models() {
                    write(&model, &home.path().join(format!("{name}.glb")), &options);
                }
                files(home.path())
            })
            .collect();
        assert_eq!(written[0], written[1]);
    }
}

// ---------------------------------------------------------------- the rest

#[test]
fn a_file_kassets_did_not_write_is_replaced_only_when_told() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("chair.glb");
    let theirs =
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo/chair_simple.glb"))
            .unwrap();
    fs::write(&path, &theirs).unwrap();
    let refused = glb::write(&apart(), &path, &INSIDE);
    assert!(
        matches!(refused, Err(WriteError::Foreign(_))),
        "{refused:?}"
    );
    assert_eq!(fs::read(&path).unwrap(), theirs);
    assert_eq!(files(home.path()).len(), 1);

    let told = Options {
        replace: true,
        ..INSIDE
    };
    write(&apart(), &path, &told);
    // What Kassets wrote is replaced without asking.
    write(&thousand(), &path, &INSIDE);
    same(&thousand(), &read(&path));
}

#[test]
fn what_cannot_be_right_is_not_written() {
    let home = TempDir::new().unwrap();
    let path = home.path().join("model.glb");
    write(&apart(), &path, &INSIDE);
    let before = fs::read(&path).unwrap();
    let wrong: [fn(&mut Model); 3] = [
        |m| m.meshes[0].surfaces[0].positions[0].x = f32::NAN,
        |m| m.materials[0].roughness = f32::INFINITY,
        // Sheared: a place of glTF cannot be.
        |m| m.parts[0].local.y_axis.x = 0.5,
    ];
    for change in wrong {
        let mut model = apart();
        change(&mut model);
        let refused = glb::write(&model, &path, &INSIDE);
        assert!(matches!(refused, Err(WriteError::Model(_))), "{refused:?}");
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

#[test]
fn a_tga_is_written_as_a_png() {
    let pixels: Vec<u8> = (0..48).collect();
    let mut tga = Vec::new();
    TgaEncoder::new(&mut tga)
        .encode(&pixels, 4, 4, ExtendedColorType::Rgb8)
        .unwrap();
    let mut model = apart();
    model.textures[0] = texture("colour", tga);
    model.materials[0].transparency = Transparency::Opaque;
    model.materials[0].opacity_map = None;
    let home = TempDir::new().unwrap();
    let path = home.path().join("model.glb");
    write(&model, &path, &INSIDE);
    let again = read(&path);
    same(&model, &again);
    let colour = again.materials[0].base_color_map.as_ref().unwrap().texture;
    assert!(picture(&again, colour).starts_with(b"\x89PNG"));
}

#[test]
fn what_is_left_out_is_said() {
    let mut model = apart();
    model.textures[0].source = TextureSource::Missing("away.png".into());
    model.textures[5] = texture("normal", b"not a picture".to_vec());
    model.materials[0].base_color = Vec3::new(2.0, 0.5, 0.5);
    let home = TempDir::new().unwrap();
    let path = home.path().join("model.glb");
    let lost = glb::write(&model, &path, &INSIDE).unwrap().lost.join("\n");
    for said in ["away.png", "normal", "0 and 1"] {
        assert!(lost.contains(said), "{said}: {lost}");
    }
    read(&path);
}
