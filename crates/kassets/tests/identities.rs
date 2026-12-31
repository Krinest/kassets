//! What an engine holds on to: the identity of a part, of a material and of a model, which stays when
//! the name changes, and the key of a model with its settings, through the real binary.

#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use tempfile::TempDir;

use common::{document, run, text};

fn project(files: &[(&str, &str)]) -> TempDir {
    let project = TempDir::new().unwrap();
    for (name, content) in [("kassets.toml", "")].iter().chain(files) {
        let path = project.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    project
}

#[track_caller]
fn ended(output: &Output, code: i32) {
    let said = text(&output.stderr);
    let found = text(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{said}\n{found}");
}

/// What `ka inspect --json` says of the only script of a project.
#[track_caller]
fn inspected(script: &str) -> Value {
    let project = project(&[("model.kasset", script)]);
    inspected_in(project.path(), "model.kasset")
}

#[track_caller]
fn inspected_in(from: &Path, script: &str) -> Value {
    let output = run(from, &["inspect", script, "--json"]);
    ended(&output, 0);
    document(&output)
}

/// Each part, by its path, with its identity.
fn ids(found: &Value) -> Vec<(&str, &str)> {
    let parts = found["parts"].as_array().unwrap().iter();
    let ids = parts.map(|it| (it["path"].as_str().unwrap(), it["id"].as_str().unwrap()));
    ids.collect()
}

/// The script of a model, whose make gives back this.
fn model(made: &str) -> String {
    format!("return ka.model({{ version = 1, make = function()\n\treturn {made}\nend }})\n")
}

#[test]
fn a_part_that_says_the_name_it_had_keeps_its_identity() {
    let before = "\
local oak = ka.material('oak', { tint = '#8a5a3c' })
return ka.model({ version = 1, make = function()
	return ka.part('lamp', {
		ka.part('post', { ka.box(0.1, 1, 0.1):paint(oak) }),
	})
end })
";
    let after = "\
local oak = ka.material('oak_dark', { id = 'oak', tint = '#8a5a3c' })
return ka.model({ id = 'parts/lamp', version = 1, make = function()
	return ka.part('lamp', {
		ka.part('mast', { ka.box(0.1, 1, 0.1):paint(oak) }, { id = 'post' }),
	})
end })
";
    let project = project(&[("parts/lamp.kasset", before)]);
    let found = inspected_in(project.path(), "parts/lamp.kasset");
    assert_eq!(ids(&found), [("lamp", ""), ("lamp/post", "post")]);
    assert_eq!(found["id"], "parts/lamp");
    assert_eq!(found["materials"][0]["key"], "oak");
    assert_eq!(found["materials"][0]["id"], "oak");

    // The script is moved and its names change: what it says keeps them.
    fs::remove_file(project.path().join("parts/lamp.kasset")).unwrap();
    fs::write(project.path().join("street_lamp.kasset"), after).unwrap();
    let found = inspected_in(project.path(), "street_lamp.kasset");
    assert_eq!(ids(&found), [("lamp", ""), ("lamp/mast", "post")]);
    assert_eq!(found["id"], "parts/lamp");
    assert_eq!(found["materials"][0]["key"], "oak_dark");
    assert_eq!(found["materials"][0]["id"], "oak");
}

#[test]
fn an_identity_is_the_path_of_the_identities() {
    let script = "\
local lamp = ka.model({ version = 1, make = function()
	return ka.part('lamp', { ka.part('bulb', { ka.box(0.1, 0.1, 0.1) }) })
end })
return ka.model({ version = 1, make = function()
	return ka.part('gate', {
		ka.part('wing', {
			ka.part('hinge', { ka.box(0.1, 0.1, 0.1) }),
		}, { id = 'leaf' }),
		lamp:make():named('lamp_west', { id = 'lamp_left' }),
	})
end })
";
    let found = inspected(script);
    // The inside of an occurrence is of the model that it places: its identities are those of there.
    let expected = [
        ("gate", ""),
        ("gate/wing", "leaf"),
        ("gate/wing/hinge", "leaf/hinge"),
        ("gate/lamp_west", "lamp_left"),
        ("gate/lamp_west/bulb", "bulb"),
    ];
    assert_eq!(ids(&found), expected);
    assert_eq!(found["id"], "model");
}

