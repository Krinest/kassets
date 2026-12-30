//! An assembly cut in pieces, from the model of a real script: a model for each source, and a
//! description that says where each occurrence goes. Nothing writes the pieces in a project any more:
//! the tests write them, to read them back.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use kassets_core::changes::Places;
use kassets_core::glam::{Mat4, Quat, Vec3};
use kassets_core::pieces::{self, Format};
use kassets_core::trust::Runnable;
use kassets_core::variants::Variants;
use kassets_core::{Folder, Limits, Model, export, fbx, glb, read_model, zones};
use kassets_script::{Asked, Files, Stop};
use serde_json::Value;
use tempfile::TempDir;

use common::{command, gltf, text};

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
local lamp = require('./lamp.kasset')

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
local row = require('./row.kasset')
local lamp = require('./lamp.kasset')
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
        "local lamp = require('./lamp.kasset')\n\n\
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
        street.put("lamp.kasset", LAMP);
        street.put("row.kasset", ROW);
        street.put("street.kasset", STREET);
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
            "version = 1\nname = \"Red lamp\"\nmodel = \"lamp.kasset\"\n\n\
             [[change]]\non = \"model\"\ntint = \"#aa0000\"\n",
        );
        street.put(
            "kassets/variants/one-green-1a2b.toml",
            "version = 1\nname = \"One green\"\nmodel = \"street.kasset\"\n\n\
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

    /// Cuts the model of a script in pieces, as an export in pieces did: the description, and each
    /// piece in `<name>_pieces/` beside it, with its pictures when it is an FBX. The variant is said by
    /// its file.
    fn cut(
        &self,
        script: &str,
        variant: Option<&str>,
        format: Format,
        description: &str,
    ) -> Result<(), String> {
        let folder = Folder::open(self.project.path())
            .unwrap()
            .known_as_project();
        let runnable = Runnable::named(&folder, &folder.root().join(script)).unwrap();
        let variant = variant.map(|file| Variants::of(&folder).unwrap().open(file).unwrap());
        let changes = variant.map(|it| it.changes).unwrap_or_default();
        let asked = Asked {
            kept: changes.choices().clone(),
            ..Asked::default()
        };
        let limits = kassets_script::Limits::default();
        let made = kassets_script::model(
            &runnable,
            &asked,
            &limits,
            &Stop::default(),
            &mut Files::default(),
        );
        let made = made.map_err(|error| error.to_string())?;
        let (model, _) = zones::on(&made.reading.model, &changes);
        let looks = Places::of(&model).looks(&changes);
        let seen = export::as_seen(&model, &looks, &folder, &Limits::default());
        let seen = seen.map_err(|error| error.to_string())?;
        let of = pieces::Of {
            model: &model,
            changes: &changes,
            made_of: &made.made_of,
            root: folder.root(),
        };
        let into = pieces::folder_of(Path::new(description)).unwrap();
        let cut = pieces::cut(&of, &seen, &into, format).map_err(|error| error.to_string())?;
        self.put(description, &cut.description);
        for (piece, model) in cut.each() {
            let path = self.at(description).with_file_name(piece);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let written = match format {
                Format::Glb => glb::write(&model, &path, &glb::Options::default()),
                Format::Fbx => fbx::write(&model, &path, false),
            };
            written.map_err(|error| format!("{piece}: {error}"))?;
        }
        Ok(())
    }

    /// The description that a cut wrote.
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
    street.put("line.kasset", ten(&keys));
    street
        .cut("line.kasset", None, Format::Glb, "line.json")
        .unwrap();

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

    // The same in FBX.
    street
        .cut("line.kasset", None, Format::Fbx, "in-fbx.json")
        .unwrap();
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
    let green = Some("one-green-1a2b");
    let description = "street-one-green.json";
    street
        .cut("street.kasset", green, Format::Glb, description)
        .unwrap();
    let whole = [
        "export",
        "street.kasset",
        "--variant",
        "One green",
        "--to",
        "whole.glb",
    ];
    ended(&street.run(&whole), 0);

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
    street
        .cut("street.kasset", None, Format::Glb, "street.json")
        .unwrap();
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
    let green = Some("one-green-1a2b");
    let description = "street-one-green.json";
    street
        .cut("street.kasset", green, Format::Glb, description)
        .unwrap();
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
    street.put("line.kasset", as_given(&keys));
    street
        .cut("line.kasset", None, Format::Glb, "line.json")
        .unwrap();
    let before = pieces(&street.description("line.json"));
    let files = street.names_in("line_pieces");

    // One more, another key and another place.
    keys.push(("lamp_11".to_owned(), 40.0));
    keys[0].0 = "lamp_first".to_owned();
    keys[1].1 = -2.0;
    street.put("line.kasset", as_given(&keys));
    street
        .cut("line.kasset", None, Format::Glb, "line.json")
        .unwrap();
    let after = street.description("line.json");
    assert_eq!(occurrences(&after).len(), 12);
    assert_eq!(pieces(&after), before);
    assert_eq!(street.names_in("line_pieces"), files);
}

