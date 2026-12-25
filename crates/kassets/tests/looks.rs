//! `ka looks`: the looks of a project, from the command line.

// No model is of use here.
#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, run, text};

const SILK: &str = "# mine\nversion = 1\nname = \"Silk\"\ntexture = { color = \"silk.png\" }\n\
                    pattern = 0.5\ntint = \"#0a141e\"\nroughness = 0.25\n\n[[layer]]\nid = 1\n\
                    name = \"Dust\"\nstrength = 0.4\ntint = \"#c8c8c8\"\n";
const RED: &str = "name = \"Red\"\ntint = \"#ff0000\"\n";

/// A project that keeps two looks.
fn project() -> TempDir {
    let folder = TempDir::new().unwrap();
    fs::create_dir_all(folder.path().join("kassets/looks")).unwrap();
    write(folder.path(), "silk-23ab.toml", SILK);
    write(folder.path(), "red.toml", RED);
    folder
}

fn write(from: &Path, file: &str, text: &str) {
    fs::write(from.join("kassets/looks").join(file), text).unwrap();
}

fn read(from: &Path, file: &str) -> String {
    fs::read_to_string(from.join("kassets/looks").join(file)).unwrap()
}

/// What the command says, once it did what was asked.
fn said(from: &Path, args: &[&str]) -> String {
    let output = run(from, &[&["looks"][..], args].concat());
    assert_eq!(output.stderr, b"", "{args:?}: {}", text(&output.stderr));
    assert_eq!(output.status.code(), Some(0), "{args:?}");
    text(&output.stdout)
}

fn told(from: &Path, args: &[&str]) -> Value {
    document(&run(from, &[&["looks", "--json"][..], args].concat()))
}

/// Why the command is refused.
fn refused(from: &Path, args: &[&str]) -> String {
    let output = run(from, &[&["looks"][..], args].concat());
    let why = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{args:?}: {why}");
    assert_eq!(output.stdout, b"", "{args:?}");
    why
}

#[test]
fn a_look_is_listed_renamed_and_deleted() {
    let empty = TempDir::new().unwrap();
    assert_eq!(said(empty.path(), &[]), "no look is kept\n");
    assert!(!empty.path().join("kassets").exists());

    let folder = project();
    let from = folder.path();
    let silk = "silk-23ab.toml  silk.png, pattern 0.5 m, tint #0a141e, roughness 0.25, 1 layer\n";
    assert_eq!(
        said(from, &[]),
        format!("Red   red.toml        tint #ff0000\nSilk  {silk}")
    );
    assert_eq!(
        said(from, &["rename", "silk", "Silk"]),
        "nothing to change\n".to_owned()
    );
    let written = "written: kassets/looks/silk-23ab.toml\n";
    assert_eq!(
        said(from, &["rename", "Silk", "Dark silk"]),
        format!("Dark silk  {silk}{written}")
    );
    let expected = SILK.replace("\"Silk\"", "\"Dark silk\"");
    assert_eq!(read(from, "silk-23ab.toml"), expected);

    // Neither the case nor another name of the same file.
    for args in [
        &["rename", "Dark silk", "Red"][..],
        &["rename", "Dark silk", "RED"],
        &["rename", "Dark silk", " "],
        &["rename", "Wool", "Cotton"],
        &["delete", "Wool"],
    ] {
        refused(from, args);
    }
    assert_eq!(read(from, "silk-23ab.toml"), expected);
    assert_eq!(
        said(from, &["delete", "red.toml"]),
        "Red  red.toml  tint #ff0000\nremoved: kassets/looks/red.toml\n"
    );
    assert!(!from.join("kassets/looks/red.toml").exists());

    write(from, "other.toml", &expected);
    let why = refused(from, &["delete", "Dark silk"]);
    assert!(why.contains("other.toml") && why.contains("silk-23ab.toml"));
}

#[test]
fn a_look_is_a_document_under_json() {
    let folder = project();
    let from = folder.path();
    let red = json!({
        "name": "Red", "file": "red.toml", "texture": null, "pattern": null, "tint": "#ff0000",
        "roughness": null, "metallic": null, "layers": 0,
    });
    let silk = json!({
        "name": "Silk", "file": "silk-23ab.toml", "texture": {"color": "silk.png"},
        "pattern": 0.5, "tint": "#0a141e", "roughness": 0.25, "metallic": null, "layers": 1,
    });
    let expected = json!({
        "version": 1, "error": null, "folder": "kassets/looks", "looks": [red, silk],
        "unread": [], "complete": true,
    });
    assert_eq!(told(from, &[]), expected);
    let expected = json!({
        "version": 1, "error": null, "action": "removed", "file": "kassets/looks/red.toml",
        "look": red, "folder": "kassets/looks", "looks": [silk], "unread": [], "complete": true,
    });
    assert_eq!(told(from, &["delete", "Red"]), expected);

    // The paths are those of the file from any folder of the project.
    fs::create_dir(from.join("seats")).unwrap();
    let found = told(from, &["--folder", "seats"]);
    assert_eq!(found["looks"], json!([silk]));

    write(from, "bad.toml", "name = ");
    let found = told(from, &[]);
    assert_eq!(found["error"], Value::Null);
    assert_eq!(found["unread"][0]["file"], "kassets/looks/bad.toml");
    let output = run(from, &["looks", "delete", "bad", "--json"]);
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(document(&output)["error"]["kind"], "not_understood");
}
