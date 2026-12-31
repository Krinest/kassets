//! What holds two parts together, or one to the outside, as `docs/fixings.md` says it: in a build, and in what the
//! commands say of it.

#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use kassets_core::glam::{Mat4, Quat, Vec3};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, gltf, text};

const BUILD: &str = "kassets/build";
const ON: &str = "[modules]\ndestruction = true\n";
const OFF: &str = "[modules]\ndestruction = false\n";

const HOLDS: &str = ":holds('post', 'leaf')";

/// A leaf on two hinges, 5 mm from its post, which stands in the ground.
const GATE: &str = "\
local oak = ka.material('oak', { tint = '#8a5a3c' })
local tin = ka.material('tin', { tint = '#c0c0c8' })
local timber = ka.matter('timber', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	local post = ka.part('post', { ka.box(0.12, 1.4, 0.12):paint(oak) }, { matter = timber })
	local leaf = ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0):paint(tin) }, { matter = timber })
	local hinge = ka.point('hinge', { role = 'hinge' }):holds('post', 'leaf')
	return ka.part('gate', {
		post:move(0, 0.7, 0),
		leaf:move(0.065, 0.7, 0),
		hinge:move(0.0625, 1.1, 0):named('hinge_top'),
		hinge:move(0.0625, 0.3, 0):named('hinge_low'),
		ka.point('foot', { role = 'footing' }):anchors('post'),
	})
end })
";

/// The same, without a word of what holds.
fn bare_gate() -> String {
    GATE.replace(HOLDS, "").replace(":anchors('post')", "")
}

/// A variant of the gate that hides these parts of it.
fn hides(parts: &[&str]) -> String {
    let mut text = "version = 1\nname = \"Some\"\nmodel = \"gate.kasset\"\n".to_owned();
    for part in parts {
        let change = format!("\n[[change]]\non = {{ object = \"gate/{part}\" }}\nhidden = true\n");
        text.push_str(&change);
    }
    text
}

struct Yard {
    project: TempDir,
    home: TempDir,
}

impl Yard {
    fn new(says: &str, files: &[(&str, &str)]) -> Self {
        let yard = Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        yard.put("kassets.toml", says);
        for (name, content) in files {
            yard.put(name, content);
        }
        yard
    }

    fn at(&self, name: &str) -> PathBuf {
        self.project.path().join(name)
    }

    fn put(&self, name: &str, content: &str) {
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

    /// What a command that ends with this code says, as JSON.
    #[track_caller]
    fn says(&self, args: &[&str], code: i32) -> Value {
        let output = self.run(args);
        let error = text(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{error}");
        document(&output)
    }

    #[track_caller]
    fn builds(&self, script: &str) -> Value {
        self.says(&["export", script, "--engine", "--json"], 0)
    }

    fn index(&self) -> Value {
        serde_json::from_slice(&self.files()["index.json"]).unwrap()
    }

    /// The description of an output, by its identity.
    #[track_caller]
    fn output(&self, id: &str) -> Value {
        let index = self.index();
        let mut outputs = index["outputs"].as_array().unwrap().iter();
        let output = outputs.find(|it| it["id"] == id);
        let output = output.unwrap_or_else(|| panic!("no {id}: {index:#}"));
        let file = output["file"].as_str().unwrap();
        serde_json::from_slice(&self.files()[file]).unwrap()
    }

    /// The pieces of a part of an output, by their identities.
    #[track_caller]
    fn part(&self, output: &str, id: &str) -> Part {
        let described = self.output(output);
        let file = described["pieces"]["file"].as_str().unwrap();
        Part::read(&self.files()[file], id)
    }

    /// The files of the build, by their paths, with what they hold.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let build = self.at(BUILD);
        let mut files = BTreeMap::new();
        for folder in ["", "outputs", "models", "pieces"] {
            let Ok(all) = fs::read_dir(build.join(folder)) else {
                continue;
            };
            for file in all.map(|it| it.unwrap().path()).filter(|it| it.is_file()) {
                let name = file.strip_prefix(&build).unwrap().to_str().unwrap();
                files.insert(name.to_owned(), fs::read(&file).unwrap());
            }
        }
        files
    }
}

type Point = [f32; 3];

/// What a game reads of a broken part, by `docs/pieces.md` alone.
struct Part {
    made_from: String,
    centres: Vec<Point>,
    /// The two pieces of each contact in the part, with the ends of its cracks.
    contacts: Vec<([usize; 2], Vec<[Point; 2]>)>,
}

impl Part {
    #[track_caller]
    fn read(file: &[u8], id: &str) -> Self {
        let whole = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let real = |at: usize| f32::from_bits(whole(at) as u32);
        let table = |table: usize| whole(12 + 8 * table);
        let mut rows = (0..whole(16)).map(|row| table(0) + 56 * row);
        let row = rows.find(|&row| {
            let start = table(12) + whole(row);
            file[start..start + whole(row + 4)] == *id.as_bytes()
        });
        let row = row.unwrap_or_else(|| panic!("no part {id}"));
        let (first, count) = (whole(row + 8), whole(row + 12));
        let pieces = (first..first + count).map(|piece| table(2) + 40 * piece);
        let (from, contacts) = (whole(row + 16), whole(row + 20));
        let contacts = (from..from + contacts).map(|contact| table(4) + 44 * contact);
        let point = |at: usize| [0, 4, 8].map(|more| real(at + more));
        let digits = file[row + 24..row + 56].iter();
        Self {
            made_from: digits.map(|byte| format!("{byte:02x}")).collect(),
            centres: pieces.map(|at| point(at + 4)).collect(),
            contacts: contacts
                .map(|at| {
                    let two = [whole(at) - first, whole(at + 4) - first];
                    let cracks = (whole(at + 36)..).take(whole(at + 40));
                    let cracks = cracks.map(|crack| table(5) + 24 * crack);
                    (two, cracks.map(|at| [point(at), point(at + 12)]).collect())
                })
                .collect(),
        }
    }