#[test]
fn two_parts_of_one_identity_are_refused_with_both_lines() {
    let script = "\
return ka.model({ version = 1, make = function()
	local post = ka.part('post', { ka.box(0.1, 1, 0.1) })
	return ka.part('gate', {
		post,
		post:move(1, 0, 0):named('mast', { id = 'post' }),
	})
end })
";
    let project = project(&[("gate.kasset", script)]);
    let output = run(project.path(), &["inspect", "gate.kasset", "--json"]);
    ended(&output, 1);
    let error = &document(&output)["error"];
    assert_eq!(error["kind"], "script_failed");
    let said = error["message"].as_str().unwrap();
    for wanted in ["\"post\"", "gate.kasset:2", "gate.kasset:5"] {
        assert!(said.contains(wanted), "{wanted}: {said}");
    }

    // Two written ones too.
    let script = model(
        "ka.part('gate', {\n\t\tka.point('a', { id = 'hook' }),\n\t\tka.point('b', { id = 'hook' }),\n\t})",
    );
    let project = self::project(&[("gate.kasset", &script)]);
    let output = run(project.path(), &["inspect", "gate.kasset", "--json"]);
    ended(&output, 1);
    let said = document(&output)["error"]["message"].clone();
    let said = said.as_str().unwrap();
    for wanted in ["\"hook\"", "gate.kasset:3", "gate.kasset:4"] {
        assert!(said.contains(wanted), "{wanted}: {said}");
    }

    // Two that are the same only because two names are: the warning of today, and the rank of the path.
    let script = model(
        "ka.part('gate', {\n\t\tka.point('post'),\n\t\tka.point('post'):move(1, 0, 0),\n\t})",
    );
    let found = inspected(&script);
    let expected = [
        ("gate", ""),
        ("gate/post", "post"),
        ("gate/post#2", "post#2"),
    ];
    assert_eq!(ids(&found), expected);
    let findings = found["findings"].as_array().unwrap();
    assert!(
        findings.iter().any(|it| it["kind"] == "same_name"),
        "{findings:?}"
    );

    // A part renamed with an identity, beside one of its old name: the rank is that of the names left.
    let script = model(
        "ka.part('gate', {\n\t\tka.point('post', { id = 'hook' }),\n\t\tka.point('post'),\n\t})",
    );
    let found = inspected(&script);
    let expected = [("gate", ""), ("gate/post", "hook"), ("gate/post#2", "post")];
    assert_eq!(ids(&found), expected);
}

#[test]
fn a_copy_named_again_has_no_identity_of_the_first() {
    let script = "\
return ka.model({ version = 1, make = function()
	local leg = ka.part('leg', { ka.box(0.1, 1, 0.1) }, { id = 'foot' })
	return ka.part('table', {
		leg:move(0, 0, 1),
		leg:move(1, 0, 0):named('leg_2'),
		leg:move(2, 0, 0):named('leg_3', { id = 'foot_3' }),
	})
end })
";
    let found = inspected(script);
    let expected = [
        ("table", ""),
        ("table/leg", "foot"),
        ("table/leg_2", "leg_2"),
        ("table/leg_3", "foot_3"),
    ];
    assert_eq!(ids(&found), expected);
}

