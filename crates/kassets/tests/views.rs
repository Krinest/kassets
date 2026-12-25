//! `ka views`: the views of a project, from the command line.

// No model is of use here.
#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, run, text};

/// What the command says, once it did what was asked.
fn said(from: &Path, args: &[&str]) -> String {
    let output = run(from, &[&["views"][..], args].concat());
    assert_eq!(output.stderr, b"", "{args:?}: {}", text(&output.stderr));
    assert_eq!(output.status.code(), Some(0), "{args:?}");
    text(&output.stdout)
}

fn told(from: &Path, args: &[&str]) -> Value {
    document(&run(from, &[&["views", "--json"][..], args].concat()))
}

/// Why the command is refused, with this code.
fn refused(from: &Path, args: &[&str], code: i32) -> String {
    let output = run(from, &[&["views"][..], args].concat());
    let why = text(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{args:?}: {why}");
    assert_eq!(output.stdout, b"", "{args:?}");
    why
}

/// The files of the views, and what they hold.
fn files(from: &Path) -> Vec<(String, String)> {
    let Ok(entries) = fs::read_dir(from.join("kassets/views")) else {
        return Vec::new();
    };
    let entries = entries.map(|entry| {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        (name, fs::read_to_string(path).unwrap())
    });
    let mut entries: Vec<_> = entries.collect();
    entries.sort();
    entries
}

#[test]
fn a_view_is_kept_renamed_and_deleted() {
    let folder = TempDir::new().unwrap();
    let from = folder.path();
    assert_eq!(said(from, &[]), "no view is kept\n");
    let kept = said(from, &["keep", "Standing"]);
    let (file, content) = files(from).remove(0);
    let row = |name: &str| format!("{name}  {file}  1.6 m high  3 m away  60°  three-quarters\n");
    let written = format!("written: kassets/views/{file}\n");
    assert_eq!(kept, row("Standing") + &written);
    assert_eq!(
        content,
        "version = 1\nname = \"Standing\"\nheight = 1.6\ndistance = 3\nfov = 60\ndirection = 35\n"
    );
    assert_eq!(said(from, &[]), row("Standing"));

    let why = refused(from, &["keep", "Standing", "--fov", "50"], 2);
    assert!(why.contains("--replace") && why.contains(&file), "{why}");
    assert_eq!(files(from), [(file.clone(), content.clone())]);
    let again = ["keep", "Standing", "--replace"];
    assert_eq!(said(from, &again), "nothing to change\n");
    let numbers = [
        "--eye-height",
        "1.2",
        "--distance",
        "2.5",
        "--fov",
        "45",
        "--direction",
        "left",
    ];
    said(from, &[&again[..], &numbers].concat());
    let row = format!("{file}  1.2 m high  2.5 m away  45°  left\n");
    assert_eq!(
        said(from, &["rename", "Standing", "Table"]),
        format!("Table  {row}{written}")
    );
    assert_eq!(files(from).len(), 1);
    assert_eq!(files(from)[0].0, file);

    assert_eq!(
        said(from, &["delete", &file]),
        format!("Table  {row}removed: kassets/views/{file}\n")
    );
    assert!(files(from).is_empty());
    let why = refused(from, &["delete", "Table"], 2);
    assert!(why.contains("the project keeps none"), "{why}");
}

#[test]
fn a_view_is_kept_with_its_light() {
    let folder = TempDir::new().unwrap();
    let from = folder.path();
    let kept = said(from, &["keep", "Room", "--light", "inside"]);
    assert!(kept.contains("  three-quarters  inside\n"), "{kept}");
    let (_, content) = files(from).remove(0);
    assert!(content.ends_with("\nlight = \"inside\"\n"), "{content}");
    assert_eq!(told(from, &[])["views"][0]["light"], "inside");
    // What is not said is as usual, as for the numbers.
    said(from, &["keep", "Room", "--replace"]);
    assert_eq!(told(from, &[])["views"][0]["light"], Value::Null);
}

#[test]
fn a_view_is_a_document_under_json() {
    let folder = TempDir::new().unwrap();
    let from = folder.path();
    let empty = json!({
        "version": 1, "error": null, "folder": "kassets/views", "views": [], "unread": [],
        "complete": true,
    });
    assert_eq!(told(from, &[]), empty);
    let kept = told(from, &["keep", "Table", "--direction", "-12.5"]);
    let file = files(from).remove(0).0;
    let view = json!({
        "name": "Table", "file": file, "height": 1.6, "distance": 3.0, "fov": 60.0,
        "direction": -12.5, "light": null,
    });
    let mut expected = json!({
        "version": 1, "error": null, "action": "written", "file": format!("kassets/views/{file}"),
        "view": view, "folder": "kassets/views", "views": [view], "unread": [], "complete": true,
    });
    assert_eq!(kept, expected);
    let again = ["keep", "Table", "--direction", "-12.5", "--replace"];
    expected["action"] = "unchanged".into();
    assert_eq!(told(from, &again), expected);
    let deleted = told(from, &["delete", "Table"]);
    expected["action"] = "removed".into();
    expected["views"] = json!([]);
    assert_eq!(deleted, expected);

    // One that is not understood is said, and stops nothing.
    let wrong = "name = \"Bar\"\nheight = 0\ndistance = 0\n";
    fs::write(from.join("kassets/views/bar.toml"), wrong).unwrap();
    let found = told(from, &[]);
    assert_eq!(found["error"], Value::Null);
    let unread = &found["unread"][0];
    assert_eq!(unread["file"], "kassets/views/bar.toml");
    assert!(unread["message"].as_str().unwrap().contains("line 3"));
    for given in ["bar", "bar.toml"] {
        let output = run(from, &["views", "rename", given, "Table", "--json"]);
        assert_eq!(output.status.code(), Some(3), "{given}");
        assert_eq!(document(&output)["error"]["kind"], "not_understood");
    }
    assert_eq!(files(from)[0].1, wrong);
}

#[test]
fn two_views_of_the_same_name_are_told_apart() {
    let folder = TempDir::new().unwrap();
    let from = folder.path();
    said(from, &["keep", "Table"]);
    // Kept on another branch.
    let (first, content) = files(from).remove(0);
    let second = "table-0000.toml";
    let other = content.replace("1.6", "1.2");
    fs::write(from.join("kassets/views").join(second), &other).unwrap();
    assert_eq!(said(from, &[]).lines().count(), 2);
    for args in [
        &["rename", "Table", "Bar"][..],
        &["delete", "Table"],
        &["keep", "Table", "--replace"],
    ] {
        let why = refused(from, args, 2);
        assert!(why.contains(&first) && why.contains(second), "{why}");
    }
    assert_eq!(files(from).len(), 2);
    said(from, &["rename", second, "Bar"]);
    // The name of a file without its end is one too, unless it is the name of another view.
    said(from, &["delete", first.strip_suffix(".toml").unwrap()]);
    let left = files(from);
    assert_eq!(left, [(second.to_owned(), other.replace("Table", "Bar"))]);
}

#[test]
fn a_wrong_view_is_refused_and_nothing_is_written() {
    let folder = TempDir::new().unwrap();
    let from = folder.path();
    for args in [
        &["keep"][..],
        &["keep", "Front"],
        &["keep", "eye level"],
        &["keep", " "],
        &["keep", "Table", "--fov", "200"],
        &["keep", "Table", "--distance", "0"],
        &["keep", "Table", "--direction", "top"],
        &["rename", "Table", "Bar"],
    ] {
        refused(from, args, 2);
        assert!(!from.join("kassets").exists(), "{args:?}");
    }
    said(from, &["keep", "Table"]);
    said(from, &["keep", "Bar"]);
    let before = files(from);
    refused(from, &["rename", "Table", "Bar"], 2);
    refused(from, &["rename", "Table", "TOP"], 2);
    assert_eq!(files(from), before);
}

#[test]
fn the_views_are_those_of_the_project_of_the_folder() {
    let folder = TempDir::new().unwrap();
    let from = folder.path();
    let seats = from.join("project/seats");
    fs::create_dir_all(&seats).unwrap();
    said(from, &["keep", "Table", "--folder", "project"]);
    let file = files(&from.join("project")).remove(0).0;
    let found = told(from, &["--folder", "project"]);
    assert_eq!(found["folder"], "project/kassets/views");
    assert_eq!(found["views"][0]["file"], file);
    said(&seats, &["keep", "Bar"]);
    assert!(!seats.join("kassets").exists());
    assert_eq!(files(&from.join("project")).len(), 2);
}
