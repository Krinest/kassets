//! `ka size`, and what the other commands say of a model that is corrected.

// No model of the demo is of use here.
#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, gltf, run, text};

/// A folder with models as large as given, in metres.
fn folder(models: &[(&str, f64)]) -> TempDir {
    let folder = TempDir::new().unwrap();
    for (name, size) in models {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let nodes = json!([{"name": "thing", "mesh": 0, "scale": [size, size, size]}]);
        fs::write(path, gltf(nodes, json!({}))).unwrap();
    }
    folder
}

/// What the command says, once it did what was asked.
fn said(from: &Path, args: &[&str]) -> String {
    let output = run(from, args);
    assert_eq!(output.stderr, b"", "{args:?}: {}", text(&output.stderr));
    assert_eq!(output.status.code(), Some(0), "{args:?}");
    text(&output.stdout)
}

fn kept(folder: &TempDir) -> String {
    fs::read_to_string(folder.path().join("kassets.toml")).unwrap()
}

fn inspected(from: &Path, model: &str) -> Value {
    document(&run(from, &["inspect", model, "--json"]))
}

fn kinds(findings: &Value) -> Vec<&str> {
    let kinds = findings.as_array().unwrap().iter();
    let kinds = kinds.map(|finding| finding["kind"].as_str().unwrap());
    kinds.filter(|kind| *kind != "no_normals").collect()
}

#[test]
fn a_corrected_model_has_its_real_size() {
    let folder = folder(&[("set/chair.gltf", 0.005)]);
    let from = folder.path();
    let before = inspected(from, "set/chair.gltf");
    assert_eq!(before["correction"], Value::Null);
    assert_eq!(kinds(&before["findings"]), ["too_small"]);

    said(from, &["size", "set", "set", "--factor", "200"]);
    let after = inspected(from, "set/chair.gltf");
    assert_eq!(after["size_m"]["height"], 1.0);
    let correction = json!({"factor": 200.0, "place": "set/"});
    assert_eq!(after["correction"], correction);
    assert_eq!(kinds(&after["findings"]), [] as [&str; 0]);
    let shown = said(from, &["inspect", "set/chair.gltf"]);
    let lines: Vec<_> = shown.lines().take(3).collect();
    assert_eq!(
        lines[1..],
        [
            "size       1 m × 0 cm × 1 m (width × depth × height)",
            "corrected  × 200, by set/ in kassets.toml",
        ]
    );
    // One model, or all those of a folder.
    for path in ["set/chair.gltf", "set", "."] {
        let found = document(&run(from, &["validate", path, "--json"]));
        assert_eq!(found["not_corrected"], Value::Null);
        let findings = &found["models"][0]["findings"];
        assert_eq!(kinds(findings), [] as [&str; 0], "{path}");
    }
    // The corrected size is the one that is judged.
    said(from, &["size", "set", "set", "--factor", "1000000"]);
    let found = document(&run(from, &["validate", ".", "--json"]));
    assert_eq!(kinds(&found["models"][0]["findings"]), ["too_big"]);

    // The eyes are 1.6 m above the ground: they look at the middle of a model of one metre.
    said(from, &["size", "set", "set", "--factor", "200"]);
    let args = ["render", "set/chair.gltf", "--view", "eye-level"];
    let small = ["--size", "32x32", "--driver", "software", "--json"];
    let drawn = document(&run(from, &[&args[..], &small].concat()));
    let middle = drawn["camera"]["target"][1].as_f64().unwrap();
    assert!((middle - 0.5).abs() < 1e-5, "{drawn}");
}

#[test]
fn a_folder_corrects_all_its_models() {
    let folder = folder(&[("set/a.gltf", 0.01), ("set/b.gltf", 0.01), ("c.gltf", 0.01)]);
    let from = folder.path();
    assert_eq!(said(from, &["size"]), "no size is corrected\n");
    assert_eq!(
        said(from, &["size", "set", "set/", "--factor", "100"]),
        "set/: × 100\nwritten: kassets.toml\n"
    );
    assert_eq!(
        said(from, &["size", "set", "set/b.gltf", "--factor", "2.5"]),
        "set/b.gltf: × 2.5, 2.5 cm × 0 cm × 2.5 cm (width × depth × height)\n\
         written: kassets.toml\n"
    );
    assert_eq!(
        kept(&folder),
        "[scale]\n\"set/\" = 100\n\"set/b.gltf\" = 2.5\n"
    );
    assert_eq!(said(from, &["size"]), "× 100  set/\n× 2.5  set/b.gltf\n");
    for (model, high) in [("set/a.gltf", 1.0), ("set/b.gltf", 0.025), ("c.gltf", 0.01)] {
        assert_eq!(inspected(from, model)["size_m"]["height"], high, "{model}");
    }
}

