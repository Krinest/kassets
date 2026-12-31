//! GLB and glTF files read as models. The small files are written by the tests.

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use kassets_core::facts::Facts;
use kassets_core::glam::{Vec2, Vec3, Vec4};
use kassets_core::model::{Channel, Map, TextureSource, Transparency, Wrap};
use kassets_core::{
    FindingKind, Folder, Limits, Model, ReadError, ReadErrorKind, Reading, read_model,
};
use serde_json::{Value, json};
use tempfile::TempDir;

mod common;

// ---------------------------------------------------------------- the demo chair

fn demo(name: &str) -> Model {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let path = folder.join(name);
    let folder = Folder::open(&folder).unwrap();
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(reading.findings, []);
    reading.model
}

fn numbers(values: Vec3) -> String {
    values.to_array().map(number).join(" ")
}

fn number(value: f32) -> String {
    let text = format!("{value:.3}");
    if text == "-0.000" {
        "0.000".to_owned()
    } else {
        text
    }
}

fn summary(model: &Model) -> String {
    let mut text = String::new();
    let shown = model.parts.iter().filter(|p| p.mesh.is_some()).count();
    let size = numbers(model.bounds().unwrap().size());
    let triangles = model.triangle_count();
    writeln!(
        text,
        "model: parts {shown}, triangles {triangles}, size {size}"
    )
    .unwrap();
    for (index, part) in model.parts.iter().enumerate() {
        let path = model.part_path(index);
        let Some(mesh) = part.mesh else {
            writeln!(text, "group {path}").unwrap();
            continue;
        };
        let mesh = &model.meshes[mesh];
        let materials: Vec<&str> = mesh
            .surfaces
            .iter()
            .map(|s| model.materials[s.material.unwrap()].name.as_str())
            .collect();
        writeln!(
            text,
            "part {path}: mesh {}, triangles {}, size {}, pivot {}, materials {}",
            mesh.name,
            mesh.triangle_count(),
            numbers(model.part_bounds(index).unwrap().size()),
            numbers(part.pivot()),
            materials.join(" ")
        )
        .unwrap();
    }
    for material in &model.materials {
        let roles = [
            ("base_color", &material.base_color_map),
            ("opacity", &material.opacity_map),
            ("metallic", &material.metallic_map),
            ("roughness", &material.roughness_map),
            ("normal", &material.normal_map),
            ("occlusion", &material.occlusion_map),
            ("emissive", &material.emissive_map),
        ];
        let mut maps = String::new();
        for (role, map) in roles {
            if let Some(map) = map {
                let name = &model.textures[map.texture].name;
                write!(maps, " {role}={name}.{:?}", map.channel).unwrap();
            }
        }
        if maps.is_empty() {
            maps.push_str(" none");
        }
        writeln!(
            text,
            "material {}: color {}, metallic {}, roughness {}, maps{maps}",
            material.name,
            numbers(material.base_color),
            number(material.metallic),
            number(material.roughness)
        )
        .unwrap();
    }
    for texture in &model.textures {
        let TextureSource::Embedded(bytes) = &texture.source else {
            panic!("{} is not inside the model", texture.name);
        };
        assert!(bytes.starts_with(b"\x89PNG"), "{}", texture.name);
        let (name, size) = (&texture.name, bytes.len());
        writeln!(text, "texture {name}: {size} bytes inside the model").unwrap();
    }
    text
}

#[test]
fn the_chair_has_its_parts_and_its_size() {
    let chair = demo("chair.glb");
    assert_eq!(summary(&chair), include_str!("kept/chair.txt"));

    // It stands on the floor, and faces +Z.
    assert!(chair.bounds().unwrap().min.y.abs() < 0.002);
    let pivot = |path: &str| chair.parts[chair.part_at(path).unwrap()].pivot();
    assert!(pivot("chair/frame/back").z < pivot("chair/frame/seat").z);
    assert!(pivot("chair/frame/armrest_left").x > 0.0);

    // The casters are five uses of one mesh.
    let mesh = |n: usize| {
        let path = format!("chair/frame/caster_{n}");
        chair.parts[chair.part_at(&path).unwrap()].mesh
    };
    assert!((2..=5).all(|n| mesh(n) == mesh(1)));
}

#[test]
fn the_simple_chair_is_one_part_of_one_material() {
    let chair = demo("chair_simple.glb");
    assert_eq!(summary(&chair), include_str!("kept/chair_simple.txt"));
}

// ---------------------------------------------------------------- small files

/// An opened folder with a file beside it that must never be read.
struct Bench {
    around: TempDir,
    folder: Folder,
}

impl Bench {
    fn new() -> Self {
        let around = tempfile::tempdir().unwrap();
        let root = around.path().join("opened");
        fs::create_dir_all(root.join("models")).unwrap();
        fs::write(around.path().join("secret.png"), "secret").unwrap();
        let folder = Folder::open(&root).unwrap();
        Self { around, folder }
    }

    /// A path in the opened folder.
    fn path(&self, name: &str) -> PathBuf {
        self.folder.root().join(name)
    }

    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        common::keep_as_seed(&path, bytes.as_ref());
        fs::write(&path, bytes).unwrap();
        path
    }

    fn read_bytes(&self, name: &str, bytes: &[u8]) -> Result<Reading, ReadError> {
        let path = self.write(name, bytes);
        read_model(&self.folder, &path, &Limits::default())
    }

    /// Reads a document as `models/model.gltf`.
    fn read(&self, document: &Value) -> Result<Reading, ReadError> {
        self.read_bytes("models/model.gltf", document.to_string().as_bytes())
    }

    /// Reads a triangle whose colour is this picture.
    fn read_texture(&self, uri: &str) -> Reading {
        let mut document = triangle();
        document["images"] = json!([{ "uri": uri }]);
        document["textures"] = json!([{ "source": 0 }]);
        document["materials"] =
            json!([{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }]);
        document["meshes"][0]["primitives"][0]["material"] = json!(0);
        self.read(&document).unwrap()
    }

    /// The picture is not opened, it is said, and the triangle is shown.
    fn assert_refused(&self, uri: &str) {
        let reading = self.read_texture(uri);
        let source = &reading.model.textures[0].source;
        assert_eq!(*source, TextureSource::Missing(uri.to_owned()), "{uri}");
        assert_eq!(kinds(&reading), [FindingKind::Outside], "{uri}");
        assert_eq!(reading.findings[0].place, "images[0]");
        assert_eq!(reading.model.triangle_count(), 1);
    }

    fn secret(&self) -> PathBuf {
        fs::canonicalize(self.around.path().join("secret.png")).unwrap()
    }
}

