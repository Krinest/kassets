//! `ka place`: one piece of an assembly, moved, added and taken away through the real binary.

// No model of the demo is of use here.
#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, run, text};

/// A metre wide, 80 cm high, with a lid that is a part of its own. Its pivot is under it.
const CRATE: &str = "\
return ka.model({
	version = 1,
	make = function()
		return ka.part('crate', {
			ka.box(1, 0.7, 1):move(0, 0.35, 0),
			ka.part('lid', { ka.box(1, 0.1, 1) }):move(0, 0.75, 0),
		})
	end,
})
";

/// A slab, and a loop that places six crates, two metres from each other.
const YARD: &str = "\
local crate = require('./crate.kasset')
return ka.model({
	version = 1, -- of ka
	settings = { ka.whole('crates', 6, { min = 0, max = 12 }) },
	make = function(s)
		local things = { ka.part('slab', { ka.box(16, 0.1, 4):move(0, -0.05, 0) }) }
		for i = 1, s.crates do
			table.insert(things, crate:make():move(2 * i, 0, 0):named('crate_' .. i))
		end
		return ka.part('yard', things)
	end,
})
";

const LINE: &str = "\tplaced = \"./yard.placed.toml\",\n";

fn project() -> TempDir {
    let project = TempDir::new().unwrap();
    write(&project, "crate.kasset", CRATE);
    write(&project, "yard.kasset", YARD);
    project
}

fn write(project: &TempDir, name: &str, text: &str) {
    fs::write(project.path().join(name), text).unwrap();
}

fn read(project: &TempDir, name: &str) -> Option<String> {
    fs::read_to_string(project.path().join(name)).ok()
}

fn placed(project: &TempDir) -> Option<String> {
    read(project, "yard.placed.toml")
}

/// What the command says, once it did what was asked.
#[track_caller]
fn done(project: &TempDir, more: &[&str]) -> String {
    let output = run(
        project.path(),
        &[&["place", "yard.kasset"][..], more].concat(),
    );
    assert_eq!(text(&output.stderr), "", "{more:?}");
    assert_eq!(output.status.code(), Some(0), "{more:?}");
    text(&output.stdout)
}

/// What it says when it does not do it, with its code. Nothing is written.
#[track_caller]
fn refused(project: &TempDir, code: i32, more: &[&str]) -> String {
    let both = || [read(project, "yard.kasset"), placed(project)];
    let before = both();
    let output = run(
        project.path(),
        &[&["place", "yard.kasset"][..], more].concat(),
    );
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{more:?}: {said}");
    assert_eq!(both(), before, "{more:?}");
    said
}

