//! Broken and hostile files: whatever the bytes, an error that names the file, in a bounded time
//! and a bounded memory.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kassets_core::model::{TextureSource, Volume};
use kassets_core::{FindingKind, Folder, Limits, ReadError, ReadErrorKind, Reading, read_model};
use serde_json::{Value, json};
use tempfile::TempDir;

mod common;

// ---------------------------------------------------------------- small files

struct Bench {
    _around: TempDir,
    folder: Folder,
}

impl Bench {
    fn new() -> Self {
        let around = tempfile::tempdir().unwrap();
        let folder = Folder::open(around.path()).unwrap();
        Self {
            _around: around,
            folder,
        }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.root().join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn read_within(&self, name: &str, bytes: &[u8], limits: &Limits) -> Result<Reading, ReadError> {
        read_model(&self.folder, &self.write(name, bytes), limits)
    }

    fn read(&self, name: &str, bytes: &[u8]) -> Result<Reading, ReadError> {
        self.read_within(name, bytes, &Limits::default())
    }
}

fn read(name: &str, bytes: &[u8]) -> Result<Reading, ReadError> {
    let bench = Bench::new();
    common::keep_as_seed(Path::new(name), bytes);
    bench.read(name, bytes)
}

#[track_caller]
fn assert_refused(name: &str, bytes: &[u8], kind: ReadErrorKind, place: &str, what: &str) {
    let error = read(name, bytes).expect_err(name);
    assert_eq!((error.kind, error.place.as_str()), (kind, place), "{error}");
    let said = error.to_string();
    assert!(said.contains(name) && said.contains(what), "{said}");
}

/// The positions of a triangle.
fn triangle_bytes() -> Vec<u8> {
    let corners = [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0];
    corners.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A triangle whose data is in `data.bin`, or in the file when it is a GLB.
fn triangle(uri: Option<&str>) -> Value {
    let mut buffer = json!({ "byteLength": 36 });
    if let Some(uri) = uri {
        buffer["uri"] = json!(uri);
    }
    json!({
        "asset": { "version": "2.0" },
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
        "bufferViews": [{ "buffer": 0, "byteLength": 36 }],
        "buffers": [buffer],
    })
}

fn glb(document: &Value) -> Vec<u8> {
    glb_of_text(&document.to_string())
}

/// A GLB of this JSON, which can hold what `serde_json` does not write.
fn glb_of_text(document: &str) -> Vec<u8> {
    glb_with(document, &triangle_bytes())
}

/// A GLB of this JSON and these data.
fn glb_with(document: &str, binary: &[u8]) -> Vec<u8> {
    let mut json = document.as_bytes().to_vec();
    json.resize(json.len().next_multiple_of(4), b' ');
    let word = |value: usize| (value as u32).to_le_bytes();
    let length = 12 + 8 + json.len() + 8 + binary.len();
    [
        &b"glTF"[..],
        &word(2),
        &word(length),
        &word(json.len()),
        b"JSON",
        &json,
        &word(binary.len()),
        b"BIN\0",
        binary,
    ]
    .concat()
}

/// A triangle in a text FBX.
fn text_fbx() -> String {
    fbx_of("0,0,0,1,0,0,0,2,0", "0,1,-3", "", "\tC: \"OO\",2,0\n")
}

/// A mesh of these lists on an object, number 2, and the links between the objects.
fn fbx_of(points: &str, corners: &str, more: &str, links: &str) -> String {
    let array = |name: &str, list: &str| {
        let count = list.split(',').count();
        format!("\t\t{name}: *{count} {{\n\t\t\ta: {list}\n\t\t}}\n")
    };
    let (points, corners) = (
        array("Vertices", points),
        array("PolygonVertexIndex", corners),
    );
    format!(
        "; FBX 7.4.0 project file\n\
         FBXHeaderExtension:  {{\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 7400\n}}\n\
         Objects:  {{\n\
         \tGeometry: 1, \"Geometry::plate\", \"Mesh\" {{\n{points}{corners}{more}\t}}\n\
         \tModel: 2, \"Model::plate\", \"Mesh\" {{\n\t}}\n\
         \tModel: 3, \"Model::other\", \"Null\" {{\n\t}}\n\
         }}\n\
         Connections:  {{\n\tC: \"OO\",1,2\n{links}}}\n"
    )
}

/// A node of a binary FBX that starts at this place of the file.
fn node(at: usize, name: &str, values: &[Vec<u8>], children: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let own = 13 + name.len() + values.iter().map(Vec::len).sum::<usize>();
    let mut inside = Vec::new();
    for (child, value) in children {
        let start = at + own + inside.len();
        inside.extend(node(start, child, std::slice::from_ref(value), &[]));
    }
    if !children.is_empty() {
        inside.extend([0; 13]);
    }
    let word = |value: usize| (value as u32).to_le_bytes();
    let mut bytes = Vec::new();
    bytes.extend(word(at + own + inside.len()));
    bytes.extend(word(values.len()));
    bytes.extend(word(own - 13 - name.len()));
    bytes.push(name.len() as u8);
    bytes.extend(name.as_bytes());
    bytes.extend(values.concat());
    bytes.extend(inside);
    bytes
}

/// A binary FBX whose mesh says that it has this many numbers, compressed in a few bytes.
fn binary_fbx_of(count: u32) -> Vec<u8> {
    let text = |text: &[u8]| [b"S", &(text.len() as u32).to_le_bytes()[..], text].concat();
    let packed = b"\x78\x9c\x03\x00\x00\x00\x00\x01";
    let mut numbers = b"d".to_vec();
    numbers.extend(count.to_le_bytes());
    numbers.extend(1_u32.to_le_bytes());
    numbers.extend((packed.len() as u32).to_le_bytes());
    numbers.extend(packed);

    let mut bytes = b"Kaydara FBX Binary  \0\x1a\0".to_vec();
    bytes.extend(7_400_u32.to_le_bytes());
    let id = [&b"L"[..], &1_i64.to_le_bytes()].concat();
    let values = [id, text(b"plate\0\x01Geometry"), text(b"Mesh")];
    let start = bytes.len() + 13 + "Objects".len();
    let geometry = node(start, "Geometry", &values, &[("Vertices", numbers)]);
    let end = start + geometry.len() + 13;
    bytes.extend((end as u32).to_le_bytes());
    bytes.extend([0; 8]);
    bytes.push("Objects".len() as u8);
    bytes.extend(b"Objects");
    bytes.extend(geometry);
    bytes.extend([0; 13]);
    bytes.extend([0; 13]);
    bytes
}

fn file(path: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

// ---------------------------------------------------------------- cut files

/// Reads the file cut at every byte, or at some places spread over it. A cut is an error, unless
/// what is missing is nothing of the model.
fn cut(name: &str, whole: &[u8], most_cuts: usize) {
    let bench = Bench::new();
    let triangles = |reading: &Reading| reading.model.triangle_count();
    let shown = triangles(&read(name, whole).unwrap());
    assert!(shown > 0);
    let step = whole.len().div_ceil(most_cuts);
    for length in (0..whole.len()).step_by(step) {
        let bytes = &whole[..length];
        match bench.read(name, bytes) {
            Err(error) => {
                let kinds = [ReadErrorKind::Damaged, ReadErrorKind::NotRead];
                assert!(kinds.contains(&error.kind), "{length}: {error}");
                assert!(!error.what.is_empty(), "{length}");
                assert!(error.to_string().contains(name), "{length}: {error}");
            }
            Ok(reading) if triangles(&reading) == shown => {}
            // Between two blocks of a text, nothing says that there were others.
            Ok(reading) => {
                assert_eq!(triangles(&reading), 0, "{length}");
                let has_mesh = bytes.windows(9).any(|word| word == b"Geometry:");
                let is_said = reading
                    .findings
                    .iter()
                    .any(|finding| finding.kind == FindingKind::Damaged);
                assert!(bytes.starts_with(b"; FBX"), "{length}");
                assert!(is_said || !has_mesh, "{length}");
            }
        }
    }
}

#[test]
fn a_truncated_model_says_what_is_wrong() {
    cut("cut.glb", &glb(&triangle(None)), usize::MAX);
    let data = "data:;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAAEAAAAAA";
    let text = triangle(Some(data)).to_string();
    cut("cut.gltf", text.as_bytes(), usize::MAX);
    cut("cut.fbx", text_fbx().as_bytes(), usize::MAX);
}

#[test]
fn a_truncated_chair_says_what_is_wrong() {
    cut("cut.glb", &file("../../assets/demo/chair.glb"), 300);
    cut("cut.fbx", &file("../../assets/demo/chair.fbx"), 200);
    cut("cut.fbx", &file("tests/files/blender.fbx"), 300);
}

#[test]
fn a_model_whose_data_is_cut_says_where() {
    let bench = Bench::new();
    let text = triangle(Some("data.bin")).to_string();
    for length in 0..36 {
        bench.write("data.bin", &triangle_bytes()[..length]);
        let error = bench.read("cut.gltf", text.as_bytes()).unwrap_err();
        assert_eq!(error.kind, ReadErrorKind::Damaged);
        assert_eq!(error.place, "buffers[0]");
    }
}

// ---------------------------------------------------------------- too much of something

#[test]
fn a_model_that_asks_for_too_much_memory_is_refused() {
    let mut document = triangle(None);
    // Without a view, a list of zeros of any length.
    document["accessors"][0] =
        json!({ "componentType": 5126, "count": 1_u64 << 40, "type": "VEC3" });
    let place = "meshes[0].primitives[0].attributes.POSITION";
    let what = "more memory than allowed";
    let kind = ReadErrorKind::TooLarge;
    assert_refused("big.glb", &glb(&document), kind, place, what);
    document["buffers"] = json!([]);
    let text = document.to_string();
    assert_refused("big.gltf", text.as_bytes(), kind, place, what);
    // Three billion numbers in a file of a few hundred bytes.
    assert_refused("big.fbx", &binary_fbx_of(3_000_000_000), kind, "", what);
}

#[test]
fn a_tree_that_contains_itself_is_refused() {
    let mut document = triangle(None);
    document["nodes"] = json!([{ "children": [1] }, { "children": [0], "mesh": 0 }]);
    document["scenes"] = json!([{ "nodes": [0] }]);
    let (kind, what) = (ReadErrorKind::Damaged, "contains itself");
    assert_refused("loop.glb", &glb(&document), kind, "nodes[0]", what);
    document["buffers"] = json!([]);
    let text = document.to_string();
    // The mesh of the second node is read before the first one is met again.
    document["nodes"][1]["mesh"] = Value::Null;
    assert!(read("loop.gltf", text.as_bytes()).is_err());
    let text = document.to_string();
    assert_refused("loop.gltf", text.as_bytes(), kind, "nodes[0]", what);

    let links = "\tC: \"OO\",2,3\n\tC: \"OO\",3,2\n";
    let text = fbx_of("0,0,0,1,0,0,0,2,0", "0,1,-3", "", links);
    assert_refused("loop.fbx", text.as_bytes(), kind, "", what);
}

#[test]
fn a_tree_that_is_too_deep_is_refused() {
    let read_depth = |depth: usize| {
        let mut document = triangle(None);
        let nodes = (1..depth).map(|child| json!({ "children": [child] }));
        document["nodes"] = nodes.chain([json!({ "mesh": 0 })]).collect();
        read("deep.glb", &glb(&document))
    };
    assert_eq!(read_depth(1_000).unwrap().model.parts.len(), 1_000);
    let error = read_depth(1_001).unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::TooLarge);
    assert_eq!(error.place, "nodes[1000]");
}

#[test]
fn surfaces_that_show_nothing_are_not_kept() {
    // Kept, each of them would be counted again for each part.
    let mut document = triangle(None);
    let surface = json!({ "attributes": { "POSITION": 0 } });
    document["accessors"][0] = json!({ "componentType": 5126, "count": 0, "type": "VEC3" });
    document["meshes"] = json!([{ "primitives": vec![surface; 50_000] }]);
    document["nodes"] = json!(vec![json!({ "mesh": 0 }); 50_000]);
    let reading = read("empty.glb", &glb(&document)).unwrap();
    assert_eq!(reading.model.parts.len(), 50_000);
    assert!(reading.model.meshes[0].surfaces.is_empty());
    assert_eq!(reading.findings.len(), 1);
    assert_eq!(reading.findings[0].count, 50_000);
}

#[test]
fn more_sparse_values_than_items_are_refused() {
    let mut document = triangle(None);
    document["accessors"][0]["sparse"] = json!({
        "count": 4,
        "indices": { "bufferView": 0, "componentType": 5121 },
        "values": { "bufferView": 0 },
    });
    let (kind, what) = (ReadErrorKind::Damaged, "4 sparse values for 3");
    assert_refused("sparse.glb", &glb(&document), kind, "accessors[0]", what);
}

#[test]
fn an_error_does_not_hold_the_file() {
    let mut document = triangle(None);
    document["nodes"] = json!("x".repeat(100_000));
    let error = read("long.glb", &glb(&document)).unwrap_err();
    assert!(error.what.len() < 500);
    assert!(error.what.contains("line 1"), "{error}");
}

#[test]
fn a_file_that_takes_too_long_is_refused() {
    // For each edge, the library goes back over the whole polygon.
    let many = 200_000;
    let corners = "0,".repeat(many - 1) + "-1";
    let edges = vec![(many - 1).to_string(); many].join(",");
    let edges = format!("\t\tEdges: *{many} {{\n\t\t\ta: {edges}\n\t\t}}\n");
    let text = fbx_of("0,0,0", &corners, &edges, "\tC: \"OO\",2,0\n");
    let limits = Limits {
        time: Duration::from_millis(500),
        ..Limits::default()
    };
    let error = Bench::new().read_within("slow.fbx", text.as_bytes(), &limits);
    let error = error.unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::TooLarge);
    assert!(error.what.contains("0.5 seconds"), "{error}");
}

// ---------------------------------------------------------------- files met in real folders

const POINTER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n\
    oid sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n\
    size 1234567\n";

#[test]
fn a_file_that_git_lfs_did_not_download_is_said() {
    let (kind, what) = (ReadErrorKind::Unreadable, "git lfs pull");
    for name in ["pointer.fbx", "pointer.glb", "pointer.gltf"] {
        assert_refused(name, POINTER, kind, "", what);
    }

    let bench = Bench::new();
    bench.write("data.bin", POINTER);
    let text = triangle(Some("data.bin")).to_string();
    let error = bench.read("model.gltf", text.as_bytes()).unwrap_err();
    assert_eq!((error.kind, error.place.as_str()), (kind, "buffers[0]"));
    assert!(error.what.contains(what), "{error}");

    bench.write("paint.png", POINTER);
    let mut document = triangle(None);
    document["images"] = json!([{ "uri": "paint.png" }]);
    let reading = bench.read("model.glb", &glb(&document)).unwrap();
    let texture = &reading.model.textures[0];
    assert_eq!(texture.source, TextureSource::Missing("paint.png".into()));
    assert_eq!(texture.found, None);
    let said = reading.findings.iter().find(|f| f.what.contains(what));
    assert_eq!(said.unwrap().kind, FindingKind::NotFound);
}

/// Laid out as the exporter of Blender 2.61 does: the vertices are there again after the layers.
const BLENDER_2_61: &str = r#"; FBX 6.1.0 project file
; Created by Blender FBX Exporter
; ----------------------------------------------------

FBXHeaderExtension:  {
	FBXHeaderVersion: 1003
	FBXVersion: 6100
}
Creator: "Blender version 2.61 (sub 0)"

Objects:  {
	Model: "Model::Plate", "Mesh" {
		Version: 232
		Properties60:  {
			Property: "Visibility", "Visibility", "A+",1
			Property: "Lcl Translation", "Lcl Translation", "A+",0.0,0.0,0.0
		}
		Shading: Y
		Culling: "CullingOff"
		Vertices: 0.000000,0.000000,0.000000,1.000000,0.000000,0.000000
		,1.000000,2.000000,0.000000,0.000000,2.000000,0.000000
		PolygonVertexIndex: 0,1,2,-4
		Edges: 
		GeometryVersion: 124
		LayerElementNormal: 0 {
			Version: 101
			Name: ""
			MappingInformationType: "ByVertice"
			ReferenceInformationType: "Direct"
			Normals: 0.0,0.0,1.0,0.0,0.0,1.0
			 ,0.0,0.0,1.0,0.0,0.0,1.0
		}
		Layer: 0 {
			Version: 100
			LayerElement:  {
				Type: "LayerElementNormal"
				TypedIndex: 0
			}
		},0.000000,0.000000,0.000000,1.000000,0.000000,0.000000
		,1.000000,2.000000,0.000000,0.000000,2.000000,0.000000
	}
}

Connections:  {
	Connect: "OO", "Model::Plate", "Model::Scene"
}
"#;

#[test]
fn a_text_fbx_of_blender_2_61_is_read() {
    let reading = read("old.fbx", BLENDER_2_61.as_bytes()).unwrap();
    assert_eq!(reading.findings, []);
    assert_eq!(reading.model.part_path(0), "Plate");
    assert_eq!(reading.model.triangle_count(), 2);
    assert_eq!(reading.model.meshes[0].surfaces[0].positions.len(), 4);
}

#[test]
fn an_error_of_the_library_says_which_check_failed() {
    let text = BLENDER_2_61.replace("Created by Blender FBX Exporter", "");
    let error = read("other.fbx", text.as_bytes()).unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::Damaged);
    for word in ["ufbxi_ascii_parse_node", "ufbx.c line "] {
        assert!(error.what.contains(word), "{error}");
    }
}