fn kinds(reading: &Reading) -> Vec<FindingKind> {
    reading.findings.iter().map(|f| f.kind).collect()
}

fn paths(model: &Model) -> Vec<String> {
    let parts = 0..model.parts.len();
    parts.map(|part| model.part_path(part)).collect()
}

/// The extensions of a node that says this of whether it is visible.
fn visible(said: Value) -> Value {
    json!({ "KHR_node_visibility": { "visible": said } })
}

fn read(document: &Value) -> Result<Reading, ReadError> {
    Bench::new().read(document)
}

fn data_address(bytes: &[u8]) -> String {
    let data = STANDARD.encode(bytes);
    format!("data:application/octet-stream;base64,{data}")
}

/// Builds a document from lists of numbers.
struct Builder {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Builder {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            views: Vec::new(),
            accessors: Vec::new(),
        }
    }

    fn view(&mut self, bytes: &[u8]) -> usize {
        let (offset, length) = (self.bytes.len(), bytes.len());
        self.bytes.extend(bytes);
        self.views
            .push(json!({ "buffer": 0, "byteOffset": offset, "byteLength": length }));
        self.views.len() - 1
    }

    fn accessor(&mut self, accessor: Value) -> usize {
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn floats<const N: usize>(&mut self, items: &[[f32; N]]) -> usize {
        let bytes: Vec<u8> = items
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let view = self.view(&bytes);
        self.accessor(json!({
            "bufferView": view,
            "componentType": 5126,
            "count": items.len(),
            "type": format!("VEC{N}"),
        }))
    }

    fn indices(&mut self, items: &[u16]) -> usize {
        let bytes: Vec<u8> = items.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes);
        self.accessor(json!({
            "bufferView": view,
            "componentType": 5123,
            "count": items.len(),
            "type": "SCALAR",
        }))
    }

    /// One node that shows one mesh made of these surfaces.
    fn document(self, primitives: Value) -> Value {
        json!({
            "asset": { "version": "2.0" },
            "nodes": [{ "name": "thing", "mesh": 0 }],
            "meshes": [{ "name": "thing", "primitives": primitives }],
            "accessors": self.accessors,
            "bufferViews": self.views,
            "buffers": [{ "byteLength": self.bytes.len(), "uri": data_address(&self.bytes) }],
        })
    }
}

const CORNERS: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];

/// A triangle 1 m wide and 2 m high, whose front is towards +Z.
fn triangle() -> Value {
    let mut builder = Builder::new();
    let positions = builder.floats(&CORNERS);
    let normals = builder.floats(&[[0.0, 0.0, 1.0]; 3]);
    let indices = builder.indices(&[0, 1, 2]);
    builder.document(json!([{
        "attributes": { "POSITION": positions, "NORMAL": normals },
        "indices": indices,
    }]))
}

/// A GLB file of a JSON text and its binary part.
fn glb(json: &str, binary: &[u8]) -> Vec<u8> {
    let mut json = json.as_bytes().to_vec();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut binary = binary.to_vec();
    binary.resize(binary.len().next_multiple_of(4), 0);
    let length = 12 + 8 + json.len() + 8 + binary.len();
    let word = |value: usize| (value as u32).to_le_bytes();
    let mut bytes = b"glTF".to_vec();
    bytes.extend(word(2));
    bytes.extend(word(length));
    bytes.extend(word(json.len()));
    bytes.extend(b"JSON");
    bytes.extend(json);
    bytes.extend(word(binary.len()));
    bytes.extend(b"BIN\0");
    bytes.extend(binary);
    bytes
}

// ---------------------------------------------------------------- the tree

#[test]
fn a_moved_or_mirrored_part_is_where_it_should_be() {
    let mut document = triangle();
    // A quarter turn around Y: +X goes to -Z.
    let half = std::f32::consts::FRAC_1_SQRT_2;
    document["nodes"] = json!([
        { "name": "base", "translation": [10, 0, 0], "rotation": [0, half, 0, half],
          "children": [1, 2] },
        { "name": "moved", "mesh": 0, "translation": [0, 5, 0], "scale": [2, 1, 1] },
        // The same as a scale of -1 along X, then a move of 3 along X. By columns.
        { "name": "mirrored", "mesh": 0,
          "matrix": [-1, 0, 0, 0,  0, 1, 0, 0,  0, 0, 1, 0,  3, 0, 0, 1] },
    ]);
    let model = read(&document).unwrap().model;
    let near = |a: Vec3, b: [f32; 3]| assert!(a.abs_diff_eq(b.into(), 1e-5), "{a} is not {b:?}");

    let moved = model.part_at("base/moved").unwrap();
    near(model.parts[moved].pivot(), [10.0, 5.0, 0.0]);
    let bounds = model.part_bounds(moved).unwrap();
    near(bounds.min, [10.0, 5.0, -2.0]);
    near(bounds.max, [10.0, 7.0, 0.0]);
    assert!(!model.parts[moved].is_mirrored());

    let mirrored = model.part_at("base/mirrored").unwrap();
    near(model.parts[mirrored].pivot(), [10.0, 0.0, -3.0]);
    let bounds = model.part_bounds(mirrored).unwrap();
    near(bounds.min, [10.0, 0.0, -3.0]);
    near(bounds.max, [10.0, 2.0, -2.0]);
    assert!(model.parts[mirrored].is_mirrored());

    let bounds = model.bounds().unwrap();
    near(bounds.size(), [0.0, 7.0, 3.0]);
    assert_eq!(model.meshes.len(), 1);
    assert_eq!(model.triangle_count(), 2);
}

