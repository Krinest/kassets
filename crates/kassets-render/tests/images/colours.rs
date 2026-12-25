//! The colours written on the corners of a mesh, from the file to the picture.

use std::fs;
use std::path::{Path, PathBuf};

use glam::Vec3;
use kassets_core::changes::{Changes, Mask, Places, Said, Settings, Target, Tint};
use kassets_core::export::as_seen;
use kassets_core::{Folder, Limits, Model, Reading, fbx, glb, read_model};
use kassets_render::{Background, Picture, Request, memory};

use crate::layers::over;
use crate::model::{draw, in_front, largest_difference, pixel};
use crate::shapes::prepare;
use crate::worn::Closet;

/// The numbers of a list of colours: how a glTF says they are stored, and their bytes.
type Colours = (&'static str, Vec<u8>);

const THREE_FLOATS: &str = r#""componentType":5126,"type":"VEC3""#;
const FOUR_FLOATS: &str = r#""componentType":5126,"type":"VEC4""#;
const FOUR_BYTES: &str = r#""componentType":5121,"normalized":true,"type":"VEC4""#;
const FOUR_SHORTS: &str = r#""componentType":5123,"normalized":true,"type":"VEC4""#;

const BLEND: &str = r#","alphaMode":"BLEND""#;
const MASK: &str = r#","alphaMode":"MASK""#;

const RED: [f32; 4] = [0.9, 0.05, 0.05, 1.0];
const BLUE: [f32; 4] = [0.05, 0.05, 0.9, 1.0];

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn read(name: &str, files: &[(&str, &[u8])]) -> Reading {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    for (name, bytes) in files {
        fs::write(folder.root().join(name), bytes).unwrap();
    }
    read_model(&folder, &folder.root().join(name), &Limits::default()).unwrap()
}

/// A board of a metre that faces +Z, as a glTF. Its corners start from the lower left one and turn to
/// the right. `material` is written in JSON, and empty for none.
fn board(material: &str, colours: Option<Colours>) -> Reading {
    let corners: [[f32; 3]; 4] = [
        [-0.5, 0.0, 0.0],
        [0.5, 0.0, 0.0],
        [0.5, 1.0, 0.0],
        [-0.5, 1.0, 0.0],
    ];
    let mut data = floats(&corners.concat());
    data.extend(floats(&[0.0, 0.0, 1.0].repeat(4)));
    data.extend([0_u16, 1, 2, 0, 2, 3].iter().flat_map(|v| v.to_le_bytes()));
    let mut views = r#"{"buffer":0,"byteLength":48},{"buffer":0,"byteOffset":48,"byteLength":48},
        {"buffer":0,"byteOffset":96,"byteLength":12}"#
        .to_owned();
    let mut lists = r#"{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3"},
        {"bufferView":1,"componentType":5126,"count":4,"type":"VEC3"},
        {"bufferView":2,"componentType":5123,"count":6,"type":"SCALAR"}"#
        .to_owned();
    let mut attributes = r#""POSITION":0,"NORMAL":1"#.to_owned();
    if let Some((kind, bytes)) = colours {
        let length = bytes.len();
        views += &format!(r#",{{"buffer":0,"byteOffset":108,"byteLength":{length}}}"#);
        lists += &format!(r#",{{"bufferView":3,"count":4,{kind}}}"#);
        attributes += r#","COLOR_0":3"#;
        data.extend(bytes);
    }
    let worn = if material.is_empty() {
        ""
    } else {
        r#","material":0"#
    };
    let length = data.len();
    let text = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],
        "nodes":[{{"name":"board","mesh":0}}],"materials":[{material}],
        "meshes":[{{"primitives":[{{"attributes":{{{attributes}}},"indices":2{worn}}}]}}],
        "accessors":[{lists}],"bufferViews":[{views}],
        "buffers":[{{"uri":"board.bin","byteLength":{length}}}]}}"#
    );
    let files = [("board.gltf", text.as_bytes()), ("board.bin", &data[..])];
    read("board.gltf", &files)
}

