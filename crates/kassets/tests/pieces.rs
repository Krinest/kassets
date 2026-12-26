//! `ka export --pieces` through the real binary: a file for each source, and a description that says
//! where each occurrence goes. `docs/pieces.md` says what is written.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use kassets_core::glam::{Mat4, Quat, Vec3};
use kassets_core::{Folder, Limits, Model, read_model};
use serde_json::Value;
use tempfile::TempDir;

use common::{command, document, gltf, text};

const LAMP: &str = "\
local iron = ka.material('iron', { tint = '#3a3d40', roughness = 0.5, metallic = 1 })

return ka.model({ version = 1, make = function()
	local head = ka.box(0.16, 0.08, 0.40):move(0, 0, 0.18):paint(iron)
	return ka.part('lamp', {
		ka.box(0.1, 4, 0.1):move(0, 2, 0):paint(iron),
		ka.part('head', { head }):turn('y', 30):move(0, 4, 0),
		ka.point('light'):turn('x', 90):move(0, 3.95, 0.30),
	})
end })
";

const ROW: &str = "\
local lamp = require('./lamp')

return ka.model({
	version = 1,
	settings = { ka.whole('lamps', 3, { min = 1, max = 40 }) },
	make = function(s)
		local one, things = lamp:make(), {}
		for i = 1, s.lamps do
			local placed = one:move(3 * (i - 1), 0, 0)
			if i == 1 then
				table.insert(things, placed:named('lamp_1', { label = 'Lamp by the door' }))
			else
				table.insert(things, placed:named('lamp_' .. i))
			end
		end
		return ka.part('row', things)
	end,
})
";

/// Two rows face to face, a third in a mirror, a lamp under a variant, a file that is placed and
/// stretched, and a point.
const STREET: &str = "\
local row = require('./row')
local lamp = require('./lamp')
local bench = ka.file('./bench.gltf')

return ka.model({ version = 1, make = function()
	local one = row:make({ lamps = 3 })
	return ka.part('street', {
		one:move(0, 0, -5):named('north'),
		one:turn('y', 180):move(10, 0, 5):named('south'),
		one:mirror('x'):move(0, 0, 12):named('mirrored'),
		lamp:make({}, { variant = 'red-lamp' }):move(20, 0, 0):named('red'),
		ka.part('benches', { bench:make():move(1, 0, 1):named('bench_door') }),
		ka.point('entrance'):turn('y', 45):move(0, 0, 8),
	})
end })
";

/// Ten lamps in a line.
fn ten(keys: &[(&str, f64)]) -> String {
    let lamps: Vec<String> = keys
        .iter()
        .map(|(key, x)| format!("\t\tone:move({x}, 0, 0):named('{key}'),\n"))
        .collect();
    format!(
        "local lamp = require('./lamp')\n\n\
         return ka.model({{ version = 1, make = function()\n\
         \tlocal one = lamp:make()\n\
         \treturn ka.part('line', {{\n{}\t}})\n\
         end }})\n",
        lamps.concat()
    )
}

fn ten_keys() -> Vec<(String, f64)> {
    (1..=10)
        .map(|i| (format!("lamp_{i}"), 3.0 * f64::from(i)))
        .collect()
}

/// A project with the lamps and the street, in a home of its own.
struct Street {
    project: TempDir,
    home: TempDir,
}