/// The models, the materials and the pictures that a project holds after its exports, by their paths.
fn written(project: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut next = vec![project.to_owned()];
    while let Some(folder) = next.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let is_written = ["glb", "fbx", "png"].map(Some);
            let extension = path.extension().and_then(|it| it.to_str());
            if path.is_dir() {
                next.push(path);
            } else if is_written.contains(&extension) {
                let name = path.strip_prefix(project).unwrap().to_owned();
                found.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    found
}

#[test]
fn an_identity_changes_no_file() {
    let plain = "\
local oak = ka.material('oak', { tint = '#8a5a3c' })
local lamp = ka.model({ version = 1, make = function()
	return ka.part('lamp', { ka.part('bulb', { ka.box(0.1, 0.1, 0.1):paint(oak) }) })
end })
return ka.model({ version = 1, make = function()
	return ka.part('gate', {
		ka.part('wing', { ka.box(1, 1, 0.1):paint(oak) }),
		ka.point('hook'),
		lamp:make():named('lamp_west'),
	})
end })
";
    let with_ids = plain
        .replace("'oak', {", "'oak', { id = 'wood',")
        .replace(
            "return ka.model({ version = 1, make = function()\n\treturn ka.part('gate'",
            "return ka.model({ id = 'gates/gate', version = 1, make = function()\n\treturn ka.part('gate'",
        )
        .replace("ka.box(1, 1, 0.1):paint(oak) })", "ka.box(1, 1, 0.1):paint(oak) }, { id = 'leaf' })")
        .replace("ka.point('hook')", "ka.point('hook', { id = 'ring' })")
        .replace("named('lamp_west')", "named('lamp_west', { id = 'lamp_left' })");
    assert_eq!(with_ids.matches("id = ").count(), 5, "{with_ids}");
    let exported = |script: &str| {
        let project = project(&[("gate.kasset", script)]);
        for to in ["gate.glb", "gate.fbx"] {
            let output = run(project.path(), &["export", "gate.kasset", "--to", to]);
            ended(&output, 0);
        }
        written(project.path())
    };
    let before = exported(plain);
    assert!(
        before.keys().any(|it| it.ends_with("gate.fbx")),
        "{:?}",
        before.keys()
    );
    assert_eq!(exported(&with_ids), before);
}

#[test]
fn a_point_is_told_from_an_empty_group() {
    let script = "\
local lamp = ka.model({ version = 1, make = function()
	return ka.part('lamp', { ka.box(0.1, 1, 0.1) })
end })
return ka.model({ version = 1, make = function()
	return ka.part('post', {
		ka.point('socket'),
		ka.part('empty', {}),
		ka.volume('reach', 1, 1, 1),
		lamp:make(),
	})
end })
";
    let found = inspected(script);
    let parts = found["parts"].as_array().unwrap().iter();
    let kinds: Vec<_> = parts
        .map(|it| (it["path"].as_str().unwrap(), it["kind"].as_str().unwrap()))
        .collect();
    let expected = [
        ("post", "part"),
        ("post/socket", "point"),
        ("post/empty", "part"),
        ("post/reach", "volume"),
        ("post/lamp", "occurrence"),
    ];
    assert_eq!(kinds, expected);
}

#[test]
fn a_child_keeps_its_identity_when_its_renamed_holder_says_the_name_it_had() {
    let before = model(
        "ka.part('gate', { ka.part('frame', { ka.part('hinge', { ka.box(0.1, 0.1, 0.1) }) }) })",
    );
    let after = model(
        "ka.part('gate', { ka.part('body', { ka.part('hinge', { ka.box(0.1, 0.1, 0.1) }) }, { id = 'frame' }) })",
    );
    let expected = [
        ("gate", ""),
        ("gate/frame", "frame"),
        ("gate/frame/hinge", "frame/hinge"),
    ];
    assert_eq!(ids(&inspected(&before)), expected);
    let expected = [
        ("gate", ""),
        ("gate/body", "frame"),
        ("gate/body/hinge", "frame/hinge"),
    ];
    assert_eq!(ids(&inspected(&after)), expected);
}

#[test]
fn two_children_of_one_name_under_two_holders_are_two_identities() {
    let script = "\
return ka.model({ version = 1, make = function()
	local peg = ka.part('peg', { ka.box(0.1, 0.1, 0.1) })
	return ka.part('rack', {
		ka.part('left', { peg }),
		ka.part('right', { peg:move(1, 0, 0) }),
	})
end })
";
    let found = inspected(script);
    let expected = [
        ("rack", ""),
        ("rack/left", "left"),
        ("rack/left/peg", "left/peg"),
        ("rack/right", "right"),
        ("rack/right/peg", "right/peg"),
    ];
    assert_eq!(ids(&found), expected);
    let findings = found["findings"].as_array().unwrap();
    assert!(
        !findings.iter().any(|it| it["kind"] == "same_name"),
        "{findings:?}"
    );
}

