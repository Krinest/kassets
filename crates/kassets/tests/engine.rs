//! `ka export --engine` through the real binary: the build that an adapter reads, whatever the engine.
//! Its format is in `docs/engine.md`.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::time::{Duration, SystemTime};

use kassets_core::glam::{Mat4, Quat, Vec3};
use kassets_core::unsaved::number_of;
use kassets_core::{Folder, Limits, Model, read_model};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, text};

/// A lamp whose arm goes to one side: its mirror is another one.
const LAMP: &str = "\
local steel = ka.material('steel', { tint = '#30383f', roughness = 0.5, metallic = 1 })
local glass = ka.material('glass', { tint = '#f0e8c0', roughness = 0.1 })
return ka.model({ version = 1, make = function()
	return ka.part('lamp', {
		ka.part('post', { ka.box(0.1, 3, 0.1):move(0, 1.5, 0):paint(steel) }),
		ka.part('head', { ka.box(0.6, 0.2, 0.3):move(0.3, 0, 0):paint(glass) }):turn('z', 20):move(0, 3.1, 0),
		ka.point('light', { role = 'socket' }):move(0.4, 3, 0),
		ka.volume('around', 1, 3, 1):move(0, 1.5, 0),
	})
end })
";

/// A yard, which draws its slab and places three lamps, one of them as in a mirror.
const YARD: &str = "\
local lamp = require('./parts/lamp.kasset')
local oak = ka.material('oak', { texture = { color = './textures/oak.png' }, pattern = 0.5 })
return ka.model({ version = 1, make = function()
	local one = lamp:make()
	return ka.part('yard', {
		ka.part('slab', { ka.box(8, 0.2, 4):move(0, 0.1, 0):paint(oak) }),
		one:move(-3, 0.2, 1):named('lamp_west', { id = 'lamp_left', label = 'By the door' }),
		one:turn('y', 180):move(3, 0.2, 1):named('lamp_east'),
		ka.part('corner', {
			one:mirror('z'):turn('y', 30):move(0, 0.2, -1):named('lamp_back'),
		}):turn('y', 45),
	})
end })
";

/// Two yards, one of them as in a mirror, and a lamp of its own.
const PLACE: &str = "\
local lamp = require('./parts/lamp.kasset')
local yard = require('./yard.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('place', {
		yard:make():named('south'),
		yard:make():mirror('x'):turn('y', 90):move(0, 0, 12):named('north'),
		lamp:make():move(9, 0, 0):named('alone'),
	})
end })
";

const BUILD: &str = "kassets/build";

struct Workshop {
    project: TempDir,
    home: TempDir,
}

impl Workshop {
    fn with(files: &[(&str, &str)]) -> Self {
        let workshop = Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        workshop.put("kassets.toml", "");
        workshop.put("textures/oak.png", picture([150, 100, 50]));
        for (name, content) in files {
            workshop.put(name, content);
        }
        workshop
    }

    fn new() -> Self {
        Self::with(&[
            ("parts/lamp.kasset", LAMP),
            ("yard.kasset", YARD),
            ("place.kasset", PLACE),
        ])
    }

    fn at(&self, name: &str) -> PathBuf {
        self.project.path().join(name)
    }

    fn put(&self, name: &str, content: impl AsRef<[u8]>) {
        let path = self.at(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let output = command(binary, self.project.path(), &self.home)
            .args(args)
            .output()
            .unwrap();
        println!("$ ka {}", args.join(" "));
        println!("{}{}", text(&output.stdout), text(&output.stderr));
        output
    }

    /// Builds these scripts, and gives what the command says of it.
    #[track_caller]
    fn builds(&self, scripts: &[&str]) -> Value {
        let output = self.run(&[&["export", "--engine", "--json"], scripts].concat());
        ended(&output, 0);
        document(&output)
    }

    /// What the command says when it builds nothing.
    #[track_caller]
    fn refuses(&self, scripts: &[&str], code: i32) -> String {
        let output = self.run(&[&["export", "--engine"], scripts].concat());
        ended(&output, code);
        text(&output.stderr)
    }

    fn json(&self, name: &str) -> Value {
        let text = fs::read_to_string(self.at(BUILD).join(name)).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn index(&self) -> Value {
        self.json("index.json")
    }

    /// The file of an output, by its identity.
    #[track_caller]
    fn output(&self, id: &str) -> Value {
        let index = self.index();
        let outputs = index["outputs"].as_array().unwrap();
        let found = outputs.iter().find(|it| it["id"] == id);
        let found = found.unwrap_or_else(|| panic!("no output {id}: {index:#}"));
        self.json(found["file"].as_str().unwrap())
    }

    /// All the files of the build, by their paths, with what they hold.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        files_of(&self.at(BUILD))
    }

    fn model(&self, path: &Path) -> Model {
        let folder = Folder::open(self.project.path()).unwrap();
        let read = read_model(&folder, path, &Limits::default());
        read.unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .model
    }

    /// The triangles of an output with all it places, as its description says where they are.
    fn put_together(&self, id: &str, at: Mat4, triangles: &mut Vec<[Vec3; 3]>) {
        let output = self.output(id);
        let model = output["model"].as_str();
        let model = model.map(|name| self.model(&self.at(BUILD).join(name)));
        let mut places: BTreeMap<&str, Mat4> = BTreeMap::new();
        for node in output["nodes"].as_array().unwrap() {
            let above = node["parent"].as_str().map_or(at, |parent| places[parent]);
            let here = above * place(node);
            places.insert(node["id"].as_str().unwrap(), here);
            if let Some(other) = node["output"].as_str() {
                self.put_together(other, here, triangles);
            }
            if node["kind"] == "part" && node["mesh"].is_object() {
                let model = model.as_ref().expect("it has a model");
                let path = node["mesh"]["node"].as_str().unwrap();
                let part = model.part_at(path).unwrap_or_else(|| panic!("no {path}"));
                let mesh = &model.meshes[model.parts[part].mesh.expect("it draws")];
                let worn = node["mesh"]["materials"].as_array().unwrap();
                assert_eq!(worn.len(), mesh.surfaces.len(), "{node:#}");
                triangles.extend(of_mesh(mesh, here));
            }
        }
    }
}

/// All the files of a folder, by their paths from it, with what they hold.
fn files_of(whole: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut next = vec![whole.to_owned()];
    while let Some(folder) = next.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                next.push(path);
            } else {
                let name = path.strip_prefix(whole).unwrap().to_str().unwrap();
                found.insert(name.to_owned(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

fn of_mesh(mesh: &kassets_core::model::Mesh, at: Mat4) -> Vec<[Vec3; 3]> {
    let all = mesh.surfaces.iter().flat_map(|surface| {
        let corner = move |index: u32| at.transform_point3(surface.positions[index as usize]);
        let triangles = surface.triangles.iter();
        triangles.map(move |triangle| triangle.map(corner))
    });
    all.collect()
}

fn numbers<const N: usize>(value: &Value) -> [f32; N] {
    let list = value.as_array().unwrap();
    assert_eq!(list.len(), N, "{value}");
    std::array::from_fn(|at| list[at].as_f64().unwrap() as f32)
}

/// Where a node is, from the one that holds it.
fn place(node: &Value) -> Mat4 {
    let size = Vec3::from_array(numbers(&node["scale"]));
    assert!(size.min_element() >= 0.0, "{node:#}");
    let turn = Quat::from_array(numbers(&node["rotation"]));
    let moved = Vec3::from_array(numbers(&node["position"]));
    Mat4::from_scale_rotation_translation(size, turn, moved)
}

fn picture(colour: [u8; 3]) -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(4, 4, image::Rgb(colour))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}

#[track_caller]
fn ended(output: &Output, code: i32) {
    let said = text(&output.stderr);
    let found = text(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{said}\n{found}");
}

/// This text of each thing of a list.
fn each<'a>(list: &'a Value, what: &str) -> Vec<&'a str> {
    let list = list.as_array().unwrap().iter();
    list.map(|it| it[what].as_str().unwrap()).collect()
}

fn node<'a>(output: &'a Value, id: &str) -> &'a Value {
    let nodes = output["nodes"].as_array().unwrap();
    let found = nodes.iter().find(|it| it["id"] == id);
    found.unwrap_or_else(|| panic!("no node {id}: {output:#}"))
}