    /// The pieces that still hold to these, once some came off.
    fn held_by(&self, from: &[usize], gone: &[usize]) -> BTreeSet<usize> {
        let mut held: BTreeSet<usize> = from.iter().copied().collect();
        held.retain(|piece| !gone.contains(piece));
        loop {
            let before = held.len();
            for (two, _) in &self.contacts {
                let is_there = two.iter().all(|piece| !gone.contains(piece));
                if is_there && two.iter().any(|piece| held.contains(piece)) {
                    held.extend(two);
                }
            }
            if held.len() == before {
                return held;
            }
        }
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn ids(list_of: &Value) -> Vec<&str> {
    let all = list(list_of).iter();
    all.map(|it| it["id"].as_str().unwrap()).collect()
}

fn piece_of(end: &Value) -> usize {
    end["piece"].as_u64().unwrap() as usize
}

/// The findings of one kind, each by its object and its message.
fn said<'a>(findings: &'a Value, kind: &str) -> Vec<(&'a str, &'a str)> {
    let all = list(findings).iter().filter(|it| it["kind"] == kind);
    all.map(|it| {
        (
            it["object"].as_str().unwrap(),
            it["message"].as_str().unwrap(),
        )
    })
    .collect()
}

/// A point may be near a crack, which is said too.
fn nothing_is_left_out(report: &Value) -> bool {
    let mut lost = list(&report["lost"]).iter().filter_map(Value::as_str);
    lost.all(|what| what.contains("is between the pieces"))
}

#[test]
fn a_build_holds_the_fixings() {
    let yard = Yard::new(ON, &[("gate.kasset", GATE)]);
    let report = yard.builds("gate.kasset");
    assert!(nothing_is_left_out(&report));
    let output = yard.output("gate");
    let (post, leaf) = (yard.part("gate", "post"), yard.part("gate", "leaf"));
    let fixings = list(&output["fixings"]);
    assert_eq!(ids(&output["fixings"]), ["hinge_top", "hinge_low", "foot"]);
    assert_eq!(output["fixings_left_out"], Value::Null);
    let turn = json!([0, 0, 0, 1]);
    for (fixing, height) in fixings.iter().zip([0.4, -0.4]) {
        let pieces = [0_usize, 1].map(|end| fixing["between"][end]["piece"].clone());
        let wanted = json!([
            { "path": ["post"], "position": [0.0625, height, 0], "rotation": turn,
              "piece": pieces[0], "made_from": post.made_from },
            { "path": ["leaf"], "position": [-0.0025, height, 0], "rotation": turn,
              "piece": pieces[1], "made_from": leaf.made_from },
        ]);
        assert_eq!(fixing["between"], wanted);
        // The piece is on that side of its part, at that height.
        for (end, part) in [(0_usize, &post), (1, &leaf)] {
            let [_, y, _] = part.centres[piece_of(&fixing["between"][end])];
            assert!((f64::from(y) - height).abs() < 0.25, "{y}, not {height}");
        }
    }
    // An anchor is no fixing that lost an end: it has no list of ends.
    let foot = fixings[2].as_object().unwrap();
    let names: BTreeSet<&str> = foot.keys().map(String::as_str).collect();
    assert_eq!(names, BTreeSet::from(["anchored", "id", "to"]));
    assert_eq!(foot["to"], "outside");
    let end = &foot["anchored"];
    assert_eq!(end["path"], json!(["post"]));
    assert_eq!(end["position"], json!([0, -0.7, 0]));
    assert_eq!(end["made_from"], json!(post.made_from));
    assert!(post.centres[piece_of(end)][1] < -0.4);

    // The rest is that of the script that says none of it.
    let bare = Yard::new(ON, &[("gate.kasset", &bare_gate())]);
    bare.builds("gate.kasset");
    let (with, without) = (yard.files(), bare.files());
    for file in ["models/gate.fbx", "pieces/gate.pieces"] {
        assert!(with[file] == without[file], "{file}");
    }
    let mut output = output;
    output.as_object_mut().unwrap().remove("fixings");
    assert_eq!(output, bare.output("gate"));
}

#[test]
fn a_script_without_a_fixing_has_the_build_of_before() {
    for says in [ON, OFF] {
        let yard = Yard::new(says, &[("gate.kasset", &bare_gate())]);
        yard.builds("gate.kasset");
        for (name, bytes) in yard.files() {
            if name.ends_with(".json") {
                assert!(!text(&bytes).contains("fixing"), "{name}");
            }
        }
        // As it was written before there were any.
        let left_out = "\"left_out\": {\"destruction\":[\"gate\"]}";
        let index = text(&yard.files()["index.json"]);
        assert_eq!(index.contains(left_out), says == OFF, "{index}");
    }
}

#[test]
fn without_the_module_a_build_is_the_same_to_the_byte() {
    let yard = Yard::new(OFF, &[("gate.kasset", GATE)]);
    let bare = Yard::new(OFF, &[("gate.kasset", &bare_gate())]);
    let report = yard.builds("gate.kasset");
    bare.builds("gate.kasset");
    let (mut with, mut without) = (yard.files(), bare.files());
    // The index alone says that it was chosen.
    let [index, other] = [&mut with, &mut without].map(|files| files.remove("index.json").unwrap());
    assert!(with == without);
    let left_out = |index: &[u8]| {
        let mut index: Value = serde_json::from_slice(index).unwrap();
        let left_out = index.as_object_mut().unwrap().remove("left_out");
        (left_out, index)
    };
    let ((said, index), (other_said, other)) = (left_out(&index), left_out(&other));
    assert_eq!(index, other);
    let wanted = json!({ "destruction": ["gate"], "fixings": ["gate"] });
    assert_eq!(said, Some(wanted));
    assert_eq!(other_said, Some(json!({ "destruction": ["gate"] })));
    let lost: Vec<&str> = list(&report["lost"])
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let wanted = "gate: 3 fixings, \"hinge_top\" first, are left out, as kassets.toml says destruction = false";
    assert!(lost.contains(&wanted), "{lost:?}");

    // An output that has fixings alone is named too, and nothing else is broken there.
    let whole = GATE.replace(", { matter = timber }", "");
    yard.put("gate.kasset", &whole);
    yard.builds("gate.kasset");
    let wanted = json!({ "destruction": [], "fixings": ["gate"] });
    assert_eq!(yard.index()["left_out"], wanted);
    // `ka validate` has nothing to say, and `ka inspect` says that it is off.
    yard.says(&["validate", "gate.kasset", "--json"], 0);
    let page = text(&yard.run(&["inspect", "gate.kasset"]).stdout);
    let wanted = "destruction is off in kassets.toml: no fixing is kept";
    assert!(page.contains(wanted), "{page}");

    // Nobody chose: the build stops, with the line of the first one.
    let yard = Yard::new("", &[("gate.kasset", &whole)]);
    let output = yard.run(&["export", "gate.kasset", "--engine"]);
    assert_eq!(output.status.code(), Some(1));
    let error = text(&output.stderr);
    let wanted = "gate.kasset:7 asks for the module destruction";
    assert!(error.contains(wanted), "{error}");
    assert!(!yard.at("kassets").exists());
    let found = yard.says(&["inspect", "gate.kasset", "--json"], 0);
    assert_eq!(found["destruction"], false);
    let unsaid = list(&found["findings"]).iter();
    let unsaid = unsaid.filter(|it| it["kind"] == "module_not_said");
    assert_eq!(unsaid.count(), 1);
}

#[test]
fn a_large_count_has_its_commas() {
    let many = "\
return ka.model({ version = 1, make = function()
	local things = { ka.part('post', { ka.box(0.12, 1.4, 0.12) }) }
	for at = 1, 1200 do
		table.insert(things, ka.point('pin'):anchors('post'):named('pin_' .. at))
	end
	return ka.part('gate', things)
end })
";
    let yard = Yard::new(OFF, &[("gate.kasset", many)]);
    let report = yard.builds("gate.kasset");
    let wanted = "gate: 1,200 fixings, \"pin_1\" first, are left out, as kassets.toml says destruction = false";
    assert!(list(&report["lost"]).contains(&json!(wanted)), "{report:#}");
    // JSON has the number itself.
    let found = yard.says(&["inspect", "gate.kasset", "--json"], 0);
    assert_eq!(list(&found["fixings"]).len(), 1200);
    let page = text(&yard.run(&["inspect", "gate.kasset"]).stdout);
    assert!(page.contains("(1,200)"), "{page}");
}

