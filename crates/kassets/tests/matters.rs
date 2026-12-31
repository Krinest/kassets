//! What the commands say of the matters of a script, and of the module that breaks its parts.

#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{demo, document, run, text};

/// A wall that says what it is made of, and a sign on it that says another.
const WALL: &str = "\
local raw = ka.material('raw', { tint = '#8c8379' })
local concrete = ka.matter('concrete', { pieces = 0.25, inside = raw })
local tin = ka.matter('tin')
return ka.model({
	version = 1,
	settings = { ka.switch('tinned', false) },
	make = function(s)
		return ka.part('wall', {
			ka.part('body', { ka.box(2, 1, 0.2):move(0, 0.5, 0) }, { matter = if s.tinned then tin else nil }),
			ka.part('plate', { ka.box(0.3, 0.2, 0.02):move(0, 0.6, 0.105) }, { matter = tin }),
			ka.point('lamp'),
		}, { matter = concrete })
	end,
})
";

const ON: &str = "[modules]\ndestruction = true\n";

fn project(files: &[(&str, &str)]) -> TempDir {
    let folder = TempDir::new().unwrap();
    for (name, text) in files {
        fs::write(folder.path().join(name), text).unwrap();
    }
    folder
}

fn inspected(from: &Path, args: &[&str]) -> Value {
    let output = run(from, &[&["inspect"][..], args, &["--json"]].concat());
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    document(&output)
}

/// The findings of one kind, each by its object and its message.
fn said<'a>(findings: &'a Value, kind: &str) -> Vec<(Option<&'a str>, &'a str)> {
    let all = findings.as_array().unwrap().iter();
    let all = all.filter(|it| it["kind"] == kind);
    all.map(|it| (it["object"].as_str(), it["message"].as_str().unwrap()))
        .collect()
}

#[test]
fn inspect_says_the_matter_of_each_part() {
    let folder = project(&[("wall.kasset", WALL), ("kassets.toml", ON)]);
    let from = folder.path();
    let found = inspected(from, &["wall.kasset"]);
    let matters = |found: &Value| -> Vec<Value> {
        let parts = found["parts"].as_array().unwrap().iter();
        parts.map(|it| it["matter"].clone()).collect()
    };
    assert_eq!(
        matters(&found),
        [
            json!("concrete"),
            json!("concrete"),
            json!("tin"),
            Value::Null
        ]
    );
    assert_eq!(
        found["matters"],
        json!([
            {"name": "concrete", "id": "concrete", "breaks": [{"pieces": 0.25, "into": null, "inside": "raw", "seed": 0}]},
            {"name": "tin", "id": "tin", "breaks": []},
        ])
    );
    assert_eq!(found["destruction"], true);
    let found = inspected(from, &["wall.kasset", "--set", "tinned=true"]);
    assert_eq!(matters(&found)[1], "tin");

    let output = run(from, &["inspect", "wall.kasset"]);
    let said = text(&output.stdout);
    let row = |name: &str| {
        let row = said
            .lines()
            .find(|line| line.trim_start().starts_with(name));
        row.unwrap_or_else(|| panic!("{name}: {said}")).trim_end()
    };
    assert!(row("part ").contains("  matter"), "{said}");
    assert!(row("body ").ends_with("  concrete"), "{said}");
    assert!(row("plate ").ends_with("  tin"), "{said}");
    // It is on, and nothing has to be said of it.
    assert!(!said.contains("destruction"), "{said}");

    // Nothing is said of what no part has.
    let bare = "return ka.model({ version = 1, make = function() return ka.part('a', { ka.box(1, 1, 1) }) end })";
    fs::write(from.join("bare.kasset"), bare).unwrap();
    let said = text(&run(from, &["inspect", "bare.kasset"]).stdout);
    assert!(!said.contains("matter"), "{said}");
    let found = inspected(from, &["bare.kasset"]);
    assert_eq!(found["matters"], json!([]));
    assert_eq!(found["destruction"], Value::Null);
}

#[test]
fn a_matter_changes_no_export() {
    let without = WALL
        .replace("{ matter = if s.tinned then tin else nil }", "{}")
        .replace("{ matter = tin }", "{}")
        .replace("{ matter = concrete }", "{}");
    assert!(!without.contains("matter ="));
    let exported = |script: &str| {
        let folder = project(&[("wall.kasset", script)]);
        ["wall.glb", "wall.fbx"].map(|to| {
            let output = run(folder.path(), &["export", "wall.kasset", "--to", to]);
            assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
            fs::read(folder.path().join(to)).unwrap()
        })
    };
    assert!(exported(WALL) == exported(&without));
}