#[test]
fn the_description_tells_no_path_of_the_machine() {
    let [one, two] = [Street::new(), Street::new()];
    for street in [&one, &two] {
        street
            .cut("street.kasset", None, Format::Glb, "street.json")
            .unwrap();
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
        !said.contains(".kasset") && !said.contains("kassets/"),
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
    one.cut("street.kasset", None, Format::Glb, "street.json")
        .unwrap();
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
local shelf = require('./shelf.kasset')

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
    for (format, extension) in [(Format::Glb, "glb"), (Format::Fbx, "fbx")] {
        let street = Street::new();
        street.put("shelf.kasset", SHELF);
        street.put("store.kasset", STORE);
        street
            .cut("store.kasset", None, format, "store.json")
            .unwrap();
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
fn a_source_that_draws_nothing_has_a_file_for_its_volumes() {
    let street = Street::new();
    street.put(
        "marks.kasset",
        "return ka.model({ version = 1, make = function()
	return ka.part('marks', { ka.volume('col_door', ka.box(0.9, 2.1, 0.1):move(0, 1.05, 0)) })
end })
",
    );
    street.put(
        "hall.kasset",
        "local marks = require('./marks.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('hall', { ka.box(4, 0.1, 4), marks:make():move(0, 0, 2) })
end })
",
    );
    street
        .cut("hall.kasset", None, Format::Glb, "hall.json")
        .unwrap();
    let description = street.description("hall.json");
    let marks = piece(&description, "hall/marks");
    assert_ne!(marks, piece(&description, "hall"));
    // Its volume is in it, under the part that holds it, with its name.
    let model = street.read(&marks);
    let path = format!(
        "{}/col_door",
        Path::new(&marks).file_stem().unwrap().to_str().unwrap()
    );
    assert!(model.part_at(&path).is_some(), "{path}: {:?}", model.parts);
    // A shape is in the file alone: the description says the boxes.
    assert_eq!(description["volumes"], serde_json::json!([]));
}

#[test]
fn a_model_without_a_volume_says_none() {
    let street = Street::new();
    street
        .cut("street.kasset", None, Format::Glb, "street.json")
        .unwrap();
    let description = street.description("street.json");
    assert_eq!(description["volumes"], serde_json::json!([]));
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
        "local lamp = require('./lamp.kasset')\n\n\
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
    street.put("line.kasset", lamps(&plain));
    street
        .cut("line.kasset", None, Format::Glb, "line.json")
        .unwrap();
    let before = street.description("line.json");
    let bytes = piece_bytes(&street, "line.json");
    // A plain lamp, a mirrored one, and the line.
    assert_eq!(bytes.len(), 3);

    let first = [("lamp_3", true), ("lamp_1", false), ("lamp_2", false)];
    street.put("line.kasset", lamps(&first));
    street
        .cut("line.kasset", None, Format::Glb, "line.json")
        .unwrap();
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
    street.put("line.kasset", lamps(&keys));
    street
        .cut("line.kasset", None, Format::Glb, "line.json")
        .unwrap();
    let before = by_occurrence(&street.description("line.json"));
    let bytes = piece_bytes(&street, "line.json");

    let renamed = [("zinc", false), ("amber", true), ("moss", false)];
    street.put("line.kasset", lamps(&renamed));
    street
        .cut("line.kasset", None, Format::Glb, "line.json")
        .unwrap();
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
        self.put("yard.kasset", yard(is_turned_first));
        self.put(
            "kassets/variants/oak-yard.toml",
            "version = 1\nname = \"Oak yard\"\nmodel = \"yard.kasset\"\n\n\
             [[change]]\non = { material = \"wood (wooden)\" }\ntexture = { color = \"oak.png\" }\n\
             pattern = 1\n",
        );
    }
}