#[track_caller]
fn inspected(project: &TempDir) -> Value {
    let output = run(project.path(), &["inspect", "yard.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    document(&output)
}

#[track_caller]
fn git(from: &Path, args: &[&str]) {
    let home = TempDir::new().unwrap();
    let mut git: Command = command(Path::new("/usr/bin/env"), from, &home);
    if let Some(path) = std::env::var_os("PATH") {
        git.env("PATH", path);
    }
    let who = ["-c", "user.name=Yard", "-c", "user.email=yard"];
    let output = git.arg("git").args(who).args(args).output().unwrap();
    let said = text(&output.stdout) + &text(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {said}");
}

#[test]
fn two_pieces_moved_on_two_branches_merge() {
    let project = project();
    let from = project.path();
    done(&project, &["yard/crate_2", "--turn", "5"]);
    done(&project, &["yard/crate_4", "--turn", "5"]);
    git(from, &["init", "--quiet", "--initial-branch=main"]);
    git(from, &["add", "."]);
    git(from, &["commit", "--quiet", "-m", "both"]);

    git(from, &["switch", "--quiet", "-c", "one"]);
    // One that has a table, and one that has none.
    done(&project, &["yard/crate_2", "--at", "4,0,1"]);
    done(&project, &["yard/crate_1", "--at", "2,0,1"]);
    git(from, &["commit", "--quiet", "-am", "one"]);
    git(from, &["switch", "--quiet", "main"]);
    git(from, &["switch", "--quiet", "-c", "other"]);
    done(&project, &["yard/crate_4", "--at", "8,0,-1"]);
    done(&project, &["yard/crate_5", "--away"]);
    git(from, &["commit", "--quiet", "-am", "other"]);
    git(from, &["merge", "--quiet", "--no-edit", "one"]);

    let found = inspected(&project);
    let placed = found["placed"].as_array().unwrap().iter();
    let placed: Vec<Value> = placed.map(|it| json!([it["part"], it["at"]])).collect();
    let expected = [
        json!(["yard/crate_1", [2.0, 0.0, 1.0]]),
        json!(["yard/crate_2", [4.0, 0.0, 1.0]]),
        json!(["yard/crate_4", [8.0, 0.0, -1.0]]),
        json!(["yard/crate_5", null]),
    ];
    assert_eq!(placed, expected);
}

#[test]
fn a_line_that_is_not_touched_keeps_its_bytes() {
    let project = project();
    write(
        &project,
        "yard.kasset",
        &YARD.replace("of ka\n", &format!("of ka\n{LINE}")),
    );
    let script = read(&project, "yard.kasset");
    let before = "\
# As on the day of the visit.
version = 1

# Against the fence.
[[placed]]
key = 'yard/crate_5' # the red one
at = [10.0, 0.000, 1.50]

[[placed]]
key = 'yard/crate_2'
turn = 1.5e1
";
    write(&project, "yard.placed.toml", before);
    let said = done(&project, &["yard/crate_2", "--by", "0,0,0.4"]);
    assert_eq!(said, "yard.placed.toml: yard/crate_2 moved 400 mm\n");
    let expected = format!("{before}at = [4, 0, 0.4]\nwas = [4, 0, 0]\n");
    assert_eq!(placed(&project), Some(expected.clone()));
    // The same again changes nothing.
    let said = done(&project, &["yard/crate_2", "--at", "4,0,0.4"]);
    let unchanged = "yard.placed.toml: yard/crate_2 is so already, nothing to change\n";
    assert_eq!(said, unchanged);
    assert_eq!(placed(&project), Some(expected));
    assert_eq!(read(&project, "yard.kasset"), script);
}

#[test]
fn the_script_asks_for_its_places_after_the_first_one() {
    let project = project();
    let gesture = ["yard/crate_3", "--at", "6.4,0,0", "--turn", "15"];
    let said = "\
yard.placed.toml: yard/crate_3 moved 400 mm, turned 15 degrees
yard.kasset: placed = \"./yard.placed.toml\" is added to its ka.model
";
    // Tried, it says the same and writes nothing.
    let tried = done(&project, &[&gesture[..], &["--try"][..]].concat());
    assert_eq!(tried, format!("{said}nothing is written\n"));
    assert_eq!(placed(&project), None);
    assert_eq!(read(&project, "yard.kasset").as_deref(), Some(YARD));

    assert_eq!(done(&project, &gesture), said);
    let asks = YARD.replace("of ka\n", &format!("of ka\n{LINE}"));
    assert_eq!(read(&project, "yard.kasset"), Some(asks.clone()));
    let table = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nat = [6.4, 0, 0]\nturn = 15\n\
                 was = [6, 0, 0]\n";
    assert_eq!(placed(&project).as_deref(), Some(table));
    let found = inspected(&project);
    assert_eq!(found["placed"][0]["at"], json!([6.4, 0.0, 0.0]));
    assert_eq!(found["findings"], json!([]), "{found:#}");

    // Once only, and it stays when nothing is left to ask for.
    done(&project, &["yard/crate_3", "--away"]);
    let said = done(&project, &["yard/crate_3", "--as-script"]);
    let expected = "\
yard.placed.toml: yard/crate_3 is where yard.kasset puts it
yard.placed.toml: no piece is left in it, and yard.kasset still asks for it
";
    assert_eq!(said, expected);
    assert_eq!(placed(&project).as_deref(), Some("version = 1\n"));
    assert_eq!(read(&project, "yard.kasset"), Some(asks));
}

#[test]
fn a_script_whose_line_cannot_be_written_says_it() {
    let project = project();
    let made_apart = YARD
        .replace("return ka.model({", "local said = {")
        .replace("\n})\n", "\n}\nreturn ka.model(said)\n");
    write(&project, "yard.kasset", &made_apart);
    let gesture = ["yard/crate_3", "--at", "6.4,0,0"];
    let said = refused(&project, 1, &gesture);
    assert!(
        said.contains("write placed = \"./yard.placed.toml\" in its ka.model"),
        "{said}"
    );
    // What it says to do is enough.
    let asks = made_apart.replace("of ka\n", &format!("of ka\n{LINE}"));
    write(&project, "yard.kasset", &asks);
    write(&project, "yard.placed.toml", "version = 1\n");
    done(&project, &gesture);
    assert_eq!(read(&project, "yard.kasset"), Some(asks));
}

#[test]
fn a_part_that_is_drawn_is_not_moved() {
    let project = project();
    let pieces = [
        ("yard/slab", "slab is drawn by yard.kasset, not placed"),
        (
            "yard/crate_2/lid",
            "lid is in crate.kasset: open it to move it there",
        ),
        (
            "yard",
            "yard is the model itself: what places it says where it is",
        ),
    ];
    for (piece, what) in pieces {
        for gesture in [&["--at", "0,0,0"][..], &["--away"], &["--turn", "5"]] {
            let said = refused(&project, 2, &[&[piece][..], gesture].concat());
            assert_eq!(said, format!("error: yard.kasset: {what}\n"));
        }
    }
    let said = refused(&project, 2, &["yard/crat_2", "--turn", "5"]);
    assert!(
        said.contains("there is no piece \"yard/crat_2\": \"yard/crate_2\"?"),
        "{said}"
    );

    // Whoever wrote it in the text reads the same.
    let tables = pieces.map(|(piece, _)| format!("[[placed]]\nkey = \"{piece}\"\nturn = 5\n"));
    write(&project, "yard.placed.toml", &tables.concat());
    write(
        &project,
        "yard.kasset",
        &YARD.replace("of ka\n", &format!("of ka\n{LINE}")),
    );
    let found = inspected(&project);
    let findings = found["findings"].as_array().unwrap().iter();
    let found: Vec<&str> = findings.filter_map(|it| it["message"].as_str()).collect();
    assert_eq!(found, pieces.map(|(_, what)| what));
}

#[test]
fn one_more_piece_never_takes_a_key_that_was_there() {
    let project = project();
    let put_down = |more: &[&str]| {
        let args = [&["--model", "crate.kasset", "--json"][..], more].concat();
        let said: Value = serde_json::from_str(&done(&project, &args)).unwrap();
        said["part"].as_str().unwrap().to_owned()
    };
    let one = put_down(&["--at", "0,0,1"]);
    let other = put_down(&["--at", "0,0,-1", "--turn", "30"]);
    assert!(
        one.starts_with("yard/crate_") && one.len() == "yard/crate_".len() + 4,
        "{one}"
    );
    assert_ne!(one, other);
    let found = inspected(&project);
    let parts = found["parts"].as_array().unwrap().iter();
    let paths: Vec<&str> = parts.filter_map(|it| it["path"].as_str()).collect();
    for key in ["yard/crate_1", &one, &other] {
        assert_eq!(
            paths.iter().filter(|it| **it == key).count(),
            1,
            "{paths:?}"
        );
    }

    // The script does not have it: there is nothing of it to go back to.
    let said = refused(&project, 2, &[one.as_str(), "--as-script"]);
    assert!(said.contains("--away takes it away"), "{said}");
    done(&project, &[one.as_str(), "--away"]);
    let left = placed(&project).unwrap();
    assert!(!left.contains(&one) && left.contains(&other), "{left}");
}

#[test]
fn a_piece_is_put_down_on_another() {
    let project = project();
    let output = done(
        &project,
        &["--model", "crate.kasset", "--on", "yard/crate_2", "--json"],
    );
    let said: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(said["gesture"], json!("put_down"));
    assert_eq!(said["at"], json!([4.0, 0.8, 0.0]));
    assert_eq!(said["model"], json!("./crate.kasset"));
    // On that one, which is higher.
    let on = said["part"].as_str().unwrap();
    let said = done(&project, &["--model", "crate.kasset", "--on", on]);
    assert!(
        said.ends_with(&format!(" put down at 4, 1.6, 0, on {on}\n")),
        "{said}"
    );
    let said = done(&project, &["--model", "crate.kasset", "--on", "yard/slab"]);
    assert!(
        said.ends_with(" put down at 0, 0, 0, on yard/slab\n"),
        "{said}"
    );
}

#[test]
fn what_a_model_does_not_take_is_put_back() {
    let project = project();
    write(
        &project,
        "wrong.kasset",
        "return ka.model({ version = 1, make = function() error('no') end })",
    );
    let said = refused(&project, 1, &["--model", "wrong.kasset", "--at", "0,0,0"]);
    assert!(said.starts_with("error: wrong.kasset:1: "), "{said}");
    // Only the run after it says that a number is too far.
    let said = refused(&project, 1, &["yard/crate_2", "--at", "2000000,0,0"]);
    assert!(
        said.contains("What was written before is put back"),
        "{said}"
    );
    let said = refused(&project, 2, &["--model", "yard.kasset", "--at", "0,0,0"]);
    assert!(said.contains("it would hold itself"), "{said}");
    let said = refused(&project, 3, &["--model", "none.kasset", "--at", "0,0,0"]);
    assert!(said.starts_with("error: none.kasset: "), "{said}");
    for more in [
        &["yard/crate_2"][..],
        &["--model", "crate.kasset"],
        &["yard/crate_2", "--at", "1,2"],
        &["yard/crate_2", "--away", "--turn", "5"],
    ] {
        refused(&project, 2, more);
    }
}