#[test]
fn what_an_assembly_places_is_written_once_for_the_project() {
    let workshop = Workshop::new();
    workshop.builds(&["yard.kasset", "place.kasset"]);
    let index = workshop.index();
    assert_eq!(index["version"], 1);
    let found: BTreeSet<&str> = each(&index["outputs"], "id").into_iter().collect();
    let wanted = [
        "parts/lamp",
        "parts/lamp~mirrored",
        "place",
        "yard",
        "yard~mirrored",
    ];
    assert_eq!(found, BTreeSet::from(wanted));
    assert_eq!(index["outputs"].as_array().unwrap().len(), wanted.len());

    // The yard refers to its lamps, and holds nothing of them: neither a node, nor a mesh, nor a material.
    let yard = workshop.output("yard");
    let expected = [
        ("", "part"),
        ("slab", "part"),
        ("lamp_left", "occurrence"),
        ("lamp_east", "occurrence"),
        ("corner", "part"),
        ("corner/lamp_back", "occurrence"),
    ];
    let nodes = yard["nodes"].as_array().unwrap().iter();
    let nodes: Vec<_> = nodes
        .map(|it| (it["id"].as_str().unwrap(), it["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(nodes, expected);
    let left = node(&yard, "lamp_left");
    assert_eq!(left["output"], "parts/lamp");
    assert_eq!(left["name"], "lamp_west");
    assert_eq!(left["label"], "By the door");
    assert_eq!(left["position"], json!([-3, 0.2, 1]));
    assert_eq!(left["rotation"], json!([0, 0, 0, 1]));
    assert_eq!(left["scale"], json!([1, 1, 1]));
    let back = node(&yard, "corner/lamp_back");
    assert_eq!(back["output"], "parts/lamp~mirrored");
    let slab =
        json!({ "node": "yard/slab", "materials": ["oak"], "bounds": [-4, 0, -2, 4, 0.2, 2] });
    assert_eq!(node(&yard, "slab")["mesh"], slab);
    let model = workshop.model(&workshop.at(BUILD).join(yard["model"].as_str().unwrap()));
    assert_eq!(model.held_meshes().count(), 1);
    assert_eq!(model.materials.len(), 1);

    // Each material and each picture is there once.
    let materials = ["glass", "oak", "steel"];
    assert_eq!(each(&index["materials"], "id"), materials);
    assert_eq!(index["pictures"].as_array().unwrap().len(), 1);

    let lamp = workshop.output("parts/lamp");
    assert_eq!(lamp["name"], "lamp");
    assert_eq!(node(&lamp, "")["name"], "lamp");
    let light = node(&lamp, "light");
    assert_eq!(
        (&light["kind"], &light["role"]),
        (&json!("point"), &json!("socket"))
    );
    let around = node(&lamp, "around");
    assert_eq!(around["kind"], "volume");
    assert_eq!(around["role"], Value::Null);
    assert_eq!(around["box"], json!([1, 3, 1]));
}

#[test]
fn an_output_comes_after_what_it_places() {
    let workshop = Workshop::new();
    workshop.builds(&["place.kasset", "yard.kasset"]);
    let index = workshop.index();
    let mut seen = BTreeSet::new();
    for id in each(&index["outputs"], "id") {
        for node in workshop.output(id)["nodes"].as_array().unwrap() {
            if let Some(placed) = node["output"].as_str() {
                assert!(seen.contains(placed), "{id} comes before {placed}");
            }
        }
        seen.insert(id.to_owned());
    }
    let outputs = index["outputs"].as_array().unwrap();
    let of = |id: &str| outputs.iter().find(|it| it["id"] == id).unwrap();
    assert_eq!(of("yard")["asked"], "always");
    assert_eq!(of("yard")["needed_by"], json!(["place"]));
    assert_eq!(of("parts/lamp")["asked"], "needed");
    assert_eq!(of("place")["needed_by"], json!([]));
}

#[test]
fn the_outputs_put_together_are_the_model() {
    let workshop = Workshop::new();
    workshop.builds(&["place.kasset"]);
    let mut built = Vec::new();
    workshop.put_together("place", Mat4::IDENTITY, &mut built);

    ended(
        &workshop.run(&["export", "place.kasset", "--to", "place.glb"]),
        0,
    );
    let whole = workshop.model(&workshop.at("place.glb"));
    let shown = whole
        .parts
        .iter()
        .filter_map(|part| Some((part.mesh?, part.world)));
    let shown = shown.flat_map(|(mesh, world)| of_mesh(&whole.meshes[mesh], world));
    let shown: Vec<[Vec3; 3]> = shown.collect();
    assert_eq!(built.len(), shown.len());
    // The same corners, which turn the same way: a mirror that was lost would turn them the other one.
    for triangle in &shown {
        let is_it = |[a, b, c]: &[Vec3; 3]| {
            [[a, b, c], [b, c, a], [c, a, b]].iter().any(|turned| {
                let mut both = turned.iter().zip(triangle);
                both.all(|(one, other)| one.distance(*other) < 1e-3)
            })
        };
        let at = built.iter().position(is_it);
        built.swap_remove(at.unwrap_or_else(|| panic!("no {triangle:?}")));
    }
}

#[test]
fn an_assembly_inside_another_is_an_output() {
    let workshop = Workshop::new();
    workshop.builds(&["place.kasset"]);
    let place = workshop.output("place");
    // It draws nothing itself.
    assert_eq!(place["model"], Value::Null);
    let nodes = place["nodes"].as_array().unwrap().iter();
    let nodes: Vec<_> = nodes
        .map(|it| (it["id"].as_str().unwrap(), it["output"].as_str()))
        .collect();
    let expected = [
        ("", None),
        ("south", Some("yard")),
        ("north", Some("yard~mirrored")),
        ("alone", Some("parts/lamp")),
    ];
    assert_eq!(nodes, expected);
    // What is placed as in a mirror in a yard is not one any more in the mirror of that yard.
    let other = workshop.output("yard~mirrored");
    assert_eq!(node(&other, "corner/lamp_back")["output"], "parts/lamp");
    assert_eq!(node(&other, "lamp_left")["output"], "parts/lamp~mirrored");
}

#[test]
fn a_picture_that_changes_keeps_its_name() {
    let workshop = Workshop::new();
    workshop.builds(&["yard.kasset"]);
    let (before, files) = (workshop.index(), workshop.files());
    workshop.put("textures/oak.png", picture([10, 200, 30]));
    let said = workshop.builds(&["yard.kasset"]);
    let after = workshop.index();

    assert_eq!(before["materials"], after["materials"]);
    let (one, other) = (&before["pictures"][0], &after["pictures"][0]);
    assert_eq!((&one["id"], &one["file"]), (&other["id"], &other["file"]));
    assert_ne!(one["content"], other["content"]);
    assert_eq!(other["holds"], "color");
    let file = other["file"].as_str().unwrap();
    assert_eq!(file, "pictures/textures.oak.png");
    assert_eq!(workshop.files()[file], picture([10, 200, 30]));
    // No model says what is in its pictures.
    assert_eq!(said["written"], json!([file, "index.json"]));
    assert_eq!(workshop.files().len(), files.len());
}

#[test]
fn two_materials_of_one_identity_are_refused_in_the_project() {
    let of = |tint: &str| {
        format!(
            "local steel = ka.material('steel', {{ tint = '{tint}' }})\n\
             return ka.model({{ version = 1, make = function()\n\
             \treturn ka.part('box', {{ ka.box(1, 1, 1):paint(steel) }})\n\
             end }})\n"
        )
    };
    let (dark, light) = (of("#30383f"), of("#90989f"));
    let workshop = Workshop::with(&[("a.kasset", &dark), ("b.kasset", &light)]);
    let said = workshop.refuses(&["a.kasset", "b.kasset"], 1);
    for wanted in ["\"steel\"", "a.kasset:1", "b.kasset:1"] {
        assert!(said.contains(wanted), "{wanted}: {said}");
    }
    assert!(!workshop.at(BUILD).exists(), "nothing is written");
    // The same one in two scripts is one.
    workshop.put("b.kasset", &dark);
    workshop.builds(&["a.kasset", "b.kasset"]);
    assert_eq!(each(&workshop.index()["materials"], "id"), ["steel"]);
}

/// A block that is its own mirror, and a row that places it in one.
const BLOCK: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('block', { ka.box(1, 1, 1), ka.point('top'):move(0, 1, 0) })
end })
";
const ROW: &str = "\
local block = require('./block.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('row', { block:make():mirror('x'):move(2, 0, 0):named('one') })
end })
";