#[test]
fn the_length_of_a_side_gives_the_factor() {
    let folder = folder(&[("a.gltf", 0.0077), ("b.gltf", 100.0)]);
    let from = folder.path();
    assert_eq!(
        said(from, &["size", "set", "a.gltf", "--height", "77cm"]),
        "a.gltf: × 100, 77 cm × 0 cm × 77 cm (width × depth × height)\nwritten: kassets.toml\n"
    );
    // The same length for two models is a factor for each.
    let args = [
        "size", "set", "a.gltf", "b.gltf", "--width", "1 m", "--json",
    ];
    let found = document(&run(from, &args));
    let corrections = found["corrections"].as_array().unwrap();
    assert_eq!(corrections[1], json!({"factor": 0.01, "place": "b.gltf"}));
    for model in ["a.gltf", "b.gltf"] {
        let wide = inspected(from, model)["size_m"]["width"].as_f64().unwrap();
        assert!((wide - 1.0).abs() < 2e-5, "{model}: {wide}");
    }
}

#[test]
fn a_correction_is_taken_back() {
    let folder = folder(&[("set/a.gltf", 0.01), ("set/b.gltf", 0.01)]);
    let from = folder.path();
    said(from, &["size", "set", "set", "--factor", "100"]);
    said(from, &["size", "set", "set/a.gltf", "--factor", "10"]);
    assert_eq!(
        said(from, &["size", "reset", "set/a.gltf"]),
        "set/a.gltf: × 100, by set/\nwritten: kassets.toml\n"
    );
    assert_eq!(
        said(from, &["size", "reset", "set/b.gltf"]),
        "nothing to change\n"
    );
    // One that is gone still has a line to take away.
    said(from, &["size", "set", "set/b.gltf", "--factor", "10"]);
    fs::remove_file(from.join("set/b.gltf")).unwrap();
    said(from, &["size", "reset", "set/b.gltf"]);
    let output = run(from, &["size", "reset", "set/b.gltf"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        said(from, &["size", "reset", "set"]),
        "set: as the file says\nremoved: kassets.toml, no correction is left\n"
    );
    assert!(!from.join("kassets.toml").exists());
}

#[test]
fn a_correction_is_a_document_under_json() {
    let folder = folder(&[("set/a.gltf", 0.01)]);
    let from = folder.path();
    let set = ["size", "set", "set/a.gltf", "--factor", "100", "--json"];
    let corrections = json!([{"factor": 100.0, "place": "set/a.gltf"}]);
    let mut expected = json!({
        "version": 1,
        "error": null,
        "action": "written",
        "changed": ["set/a.gltf"],
        "left": [],
        "file": "kassets.toml",
        "corrections": corrections,
    });
    assert_eq!(document(&run(from, &set)), expected);
    expected["action"] = "unchanged".into();
    expected["changed"] = json!([]);
    assert_eq!(document(&run(from, &set)), expected);
    let expected = json!({
        "version": 1,
        "error": null,
        "file": "kassets.toml",
        "corrections": corrections,
    });
    assert_eq!(document(&run(from, &["size", "--json"])), expected);
}

#[test]
fn the_model_is_never_written() {
    let folder = folder(&[("a.gltf", 0.01)]);
    let from = folder.path();
    let before = fs::read(from.join("a.gltf")).unwrap();
    said(from, &["size", "set", "a.gltf", "--height", "1m"]);
    said(from, &["size", "reset", "a.gltf"]);
    assert_eq!(fs::read(from.join("a.gltf")).unwrap(), before);
    assert_eq!(fs::read_dir(from).unwrap().count(), 1);
}

#[test]
fn the_same_correction_from_any_folder_of_the_project() {
    let folder = folder(&[("project/set/a.gltf", 0.01)]);
    let project = folder.path().join("project");
    fs::write(project.join("kassets.toml"), "").unwrap();
    let file = || fs::read_to_string(project.join("kassets.toml")).unwrap();
    // From around the project, in it, and beside the model: whoever opens the model alone finds it.
    for (from, model) in [
        (folder.path().to_owned(), "project/set/a.gltf"),
        (project.clone(), "set/a.gltf"),
        (project.join("set"), "a.gltf"),
    ] {
        fs::write(project.join("kassets.toml"), "").unwrap();
        said(&from, &["size", "set", model, "--factor", "100"]);
        assert_eq!(file(), "[scale]\n\"set/a.gltf\" = 100\n", "{model}");
        assert!(!folder.path().join("kassets.toml").exists());
        assert_eq!(inspected(&from, model)["size_m"]["height"], 1.0);
    }
}

#[test]
fn a_factor_that_makes_no_sense_is_refused() {
    let folder = folder(&[("a.gltf", 0.01), ("huge.gltf", 1e8), ("set/b.gltf", 0.01)]);
    let from = folder.path();
    fs::write(from.join("notes.txt"), "").unwrap();
    let wrong: [(&[&str], i32); 17] = [
        (&["a.gltf", "--factor", "0"], 2),
        (&["a.gltf", "--factor", "-1"], 2),
        (&["a.gltf", "--factor", "NaN"], 2),
        (&["a.gltf", "--factor", "a lot"], 2),
        (&["a.gltf", "--factor", "1e7"], 2),
        // The model has no size any more.
        (&["huge.gltf", "--factor", "1000000"], 2),
        // Too thin to be measured on that side.
        (&["a.gltf", "--depth", "1m"], 2),
        (&["a.gltf", "--height", "1000km"], 2),
        (&["a.gltf", "--height", "100000m"], 2),
        (&["a.gltf", "--height", "77"], 2),
        // A folder has no length.
        (&["set", "--height", "1m"], 2),
        (&["a.gltf", "--height", "1m", "--width", "1m"], 2),
        (&["a.gltf"], 2),
        (&["--factor", "2"], 2),
        (&["notes.txt", "--factor", "2"], 2),
        (&["gone.gltf", "--factor", "2"], 3),
        // One that is wrong, and nothing is written for the other.
        (&["a.gltf", "gone.gltf", "--factor", "2"], 3),
    ];
    for (args, code) in wrong {
        let output = run(from, &[&["size", "set"][..], args].concat());
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {said}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!from.join("kassets.toml").exists(), "{args:?}");
    }
}