/// A lamp whose script says this height. Only one with arms reads `spare`.
fn lamp(high: &str) -> String {
    format!(
        "\
return ka.model({{
	version = 1,
	settings = {{
		ka.length('high', {high}, {{ min = 1, max = 9 }}),
		ka.length('wide', 0.1, {{ min = 0.1, max = 1 }}),
		ka.angle('turn', 0, {{ min = -90, max = 90 }}),
		ka.number('wear', 0, {{ min = 0, max = 50 }}),
		ka.whole('seed', 1),
		ka.choice('wood', 'oak', {{ 'oak', 'dark, old' }}),
		ka.switch('arms', false),
		ka.length('spare', 1, {{ min = 1, max = 9 }}),
	}},
	make = function(s)
		local read = {{ s.turn, s.wear, s.seed, s.wood, s.arms and s.spare }}
		return ka.part('lamp', {{ ka.box(s.wide, s.high, s.wide) }})
	end,
}})
"
    )
}

/// What `inspect` says of a yard that places a lamp once for each of these ways to ask for it. The
/// project has these variants of the lamp, by their files.
#[track_caller]
fn yard_with(lamp: &str, variants: &[(&str, &str)], asked: &[&str]) -> Value {
    let lamps = asked.iter().enumerate();
    let lamps = lamps.map(|(at, asked)| {
        format!("\t\tlamp:make({asked}):move({at} * 2, 0, 0):named('lamp_{at}'),\n")
    });
    let yard = format!(
        "local lamp = require('./parts/lamp.kasset')\n\
         return ka.model({{ version = 1, make = function()\n\
         \treturn ka.part('yard', {{\n{}\t}})\n\
         end }})\n",
        lamps.collect::<String>()
    );
    let variants = variants.iter().map(|(file, settings)| {
        let text = format!(
            "version = 1\nname = \"{file}\"\nmodel = \"parts/lamp.kasset\"\n\n[settings]\n{settings}\n"
        );
        (format!("kassets/variants/{file}.toml"), text)
    });
    let variants: Vec<(String, String)> = variants.collect();
    let mut files = vec![("yard.kasset", &*yard), ("parts/lamp.kasset", lamp)];
    files.extend(variants.iter().map(|(name, text)| (&**name, &**text)));
    let project = project(&files);
    inspected_in(project.path(), "yard.kasset")
}

#[track_caller]
fn yard(lamp: &str, asked: &[&str]) -> Value {
    yard_with(lamp, &[], asked)
}

/// This text of each source, but for the script itself.
#[track_caller]
fn of_sources<'a>(found: &'a Value, what: &str) -> Vec<&'a str> {
    let sources = found["sources"].as_array().unwrap().iter().skip(1);
    let said = sources.map(|it| it[what].as_str());
    said.map(|it| it.unwrap_or_else(|| panic!("a source says no {what}: {found:#}")))
        .collect()
}

#[test]
fn a_setting_given_as_the_script_says_it_is_the_same_configuration() {
    let found = yard(&lamp("3"), &["", "{ high = 3 }", "{ high = 4 }"]);
    // Each way to ask is still said.
    let keys = ["parts/lamp", "parts/lamp", "parts/lamp#high=4"];
    assert_eq!(of_sources(&found, "key"), keys);
    assert_eq!(found["sources"][2]["settings"]["high"], 3);
    assert_eq!(found["sources"][0]["key"], "yard");
    assert_eq!(found["sources"][0]["key"], found["id"]);

    // Whatever the order, by the names of the settings. What is read has the order of the script.
    let found = yard(
        &lamp("3"),
        &["{ wide = 0.5, high = 6, wood = 'dark, old', arms = true }"],
    );
    let keys = ["parts/lamp#arms=true,high=6,wide=0.5,wood=dark%2C old"];
    assert_eq!(of_sources(&found, "key"), keys);
    let labels = ["lamp 6.00 x 0.50 m, wood dark, old, with arms"];
    assert_eq!(of_sources(&found, "label"), labels);
}

#[test]
fn a_setting_that_nothing_reads_makes_no_configuration() {
    let asked = ["", "{ spare = 2 }", "{ spare = 2, arms = true }"];
    let found = yard(&lamp("3"), &asked);
    let keys = ["parts/lamp", "parts/lamp", "parts/lamp#arms=true,spare=2"];
    assert_eq!(of_sources(&found, "key"), keys);
}