#[test]
fn the_same_project_gives_the_same_bytes() {
    let files = [
        ("parts/lamp.kasset", LAMP),
        ("yard.kasset", YARD),
        ("place.kasset", PLACE),
        ("block.kasset", BLOCK),
        ("row.kasset", ROW),
    ];
    let (one, other) = (Workshop::with(&files), Workshop::with(&files));
    // The block of the row, made from its mirror, comes before the one that is asked for.
    one.builds(&["yard.kasset", "place.kasset", "row.kasset", "block.kasset"]);
    // Neither the order of the command nor what was built before counts.
    other.builds(&["parts/lamp.kasset"]);
    other.builds(&["block.kasset", "place.kasset", "row.kasset", "yard.kasset"]);
    let (one_files, other_files) = (one.files(), other.files());
    let names = |files: &BTreeMap<String, Vec<u8>>| files.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&one_files), names(&other_files));
    assert!(one_files.contains_key("outputs/block.json"));
    // Nothing of the machine: neither the whole temporary paths, nor their last steps.
    let mut machine: Vec<String> = Vec::new();
    for folder in [one.project.path(), one.home.path()] {
        machine.push(folder.to_str().unwrap().to_owned());
        machine.push(folder.file_name().unwrap().to_str().unwrap().to_owned());
    }
    for (name, bytes) in &one_files {
        assert!(*bytes == other_files[name], "{name}");
        for found in &machine {
            let mut places = bytes.windows(found.len());
            assert!(!places.any(|it| it == found.as_bytes()), "{name}: {found}");
        }
    }
}

#[test]
fn two_builds_at_once_are_the_build_of_one() {
    let (both, alone) = (Workshop::new(), Workshop::new());
    alone.builds(&["place.kasset"]);
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let started: Vec<Child> = (0..2)
        .map(|_| {
            let mut export = command(binary, both.project.path(), &both.home);
            export.args(["export", "--engine", "place.kasset"]);
            export.stdout(Stdio::piped()).stderr(Stdio::piped());
            export.spawn().unwrap()
        })
        .collect();
    for child in started {
        ended(&child.wait_with_output().unwrap(), 0);
    }
    assert_eq!(both.files(), alone.files());
}

#[test]
fn what_did_not_change_is_not_written() {
    let workshop = Workshop::new();
    let first = workshop.builds(&["yard.kasset"]);
    let written: BTreeSet<&str> = strings(&first["written"]).into_iter().collect();
    let files = workshop.files();
    assert_eq!(written, files.keys().map(String::as_str).collect());
    // The date of before is still there after.
    let long_ago = SystemTime::now() - Duration::from_secs(3_600);
    let date = |name: &str| {
        let about = fs::metadata(workshop.at(BUILD).join(name)).unwrap();
        about.modified().unwrap()
    };
    let make_old = || {
        for name in files.keys() {
            let file = File::options()
                .write(true)
                .open(workshop.at(BUILD).join(name));
            file.unwrap().set_modified(long_ago).unwrap();
        }
    };
    make_old();
    let old = date("index.json");
    let second = workshop.builds(&["yard.kasset"]);
    assert_eq!(second["written"], json!([]));
    assert_eq!(second["removed"], json!([]));
    assert!(files.keys().all(|name| date(name) == old));
    assert_eq!(workshop.files(), files);

    // Another slab, and what its description says of its size: the lamps are not written again.
    workshop.put("yard.kasset", YARD.replace("ka.box(8,", "ka.box(9,"));
    let third = workshop.builds(&["yard.kasset"]);
    let of_yard = ["models/yard.fbx", "outputs/yard.json", "index.json"];
    assert_eq!(third["written"], json!(of_yard));
    assert!(date("models/parts.lamp.fbx") == old);
}

fn strings(list: &Value) -> Vec<&str> {
    let list = list.as_array().unwrap().iter();
    list.map(|it| it.as_str().unwrap()).collect()
}

#[test]
fn a_build_says_that_it_is_not_kept_and_what_its_files_hold() {
    let workshop = Workshop::new();
    workshop.builds(&["yard.kasset"]);
    let ignored = text(&workshop.files()[".gitignore"]);
    assert!(ignored.lines().any(|line| line == "*"), "{ignored}");
    workshop.builds(&["place.kasset"]);
    let index = workshop.index();
    let files = workshop.files();
    let place = index["outputs"].as_array().unwrap().last().unwrap();
    // Without a model, its number is that of its description alone.
    let described = text(&files[place["file"].as_str().unwrap()]);
    assert_eq!(place["content"], number_of(&described));
}

