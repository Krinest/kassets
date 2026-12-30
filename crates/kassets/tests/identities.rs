//! What an engine holds on to: the identity of a part, of a material and of a model, which stays when
//! the name changes, through the real binary.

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
