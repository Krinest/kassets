//! `ka categories`, through the real binary, on folders written here.

// The helpers about the content of a model are of no use here: none is opened.
#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, run, text};

/// Empty files: no model is opened.
fn folder(names: &[&str]) -> TempDir {
    let folder = TempDir::new().unwrap();
    for name in names {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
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

#[test]
fn the_folders_give_the_categories() {
    let folder = folder(&[
        "a/office_chairs/fbx/1.fbx",
        "b/Office-Chairs/2.glb",
        "lamps/3.glb",
        "lamps/3.png",
    ]);
    let list = said(folder.path(), &["categories"]);
    assert_eq!(list, "1  Lamps\n2  Office chairs\n");
    assert!(!folder.path().join("kassets.toml").exists());

    let output = run(folder.path(), &["categories", "--json"]);
    let expected = json!({
        "version": 1,
        "error": null,
        "categories": [
            {"name": "Lamps", "models": ["lamps/3.glb"]},
            {"name": "Office chairs", "models": ["a/office_chairs/fbx/1.fbx", "b/Office-Chairs/2.glb"]},
        ],
        "files": [],
        "exports": [],
        "complete": true,
    });
    assert_eq!(document(&output), expected);

    let empty = TempDir::new().unwrap();
    let list = said(empty.path(), &["categories"]);
    assert_eq!(list, "no model in the folder\n");
}

/// A model that would never end, were it run.
const ENDLESS: &str = "while true do end\nreturn ka.model({})";

#[test]
fn the_categories_count_the_scripts() {
    let folder = folder(&["lamps/brass.glb", "seats/old.fbx"]);
    for script in [
        "seats/chair.kasset",
        "seats/stool.kasset",
        "tables/desk.kasset",
    ] {
        let script = folder.path().join(script);
        fs::create_dir_all(script.parent().unwrap()).unwrap();
        fs::write(script, ENDLESS).unwrap();
    }
    // A category of files alone is none.
    assert_eq!(
        said(folder.path(), &["categories"]),
        "2  Seats\n1  Tables\nbeside the models: 2 files\n"
    );
    let listed = document(&run(folder.path(), &["categories", "--json"]));
    let categories = json!([
        {"name": "Seats", "models": ["seats/chair.kasset", "seats/stool.kasset"]},
        {"name": "Tables", "models": ["tables/desk.kasset"]},
    ]);
    assert_eq!(listed["categories"], categories);
    assert_eq!(listed["files"], json!(["lamps/brass.glb", "seats/old.fbx"]));
    assert_eq!(listed["exports"], json!([]));

    // They are moved as the files are, which still have a category.
    let moved = ["categories", "move", "seats/stool.kasset", "seats/old.fbx"];
    assert_eq!(
        said(folder.path(), &[&moved[..], &["--to", "Tables"]].concat()),
        "now in Tables: 1 model, 1 file\nwritten: kassets.toml\n"
    );
}

#[test]
fn a_script_that_only_serves_others_is_no_model() {
    let folder = folder(&["seats/chair.glb"]);
    fs::write(folder.path().join("seats/chair_sizes.kasset"), "return 2").unwrap();
    // It puts no file apart either.
    let listed = document(&run(folder.path(), &["categories", "--json"]));
    let seats = json!([{"name": "Seats", "models": ["seats/chair.glb"]}]);
    assert_eq!(listed["categories"], seats);
    assert_eq!(listed["files"], json!([]));
    let found = document(&run(folder.path(), &["search", "chair", "--json"]));
    assert_eq!(found["models"], json!(["seats/chair.glb"]));
    assert_eq!(found["files"], json!([]));

    fs::write(folder.path().join("seats/stool.kasset"), ENDLESS).unwrap();
    let list = said(folder.path(), &["categories"]);
    assert_eq!(list, "1  Seats\nbeside the models: 1 file\n");
}

#[test]
fn a_change_says_what_it_did_and_can_be_taken_back() {
    let folder = folder(&["chairs/1.glb", "chairs/2.glb", "lamps/3.glb"]);
    let from = folder.path();
    let categories = |args: &[&str]| said(from, &[&["categories"][..], args].concat());
    assert_eq!(
        categories(&["rename", "chairs", "Seats"]),
        "Chairs is now Seats: 2 models\nwritten: kassets.toml\n"
    );
    assert_eq!(
        categories(&["rename", "Lamps", "seats"]),
        "Lamps is now in Seats: 1 model\nwritten: kassets.toml\n"
    );
    assert_eq!(
        categories(&["move", "chairs/1.glb", "lamps/3.glb", "--to", "To mend"]),
        "now in To mend: 2 models\nwritten: kassets.toml\n"
    );
    assert_eq!(
        kept(&folder),
        "[categories]\n\"chairs/\" = \"Seats\"\n\"chairs/1.glb\" = \"To mend\"\n\
         \"lamps/\" = \"Seats\"\n\"lamps/3.glb\" = \"To mend\"\n"
    );
    assert_eq!(categories(&[]), "1  Seats\n2  To mend\n");
    assert_eq!(
        categories(&["move", "lamps/3.glb", "--to", "to mend"]),
        "nothing to change\n"
    );
    assert_eq!(
        categories(&["reset", "To mend"]),
        "as the folders: 2 models\nwritten: kassets.toml\n"
    );
    assert_eq!(
        categories(&["reset", "--all"]),
        "as the folders: 3 models\nremoved: kassets.toml, no change is left\n"
    );
    assert!(!from.join("kassets.toml").exists());
}

#[test]
fn a_change_is_a_document_under_json() {
    let folder = folder(&["set/chairs/1.glb", "set/lamps/2.glb"]);
    let args = ["categories", "move", "set/chairs/1.glb", "--to", "Lamps"];
    let args = [&args[..], &["--folder", "set", "--json"]].concat();
    let expected = json!({
        "version": 1,
        "error": null,
        "action": "written",
        "file": "set/kassets.toml",
        "changed": ["chairs/1.glb"],
        "categories": [{"name": "Lamps", "models": ["chairs/1.glb", "lamps/2.glb"]}],
        "files": [],
        "exports": [],
        "complete": true,
    });
    assert_eq!(document(&run(folder.path(), &args)), expected);
    let again = document(&run(folder.path(), &args));
    assert_eq!(again["action"], "unchanged");
    assert_eq!(again["changed"], json!([]));
}

#[test]
fn a_wrong_change_writes_nothing() {
    let folder = folder(&["chairs/1.glb", "chairs/notes.txt"]);
    let elsewhere = TempDir::new().unwrap();
    let outside = elsewhere.path().join("2.glb");
    fs::write(&outside, "").unwrap();
    let outside = outside.to_str().unwrap();
    let wrong: [(&[&str], i32); 12] = [
        (&["rename", "Sofas", "Seats"], 2),
        (&["rename", "Chairs", " "], 2),
        (&["rename", "Chairs"], 2),
        (&["reset", "Sofas"], 2),
        (&["reset"], 2),
        (&["reset", "Chairs", "--all"], 2),
        (&["move", "chairs/1.glb"], 2),
        (&["move", "chairs", "--to", "Seats"], 2),
        (&["move", "chairs/notes.txt", "--to", "Seats"], 2),
        (&["move", outside, "--to", "Seats"], 2),
        (&["move", "chairs/gone.glb", "--to", "Seats"], 3),
        (&["--folder", "gone"], 3),
    ];
    for (args, code) in wrong {
        let output = run(folder.path(), &[&["categories"][..], args].concat());
        assert_eq!(output.status.code(), Some(code), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!folder.path().join("kassets.toml").exists(), "{args:?}");
    }
}

#[test]
fn a_file_that_is_not_understood_is_said_and_kept() {
    let folder = folder(&["chairs/1.glb"]);
    let file = folder.path().join("kassets.toml");
    let broken = "[categories]\n\"chairs/\" = 3\n";
    fs::write(&file, broken).unwrap();
    for args in [
        &["categories", "--json"][..],
        &["categories", "rename", "Chairs", "Seats", "--json"],
        &["categories", "reset", "--all", "--json"],
    ] {
        let output = run(folder.path(), args);
        assert_eq!(output.status.code(), Some(3), "{args:?}");
        let error: Value = document(&output)["error"].clone();
        assert_eq!(error["kind"], "not_understood");
        assert_eq!(error["file"], "kassets.toml");
        assert!(error["message"].as_str().unwrap().contains("line 2"));
        assert_eq!(kept(&folder), broken);
    }
}