#[test]
fn a_part_is_found_again_after_a_new_export() {
    let mut document = triangle();
    document["nodes"] = json!([
        { "name": "a/b", "children": [1, 2, 3, 4, 5] },
        { "name": "leg", "mesh": 0 },
        { "name": "leg", "mesh": 0 },
        { "mesh": 0 },
        { "mesh": 0 },
        { "name": "leg#2", "mesh": 0 },
    ]);
    let model = read(&document).unwrap().model;
    let paths: Vec<_> = (0..6).map(|part| model.part_path(part)).collect();
    let names = ["leg", "leg#2", "#1", "#2", "leg~22"].map(|name| format!("a~1b/{name}"));
    assert_eq!(paths[0], "a~1b");
    assert_eq!(paths[1..], names);
    for (index, path) in paths.iter().enumerate() {
        assert_eq!(model.part_at(path), Some(index), "{path}");
    }
    assert_eq!(model.part_at("leg"), None);
    assert_eq!(model.part_at(""), None);

    // The same objects in another order, with one more and a light.
    document["nodes"] = json!([
        { "name": "leg#2", "mesh": 0 },
        { "name": "light" },
        { "name": "new", "mesh": 0 },
        { "name": "leg", "mesh": 0, "translation": [1, 0, 0] },
        { "name": "leg", "mesh": 0, "translation": [2, 0, 0] },
        { "name": "a/b", "children": [0, 1, 2, 3, 4] },
    ]);
    let again = read(&document).unwrap().model;
    let pivot = |path: &str| again.parts[again.part_at(path).unwrap()].pivot().x;
    assert_eq!(
        [pivot(&paths[1]), pivot(&paths[2]), pivot(&paths[5])],
        [1.0, 2.0, 0.0]
    );
    assert_eq!(again.part_at(&paths[3]), None);
}

#[test]
fn a_material_is_found_again_after_a_new_export() {
    let mut document = triangle();
    document["materials"] = json!([{ "name": "wood" }, {}, { "name": "wood" }]);
    let model = read(&document).unwrap().model;
    let keys: Vec<_> = (0..3)
        .map(|material| model.material_key(material))
        .collect();
    assert_eq!(keys, ["wood", "#1", "wood#2"]);
    for (index, key) in keys.iter().enumerate() {
        assert_eq!(model.material_at(key), Some(index));
    }
}

#[test]
fn what_shows_nothing_is_not_a_part() {
    let mut document = triangle();
    document["nodes"] = json!([
        { "name": "root", "children": [1, 2] },
        { "name": "bone", "children": [3] },
        { "name": "thing", "mesh": 0 },
        { "name": "end of the bone" },
    ]);
    let model = read(&document).unwrap().model;
    let names: Vec<_> = model.parts.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(names, ["root", "thing"]);
    assert_eq!(model.parts[1].parent, Some(0));
}

#[test]
fn only_the_shown_scene_is_read() {
    let mut document = triangle();
    document["nodes"] = json!([{ "name": "a", "mesh": 0 }, { "name": "b", "mesh": 0 }]);
    document["scenes"] = json!([{ "nodes": [0] }, { "nodes": [1] }]);
    document["scene"] = json!(1);
    let reading = read(&document).unwrap();
    assert_eq!(reading.model.parts.len(), 1);
    assert_eq!(reading.model.parts[0].name, "b");
    assert_eq!(kinds(&reading), [FindingKind::NotRead]);
}

#[test]
fn a_tree_that_contains_itself_is_an_error() {
    let mut document = triangle();
    document["nodes"] = json!([{ "children": [1] }, { "mesh": 0, "children": [0] }]);
    assert_error(&document, ReadErrorKind::Damaged, "nodes");
    document["scenes"] = json!([{ "nodes": [0] }]);
    assert_error(&document, ReadErrorKind::Damaged, "nodes[0]");
}

// ---------------------------------------------------------------- the folder

#[test]
fn a_texture_outside_the_folder_is_refused() {
    let bench = Bench::new();
    bench.assert_refused("../../secret.png");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(bench.secret(), bench.path("models/link.png")).unwrap();
        bench.assert_refused("link.png");
    }
    bench.assert_refused("https://example.com/secret.png");
}

#[test]
fn a_texture_is_refused_by_a_path_that_climbs() {
    let bench = Bench::new();
    bench.assert_refused("./textures/../../../secret.png");
    bench.assert_refused("..\\..\\secret.png");
    bench.assert_refused("../../not_there.png");
    // More steps than the disk has.
    bench.assert_refused(&"../".repeat(100));
}

#[test]
fn a_texture_is_refused_by_a_percent_encoded_path() {
    let bench = Bench::new();
    bench.assert_refused("%2e%2e/%2E%2E/secret.png");
    bench.assert_refused("..%2f..%2Fsecret.png");
    bench.assert_refused("..%5C..%5csecret.png");
}

#[test]
fn a_texture_is_refused_by_an_absolute_path() {
    let bench = Bench::new();
    let secret = bench.secret();
    bench.assert_refused(secret.to_str().unwrap());
    bench.assert_refused(&secret.to_str().unwrap().replace('/', "%2F"));
    bench.assert_refused("C:\\pictures\\wood.png");
    bench.assert_refused("C:/pictures/wood.png");
}

#[cfg(unix)]
#[test]
fn a_texture_is_refused_by_a_linked_folder() {
    let bench = Bench::new();
    std::os::unix::fs::symlink(bench.around.path(), bench.path("models/textures")).unwrap();
    bench.assert_refused("textures/secret.png");
}

#[cfg(unix)]
#[test]
fn a_texture_is_refused_by_a_chain_of_links() {
    let bench = Bench::new();
    std::os::unix::fs::symlink("../../secret.png", bench.path("models/second.png")).unwrap();
    std::os::unix::fs::symlink("second.png", bench.path("models/first.png")).unwrap();
    bench.assert_refused("first.png");
}

#[test]
fn a_texture_is_refused_by_an_address() {
    let bench = Bench::new();
    let secret = bench.secret();
    bench.assert_refused("http://example.com/wood.png");
    bench.assert_refused("FTP://example.com/wood.png");
    bench.assert_refused(&format!("file://{}", secret.display()));
    bench.assert_refused("//example.com/wood.png");
    bench.assert_refused("\\\\example\\wood.png");
}

#[test]
fn geometry_outside_the_folder_is_an_error() {
    let bench = Bench::new();
    let mut document = triangle();
    document["buffers"][0]["uri"] = json!("../../secret.png");
    let error = bench.read(&document).unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::Outside);
    assert_eq!(error.place, "buffers[0]");
}

#[cfg(unix)]
#[test]
fn a_model_that_is_a_link_out_of_the_folder_is_not_opened() {
    let bench = Bench::new();
    let outside = bench.around.path().join("outside.gltf");
    fs::write(&outside, triangle().to_string()).unwrap();
    let link = bench.path("inside.gltf");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    let error = read_model(&bench.folder, &link, &Limits::default()).unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::Outside);
}