#[test]
fn a_turned_occurrence_put_first_renames_no_piece() {
    let street = Street::new();
    street.with_yard(false);
    let cut = || {
        street.cut(
            "yard.kasset",
            Some("oak-yard"),
            Format::Glb,
            "yard-oak-yard.json",
        )
    };
    cut().unwrap();
    let before = by_occurrence(&street.description("yard-oak-yard.json"));
    let bytes = piece_bytes(&street, "yard-oak-yard.json");
    // The two benches are laid otherwise: they are two pieces.
    assert_eq!(bytes.len(), 3, "{before:?}");

    street.put("yard.kasset", yard(true));
    cut().unwrap();
    let after = by_occurrence(&street.description("yard-oak-yard.json"));
    assert_eq!(after, before);
    no_name_holds_another(&bytes, &piece_bytes(&street, "yard-oak-yard.json"));
}

#[test]
fn a_picture_is_in_its_pieces_in_glb_and_in_fbx() {
    let street = Street::new();
    street.with_yard(false);
    let oak = Some("oak-yard");
    street
        .cut("yard.kasset", oak, Format::Glb, "yard-oak-yard.json")
        .unwrap();
    let description = street.description("yard-oak-yard.json");
    let bench = street.read(&piece(&description, "yard/plain"));
    assert_eq!(bench.textures.len(), 1, "{:?}", bench.textures);

    street
        .cut("yard.kasset", oak, Format::Fbx, "fbx.json")
        .unwrap();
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
        "version = 1\nname = \"Odd row\"\nmodel = \"row.kasset\"\n\n\
         [[change]]\non = { object = \"row/lamp_2\" }\ntint = \"#00aa00\"\n",
    );
    street.put(
        "avenue.kasset",
        "local row = require('./row.kasset')\n\n\
         return ka.model({ version = 1, make = function()\n\
         \tlocal one = row:make({}, { variant = 'odd-row' })\n\
         \treturn ka.part('avenue', { one:named('a'), one:move(0, 0, 6):named('b') })\n\
         end })\n",
    );
    street
        .cut("avenue.kasset", None, Format::Glb, "avenue.json")
        .unwrap();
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
        "version = 1\nname = \"Gone\"\nmodel = \"street.kasset\"\n\n\
         [[change]]\non = { object = \"street\" }\nhidden = true\n",
    );
    let cut = street.cut(
        "street.kasset",
        Some("gone-9f8e"),
        Format::Glb,
        "street.json",
    );
    let why = cut.unwrap_err();
    assert!(why.contains("hidden"), "{why}");
}

/// The record that a beta wrote of an export in pieces, and its files.
const IN_PIECES: &str = "\
version = 1
file = \"street.json\"
script = \"street.kasset\"
detail = \"fine\"
made = \"0000000000000000000000000000000000000000000000000000000000000000\"
content = \"0000000000000000000000000000000000000000000000000000000000000000\"
size = 2
sources = [
  \"street.kasset\",
]
pieces = [
  { file = \"street_pieces/street-0b7e51c2.glb\", content = \"0000000000000000000000000000000000000000000000000000000000000000\" },
]
";

#[test]
fn a_record_of_an_export_in_pieces_is_not_understood_and_its_files_are_left() {
    let street = Street::new();
    street.put("kassets/exports/street-9d1c.toml", IN_PIECES);
    street.put("street.json", "{}");
    street.put("street_pieces/street-0b7e51c2.glb", "a piece");
    let before = street.files();
    for args in [
        &["export", "--all", "--check", "--json"][..],
        &["export", "--all", "--trust", "--json"][..],
    ] {
        let output = street.run(args);
        ended(&output, 3);
        let said: Value = serde_json::from_slice(&output.stdout).unwrap();
        let unread = &said["unread_records"][0];
        assert_eq!(unread["file"], "kassets/exports/street-9d1c.toml", "{said}");
        let why = unread["message"].as_str().unwrap();
        assert!(why.contains("in pieces"), "{why}");
        assert_eq!(street.files(), before);
    }
    // An export of the street goes beside it, and leaves them.
    let output = street.run(&["export", "street.kasset"]);
    ended(&output, 0);
    let mut now = street.files();
    now.retain(|path, _| before.contains_key(path));
    assert_eq!(now, before);
    assert!(street.at("street.glb").is_file());
}