/// A material of this colour and of this opacity.
fn paint([r, g, b, a]: [f32; 4], more: &str) -> String {
    format!(
        r#"{{"name":"paint","pbrMetallicRoughness":{{"baseColorFactor":[{r},{g},{b},{a}],
        "metallicFactor":0,"roughnessFactor":0.7}}{more}}}"#
    )
}

fn request() -> Request {
    let mut request = Request::new(in_front(Vec3::Y * 0.5, 3.0), 96, 96);
    request.background = Background::Transparent;
    request.shadow = false;
    request
}

fn seen(model: &Model) -> Picture {
    draw(&prepare(model), &request())
}

/// On the left of the board, and on its right.
fn sides(picture: &Picture) -> [[u8; 4]; 2] {
    [28, 68].map(|x| pixel(picture, x, 48))
}

#[track_caller]
fn assert_red_then_blue(picture: &Picture) {
    let [left, right] = sides(picture);
    let is_so = left[0] > left[2] + 40 && right[2] > right[0] + 40;
    assert!(is_so, "{left:?} on the left, {right:?} on the right");
}

fn holds(file: &Path, word: &str) -> bool {
    let bytes = fs::read(file).unwrap();
    bytes.windows(word.len()).any(|it| it == word.as_bytes())
}

/// Writes a model as a GLB and as an FBX.
fn exported(model: &Model, folder: &Folder) -> [PathBuf; 2] {
    let [as_glb, as_fbx] = ["board.glb", "board.fbx"].map(|name| folder.root().join(name));
    glb::write(model, &as_glb, &glb::Options::default()).unwrap();
    fbx::write(model, &as_fbx, false).unwrap();
    [as_glb, as_fbx]
}

#[test]
fn the_colours_of_the_corners_tint_the_material() {
    let own = [0.5, 0.8, 1.0, 1.0];
    let corner = [0.8, 0.2, 0.4];
    let both = [0.4, 0.16, 0.4, 1.0];
    let wanted = seen(&board(&paint(both, ""), None).model);
    // The material is opaque, whatever the last number of a corner says.
    let shorts = [52_428_u16, 13_107, 26_214, 0].repeat(4);
    let shorts: Vec<u8> = shorts.iter().flat_map(|v| v.to_le_bytes()).collect();
    for (kind, bytes) in [
        (THREE_FLOATS, floats(&corner.repeat(4))),
        (FOUR_BYTES, [204, 51, 102, 0].repeat(4)),
        (FOUR_SHORTS, shorts),
    ] {
        let found = seen(&board(&paint(own, ""), Some((kind, bytes))).model);
        let far = largest_difference(&wanted, &found);
        assert!(far <= 1, "{kind}: {far}");
    }

    // Without a material, the one of glTF is white.
    let bytes = floats(&corner.repeat(4));
    let bare = seen(&board("", Some((THREE_FLOATS, bytes))).model);
    let [r, g, b] = corner;
    let wanted = seen(&board(&paint([r, g, b, 1.0], ""), None).model);
    let far = largest_difference(&wanted, &bare);
    assert!(far <= 1, "without a material: {far}");

    // Between two corners, their colours are mixed.
    let bytes = floats(&[RED, BLUE, BLUE, RED].concat());
    let white = paint([1.0; 4], "");
    assert_red_then_blue(&seen(&board(&white, Some((FOUR_FLOATS, bytes))).model));

    // The last number goes with the opacity, where the material looks at it.
    let bytes = floats(&[1.0, 1.0, 1.0, 0.4].repeat(4));
    let found = seen(&board(&paint(own, BLEND), Some((FOUR_FLOATS, bytes))).model);
    let [r, g, b, _] = own;
    let wanted = seen(&board(&paint([r, g, b, 0.4], BLEND), None).model);
    let far = largest_difference(&wanted, &found);
    assert!(far <= 1, "seen through: {far}");
    let clear: [f32; 4] = [1.0, 1.0, 1.0, 0.0];
    let bytes = floats(&[clear, [1.0; 4], [1.0; 4], clear].concat());
    let found = seen(&board(&paint(own, MASK), Some((FOUR_FLOATS, bytes))).model);
    assert_eq!(sides(&found).map(|side| side[3]), [0, 255]);
}