#[test]
fn a_texture_of_the_folder_is_found() {
    let bench = Bench::new();
    let beside = bench.write("models/textures/dark wood.png", "wood");
    let above = bench.write("shared/metal.png", "metal");
    for (uri, path) in [
        ("textures/dark%20wood.png", &beside),
        ("textures/dark wood.png", &beside),
        ("textures\\dark wood.png", &beside),
        ("../shared/metal.png", &above),
    ] {
        let reading = bench.read_texture(uri);
        assert_eq!(reading.findings, [], "{uri}");
        let source = &reading.model.textures[0].source;
        assert_eq!(*source, TextureSource::File(path.clone()), "{uri}");
        assert_eq!(
            bench.folder.read(path, 100).unwrap(),
            fs::read(path).unwrap()
        );
    }
}

#[test]
fn a_missing_texture_is_reported_and_the_model_is_shown() {
    let bench = Bench::new();
    // A folder is not a picture either.
    for uri in ["wood.png", "../models", ""] {
        let reading = bench.read_texture(uri);
        assert_eq!(kinds(&reading), [FindingKind::NotFound], "{uri}");
        let source = &reading.model.textures[0].source;
        assert_eq!(*source, TextureSource::Missing(uri.to_owned()));
        assert_eq!(reading.model.triangle_count(), 1);
    }
}

#[test]
fn a_texture_inside_the_model_is_kept_as_it_is() {
    let bench = Bench::new();
    for uri in [
        "data:image/png;base64,d29vZA==",
        "data:image/png;base64,d29vZA",
        "data:,wood",
    ] {
        let reading = bench.read_texture(uri);
        let source = &reading.model.textures[0].source;
        let wanted = TextureSource::Embedded(b"wood".to_vec().into());
        assert_eq!(*source, wanted, "{uri}");
    }
    let reading = bench.read_texture("data:image/png;base64,???");
    assert_eq!(kinds(&reading), [FindingKind::Damaged]);
}

// ---------------------------------------------------------------- what is not read

