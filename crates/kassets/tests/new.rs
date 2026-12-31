//! `ka new`, through the real binary.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Output;

use kassets_script::api::START;
use serde_json::Value;
use tempfile::TempDir;

use common::{command, document, run, text};

/// A folder to work in, and a home that lasts from one command to the next.
struct Workshop {
    project: TempDir,
    home: TempDir,
}

impl Workshop {
    fn new() -> Self {
        Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.project.path().join(name)
    }

    fn run<S: AsRef<OsStr>>(&self, args: &[S]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let output = command(binary, self.project.path(), &self.home)
            .args(args)
            .output();
        output.expect("kassets starts")
    }

    /// All that is in the folder, the hidden files too.
    fn holds(&self) -> Vec<String> {
        let entries = fs::read_dir(self.project.path()).unwrap();
        let mut names: Vec<String> = entries
            .map(|it| it.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

/// What it said on the error output.
fn refused(output: &Output, code: i32) -> String {
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{said}");
    assert_eq!(text(&output.stdout), "");
    said
}

fn done(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    text(&output.stdout)
}

#[test]
fn a_new_script_renders() {
    let workshop = Workshop::new();
    let said = done(&workshop.run(&["new", "chair.kasset"]));
    let first = said.lines().next().unwrap();
    assert_eq!(
        first,
        "chair.kasset: written. See it: ka render chair.kasset"
    );
    assert_eq!(
        fs::read_to_string(workshop.at("chair.kasset")).unwrap(),
        START
    );
    assert_eq!(workshop.holds(), ["chair.kasset"]);

    let output = workshop.run(&["render", "chair.kasset"]);
    done(&output);
    assert!(workshop.at("chair.png").is_file());
}

#[test]
fn a_file_that_exists_is_not_written_over() {
    let workshop = Workshop::new();
    fs::write(workshop.at("chair.kasset"), "mine").unwrap();
    fs::write(workshop.at("locked.kasset"), "mine too").unwrap();
    let read_only = fs::Permissions::from_mode(0o444);
    fs::set_permissions(workshop.at("locked.kasset"), read_only).unwrap();
    fs::create_dir(workshop.at("folder.kasset")).unwrap();

    // The name without its ending is the same file.
    for name in ["chair.kasset", "chair", "locked.kasset", "folder.kasset"] {
        let said = refused(&workshop.run(&["new", name]), 2);
        assert!(said.contains("it is there already"), "{name}: {said}");
    }
    assert_eq!(
        fs::read_to_string(workshop.at("chair.kasset")).unwrap(),
        "mine"
    );
    let locked = fs::read_to_string(workshop.at("locked.kasset")).unwrap();
    assert_eq!(locked, "mine too");
    assert_eq!(
        workshop.holds(),
        ["chair.kasset", "folder.kasset", "locked.kasset"]
    );
}

#[test]
fn a_link_that_leads_nowhere_is_not_written_through() {
    let workshop = Workshop::new();
    symlink("gone.kasset", workshop.at("chair.kasset")).unwrap();
    let said = refused(&workshop.run(&["new", "chair.kasset"]), 2);
    assert!(said.contains("it is there already"), "{said}");
    assert!(workshop.at("chair.kasset").is_symlink());
    assert_eq!(workshop.holds(), ["chair.kasset"]);
}

#[test]
fn kasset_is_added_to_a_name_without_an_ending() {
    let workshop = Workshop::new();
    fs::create_dir(workshop.at("seats")).unwrap();
    let said = done(&workshop.run(&["new", "seats/arm chair"]));
    let first = said.lines().next().unwrap();
    assert_eq!(
        first,
        "seats/arm chair.kasset: written. See it: ka render 'seats/arm chair.kasset'"
    );
    assert!(workshop.at("seats/arm chair.kasset").is_file());
    // A name that begins as an option is written so that it is not taken for one.
    let said = done(&workshop.run(&["new", "--", "-x"]));
    assert!(said.contains("ka render ./-x.kasset"), "{said}");
}

#[test]
fn another_ending_is_a_wrong_command() {
    let workshop = Workshop::new();
    for (name, right) in [
        ("chair.lua", "chair.kasset"),
        ("chair.glb", "chair.kasset"),
        ("chair.luau", "chair.kasset"),
        ("chair.kassets", "chair.kasset"),
    ] {
        let said = refused(&workshop.run(&["new", name]), 2);
        assert!(said.contains("a script ends in .kasset"), "{said}");
        assert!(said.contains(&format!("`ka new {right}`")), "{said}");
    }
    assert_eq!(workshop.holds(), [""; 0]);
    // The case of the ending does not count, as for the other commands.
    done(&workshop.run(&["new", "chair.KASSET"]));
    assert_eq!(workshop.holds(), ["chair.KASSET"]);
}

#[test]
fn a_folder_that_does_not_exist_is_not_made() {
    let workshop = Workshop::new();
    fs::write(workshop.at("file"), "").unwrap();
    symlink("nowhere", workshop.at("link")).unwrap();
    for name in [
        "gone/chair.kasset",
        "file/chair.kasset",
        "link/chair.kasset",
    ] {
        let said = refused(&workshop.run(&["new", name]), 3);
        let folder = name.split('/').next().unwrap();
        let why = format!("there is no folder \"{folder}\"");
        assert!(said.contains(&why), "{said}");
    }
    assert_eq!(workshop.holds(), ["file", "link"]);
}

#[test]
fn a_name_that_kassets_refuses_is_refused() {
    let workshop = Workshop::new();
    let names: [(&[u8], &str); 7] = [
        (b".chair.kasset", "hidden"),
        (b".kasset", "hidden"),
        (b"ch\\air.kasset", "\\"),
        (b"ch\nair.kasset", "control character"),
        (b"ch\xffair.kasset", "UTF-8"),
        (b"seats/", "no name of a file"),
        (b"..", "no name of a file"),
    ];
    for (name, why) in names {
        let args = [OsStr::new("new"), OsStr::from_bytes(name)];
        let said = refused(&workshop.run(&args), 2);
        assert!(said.contains(why), "{name:?}: {said}");
    }
    assert_eq!(workshop.holds(), [""; 0]);
}

#[test]
fn a_file_that_cannot_be_written_leaves_nothing() {
    let workshop = Workshop::new();
    let folder = workshop.at("closed");
    fs::create_dir(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    let output = workshop.run(&["new", "closed/chair.kasset", "--json"]);
    let left = fs::read_dir(&folder).unwrap().count();
    // Before anything can fail: the temporary folder is taken away.
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(output.status.code(), Some(3), "{}", text(&output.stderr));
    assert_eq!(document(&output)["error"]["kind"], "unwritable");
    assert_eq!(left, 0);
}

#[test]
fn only_a_project_that_is_not_trusted_is_said_so() {
    let workshop = Workshop::new();
    fs::write(workshop.at("kassets.toml"), "").unwrap();
    let said = done(&workshop.run(&["new", "chair.kasset"]));
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 2, "{said}");
    assert!(lines[1].contains("is not trusted"), "{said}");
    assert!(lines[1].contains("`ka trust "), "{said}");

    // Writing a script trusts nothing.
    let said = done(&workshop.run(&["validate", ".", "--json"]));
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(said["models"].as_array().unwrap().len(), 0, "{said:#}");

    done(&workshop.run(&["trust"]));
    let said = done(&workshop.run(&["new", "table.kasset"]));
    assert_eq!(said.lines().count(), 1, "{said}");
}

#[test]
fn a_new_script_is_said_in_json() {
    let workshop = Workshop::new();
    let output = workshop.run(&["new", "chair", "--json"]);
    done(&output);
    let said = document(&output);
    assert_eq!(said["version"], 1);
    assert_eq!(said["error"], Value::Null);
    assert_eq!(said["file"], "chair.kasset");
    assert_eq!(said["trusted"], false);
    let project = fs::canonicalize(workshop.project.path()).unwrap();
    assert_eq!(said["project"], project.to_str().unwrap());

    let output = workshop.run(&["new", "chair", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let error = &document(&output)["error"];
    assert_eq!(error["kind"], "usage");
    assert_eq!(error["file"], "chair.kasset");
}

#[test]
fn the_page_of_the_functions_starts_next_with_new() {
    let page = done(&run(TempDir::new().unwrap().path(), &["api"]));
    let next = page.split("\nNext\n").nth(1).expect("Next");
    let first = next.lines().next().unwrap();
    assert!(
        first.trim_start().starts_with("ka new stool.kasset "),
        "{first}"
    );
}

#[test]
fn the_page_of_the_functions_says_what_comes_next() {
    let page = done(&run(TempDir::new().unwrap().path(), &["api"]));
    let next = page.split("\nNext\n").nth(1).expect("Next");
    for command in [
        "  ka export stool.kasset --engine ",
        "  ka place yard.kasset yard/crate --by ",
    ] {
        let lines = next.lines().filter(|line| line.starts_with(command));
        assert_eq!(lines.count(), 1, "{command}: {next}");
    }
}