#[test]
fn a_mirror_that_changes_nothing_is_the_same_output() {
    let script = "\
local block = ka.model({ id = 'block', version = 1, make = function()
	return ka.part('block', { ka.box(1, 1, 1), ka.point('top'):move(0, 1, 0) })
end })
return ka.model({ version = 1, make = function()
	return ka.part('row', {
		block:make():mirror('x'):move(2, 0, 0):named('one'),
		block:make():named('two'),
	})
end })
";
    let workshop = Workshop::with(&[("row.kasset", script)]);
    workshop.builds(&["row.kasset"]);
    assert_eq!(each(&workshop.index()["outputs"], "id"), ["block", "row"]);
}

#[test]
fn two_models_of_one_key_that_are_not_the_same_are_refused() {
    let script = |high: &str| {
        format!(
            "local one = ka.model({{ version = 1, make = function()\n\
             \treturn ka.part('bulb', {{ ka.box(1, 1, 1) }})\n\
             end }})\n\
             local other = ka.model({{ version = 1, make = function()\n\
             \treturn ka.part('bulb', {{ ka.box(1, {high}, 1) }})\n\
             end }})\n\
             return ka.model({{ version = 1, make = function()\n\
             \treturn ka.part('row', {{\n\
             \t\tone:make():named('a'),\n\
             \t\tother:make():named('b'),\n\
             \t}})\n\
             end }})\n"
        )
    };
    let workshop = Workshop::with(&[("row.kasset", &script("2"))]);
    let said = workshop.refuses(&["row.kasset"], 1);
    for wanted in ["\"row:bulb\"", "row.kasset:1", "row.kasset:4"] {
        assert!(said.contains(wanted), "{wanted}: {said}");
    }
    workshop.put("row.kasset", script("1"));
    workshop.builds(&["row.kasset"]);
    let index = workshop.index();
    assert_eq!(each(&index["outputs"], "id"), ["row:bulb", "row"]);
}

#[test]
fn the_movements_of_a_model_are_in_its_own_output() {
    let gate = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 2 }) },
	make = function(s)
		local leaf = ka.part('leaf', { ka.box(1, 2, 0.05):move(0.5, 1, 0) }, { id = 'wing' })
		return ka.part('gate', { ka.part('post', { ka.box(0.1, 2, 0.1) }), leaf:turn('y', -s.open) })
	end,
})
";
    let yard = "\
local gate = require('./gate.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { gate:make(), gate:make():mirror('x'):named('other') })
end })
";
    let workshop = Workshop::with(&[("gate.kasset", gate), ("yard.kasset", yard)]);
    workshop.builds(&["yard.kasset"]);
    let open = json!([{ "name": "open", "seconds": 2, "clip": "open", "nodes": ["wing"] }]);
    for id in ["gate", "gate~mirrored"] {
        let output = workshop.output(id);
        assert_eq!(output["movements"], open);
        let model = workshop.at(BUILD).join(output["model"].as_str().unwrap());
        let bytes = fs::read(model).unwrap();
        let stack = b"open\0\x01AnimStack";
        assert!(bytes.windows(stack.len()).any(|it| it == stack), "{id}");
    }
    assert_eq!(workshop.output("yard")["movements"], json!([]));
}

#[test]
fn the_second_of_two_parts_of_one_name_says_its_name_in_the_fbx() {
    let gate = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
	make = function(s)
		local leaf = ka.part('leaf', { ka.box(1, 2, 0.05):move(0.5, 1, 0) })
		return ka.part('gate', { leaf, leaf:turn('y', s.open):move(2, 0, 0) })
	end,
})
";
    let workshop = Workshop::with(&[("gate.kasset", gate)]);
    workshop.builds(&["gate.kasset"]);
    let output = workshop.output("gate");
    let (first, second) = (node(&output, "leaf"), node(&output, "leaf#2"));
    assert_eq!(
        (&first["name"], &second["name"]),
        (&json!("leaf"), &json!("leaf"))
    );
    assert!(first.get("fbx_name").is_none(), "{first:#}");
    assert_eq!(second["fbx_name"], "leaf#2");
    assert_eq!(second["mesh"]["node"], "gate/leaf#2");
    assert_eq!(output["movements"][0]["nodes"], json!(["leaf#2"]));
    let model = workshop.at(BUILD).join(output["model"].as_str().unwrap());
    let bytes = fs::read(model).unwrap();
    let named = b"leaf#2\0\x01Model";
    assert!(bytes.windows(named.len()).any(|it| it == named));
}

/// The build that the tests of the package for Unity read is one that Kassets makes: a field that has
/// another name on one side alone is seen here, or there.
#[test]
fn the_build_of_the_tests_is_the_one_that_kassets_makes() {
    is_the_one_of_the_tests("made", &["project"], "build");
}

/// The same of those that have pieces: another way to break shapes is seen here.
#[test]
fn the_builds_of_the_tests_with_pieces_are_those_that_kassets_makes() {
    is_the_one_of_the_tests("broken", &["project"], "build");
    is_the_one_of_the_tests("broken", &["project", "second/project"], "second/build");
}

/// The same of the ropes: the package for Unity reads them from a build that nobody writes by hand.
#[test]
fn the_build_of_the_tests_with_ropes_is_the_one_that_kassets_makes() {
    is_the_one_of_the_tests("tied", &["project"], "build");
}

/// `projects` are put one over the other. All are in a folder that `make.sh` knows by that name.
fn is_the_one_of_the_tests(name: &str, projects: &[&str], build: &str) {
    let made = Path::new(env!("CARGO_MANIFEST_DIR"));
    let made = made
        .join("../../adapters/unity/Tests/Editor/Data~")
        .join(name);
    let workshop = Workshop {
        project: TempDir::new().unwrap(),
        home: TempDir::new().unwrap(),
    };
    for project in projects {
        for (name, content) in files_of(&made.join(project)) {
            workshop.put(&name, content);
        }
    }
    let output = workshop.run(&["export", "--all", "--engine", "--trust"]);
    ended(&output, 0);

    let mut now = workshop.files();
    // It would keep the build out of Git.
    now.remove(".gitignore");
    let mut kept = files_of(&made.join(build));
    for files in [&mut now, &mut kept] {
        if let Some(index) = files.get_mut("index.json") {
            // The next version makes the same build.
            let lines = text(index);
            let lines = lines.lines().filter(|it| !it.contains("\"made_by\":"));
            *index = lines.collect::<Vec<_>>().join("\n").into_bytes();
        }
    }
    let names: BTreeSet<&String> = now.keys().chain(kept.keys()).collect();
    let differing = names.into_iter().filter(|&it| now.get(it) != kept.get(it));
    let differing: Vec<&String> = differing.collect();
    assert!(
        differing.is_empty(),
        "the build that the package for Unity is tested on is not the one that Kassets makes: {differing:?}. \
         Write it again, and look at what changed: KA=<kassets> 'adapters/unity/Tests/Editor/Data~/make.sh' {name}"
    );
}