impl Street {
    fn new() -> Self {
        let street = Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        street.put("kassets.toml", "[scale]\n\"bench.gltf\" = 2\n");
        street.put("lamp.luau", LAMP);
        street.put("row.luau", ROW);
        street.put("street.luau", STREET);
        let bench = gltf(
            serde_json::json!([
                { "name": "bench", "children": [1], "scale": [1.0, 0.5, 1.5] },
                { "name": "seat", "mesh": 0, "translation": [0.0, 1.0, 0.0],
                  "rotation": [0.0, 0.3826834, 0.0, 0.9238795] },
            ]),
            serde_json::json!({}),
        );
        street.put("bench.gltf", bench);
        street.put(
            "kassets/variants/red-lamp.toml",
            "version = 1\nname = \"Red lamp\"\nmodel = \"lamp.luau\"\n\n\
             [[change]]\non = \"model\"\ntint = \"#aa0000\"\n",
        );
        street.put(
            "kassets/variants/one-green-1a2b.toml",
            "version = 1\nname = \"One green\"\nmodel = \"street.luau\"\n\n\
             [[change]]\non = { object = \"street/south/lamp_2\" }\ntint = \"#00aa00\"\n",
        );
        street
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

    /// The description that an export wrote.
    fn description(&self, file: &str) -> Value {
        serde_json::from_slice(&fs::read(self.at(file)).unwrap()).unwrap()
    }

    /// A model of the project, as Kassets reads it again.
    fn read(&self, file: &str) -> Model {
        let folder = Folder::open(self.project.path()).unwrap();
        let read = read_model(&folder, &self.at(file), &Limits::default());
        read.unwrap_or_else(|error| panic!("{file}: {error}")).model
    }

    /// The files of a folder of the project, by name.
    fn names_in(&self, folder: &str) -> BTreeSet<String> {
        let all = fs::read_dir(self.at(folder)).unwrap();
        let all = all.map(|it| it.unwrap().file_name().into_string().unwrap());
        all.collect()
    }

    /// All the files of the project, with what they hold.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut next = vec![self.project.path().to_owned()];
        while let Some(folder) = next.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    next.push(path);
                } else {
                    found.insert(path.clone(), fs::read(&path).unwrap());
                }
            }
        }
        found
    }
}

#[track_caller]
fn ended(output: &Output, code: i32) {
    let said = text(&output.stderr);
    let found = text(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{said}\n{found}");
}

fn occurrences(description: &Value) -> &Vec<Value> {
    description["occurrences"].as_array().unwrap()
}

/// The occurrence of a path.
#[track_caller]
fn occurrence<'a>(description: &'a Value, path: &str) -> &'a Value {
    let all = occurrences(description).iter();
    let mut found = all.filter(|it| it["path"] == path);
    found
        .next()
        .unwrap_or_else(|| panic!("no occurrence {path}"))
}