#[test]
fn ten_gates_have_their_fixings_once() {
    let fence = "\
local gate = require('./gate.kasset')
return ka.model({ version = 1, make = function()
	local gates = {}
	for i = 1, 10 do
		gates[i] = gate:make():turn('y', i * 11):move(i / 3, 0, i / 7):named('gate_' .. i)
	end
	return ka.part('fence', gates)
end })
";
    let yard = Yard::new(ON, &[("gate.kasset", GATE), ("fence.kasset", fence)]);
    yard.builds("fence.kasset");
    assert_eq!(ids(&yard.index()["outputs"]), ["gate", "fence"]);
    let fence = yard.output("fence");
    assert_eq!(fence["fixings"], Value::Null);
    // Each is told by the occurrence that it is in, then by its point.
    let gates = list(&fence["nodes"]).iter();
    let gates = gates.filter(|node| node["output"] == "gate");
    let gate = yard.output("gate");
    let hinges = list(&gate["fixings"]).iter();
    let hinges: Vec<&Value> = hinges.filter(|it| it["between"].is_array()).collect();
    let mut all: BTreeSet<(&str, &str)> = BTreeSet::new();
    for gate in gates {
        for hinge in &hinges {
            all.insert((gate["id"].as_str().unwrap(), hinge["id"].as_str().unwrap()));
        }
    }
    assert_eq!(all.len(), 20);
}

/// A caster whose fork is the part that it gives, with a point on top.
const CASTER: &str = "\
local steel = ka.matter('steel', { pieces = 0.05 })
return ka.model({ version = 1, make = function()
	return ka.part('caster', {
		ka.box(0.06, 0.12, 0.06):move(0, 0.14, 0),
		ka.part('wheel', { ka.box(0.03, 0.08, 0.08):move(0, 0.04, 0) }),
		ka.point('plate'):move(0, 0.2, 0),
	}, { matter = steel })
end })
";

const TROLLEY: &str = "\
local caster = require('./caster.kasset')
return ka.model({ version = 1, make = function()
	local under = ka.point('under', { role = 'bolt' }):move(-0.3, -0.02, 0)
	local deck = ka.part('deck', { ka.box(0.8, 0.04, 0.5), under }):move(0, 0.22, 0)
	local left = caster:make():onto('plate', deck:point('under')):named('caster_left')
	return ka.part('trolley', {
		deck,
		left,
		left:point('plate'):named('bolt_left'):holds('deck', 'caster_left'),
	})
end })
";

const TRAIN: &str = "\
local trolley = require('./trolley.kasset')
return ka.model({ version = 1, make = function()
	local one = trolley:make():named('first')
	return ka.part('train', {
		one,
		ka.part('rail', { ka.box(1, 0.02, 0.02) }):move(-0.3, -0.01, 0),
		ka.point('chock'):holds('rail', 'first/caster_left/wheel'):move(-0.3, 0, 0),
	})
end })
";

#[test]
fn two_occurrences_are_held_together() {
    let files = [
        ("caster.kasset", CASTER),
        ("trolley.kasset", TROLLEY),
        ("train.kasset", TRAIN),
    ];
    let yard = Yard::new(ON, &files);
    assert!(nothing_is_left_out(&yard.builds("train.kasset")));
    let trolley = yard.output("trolley");
    let bolt = &trolley["fixings"][0];
    assert_eq!(bolt["id"], "bolt_left");
    let [deck, caster] = [0_usize, 1].map(|end| &bolt["between"][end]);
    assert_eq!(deck["path"], json!(["deck"]));
    assert_eq!(deck["position"], json!([-0.3, -0.02, 0]));
    // It is not broken, and nothing is said of a piece.
    assert_eq!(deck["piece"], Value::Null);
    assert_eq!(caster["path"], json!(["caster_left", ""]));
    assert_eq!(caster["position"], json!([0, 0.2, 0]));
    // Its piece is of the file of the other output.
    let fork = yard.part("caster", "");
    assert_eq!(caster["made_from"], json!(fork.made_from));
    assert!(fork.centres[piece_of(caster)][1] > 0.14);
    // Through two occurrences.
    let train = yard.output("train");
    let chock = &train["fixings"][0]["between"][1];
    assert_eq!(chock["path"], json!(["first", "caster_left", "wheel"]));
    let wheel = yard.part("caster", "wheel");
    assert_eq!(chock["made_from"], json!(wheel.made_from));

    // Broken in another way, the caster changes what holds it, and says so.
    let content = |yard: &Yard| {
        let index = yard.index();
        let mut outputs = list(&index["outputs"]).iter();
        let trolley = outputs.find(|it| it["id"] == "trolley").unwrap();
        trolley["content"].clone()
    };
    let before = content(&yard);
    yard.put(
        "caster.kasset",
        &CASTER.replace("pieces = 0.05", "pieces = 0.05, seed = 4"),
    );
    yard.builds("train.kasset");
    assert_ne!(content(&yard), before);
}

/// A wall that says where it stands, by two feet, and is held once more by what places it.
const WALL: &str = "\
local concrete = ka.matter('concrete', { pieces = 0.3 })
return ka.model({ version = 1, make = function()
	return ka.part('wall', {
		ka.box(2, 1, 0.2):move(0, 0.5, 0),
		ka.point('foot'):anchors():move(-0.9, 0, 0),
		ka.point('top'):move(0, 1, 0),
	}, { matter = concrete })
end })
";