#[test]
fn a_build_takes_no_folder_of_others() {
    let workshop = Workshop::new();
    workshop.put("kassets/build/mine.txt", "mine");
    let said = workshop.refuses(&["yard.kasset"], 2);
    assert!(said.contains(BUILD), "{said}");
    assert_eq!(workshop.files().len(), 1);
    fs::remove_file(workshop.at("kassets/build/mine.txt")).unwrap();

    // Once it is one of a build, what is not of the build stays there.
    workshop.builds(&["place.kasset"]);
    workshop.put("kassets/build/outputs/mine.txt", "mine");
    let said = workshop.builds(&["parts/lamp.kasset"]);
    let gone = strings(&said["removed"]);
    assert!(gone.contains(&"outputs/yard.json"), "{gone:?}");
    assert!(gone.contains(&"models/yard.fbx"), "{gone:?}");
    let left = workshop.files();
    let left: Vec<&str> = left.keys().map(String::as_str).collect();
    let expected = [
        ".gitignore",
        "index.json",
        "models/parts.lamp.fbx",
        "outputs/mine.txt",
        "outputs/parts.lamp.json",
    ];
    assert_eq!(left, expected);
}

#[test]
fn the_index_of_a_build_leads_nowhere_else() {
    let workshop = Workshop::new();
    workshop.builds(&["parts/lamp.kasset"]);
    workshop.put("outputs/kept.json", "kept");
    let files = [
        "../../outputs/kept.json",
        "/etc/hostname",
        "outputs/../../../yard.kasset",
    ];
    let outputs = files.map(|file| json!({ "id": file, "file": file }));
    let index = json!({ "version": 1, "outputs": outputs, "pictures": [] });
    workshop.put("kassets/build/index.json", index.to_string());
    let said = workshop.builds(&["parts/lamp.kasset"]);
    assert_eq!(said["removed"], json!([]));
    assert!(workshop.at("outputs/kept.json").exists());
    assert!(workshop.at("yard.kasset").exists());
}

#[test]
fn the_project_says_where_its_build_goes() {
    let workshop = Workshop::new();
    workshop.put("kassets.toml", "[engine]\nto = \"out/engine\"\n");
    let said = workshop.builds(&["yard.kasset"]);
    assert_eq!(said["folder"], "out/engine");
    assert!(workshop.at("out/engine/index.json").exists());
    assert!(!workshop.at(BUILD).exists());
    for (to, why) in [
        ("/out", "whole path"),
        ("../out", "out of the project"),
        (".", "holds it"),
        (".git/out", "folder of Git"),
        ("kassets/variants", "folder of Kassets"),
    ] {
        workshop.put("kassets.toml", format!("[engine]\nto = \"{to}\"\n"));
        let said = workshop.refuses(&["yard.kasset"], 3);
        assert!(said.contains(why), "{to}: {said}");
    }
    workshop.put("kassets.toml", "[engine]\nfolder = \"out\"\n");
    let said = workshop.refuses(&["yard.kasset"], 3);
    assert!(said.contains("line 2"), "{said}");
}

#[test]
fn a_build_goes_with_no_option_of_an_export() {
    let workshop = Workshop::new();
    for option in [
        &["--to", "yard.glb"][..],
        &["--set", "wide=1"],
        &["--variant", "red"],
        &["--detail", "light"],
        &["--all"],
        &["--all", "--check"],
    ] {
        ended(
            &workshop.run(&[&["export", "yard.kasset", "--engine"], option].concat()),
            2,
        );
    }
    // Two scripts are for a build only.
    ended(&workshop.run(&["export", "yard.kasset", "place.kasset"]), 2);
    assert!(!workshop.at(BUILD).exists());
}

#[test]
fn a_build_is_no_model_of_the_project() {
    let workshop = Workshop::new();
    workshop.builds(&["yard.kasset"]);
    let output = workshop.run(&["search", "yard", "--json"]);
    ended(&output, 0);
    let said = text(&output.stdout);
    assert!(said.contains("yard.kasset"), "{said}");
    assert!(!said.contains(".fbx"), "{said}");
}

#[test]
fn two_values_on_one_step_of_the_grid_are_one_output() {
    // What its script writes is between two steps too, and its movement goes from there.
    let door = "\
return ka.model({
	version = 1,
	settings = {
		ka.length('wide', 1.0000004, { min = 0.5, max = 2 }),
		ka.angle('open', 0, { min = 0, max = 90 }),
	},
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
	make = function(s)
		local leaf = ka.part('leaf', { ka.box(s.wide, 2, 0.05):move(s.wide / 2, 1, 0) })
		return ka.part('door', { leaf:turn('y', -s.open):move(s.wide, 0, 0) })
	end,
})
";
    let yard = |wide: [&str; 2]| {
        format!(
            "local door = require('./door.kasset')\n\
             return ka.model({{ version = 1, make = function()\n\
             \treturn ka.part('yard', {{\n\
             \t\tdoor:make({}):named('a'),\n\
             \t\tdoor:make({}):named('b'),\n\
             \t}})\n\
             end }})\n",
            wide[0], wide[1]
        )
    };
    let wide = ["", "{ wide = 1.000001 }"];
    let workshop = Workshop::with(&[("door.kasset", door), ("yard.kasset", &yard(wide))]);
    workshop.builds(&["yard.kasset"]);
    assert_eq!(each(&workshop.index()["outputs"], "id"), ["door", "yard"]);
    let output = workshop.output("door");
    assert_eq!(
        output["source"]["settings"],
        json!({ "open": 0, "wide": 1 })
    );
    assert_eq!(node(&output, "leaf")["position"], json!([1, 0, 0]));
    assert_eq!(each(&output["movements"], "name"), ["open"]);
    // Whichever comes first, and whatever the value is.
    let files = workshop.files();
    workshop.put("yard.kasset", yard([wide[1], wide[0]]));
    assert_eq!(workshop.builds(&["yard.kasset"])["written"], json!([]));
    assert_eq!(workshop.files(), files);

    // An export has the exact value.
    let place = |to: &str| {
        ended(&workshop.run(&["export", "door.kasset", "--to", to]), 0);
        let model = workshop.model(&workshop.at(to));
        model.parts[model.part_at("door/leaf").unwrap()]
            .local
            .w_axis
            .x
    };
    assert_eq!(place("door.glb"), 1.000_000_4);
}