#[test]
fn values_on_one_step_of_the_grid_are_one() {
    let asked = [
        "{ high = 2 }",
        "{ high = 2.00000001 }",
        "{ high = 2.00001 }",
        // On the step of the script, and one zero.
        "{ high = 3.000001 }",
        "{ turn = -0.0001 }",
        "{ wear = 40.0 }",
        "{ wear = 40.0000001 }",
    ];
    let found = yard(&lamp("3"), &asked);
    let keys = [
        "parts/lamp#high=2",
        "parts/lamp#high=2",
        "parts/lamp#high=2.00001",
        "parts/lamp",
        "parts/lamp",
        "parts/lamp#wear=40",
        "parts/lamp#wear=40",
    ];
    assert_eq!(of_sources(&found, "key"), keys);
}

#[test]
fn a_configuration_stays_when_the_script_says_another_value() {
    let [before, after] = ["3", "4"].map(|high| yard(&lamp(high), &["", "{ wide = 0.5 }"]));
    let keys = ["parts/lamp", "parts/lamp#wide=0.5"];
    assert_eq!(of_sources(&before, "key"), keys);
    assert_eq!(of_sources(&after, "key"), keys);
    assert_eq!(before["size_m"]["height"], 3.0);
    assert_eq!(after["size_m"]["height"], 4.0);

    // A setting that is added makes no other.
    let added = lamp("3").replace(
        "ka.whole('seed', 1),",
        "ka.whole('seed', 1), ka.whole('more', 1),",
    );
    let added = added.replace("{ s.turn,", "{ s.more, s.turn,");
    assert_ne!(added, lamp("3"));
    let found = yard(&added, &["", "{ wide = 0.5 }"]);
    assert_eq!(of_sources(&found, "key"), keys);
}

#[test]
fn one_that_asks_for_a_value_keeps_it_when_the_script_says_another() {
    let [before, after] = ["3", "4"].map(|high| yard(&lamp(high), &["{ high = 3 }"]));
    assert_eq!(of_sources(&before, "key"), ["parts/lamp"]);
    assert_eq!(of_sources(&after, "key"), ["parts/lamp#high=3"]);
    assert_eq!(before["size_m"]["height"], 3.0);
    assert_eq!(after["size_m"]["height"], 3.0);
}

#[test]
fn two_variants_that_are_the_same_are_two_configurations() {
    let variants = [
        ("red", "high = 2"),
        ("ruby", "high = 2"),
        ("plain", "high = 3"),
    ];
    let asked = [
        "",
        "{ high = 2 }",
        "{}, { variant = 'red' }",
        "{}, { variant = 'ruby' }",
        "{}, { variant = 'plain' }",
        // What is given beside a variant counts when the variant says another value.
        "{ high = 2 }, { variant = 'red' }",
        "{ high = 3 }, { variant = 'red' }",
        "{ wide = 0.1 }, { variant = 'red' }",
    ];
    let found = yard_with(&lamp("3"), &variants, &asked);
    let keys = [
        "parts/lamp",
        "parts/lamp#high=2",
        "parts/lamp~red",
        "parts/lamp~ruby",
        "parts/lamp~plain",
        "parts/lamp~red",
        "parts/lamp~red#high=3",
        "parts/lamp~red",
    ];
    assert_eq!(of_sources(&found, "key"), keys);
}

#[test]
fn a_seed_makes_another_configuration() {
    let found = yard(&lamp("3"), &["", "{ seed = 2 }", "{ seed = 3 }"]);
    let keys = ["parts/lamp", "parts/lamp#seed=2", "parts/lamp#seed=3"];
    assert_eq!(of_sources(&found, "key"), keys);
    let labels = ["lamp", "lamp, seed 2", "lamp, seed 3"];
    assert_eq!(of_sources(&found, "label"), labels);
}

/// The detail comes down to what a model places, which does not say it.
#[test]
fn a_light_model_is_another_configuration() {
    let row = "\
local lamp = require('./lamp.kasset')
return ka.model({ version = 1, make = function() return ka.part('row', { lamp:make() }) end })
";
    let yard = "\
local row = require('./row.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		row:make():named('near'),
		row:make({ detail = 'light' }):move(2, 0, 0):named('far'),
	})