#[test]
fn two_occurrences_have_each_its_anchor() {
    let street = "\
local wall = require('./wall.kasset')
return ka.model({ version = 1, make = function()
	local west = wall:make():move(-3, 0, 0):named('wall_west')
	local east = wall:make():turn('y', 90):move(3, 0, 0):named('wall_east')
	return ka.part('street', {
		west, east,
		west:point('top'):named('top_west'):anchors('wall_west'),
		east:point('top'):named('top_east'):anchors('wall_east'),
	})
end })
";
    let yard = Yard::new(ON, &[("wall.kasset", WALL), ("street.kasset", street)]);
    yard.builds("street.kasset");
    let wall = yard.output("wall");
    assert_eq!(ids(&wall["fixings"]), ["foot"]);
    assert_eq!(wall["fixings"][0]["anchored"]["path"], json!([""]));
    let street = yard.output("street");
    let anchors = list(&street["fixings"]);
    assert_eq!(ids(&street["fixings"]), ["top_west", "top_east"]);
    let ends = [0_usize, 1].map(|at| &anchors[at]["anchored"]);
    assert_eq!(ends[0]["path"], json!(["wall_west", ""]));
    assert_eq!(ends[1]["path"], json!(["wall_east", ""]));
    // One wall, wherever it is: the same place and the same piece.
    for field in ["position", "rotation", "piece", "made_from"] {
        assert_eq!(ends[0][field], ends[1][field], "{field}");
    }
    assert_eq!(ends[0]["position"], json!([0, 1, 0]));
    assert!(anchors.iter().all(|it| it["to"] == "outside"));
}

#[test]
fn the_only_piece_that_is_anchored_is_torn_off() {
    let yard = Yard::new(ON, &[("wall.kasset", WALL)]);
    yard.builds("wall.kasset");
    let part = yard.part("wall", "");
    let foot = piece_of(&yard.output("wall")["fixings"][0]["anchored"]);
    let all = part.centres.len();
    assert_eq!(part.held_by(&[foot], &[]).len(), all);
    assert!(part.held_by(&[foot], &[foot]).is_empty());
    // With another one, the rest still stands.
    let two = "ka.point('foot'):anchors():move(-0.9, 0, 0),\n\t\tka.point('other'):anchors():move(0.9, 0, 0),";
    let two = WALL.replace("ka.point('foot'):anchors():move(-0.9, 0, 0),", two);
    yard.put("wall.kasset", &two);
    yard.builds("wall.kasset");
    let output = yard.output("wall");
    assert_eq!(ids(&output["fixings"]), ["foot", "other"]);
    let other = piece_of(&output["fixings"][1]["anchored"]);
    assert_ne!(foot, other);
    let left = part.held_by(&[foot, other], &[foot]);
    assert!(left.len() > all / 2, "{} of {all}", left.len());
}

#[test]
fn one_hinge_leaves_with_a_piece_and_the_other_stays() {
    let yard = Yard::new(ON, &[("gate.kasset", GATE)]);
    yard.builds("gate.kasset");
    let output = yard.output("gate");
    let [top, low] = [0_usize, 1].map(|at| piece_of(&output["fixings"][at]["between"][1]));
    assert_ne!(top, low);
    let leaf = yard.part("gate", "leaf");
    let left = leaf.held_by(&[top, low], &[low]);
    assert!(left.contains(&top) && !left.contains(&low));
    assert!(left.len() > leaf.centres.len() / 2, "{}", left.len());
}

#[test]
fn the_order_of_the_names_changes_and_the_path_finds_the_end() {
    let yard = Yard::new(ON, &[("gate.kasset", GATE)]);
    yard.builds("gate.kasset");
    let before = yard.output("gate");
    yard.put(
        "gate.kasset",
        &GATE.replace(HOLDS, ":holds('leaf', 'post')"),
    );
    yard.builds("gate.kasset");
    let after = yard.output("gate");
    for at in [0_usize, 1] {
        let (before, after) = (&before["fixings"][at], &after["fixings"][at]);
        assert_eq!(before["id"], after["id"]);
        assert_ne!(before["between"][0]["path"], after["between"][0]["path"]);
        for end in list(&before["between"]) {
            let mut others = list(&after["between"]).iter();
            let other = others.find(|it| it["path"] == end["path"]);
            assert_eq!(other, Some(end));
        }
    }
}

#[test]
fn a_fixing_keeps_its_identity() {
    let yard = Yard::new(ON, &[("gate.kasset", GATE)]);
    yard.builds("gate.kasset");
    let before = yard.output("gate");
    // One more before the others, one renamed, and a part that is renamed.
    let other = GATE
        .replace(
            "named('hinge_top')",
            "named('hinge_upper', { id = 'hinge_top' })",
        )
        .replace("ka.part('leaf'", "ka.part('door'")
        .replace(
            "hinge:move(0.0625, 1.1, 0)",
            "hinge:move(0.0625, 0.7, 0):named('lock'),\n\t\thinge:move(0.0625, 1.1, 0)",
        )
        .replace(
            "{ matter = timber })\n\tlocal hinge",
            "{ matter = timber, id = 'leaf' })\n\tlocal hinge",
        )
        .replace("'post', 'leaf'", "'post', 'door'");
    yard.put("gate.kasset", &other);
    yard.builds("gate.kasset");
    let after = yard.output("gate");
    let names = ["lock", "hinge_top", "hinge_low", "foot"];
    assert_eq!(ids(&after["fixings"]), names);
    let (before, after) = (list(&before["fixings"]), list(&after["fixings"]));
    assert_eq!(before, &after[1..]);
}

#[test]
fn a_part_that_a_variant_hides_takes_its_fixings_away() {
    let street = "\
local gate = require('./gate.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('street', {
		gate:make({}, { variant = 'open' }):named('open'),
		gate:make({}, { variant = 'none' }):named('none'):move(3, 0, 0),
	})
end })
";
    let (open, none) = (hides(&["leaf"]), hides(&["post"]));
    let files = [
        ("gate.kasset", GATE),
        ("street.kasset", street),
        ("kassets/variants/open.toml", open.as_str()),
        ("kassets/variants/none.toml", none.as_str()),
    ];
    let yard = Yard::new(ON, &files);
    let report = yard.builds("street.kasset");
    let open = yard.output("gate~open");
    assert_eq!(ids(&open["fixings"]), ["foot"]);
    let wanted = json!([
        { "id": "hinge_top", "reason": "hidden",
          "what": "the fixing \"hinge_top\" is left out: the part \"leaf\" is hidden" },
        { "id": "hinge_low", "reason": "hidden",
          "what": "the fixing \"hinge_low\" is left out: the part \"leaf\" is hidden" },
    ]);
    assert_eq!(open["fixings_left_out"], wanted);
    // The points are still there, with their words: nothing is made of these.
    let nodes = list(&open["nodes"]).iter();
    let hinges = nodes.filter(|node| node["role"] == "hinge");
    assert_eq!(hinges.count(), 2);
    let lost = "gate~open: the fixing \"hinge_top\" is left out: the part \"leaf\" is hidden";
    assert!(list(&report["lost"]).contains(&json!(lost)));
    // Without one that holds, both lists are there.
    let none = yard.output("gate~none");
    assert_eq!(none["fixings"], json!([]));
    assert_eq!(
        ids(&none["fixings_left_out"]),
        ["hinge_top", "hinge_low", "foot"]
    );

    let args = [
        "inspect",
        "gate.kasset",
        "--variant",
        "open",
        "--pieces",
        "--json",
    ];
    let found = yard.says(&args, 0);
    let top = &found["fixings"][0];
    assert_eq!(
        (&top["left_out"], &top["ends"][0]["piece"]),
        (&json!("hidden"), &Value::Null)
    );
    let hidden = said(&found["findings"], "fixing_left_out");
    assert_eq!(hidden.len(), 2, "{hidden:?}");
    assert_eq!(hidden[0].0, "gate/hinge_top");
}