#[test]
fn the_settings_of_a_place_are_in_the_build() {
    let door = "\
return ka.model({
	version = 1,
	settings = { ka.length('wide', 1, { min = 0.5, max = 2 }) },
	make = function(s)
		return ka.part('door', { ka.box(s.wide, 2, 0.05) })
	end,
})
";
    let yard = "\
local door = require('./door.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', { door:make():named('a'), door:make():move(3, 0, 0):named('b') })
end })
";
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/b\"\nsettings = { wide = 1.5 }\n";
    let workshop = Workshop::with(&[
        ("door.kasset", door),
        ("yard.kasset", yard),
        ("yard.placed.toml", places),
    ]);
    workshop.builds(&["yard.kasset"]);
    let ids = ["door", "door#wide=1.5", "yard"];
    assert_eq!(each(&workshop.index()["outputs"], "id"), ids);
    let output = workshop.output("yard");
    let of = |id: &str| node(&output, id)["output"].clone();
    assert_eq!([of("a"), of("b")], [json!("door"), json!("door#wide=1.5")]);
    let wide = workshop.output("door#wide=1.5");
    assert_eq!(wide["source"]["settings"], json!({ "wide": 1.5 }));
    // As the script says, it is one output again.
    workshop.put("yard.placed.toml", "version = 1\n");
    workshop.builds(&["yard.kasset"]);
    assert_eq!(each(&workshop.index()["outputs"], "id"), ["door", "yard"]);
}

#[test]
fn two_pieces_with_the_same_settings_kept_are_one_output() {
    // Its handle is on one side: its mirror is another one.
    let door = "\
return ka.model({
	version = 1,
	settings = { ka.length('wide', 1, { min = 0.5, max = 2 }) },
	make = function(s)
		return ka.part('door', { ka.box(s.wide, 2, 0.05), ka.box(0.1, 0.1, 0.1):move(0.3, 0, 0.2) })
	end,
})
";
    let yard = "\
local door = require('./door.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {
		door:make():named('a'),
		door:make():move(3, 0, 0):named('b'),
		door:make():move(6, 0, 0):named('c'),
		door:make():mirror('x'):move(9, 0, 0):named('d'),
	})
end })
";
    let kept = ["b", "c", "d"]
        .map(|name| format!("\n[[placed]]\nkey = \"yard/{name}\"\nsettings = {{ wide = 1.5 }}\n"));
    let places = format!("version = 1\n{}", kept.concat());
    let workshop = Workshop::with(&[
        ("door.kasset", door),
        ("yard.kasset", yard),
        ("yard.placed.toml", &places),
    ]);
    workshop.builds(&["yard.kasset"]);
    let (wide, mirrored) = ("door#wide=1.5", "door#wide=1.5~mirrored");
    let index = workshop.index();
    let found: BTreeSet<&str> = each(&index["outputs"], "id").into_iter().collect();
    assert_eq!(found, BTreeSet::from(["door", wide, mirrored, "yard"]));
    let output = workshop.output("yard");
    for (name, id) in [("a", "door"), ("b", wide), ("c", wide), ("d", mirrored)] {
        assert_eq!(node(&output, name)["output"], id, "{name}");
    }
}

/// The file of a box whose material `wood` is of this colour, or wears this picture.
fn bench(look: &str, pictures: &[(&str, &[u8])]) -> Vec<u8> {
    let script = format!(
        "local wood = ka.material('wood', {look})\n\
         return ka.model({{ version = 1, make = function()\n\
         \treturn ka.part('bench', {{ ka.box(1, 0.5, 0.4):paint(wood) }})\n\
         end }})\n"
    );
    let workshop = Workshop::with(&[("bench.kasset", &script)]);
    for (name, bytes) in pictures {
        workshop.put(name, bytes);
    }
    let output = workshop.run(&["export", "bench.kasset", "--to", "bench.glb"]);
    ended(&output, 0);
    fs::read(workshop.at("bench.glb")).unwrap()
}

/// A script that places each of these files.
fn placing(files: &[&str]) -> String {
    let places = files.iter().enumerate().map(|(at, file)| {
        format!("\t\tka.file('./{file}'):make():move({at}, 0, 0):named('bench_{at}'),\n")
    });
    let places: String = places.collect();
    format!(
        "return ka.model({{ version = 1, make = function()\n\
         \treturn ka.part('yard', {{\n{places}\t}})\n\
         end }})\n"
    )
}

#[test]
fn the_material_of_a_placed_file_is_held_by_its_file() {
    let both = placing(&["a/bench.glb", "b/bench.glb"]);
    let one = placing(&["b/bench.glb"]);
    let workshop = Workshop::with(&[("both.kasset", &both), ("one.kasset", &one)]);
    workshop.put("a/bench.glb", bench("{ tint = '#30383f' }", &[]));
    workshop.put("b/bench.glb", bench("{ tint = '#90989f' }", &[]));
    workshop.builds(&["both.kasset", "one.kasset"]);
    let index = workshop.index();
    let ids = ["a/bench.glb~~wood", "b/bench.glb~~wood"];
    assert_eq!(each(&index["materials"], "id"), ids);
    let names = ["a/bench.glb", "b/bench.glb", "both", "one"];
    assert_eq!(each(&index["outputs"], "id"), names);

    // The order they are placed in tells nothing of them.
    let other = placing(&["b/bench.glb", "a/bench.glb"]);
    workshop.put("both.kasset", other);
    workshop.builds(&["both.kasset", "one.kasset"]);
    assert_eq!(workshop.index()["materials"], index["materials"]);

    // Its key, which the changes go by, is as before: only what an engine holds it by says the file.
    let output = workshop.run(&["inspect", "both.kasset", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    let keys = ["wood (bench)", "wood (bench)#2"];
    assert_eq!(each(&found["materials"], "key"), keys);
    assert_eq!(each(&found["materials"], "id"), [ids[1], ids[0]]);
}

#[test]
fn a_picture_that_few_engines_read_is_made_a_png() {
    let mut webp = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(4, 4, image::Rgb([150, 100, 50]))
        .write_to(&mut webp, image::ImageFormat::WebP)
        .unwrap();
    let webp = webp.into_inner();
    // What it is counts, and not how it is called.
    let look = "{ texture = { color = './wood.png' } }";
    let file = bench(look, &[("wood.png", &webp)]);
    let script = placing(&["bench.glb"]);
    let script = script.replace("ka.part('yard', {", "ka.part('yard', { slab:paint(oak),");
    let script = format!(
        "local oak = ka.material('oak', {{ texture = {{ color = './oak.png' }} }})\n\
         local slab = ka.box(1, 1, 1)\n{script}"
    );
    let workshop = Workshop::with(&[("yard.kasset", &script)]);
    workshop.put("bench.glb", file);
    workshop.put("oak.png", &webp);
    workshop.builds(&["yard.kasset"]);
    let index = workshop.index();
    // The one of the project keeps the name of its file, and the one inside the other that of its
    // material.
    let ids = ["bench.glb~~wood~color", "oak.png"];
    assert_eq!(each(&index["pictures"], "id"), ids);
    let files = workshop.files();
    for file in each(&index["pictures"], "file") {
        assert!(file.ends_with(".png"), "{file}");
        let made = image::load_from_memory_with_format(&files[file], image::ImageFormat::Png);
        let made = made.unwrap().into_rgb8();
        assert!(made.pixels().all(|it| it.0 == [150, 100, 50]), "{file}");
    }
}

#[test]
fn the_place_that_a_model_gives_its_own_root_is_said_to_be_lost() {
    let shelf = "\
return ka.model({ version = 1, make = function()
	return ka.part('shelf', { ka.box(1, 0.1, 0.3) }):move(0, 1, 0)
end })
";
    let wall = "\
local shelf = require('./shelf.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('wall', { shelf:make() })
end })
";
    let workshop = Workshop::with(&[("shelf.kasset", shelf), ("wall.kasset", wall)]);
    // Where it is placed, that place is the one of the occurrence.
    let said = workshop.builds(&["wall.kasset"]);
    assert_eq!(said["lost"], json!([]));
    let place = json!([0, 1, 0]);
    assert_eq!(node(&workshop.output("wall"), "shelf")["position"], place);
    // By itself, nothing holds it, whatever was made before.
    for scripts in [&["shelf.kasset"][..], &["wall.kasset", "shelf.kasset"]] {
        let said = workshop.builds(scripts);
        let [lost] = strings(&said["lost"])[..] else {
            panic!("{said:#}");
        };
        assert!(lost.starts_with("shelf: "), "{lost}");
        assert!(lost.contains("root"), "{lost}");
    }
}