/// The same board, in metres. `COLOURS` is where the layer of its colours goes.
const FBX: &str = r#"; FBX 7.4.0 project file
FBXHeaderExtension:  {
	FBXHeaderVersion: 1003
	FBXVersion: 7400
	Creator: "Kassets tests"
}
GlobalSettings:  {
	Version: 1000
	Properties70:  {
		P: "UpAxis", "int", "Integer", "",1
		P: "UpAxisSign", "int", "Integer", "",1
		P: "FrontAxis", "int", "Integer", "",2
		P: "FrontAxisSign", "int", "Integer", "",1
		P: "CoordAxis", "int", "Integer", "",0
		P: "CoordAxisSign", "int", "Integer", "",1
		P: "UnitScaleFactor", "double", "Number", "",100
	}
}
Objects:  {
	Geometry: 1, "Geometry::board", "Mesh" {
		Vertices: *12 {
			a: -0.5,0,0,0.5,0,0,0.5,1,0,-0.5,1,0
		}
		PolygonVertexIndex: *4 {
			a: 0,1,2,-4
		}
		LayerElementNormal: 0 {
			Version: 101
			Name: ""
			MappingInformationType: "ByPolygonVertex"
			ReferenceInformationType: "Direct"
			Normals: *12 {
				a: 0,0,1,0,0,1,0,0,1,0,0,1
			}
		}
COLOURS
	}
	Model: 2, "Model::board", "Mesh" {
		Version: 232
	}
}
Connections:  {
	C: "OO",1,2
	C: "OO",2,0
}
"#;

/// How the values of a layer are given to the corners, the values, and which of them each takes.
type Layer<'a> = (&'a str, &'a str, &'a [[f32; 4]], &'a [usize]);

fn fbx_layer((mapping, reference, colours, order): Layer) -> String {
    let list = |name: &str, values: Vec<String>| {
        let (count, values) = (values.len(), values.join(","));
        format!("\t\t\t{name}: *{count} {{\n\t\t\t\ta: {values}\n\t\t\t}}\n")
    };
    let numbers = colours.concat();
    let mut lists = list("Colors", numbers.iter().map(f32::to_string).collect());
    if !order.is_empty() {
        lists += &list("ColorIndex", order.iter().map(usize::to_string).collect());
    }
    format!(
        "\t\tLayerElementColor: 0 {{\n\t\t\tVersion: 101\n\t\t\tName: \"Col\"\n\
         \t\t\tMappingInformationType: \"{mapping}\"\n\
         \t\t\tReferenceInformationType: \"{reference}\"\n{lists}\t\t}}"
    )
}

#[test]
fn the_colours_of_an_fbx_are_read() {
    let (left, right) = ([0.9, 0.5, 0.2, 1.0], [0.1, 0.3, 0.8, 1.0]);
    // Its numbers are in sRGB, and those of a glTF are linear.
    let linear = |[r, g, b, a]: [f32; 4]| {
        let [r, g, b] = [r, g, b].map(|v: f32| ((v + 0.055) / 1.055).powf(2.4));
        [r, g, b, a]
    };
    let bytes = [left, right, right, left].map(linear).concat();
    let wanted = seen(&board("", Some((FOUR_FLOATS, floats(&bytes)))).model);
    let each = [left, right, right, left];
    let layers: [Layer; 4] = [
        ("ByPolygonVertex", "Direct", &each[..], &[]),
        (
            "ByPolygonVertex",
            "IndexToDirect",
            &[left, right],
            &[0, 1, 1, 0],
        ),
        ("ByVertice", "Direct", &each, &[]),
        ("ByVertice", "IndexToDirect", &[left, right], &[0, 1, 1, 0]),
    ];
    for layer in layers {
        let (mapping, reference, ..) = layer;
        let text = FBX.replace("COLOURS", &fbx_layer(layer));
        let reading = read("board.fbx", &[("board.fbx", text.as_bytes())]);
        let found = seen(&reading.model);
        assert_red_then_blue(&found);
        let far = largest_difference(&wanted, &found);
        assert!(far <= 1, "{mapping}, {reference}: {far}");
        assert_eq!(reading.findings, []);
    }
}