/// The latch of the pages, on a door that has its movement.
const LATCH: &str = "\
--!strict
local oak = ka.material(\"oak\", { tint = \"#8a5a3c\" })
local timber = ka.matter(\"timber\")
return ka.model({
	version = 1,
	settings = { ka.angle(\"open\", 0, { min = 0, max = 90 }) },
	motions = { ka.motion(\"open\", \"open\", 0, 90, { seconds = 1 }) },
	make = function(s)
		local things: { Thing } = {
			ka.part(\"post\", { ka.box(0.12, 1.40, 0.12):move(0, 0.70, 0):paint(oak) }, { matter = timber }),
			ka.part(\"leaf\", { ka.box(1, 1, 0.04):move(0.50, 0.70, 0):paint(oak) }, { matter = timber }):turn(\"y\", s.open):move(0.065, 0, 0),
			ka.point(\"hinge\"):move(0.0625, 1.10, 0):holds(\"post\", \"leaf\"),
		}
		if s.open == 0 then
			table.insert(things, ka.point(\"latch\"):move(0.0625, 0.70, 0):holds(\"post\", \"leaf\"))
		end
		return ka.part(\"gate\", things)
	end,
})
";

#[test]
fn a_latch_goes_as_the_movement_of_its_door_plays() {
    let yard = Yard::new(ON, &[("latch.kasset", LATCH)]);
    let checked = yard.says(&["validate", "latch.kasset", "--json"], 0);
    assert!(list(&checked["models"][0]["findings"]).is_empty());
    // The build has those that are there with the settings of the model.
    yard.builds("latch.kasset");
    let output = yard.output("latch");
    assert_eq!(ids(&output["fixings"]), ["hinge", "latch"]);
    assert!(output.get("fixings_left_out").is_none());
    let movements = list(&output["movements"]);
    assert_eq!(
        (movements.len(), &movements[0]["name"]),
        (1, &json!("open"))
    );
    assert_eq!(movements[0]["nodes"], json!(["leaf"]));
}

#[test]
fn a_fixing_that_holds_nothing_is_said() {
    let far = GATE.replace("leaf:move(0.065, 0.7, 0)", "leaf:move(0.0965, 0.7, 0)");
    let yard = Yard::new(ON, &[("gate.kasset", &far)]);
    let what = "the fixing \"hinge_top\" is 0.034 m from the part \"leaf\": 0.01 m at most. Move the point, or name the part that it is on";
    // The build is made, without it.
    let report = yard.builds("gate.kasset");
    assert!(list(&report["lost"]).contains(&json!(format!("gate: {what}"))));
    let output = yard.output("gate");
    assert_eq!(ids(&output["fixings"]), ["foot"]);
    let wanted = json!({ "id": "hinge_top", "reason": "too_far", "what": what });
    assert_eq!(output["fixings_left_out"][0], wanted);
    assert_eq!(ids(&output["fixings_left_out"]), ["hinge_top", "hinge_low"]);
    // It is so of parts that are not broken too.
    yard.put("gate.kasset", &far.replace(", { matter = timber }", ""));
    yard.builds("gate.kasset");
    assert_eq!(yard.output("gate")["fixings_left_out"][0], wanted);
    // An error of the model.
    let checked = yard.says(&["validate", "gate.kasset", "--json"], 1);
    let found = said(&checked["models"][0]["findings"], "holds_nothing");
    assert_eq!(found.len(), 2, "{checked:#}");
    assert_eq!(found[0], ("gate/hinge_top", what));

    let neither = GATE.replace("0.0625, 1.1, 0", "0.0625, 1.1, 1");
    yard.put("gate.kasset", &neither);
    let checked = yard.says(&["validate", "gate.kasset", "--json"], 1);
    let [(_, what)] = said(&checked["models"][0]["findings"], "holds_nothing")[..] else {
        panic!("{checked:#}")
    };
    let wanted = "the fixing \"hinge_top\" is on neither of its parts: 0.941 m from \"post\" and 0.981 m from \"leaf\", 0.01 m at most";
    assert_eq!(what, wanted);

    // With a setting that takes it away from its part.
    let drawn = GATE
        .replace(
            "version = 1,",
            "version = 1, settings = { ka.length('gap', 0, { min = 0, max = 0.1 }) },",
        )
        .replace("function()", "function(s)")
        .replace("leaf:move(0.065,", "leaf:move(0.065 + s.gap,");
    yard.put("gate.kasset", &drawn);
    let checked = yard.says(&["validate", "gate.kasset", "--json"], 1);
    let found = said(&checked["models"][0]["findings"], "holds_nothing");
    assert_eq!(found.len(), 2, "{checked:#}");
    let wanted = "with gap = 0.1, the fixing \"hinge_top\" is 0.103 m from the part \"leaf\"";
    assert!(found[0].1.starts_with(wanted), "{found:?}");
}

/// A block that holds these.
fn block(shape: &str, points: &str) -> String {
    format!(
        "local concrete = ka.matter('concrete', {{ pieces = 0.3 }})
return ka.model({{ version = 1, make = function()
	return ka.part('yard', {{ ka.part('wall', {{ {shape} }}, {{ matter = concrete }}), {points} }})
end }})
"
    )
}

#[test]
fn a_fixing_between_two_pieces_is_said_and_is_always_the_same() {
    let shape = "ka.box(2, 1, 0.2)";
    let yard = Yard::new(ON, &[("yard.kasset", &block(shape, ""))]);
    yard.builds("yard.kasset");
    let wall = yard.part("yard", "wall");
    // The ends of a crack are points of both pieces, to the last bit, and the longest one is far from a third piece.
    // The centre of a contact may be out of one of them by a micrometre, as their corners are rounded to it.
    let cracks = wall.contacts.iter();
    let cracks = cracks.flat_map(|(two, cracks)| cracks.iter().map(move |ends| (*two, *ends)));
    let long = |[from, to]: [Point; 2]| Vec3::from(from).distance(Vec3::from(to));
    let longest = cracks.max_by(|a, b| long(a.1).total_cmp(&long(b.1)));
    let ([one, other], [from, to]) = longest.unwrap();
    let [x, y, z] = [0, 1, 2].map(|axis| (f64::from(from[axis]) + f64::from(to[axis])) / 2.0);
    let nail = format!("ka.point('nail'):anchors('wall'):move({x:?}, {y:?}, {z:?})");
    yard.put("yard.kasset", &block(shape, &nail));
    let report = yard.builds("yard.kasset");
    let output = yard.output("yard");
    let carried = piece_of(&output["fixings"][0]["anchored"]);
    assert_eq!(carried, one.min(other));
    let what = format!(
        "the anchor \"nail\" is between the pieces {one} and {other} of the part \"wall\", and goes with {one}: move the point, or give the matter another seed"
    );
    assert_eq!(report["lost"], json!([format!("yard: {what}")]));
    let again = Yard::new(ON, &[("yard.kasset", &block(shape, &nail))]);
    again.builds("yard.kasset");
    assert!(yard.files() == again.files());
    // The command says it before there is a build.
    let found = yard.says(&["inspect", "yard.kasset", "--pieces", "--json"], 0);
    let end = &found["fixings"][0]["ends"][0];
    assert_eq!(
        (&end["piece"], &end["beside"]),
        (&json!(one), &json!(other))
    );
    let between = said(&found["findings"], "between_pieces");
    // In the words of the build.
    assert_eq!(between, [("yard/nail", what.as_str())]);
}

/// No seed moves the limit of two shapes, as that of two bricks.
#[test]
fn a_point_between_two_shapes_is_told_to_move() {
    let bricks = "\
local clay = ka.matter('clay', { pieces = 3 })
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('wall', { ka.box(1, 1, 0.2):move(-0.5, 0, 0), ka.box(1, 1, 0.2):move(0.499, 0, 0) }, { matter = clay }),
		ka.point('nail'):anchors('wall'):move(-0.0005, 0.13, 0.03),
	})
end })
";
    let yard = Yard::new(ON, &[("yard.kasset", bricks)]);
    let what = "the anchor \"nail\" is between the pieces 0 and 1 of the part \"wall\", and goes with 0: move the point";
    let report = yard.builds("yard.kasset");
    assert_eq!(report["lost"], json!([format!("yard: {what}")]));
    let found = yard.says(&["inspect", "yard.kasset", "--pieces", "--json"], 0);
    let between = said(&found["findings"], "between_pieces");
    assert_eq!(between, [("yard/nail", what)]);
}

#[test]
fn a_point_across_an_opening_is_held_by_no_piece() {
    let opening = |half: f64| {
        let [low, high] = [0.5 - half, 0.5 + half];
        format!(
            "ka.extruded({{ {{ 0, 0, 0 }}, {{ 1, 0, 0 }}, {{ 1, 0, 1 }}, {{ 0, 0, 1 }} }}, 0.2, \
             {{ holes = {{ {{ {{ {low}, 0, 0.1 }}, {{ {high}, 0, 0.1 }}, {{ {high}, 0, 0.9 }}, {{ {low}, 0, 0.9 }} }} }} }})"
        )
    };
    let bolt = "ka.point('bolt'):anchors('wall'):move(0.499, 0.1, 0.5)";
    // In the middle of a window of 0.4 m.
    let yard = Yard::new(ON, &[("yard.kasset", &block(&opening(0.2), bolt))]);
    yard.builds("yard.kasset");
    let output = yard.output("yard");
    assert_eq!(output["fixings"], json!([]));
    assert_eq!(output["fixings_left_out"][0]["reason"], "too_far");
    // In a slot of 0.01 m, the nearest side has it.
    yard.put("yard.kasset", &block(&opening(0.005), bolt));
    yard.builds("yard.kasset");
    let output = yard.output("yard");
    let piece = piece_of(&output["fixings"][0]["anchored"]);
    let [x, _, _] = yard.part("yard", "wall").centres[piece];
    assert!(x < 0.495, "{x}");
}

#[test]
fn inspect_says_the_pieces_that_a_build_has() {
    let yard = Yard::new(ON, &[("gate.kasset", GATE)]);
    yard.builds("gate.kasset");
    let output = yard.output("gate");
    let found = yard.says(&["inspect", "gate.kasset", "--pieces", "--json"], 0);
    let fixings = list(&found["fixings"]);
    assert_eq!(fixings.len(), 3);
    for (said, built) in fixings.iter().zip(list(&output["fixings"])) {
        assert_eq!(said["id"], built["id"]);
        let ends = match &built["between"] {
            Value::Array(ends) => ends.clone(),
            _ => vec![built["anchored"].clone()],
        };
        let pieces = |ends: &[Value]| -> Vec<Value> {
            ends.iter().map(|end| end["piece"].clone()).collect()
        };
        assert_eq!(pieces(list(&said["ends"])), pieces(&ends));
    }
    let top = &fixings[0];
    assert_eq!(
        (&top["path"], &top["role"]),
        (&json!("gate/hinge_top"), &json!("hinge"))
    );
    assert_eq!(
        (&top["outside"], &fixings[2]["outside"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(top["ends"][1]["path"], "gate/leaf");
    assert_eq!(top["ends"][1]["distance"], 0.0025);
    // Without the pieces, how far they are is said all the same.
    let page = text(&yard.run(&["inspect", "gate.kasset"]).stdout);
    let row = page.lines().find(|line| line.contains("gate/hinge_top "));
    let row = row.unwrap_or_else(|| panic!("{page}"));
    assert!(
        row.contains("hinge") && row.contains("gate/post, 0.3 cm away"),
        "{row}"
    );
    assert!(
        page.contains("fixings (3)") && !row.contains("piece"),
        "{page}"
    );
    let foot = page.lines().find(|line| line.contains("gate/foot "));
    assert!(
        foot.is_some_and(|row| row.trim_end().ends_with("outside")),
        "{page}"
    );
}

/// Where a node of an output is in it, by its identity.
#[track_caller]
fn world(output: &Value, id: &Value) -> Mat4 {
    let nodes = list(&output["nodes"]);
    let (mut place, mut next) = (Mat4::IDENTITY, id);
    while !next.is_null() {
        let node = nodes.iter().find(|node| node["id"] == *next);
        let node = node.unwrap_or_else(|| panic!("no {next}: {output:#}"));
        let scale = Vec3::from(numbers(&node["scale"]));
        place = Mat4::from_scale_rotation_translation(scale, turn(node), at(node)) * place;
        next = &node["parent"];
    }
    place
}

fn numbers<const N: usize>(of: &Value) -> [f32; N] {
    std::array::from_fn(|at| of[at].as_f64().unwrap() as f32)
}

fn at(of: &Value) -> Vec3 {
    Vec3::from(numbers(&of["position"]))
}

fn turn(of: &Value) -> Quat {
    Quat::from_array(numbers(&of["rotation"]))
}

fn ends_of(fixing: &Value) -> Vec<&Value> {
    match &fixing["between"] {
        Value::Array(ends) => ends.iter().collect(),
        _ => vec![&fixing["anchored"]],
    }
}

#[test]
fn a_gate_and_its_mirror_have_each_its_fixings() {
    // A hinge that is turned, and out of the plane of the mirror.
    let turned = "hinge:turn('y', 30):turn('x', 20):move(0.0625, 1.1, 0.01)";
    let gate = GATE.replace("hinge:move(0.0625, 1.1, 0)", turned);
    // This one is its own mirror.
    let arch = "\
local timber = ka.matter('timber', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	return ka.part('arch', {
		ka.part('post', { ka.box(0.4, 1, 0.2) }, { matter = timber }):move(0, 0.5, 0),
		ka.part('beam', { ka.box(1, 0.2, 0.2) }, { matter = timber }):move(0, 1.1, 0),
		ka.point('pin'):holds('post', 'beam'):move(0, 1, 0),
	})
end })
";
    let yard = "\
local gate = require('./gate.kasset')
local arch = require('./arch.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		gate:make():named('plain'),
		gate:make():mirror('x'):move(-2, 0, 0):named('turned'),
		arch:make():move(4, 0, 0):named('near'),
		arch:make():mirror('x'):move(6, 0, 0):named('far'),
		ka.point('lug'):anchors('far/beam'):move(6.3, 1.1, 0),
	})
end })
";
    let files = [
        ("gate.kasset", gate.as_str()),
        ("arch.kasset", arch),
        ("yard.kasset", yard),
    ];
    let yard = Yard::new(ON, &files);
    assert!(nothing_is_left_out(&yard.builds("yard.kasset")));
    let index = yard.index();
    let made: BTreeSet<&str> = ids(&index["outputs"]).into_iter().collect();
    let wanted = ["arch", "gate", "gate~mirrored", "yard"];
    assert_eq!(made, BTreeSet::from(wanted));

    // Each end, put back by its node, is the point.
    for (id, count) in [("gate", 3), ("gate~mirrored", 3), ("arch", 1)] {
        let output = yard.output(id);
        let fixings = list(&output["fixings"]);
        assert_eq!(fixings.len(), count, "{id}");
        for fixing in fixings {
            let point = world(&output, &fixing["id"]);
            for end in ends_of(fixing) {
                let node = world(&output, &end["path"][0]);
                let found = node * Mat4::from_rotation_translation(turn(end), at(end));
                let is_there = found.abs_diff_eq(point, 1e-5);
                assert!(is_there, "{id}: {fixing:#}: {found}, not {point}");
            }
        }
    }
    let turned = yard.output("gate~mirrored");
    let leaf = &turned["fixings"][1]["between"][1];
    assert_eq!(leaf["position"], json!([0.0025, -0.4, 0]));

    // The pieces are those that the command finds for each of the four.
    let found = yard.says(&["inspect", "yard.kasset", "--pieces", "--json"], 0);
    let mut found_in: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for fixing in list(&found["fixings"]) {
        let path = fixing["path"].as_str().unwrap();
        let occurrence = path.split('/').nth(1).unwrap().to_owned();
        let pieces = list(&fixing["ends"]).iter().map(|end| end["piece"].clone());
        found_in.entry(occurrence).or_default().extend(pieces);
    }
    for (occurrence, id) in [
        ("plain", "gate"),
        ("turned", "gate~mirrored"),
        ("near", "arch"),
        ("far", "arch"),
    ] {
        let output = yard.output(id);
        let ends = list(&output["fixings"]).iter().flat_map(ends_of);
        let pieces: Vec<Value> = ends.map(|end| end["piece"].clone()).collect();
        assert!(pieces.iter().all(Value::is_u64), "{id}: {pieces:?}");
        assert_eq!(found_in[occurrence], pieces, "{occurrence}");
    }
    // The points of the arch are on the plane of its mirror. This one is beside it, and across is 0.6 m away.
    let output = yard.output("yard");
    let end = &output["fixings"][0]["anchored"];
    assert_eq!(end["path"], json!(["far", "beam"]));
    let centre = yard.part("arch", "beam").centres[piece_of(end)];
    let away = Vec3::from(centre).distance(at(end));
    assert!(away < 0.3, "{away}: {end:#}");
    assert_eq!(found_in["lug"], [end["piece"].clone()]);
}

/// A yard that places `bench.gltf`, with these points beside it.
fn yard_of_bench(points: &str) -> String {
    format!(
        "local bench = ka.file('./bench.gltf')
return ka.model({{ version = 1, make = function()
	return ka.part('yard', {{ bench:make():named('bench'), {points} }})
end }})
"
    )
}

#[test]
fn a_part_with_a_size_is_measured_in_metres() {
    // A triangle in the plane of the file, twice as large in the project.
    let nodes = json!([{ "name": "bench", "children": [1] }, { "name": "seat", "mesh": 0 }]);
    let script = yard_of_bench(
        "ka.point('near'):anchors('bench/seat'):move(0.5, 0.5, 0.008),
		ka.point('far'):anchors('bench/seat'):move(0.5, 0.5, 0.012)",
    );
    let says = format!("{ON}[scale]\n\"bench.gltf\" = 2\n");
    let bench = gltf(nodes, json!({}));
    let yard = Yard::new(&says, &[("bench.gltf", &bench), ("yard.kasset", &script)]);
    yard.builds("yard.kasset");
    let output = yard.output("yard");
    assert_eq!(ids(&output["fixings"]), ["near"]);
    // In the space of the node, before its size.
    let end = &output["fixings"][0]["anchored"];
    assert_eq!(end["position"], json!([0.25, 0.25, 0.004]));
    let what = "the anchor \"far\" is 0.012 m from the part \"bench/seat\": 0.01 m at most. Move the point, or name the part that it is on";
    let wanted = json!([{ "id": "far", "reason": "too_far", "what": what }]);
    assert_eq!(output["fixings_left_out"], wanted);
}

#[test]
fn a_part_that_has_no_triangle_is_said_and_not_hidden() {
    let nodes = json!([
        { "name": "bench", "children": [1, 2] },
        { "name": "seat", "mesh": 0 },
        { "name": "wires", "mesh": 1 },
    ]);
    let of_mode =
        |mode: u32| json!({ "primitives": [{ "attributes": { "POSITION": 0 }, "mode": mode }] });
    // The second one is made of lines, which are not read.
    let bench = gltf(nodes, json!({ "meshes": [of_mode(4), of_mode(1)] }));
    let script = yard_of_bench("ka.point('hook'):anchors('bench/wires')");
    let yard = Yard::new(ON, &[("bench.gltf", &bench), ("yard.kasset", &script)]);
    yard.builds("yard.kasset");
    let what = "the anchor \"hook\" holds the part \"bench/wires\", which has no triangle";
    let wanted = json!([{ "id": "hook", "reason": "too_far", "what": what }]);
    assert_eq!(yard.output("yard")["fixings_left_out"], wanted);
    let checked = yard.says(&["validate", "yard.kasset", "--json"], 1);
    let found = said(&checked["models"][0]["findings"], "holds_nothing");
    assert_eq!(found, [("yard/hook", what)]);
}

#[test]
fn a_variant_that_hides_the_point_alone_leaves_its_fixing_out() {
    let street = "\
local gate = require('./gate.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('street', { gate:make({}, { variant = 'open' }):named('open') })
end })
";
    let open = hides(&["hinge_top"]);
    let files = [
        ("gate.kasset", GATE),
        ("street.kasset", street),
        ("kassets/variants/open.toml", open.as_str()),
    ];
    let yard = Yard::new(ON, &files);
    yard.builds("street.kasset");
    let output = yard.output("gate~open");
    assert_eq!(ids(&output["fixings"]), ["hinge_low", "foot"]);
    let what = "the fixing \"hinge_top\" is left out: its point is hidden";
    let wanted = json!([{ "id": "hinge_top", "reason": "hidden", "what": what }]);
    assert_eq!(output["fixings_left_out"], wanted);
    // Its identity is no node.
    assert!(!ids(&output["nodes"]).contains(&"hinge_top"));
}

#[test]
fn a_variant_that_hides_all_that_is_held_still_asks_for_the_module() {
    let whole = GATE
        .replace(", { matter = timber }", "")
        .replace(":anchors('post')", "");
    let open = hides(&["leaf"]);
    let files = [
        ("gate.kasset", whole.as_str()),
        ("kassets/variants/open.toml", open.as_str()),
    ];
    // Nobody chose.
    let yard = Yard::new("", &files);
    let asked = ["inspect", "gate.kasset", "--variant", "open"];
    let found = yard.says(&[&asked[..], &["--json"]].concat(), 0);
    assert_eq!(found["destruction"], false);
    let unsaid = list(&found["findings"]).iter();
    let unsaid = unsaid.filter(|it| it["kind"] == "module_not_said");
    assert_eq!(unsaid.count(), 1, "{found:#}");
    let page = text(&yard.run(&asked).stdout);
    assert!(!page.contains("destruction is off"), "{page}");
    // It is refused as a build is.
    let output = yard.run(&[&asked[..], &["--pieces"]].concat());
    assert_eq!(output.status.code(), Some(1));
    let error = text(&output.stderr);
    let wanted = "gate.kasset:7 asks for the module destruction";
    assert!(error.contains(wanted), "{error}");
}

/// Each point is in a thousand boxes, one in the other: no tree spares a ray any of them.
const CROWDED: &str = "\
return ka.model({ version = 1, make = function()
	local boxes = {}
	for i = 1, 1000 do
		local side = 1 + i / 500
		boxes[i] = ka.box(side, side, side)
	end
	local things = { ka.part('stack', boxes) }
	for i = 1, 5000 do
		table.insert(things, ka.point('pin_' .. i):anchors('stack'))
	end
	return ka.part('yard', things)
end })
";