#[test]
fn a_model_whose_own_root_is_in_a_mirror_has_its_key_and_its_movements() {
    let leaf = "\
return ka.model({
	version = 1,
	settings = { ka.angle('turn', 0, { min = 0, max = 45 }) },
	motions = { ka.motion('open', 'turn', 0, 45, { seconds = 1 }) },
	make = function(s)
		local handle = ka.part('handle', { ka.box(0.2, 0.05, 0.05):move(0.1, 0, 0) })
		return ka.part('leaf', {
			ka.box(1, 2, 0.05):move(0.5, 1, 0),
			handle:turn('z', s.turn):move(0.4, 1, 0),
		}):mirror('x')
	end,
})
";
    let yard = "\
local leaf = require('./leaf.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { leaf:make(), leaf:make():mirror('x'):named('other') })
end })
";
    let workshop = Workshop::with(&[("leaf.kasset", leaf), ("yard.kasset", yard)]);
    workshop.builds(&["leaf.kasset"]);
    assert_eq!(each(&workshop.index()["outputs"], "id"), ["leaf"]);
    workshop.builds(&["leaf.kasset", "yard.kasset"]);
    let ids = ["leaf", "leaf~mirrored", "yard"];
    assert_eq!(each(&workshop.index()["outputs"], "id"), ids);
    // As its script gives it, then in one more mirror.
    for (id, x) in [("leaf", -0.4), ("leaf~mirrored", 0.4)] {
        let output = workshop.output(id);
        assert_eq!(node(&output, "handle")["position"], json!([x, 1, 0]));
        let open = json!([{ "name": "open", "seconds": 1, "clip": "open", "nodes": ["handle"] }]);
        assert_eq!(output["movements"], open, "{id}");
    }
    let output = workshop.output("yard");
    assert_eq!(node(&output, "leaf")["output"], "leaf");
    assert_eq!(node(&output, "other")["output"], "leaf~mirrored");
}

#[test]
fn a_variant_that_is_placed_is_an_output_with_its_own_materials() {
    let yard = "\
local lamp = require('./parts/lamp.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		lamp:make(),
		lamp:make({}, { variant = 'red' }):move(2, 0, 0):named('red'),
		lamp:make():move(4, 0, 0):named('last'),
	})
end })
";
    let red = "version = 1\nname = \"Red\"\nmodel = \"parts/lamp.kasset\"\n\n\
               [[change]]\non = \"model\"\ntint = \"#aa0000\"\n";
    let workshop = Workshop::with(&[
        ("parts/lamp.kasset", LAMP),
        ("yard.kasset", yard),
        ("kassets/variants/red.toml", red),
    ]);
    workshop.builds(&["parts/lamp.kasset"]);
    let alone = (workshop.index(), workshop.files());
    workshop.builds(&["yard.kasset"]);
    let index = workshop.index();
    let ids = ["parts/lamp", "parts/lamp~red", "yard"];
    assert_eq!(each(&index["outputs"], "id"), ids);
    let output = workshop.output("yard");
    let placed = ["lamp", "red", "last"].map(|id| node(&output, id)["output"].as_str().unwrap());
    assert_eq!(placed, ["parts/lamp", "parts/lamp~red", "parts/lamp"]);
    let output = workshop.output("parts/lamp~red");
    assert_eq!(output["source"]["variant"], "red");
    assert_eq!(
        node(&output, "post")["mesh"]["materials"],
        json!(["steel~red"])
    );

    // The plain one is as without the other.
    let materials = index["materials"].as_array().unwrap();
    let of = |id: &str| materials.iter().find(|it| it["id"] == id).unwrap();
    assert_eq!(
        each(&index["materials"], "id"),
        ["glass", "glass~red", "steel", "steel~red"]
    );
    let plain = alone.0["materials"].as_array().unwrap();
    assert_eq!([of("glass"), of("steel")], [&plain[0], &plain[1]]);
    assert_ne!(of("steel~red")["color"], of("steel")["color"]);
    let name = "models/parts.lamp.fbx";
    assert!(workshop.files()[name] == alone.1[name]);
}

#[test]
fn a_piece_that_a_variant_around_it_changes_is_refused_with_its_name() {
    let block = "\
local wood = ka.material('wood', { tint = '#8a5a3c' })
return ka.model({ version = 1, make = function()
	return ka.part('block', { ka.box(1, 1, 1):paint(wood) })
end })
";
    let yard = "\
local block = require('./block.kasset')
return ka.model({ version = 1, make = function()
	local all = {}
	for i = 1, 5 do all[i] = block:make():move(2 * i, 0, 0):named('block_' .. i) end
	return ka.part('yard', all)
end })
";
    let town = "\
local yard = require('./yard.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('town', { yard:make({}, { variant = 'night' }) })
end })
";
    let night = |on: &str| {
        format!(
            "version = 1\nname = \"Night\"\nmodel = \"yard.kasset\"\n\n\
             [[change]]\non = {on}\ntint = \"#101020\"\n"
        )
    };
    let workshop = Workshop::with(&[
        ("block.kasset", block),
        ("yard.kasset", yard),
        ("town.kasset", town),
        (
            "kassets/variants/night.toml",
            &night("{ material = \"wood\" }"),
        ),
    ]);
    let said = workshop.refuses(&["town.kasset"], 1);
    let wanted = "\"town/yard/block_1\", \"town/yard/block_2\", \"town/yard/block_3\" and 2 more \
                  are changed by the variant \"night\" of what places them";
    assert!(said.contains(wanted), "{said}");

    let one = night("{ object = \"yard/block_4\" }");
    workshop.put("kassets/variants/night.toml", &one);
    let said = workshop.refuses(&["town.kasset"], 1);
    let wanted = "\"town/yard/block_4\" is changed by the variant \"night\" of what places it";
    assert!(said.contains(wanted), "{said}");
}

