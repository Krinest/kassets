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
/// stretched, a part with the name of an occurrence beside it, and a point.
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
		ka.part('yard', {
			bench:make():move(4, 0, 9):named('bench'),
			ka.part('bench', { lamp:make():move(0, 0, 1):named('lamp') }):move(6, 0, 9),
		}),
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

/// The street without its benches: their piece is no longer used.
fn without_benches() -> String {
    let benches = "\t\tka.part('benches', { bench:make():move(1, 0, 1):named('bench_door') }),\n";
    let yard = "\t\t\tbench:make():move(4, 0, 9):named('bench'),\n";
    assert!(STREET.contains(benches) && STREET.contains(yard));
    STREET.replace(benches, "").replace(yard, "")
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

/// Each part of a model by its path, whose first step is put in the place of that of the model, as
/// `world` is put before its own.
fn placed_parts(model: &Model, root: &str, world: Mat4) -> Vec<(String, Placed)> {
    let mut all = Vec::new();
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
        all.push((path, placed));
    }
    all
}

/// The parts of a model by their paths.
fn by_paths(model: &Model, root: &str) -> BTreeMap<String, Placed> {
    let mut whole = BTreeMap::new();
    for (path, placed) in placed_parts(model, root, Mat4::IDENTITY) {
        assert!(whole.insert(path.clone(), placed).is_none(), "{path} twice");
    }
    whole
}

/// A path without the ranks of its steps: the parts of two pieces under one part do not know each
/// other, nor which of two of the same name comes first.
fn bare(path: &str) -> String {
    let steps = path.split('/').map(|step| match step.rsplit_once('#') {
        Some((name, rank)) if !rank.is_empty() && rank.bytes().all(|it| it.is_ascii_digit()) => {
            name
        }
        _ => step,
    });
    steps.collect::<Vec<_>>().join("/")
}