#[test]
fn what_is_known_of_a_model_is_said_beside_one_that_is_refused() {
    let street = "\
local yard = require('./yard.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('street', {
		ka.part('post', { ka.box(0.12, 1.4, 0.12) }),
		ka.point('hook'):anchors('post'):move(0.46, 0, 0),
		yard:make():move(5, 0, 0):named('yard'),
	})
end })
";
    let files = [("street.kasset", street), ("yard.kasset", CROWDED)];
    let yard = Yard::new(ON, &files);
    // The code is that of the hook.
    let checked = yard.says(&["validate", "street.kasset", "--json"], 1);
    let findings = &checked["models"][0]["findings"];
    let hook = "the anchor \"hook\" is 0.4 m from the part \"post\"";
    let far = said(findings, "holds_nothing");
    assert!(far.len() == 1 && far[0].1.starts_with(hook), "{far:?}");
    let mut refused = list(findings).iter();
    let refused = refused.find(|it| it["place"] == "fixings");
    let refused = refused.unwrap_or_else(|| panic!("{findings:#}"));
    let what = "the 5,000 fixings of \"street/yard\" are not looked at";
    let message = refused["message"].as_str().unwrap();
    assert!(message.starts_with(what), "{message}");
    assert_eq!(refused["object"], "street/yard");

    let found = yard.says(&["inspect", "street.kasset", "--json"], 0);
    let listed = list(&found["fixings"]);
    assert_eq!(listed.len(), 5_001);
    assert_eq!(listed[0]["left_out"], "too_far");
    assert_eq!(listed[1]["left_out"], "not_looked_at");
    let page = text(&yard.run(&["inspect", "street.kasset"]).stdout);
    let ends = |name: &str, end: &str| {
        let mut rows = page.lines().filter(|line| line.contains(name));
        rows.any(|row| row.ends_with(end))
    };
    assert!(ends("street/hook ", "holds nothing"), "{page}");
    assert!(ends("street/yard/pin_1 ", "not looked at"), "{page}");
}