#[test]
fn an_export_keeps_the_colours_of_the_corners() {
    let bytes = floats(&[RED, BLUE, BLUE, RED].concat());
    let model = board(&paint([1.0; 4], ""), Some((FOUR_FLOATS, bytes))).model;
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let files = exported(&model, &folder);
    for (file, word) in files.iter().zip(["COLOR_0", "LayerElementColor"]) {
        assert!(holds(file, word), "{word} is not written");
    }
    let wanted = seen(&model);
    assert_red_then_blue(&wanted);
    for file in &files {
        let again = read_model(&folder, file, &Limits::default()).unwrap();
        assert_eq!(again.findings, []);
        let far = largest_difference(&wanted, &seen(&again.model));
        assert!(far <= 1, "{}: {far}", file.display());
    }
}

#[test]
fn changes_go_over_the_colours_of_the_corners() {
    let bytes = floats(&[RED, BLUE, BLUE, RED].concat());
    let made = board("", Some((FOUR_FLOATS, bytes))).model;
    let own = seen(&made);
    assert_red_then_blue(&own);
    let closet = Closet::new([]);
    let tinted = || Settings {
        tint: Some(Said::To(Tint([60, 150, 90]))),
        ..Settings::default()
    };
    // Those on the edges and in the hollows are drawn without the order of the corners.
    let nothing = Mask::ALL.map(|mask| (mask, 0.0, tinted()));
    assert!(closet.worn(&made, &over(nothing), &request()) == own);

    // A tint takes the place of the colour, in the picture and in an export.
    let mut changes = Changes::default();
    changes.put(Target::Object("board".to_owned()), tinted());
    let green = closet.worn(&made, &changes, &request());
    let wanted = closet.worn(&board("", None).model, &changes, &request());
    assert_eq!(largest_difference(&wanted, &green), 0);
    let looks = Places::of(&made).looks(&changes);
    let exported = as_seen(&made, &looks, &closet.folder, &Limits::default()).unwrap();
    let far = largest_difference(&wanted, &seen(&exported.model));
    assert!(far <= 1, "{far}");
}

/// The bytes of its exports are held by `another_writing_has_another_version`, in the core, and the
/// pictures of whole models by those that are kept.
#[test]
fn a_mesh_without_colours_does_not_change() {
    let own = paint([0.5, 0.8, 1.0, 1.0], "");
    let plain = board(&own, None);
    assert_eq!(plain.findings, []);
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let files = exported(&plain.model, &folder);
    for (file, word) in files.iter().zip(["COLOR_", "LayerElementColor"]) {
        assert!(!holds(file, word), "{word} is written");
    }
    // Four corners of 14 numbers and two triangles, and nothing more.
    let held = memory(&folder, &plain.model, &Limits::default());
    assert_eq!(held.shapes, 4 * 56 + 2 * 12);

    // Eight bytes for each corner that has a colour.
    let coloured = board(&own, Some((FOUR_BYTES, vec![128; 16])));
    let held = memory(&folder, &coloured.model, &Limits::default());
    assert_eq!(held.shapes, 4 * 56 + 2 * 12 + 4 * 8);

    // White changes nothing: the picture without colours is the one that has them all white.
    let white = board(&own, Some((FOUR_BYTES, vec![255; 16])));
    let far = largest_difference(&seen(&plain.model), &seen(&white.model));
    assert_eq!(far, 0);
    assert_eq!(white.findings, []);
}