#[test]
fn a_feature_that_is_not_read_is_reported() {
    let mut document = triangle();
    let shown = document["meshes"][0]["primitives"][0].clone();
    let compressed = json!({
        "attributes": { "POSITION": 3 },
        "extensions": { "KHR_draco_mesh_compression": { "bufferView": 0, "attributes": {} } },
    });
    let accessors = document["accessors"].as_array_mut().unwrap();
    accessors.push(json!({ "componentType": 5126, "count": 3, "type": "VEC3" }));
    document["meshes"][0]["primitives"] = json!([shown, compressed, compressed]);
    document["animations"] = json!([{ "channels": [], "samplers": [] }]);
    document["extensionsUsed"] = json!(["KHR_draco_mesh_compression", "KHR_lights_punctual"]);
    document["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]);

    let reading = read(&document).unwrap();
    assert_eq!(reading.model.triangle_count(), 1);
    let said: Vec<_> = reading
        .findings
        .iter()
        .map(|f| (f.kind, f.place.as_str(), f.count))
        .collect();
    let expected = [
        (FindingKind::NotRead, "extensionsUsed[1]", 1),
        (FindingKind::NotRead, "meshes[0].primitives[1]", 2),
        (FindingKind::NotRead, "animations", 1),
    ];
    assert_eq!(said, expected);
}

#[test]
fn what_is_said_of_a_part_or_of_a_material_names_it() {
    let mut document = triangle();
    let shown = document["meshes"][0]["primitives"][0].clone();
    let mut lost = shown.clone();
    let accessors = document["accessors"].as_array_mut().unwrap();
    lost["attributes"] = json!({ "POSITION": accessors.len() });
    accessors.push(json!({ "componentType": 5126, "count": 3, "type": "VEC3" }));
    lost["extensions"] =
        json!({ "KHR_draco_mesh_compression": { "bufferView": 0, "attributes": {} } });
    document["meshes"] = json!([{ "primitives": [shown, lost] }]);
    document["nodes"] = json!([
        { "name": "seat", "children": [1, 2] },
        { "name": "leg", "mesh": 0 },
        { "name": "leg", "mesh": 0 },
    ]);
    document["scenes"] = json!([{ "nodes": [0] }]);
    let wrong = |name: &str| json!({ "name": name, "alphaMode": "NONE" });
    document["materials"] = json!([wrong("wood"), { "name": "wood", "alphaMode": "GLASS" }]);
    document["images"] = json!([{}]);
    document["textures"] = json!([{ "source": 0 }]);
    let reading = read(&document).unwrap();
    let said = |place: &str| {
        let mut findings = reading.findings.iter();
        let finding = findings.find(|it| it.place.starts_with(place));
        let finding = finding.unwrap_or_else(|| panic!("{place}: {:?}", reading.findings));
        (finding.object.as_deref(), finding.material.as_deref())
    };
    // The first of the two parts that show it.
    assert_eq!(said("meshes[0]"), (Some("seat/leg"), None));
    assert_eq!(said("materials[0]"), (None, Some("wood")));
    assert_eq!(said("materials[1]"), (None, Some("wood#2")));
    assert_eq!(said("images[0]"), (None, None));
}

#[test]
fn geometry_compressed_with_meshopt_is_reported() {
    let mut document = triangle();
    let compressed = json!({ "EXT_meshopt_compression": { "buffer": 0 } });
    let buffers = document["buffers"].as_array_mut().unwrap();
    buffers.push(json!({
        "byteLength": 36,
        "extensions": { "EXT_meshopt_compression": { "fallback": true } },
    }));
    document["bufferViews"][0] = json!({ "buffer": 1, "byteLength": 36, "extensions": compressed });
    document["extensionsRequired"] = json!(["EXT_meshopt_compression"]);
    let reading = read(&document).unwrap();
    assert_eq!(kinds(&reading), [FindingKind::NotRead]);
    assert_eq!(reading.model.triangle_count(), 0);
    assert_eq!(reading.model.parts.len(), 1);

    // With the plain data beside it, there is nothing to report.
    let mut document = triangle();
    document["bufferViews"][0]["extensions"] = compressed;
    let reading = read(&document).unwrap();
    assert_eq!(reading.findings, []);
    assert_eq!(reading.model.triangle_count(), 1);
}

#[test]
fn skeletons_shapes_colours_and_lines_are_reported() {
    let mut document = triangle();
    let primitive = &mut document["meshes"][0]["primitives"][0];
    primitive["targets"] = json!([{ "POSITION": 0 }]);
    primitive["attributes"]["COLOR_1"] = json!(0);
    let mut line = primitive.clone();
    line["mode"] = json!(1);
    document["meshes"][0]["primitives"]
        .as_array_mut()
        .unwrap()
        .push(line);
    document["nodes"][0]["skin"] = json!(0);
    let reading = read(&document).unwrap();
    assert_eq!(kinds(&reading), [FindingKind::NotRead; 4]);
    assert_eq!(reading.model.triangle_count(), 1);
}

#[test]
fn a_model_that_needs_an_unknown_extension_is_an_error() {
    let mut document = triangle();
    document["extensionsRequired"] = json!(["ACME_secret_shapes"]);
    assert_error(&document, ReadErrorKind::NotRead, "extensionsRequired[0]");
}

#[test]
fn a_model_that_needs_lights_is_shown_without_them() {
    let lights = "KHR_lights_punctual";
    let mut document = triangle();
    document["extensions"] = json!({ lights: { "lights": [{ "type": "point" }] } });
    document["nodes"] = json!([
        { "name": "stool", "mesh": 0 },
        { "name": "lamp", "extensions": { lights: { "light": 0 } } },
    ]);
    document["extensionsRequired"] = json!([lights]);
    // A file has to name it in both lists, and may not.
    for (used, place) in [
        (json!([lights]), "extensionsUsed[0]"),
        (json!([]), "extensionsRequired[0]"),
    ] {
        document["extensionsUsed"] = used;
        let reading = read(&document).unwrap();
        assert_eq!(paths(&reading.model), ["stool"]);
        assert_eq!(reading.model.triangle_count(), 1);
        let [said] = reading.findings.as_slice() else {
            panic!("{:?}", reading.findings);
        };
        let expected = (FindingKind::NotRead, place, 1);
        assert_eq!((said.kind, said.place.as_str(), said.count), expected);
        assert_eq!(said.what, "\"KHR_lights_punctual\" is not read");
    }
    document["extensionsRequired"] = json!([lights, "ACME_secret_shapes"]);
    assert_error(&document, ReadErrorKind::NotRead, "extensionsRequired[1]");
}

#[test]
fn a_node_that_is_not_visible_is_left_out() {
    let mut document = triangle();
    let mesh = document["meshes"][0].clone();
    document["meshes"] = json!([mesh, mesh]);
    document["nodes"] = json!([
        { "name": "stool", "children": [1, 2, 4] },
        { "name": "seat", "mesh": 0, "extensions": visible(json!(true)) },
        { "name": "post", "mesh": 1, "skin": 0, "children": [3],
          "extensions": visible(json!(false)) },
        // What is under a hidden one is hidden, whatever it says.
        { "name": "foot", "mesh": 1, "extensions": visible(json!(true)) },
        { "name": "back", "mesh": 0, "extensions": { "KHR_node_visibility": {} } },
    ]);
    document["extensionsUsed"] = json!(["KHR_node_visibility"]);
    for required in [json!([]), json!(["KHR_node_visibility"])] {
        document["extensionsRequired"] = required;
        let reading = read(&document).unwrap();
        assert_eq!(paths(&reading.model), ["stool", "stool/seat", "stool/back"]);
        assert_eq!(reading.model.meshes.len(), 1);
        assert_eq!(reading.model.triangle_count(), 2);
        let [said] = reading.findings.as_slice() else {
            panic!("{:?}", reading.findings);
        };
        let expected = (FindingKind::NotRead, "nodes[2]", 2);
        assert_eq!((said.kind, said.place.as_str(), said.count), expected);
        assert!(said.what.contains("not visible"), "{}", said.what);
    }
}

#[test]
fn a_hidden_node_does_not_change_the_paths_of_the_others() {
    let mut document = triangle();
    let nodes = |shown: bool| {
        json!([
            { "name": "box", "children": [1, 2, 3, 5] },
            { "name": "post", "mesh": 0, "extensions": visible(json!(shown)) },
            { "name": "post", "mesh": 0 },
            // It holds nothing else: it goes away with what is hidden.
            { "name": "lid", "children": [4] },
            { "name": "handle", "mesh": 0, "extensions": visible(json!(shown)) },
            { "name": "lid", "mesh": 0 },
        ])
    };
    document["nodes"] = nodes(true);
    let whole = [
        "box",
        "box/post",
        "box/post#2",
        "box/lid",
        "box/lid/handle",
        "box/lid#2",
    ];
    assert_eq!(paths(&read(&document).unwrap().model), whole);
    document["nodes"] = nodes(false);
    let model = read(&document).unwrap().model;
    assert_eq!(paths(&model), ["box", "box/post#2", "box/lid#2"]);
    assert_eq!(model.part_at("box/post"), None);
    assert_eq!(model.part_at("box/post#2"), Some(1));
}

#[test]
fn a_visibility_that_is_not_true_or_false_is_reported() {
    for extensions in [
        visible(json!("no")),
        visible(json!(0)),
        visible(Value::Null),
        json!({ "KHR_node_visibility": false }),
    ] {
        let mut document = triangle();
        document["nodes"][0]["extensions"] = extensions;
        let reading = read(&document).unwrap();
        assert_eq!(kinds(&reading), [FindingKind::Damaged]);
        assert_eq!(reading.findings[0].place, "nodes[0]");
        assert_eq!(reading.model.triangle_count(), 1);
    }
}

#[test]
fn a_model_whose_nodes_are_all_hidden_shows_nothing() {
    let bench = Bench::new();
    let mut document = triangle();
    document["nodes"][0]["extensions"] = visible(json!(false));
    // It has a mesh: it is not a file that only moves.
    document["animations"] = json!([{ "channels": [], "samplers": [] }]);
    let reading = bench.read(&document).unwrap();
    assert_eq!(reading.model.parts, []);
    let path = bench.path("models/model.gltf");
    let facts = Facts::of(&path, &reading, &bench.folder).unwrap();
    let said: Vec<_> = facts.findings.iter().map(|f| f.kind).collect();
    let expected = [
        FindingKind::NotRead,
        FindingKind::NotRead,
        FindingKind::NothingShown,
    ];
    assert_eq!(said, expected);
}

#[test]
fn a_model_that_needs_what_is_not_read_is_still_refused() {
    let mut document = triangle();
    for name in ["ACME_secret_shapes", "EXT_mesh_gpu_instancing"] {
        document["extensionsUsed"] = json!([name, "KHR_lights_punctual"]);
        document["extensionsRequired"] = json!([name, "KHR_lights_punctual"]);
        assert_error(&document, ReadErrorKind::NotRead, "extensionsRequired[0]");
        let said = read(&document).unwrap_err().what;
        assert!(said.contains(name), "{said}");
    }
}

#[test]
fn another_version_of_gltf_is_an_error() {
    let mut document = triangle();
    document["asset"] = json!({ "version": "1.0" });
    assert_error(&document, ReadErrorKind::NotRead, "asset");
}

// ---------------------------------------------------------------- materials

#[test]
fn a_material_says_which_channel_of_which_picture_holds_what() {
    let mut document = triangle();
    document["images"] = json!([{ "uri": "data:,a" }, { "uri": "data:,b" }, { "uri": "data:,c" }]);
    document["samplers"] = json!([{ "wrapS": 33071, "wrapT": 33648 }]);
    document["textures"] = json!([{ "source": 2, "sampler": 0 }, { "source": 1 }, { "source": 0 }]);
    document["materials"] = json!([{
        "pbrMetallicRoughness": {
            "baseColorFactor": [0.1, 0.2, 0.3, 0.4],
            "baseColorTexture": { "index": 0, "texCoord": 1 },
            "metallicFactor": 0.5,
            "roughnessFactor": 7,
            "metallicRoughnessTexture": { "index": 1 },
        },
        "normalTexture": { "index": 2, "scale": 0.5 },
        "occlusionTexture": { "index": 1, "strength": 0.25 },
        "emissiveFactor": [1, 0.5, 0],
        "alphaMode": "BLEND",
        "doubleSided": true,
        "extensions": {
            "KHR_materials_emissive_strength": { "emissiveStrength": 4 },
            "KHR_materials_transmission": { "transmissionFactor": 0.9 },
        },
    }]);
    let model = read(&document).unwrap().model;
    let material = &model.materials[0];
    let map = |texture, channel| {
        Some(Map {
            texture,
            channel,
            uv_set: 0,
            uv_transform: Default::default(),
            wrap: [Wrap::Repeat; 2],
        })
    };
    let color = |channel| {
        map(2, channel).map(|map| Map {
            uv_set: 1,
            wrap: [Wrap::Clamp, Wrap::Mirror],
            ..map
        })
    };
    assert_eq!(material.base_color, Vec3::new(0.1, 0.2, 0.3));
    assert_eq!(material.base_color_map, color(Channel::Rgb));
    assert_eq!(material.opacity, 0.4);
    assert_eq!(material.opacity_map, color(Channel::Alpha));
    assert_eq!(material.transparency, Transparency::Blend);
    assert_eq!(material.metallic, 0.5);
    assert_eq!(material.metallic_map, map(1, Channel::Blue));
    assert_eq!(material.roughness, 1.0);
    assert_eq!(material.roughness_map, map(1, Channel::Green));
    assert_eq!(material.normal_map, map(0, Channel::Rgb));
    assert_eq!(material.normal_scale, 0.5);
    assert_eq!(material.occlusion_map, map(1, Channel::Red));
    assert_eq!(material.occlusion_strength, 0.25);
    assert_eq!(material.emissive, Vec3::new(4.0, 2.0, 0.0));
    assert_eq!(material.transmission, 0.9);
    assert!(material.double_sided);
}

#[test]
fn an_opaque_material_ignores_its_alpha() {
    let mut document = triangle();
    document["materials"] = json!([
        { "pbrMetallicRoughness": { "baseColorFactor": [1, 1, 1, 0] } },
        { "pbrMetallicRoughness": { "baseColorFactor": [1, 1, 1, 0.7] }, "alphaMode": "MASK" },
    ]);
    let materials = read(&document).unwrap().model.materials;
    assert_eq!(materials[0].opacity, 1.0);
    assert_eq!(materials[1].opacity, 0.7);
    assert_eq!(materials[1].transparency, Transparency::Cutout(0.5));
}

#[test]
fn a_moved_and_turned_picture_shows_the_right_corner() {
    let mut document = triangle();
    document["images"] = json!([{ "uri": "data:,a" }]);
    document["textures"] = json!([{ "source": 0 }]);
    // The example of the extension: the lower left quarter, turned clockwise.
    let transform = json!({
        "offset": [0, 1], "rotation": std::f32::consts::FRAC_PI_2, "scale": [0.5, 0.5],
    });
    document["materials"] = json!([{
        "emissiveTexture": { "index": 0, "extensions": { "KHR_texture_transform": transform } },
    }]);
    let model = read(&document).unwrap().model;
    let map = model.materials[0].emissive_map.as_ref().unwrap();
    for (from, to) in [
        ([0.0, 0.0], [0.0, 1.0]),
        ([1.0, 0.0], [0.0, 0.5]),
        ([0.0, 1.0], [0.5, 1.0]),
    ] {
        let found = map.uv_transform.transform_point2(Vec2::from(from));
        assert!(
            found.abs_diff_eq(to.into(), 1e-6),
            "{from:?} goes to {found}"
        );
    }
}

// ---------------------------------------------------------------- geometry

#[test]
fn missing_normals_are_computed_and_reported() {
    // Two triangles that share an edge, at a right angle.
    let mut builder = Builder::new();
    let positions = builder.floats(&[
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ]);
    let uvs = builder.floats(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.5, 0.5]]);
    let indices = builder.indices(&[0, 1, 2, 0, 3, 1]);
    let document = builder.document(json!([{
        "attributes": { "POSITION": positions, "TEXCOORD_0": uvs },
        "indices": indices,
    }]));
    let reading = read(&document).unwrap();
    assert_eq!(kinds(&reading), [FindingKind::NoNormals]);
    let surface = &reading.model.meshes[0].surfaces[0];
    let (z, y) = (Vec3::Z, Vec3::Y);
    assert_eq!(surface.normals, [z, z, z, y, y, y]);
    assert_eq!(surface.triangles, [[0_u32, 1, 2], [3, 4, 5]]);
    assert_eq!(surface.positions[4], Vec3::Z);
    assert_eq!(surface.uv_sets[0][4], Vec2::splat(0.5));
    assert!(surface.tangents.is_empty());
}

