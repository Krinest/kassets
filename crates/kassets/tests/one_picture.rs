//! The export of a script that asks for one picture: see `docs/one-picture.md`.

#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;
use std::process::Output;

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
        project.put("crate.luau", CRATE);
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
    ended(&project.run(&["export", "crate.luau"]), 0);
    let output = project.run(&[
        "export",
        "crate.luau",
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
        "crate.luau",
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
    ended(&project.run(&["export", "crate.luau"]), 0);
    let check = || {
        let output = project.run(&["export", "--all", "--check", "--json"]);
        let state = document(&output)["exports"][0]["state"].clone();
        (output.status.code(), state)
    };
    assert_eq!(check(), (Some(0), Value::from("up_to_date")));
    project.put("pine.png", gradient([20, 40, 60]));
    assert_eq!(check(), (Some(1), Value::from("out_of_date")));
}

#[test]
fn a_material_seen_through_is_refused() {
    let project = Project::new();
    let pane = "local glass = ka.material('glass', { tint = '#88aacc', opacity = 0.5 })\n\
                return ka.model({ version = 1, picture = { density = 100 }, make = function()\n\
                \treturn ka.part('pane', { ka.box(1, 1, 0.01):paint(glass) })\n\
                end })\n";
    project.put("pane.luau", pane);
    let output = project.run(&["export", "pane.luau"]);
    ended(&output, 1);
    let said = "the material \"glass\" is seen through: one picture does not hold it yet";
    assert!(
        text(&output.stderr).contains(said),
        "{}",
        text(&output.stderr)
    );
    assert!(!project.at("pane.glb").exists());
}

#[test]
fn an_fbx_says_that_it_does_not_hold_one_picture_yet() {
    let project = Project::new();
    let output = project.run(&["export", "crate.luau", "--to", "crate.fbx"]);
    ended(&output, 0);
    let said = "one picture is not written in an FBX yet";
    assert!(
        text(&output.stderr).contains(said),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn without_a_picture_a_number_for_the_engine_is_said_and_not_written() {
    let project = Project::new();
    let plain = CRATE.replace(
        "\tpicture = { density = 100, settings = { { lid = true } } },\n",
        "",
    );
    project.put("plain.luau", &plain);
    let numbered = plain.replace("\"./oak.png\" }", "\"./oak.png\" }, engine = 0.5");
    assert_ne!(numbered, plain);
    project.put("numbered.luau", numbered);
    let output = project.run(&["export", "plain.luau"]);
    ended(&output, 0);
    assert_eq!(text(&output.stderr), "");
    let output = project.run(&["export", "numbered.luau"]);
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
    project.put("board.luau", board);
    let said = "board: painted at 256 texels by metre, not 512: 8192 is the most on a side";
    let output = project.run(&["inspect", "board.luau"]);
    ended(&output, 0);
    assert!(
        text(&output.stdout).contains(said),
        "{}",
        text(&output.stdout)
    );
    let output = project.run(&["export", "board.luau"]);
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
    let output = project.run(&["export", "crate.luau", "--json"]);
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
        "crate.luau",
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
