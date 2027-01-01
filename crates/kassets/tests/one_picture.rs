//! The export of a script that asks for one picture: see `docs/one-picture.md`.

#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;
use std::process::Output;

use kassets_core::glam::{Affine2, Vec2, Vec3};
use kassets_core::model::{Channel, Material, TextureSource, Transparency, Wrap};
use kassets_core::{Folder, Limits, Model, read_model};
use serde_json::Value;
use tempfile::TempDir;

use common::{command, document, text};

/// A crate whose lid is one of the settings that share its picture. Only the lid reads `pine.png`.
const CRATE: &str = r##"
local oak = ka.material("oak", { texture = { color = "./oak.png" } })
return ka.model({
	version = 1,
	settings = {
		ka.switch("lid", false),
		ka.length("width", 0.5, { min = 0.3, max = 1 }),
	},
	picture = { density = 100, settings = { { lid = true } } },
	make = function(s)
		local shapes = { ka.box(s.width, 0.4, 0.4):paint(oak) }
		if s.lid then
			local pine = ka.material("pine", { texture = { color = "./pine.png" } })
			shapes[2] = ka.box(0.6, 0.02, 0.6):move(0, 0.21, 0):paint(pine)
		end
		return ka.part("crate", shapes)
	end,
})
"##;

/// A project, and a home of its own that lasts.
struct Project {
    folder: TempDir,
    home: TempDir,
}