/// The whole model again, from the description and its pieces, as a reader puts it together: each
/// occurrence under the part of the piece of its holder that its `parent` names.
fn put_together(street: &Street, file: &str) -> Vec<(String, Placed)> {
    let description = street.description(file);
    assert_eq!(description["version"], 1);
    let folder = Path::new(file).parent().unwrap();
    // Each occurrence that is put down: where, and its piece.
    let mut put: BTreeMap<String, (Mat4, Model)> = BTreeMap::new();
    let mut whole = Vec::new();
    for occurrence in occurrences(&description) {
        let path = occurrence["path"].as_str().unwrap();
        let holder = occurrence["holder"].as_str();
        let parent = occurrence["parent"].as_str();
        assert_eq!(holder.is_none(), parent.is_none(), "{occurrence}");
        assert_eq!(holder.is_none(), !path.contains('/'), "{occurrence}");
        let at = match (holder, parent) {
            (Some(holder), Some(parent)) => {
                let (world, model) = &put[holder];
                let part = model.part_at(parent);
                let part = part.unwrap_or_else(|| panic!("{path}: no {parent} in {holder}"));
                *world * model.parts[part].world
            }
            _ => Mat4::IDENTITY,
        };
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
        assert!(sx > 0.0 && sy > 0.0 && sz > 0.0, "{occurrence}");
        let place = Mat4::from_scale_rotation_translation(
            Vec3::new(sx, sy, sz),
            Quat::from_xyzw(rx, ry, rz, rw),
            Vec3::new(x, y, z),
        );
        let piece = occurrence["piece"].as_str().unwrap();
        let model = street.read(&folder.join(piece).to_string_lossy());
        let world = at * place;
        whole.extend(placed_parts(&model, path, world));
        put.insert(path.to_owned(), (world, model));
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

    let whole = by_paths(&street.read("whole.glb"), "street");
    let again = put_together(&street, "street-one-green.json");
    assert_eq!(again.len(), whole.len());
    let mut left: Vec<&(String, Placed)> = again.iter().collect();
    for (path, placed) in &whole {
        let at = left.iter().position(|(other, it)| {
            bare(other) == bare(path)
                && it.world.abs_diff_eq(placed.world, 1e-4)
                && it.corners == placed.corners
                && it.colours == placed.colours
        });
        let at = at.unwrap_or_else(|| panic!("{path} is not put together as in the model"));
        left.remove(at);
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
    // The part beside an occurrence of its name is the only one of that name in the piece of the street.
    assert!(whole.contains_key("street/yard/bench#2/lamp"));
    let description = street.description("street-one-green.json");
    let lamp = occurrence(&description, "street/yard/bench#2/lamp");
    let street_piece = Path::new(&piece(&description, "street"))
        .file_stem()
        .unwrap()
        .to_owned();
    let street_piece = street_piece.to_string_lossy();
    assert_eq!(lamp["holder"], "street");
    assert_eq!(lamp["parent"], format!("{street_piece}/yard/bench"));
    assert_eq!(occurrence(&description, "street")["parent"], Value::Null);
    assert_eq!(
        occurrence(&description, "street/north")["parent"],
        street_piece.as_ref()
    );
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

/// A shelf with the room over it.
const SHELF: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('shelf', {
		ka.box(1.2, 0.04, 0.3):move(0, 1, 0),
		ka.part('over', { ka.volume('room', 1.1, 0.4, 0.3):turn('y', 90):move(0, 1.2, 0) }),
		ka.point('hook'):move(0, 0.9, 0),
	})
end })
";

const STORE: &str = "\
local shelf = require('./shelf')

return ka.model({ version = 1, make = function()
	local one = shelf:make()
	return ka.part('store', {
		one:move(-2, 0, 0):named('left'),
		one:move(2, 0, 0):named('right'),
		ka.volume('door', 0.9, 2.1, 0.1):move(0, 1.05, 3),
	})
end })
";

#[test]
fn the_description_says_the_volumes_of_each_piece() {
    for (option, extension) in [("--pieces", "glb"), ("--pieces=fbx", "fbx")] {
        let street = Street::new();
        street.put("shelf.luau", SHELF);
        street.put("store.luau", STORE);
        ended(&street.run(&["export", "store.luau", option]), 0);
        let description = street.description("store.json");
        let shelf = piece(&description, "store/left");
        assert_eq!(piece(&description, "store/right"), shelf);
        let store = piece(&description, "store");
        let name = |file: &str| {
            let name = Path::new(file).file_stem().unwrap();
            name.to_str().unwrap().to_owned()
        };
        // Once for a piece, however many times it is placed, by the path of its part there.
        let expected = [
            (
                &shelf,
                format!("{}/over/room", name(&shelf)),
                [1.1, 0.4, 0.3],
            ),
            (&store, format!("{}/door", name(&store)), [0.9, 2.1, 0.1]),
        ];
        let volumes = description["volumes"].as_array().unwrap();
        assert_eq!(volumes.len(), expected.len(), "{volumes:?}");
        for (volume, (file, path, sides)) in volumes.iter().zip(&expected) {
            assert!(file.ends_with(extension), "{file}");
            assert_eq!(volume["piece"], **file);
            assert_eq!(volume["path"], *path);
            assert_eq!(numbers(&volume["box"]), sides);
            // The part that it names carries that box.
            let model = street.read(file);
            let part = &model.parts[model.part_at(path).expect("its part")];
            let size = part.volume_size().expect("its volume");
            assert!(size.abs_diff_eq(Vec3::from(*sides), 1e-5), "{size}");
        }
    }
}

#[test]
fn a_model_without_a_volume_says_none() {
    let street = Street::new();
    ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    let description = street.description("street.json");
    assert_eq!(description["volumes"], serde_json::json!([]));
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
    let without_benches = without_benches();
    street.put("street.luau", &without_benches);
    fs::remove_file(street.at(&lamp)).unwrap();
    let output = street.run(&["export", "street.luau", "--pieces", "--json"]);
    ended(&output, 0);
    assert!(!street.at(&bench).exists());
    let removed = document(&output)["removed"].clone();
    assert_eq!(removed, serde_json::json!([bench]));

    street.put("street.luau", STREET);
    ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    street.put(&bench, "mine too");
    street.put("street.luau", &without_benches);
    let output = street.run(&["export", "street.luau", "--pieces"]);
    ended(&output, 0);
    assert_eq!(fs::read(street.at(&bench)).unwrap(), b"mine too");
    assert!(
        text(&output.stderr).contains(&bench),
        "{}",
        text(&output.stderr)
    );
}

/// The pieces of the description of an export, each by its file with what it holds.
fn piece_bytes(street: &Street, file: &str) -> BTreeMap<String, Vec<u8>> {
    let all = pieces(&street.description(file)).into_iter();
    all.map(|piece| {
        let bytes = fs::read(street.at(&piece)).unwrap();
        (piece, bytes)
    })
    .collect()
}

/// The piece of each occurrence.
fn by_occurrence(description: &Value) -> BTreeMap<String, String> {
    let all = occurrences(description).iter();
    all.map(|it| {
        let path = it["path"].as_str().unwrap().to_owned();
        (path, it["piece"].as_str().unwrap().to_owned())
    })
    .collect()
}

/// A name that two exports both use holds the same object in both.
#[track_caller]
fn no_name_holds_another(before: &BTreeMap<String, Vec<u8>>, after: &BTreeMap<String, Vec<u8>>) {
    for (piece, bytes) in before {
        if let Some(now) = after.get(piece) {
            assert!(now == bytes, "{piece} holds another object");
        }
    }
}

/// Lamps in a line, each a key, whether it is mirrored.
fn lamps(keys: &[(&str, bool)]) -> String {
    let lamps: Vec<String> = keys
        .iter()
        .enumerate()
        .map(|(at, (key, is_mirrored))| {
            let mirror = if *is_mirrored { ":mirror('x')" } else { "" };
            format!("\t\tone{mirror}:move({}, 0, 0):named('{key}'),\n", 3 * at)
        })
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

#[test]
fn a_mirrored_occurrence_put_first_renames_no_piece() {
    let street = Street::new();
    let plain = [("lamp_1", false), ("lamp_2", false), ("lamp_3", true)];
    street.put("line.luau", lamps(&plain));
    ended(&street.run(&["export", "line.luau", "--pieces"]), 0);
    let before = street.description("line.json");
    let bytes = piece_bytes(&street, "line.json");
    // A plain lamp, a mirrored one, and the line.
    assert_eq!(bytes.len(), 3);

    let first = [("lamp_3", true), ("lamp_1", false), ("lamp_2", false)];
    street.put("line.luau", lamps(&first));
    ended(&street.run(&["export", "line.luau", "--pieces"]), 0);
    let after = street.description("line.json");
    let mut paths = by_occurrence(&before);
    paths.remove("line");
    let mut now = by_occurrence(&after);
    now.remove("line");
    assert_eq!(now, paths);
    no_name_holds_another(&bytes, &piece_bytes(&street, "line.json"));
}

#[test]
fn renamed_keys_rename_no_piece() {
    let street = Street::new();
    let keys = [("lamp_1", false), ("lamp_2", true), ("lamp_3", false)];
    street.put("line.luau", lamps(&keys));
    ended(&street.run(&["export", "line.luau", "--pieces"]), 0);
    let before = by_occurrence(&street.description("line.json"));
    let bytes = piece_bytes(&street, "line.json");

    let renamed = [("zinc", false), ("amber", true), ("moss", false)];
    street.put("line.luau", lamps(&renamed));
    ended(&street.run(&["export", "line.luau", "--pieces"]), 0);
    let after = by_occurrence(&street.description("line.json"));
    for ((old, _), (new, _)) in keys.iter().zip(&renamed) {
        let [old, new] = [old, new].map(|key| format!("line/{key}"));
        assert_eq!(after[&new], before[&old], "{old} became {new}");
    }
    no_name_holds_another(&bytes, &piece_bytes(&street, "line.json"));
}

/// A wooden bench whose triangle has no texture coordinates: a texture worn on it is laid along the
/// axes, and depends on how it is turned.
fn wooden() -> String {
    gltf(
        serde_json::json!([{ "name": "bench", "mesh": 0 }]),
        serde_json::json!({
            "materials": [{ "name": "wood" }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "material": 0 }] }],
        }),
    )
}