#[test]
fn wrong_normals_and_coordinates_are_replaced_and_reported() {
    let mut builder = Builder::new();
    let positions = builder.floats(&CORNERS);
    let normals = builder.floats(&[[0.0, 0.0, 9.0], [0.0; 3], [f32::NAN, 0.0, 0.0]]);
    let uvs = builder.floats(&[[0.0, 0.0], [f32::INFINITY, 0.0], [0.0, 1.0]]);
    let tangents = builder.floats(&[[2.0, 0.0, 0.0, -1.0]; 3]);
    let document = builder.document(json!([{
        "attributes": {
            "POSITION": positions, "NORMAL": normals, "TEXCOORD_0": uvs, "TANGENT": tangents,
        },
    }]));
    let reading = read(&document).unwrap();
    assert_eq!(kinds(&reading), [FindingKind::Damaged; 2]);
    let surface = &reading.model.meshes[0].surfaces[0];
    assert_eq!(surface.normals, [Vec3::Z, Vec3::Y, Vec3::Y]);
    assert_eq!(surface.uv_sets[0][1], Vec2::ZERO);
    assert_eq!(surface.tangents[0].to_array(), [1.0, 0.0, 0.0, -1.0]);
}

#[test]
fn wrong_colours_of_corners_are_replaced_or_refused() {
    let with = |colours: &[[f32; 3]], has_normals: bool| {
        let mut builder = Builder::new();
        let positions = builder.floats(&CORNERS);
        let normals = builder.floats(&[[0.0, 0.0, 1.0]; 3]);
        let colours = builder.floats(colours);
        let indices = builder.indices(&[2, 0, 1]);
        let mut attributes = json!({ "POSITION": positions, "COLOR_0": colours });
        if has_normals {
            attributes["NORMAL"] = json!(normals);
        }
        builder.document(json!([{ "attributes": attributes, "indices": indices }]))
    };
    let colours = [[0.5, -1.0, 2.0], [f32::NAN, 0.0, 0.0], [0.0, 0.0, 1.0]];
    let mended = [
        Vec4::new(0.5, 0.0, 1.0, 1.0),
        Vec4::ONE,
        Vec4::new(0.0, 0.0, 1.0, 1.0),
    ];
    let reading = read(&with(&colours, true)).unwrap();
    assert_eq!(kinds(&reading), [FindingKind::Damaged; 2]);
    assert_eq!(reading.model.meshes[0].surfaces[0].colours, mended);

    // Each corner has its own vertex, and takes its colour there.
    let flat = read(&with(&colours, false)).unwrap().model;
    let [a, b, c] = mended;
    assert_eq!(flat.meshes[0].surfaces[0].colours, [c, a, b]);

    let place = "meshes[0].primitives[0].attributes.COLOR_0";
    for count in [2, 4] {
        let document = with(&vec![[1.0; 3]; count], true);
        assert_error(&document, ReadErrorKind::Damaged, place);
    }
}