// ---------------------------------------------------------------- volumes

/// A file of Kassets with a triangle, and a point that carries what is written as its volume.
fn with_volume(volume: Value) -> Value {
    let mut document = triangle(None);
    document["asset"]["generator"] = json!("Kassets");
    document["nodes"] = json!([
        { "name": "shelf", "children": [1, 2] },
        { "mesh": 0 },
        { "name": "slot", "extras": { "kassets_volume": volume } },
    ]);
    document
}

/// What is said of it, but that its triangle has no normals.
fn said(read: &Reading) -> Vec<(FindingKind, &str)> {
    let findings = read.findings.iter();
    let findings = findings.filter(|it| it.kind != FindingKind::NoNormals);
    findings.map(|it| (it.kind, it.place.as_str())).collect()
}

#[test]
fn a_hostile_volume_is_a_finding() {
    let right = read("right.glb", &glb(&with_volume(json!([0.4, 0.3, 0.2])))).unwrap();
    let slot = right.model.part_at("shelf/slot").expect("the point");
    let Some(Volume::Box(volume)) = right.model.parts[slot].volume else {
        panic!("its volume");
    };
    assert!(
        volume.distance(kassets_core::glam::Vec3::new(0.4, 0.3, 0.2)) < 1e-6,
        "{volume}"
    );
    assert_eq!(said(&right), []);

    let many: Vec<f64> = vec![1.0; 100_000];
    for wrong in [
        json!([-1.0, 1.0, 1.0]),
        json!([0.0, 1.0, 1.0]),
        json!([1.0, 2.0]),
        json!([1.0, 2.0, 3.0, 4.0]),
        json!([1e300, 1.0, 1.0]),
        json!([null, 1.0, 1.0]),
        json!(["1", 1.0, 1.0]),
        json!(many),
        json!("large"),
        json!({ "width": 1.0 }),
    ] {
        let found = read("wrong.glb", &glb(&with_volume(wrong.clone()))).unwrap();
        // The point stays, without a volume.
        let slot = found.model.part_at("shelf/slot").expect("the point");
        assert_eq!(found.model.parts[slot].volume, None, "{wrong}");
        let said = said(&found);
        assert_eq!(said, [(FindingKind::Damaged, "nodes[2]")], "{wrong}");
        let volume = found.findings.iter().any(|it| it.what.contains("volume"));
        assert!(volume, "{wrong}");
    }

    // What another tool keeps there is not one.
    let mut other = with_volume(Value::Null);
    other["nodes"][2]["extras"] = json!("a lamp");
    let found = read("other.glb", &glb(&other)).unwrap();
    assert_eq!(said(&found), []);
    // One on a mesh is not read: a volume is a point.
    let mut on_mesh = with_volume(json!([1.0, 1.0, 1.0]));
    on_mesh["nodes"][1]["extras"] = on_mesh["nodes"][2]["extras"].take();
    let found = read("mesh.glb", &glb(&on_mesh)).unwrap();
    assert!(found.model.parts.iter().all(|part| part.volume.is_none()));
    assert_eq!(said(&found), [(FindingKind::NotRead, "nodes[1]")]);
    // One on a node that holds others either, whatever is left of them.
    let mut on_group = with_volume(json!([1.0, 1.0, 1.0]));
    on_group["nodes"][0]["extras"] = on_group["nodes"][2]["extras"].take();
    let found = read("group.glb", &glb(&on_group)).unwrap();
    assert!(found.model.parts.iter().all(|part| part.volume.is_none()));
    assert_eq!(said(&found), [(FindingKind::NotRead, "nodes[0]")]);
    let mut on_empty = with_volume(json!([1.0, 1.0, 1.0]));
    on_empty["asset"]["generator"] = json!("a tool");
    on_empty["nodes"][2]["children"] = json!([3]);
    let nodes = on_empty["nodes"].as_array_mut().unwrap();
    nodes.push(json!({ "name": "nothing" }));
    let found = read("empty.glb", &glb(&on_empty)).unwrap();
    assert_eq!(said(&found), [(FindingKind::NotRead, "nodes[2]")]);

    // Thousands of them are as many points.
    let mut thousands = triangle(None);
    thousands["asset"]["generator"] = json!("Kassets");
    let volumes = (0..10_000).map(|_| json!({ "extras": { "kassets_volume": [1.0, 1.0, 1.0] } }));
    let nodes: Vec<Value> = [json!({ "mesh": 0 })].into_iter().chain(volumes).collect();
    thousands["nodes"] = json!(nodes);
    let found = read("thousands.glb", &glb(&thousands)).unwrap();
    let volumes = found
        .model
        .parts
        .iter()
        .filter(|part| part.volume.is_some());
    assert_eq!(volumes.count(), 10_000);
}

