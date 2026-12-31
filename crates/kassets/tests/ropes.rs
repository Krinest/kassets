//! A shape that only pulls, as `docs/ropes.md` says it: its line in a build, what it is tied to, and what the commands
//! say of it.

#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, text};

const BUILD: &str = "kassets/build";
const ON: &str = "[modules]\ndestruction = true\n";
const OFF: &str = "[modules]\ndestruction = false\n";

/// A mast, and a stay that goes down to the ground from near its top.
const MAST: &str = "\
local grey = ka.material('grey', { tint = '#8d9096' })
return ka.model({ version = 1, make = function()
	local pole = ka.turned({ { 0, 0 }, { 0.06, 0 }, { 0.06, 6 }, { 0, 6 } })
	local top = ka.point('stay_top', { role = 'shackle' }):move(0.06, 5.8, 0)
	local foot = ka.point('stay_foot', { role = 'stake' }):move(3, 0, 0)
	local stay = ka.rope({ top:xyz(), foot:xyz() }, { width = 0.012 })
	return ka.part('mast', {
		ka.part('pole', { pole:paint(grey) }),
		ka.part('stay', { stay:paint(grey) }),
		top:holds('pole', 'stay'),
		foot:anchors('stay'),
	})
end })
";

/// A cord between two posts, and a lamp that hangs in its middle.
const STREET: &str = "\
return ka.model({ version = 1, make = function()
	local left = ka.point('cord_left'):move(-3, 4, 0)
	local middle = ka.point('cord_middle'):move(0, 3.6, 0)
	local right = ka.point('cord_right'):move(3, 4, 0)
	local cord = ka.rope({ left:xyz(), middle:xyz(), right:xyz() }, { width = 0.012, length = 6.1 })
	local post = ka.part('post', { ka.box(0.1, 4, 0.1):move(0, 2, 0) })
	return ka.part('street', {
		post:move(-3.05, 0, 0):named('post_left'),
		post:move(3.05, 0, 0):named('post_right'),
		ka.part('cord', { cord }),
		ka.part('lamp', { ka.box(0.2, 0.3, 0.2):move(0, 3.45, 0) }),
		left:holds('post_left', 'cord'),
		middle:holds('lamp', 'cord'),
		right:holds('post_right', 'cord'),
	})
end })
";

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

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn ids(list_of: &Value) -> Vec<&str> {
    let all = list(list_of).iter();
    all.map(|it| it["id"].as_str().unwrap()).collect()
}

fn lost(report: &Value) -> Vec<&str> {
    list(&report["lost"])
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("{value} is no number"))
}

/// The tie of a point, with its `along`.
#[track_caller]
fn along(output: &Value, id: &str) -> f64 {
    let ties = list(&output["ties"]).iter();
    let tie = ties.clone().find(|it| it["id"] == id);
    let tie = tie.unwrap_or_else(|| panic!("no tie {id}: {:#}", output["ties"]));
    number(&tie["rope"]["along"])
}