end })
";
    let project = project(&[
        ("yard.kasset", yard),
        ("row.kasset", row),
        ("lamp.kasset", &lamp("3")),
    ]);
    let found = inspected_in(project.path(), "yard.kasset");
    let keys = ["row", "lamp", "row#detail=light", "lamp#detail=light"];
    assert_eq!(of_sources(&found, "key"), keys);
    let labels = ["row", "lamp", "row, light", "lamp, light"];
    assert_eq!(of_sources(&found, "label"), labels);
}

#[test]
fn a_key_begins_with_the_identity_of_the_model() {
    let project = project(&[
        (
            "yards/yard.kasset",
            "\
local bulb = ka.model({ version = 1, make = function() return ka.point('bulb') end })
local sign = ka.model({ id = 'signs/exit', version = 1, make = function() return ka.point('sign') end })
local lamp = require('../new#1.kasset')
return ka.model({ id = 'yard', version = 1, make = function()
	return ka.part('yards', { bulb:make(), sign:make(), lamp:make() })
end })
",
        ),
        (
            "new#1.kasset",
            "\
local foot = ka.model({ version = 1, make = function() return ka.point('foot') end })
return ka.model({ version = 1, make = function() return ka.part('lamp', { ka.box(1, 1, 1), foot:make() }) end })
",
        ),
    ]);
    let found = inspected_in(project.path(), "yards/yard.kasset");
    // What stays in a script goes by the identity of that script and its part, and by no line.
    let keys = ["yard:bulb", "signs/exit", "new%231", "new%231:foot"];
    assert_eq!(of_sources(&found, "key"), keys);
    assert_eq!(found["sources"][0]["key"], "yard");
    let labels = ["bulb", "exit", "new#1", "foot"];
    assert_eq!(of_sources(&found, "label"), labels);
}

#[test]
fn a_key_is_the_same_from_a_folder_of_the_project() {
    let yard = "\
local lamp = require('../parts/lamp.kasset')
return ka.model({ version = 1, make = function() return ka.part('yard', { lamp:make() }) end })
";
    let project = project(&[
        ("yards/yard.kasset", yard),
        ("parts/lamp.kasset", &lamp("3")),
    ]);
    let found = inspected_in(&project.path().join("yards"), "yard.kasset");
    assert_eq!(found["id"], "yards/yard");
    assert_eq!(found["sources"][0]["key"], "yards/yard");
    assert_eq!(of_sources(&found, "key"), ["parts/lamp"]);
}

#[test]
fn a_point_and_a_volume_say_what_they_are_for() {
    let with = |role: &str| {
        model(&format!(
            "ka.part('lamp', {{\n\
             \t\tka.part('post', {{ ka.box(0.1, 1, 0.1) }}),\n\
             \t\tka.point('light'{role}):move(0, 1, 0):named('bulb'),\n\
             \t\tka.volume('around', 1, 1, 1{role}),\n\
             \t\tka.point('foot'),\n\
             \t}})"
        ))
    };
    let script = with(", { role = 'socket' }");
    let found = inspected(&script);
    let parts = found["parts"].as_array().unwrap().iter();
    let roles: Vec<_> = parts.map(|it| (&it["path"], &it["role"])).collect();
    let expected = [
        ("lamp", Value::Null),
        ("lamp/post", Value::Null),
        // It is what the point is for, whatever it is called.
        ("lamp/bulb", Value::from("socket")),
        ("lamp/around", Value::from("socket")),
        ("lamp/foot", Value::Null),
    ];
    for ((path, role), (wanted, of)) in roles.iter().zip(&expected) {
        assert_eq!((path.as_str(), *role), (Some(*wanted), of));
    }
    assert_eq!(roles.len(), expected.len());

    // No other file says it.
    let exported = |script: &str| {
        let project = project(&[("lamp.kasset", script)]);
        for to in ["lamp.glb", "lamp.fbx"] {
            let output = run(project.path(), &["export", "lamp.kasset", "--to", to]);
            ended(&output, 0);
        }
        written(project.path())
    };
    assert_eq!(exported(&script), exported(&with("")));

    // A part that draws has none.
    let wrong = model("ka.part('lamp', { ka.box(1, 1, 1) }, { role = 'socket' })");
    let project = project(&[("lamp.kasset", &wrong)]);
    let output = run(project.path(), &["inspect", "lamp.kasset"]);
    ended(&output, 1);
    assert!(text(&output.stderr).contains("role"));
}