#[test]
fn fixings_that_take_too_long_are_not_looked_at() {
    let yard = Yard::new(ON, &[("yard.kasset", CROWDED)]);
    let mends = "hold parts of fewer triangles, or say fewer fixings on them. The heaviest is \"stack\", of 12,000 triangles";
    let why = format!("its 5,000 fixings take too long to look at: {mends}");
    let output = yard.run(&["export", "yard.kasset", "--engine"]);
    assert_eq!(output.status.code(), Some(1));
    let error = text(&output.stderr);
    assert!(error.contains(&why), "{error}");
    assert!(!yard.at(BUILD).exists());
    // The commands say it, and go on with the rest.
    let what = format!(
        "its 5,000 fixings are not looked at, as that takes too long, and a build that has them is refused: {mends}"
    );
    let is_said = |findings: &Value| {
        assert!(said(findings, "holds_nothing").is_empty(), "{findings:#}");
        let mut all = list(findings).iter();
        all.any(|it| it["kind"] == "not_read" && it["place"] == "fixings" && it["message"] == what)
    };
    let checked = yard.says(&["validate", "yard.kasset", "--json"], 0);
    assert!(is_said(&checked["models"][0]["findings"]));
    let found = yard.says(&["inspect", "yard.kasset", "--json"], 0);
    assert!(is_said(&found["findings"]));
    let listed = list(&found["fixings"]);
    assert_eq!(listed.len(), 5000);
    assert!(listed.iter().all(|it| it["left_out"] == "not_looked_at"));
    assert_eq!(listed[0]["ends"][0]["distance"], Value::Null);
    assert_eq!(list(&found["parts"]).len(), 5002);
    // Without the module, it is still fixings that are left out, and not pieces.
    yard.put("kassets.toml", OFF);
    let page = text(&yard.run(&["inspect", "yard.kasset"]).stdout);
    let wanted = "destruction is off in kassets.toml: no fixing is kept";
    assert!(page.contains(wanted), "{page}");
}