/// A yard whose parts are all of `concrete`: two that can be broken, and three that cannot.
const YARD: &str = "\
local number = ka.material('number', { tint = '#ffffff' })
local concrete = ka.matter('concrete', { pieces = 0.25 })
local chair = ka.file('./chair_simple.glb')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('wall', { ka.box(1, 1, 0.2):move(0, 0.5, 0) }),
		ka.part('crate', { ka.box(1, 1, 1):sign(number, { 0, 0, 0.5 }, { 0, 0, 1 }, 0.4, { height = 0.2 }) }):move(3, 0.5, 0),
		ka.part('steps', { ka.box(1, 0.2, 1):move(0, 0.1, 0), ka.skin({ ka.ring(1, 0.5, 0), ka.ring(1, 0.5, 0.2) }, { open = 'end' }):move(0, 0.2, 0) }):move(6, 0, 0),
		ka.part('bowl', { ka.skin({ ka.ring(0.4, 0.4, 0), ka.ring(0.6, 0.6, 0.3) }, { open = 'end' }) }):move(9, 0, 0),
		chair:make():named('chair'):move(12, 0, 0),
	}, { matter = concrete })
end })
";

fn yard(toml: &str) -> TempDir {
    let folder = project(&[("yard.kasset", YARD), ("kassets.toml", toml)]);
    let chair = "chair_simple.glb";
    fs::copy(demo().join(chair), folder.path().join(chair)).unwrap();
    folder
}

#[test]
fn validate_says_what_cannot_be_broken() {
    let folder = yard(ON);
    let output = run(folder.path(), &["validate", "yard.kasset", "--json"]);
    // It is a warning: the model is made all the same.
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = &found["models"][0]["findings"];
    let said = said(findings, "cannot_break");
    let wanted = [
        (
            "yard/steps",
            "one of its 2 shapes is open",
            "or give it its own part",
        ),
        ("yard/bowl", "its shape is open", "Close it"),
        (
            "yard/chair",
            "a file gives it",
            "Make its shape in a script",
        ),
    ];
    assert_eq!(said.len(), wanted.len(), "{findings:#}");
    for ((object, message), (path, why, what)) in said.iter().zip(wanted) {
        assert_eq!(*object, Some(path));
        assert!(message.contains(why) && message.contains(what), "{message}");
    }
    let said = text(&run(folder.path(), &["validate", "yard.kasset"]).stdout);
    let line = "  yard/steps: it cannot be broken into pieces: one of its 2 shapes";
    assert!(said.contains(line), "{said}");
}