/// Two wooden benches, one of them turned, in this order.
fn yard(is_turned_first: bool) -> String {
    let plain = "\t\tone:named('plain'),\n";
    let turned = "\t\tone:turn('y', 90):move(3, 0, 0):named('turned'),\n";
    let both = if is_turned_first {
        [turned, plain]
    } else {
        [plain, turned]
    };
    format!(
        "local bench = ka.file('./wooden.gltf')\n\n\
         return ka.model({{ version = 1, make = function()\n\
         \tlocal one = bench:make()\n\
         \treturn ka.part('yard', {{\n{}\t}})\n\
         end }})\n",
        both.concat()
    )
}

fn picture() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(4, 4, |x, y| image::Rgb([40 * x as u8, 40 * y as u8, 90]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}

impl Street {
    /// The yard, with a variant that wears oak on its benches.
    fn with_yard(&self, is_turned_first: bool) {
        self.put("wooden.gltf", wooden());
        self.put("oak.png", picture());
        self.put("yard.luau", yard(is_turned_first));
        self.put(
            "kassets/variants/oak-yard.toml",
            "version = 1\nname = \"Oak yard\"\nmodel = \"yard.luau\"\n\n\
             [[change]]\non = { material = \"wood (wooden)\" }\ntexture = { color = \"oak.png\" }\n\
             pattern = 1\n",
        );
    }
}

#[test]
fn a_turned_occurrence_put_first_renames_no_piece() {
    let street = Street::new();
    street.with_yard(false);
    let export = ["export", "yard.luau", "--variant", "Oak yard", "--pieces"];
    ended(&street.run(&export), 0);
    let before = by_occurrence(&street.description("yard-oak-yard.json"));
    let bytes = piece_bytes(&street, "yard-oak-yard.json");
    // The two benches are laid otherwise: they are two pieces.
    assert_eq!(bytes.len(), 3, "{before:?}");

    street.put("yard.luau", yard(true));
    ended(&street.run(&export), 0);
    let after = by_occurrence(&street.description("yard-oak-yard.json"));
    assert_eq!(after, before);
    no_name_holds_another(&bytes, &piece_bytes(&street, "yard-oak-yard.json"));
}

#[test]
fn a_picture_is_in_its_pieces_in_glb_and_in_fbx() {
    let street = Street::new();
    street.with_yard(false);
    let export = ["export", "yard.luau", "--variant", "Oak yard", "--pieces"];
    ended(&street.run(&export), 0);
    let description = street.description("yard-oak-yard.json");
    let bench = street.read(&piece(&description, "yard/plain"));
    assert_eq!(bench.textures.len(), 1, "{:?}", bench.textures);

    let fbx = [
        "export",
        "yard.luau",
        "--variant",
        "Oak yard",
        "--pieces=fbx",
        "--to",
        "fbx.json",
    ];
    ended(&street.run(&fbx), 0);
    let description = street.description("fbx.json");
    for path in ["yard/plain", "yard/turned"] {
        let piece = piece(&description, path);
        let stem = Path::new(&piece).file_stem().unwrap().to_string_lossy();
        let pictures = street.names_in(&format!("fbx_pieces/{stem}_textures"));
        assert_eq!(pictures.len(), 1, "{pictures:?}");
        let bench = street.read(&piece);
        assert_eq!(bench.textures.len(), 1, "{piece}");
    }
}

#[test]
fn a_variant_placed_on_an_assembly_reaches_its_lamps_wherever_it_is() {
    let street = Street::new();
    street.put(
        "kassets/variants/odd-row.toml",
        "version = 1\nname = \"Odd row\"\nmodel = \"row.luau\"\n\n\
         [[change]]\non = { object = \"row/lamp_2\" }\ntint = \"#00aa00\"\n",
    );
    street.put(
        "avenue.luau",
        "local row = require('./row')\n\n\
         return ka.model({ version = 1, make = function()\n\
         \tlocal one = row:make({}, { variant = 'odd-row' })\n\
         \treturn ka.part('avenue', { one:named('a'), one:move(0, 0, 6):named('b') })\n\
         end })\n",
    );
    ended(&street.run(&["export", "avenue.luau", "--pieces"]), 0);
    let description = street.description("avenue.json");
    for lamp in ["lamp_1", "lamp_2", "lamp_3"] {
        let [a, b] = ["a", "b"].map(|row| piece(&description, &format!("avenue/{row}/{lamp}")));
        assert_eq!(a, b, "{lamp}");
    }
    let [one, two] = ["lamp_1", "lamp_2"].map(|it| piece(&description, &format!("avenue/a/{it}")));
    assert_ne!(one, two);
    // The avenue, the row, a lamp and a green one.
    assert_eq!(pieces(&description).len(), 4);
}

#[test]
fn everything_hidden_is_refused() {
    let street = Street::new();
    street.put(
        "kassets/variants/gone-9f8e.toml",
        "version = 1\nname = \"Gone\"\nmodel = \"street.luau\"\n\n\
         [[change]]\non = { object = \"street\" }\nhidden = true\n",
    );
    let before = street.files();
    let output = street.run(&["export", "street.luau", "--variant", "Gone", "--pieces"]);
    assert_ne!(output.status.code(), Some(0));
    assert!(
        text(&output.stderr).contains("hidden"),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(street.files(), before);
}

#[test]
fn a_changed_piece_is_said_by_check_and_all() {
    let street = Street::new();
    ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    let lamp = piece(&street.description("street.json"), "street/north/lamp_1");
    street.put(&lamp, "mine");
    let before = street.files();

    for args in [
        &["export", "--all", "--check", "--json"][..],
        &["export", "--all", "--trust", "--json"][..],
    ] {
        let output = street.run(args);
        assert_ne!(output.status.code(), Some(0));
        let said = document(&output);
        let entry = &said["exports"][0];
        let problem = entry["problem"].as_str().unwrap_or_default();
        assert!(problem.contains(&lamp), "{entry}");
        assert_eq!(street.files(), before);
    }
    let output = street.run(&["export", "--all", "--check"]);
    assert!(
        text(&output.stdout).contains(&lamp),
        "{}",
        text(&output.stdout)
    );
}

#[test]
fn all_says_the_pieces_it_takes_away() {
    let street = Street::new();
    ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    let bench = piece(
        &street.description("street.json"),
        "street/benches/bench_door",
    );
    street.put("street.luau", without_benches());
    let output = street.run(&["export", "--all", "--trust", "--json"]);
    ended(&output, 0);
    assert!(!street.at(&bench).exists());
    let said = document(&output);
    assert_eq!(said["exports"][0]["removed"], serde_json::json!([bench]));

    street.put("street.luau", STREET);
    ended(&street.run(&["export", "--all", "--trust"]), 0);
    street.put("street.luau", without_benches());
    let output = street.run(&["export", "--all", "--trust"]);
    ended(&output, 0);
    let said = text(&output.stdout);
    assert!(
        said.contains(&format!("{bench}: no longer used, taken away")),
        "{said}"
    );
}

#[test]
fn a_record_that_names_a_file_out_of_its_pieces_is_not_understood() {
    let street = Street::new();
    ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    let bench = piece(
        &street.description("street.json"),
        "street/benches/bench_door",
    );
    // A record from elsewhere says that a file of the project is one of its pieces, as it is.
    let records = street.names_in("kassets/exports").into_iter();
    let records: Vec<String> = records.filter(|it| it.ends_with(".toml")).collect();
    let record = format!("kassets/exports/{}", records[0]);
    let said = String::from_utf8(fs::read(street.at(&record)).unwrap()).unwrap();
    let name = bench.strip_prefix("street_pieces/").unwrap();
    assert!(said.contains(&format!("\"{bench}\"")), "{said}");
    for (file, at) in [
        ("notes.txt", "notes.txt"),
        ("../notes.txt", "notes.txt"),
        (
            &*format!("street_pieces/old/{name}"),
            &*format!("street_pieces/old/{name}"),
        ),
    ] {
        street.put(at, fs::read(street.at(&bench)).unwrap());
        street.put(
            &record,
            said.replace(&format!("\"{bench}\""), &format!("\"{file}\"")),
        );
        street.put("street.luau", without_benches());
        let output = street.run(&["export", "--all", "--trust", "--json"]);
        assert_ne!(output.status.code(), Some(0));
        let unread = document(&output)["unread_records"].clone();
        assert_eq!(unread[0]["file"], record.as_str(), "{file}: {unread}");
        assert!(street.at(at).exists(), "{file}");
        street.put("street.luau", STREET);
    }
}

#[test]
fn a_piece_is_an_export_for_the_library_and_for_ka_file() {
    let street = Street::new();
    ended(&street.run(&["export", "street.luau", "--pieces"]), 0);
    let lamp = piece(&street.description("street.json"), "street/north/lamp_1");
    let output = street.run(&["search", "lamp", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    let exports = found["exports"].as_array().unwrap().iter();
    let exports: Vec<&str> = exports.map(|it| it["file"].as_str().unwrap()).collect();
    assert!(exports.contains(&lamp.as_str()), "{found}");
    assert!(
        !found["files"].to_string().contains("street_pieces"),
        "{found}"
    );

    street.put(
        "peek.luau",
        format!(
            "local lamp = ka.file('./{lamp}')\n\n\
             return ka.model({{ version = 1, make = function()\n\
             \treturn ka.part('peek', {{ lamp:make() }})\n\
             end }})\n"
        ),
    );
    let output = street.run(&["export", "peek.luau"]);
    assert_ne!(output.status.code(), Some(0));
    let said = text(&output.stderr);
    assert!(said.contains("is an export of"), "{said}");
}