/// A file whose mesh is marked as a volume, with what is written as the mark.
fn with_marked_mesh(mark: Value) -> Value {
    let mut document = with_volume(Value::Null);
    document["nodes"][1] =
        json!({ "name": "col", "mesh": 0, "extras": { "kassets_volume": mark } });
    document["nodes"][2] = json!({ "name": "slot" });
    document
}

#[test]
fn a_mesh_marked_as_a_volume_is_only_a_file() {
    // Kassets wrote it, or another tool kept the mark: it is a volume, and its mesh is no mesh of the
    // model.
    for generator in ["Kassets", "a tool"] {
        let mut document = with_marked_mesh(json!(true));
        document["asset"]["generator"] = json!(generator);
        let found = read("marked.glb", &glb(&document)).unwrap();
        let col = found.model.part_at("shelf/col").expect("the volume");
        let part = &found.model.parts[col];
        assert_eq!(part.mesh, None, "{generator}");
        let Some(Volume::Shape(shape)) = &part.volume else {
            panic!("{generator}: {:?}", part.volume);
        };
        assert_eq!(shape.mesh.triangle_count(), 1, "{generator}");
        assert!(found.model.meshes.is_empty(), "{generator}");
        assert_eq!(said(&found), [], "{generator}");
    }

    // Anything else is a finding, and never a volume.
    for (mark, finding) in [
        (json!("true"), FindingKind::NotRead),
        (json!(1), FindingKind::NotRead),
        (json!({ "mesh": true }), FindingKind::NotRead),
    ] {
        let found = read("wrong.glb", &glb(&with_marked_mesh(mark.clone()))).unwrap();
        assert!(
            found.model.parts.iter().all(|it| it.volume.is_none()),
            "{mark}"
        );
        assert_eq!(found.model.meshes.len(), 1, "{mark}");
        assert_eq!(said(&found), [(finding, "nodes[1]")], "{mark}");
    }
    // The mark on a point that shows nothing, or on a mesh that holds others.
    let mut on_point = with_volume(json!(true));
    on_point["nodes"][1]["name"] = json!("plate");
    let found = read("point.glb", &glb(&on_point)).unwrap();
    assert_eq!(said(&found), [(FindingKind::Damaged, "nodes[2]")]);
    assert!(found.model.parts.iter().all(|it| it.volume.is_none()));
    let mut holding = with_marked_mesh(json!(true));
    holding["nodes"][1]["children"] = json!([2]);
    holding["nodes"][0]["children"] = json!([1]);
    let found = read("holding.glb", &glb(&holding)).unwrap();
    assert_eq!(said(&found), [(FindingKind::NotRead, "nodes[1]")]);
    assert!(found.model.parts.iter().all(|it| it.volume.is_none()));

    // Thousands of nodes that share one marked mesh share one shape.
    let mut thousands = triangle(None);
    let marked = (0..10_000).map(|_| json!({ "mesh": 0, "extras": { "kassets_volume": true } }));
    thousands["nodes"] = json!(marked.collect::<Vec<_>>());
    let found = read("thousands.glb", &glb(&thousands)).unwrap();
    let shapes: Vec<_> = found
        .model
        .parts
        .iter()
        .map(|it| match &it.volume {
            Some(Volume::Shape(shape)) => std::sync::Arc::as_ptr(shape),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(shapes.len(), 10_000);
    assert!(shapes.iter().all(|it| *it == shapes[0]));
    assert!(found.model.meshes.is_empty());

    // In an FBX, the mark is a switch on the object of the mesh.
    let switch = |value: &str| {
        let text = fbx_with_volume("40,30,20");
        let mesh = format!(
            "\tModel: 2, \"Model::plate\", \"Mesh\" {{\n\t\tProperties70:  {{\n\
             \t\t\tP: \"KassetsVolume\", \"bool\", \"\", \"U\",{value}\n\t\t}}\n\t}}\n"
        );
        text.replace("\tModel: 2, \"Model::plate\", \"Mesh\" {\n\t}\n", &mesh)
    };
    let found = read("marked.fbx", switch("1").as_bytes()).unwrap();
    let plate = found.model.part_at("plate").expect("the volume");
    assert!(
        matches!(found.model.parts[plate].volume, Some(Volume::Shape(_))),
        "{:?}",
        found.findings
    );
    assert!(found.model.meshes.is_empty());
    let found = read("off.fbx", switch("0").as_bytes()).unwrap();
    let plate = found.model.part_at("plate").expect("the mesh");
    assert_eq!(found.model.parts[plate].volume, None);
    assert_eq!(said(&found), [(FindingKind::NotRead, "Model \"plate\"")]);
}

#[test]
fn the_outline_of_marked_meshes_is_bounded() {
    // A sheet of 100 × 100 squares, flat, as positions then corners.
    let row = 101_u32;
    let positions = (0..row * row).flat_map(|at| [(at % row) as f32, 0.0, (at / row) as f32]);
    let mut binary: Vec<u8> = positions.flat_map(f32::to_le_bytes).collect();
    let corners_at = binary.len();
    for z in 0..row - 1 {
        for x in 0..row - 1 {
            let at = z * row + x;
            let corners = [at, at + row, at + 1, at + 1, at + row, at + row + 1];
            binary.extend(corners.iter().flat_map(|it| it.to_le_bytes()));
        }
    }
    let sheet = json!({ "attributes": { "POSITION": 0 }, "indices": 1 });
    let document = json!({
        "asset": { "version": "2.0" },
        "nodes": [
            { "name": "large", "mesh": 0, "extras": { "kassets_volume": true } },
            { "name": "small", "mesh": 1, "extras": { "kassets_volume": true } },
        ],
        // Each sheet is read: 51 of them are more triangles than the outlines of a model may have.
        "meshes": [
            { "primitives": vec![sheet; 51] },
            { "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 2 }] },
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": row * row, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5125, "count": 60_000, "type": "SCALAR" },
            { "bufferView": 1, "componentType": 5125, "count": 3, "type": "SCALAR" },
        ],
        "bufferViews": [
            { "buffer": 0, "byteLength": corners_at },
            { "buffer": 0, "byteOffset": corners_at, "byteLength": binary.len() - corners_at },
        ],
        "buffers": [{ "byteLength": binary.len() }],
    });
    let found = read("outlined.glb", &glb_with(&document.to_string(), &binary)).unwrap();
    let shape = |name: &str| {
        let part = found.model.part_at(name).expect(name);
        match &found.model.parts[part].volume {
            Some(Volume::Shape(shape)) => shape.clone(),
            other => panic!("{name}: {other:?}"),
        }
    };
    let large = shape("large");
    assert_eq!(large.mesh.triangle_count(), 51 * 20_000);
    // Its edges are not sought: those of the box around it.
    assert_eq!(large.outline.len(), 12);
    let ends = large.outline.iter().flatten();
    let far = kassets_core::glam::Vec3::new(100.0, 0.0, 100.0);
    assert!(
        ends.clone().any(|it| it.distance(far) < 1e-3),
        "{:?}",
        large.outline
    );
    let part = &found.model.parts[found.model.part_at("large").unwrap()];
    let size = part.volume_size().unwrap();
    assert!(size.distance(far) < 1e-3, "{size}");
    // A small one has its own.
    assert_eq!(shape("small").outline.len(), 3);
}

/// A GLB of a triangle that two nodes show, the second with this in its `extras`.
fn shown_twice(extras: &str) -> Vec<u8> {
    let mut document = triangle(None);
    document["nodes"] = json!([{ "name": "plate", "mesh": 0 }, { "name": "col", "mesh": 0 }]);
    let text = document.to_string();
    let text = text.replace(
        r#""name":"col""#,
        &format!(r#""name":"col","extras":{extras}"#),
    );
    glb_of_text(&text)
}

#[test]
fn the_copy_of_a_mesh_that_a_volume_shares_is_counted() {
    // The same bytes, but for one letter: the second node is drawn too, or is a volume.
    let drawn = shown_twice(r#"{"kassets_volumx":true}"#);
    let marked = shown_twice(r#"{"kassets_volume":true}"#);
    assert_eq!(drawn.len(), marked.len());
    let bench = Bench::new();
    let within = |bytes: &[u8], memory: u64| {
        let limits = Limits {
            memory,
            ..Limits::default()
        };
        bench.read_within("shared.glb", bytes, &limits)
    };
    // The least memory that the drawn one reads in.
    let (mut refused, mut read) = (0, Limits::default().memory);
    while read - refused > 1 {
        let middle = (refused + read) / 2;
        match within(&drawn, middle) {
            Ok(_) => read = middle,
            Err(_) => refused = middle,
        }
    }
    let found = within(&marked, read + 1_000).unwrap();
    let col = found.model.part_at("col").expect("the volume");
    assert!(matches!(
        found.model.parts[col].volume,
        Some(Volume::Shape(_))
    ));
    assert_eq!(found.model.meshes.len(), 1);
    // Its copy is taken from what the model may have.
    let error = within(&marked, read).expect_err("the copy is counted");
    assert_eq!(
        (error.kind, error.place.as_str()),
        (ReadErrorKind::TooLarge, "col")
    );
}

#[test]
fn meshes_are_numbered_again_once_volumes_are_taken_out() {
    // The mesh of two triangles is only a volume, and comes first; the triangle is drawn and is a
    // volume.
    let mut document = triangle(None);
    let once = json!({ "attributes": { "POSITION": 0 } });
    let twice = [once.clone(), once.clone()];
    document["meshes"] = json!([{ "primitives": twice }, { "primitives": [once] }]);
    document["nodes"] = json!([
        { "name": "col", "mesh": 0, "extras": { "kassets_volume": true } },
        { "name": "plate", "mesh": 1 },
        { "name": "shared", "mesh": 1, "extras": { "kassets_volume": true } },
    ]);
    let from_glb = read("numbered.glb", &glb(&document)).unwrap();

    let quad = "\tGeometry: 5, \"Geometry::quad\", \"Mesh\" {\n\
                \t\tVertices: *12 {\n\t\t\ta: 0,0,0,1,0,0,1,1,0,0,1,0\n\t\t}\n\
                \t\tPolygonVertexIndex: *4 {\n\t\t\ta: 0,1,2,-4\n\t\t}\n\t}\n";
    let marked = |id: u32, name: &str| {
        format!(
            "\tModel: {id}, \"Model::{name}\", \"Mesh\" {{\n\t\tProperties70:  {{\n\
             \t\t\tP: \"KassetsVolume\", \"bool\", \"\", \"U\",1\n\t\t}}\n\t}}\n"
        )
    };
    let objects = format!("{quad}{}{}", marked(6, "col"), marked(7, "shared"));
    let links =
        "\tC: \"OO\",5,6\n\tC: \"OO\",6,0\n\tC: \"OO\",2,0\n\tC: \"OO\",1,7\n\tC: \"OO\",7,0\n";
    let text = fbx_of("0,0,0,1,0,0,0,2,0", "0,1,-3", "", links);
    let text = text.replace("\tModel: 3, \"Model::other\", \"Null\" {\n\t}\n", &objects);
    let from_fbx = read("numbered.fbx", text.as_bytes()).unwrap();

    for (file, found) in [("glb", from_glb), ("fbx", from_fbx)] {
        let model = &found.model;
        let triangles = |name: &str| {
            let part = &model.parts[model.part_at(name).expect(name)];
            assert_eq!(part.mesh, None, "{file} {name}");
            match &part.volume {
                Some(Volume::Shape(shape)) => shape.mesh.triangle_count(),
                other => panic!("{file} {name}: {other:?}"),
            }
        };
        assert_eq!((triangles("col"), triangles("shared")), (2, 1), "{file}");
        assert_eq!(model.meshes.len(), 1, "{file}");
        let plate = &model.parts[model.part_at("plate").expect("plate")];
        assert_eq!(plate.mesh, Some(0), "{file}");
        assert_eq!(model.meshes[0].triangle_count(), 1, "{file}");
        assert_eq!(plate.volume, None, "{file}");
    }
}

#[test]
fn a_number_is_no_mark_in_an_fbx_as_in_a_glb() {
    let with = |kind: &str| {
        let mesh = format!(
            "\tModel: 2, \"Model::plate\", \"Mesh\" {{\n\t\tProperties70:  {{\n\
             \t\t\tP: \"KassetsVolume\", {kind}, \"\", \"U\",1\n\t\t}}\n\t}}\n"
        );
        text_fbx().replace("\tModel: 2, \"Model::plate\", \"Mesh\" {\n\t}\n", &mesh)
    };
    let found = read("switch.fbx", with("\"bool\"").as_bytes()).unwrap();
    let plate = found.model.part_at("plate").expect("the volume");
    assert!(matches!(
        found.model.parts[plate].volume,
        Some(Volume::Shape(_))
    ));
    for kind in ["\"int\"", "\"double\"", "\"KString\""] {
        let found = read("number.fbx", with(kind).as_bytes()).unwrap();
        let plate = found.model.part_at("plate").expect("the mesh");
        let part = &found.model.parts[plate];
        assert_eq!((part.volume.as_ref(), part.mesh), (None, Some(0)), "{kind}");
        assert_eq!(
            said(&found),
            [(FindingKind::NotRead, "Model \"plate\"")],
            "{kind}"
        );
    }
}

/// A text FBX of Kassets with a mesh, and a point whose property `KassetsVolume` holds what is
/// written.
fn fbx_with_volume(volume: &str) -> String {
    let objects = format!(
        "\tModel: 3, \"Model::slot\", \"Null\" {{\n\t\tProperties70:  {{\n\
         \t\t\tP: \"KassetsVolume\", \"Vector3D\", \"Vector\", \"U\",{volume}\n\t\t}}\n\t}}\n"
    );
    let text = fbx_of(
        "0,0,0,1,0,0,0,2,0",
        "0,1,-3",
        "",
        "\tC: \"OO\",2,0\n\tC: \"OO\",3,0\n",
    );
    let text = text.replace("\tModel: 3, \"Model::other\", \"Null\" {\n\t}\n", &objects);
    text.replace(
        "\tFBXVersion: 7400\n",
        "\tFBXVersion: 7400\n\tCreator: \"Kassets\"\n",
    )
}

#[test]
fn a_hostile_volume_of_an_fbx_is_a_finding() {
    let right = read("right.fbx", fbx_with_volume("40,30,20").as_bytes()).unwrap();
    let slot = right.model.part_at("slot").expect("the point");
    assert!(right.model.parts[slot].volume.is_some());
    for wrong in [
        "-40,30,20",
        "0,30,20",
        "40",
        "40,30",
        "40,30,20,10",
        "1e300,1,1",
        "\"large\"",
    ] {
        let found = read("wrong.fbx", fbx_with_volume(wrong).as_bytes()).unwrap();
        let slot = found.model.part_at("slot").expect("the point");
        assert_eq!(found.model.parts[slot].volume, None, "{wrong}");
        let said = said(&found);
        assert_eq!(said, [(FindingKind::Damaged, "Model \"slot\"")], "{wrong}");
    }

    // One on an object that holds others is not read: a volume is a point.
    let inside = "\tModel: 4, \"Model::inside\", \"Null\" {\n\t}\n";
    let text = fbx_with_volume("40,30,20").replace(
        "}\nConnections:  {\n",
        &format!("{inside}}}\nConnections:  {{\n\tC: \"OO\",4,3\n"),
    );
    let found = read("group.fbx", text.as_bytes()).unwrap();
    assert!(found.model.parts.iter().all(|part| part.volume.is_none()));
    assert_eq!(said(&found), [(FindingKind::NotRead, "Model \"slot\"")]);
}

/// A file of another tool whose node keeps this in its `extras`, written as it is.
fn with_extras(extras: &str) -> Vec<u8> {
    let mut document = triangle(None);
    document["nodes"][0]["extras"] = json!("@");
    let text = document.to_string();
    glb_of_text(&text.replace(r#""extras":"@""#, &format!(r#""extras":{extras}"#)))
}

#[test]
fn extras_that_another_tool_keeps_do_not_refuse_the_file() {
    let deep = "[".repeat(200) + &"]".repeat(200);
    for extras in [
        "1e999",
        r#""\ud800""#,
        deep.as_str(),
        r#"{ "lamp": [1e999, "\udc00"], "kassets": 1 }"#,
        r#"{ "a": 1 }, "extras": { "b": 2 }"#,
    ] {
        let found = read("extras.glb", &with_extras(extras)).expect(extras);
        assert_eq!(said(&found), [], "{extras}");
    }

    // Beside what they keep, a volume of Kassets is still read.
    let mut document = with_volume(json!([0.4, 0.3, 0.2]));
    document["nodes"][2]["extras"]["lamp"] = json!("@");
    let text = document.to_string().replace(r#""@""#, &deep);
    let found = read("beside.glb", &glb_of_text(&text)).unwrap();
    let slot = found.model.part_at("shelf/slot").expect("the point");
    assert!(found.model.parts[slot].volume.is_some());
    assert_eq!(said(&found), []);
    // A volume that cannot be read is one that is wrong.
    let text = with_volume(json!("@")).to_string();
    let text = text.replace(r#""@""#, "[1e999, 1, 1]");
    let found = read("infinite.glb", &glb_of_text(&text)).unwrap();
    assert_eq!(said(&found), [(FindingKind::Damaged, "nodes[2]")]);
}