#[test]
fn a_project_turns_a_module_on() {
    let toml = "# mine\n[modules] # what we use\ndestruction = true # walls\n";
    let folder = project(&[("wall.kasset", WALL), ("kassets.toml", toml)]);
    let from = folder.path();
    let found = inspected(from, &["wall.kasset"]);
    assert_eq!(found["destruction"], true);
    assert!(said(&found["findings"], "module_not_said").is_empty());
    // What rewrites the file keeps its lines.
    let output = run(from, &["limits", "set", "parts", "30"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let kept = fs::read_to_string(from.join("kassets.toml")).unwrap();
    assert!(kept.contains(toml) && kept.contains("parts = 30"), "{kept}");
}

#[test]
fn a_script_that_asks_for_a_module_that_is_off_says_it() {
    // Without a line, both say it, once for the whole model, with the line to write.
    let folder = yard("");
    let from = folder.path();
    let found = inspected(from, &["yard.kasset"]);
    assert_eq!(found["destruction"], false);
    let output = run(from, &["validate", "yard.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let checked = document(&output);
    let checked = &checked["models"][0]["findings"];
    for findings in [&found["findings"], checked] {
        let said = said(findings, "module_not_said");
        let [(None, message)] = said[..] else {
            panic!("{findings:#}")
        };
        assert!(message.contains("destruction = true under [modules]"));
        assert!(message.starts_with("yard.kasset:2 asks for the module"));
    }
    // Nothing breaks them: what cannot be is not said.
    assert!(said(checked, "cannot_break").is_empty(), "{checked:#}");

    // Off, it was chosen: `inspect` says it, and `validate` has nothing to say.
    fs::write(
        from.join("kassets.toml"),
        "[modules]\ndestruction = false\n",
    )
    .unwrap();
    let found = inspected(from, &["yard.kasset"]);
    assert_eq!(found["destruction"], false);
    assert!(said(&found["findings"], "module_not_said").is_empty());
    let page = text(&run(from, &["inspect", "yard.kasset"]).stdout);
    assert!(
        page.contains("destruction is off in kassets.toml"),
        "{page}"
    );
    let output = run(from, &["validate", "yard.kasset", "--json"]);
    let checked = document(&output)["models"][0]["findings"].clone();
    for kind in ["module_not_said", "cannot_break"] {
        assert!(said(&checked, kind).is_empty(), "{checked:#}");
    }

    // A matter that is only a name asks for nothing.
    let named = "return ka.model({ version = 1, make = function()
        return ka.part('a', { ka.box(1, 1, 1) }, { matter = ka.matter('oak') }) end })";
    let folder = project(&[("a.kasset", named)]);
    let found = inspected(folder.path(), &["a.kasset"]);
    assert_eq!(found["destruction"], Value::Null);
    assert_eq!(found["findings"], json!([]));
}

#[test]
fn an_unknown_module_is_an_error() {
    let folder = yard("[modules]\ndestruction = true\nweather = true\n");
    let from = folder.path();
    for of in ["yard.kasset", "chair_simple.glb"] {
        let output = run(from, &["validate", of, "--json"]);
        assert_eq!(output.status.code(), Some(3), "{of}");
        let errors = text(&output.stderr);
        assert!(errors.contains("error: kassets.toml: "), "{errors}");
        let found = document(&output);
        let why = found["modules_not_known"].as_str().unwrap();
        assert!(why.contains("line 3: \"weather\" is not a module"), "{why}");
        // It is said once, and not again of the model.
        let findings = &found["models"][0]["findings"];
        assert!(said(findings, "module_not_said").is_empty(), "{findings:#}");
    }
    let found = inspected(from, &["yard.kasset"]);
    let said = said(&found["findings"], "module_not_said");
    let [(None, message)] = said[..] else {
        panic!("{found:#}")
    };
    assert!(message.contains("line 3"), "{message}");
}

#[test]
fn validate_says_a_matter_that_breaks_nothing() {
    let crate_script = "return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(1, 1, 1) }) end })";
    let yard = "\
local crate = require('./crate.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { crate:make() }, { matter = ka.matter('concrete', { pieces = 0.3 }) })
end })
";
    let fence = "\
return ka.model({ version = 1, make = function()
	local all = { ka.part('wall', { ka.box(9, 1, 0.2) }) }
	for at = 1, 12 do
		all[at + 1] = ka.part('post_' .. at, { ka.box(0.1, 1, 0.1) }):move(at, 0, 1)
	end
	return ka.part('fence', all, { matter = ka.matter('concrete', { pieces = 3 }) })
end })
";
    let folder = project(&[
        ("crate.kasset", crate_script),
        ("yard.kasset", yard),
        ("fence.kasset", fence),
        ("kassets.toml", ON),
    ]);
    let found = |script: &str| {
        let output = run(folder.path(), &["validate", script, "--json"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        document(&output)["models"][0]["findings"].clone()
    };
    let findings = found("yard.kasset");
    let [(Some("yard"), message)] = said(&findings, "cannot_break")[..] else {
        panic!("{findings:#}")
    };
    assert!(message.contains("a model that is placed keeps its own matter"));
    assert!(message.contains("in the script of that model"));

    // Twelve posts are one line, and the wall that breaks is none.
    let findings = found("fence.kasset");
    let [(Some("fence/post_1"), message)] = said(&findings, "cannot_break")[..] else {
        panic!("{findings:#}")
    };
    assert!(message.contains("pieces of 3 m are too large for it"));
    assert!(message.contains("Write a smaller size"));
    // A lid of one board in the matter of its crate is to stay whole.
    let whole = "or ka.matter(\"…\") without \"pieces\", to keep it whole";
    assert!(message.contains(whole), "{message}");
    let mut all = findings.as_array().unwrap().iter();
    let posts = all.find(|it| it["kind"] == "cannot_break").unwrap();
    assert_eq!(posts["count"], 12);
}