#[test]
fn a_build_holds_the_ropes() {
    let yard = Yard::new(ON, &[("mast.kasset", MAST)]);
    let report = yard.builds("mast.kasset");
    assert!(lost(&report).is_empty(), "{report:#}");
    let output = yard.output("mast");
    let ropes = list(&output["ropes"]);
    assert_eq!(ids(&output["ropes"]), ["stay"]);
    let stay = &ropes[0];
    assert_eq!(stay["width"], json!(0.012));
    let line = list(&stay["line"]);
    assert_eq!(line.len(), 17);
    assert_eq!(line[0], json!([0.06, 5.8, 0, 0]));
    let length = (2.94_f64 * 2.94 + 5.8 * 5.8).sqrt();
    let last: Vec<f64> = list(&line[16]).iter().map(number).collect();
    assert_eq!(last[..3], [3.0, 0.0, 0.0]);
    assert!((last[3] - length).abs() < 1e-5, "{last:?}");
    // It comes after the fixings, which are as they were.
    let written = text(&yard.files()["outputs/mast.json"]);
    let at = |name: &str| written.find(&format!("\"{name}\"")).unwrap();
    assert!(
        at("fixings") < at("ropes") && at("ropes") < at("ties"),
        "{written}"
    );
    let top = &list(&output["fixings"])[0];
    assert_eq!(top["between"][1]["path"], json!(["stay"]));
    assert_eq!(top["between"][1].get("along"), None);
    // The FBX has the tube, as a shape.
    assert!(yard.files().contains_key("models/mast.fbx"));

    let found = yard.says(&["inspect", "mast.kasset", "--json"], 0);
    let rope = &found["ropes"][0];
    assert_eq!(rope["path"], "mast/stay");
    assert!((number(&rope["length"]) - length).abs() < 1e-5);
    let ties: Vec<(&str, f64)> = (list(&rope["ties"]).iter())
        .map(|tie| (tie["fixing"].as_str().unwrap(), number(&tie["along"])))
        .collect();
    assert_eq!(ties[0], ("mast/stay_top", 0.0));
    assert_eq!(ties[1].0, "mast/stay_foot");
    let page = text(&yard.run(&["inspect", "mast.kasset"]).stdout);
    assert!(page.contains("ropes (1)"), "{page}");
    assert!(page.contains("1.2 cm wide"), "{page}");

    // A script without a rope has the build of before: nothing of either field.
    let bare = MAST.replace(
        "ka.rope({ top:xyz(), foot:xyz() }, { width = 0.012 })",
        "ka.box(0.1, 0.1, 0.1)",
    );
    let bare = bare.replace("foot:anchors('stay'),", "");
    let bare = bare.replace("top:holds('pole', 'stay'),", "");
    for says in [ON, OFF] {
        let yard = Yard::new(says, &[("mast.kasset", &bare)]);
        yard.builds("mast.kasset");
        for (name, bytes) in yard.files() {
            if name.ends_with(".json") {
                let said = text(&bytes);
                assert!(
                    !said.contains("\"ropes\"") && !said.contains("\"ties\""),
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn a_fixing_on_a_rope_says_how_far_along_it_is() {
    let yard = Yard::new(OFF, &[("street.kasset", STREET), ("mast.kasset", MAST)]);
    yard.builds("street.kasset");
    let output = yard.output("street");
    assert_eq!(
        ids(&output["ties"]),
        ["cord_left", "cord_middle", "cord_right"]
    );
    assert_eq!(along(&output, "cord_left"), 0.0);
    // The two stretches are as long: the lamp is half way.
    assert!((along(&output, "cord_middle") - 3.05).abs() < 1e-5);
    assert!((along(&output, "cord_right") - 6.1).abs() < 1e-5);
    let left = &list(&output["ties"])[0];
    let wanted =
        json!({ "path": ["post_left"], "position": [0.05, 4, 0], "rotation": [0, 0, 0, 1] });
    assert_eq!(left["other"], wanted);
    assert_eq!(left["rope"]["path"], json!(["cord"]));

    // An anchor has its other end outside.
    yard.builds("mast.kasset");
    let mast = yard.output("mast");
    let foot = list(&mast["ties"])
        .iter()
        .find(|it| it["id"] == "stay_foot")
        .unwrap();
    assert_eq!(foot["to"], "outside");
    assert_eq!(foot.get("other"), None);

    // The free end of a rope in a model is tied by what places it.
    let crane = "\
return ka.model({ version = 1, make = function()
	local cable = ka.rope({ { 0, 5, 0 }, { 0, 1, 0 } }, { width = 0.02 })
	return ka.part('crane', {
		ka.part('arm', { ka.box(0.2, 0.2, 2):move(0, 5.1, 0) }),
		ka.part('cable', { cable }),
		ka.point('top'):move(0, 5, 0):holds('arm', 'cable'),
		ka.point('hook'):move(0, 1, 0),
	})
end })
";
    let site = "\
local crane = require('./crane.kasset')
return ka.model({ version = 1, make = function()
	local placed = crane:make()
	return ka.part('site', {
		placed,
		ka.part('load', { ka.box(0.2, 0.2, 0.2):move(0, 0.9, 0) }),
		placed:point('hook'):named('hook_load'):holds('crane/cable', 'load'),
	})
end })
";
    yard.put("crane.kasset", crane);
    yard.put("site.kasset", site);
    yard.builds("site.kasset");
    let site = yard.output("site");
    let tie = &list(&site["ties"])[0];
    assert_eq!(tie["id"], "hook_load");
    assert_eq!(tie["rope"]["path"], json!(["crane", "cable"]));
    assert!((number(&tie["rope"]["along"]) - 4.0).abs() < 1e-5);
    assert_eq!(tie["other"]["path"], json!(["load"]));
    // The model has its own tie, and nothing of the other one.
    assert_eq!(ids(&yard.output("crane")["ties"]), ["top"]);
}

#[test]
fn the_ties_of_a_rope_are_there_without_the_module() {
    let off = Yard::new(OFF, &[("mast.kasset", MAST)]);
    off.builds("mast.kasset");
    let without = off.output("mast");
    assert_eq!(without.get("fixings"), None);
    assert_eq!(ids(&without["ropes"]), ["stay"]);
    assert_eq!(ids(&without["ties"]), ["stay_top", "stay_foot"]);

    let on = Yard::new(ON, &[("mast.kasset", MAST)]);
    on.builds("mast.kasset");
    let with = on.output("mast");
    assert_eq!(with["ropes"], without["ropes"]);
    assert_eq!(with["ties"], without["ties"]);
    // The fixings are as they were, without a word of the rope.
    let ends = |fixing: &Value| -> Vec<String> {
        let all = list(&fixing["between"]).iter().chain([&fixing["anchored"]]);
        let keys = all
            .filter_map(Value::as_object)
            .flat_map(|it| it.keys().cloned());
        keys.collect()
    };
    let keys: Vec<String> = list(&with["fixings"]).iter().flat_map(ends).collect();
    assert!(
        keys.iter()
            .all(|key| ["path", "position", "rotation"].contains(&key.as_str())),
        "{keys:?}"
    );
}

#[test]
fn a_place_on_two_bits_of_a_rope_is_said() {
    // A cord that goes, turns and comes back beside itself, 3 cm away, with a ring between the two ways.
    let line = "\
return ka.model({ version = 1, make = function()
	local cord = ka.rope({ { 0, 0, 0 }, { 4, 0, 0 }, { 4, 0, 0.03 }, { 0, 0, 0.03 } }, { width = 0.02 })
	return ka.part('line', {
		ka.part('cord', { cord }),
		ka.part('ring', { ka.box(0.004, 0.004, 0.004):move(2, 0, 0.015) }),
		ka.point('tie'):move(2, 0, 0.015):holds('ring', 'cord'),
		ka.point('corner'):move(4.004, 0, -0.004):anchors('cord'),
	})
end })
";
    let yard = Yard::new(OFF, &[("line.kasset", line)]);
    let report = yard.builds("line.kasset");
    let said = "line: the fixing \"tie\" is as near to the rope \"cord\" at 2 m and at 6.03 m, and takes 2 m: move the point to one of them";
    assert!(lost(&report).contains(&said), "{report:#}");
    let output = yard.output("line");
    assert!((along(&output, "tie") - 2.0).abs() < 1e-5);
    // A corner of the line is one place: nothing is said of it.
    assert!(
        lost(&report).iter().all(|it| !it.contains("\"corner\"")),
        "{report:#}"
    );
    assert!((along(&output, "corner") - 4.0).abs() < 1e-5);

    let found = yard.says(&["inspect", "line.kasset", "--json"], 0);
    let findings = list(&found["findings"]).iter();
    let two: Vec<&Value> = findings.filter(|it| it["kind"] == "two_places").collect();
    assert_eq!(two.len(), 1, "{found:#}");
    assert_eq!(two[0]["object"], "line/tie");
}

#[test]
fn a_rope_is_never_broken_into_pieces() {
    let wired = MAST.replace(
        "ka.part('stay', { stay:paint(grey) })",
        "ka.part('stay', { stay:paint(grey) }, { matter = ka.matter('wire', { pieces = 0.1 }) })",
    );
    let yard = Yard::new(ON, &[("mast.kasset", &wired)]);
    let report = yard.builds("mast.kasset");
    assert!(lost(&report).is_empty(), "{report:#}");
    let output = yard.output("mast");
    assert_eq!(output["not_broken"], json!(["stay"]));
    assert_eq!(output.get("pieces"), None);
    let found = yard.says(&["validate", "mast.kasset", "--json"], 0);
    let findings = &found["models"][0]["findings"];
    assert_eq!(list(findings).len(), 0, "{findings:#}");
}

#[test]
fn a_rope_in_a_mirror_has_its_line_in_the_mirror() {
    // Its shape is its own mirror.
    let cord = "\
return ka.model({ version = 1, make = function()
	return ka.part('cord', { ka.rope({ { -1, 2, 0 }, { 1, 2, 0 } }, { width = 0.02, length = 2.2 }) })
end })
";
    let pair = "\
local cord = require('./cord.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('pair', { cord:make(), cord:make():mirror('x'):named('other'):move(0, 0, 2) })
end })
";
    let yard = Yard::new(OFF, &[("cord.kasset", cord), ("pair.kasset", pair)]);
    yard.builds("pair.kasset");
    let index = yard.index();
    let outputs: Vec<&str> = list(&index["outputs"])
        .iter()
        .map(|it| it["id"].as_str().unwrap())
        .collect();
    assert_eq!(outputs, ["cord", "cord~mirrored", "pair"]);
    let line = |id: &str| yard.output(id)["ropes"][0]["line"].clone();
    let (plain, mirrored) = (line("cord"), line("cord~mirrored"));
    assert_eq!(plain[0], json!([-1, 2, 0, 0]));
    // It starts at the same end, in the mirror.
    assert_eq!(mirrored[0], json!([1, 2, 0, 0]));
    for (one, other) in list(&plain).iter().zip(list(&mirrored)) {
        let (one, other) = (list(one), list(other));
        assert_eq!(number(&one[0]), -number(&other[0]));
        assert_eq!(one[1..], other[1..]);
    }
}

#[test]
fn a_part_that_a_variant_hides_leaves_the_rope_free() {
    let yard_script = "\
local mast = require('./mast.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { mast:make({}, { variant = 'bare' }) })
end })
";
    let bare = "version = 1\nname = \"Bare\"\nmodel = \"mast.kasset\"\n\n[[change]]\non = { object = \"mast/pole\" }\nhidden = true\n";
    let files = [
        ("mast.kasset", MAST),
        ("yard.kasset", yard_script),
        ("kassets/variants/bare.toml", bare),
    ];
    for says in [ON, OFF] {
        let yard = Yard::new(says, &files);
        yard.builds("yard.kasset");
        let output = yard.output("mast~bare");
        assert_eq!(ids(&output["ropes"]), ["stay"]);
        assert_eq!(ids(&output["ties"]), ["stay_foot"]);
        if says == ON {
            assert_eq!(ids(&output["fixings_left_out"]), ["stay_top"]);
        }
    }
}