#[test]
fn strips_and_fans_become_triangles_that_face_the_same_way() {
    for (mode, expected) in [
        (5, [[0_u32, 1, 2], [1, 3, 2], [2, 3, 4]]),
        (6, [[1, 2, 0], [2, 3, 0], [3, 4, 0]]),
    ] {
        let mut builder = Builder::new();
        let positions = builder.floats(&[[0.0; 3]; 5]);
        let normals = builder.floats(&[[0.0, 1.0, 0.0]; 5]);
        let attributes = json!({ "POSITION": positions, "NORMAL": normals });
        let document = builder.document(json!([{ "attributes": attributes, "mode": mode }]));
        let model = read(&document).unwrap().model;
        assert_eq!(
            model.meshes[0].surfaces[0].triangles, expected,
            "mode {mode}"
        );
    }
}

#[test]
fn numbers_are_read_however_they_are_stored() {
    let mut builder = Builder::new();
    // Positions in bytes, one every 4 bytes, the third one replaced by a sparse value.
    let positions = builder.view(&[0, 0, 0, 99, 1, 0, 0, 99, 7, 7, 7]);
    builder.views[positions]["byteStride"] = json!(4);
    let at = builder.view(&[2]);
    let value = builder.view(&[0, 2, 0]);
    let positions = builder.accessor(json!({
        "bufferView": positions, "componentType": 5121, "count": 3, "type": "VEC3",
        "sparse": {
            "count": 1,
            "indices": { "bufferView": at, "componentType": 5121 },
            "values": { "bufferView": value },
        },
    }));
    let normals = builder.view(&[0, 0, 127, 0, 0, 127, 0, 0, 0x81]);
    let normals = builder.accessor(json!({
        "bufferView": normals, "componentType": 5120, "normalized": true, "count": 3,
        "type": "VEC3",
    }));
    let uvs = builder.view(&[0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0]);
    let uvs = builder.accessor(json!({
        "bufferView": uvs, "componentType": 5123, "normalized": true, "count": 3, "type": "VEC2",
    }));
    let document = builder.document(json!([{
        "attributes": { "POSITION": positions, "NORMAL": normals, "TEXCOORD_0": uvs },
    }]));
    let reading = read(&document).unwrap();
    assert_eq!(reading.findings, []);
    let surface = &reading.model.meshes[0].surfaces[0];
    assert_eq!(surface.positions, CORNERS.map(Vec3::from));
    assert_eq!(surface.normals, [Vec3::Z, Vec3::Z, -Vec3::Z]);
    assert_eq!(surface.uv_sets[0], [Vec2::Y, Vec2::X, Vec2::ZERO]);
}

#[test]
fn vertices_that_are_not_drawn_do_not_count_in_the_size() {
    let mut builder = Builder::new();
    let [a, b, c] = CORNERS;
    let positions = builder.floats(&[a, b, c, [100.0; 3]]);
    let normals = builder.floats(&[[0.0, 0.0, 1.0]; 4]);
    let indices = builder.indices(&[0, 1, 2]);
    let document = builder.document(json!([{
        "attributes": { "POSITION": positions, "NORMAL": normals }, "indices": indices,
    }]));
    let size = read(&document).unwrap().model.bounds().unwrap().size();
    assert_eq!(size, Vec3::new(1.0, 2.0, 0.0));
}

// ---------------------------------------------------------------- broken files

fn assert_error(document: &Value, kind: ReadErrorKind, place: &str) {
    let error = read(document).unwrap_err();
    assert_eq!((error.kind, error.place.as_str()), (kind, place), "{error}");
    let said = error.to_string();
    assert!(said.contains("model.gltf"), "{said}");
    assert!(said.contains(place), "{said}");
}