impl Project {
    fn new() -> Self {
        let project = Self {
            folder: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        project.put("kassets.toml", "");
        project.put("crate.kasset", CRATE);
        project.put("oak.png", gradient([150, 100, 50]));
        project.put("pine.png", gradient([200, 180, 120]));
        project
    }

    fn at(&self, name: &str) -> std::path::PathBuf {
        self.folder.path().join(name)
    }

    fn put(&self, name: &str, content: impl AsRef<[u8]>) {
        fs::write(self.at(name), content).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut command = command(binary, self.folder.path(), &self.home);
        command.args(args).output().unwrap()
    }

    /// The pictures inside a GLB, in their order.
    fn images(&self, file: &str) -> Vec<Vec<u8>> {
        let (json, binary) = glb(&self.at(file));
        let images = json["images"].as_array().cloned().unwrap_or_default();
        let images = images.iter().map(|image| {
            let view = &json["bufferViews"][image["bufferView"].as_u64().unwrap() as usize];
            let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
            let end = start + view["byteLength"].as_u64().unwrap() as usize;
            binary[start..end].to_vec()
        });
        images.collect()
    }
}

/// The numbers of an accessor of floats.
fn floats(json: &Value, binary: &[u8], accessor: &Value) -> Vec<f32> {
    let accessor = &json["accessors"][accessor.as_u64().unwrap() as usize];
    assert_eq!(accessor["componentType"], 5126, "{accessor:#}");
    let view = &json["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
    let start =
        view["byteOffset"].as_u64().unwrap_or(0) + accessor["byteOffset"].as_u64().unwrap_or(0);
    let each = match accessor["type"].as_str().unwrap() {
        "VEC2" => 2,
        "VEC3" => 3,
        _ => 4,
    };
    let count = accessor["count"].as_u64().unwrap() as usize * each;
    let bytes = &binary[start as usize..start as usize + count * 4];
    let numbers = bytes.chunks(4);
    numbers
        .map(|it| f32::from_le_bytes(it.try_into().unwrap()))
        .collect()
}

impl Project {
    /// The sets of coordinates of each primitive of a GLB, by their names.
    fn sets(&self, file: &str) -> Vec<Vec<(String, Vec<f32>)>> {
        let (json, binary) = glb(&self.at(file));
        let meshes = json["meshes"].as_array().unwrap();
        let primitives = meshes
            .iter()
            .flat_map(|mesh| mesh["primitives"].as_array().unwrap());
        let sets = primitives.map(|primitive| {
            let attributes = primitive["attributes"].as_object().unwrap();
            let sets = attributes
                .iter()
                .filter(|(name, _)| name.starts_with("TEXCOORD_"));
            let sets = sets.map(|(name, at)| (name.clone(), floats(&json, &binary, at)));
            sets.collect()
        });
        sets.collect()
    }

    /// The colour and the occlusion, roughness, metal and number of the texels under each point of a
    /// GLB in one picture.
    fn under_points(&self, file: &str) -> Vec<([u8; 4], [u8; 4])> {
        let points = self.under_each(file).into_iter();
        points.map(|(_, colour, orm)| (colour, orm)).collect()
    }

    /// The same, with the name of the material of each point.
    fn under_each(&self, file: &str) -> Vec<(String, [u8; 4], [u8; 4])> {
        let images = self.images(file);
        let (json, binary) = glb(&self.at(file));
        let picture = |ending: &str| {
            let names = json["images"].as_array().unwrap().iter();
            let mut names = names.map(|image| image["name"].as_str().unwrap_or_default());
            let at = names.position(|name| name.ends_with(ending));
            let at = at.unwrap_or_else(|| panic!("no picture of {ending}: {json:#}"));
            image::load_from_memory(&images[at]).unwrap().to_rgba8()
        };
        let (colour, orm) = (picture(" colour"), picture(" occlusion roughness metal"));
        let meshes = json["meshes"].as_array().unwrap();
        let primitives = meshes
            .iter()
            .flat_map(|mesh| mesh["primitives"].as_array().unwrap());
        let mut found = Vec::new();
        for primitive in primitives {
            let material = &json["materials"][primitive["material"].as_u64().unwrap() as usize];
            let name = material["name"].as_str().unwrap().to_owned();
            let set = floats(&json, &binary, &primitive["attributes"]["TEXCOORD_0"]);
            for spot in set.chunks(2) {
                let texel = |picture: &image::RgbaImage| {
                    let x = (spot[0] * picture.width() as f32) as u32;
                    let y = (spot[1] * picture.height() as f32) as u32;
                    picture
                        .get_pixel(x.min(picture.width() - 1), y.min(picture.height() - 1))
                        .0
                };
                found.push((name.clone(), texel(&colour), texel(&orm)));
            }
        }
        found
    }

    /// The names of the materials of a GLB, and those of the materials of each of its primitives.
    fn materials(&self, file: &str) -> (Vec<String>, Vec<Vec<String>>) {
        let (json, _) = glb(&self.at(file));
        let names = json["materials"].as_array().unwrap().iter();
        let names: Vec<String> = names
            .map(|it| it["name"].as_str().unwrap().to_owned())
            .collect();
        let meshes = json["meshes"].as_array().unwrap().iter().map(|mesh| {
            let primitives = mesh["primitives"].as_array().unwrap().iter();
            let material = |it: &Value| names[it["material"].as_u64().unwrap() as usize].clone();
            primitives.map(material).collect()
        });
        let meshes = meshes.collect();
        (names, meshes)
    }
}

/// Its JSON and its binary data.
fn glb(path: &Path) -> (Value, Vec<u8>) {
    let bytes = fs::read(path).unwrap();
    let length = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let json_length = length(12);
    let json = serde_json::from_slice(&bytes[20..20 + json_length]).unwrap();
    let binary = 20 + json_length;
    (
        json,
        bytes[binary + 8..binary + 8 + length(binary)].to_vec(),
    )
}

/// A picture that is not one colour, for what is painted to depend on where it is read.
fn gradient(colour: [u8; 3]) -> Vec<u8> {
    let picture = image::RgbImage::from_fn(16, 16, |x, y| {
        let [r, g, b] = colour;
        image::Rgb([
            r.saturating_add(x as u8 * 3),
            g.saturating_add(y as u8 * 3),
            b,
        ])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

#[track_caller]
fn ended(output: &Output, code: i32) {
    let said = text(&output.stderr);
    let found = text(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{said}\n{found}");
}

#[test]
fn each_setting_of_the_picture_writes_the_same_pictures() {
    let project = Project::new();
    ended(&project.run(&["export", "crate.kasset"]), 0);
    let output = project.run(&[
        "export",
        "crate.kasset",
        "--set",
        "lid=true",
        "--to",
        "lid.glb",
    ]);
    ended(&output, 0);
    assert_eq!(text(&output.stderr), "");

    let pictures = project.images("crate.glb");
    assert_eq!(pictures.len(), 3);
    assert_eq!(project.images("lid.glb"), pictures);
    // Nothing is seen through: the colour has no alpha.
    let colour = image::load_from_memory(&pictures[0]).unwrap();
    assert_eq!(colour.color(), image::ColorType::Rgb8);
    let (json, _) = glb(&project.at("crate.glb"));
    assert_eq!(json["materials"].as_array().unwrap().len(), 1, "{json:#}");
    assert_eq!(json["materials"][0]["name"], "crate");
    for mesh in json["meshes"].as_array().unwrap() {
        let primitives = mesh["primitives"].as_array().unwrap();
        assert_eq!(primitives.len(), 1, "{mesh:#}");
        let sets = &primitives[0]["attributes"];
        assert!(
            sets["TEXCOORD_2"].is_u64() && sets["TEXCOORD_3"].is_null(),
            "{sets:#}"
        );
    }

    // Another setting has a picture of its own, and it is said.
    let output = project.run(&[
        "export",
        "crate.kasset",
        "--set",
        "width=0.7",
        "--to",
        "wide.glb",
    ]);
    ended(&output, 0);
    let said = "crate (width=0.7) is not among picture.settings: it has a picture of its own";
    assert!(
        text(&output.stderr).contains(said),
        "{}",
        text(&output.stderr)
    );
    assert_ne!(project.images("wide.glb"), pictures);
}

#[test]
fn a_picture_that_only_another_setting_reads_makes_the_export_late() {
    let project = Project::new();
    ended(&project.run(&["export", "crate.kasset"]), 0);
    let check = || {
        let output = project.run(&["export", "--all", "--check", "--json"]);
        let state = document(&output)["exports"][0]["state"].clone();
        (output.status.code(), state)
    };
    assert_eq!(check(), (Some(0), Value::from("up_to_date")));
    project.put("pine.png", gradient([20, 40, 60]));
    assert_eq!(check(), (Some(1), Value::from("out_of_date")));
}

/// A frame of oak, glazed as written and bare in the other setting that shares its picture.
const WINDOW: &str = r##"
local oak = ka.material("oak", { texture = { color = "./oak.png" } })
return ka.model({
	version = 1,
	settings = { ka.switch("glazed", true) },
	picture = { density = 100, settings = { { glazed = false } } },
	make = function(s)
		local shapes = { ka.box(1, 1, 0.1):paint(oak) }
		if s.glazed then
			local glass = ka.material("glass", { tint = "#88aacc", opacity = 0.5 })
			shapes[2] = ka.box(0.8, 0.8, 0.01):move(0, 0, 0.1):paint(glass)
		end
		return ka.part("window", shapes)
	end,
})
"##;

/// A picture whose alpha is `alpha` all over.
fn see_through(colour: [u8; 3], alpha: u8) -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(16, 16, |x, _| {
        let [r, g, b] = colour;
        image::Rgba([r.saturating_add(x as u8 * 3), g, b, alpha])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// What `alphaMode` and `alphaCutoff` a material of a GLB says.
fn alpha_of(json: &Value, name: &str) -> (Value, Value) {
    let materials = json["materials"].as_array().unwrap();
    let material = materials.iter().find(|it| it["name"] == name);
    let material = material.unwrap_or_else(|| panic!("no material {name}: {json:#}"));
    (
        material["alphaMode"].clone(),
        material["alphaCutoff"].clone(),
    )
}

/// The pictures that each material of a GLB reads: colour, normals, occlusion.
fn read_by(json: &Value) -> Vec<[Value; 3]> {
    let materials = json["materials"].as_array().unwrap().iter();
    let read = materials.map(|it| {
        [
            it["pbrMetallicRoughness"]["baseColorTexture"]["index"].clone(),
            it["normalTexture"]["index"].clone(),
            it["occlusionTexture"]["index"].clone(),
        ]
    });
    read.collect()
}

#[test]
fn a_material_seen_through_keeps_its_own() {
    let project = Project::new();
    project.put("window.kasset", WINDOW);
    let output = project.run(&["export", "window.kasset"]);
    ended(&output, 0);
    let (names, meshes) = project.materials("window.glb");
    assert_eq!(names, ["window", "window - seen through"]);
    assert_eq!(meshes, [["window", "window - seen through"]]);
    let (json, _) = glb(&project.at("window.glb"));
    assert_eq!(alpha_of(&json, "window"), (Value::Null, Value::Null));
    assert_eq!(
        alpha_of(&json, "window - seen through"),
        (Value::from("BLEND"), Value::Null)
    );
    // The same pictures, the opacity in the alpha of the colour.
    let read = read_by(&json);
    assert!(read[0][0].is_u64(), "{json:#}");
    assert_eq!(read[0], read[1]);
    let pictures = project.images("window.glb");
    assert_eq!(pictures.len(), 3);
    let points = project.under_each("window.glb");
    assert!(points.iter().any(|(name, ..)| name == "window"));
    for (name, colour, _) in &points {
        let wanted = if name == "window" { 255 } else { 128 };
        assert_eq!(colour[3], wanted, "{name}: {colour:?}");
    }

    // A setting without the glass wears the same pictures, with the same materials.
    let output = project.run(&[
        "export",
        "window.kasset",
        "--set",
        "glazed=false",
        "--to",
        "bare.glb",
    ]);
    ended(&output, 0);
    assert_eq!(project.images("bare.glb"), pictures);
    let (bare, meshes) = project.materials("bare.glb");
    assert_eq!(bare, names);
    assert_eq!(meshes, [["window"]]);

    // An FBX has a slot for each, and the same files beside it in every setting.
    for (setting, file) in [("glazed=true", "window.fbx"), ("glazed=false", "bare.fbx")] {
        let output = project.run(&["export", "window.kasset", "--set", setting, "--to", file]);
        ended(&output, 0);
    }
    assert!(project.files("window_textures") == project.files("bare_textures"));
    let fbx = project.read("window.fbx");
    let names: Vec<&str> = fbx.materials.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["window", "window - seen through"]);
    assert_eq!(fbx.materials[1].transparency, Transparency::Blend);
    let slots: Vec<usize> = fbx.meshes.iter().map(|it| it.surfaces.len()).collect();
    assert_eq!(slots, [2]);
}

/// A board of oak with a leaf on it, cut out by the alpha of its picture.
const LEAF: &str = r##"
local oak = ka.material("oak", { texture = { color = "./oak.png" } })
local leaf = ka.material("leaf", { texture = { color = "./leaf.png" }, cutout = 0.5 })
return ka.model({
	version = 1,
	picture = { density = 100 },
	make = function()
		return ka.part("board", {
			ka.box(1, 0.02, 0.5):paint(oak),
			ka.box(0.2, 0.01, 0.2):move(0, 0.02, 0):paint(leaf),
		})
	end,
})
"##;

#[test]
fn a_material_cut_out_keeps_its_own() {
    let project = Project::new();
    project.put("board.kasset", LEAF);
    project.put("leaf.png", see_through([40, 160, 40], 77));
    let output = project.run(&["export", "board.kasset"]);
    ended(&output, 0);
    let (names, meshes) = project.materials("board.glb");
    assert_eq!(names, ["board", "board - cut out 0.5"]);
    assert_eq!(meshes, [["board", "board - cut out 0.5"]]);
    let (json, _) = glb(&project.at("board.glb"));
    assert_eq!(
        alpha_of(&json, "board - cut out 0.5"),
        (Value::from("MASK"), Value::from(0.5))
    );
    let read = read_by(&json);
    assert_eq!(read[0], read[1]);
    assert_eq!(project.images("board.glb").len(), 3);
    for (name, colour, _) in project.under_each("board.glb") {
        match name.as_str() {
            "board" => assert_eq!(colour[3], 255, "{colour:?}"),
            _ => assert!(colour[3].abs_diff(77) <= 1, "{name}: {colour:?}"),
        }
    }

    // Kassets reads the threshold again in an FBX. The board wears the colour without its alpha.
    let output = project.run(&["export", "board.kasset", "--to", "board.fbx"]);
    ended(&output, 0);
    let fbx = project.read("board.fbx");
    let drawn: Vec<Transparency> = fbx.materials.iter().map(|it| it.transparency).collect();
    assert_eq!(drawn, [Transparency::Opaque, Transparency::Cutout(0.5)]);
    let colour = |at: usize| fbx.materials[at].base_color_map.as_ref().unwrap().texture;
    assert_ne!(colour(0), colour(1));
}

/// Leaves cut out by two thresholds, the higher first, and a third at the threshold of one of them.
const LEAVES: &str = r##"
local oak = ka.material("oak", { texture = { color = "./oak.png" } })
local high = ka.material("high", { texture = { color = "./leaf.png" }, cutout = 0.6 })
local low = ka.material("low", { texture = { color = "./leaf.png" }, cutout = 0.3 })
local other = ka.material("other", { texture = { color = "./pine.png" }, cutout = 0.3 })
return ka.model({
	version = 1,
	picture = { density = 100 },
	make = function()
		return ka.part("board", {
			ka.box(1, 0.02, 0.5):paint(oak),
			ka.box(0.2, 0.01, 0.2):move(-0.3, 0.02, 0):paint(high),
			ka.box(0.2, 0.01, 0.2):move(0, 0.02, 0):paint(low),
			ka.box(0.2, 0.01, 0.2):move(0.3, 0.02, 0):paint(other),
		})
	end,
})
"##;

#[test]
fn two_thresholds_are_two_materials() {
    let project = Project::new();
    project.put("board.kasset", LEAVES);
    project.put("leaf.png", see_through([40, 160, 40], 200));
    project.put("pine.png", see_through([200, 180, 120], 120));
    let output = project.run(&["export", "board.kasset"]);
    ended(&output, 0);
    let (names, meshes) = project.materials("board.glb");
    let wanted = ["board", "board - cut out 0.3", "board - cut out 0.6"];
    assert_eq!(names, wanted);
    assert_eq!(meshes, [wanted]);
    let (json, _) = glb(&project.at("board.glb"));
    for (name, cutoff) in [(wanted[1], 0.3), (wanted[2], 0.6)] {
        let (mode, at) = alpha_of(&json, name);
        assert_eq!(mode, "MASK");
        assert!((at.as_f64().unwrap() - cutoff).abs() < 1e-6, "{name}: {at}");
    }
    let read = read_by(&json);
    assert!(read.iter().all(|it| *it == read[0]), "{read:?}");
    assert_eq!(project.images("board.glb").len(), 3);
}

/// Each corner of each triangle of each part, in their order: the part, its place and its sets.
fn corners(model: &Model) -> Vec<(String, Vec3, Vec<Vec2>)> {
    let mut corners = Vec::new();
    for part in &model.parts {
        let Some(mesh) = part.mesh else {
            continue;
        };
        for surface in &model.meshes[mesh].surfaces {
            for &at in surface.triangles.iter().flatten() {
                let at = at as usize;
                let sets = surface.uv_sets.iter().map(|set| set[at]).collect();
                corners.push((part.name.clone(), surface.positions[at], sets));
            }
        }
    }
    corners
}

/// What a picture of a material is, wherever it is kept: its bytes, the channel read, and how it lies.
type Worn = (Vec<u8>, Channel, usize, Affine2, [Wrap; 2]);

/// The pictures of a material, by role: colour, normals, occlusion, roughness, metal.
fn worn(model: &Model, material: &Material) -> Vec<Option<Worn>> {
    let maps = [
        &material.base_color_map,
        &material.normal_map,
        &material.occlusion_map,
        &material.roughness_map,
        &material.metallic_map,
    ];
    let worn = maps.into_iter().map(|map| {
        let map = map.as_ref()?;
        let bytes = match &model.textures[map.texture].source {
            TextureSource::Embedded(bytes) => bytes.to_vec(),
            TextureSource::File(path) => fs::read(path).unwrap(),
            TextureSource::Missing(name) => panic!("{name} is missing"),
        };
        Some((bytes, map.channel, map.uv_set, map.uv_transform, map.wrap))
    });
    worn.collect()
}

impl Project {
    /// A file of the project, read again as Kassets reads any.
    fn read(&self, file: &str) -> Model {
        let folder = Folder::open(self.folder.path()).unwrap();
        let path = folder.root().join(file);
        let reading = read_model(&folder, &path, &Limits::default()).unwrap();
        assert_eq!(reading.findings, [], "{file}");
        reading.model
    }

    /// The files of a folder of the project, by their names, sorted.
    fn files(&self, folder: &str) -> Vec<(String, Vec<u8>)> {
        let entries = fs::read_dir(self.at(folder)).unwrap();
        let mut files: Vec<_> = entries
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().to_string_lossy().into_owned();
                (name, fs::read(entry.path()).unwrap())
            })
            .collect();
        files.sort();
        files
    }
}

#[test]
fn an_fbx_has_the_three_sets() {
    let project = Project::new();
    ended(
        &project.run(&["export", "crate.kasset", "--to", "crate.glb"]),
        0,
    );
    ended(
        &project.run(&["export", "crate.kasset", "--to", "crate.fbx"]),
        0,
    );
    let (glb, fbx) = (project.read("crate.glb"), project.read("crate.fbx"));
    assert!(!fbx.meshes.is_empty());
    for mesh in &fbx.meshes {
        assert_eq!(mesh.surfaces.len(), 1, "{}", mesh.name);
        assert_eq!(mesh.surfaces[0].uv_sets.len(), 3, "{}", mesh.name);
    }
    // In the order of the GLB: the picture, the distances, the metres.
    let (here, there) = (corners(&glb), corners(&fbx));
    assert_eq!(here.len(), there.len());
    for ((part, place, sets), (as_part, as_place, as_sets)) in here.iter().zip(&there) {
        assert_eq!(part, as_part);
        assert!(
            place.abs_diff_eq(*as_place, 1e-5),
            "{place} is now {as_place}"
        );
        assert_eq!(sets.len(), as_sets.len(), "{part}");
        for (set, (one, other)) in sets.iter().zip(as_sets).enumerate() {
            assert!(
                one.abs_diff_eq(*other, 1e-6),
                "set {set}: {one} is now {other}"
            );
        }
    }
}

#[test]
fn an_fbx_of_one_picture_is_read_as_its_glb() {
    let project = Project::new();
    ended(
        &project.run(&["export", "crate.kasset", "--to", "crate.glb"]),
        0,
    );
    let output = project.run(&["export", "crate.kasset", "--to", "other.fbx"]);
    ended(&output, 0);
    let said = "the material \"crate\" has its occlusion, roughness and metal in the red, green and \
                blue of one picture";
    assert!(
        text(&output.stderr).contains(said),
        "{}",
        text(&output.stderr)
    );
    let (glb, fbx) = (project.read("crate.glb"), project.read("other.fbx"));

    // The same triangles, the same places.
    let place = |corners: Vec<(String, Vec3, Vec<Vec2>)>| -> Vec<(String, Vec3)> {
        corners
            .into_iter()
            .map(|(part, place, _)| (part, place))
            .collect()
    };
    let (here, there) = (place(corners(&glb)), place(corners(&fbx)));
    assert_eq!(here.len(), there.len());
    for ((part, one), (as_part, other)) in here.iter().zip(&there) {
        assert_eq!(part, as_part);
        assert!(one.abs_diff_eq(*other, 1e-5), "{one} is now {other}");
    }

    // One material, which wears the same pictures in the same way.
    assert_eq!(glb.materials.len(), 1);
    assert_eq!(fbx.materials.len(), 1);
    let (one, other) = (&glb.materials[0], &fbx.materials[0]);
    assert_eq!(one.name, other.name);
    let numbers = |it: &Material| {
        let [r, g, b] = it.base_color.to_array();
        [
            r,
            g,
            b,
            it.roughness,
            it.metallic,
            it.occlusion_strength,
            it.normal_scale,
        ]
    };
    let near = numbers(one)
        .iter()
        .zip(numbers(other))
        .all(|(a, b)| (a - b).abs() < 1e-6);
    assert!(near, "{:?} is now {:?}", numbers(one), numbers(other));
    let (pictures, as_pictures) = (worn(&glb, one), worn(&fbx, other));
    assert!(pictures.iter().all(Option::is_some));
    assert!(
        pictures == as_pictures,
        "another picture, or read another way"
    );

    // Beside it, each picture once, named by its content, and the distances of the GLB.
    let beside = project.files("other_textures");
    let mut wanted: Vec<Vec<u8>> = glb
        .textures
        .iter()
        .map(|texture| match &texture.source {
            TextureSource::Embedded(bytes) => bytes.to_vec(),
            other => panic!("{other:?}"),
        })
        .collect();
    wanted.extend(
        project
            .files("crate_textures")
            .into_iter()
            .map(|(_, bytes)| bytes),
    );
    wanted.sort();
    let mut found: Vec<Vec<u8>> = beside.iter().map(|(_, bytes)| bytes.clone()).collect();
    found.sort();
    assert!(
        found == wanted,
        "{:?}",
        beside.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
    assert_eq!(
        beside
            .iter()
            .filter(|(name, _)| name.ends_with("_distances.png"))
            .count(),
        1
    );
    assert!(
        project
            .files("crate_textures")
            .iter()
            .all(|it| beside.contains(it))
    );

    // Every setting that shares the picture writes the same files.
    let output = project.run(&[
        "export",
        "crate.kasset",
        "--set",
        "lid=true",
        "--to",
        "lid.fbx",
    ]);
    ended(&output, 0);
    assert!(project.files("lid_textures") == beside);
}

#[test]
fn without_a_picture_a_number_for_the_engine_is_said_and_not_written() {
    let project = Project::new();
    let plain = CRATE.replace(
        "\tpicture = { density = 100, settings = { { lid = true } } },\n",
        "",
    );
    project.put("plain.kasset", &plain);
    let numbered = plain.replace("\"./oak.png\" }", "\"./oak.png\" }, engine = 0.5");
    assert_ne!(numbered, plain);
    project.put("numbered.kasset", numbered);
    let output = project.run(&["export", "plain.kasset"]);
    ended(&output, 0);
    assert_eq!(text(&output.stderr), "");
    let output = project.run(&["export", "numbered.kasset"]);
    ended(&output, 0);
    let said = "a number for the engine is written in one picture only";
    assert!(
        text(&output.stderr).contains(said),
        "{}",
        text(&output.stderr)
    );
    let bytes = |file: &str| fs::read(project.at(file)).unwrap();
    assert_eq!(bytes("numbered.glb"), bytes("plain.glb"));
}

#[test]
fn inspect_and_export_say_that_the_density_is_halved() {
    let project = Project::new();
    let board = "local oak = ka.material('oak', { texture = { color = './oak.png' } })\n\
                 return ka.model({ version = 1, picture = { density = 512 }, make = function()\n\
                 \treturn ka.part('board', { ka.box(20, 0.02, 0.5):paint(oak) })\n\
                 end })\n";
    project.put("board.kasset", board);
    let said = "board: painted at 256 texels by metre, not 512: 8,192 is the most on a side";
    let output = project.run(&["inspect", "board.kasset"]);
    ended(&output, 0);
    assert!(
        text(&output.stdout).contains(said),
        "{}",
        text(&output.stdout)
    );
    let output = project.run(&["export", "board.kasset"]);
    ended(&output, 0);
    assert!(
        text(&output.stderr).contains(said),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn the_distances_are_a_picture_beside_the_glb() {
    let project = Project::new();
    let output = project.run(&["export", "crate.kasset", "--json"]);
    ended(&output, 0);
    let record = document(&output)["record"].as_str().unwrap().to_owned();
    let beside = |folder: &str| {
        let names = fs::read_dir(project.at(folder)).unwrap();
        let names = names.map(|it| it.unwrap().file_name().to_string_lossy().into_owned());
        names.collect::<Vec<_>>()
    };
    let names = beside("crate_textures");
    assert_eq!(names.len(), 1, "{names:?}");
    let name = &names[0];
    assert!(
        name.starts_with("crate-") && name.ends_with("_distances.png"),
        "{name}"
    );
    let path = format!("crate_textures/{name}");
    let picture = image::open(project.at(&path)).unwrap();
    assert_eq!(picture.color(), image::ColorType::Rgb8);
    // A plain picture that the GLB does not name: it looks right without it.
    assert_eq!(project.images("crate.glb").len(), 3);
    let record = fs::read_to_string(project.at(&record)).unwrap();
    assert!(record.contains(&path), "{record}");

    // Every setting that shares the picture has the same distances.
    let output = project.run(&[
        "export",
        "crate.kasset",
        "--set",
        "lid=true",
        "--to",
        "lid.glb",
    ]);
    ended(&output, 0);
    assert_eq!(beside("lid_textures"), names);
    let bytes = |path: &str| fs::read(project.at(path)).unwrap();
    assert_eq!(bytes(&format!("lid_textures/{name}")), bytes(&path));
}

/// A stool whose paint is red as written, and blue with a number for the engine in the other setting
/// that shares its picture.
const PAINTED: &str = r##"
return ka.model({
	version = 1,
	settings = { ka.choice("colour", "red", { "red", "blue" }) },
	picture = { density = 100, settings = { { colour = "blue" } } },
	make = function(s)
		local paint = if s.colour == "red"
			then ka.material("paint", { tint = "#cc2020" })
			else ka.material("paint", { tint = "#2020cc", engine = 0.25 })
		return ka.part("stool", { ka.box(0.5, 0.4, 0.5):paint(paint) })
	end,
})
"##;

#[test]
fn a_setting_that_changes_a_material_has_texels_of_its_own() {
    let project = Project::new();
    project.put("stool.kasset", PAINTED);
    ended(
        &project.run(&["export", "stool.kasset", "--to", "red.glb"]),
        0,
    );
    let output = project.run(&[
        "export",
        "stool.kasset",
        "--set",
        "colour=blue",
        "--to",
        "blue.glb",
    ]);
    ended(&output, 0);
    assert_eq!(project.images("red.glb"), project.images("blue.glb"));
    let red = project.under_points("red.glb");
    let blue = project.under_points("blue.glb");
    assert!(!red.is_empty() && !blue.is_empty());
    for (colour, orm) in red {
        assert!(colour[0] > 150 && colour[2] < 100, "{colour:?}");
        assert_eq!(orm[3], 255, "{orm:?}");
    }
    for (colour, orm) in blue {
        assert!(colour[2] > 150 && colour[0] < 100, "{colour:?}");
        assert_eq!(orm[3], 64, "{orm:?}");
    }
}

#[test]
fn a_variant_with_a_texture_and_a_pattern_moves_no_set() {
    let project = Project::new();
    fs::create_dir_all(project.at("kassets/variants")).unwrap();
    project.put(
        "kassets/variants/striped-1a2b.toml",
        "version = 1\nname = \"Striped\"\nmodel = \"crate.kasset\"\n\n[[change]]\n\
         on = { object = \"crate\" }\ntexture = { color = \"pine.png\" }\npattern = 0.25\n",
    );
    ended(
        &project.run(&["export", "crate.kasset", "--to", "plain.glb"]),
        0,
    );
    let output = project.run(&[
        "export",
        "crate.kasset",
        "--variant",
        "Striped",
        "--to",
        "striped.glb",
    ]);
    ended(&output, 0);
    let said = "what a variant changes in a material is not in one picture yet";
    assert!(
        text(&output.stderr).contains(said),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(project.images("striped.glb"), project.images("plain.glb"));
    assert_eq!(project.sets("striped.glb"), project.sets("plain.glb"));
}

/// An image of so many pixels, seen through by `alpha`.
fn sign_image(width: u32, height: u32, alpha: u8) -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([(x * 5) as u8, (y * 5) as u8, 90, alpha])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// A board of oak with the image `image` laid on it, 0.24 m wide. `picture` is what `ka.model` is
/// given of one picture.
fn signed_board(image: &str, picture: &str) -> String {
    format!(
        "local oak = ka.material('oak', {{ texture = {{ color = './oak.png' }} }})\n\
         return ka.model({{ version = 1, {picture}make = function()\n\
         \tlocal board = ka.box(1, 0.5, 0.02):paint(oak)\n\
         \tboard = board:sign('./{image}', {{ 0, 0, 0.01 }}, {{ 0, 0, 1 }}, 0.24)\n\
         \treturn ka.part('board', {{ board }})\n\
         end }})\n"
    )
}

/// The findings of a limit of that name that `ka validate` gives a model.
fn over(project: &Project, model: &str, name: &str) -> Vec<Value> {
    let output = project.run(&["validate", model, "--json"]);
    let findings = document(&output)["models"][0]["findings"].clone();
    let findings = findings.as_array().cloned().unwrap_or_default();
    let of_it = findings
        .into_iter()
        .filter(|it| it["limit"]["name"] == name);
    of_it.collect()
}

#[test]
fn a_sign_of_too_few_texels_is_said() {
    let project = Project::new();
    project.put("number.png", sign_image(24, 12, 255));
    project.put("large.png", sign_image(64, 48, 255));
    project.put("kassets.toml", "[limits]\nsign_texels = 32\n");
    for picture in ["", "picture = { density = 100 }, "] {
        project.put("small.kasset", signed_board("number.png", picture));
        project.put("large.kasset", signed_board("large.png", picture));
        let found = over(&project, "small.kasset", "sign_texels");
        assert_eq!(found.len(), 1, "{picture}: {found:#?}");
        assert_eq!(found[0]["limit"]["has"], 12, "{picture}");
        let said = found[0]["message"].as_str().unwrap();
        let words = "the sign \"number\" on the part \"board\" has 12 texels on its smaller side, 32 at least";
        assert!(said.contains(words), "{picture}: {said}");
        assert!(
            over(&project, "large.kasset", "sign_texels").is_empty(),
            "{picture}"
        );
    }
    // `density` does not look at a sign, which has the texels of its image.
    project.put("kassets.toml", "[limits]\ndensity = [90, 110]\n");
    project.put(
        "small.kasset",
        signed_board("number.png", "picture = { density = 100 }, "),
    );
    assert!(over(&project, "small.kasset", "density").is_empty());
}

#[test]
fn inspect_says_each_sign() {
    let project = Project::new();
    project.put("number.png", sign_image(24, 12, 255));
    for picture in ["", "picture = { density = 100 }, "] {
        project.put("board.kasset", signed_board("number.png", picture));
        let output = project.run(&["inspect", "board.kasset", "--json"]);
        ended(&output, 0);
        let signs = document(&output)["signs"].clone();
        let signs = signs.as_array().cloned().unwrap_or_default();
        assert_eq!(signs.len(), 1, "{picture}: {signs:#?}");
        let sign = &signs[0];
        assert_eq!(sign["part"], "board", "{picture}");
        assert_eq!(sign["image"], "number.png", "{picture}");
        let size = sign["size"].as_array().unwrap();
        let size = size
            .iter()
            .map(|it| it.as_f64().unwrap())
            .collect::<Vec<_>>();
        assert!(
            (size[0] - 0.24).abs() < 1e-4 && (size[1] - 0.12).abs() < 1e-4,
            "{size:?}"
        );
        assert_eq!(sign["texels"], serde_json::json!([24, 12]), "{picture}");
        let output = project.run(&["inspect", "board.kasset"]);
        let said = text(&output.stdout);
        assert!(
            said.contains("number.png") && said.contains("24 × 12"),
            "{said}"
        );
    }
}

/// In one picture, an image that is seen through shows what is under it: it is not said otherwise.
#[test]
fn the_alpha_of_a_sign_is_said_only_without_one_picture() {
    let project = Project::new();
    project.put("glassy.png", sign_image(24, 12, 128));
    let said = "its alpha is not looked at";
    for (picture, is_said) in [("", true), ("picture = { density = 100 }, ", false)] {
        project.put("board.kasset", signed_board("glassy.png", picture));
        let output = project.run(&["export", "board.kasset"]);
        ended(&output, 0);
        let stderr = text(&output.stderr);
        assert_eq!(stderr.contains(said), is_said, "{picture}: {stderr}");
    }
}

/// A crate of so many planks, which has none as written. `sharing` is what `picture.settings` is.
fn planks(sharing: &str) -> String {
    format!(
        "local wood = ka.material('wood', {{ tint = '#8a6a44' }})\n\
         return ka.model({{ version = 1,\n\
         \tsettings = {{ ka.whole('planks', 0, {{ min = 0, max = 6 }}) }},\n\
         \tpicture = {{ density = 128{sharing} }},\n\
         \tmake = function(s)\n\
         \t\tassert(s.planks > 0, 'a crate needs at least one plank')\n\
         \t\tlocal list = {{}}\n\
         \t\tfor i = 1, s.planks do\n\
         \t\t\ttable.insert(list, ka.box(0.6, 0.08, 0.4):move(0, i * 0.1, 0):paint(wood))\n\
         \t\tend\n\
         \t\treturn ka.part('crate', list)\n\
         \tend }})\n"
    )
}

#[test]
fn a_picture_of_its_own_does_not_need_the_script_as_written() {
    let project = Project::new();
    project.put("planks.kasset", planks(""));
    let export = |set: &str, to: &str| {
        let args = ["export", "planks.kasset", "--set", set, "--to", to];
        project.run(&args)
    };
    let output = export("planks=3", "three.glb");
    ended(&output, 0);
    let said = "planks (planks=3) is not among picture.settings: it has a picture of its own";
    let stderr = text(&output.stderr);
    assert!(stderr.contains(said), "{stderr}");
    assert!(!stderr.contains("no model"), "{stderr}");
    assert_eq!(project.images("three.glb").len(), 3);

    // The settings that share the picture still need each of its runs.
    project.put("planks.kasset", planks(", settings = { { planks = 2 } }"));
    let output = export("planks=2", "two.glb");
    ended(&output, 1);
    let said = "the script as written: no model";
    let stderr = text(&output.stderr);
    assert!(stderr.contains(said), "{stderr}");
    assert!(!project.at("two.glb").exists());
    ended(&export("planks=4", "four.glb"), 0);
}

/// A gate of one sheet, whose picture takes far more memory than the picture of its material.
const GATE: &str = r##"
local sheet = ka.material("sheet", { texture = { color = "./oak.png" }, pattern = 0.5 })
return ka.model({ version = 1, picture = { density = 64 },
	make = function(s) return ka.part("gate", { ka.box(6, 4, 0.1):paint(sheet) }) end })
"##;

/// What a picture of this size takes on a card, with its smaller levels.
fn on_card(mut width: u64, mut height: u64) -> u64 {
    let mut bytes = 4 * width * height;
    while width > 1 || height > 1 {
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
        bytes += 4 * width * height;
    }
    bytes
}

#[test]
fn the_memory_of_one_picture_is_said_before_the_export() {
    let project = Project::new();
    project.put("gate.kasset", GATE);
    let output = project.run(&["inspect", "gate.kasset", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    let side = |of: &str| found["picture"][of].as_u64().unwrap();
    let (width, height) = (side("width"), side("height"));
    // The colour, the normals, and the occlusion, roughness and metal.
    let textures = 3 * on_card(width, height);
    assert_eq!(found["memory_bytes"]["textures"], textures, "{found:#}");
    let output = project.run(&["inspect", "gate.kasset"]);
    let said = text(&output.stdout);
    assert!(said.contains("on the card in one picture"), "{said}");
}

#[test]
fn a_script_whose_picture_takes_too_much_memory_is_refused() {
    let project = Project::new();
    project.put("gate.kasset", GATE);
    project.put("kassets.toml", "[limits]\nmemory_mb = 2\n");
    let found = over(&project, "gate.kasset", "memory_mb");
    assert_eq!(found.len(), 1, "{found:#?}");
    let has = found[0]["limit"]["has"].as_f64().unwrap();
    assert!(has > 2.0, "{found:#?}");
    ended(&project.run(&["validate", "gate.kasset"]), 1);
}

#[test]
fn the_memory_said_for_a_script_is_the_one_of_its_export() {
    let project = Project::new();
    project.put("gate.kasset", GATE);
    ended(&project.run(&["export", "gate.kasset"]), 0);
    let memory = |model: &str| {
        let output = project.run(&["inspect", model, "--json"]);
        ended(&output, 0);
        document(&output)["memory_bytes"].clone()
    };
    let exported = memory("gate.glb");
    assert_eq!(memory("gate.kasset"), exported);
    let output = project.run(&["validate", "gate.kasset", "--json"]);
    ended(&output, 0);
    assert_eq!(document(&output)["models"][0]["memory_bytes"], exported);
}

/// A material that a sign lays in place of an image is left to the engine: it is beside the one of the
/// picture, with its own pictures, and its first set covers the whole of them.
#[test]
fn the_material_of_a_sign_is_kept_apart() {
    let project = Project::new();
    let cases = [
        ("", 3),
        (", { texture = { color = './pine.png' }, pattern = 0.5 }", 4),
    ];
    for (said, pictures) in cases {
        let board = format!(
            "local oak = ka.material('oak', {{ texture = {{ color = './oak.png' }} }})\n\
             local number = ka.material('number'{said})\n\
             return ka.model({{ version = 1, picture = {{ density = 100 }}, make = function()\n\
             \tlocal board = ka.box(1, 0.5, 0.02):paint(oak)\n\
             \tboard = board:sign(number, {{ 0, 0, 0.01 }}, {{ 0, 0, 1 }}, 0.2, {{ height = 0.1 }})\n\
             \treturn ka.part('board', {{ board }})\n\
             end }})\n"
        );
        project.put("board.kasset", board);
        ended(&project.run(&["export", "board.kasset"]), 0);
        assert_eq!(project.images("board.glb").len(), pictures, "{said}");
        let (names, worn) = project.materials("board.glb");
        assert_eq!(names, ["board", "number"], "{said}");
        assert_eq!(worn, [["board", "number"]], "{said}");

        let folder = Folder::open(project.folder.path()).unwrap();
        let read = read_model(&folder, &project.at("board.glb"), &Limits::default());
        let model = read.unwrap().model;
        let sign = &model.meshes[0].surfaces[1];
        let number = &model.materials[sign.material.unwrap()];
        assert_eq!(number.base_color_map.is_some(), pictures == 4, "{said}");
        let map = number.base_color_map.as_ref();
        let to_picture = map.map_or(Affine2::IDENTITY, |map| map.uv_transform);
        let extent = |spots: Vec<Vec2>| {
            let least = spots.iter().copied().reduce(Vec2::min).unwrap();
            let most = spots.iter().copied().reduce(Vec2::max).unwrap();
            (least, most)
        };
        let spots = sign.uv_sets[0].iter();
        let (least, most) = extent(spots.map(|it| to_picture.transform_point2(*it)).collect());
        assert!(least.abs_diff_eq(Vec2::ZERO, 1e-4), "{said}: {least}");
        assert!(most.abs_diff_eq(Vec2::ONE, 1e-4), "{said}: {most}");
        let (least, most) = extent(sign.uv_sets[2].clone());
        let size = most - least;
        // As the board under it: 2.04 m round, for a pattern to go round it a whole number of times.
        assert!(
            size.abs_diff_eq(Vec2::new(0.2 * 2.0 / 2.04, 0.1), 1e-4),
            "{said}: {size}"
        );
        // Its faces have their distances, as the others.
        let (least, most) = extent(sign.uv_sets[1].clone());
        assert!((most - least).min_element() > 0.0, "{said}");

        let output = project.run(&["inspect", "board.kasset", "--json"]);
        ended(&output, 0);
        let picture = document(&output)["picture"].clone();
        assert_eq!(picture["apart"], serde_json::json!(["number"]), "{said}");
        let islands = picture["islands"].as_array().unwrap();
        assert!(
            islands.iter().all(|it| it["material"] == "oak"),
            "{islands:#?}"
        );
        let output = project.run(&["inspect", "board.kasset"]);
        let told = text(&output.stdout);
        assert!(told.contains("apart      number"), "{told}");
    }
}