#[test]
fn a_file_that_is_not_understood_is_said_and_the_models_are_shown() {
    let folder = folder(&[("a.gltf", 0.01), ("b.gltf", 0.01)]);
    let from = folder.path();
    let broken = "[scale]\n\"a.gltf\" = 0\n";
    fs::write(from.join("kassets.toml"), broken).unwrap();
    let found = inspected(from, "a.gltf");
    assert_eq!(found["size_m"]["height"], 0.01);
    assert_eq!(found["correction"], Value::Null);
    assert_eq!(kinds(&found["findings"]), ["not_corrected"]);

    // Of a folder it is said once, and no model is wrong for it.
    let output = run(from, &["validate", ".", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let found = document(&output);
    assert!(found["not_corrected"].as_str().unwrap().contains("line 2"));
    assert_eq!(kinds(&found["models"][0]["findings"]), [] as [&str; 0]);
    let warnings = text(&output.stderr);
    assert_eq!(warnings.matches("kassets.toml").count(), 1, "{warnings}");

    let output = run(from, &["size", "set", "b.gltf", "--factor", "2", "--json"]);
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(document(&output)["error"]["kind"], "not_understood");
    assert_eq!(kept(&folder), broken);
}

/// A box so many metres wide, written by a script.
const STOOL: &str = "return ka.model({ version = 1, make = function()\n\
    return ka.part('stool', { ka.box(0.5, 0.4, 0.3) })\n\
    end })";

#[test]
fn a_folder_that_is_corrected_leaves_its_scripts() {
    let folder = folder(&[("set/a.gltf", 0.01)]);
    let from = folder.path();
    fs::write(from.join("set/stool.kasset"), STOOL).unwrap();
    // It only serves others: it is no model.
    fs::write(from.join("set/foot.kasset"), "return 1").unwrap();
    let before = inspected(from, "set/stool.kasset");

    assert_eq!(
        said(from, &["size", "set", "set", "--factor", "100"]),
        "set/: × 100\nleft: set/stool.kasset, a script says its own size\nwritten: kassets.toml\n"
    );
    assert_eq!(inspected(from, "set/a.gltf")["size_m"]["height"], 1.0);
    // Not even through its folder.
    let after = inspected(from, "set/stool.kasset");
    assert_eq!(after["correction"], Value::Null);
    assert_eq!(after["size_m"], before["size_m"]);

    let again = ["size", "set", "set", "--factor", "100", "--json"];
    let document = document(&run(from, &again));
    assert_eq!(document["left"], json!(["set/stool.kasset"]));
}

#[test]
fn ka_size_on_a_script_says_where_its_size_is() {
    let folder = folder(&[("a.gltf", 0.01)]);
    let from = folder.path();
    fs::write(from.join("stool.kasset"), STOOL).unwrap();
    let why = "it is a script: its size is the one that its text says, in metres. \
               Change it there";

    let asked: [&[&str]; 4] = [
        &["set", "stool.kasset", "--factor", "2"],
        &["set", "stool.kasset", "--height", "1m"],
        // Nothing is written for the file beside it either.
        &["set", "a.gltf", "stool.kasset", "--factor", "2"],
        &["reset", "stool.kasset"],
    ];
    for args in asked {
        let output = run(from, &[&["size"][..], args, &["--json"][..]].concat());
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let error = &document(&output)["error"];
        assert_eq!(error["kind"], "a_script", "{args:?}");
        assert_eq!(error["file"], "stool.kasset", "{args:?}");
        assert_eq!(error["message"], why, "{args:?}");
        assert!(!from.join("kassets.toml").exists(), "{args:?}");
    }

    // A line that an earlier version wrote is read, does not apply, and can be taken back.
    let line = "[scale]\n\"stool.kasset\" = 2\n";
    fs::write(from.join("kassets.toml"), line).unwrap();
    assert_eq!(inspected(from, "stool.kasset")["correction"], Value::Null);
    assert_eq!(
        said(from, &["size", "reset", "stool.kasset"]),
        "stool.kasset: a script says its own size\nremoved: kassets.toml, no correction is left\n"
    );
}