#[test]
fn a_glb_and_a_gltf_with_its_data_beside_it_are_the_same() {
    let bench = Bench::new();
    let mut document = triangle();
    let uri = document["buffers"][0]["uri"].take();
    let data = uri.as_str().unwrap().split_once(',').unwrap().1;
    let data = STANDARD.decode(data).unwrap();

    document["buffers"][0]["uri"] = json!("the%20data.bin");
    bench.write("models/the data.bin", &data);
    let beside = bench.read(&document).unwrap();

    let buffer = document["buffers"][0].as_object_mut().unwrap();
    buffer.remove("uri");
    let inside = glb(&document.to_string(), &data);
    let inside = bench.read_bytes("models/model.glb", &inside).unwrap();
    let positions = |reading: &Reading| reading.model.meshes[0].surfaces[0].positions.clone();
    assert_eq!(positions(&beside), CORNERS.map(Vec3::from));
    assert_eq!(positions(&inside), positions(&beside));
}

#[test]
fn a_cut_glb_is_an_error_wherever_it_is_cut() {
    let bench = Bench::new();
    let mut document = triangle();
    document["buffers"] = json!([{ "byteLength": 78 }]);
    let whole = glb(&document.to_string(), &[0; 78]);
    bench.read_bytes("models/whole.glb", &whole).unwrap();
    for length in 0..whole.len() {
        let error = bench.read_bytes("models/cut.glb", &whole[..length]);
        assert!(error.is_err(), "{length} bytes of {}", whole.len());
    }
}

#[test]
fn offsets_that_lie_are_errors() {
    let cases = [
        ("/accessors/0/byteOffset", json!(4), "accessors[0]"),
        ("/accessors/0/byteOffset", json!(usize::MAX), "accessors[0]"),
        ("/accessors/0/count", json!(4), "accessors[0]"),
        ("/accessors/0/type", json!("VEC2"), "accessors[0]"),
        ("/accessors/0/componentType", json!(1), "accessors[0]"),
        (
            "/accessors/0/bufferView",
            json!(9),
            "meshes[0].primitives[0].attributes.POSITION",
        ),
        (
            "/accessors/1/count",
            json!(2),
            "meshes[0].primitives[0].attributes.NORMAL",
        ),
        (
            "/accessors/2/count",
            json!(2),
            "meshes[0].primitives[0].indices",
        ),
        (
            "/bufferViews/0/byteLength",
            json!(usize::MAX),
            "bufferViews[0]",
        ),
        (
            "/bufferViews/0/byteOffset",
            json!(usize::MAX),
            "bufferViews[0]",
        ),
        ("/bufferViews/0/byteStride", json!(0), "bufferViews[0]"),
        (
            "/bufferViews/0/byteStride",
            json!(usize::MAX),
            "accessors[0]",
        ),
        ("/bufferViews/0/buffer", json!(9), "bufferViews[0]"),
        ("/buffers/0/byteLength", json!(79), "buffers[0]"),
        ("/nodes/0/mesh", json!(9), "nodes[0]"),
        ("/nodes/0/children", json!([9]), "nodes[9]"),
        ("/nodes/0/translation", json!([1e300, 0, 0]), "nodes[0]"),
        ("/nodes/0/rotation", json!([0, 0, 0, 0]), "nodes[0]"),
        ("/nodes/0/matrix", json!(vec![0; 16]), "nodes[0]"),
        (
            "/meshes/0/primitives/0/indices",
            json!(0),
            "meshes[0].primitives[0].indices",
        ),
        (
            "/meshes/0/primitives/0/material",
            json!(0),
            "meshes[0].primitives[0]",
        ),
        (
            "/meshes/0/primitives/0/mode",
            json!(9),
            "meshes[0].primitives[0]",
        ),
    ];
    for (pointer, value, place) in cases {
        let mut document = triangle();
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        document.pointer_mut(parent).unwrap()[key] = value;
        println!("{pointer}");
        assert_error(&document, ReadErrorKind::Damaged, place);
    }
}

#[test]
fn an_index_past_the_vertices_is_an_error() {
    let mut builder = Builder::new();
    let positions = builder.floats(&CORNERS);
    let indices = builder.indices(&[0, 1, 3]);
    let document = builder.document(json!([{
        "attributes": { "POSITION": positions }, "indices": indices,
    }]));
    assert_error(
        &document,
        ReadErrorKind::Damaged,
        "meshes[0].primitives[0].indices",
    );
}

#[test]
fn a_text_that_is_not_json_is_an_error_that_says_the_line() {
    let bench = Bench::new();
    let error = bench.read_bytes("models/model.gltf", b"{\n\"asset\": oops }");
    let error = error.unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::Damaged);
    assert!(error.what.contains("line 2"), "{error}");
}

#[test]
fn a_missing_file_is_an_error_that_names_it() {
    let bench = Bench::new();
    let path = bench.path("nothing.glb");
    let error = read_model(&bench.folder, &path, &Limits::default()).unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::Unreadable);
    assert!(error.to_string().contains("nothing.glb"));
}

#[test]
fn a_model_that_asks_for_too_much_is_refused_before_memory_is_taken() {
    let mut document = triangle();
    // Without a view, an accessor is a list of zeros of any length.
    let count = 1_u64 << 60;
    document["accessors"][0] = json!({ "componentType": 5126, "count": count, "type": "VEC3" });
    let place = "meshes[0].primitives[0].attributes.POSITION";
    assert_error(&document, ReadErrorKind::TooLarge, place);

    let many = format!(
        "{{\"asset\":{{\"version\":\"2.0\"}},\"nodes\":[{}{{}}]}}",
        "{},".repeat(1_000_000)
    );
    let error = Bench::new().read_bytes("many.gltf", many.as_bytes());
    assert_eq!(error.unwrap_err().kind, ReadErrorKind::TooLarge);
}

#[test]
fn each_limit_is_kept() {
    let bench = Bench::new();
    let mut document = triangle();
    // The same mesh twice: two triangles.
    document["nodes"] = json!([{ "mesh": 0 }, { "mesh": 0 }]);
    let path = bench.write("model.gltf", document.to_string());
    let size = fs::metadata(&path).unwrap().len();
    let enough = Limits {
        file: size,
        memory: 78 + 36 + 36 + 6 * 2 + 12,
        triangles: 2,
        ..Limits::default()
    };
    read_model(&bench.folder, &path, &enough).unwrap();
    let (file, memory, triangles) = (enough.file, enough.memory, enough.triangles);
    for limits in [
        Limits {
            file: file - 1,
            ..enough.clone()
        },
        Limits {
            memory: memory - 1,
            ..enough.clone()
        },
        Limits {
            triangles: triangles - 1,
            ..enough.clone()
        },
    ] {
        let error = read_model(&bench.folder, &path, &limits).unwrap_err();
        assert_eq!(error.kind, ReadErrorKind::TooLarge, "{limits:?}: {error}");
    }
}