#[test]
fn a_variant_on_the_root_alone_is_the_same_wherever_it_is_placed() {
    let bench = "\
local wood = ka.material('wood', { tint = '#8a5a3c' })
return ka.model({ version = 1, make = function()
	return ka.part('bench', {
		ka.box(1, 0.1, 0.4):move(0, 0.5, 0):paint(wood),
		ka.part('leg', { ka.box(0.1, 0.5, 0.4):move(0, 0.25, 0):paint(wood) }),
	})
end })
";
    let yard = "\
local bench = require('./bench.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		bench:make({}, { variant = 'red' }):named('west'),
		bench:make({}, { variant = 'red' }):move(2, 0, 0):named('east'),
	})
end })
";
    // On the surfaces of its root, and not on what the root holds.
    let red = "version = 1\nname = \"Red\"\nmodel = \"bench.kasset\"\n\n\
               [[change]]\non = { object = \"bench\", material = \"wood\" }\ntint = \"#aa0000\"\n";
    let workshop = Workshop::with(&[
        ("bench.kasset", bench),
        ("yard.kasset", yard),
        ("kassets/variants/red.toml", red),
    ]);
    workshop.builds(&["yard.kasset"]);
    let index = workshop.index();
    assert_eq!(each(&index["outputs"], "id"), ["bench~red", "yard"]);
    assert_eq!(each(&index["materials"], "id"), ["wood", "wood~red"]);
    let output = workshop.output("bench~red");
    assert_eq!(node(&output, "")["mesh"]["materials"], json!(["wood~red"]));
    assert_eq!(node(&output, "leg")["mesh"]["materials"], json!(["wood"]));
}

#[test]
fn two_materials_of_one_identity_and_two_names_are_one() {
    let of = |name: &str| {
        format!(
            "local oak = ka.material('{name}', {{ id = 'oak', tint = '#8a5a3c' }})\n\
             return ka.model({{ version = 1, make = function()\n\
             \treturn ka.part('box', {{ ka.box(1, 1, 1):paint(oak) }})\n\
             end }})\n"
        )
    };
    let workshop = Workshop::with(&[("a.kasset", &of("oak")), ("b.kasset", &of("Oak"))]);
    workshop.builds(&["a.kasset", "b.kasset"]);
    let index = workshop.index();
    assert_eq!(each(&index["materials"], "id"), ["oak"]);
    // Whichever is built first.
    assert_eq!(each(&index["materials"], "name"), ["Oak"]);
    workshop.builds(&["b.kasset", "a.kasset"]);
    assert_eq!(workshop.index()["materials"], index["materials"]);
}

/// The material that a sign lays in place of an image is one of the build as any other. The engine puts
/// a picture on the whole of the sign, and a variant gives another one to one occurrence.
/// The engine gives the picture, which has a left and a right: a door whose sign lies otherwise is another
/// one, though its shape is the same.
#[test]
fn a_sign_that_lies_otherwise_is_another_output() {
    let door = |name: &str, turn: u32| {
        format!(
            "local {name} = ka.model({{ version = 1, make = function()\n\
             \treturn ka.part('door', {{ ka.box(1, 2, 0.04):sign(\n\
             \t\tnumber, {{ 0, 0.5, 0.02 }}, {{ 0, 0, 1 }}, 0.2, {{ height = 0.1, turn = {turn} }}\n\
             \t) }})\n\
             end }})\n"
        )
    };
    let yard = |turn: u32, other: u32| {
        format!(
            "local number = ka.material('number')\n{}{}\
             return ka.model({{ version = 1, make = function()\n\
             \treturn ka.part('yard', {{\n\
             \t\tone:make():named('west'),\n\
             \t\tother:make():mirror('x'):move(2, 0, 0):named('east'),\n\
             \t}})\n\
             end }})\n",
            door("one", turn),
            door("other", other)
        )
    };
    let workshop = Workshop::with(&[("yard.kasset", &yard(90, 90))]);
    workshop.builds(&["yard.kasset"]);
    let index = workshop.index();
    let outputs = each(&index["outputs"], "id");
    assert_eq!(outputs, ["yard:door", "yard:door~mirrored", "yard"]);

    // Two of one key, one of them upside down.
    let both = yard(0, 180).replace(":mirror('x')", "");
    let workshop = Workshop::with(&[("yard.kasset", &both)]);
    let said = workshop.refuses(&["yard.kasset"], 1);
    assert!(said.contains("\"yard:door\""), "{said}");
}

#[test]
fn the_material_of_a_sign_is_one_of_the_build() {
    let door = "\
local oak = ka.material('oak', { texture = { color = './textures/oak.png' }, pattern = 0.5 })
local number = ka.material('number', { tint = '#ffffff' })
return ka.model({ version = 1, make = function()
	local door = ka.box(1, 2, 0.04):paint(oak)
	door = door:sign(number, { 0, 0.5, 0.02 }, { 0, 0, 1 }, 0.2, { height = 0.1 })
	return ka.part('door', { door })
end })
";
    let yard = "\
local door = require('./door.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		door:make():named('west'),
		door:make():move(2, 0, 0):named('east'),
		door:make({}, { variant = 'twelve' }):move(4, 0, 0):named('north'),
	})
end })
";
    let twelve = "version = 1\nname = \"Twelve\"\nmodel = \"door.kasset\"\n\n\
                  [[change]]\non = { material = \"number\" }\n\
                  texture = { color = \"textures/twelve.png\" }\n";
    let workshop = Workshop::with(&[
        ("door.kasset", door),
        ("yard.kasset", yard),
        ("kassets/variants/twelve.toml", twelve),
    ]);
    workshop.put("textures/twelve.png", picture([20, 20, 20]));
    workshop.builds(&["yard.kasset"]);
    let index = workshop.index();
    // One door for the two that are alike.
    let outputs = each(&index["outputs"], "id");
    assert_eq!(outputs, ["door", "door~twelve", "yard"]);
    let materials = index["materials"].as_array().unwrap();
    let ids = each(&index["materials"], "id");
    assert_eq!(ids, ["number", "number~twelve", "oak"]);
    assert_eq!(materials[0]["maps"]["color"], Value::Null);
    assert!(materials[1]["maps"]["color"].is_string(), "{index:#}");

    for (id, worn) in [("door", "number"), ("door~twelve", "number~twelve")] {
        let output = workshop.output(id);
        let materials = &node(&output, "")["mesh"]["materials"];
        let materials = materials.as_array().unwrap();
        assert!(materials.iter().any(|it| it == worn), "{output:#}");
        let name = output["model"].as_str().unwrap();
        let model = workshop.model(&workshop.at(BUILD).join(name));
        let mut surfaces = model.meshes[0].surfaces.iter();
        let is_sign = |at: usize| model.materials[at].name.starts_with("number");
        let sign = surfaces.find(|it| it.material.is_some_and(is_sign));
        let spots = &sign.expect("the sign is drawn").uv_sets[0];
        for axis in [0, 1] {
            let along = spots.iter().map(|spot| spot[axis]);
            let least = along.clone().fold(f32::INFINITY, f32::min);
            let most = along.fold(f32::NEG_INFINITY, f32::max);
            assert!(least.abs() < 1e-4, "{id}: {least}");
            assert!((most - 1.0).abs() < 1e-4, "{id}: {most}");
        }
    }
}