fn piece(description: &Value, path: &str) -> String {
    occurrence(description, path)["piece"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The pieces that a description names, each once.
fn pieces(description: &Value) -> BTreeSet<String> {
    let all = occurrences(description).iter();
    all.map(|it| it["piece"].as_str().unwrap().to_owned())
        .collect()
}

fn numbers(value: &Value) -> Vec<f32> {
    let all = value.as_array().unwrap().iter();
    all.map(|it| it.as_f64().unwrap() as f32).collect()
}

/// What a part is in the whole model: where it is, with its three axes, and what it shows there.
#[derive(Debug)]
struct Placed {
    world: Mat4,
    /// The corners of its triangles where they are, rounded to the tenth of a millimetre.
    corners: Vec<[i64; 3]>,
    /// The colours of the materials of its surfaces, rounded.
    colours: Vec<[i64; 3]>,
}

fn rounded(v: Vec3, by: f32) -> [i64; 3] {
    [v.x, v.y, v.z].map(|it| (it * by).round() as i64)
}

/// Each part of a model by its path, whose first steps may be put in the place of those of the
/// model, as `world` is put before its own.
fn placed_parts(model: &Model, root: &str, world: Mat4, into: &mut BTreeMap<String, Placed>) {
    for (index, part) in model.parts.iter().enumerate() {
        let path = model.part_path(index);
        let rest = path.split_once('/').map(|(_, rest)| rest);
        let path = match rest {
            Some(rest) => format!("{root}/{rest}"),
            None => root.to_owned(),
        };
        let at = world * part.world;
        let (mut corners, mut colours) = (Vec::new(), Vec::new());
        if let Some(mesh) = part.mesh {
            for surface in &model.meshes[mesh].surfaces {
                for triangle in &surface.triangles {
                    for &corner in triangle {
                        let corner = at.transform_point3(surface.positions[corner as usize]);
                        corners.push(rounded(corner, 1e4));
                    }
                }
                if let Some(material) = surface.material {
                    colours.push(rounded(model.materials[material].base_color, 1e3));
                }
            }
        }
        corners.sort_unstable();
        colours.sort_unstable();
        let placed = Placed {
            world: at,
            corners,
            colours,
        };
        assert!(into.insert(path.clone(), placed).is_none(), "{path} twice");
    }
}

/// The whole model again, from the description and its pieces.
fn put_together(street: &Street, file: &str) -> BTreeMap<String, Placed> {
    let description = street.description(file);
    assert_eq!(description["version"], 1);
    let folder = Path::new(file).parent().unwrap();
    let mut whole: BTreeMap<String, Placed> = BTreeMap::new();
    for occurrence in occurrences(&description) {
        let path = occurrence["path"].as_str().unwrap();
        let holder = occurrence["holder"].as_str();
        let parent = path.rsplit_once('/').map(|(parent, _)| parent);
        assert_eq!(parent.is_none(), holder.is_none(), "{path}");
        if let (Some(holder), Some(parent)) = (holder, parent) {
            assert!(parent.starts_with(holder), "{path} is held by {holder}");
        }
        let at = parent.map_or(Mat4::IDENTITY, |parent| whole[parent].world);
        let [x, y, z] = numbers(&occurrence["position"])[..] else {
            panic!("{occurrence}")
        };
        let [rx, ry, rz, rw] = numbers(&occurrence["rotation"])[..] else {
            panic!("{occurrence}")
        };
        let [sx, sy, sz] = numbers(&occurrence["scale"])[..] else {
            panic!("{occurrence}")
        };
        assert!(rw >= 0.0, "{occurrence}");
        let place = Mat4::from_scale_rotation_translation(
            Vec3::new(sx, sy, sz),
            Quat::from_xyzw(rx, ry, rz, rw),
            Vec3::new(x, y, z),
        );
        let piece = occurrence["piece"].as_str().unwrap();
        let model = street.read(&folder.join(piece).to_string_lossy());
        placed_parts(&model, path, at * place, &mut whole);
    }
    whole
}

#[test]
fn ten_lamps_are_one_piece_placed_ten_times() {
    let street = Street::new();
    let keys = ten_keys();
    let keys: Vec<(&str, f64)> = keys.iter().map(|(key, x)| (key.as_str(), *x)).collect();
    street.put("line.luau", ten(&keys));
    ended(&street.run(&["export", "line.luau", "--pieces"]), 0);

    let description = street.description("line.json");
    assert_eq!(occurrences(&description).len(), 11);
    let lamps = (1..=10).map(|i| piece(&description, &format!("line/lamp_{i}")));
    let lamps: BTreeSet<String> = lamps.collect();
    assert_eq!(lamps.len(), 1, "{lamps:?}");
    assert_eq!(pieces(&description).len(), 2);
    assert_eq!(street.names_in("line_pieces").len(), 2);
    for i in 1..=10 {
        let lamp = occurrence(&description, &format!("line/lamp_{i}"));
        assert_eq!(lamp["holder"], "line");
        assert_eq!(lamp["key"], format!("lamp_{i}"));
        assert_eq!(numbers(&lamp["position"]), [3.0 * i as f32, 0.0, 0.0]);
    }

    // The same in FBX, where `--to` names the description.
    let fbx = ["export", "line.luau", "--pieces=fbx", "--to", "in-fbx.json"];
    ended(&street.run(&fbx), 0);
    let description = street.description("in-fbx.json");
    let all = pieces(&description);
    assert_eq!(all.len(), 2);
    for piece in &all {
        assert!(
            piece.starts_with("in-fbx_pieces/") && piece.ends_with(".fbx"),
            "{piece}"
        );
        assert!(!street.read(piece).parts.is_empty());
    }
}

#[test]
fn the_pieces_put_together_are_the_model() {
    let street = Street::new();
    let both = ["export", "street.luau", "--variant", "One green"];
    ended(&street.run(&[&both[..], &["--pieces"][..]].concat()), 0);
    ended(
        &street.run(&[&both[..], &["--to", "whole.glb"][..]].concat()),
        0,
    );

    let mut whole = BTreeMap::new();
    placed_parts(
        &street.read("whole.glb"),
        "street",
        Mat4::IDENTITY,
        &mut whole,
    );
    let again = put_together(&street, "street-one-green.json");
    let paths = |all: &BTreeMap<String, Placed>| all.keys().cloned().collect::<Vec<_>>();
    assert_eq!(paths(&again), paths(&whole));
    for (path, placed) in &whole {
        let other = &again[path];
        assert!(
            other.world.abs_diff_eq(placed.world, 1e-4),
            "{path}: {} and {}",
            other.world,
            placed.world
        );
        assert_eq!(other.corners, placed.corners, "{path}");
        assert_eq!(other.colours, placed.colours, "{path}");
    }
    // What is changed on one occurrence, a variant that is placed, a mirror and a file are there.
    assert_ne!(
        whole["street/south/lamp_2"].colours,
        whole["street/south/lamp_1"].colours
    );
    assert_ne!(
        whole["street/red"].colours,
        whole["street/north/lamp_1"].colours
    );
    assert!(whole.contains_key("street/mirrored/lamp_3/light"));
    assert!(whole.contains_key("street/benches/bench_door/seat"));
    assert!(whole.contains_key("street/entrance"));
    let description = street.description("street-one-green.json");
    let first = occurrence(&description, "street/north/lamp_1");
    assert_eq!(first["label"], "Lamp by the door");
    assert_eq!(
        occurrence(&description, "street/north/lamp_2")["label"],
        Value::Null
    );
}

#[test]
fn an_assembly_inside_another_keeps_its_own_occurrences() {
    let street = Street::new();
    ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    let description = street.description("street.json");
    for row in ["north", "south", "mirrored"] {
        let path = format!("street/{row}");
        assert_eq!(occurrence(&description, &path)["holder"], "street");
        for i in 1..=3 {
            let lamp = occurrence(&description, &format!("{path}/lamp_{i}"));
            assert_eq!(lamp["holder"], path.as_str());
        }
    }
    assert_eq!(
        occurrence(&description, "street/benches/bench_door")["holder"],
        "street"
    );
    // The piece of a row holds none of its lamps, and that of a lamp holds its head and its light.
    let row = street.read(&piece(&description, "street/north"));
    assert_eq!(row.parts.len(), 1);
    assert!(row.parts.iter().all(|part| part.mesh.is_none()));
    let lamp = street.read(&piece(&description, "street/north/lamp_1"));
    let paths: Vec<String> = (0..lamp.parts.len()).map(|it| lamp.part_path(it)).collect();
    let root = &lamp.parts[0].name;
    for inside in ["head", "light"] {
        assert!(paths.contains(&format!("{root}/{inside}")), "{paths:?}");
    }
    // The street holds the parts that are its own.
    let own = street.read(&piece(&description, "street"));
    let names: BTreeSet<&str> = own.parts.iter().map(|it| it.name.as_str()).collect();
    assert!(
        names.contains("benches") && names.contains("entrance"),
        "{names:?}"
    );
    assert!(
        !names.contains("north") && !names.contains("bench_door"),
        "{names:?}"
    );
}

#[test]
fn a_tinted_occurrence_is_another_piece() {
    let street = Street::new();
    let export = [
        "export",
        "street.luau",
        "--variant",
        "One green",
        "--pieces",
    ];
    ended(&street.run(&export), 0);
    let description = street.description("street-one-green.json");
    let tinted = piece(&description, "street/south/lamp_2");
    let plain = piece(&description, "street/south/lamp_1");
    assert_ne!(tinted, plain);
    for path in [
        "street/north/lamp_1",
        "street/north/lamp_3",
        "street/south/lamp_3",
    ] {
        assert_eq!(piece(&description, path), plain, "{path}");
    }
    let green = street.read(&tinted);
    let colours = green.materials.iter().map(|it| it.base_color);
    assert!(colours.into_iter().any(|it| it.y > it.x && it.y > it.z));
}

#[test]
fn one_more_occurrence_renames_no_piece() {
    let street = Street::new();
    let mut keys = ten_keys();
    let as_given = |keys: &[(String, f64)]| {
        let keys: Vec<(&str, f64)> = keys.iter().map(|(key, x)| (key.as_str(), *x)).collect();
        ten(&keys)
    };
    street.put("line.luau", as_given(&keys));
    ended(&street.run(&["export", "line.luau", "--pieces"]), 0);
    let before = pieces(&street.description("line.json"));
    let files = street.names_in("line_pieces");

    // One more, another key and another place.
    keys.push(("lamp_11".to_owned(), 40.0));
    keys[0].0 = "lamp_first".to_owned();
    keys[1].1 = -2.0;
    street.put("line.luau", as_given(&keys));
    ended(&street.run(&["export", "line.luau", "--pieces"]), 0);
    let after = street.description("line.json");
    assert_eq!(occurrences(&after).len(), 12);
    assert_eq!(pieces(&after), before);
    assert_eq!(street.names_in("line_pieces"), files);
}

#[test]
fn the_description_tells_no_path_of_the_machine() {
    let [one, two] = [Street::new(), Street::new()];
    for street in [&one, &two] {
        ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    }
    let bytes = fs::read(one.at("street.json")).unwrap();
    assert_eq!(bytes, fs::read(two.at("street.json")).unwrap());
    let said = text(&bytes);
    for path in [one.project.path(), one.home.path()] {
        let real = fs::canonicalize(path).unwrap();
        for path in [path.to_owned(), real] {
            let path = path.to_string_lossy().into_owned();
            assert!(!said.contains(&path), "{said}");
        }
    }
    assert!(
        !said.contains(".luau") && !said.contains("kassets/"),
        "{said}"
    );
    for piece in pieces(&one.description("street.json")) {
        assert!(!piece.starts_with('/') && !piece.contains(".."), "{piece}");
        assert_eq!(
            fs::read(one.at(&piece)).unwrap(),
            fs::read(two.at(&piece)).unwrap(),
            "{piece}"
        );
    }
    // Written again, it is the same.
    ended(&one.run(&["export", "street.luau", "--pieces"]), 0);
    assert_eq!(fs::read(one.at("street.json")).unwrap(), bytes);
}

#[test]
fn a_piece_changed_by_hand_is_left() {
    let street = Street::new();
    ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    let description = street.description("street.json");
    let lamp = piece(&description, "street/north/lamp_1");
    let bench = piece(&description, "street/benches/bench_door");
    street.put(&lamp, "mine");
    let before = street.files();

    // The lamp is to be written again: nothing is, and it is said.
    street.put("lamp.luau", LAMP.replace("0.16, 0.08", "0.18, 0.08"));
    let output = street.run(&["export", "street.luau", "--pieces"]);
    assert_ne!(output.status.code(), Some(0));
    assert!(
        text(&output.stderr).contains(&lamp),
        "{}",
        text(&output.stderr)
    );
    let mut now = street.files();
    now.remove(&street.at("lamp.luau"));
    let mut was = before.clone();
    was.remove(&street.at("lamp.luau"));
    assert_eq!(now, was);

    // A piece that is no longer used is taken away when it is as it was written, and left otherwise.
    street.put("lamp.luau", LAMP);
    let gone = "\t\tka.part('benches', { bench:make():move(1, 0, 1):named('bench_door') }),\n";
    assert!(STREET.contains(gone));
    street.put("street.luau", STREET.replace(gone, ""));
    fs::remove_file(street.at(&lamp)).unwrap();
    let output = street.run(&["export", "street.luau", "--pieces", "--json"]);
    ended(&output, 0);
    assert!(!street.at(&bench).exists());
    let removed = document(&output)["removed"].clone();
    assert_eq!(removed, serde_json::json!([bench]));

    street.put("street.luau", STREET);
    ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    street.put(&bench, "mine too");
    street.put("street.luau", STREET.replace(gone, ""));
    let output = street.run(&["export", "street.luau", "--pieces"]);
    ended(&output, 0);
    assert_eq!(fs::read(street.at(&bench)).unwrap(), b"mine too");
    assert!(
        text(&output.stderr).contains(&bench),
        "{}",
        text(&output.stderr)
    );
}
