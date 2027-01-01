//! `ka place`: one piece of an assembly, moved, added, repeated and taken away through the real binary.

// No model of the demo is of use here.
#[allow(dead_code)]
mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::Path;
use std::process::Command;

use kassets_core::glam::Vec3;
use kassets_core::trust::Runnable;
use kassets_core::{FindingKind, Folder, Model, Reading};
use kassets_script::{Asked, Files, Limits, Stop};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, gltf, run, text};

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

/// The model that a script gives, as it is on the disk.
#[track_caller]
fn made(project: &TempDir, script: &str) -> Reading {
    let folder = Folder::open(project.path()).unwrap();
    let script = Runnable::named(&folder, &folder.root().join(script)).unwrap();
    let made = kassets_script::model(
        &script,
        &Asked::default(),
        &Limits::default(),
        &Stop::default(),
        &mut Files::default(),
    );
    made.unwrap().reading
}

/// Two opposite corners of the box around what a part draws itself, in the model.
#[track_caller]
fn box_of(model: &Model, path: &str) -> [Vec3; 2] {
    let part = &model.parts[model.part_at(path).unwrap()];
    let surfaces = &model.meshes[part.mesh.unwrap()].surfaces;
    let points = surfaces.iter().flat_map(|it| &it.positions);
    let points = points.map(|it| part.world.transform_point3(*it));
    let none = [Vec3::INFINITY, Vec3::NEG_INFINITY];
    points.fold(none, |[min, max], it| [min.min(it), max.max(it)])
}

/// Where the pivots of some pieces are in the model that comes. None for one that is not there.
#[track_caller]
fn assert_pivots(project: &TempDir, expected: &[(&str, Option<[f32; 3]>)]) {
    let model = made(project, "yard.kasset").model;
    for (key, expected) in expected {
        let found = model.part_at(key).map(|part| model.parts[part].pivot());
        let is_there = match (found, expected) {
            (Some(found), Some(expected)) => found.distance(Vec3::from_array(*expected)) < 1e-4,
            (found, expected) => found.is_none() && expected.is_none(),
        };
        assert!(is_there, "{key}: {found:?}, and not {expected:?}");
    }
}

/// Puts three of the crates in a pile, and gives the path of one more that is put down on them.
#[track_caller]
fn pile(project: &TempDir) -> String {
    done(project, &["yard/crate_3", "--at", "4,0.8,0"]);
    done(project, &["yard/crate_4", "--at", "4.2,1.6,0"]);
    let more = ["--model", "crate.kasset", "--at", "4.2,2.4,0", "--json"];
    let said: Value = serde_json::from_str(&done(project, &more)).unwrap();
    said["part"].as_str().unwrap().to_owned()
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
        said.contains(
            "write placed = \"./yard.placed.toml\" in its ka.model, and `version = 1` in yard.placed.toml"
        ),
        "{said}"
    );
    // A text that is there is not to be written over.
    write(&project, "yard.placed.toml", "version = 1\n# The yard.\n");
    let said = refused(&project, 1, &gesture);
    assert!(
        said.contains("in its ka.model, then ask again") && !said.contains("version = 1"),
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
fn a_script_of_two_models_says_which_one_asks_for_the_places() {
    let project = project();
    let lamp = "local lamp = ka.model({ version = 1, make = function()
	return ka.part('lamp', { ka.box(0.1, 1, 0.1) })
end })
";
    let two = format!("{lamp}{YARD}");
    write(&project, "yard.kasset", &two);
    let gesture = ["yard/crate_3", "--at", "6.4,0,0"];
    let said = refused(&project, 1, &gesture);
    let what =
        "write placed = \"./yard.placed.toml\" in the ka.model that it gives back, line 5, and";
    assert!(said.contains(what), "{said}");
    // What it says to do is enough.
    write(
        &project,
        "yard.kasset",
        &two.replace("of ka\n", &format!("of ka\n{LINE}")),
    );
    write(&project, "yard.placed.toml", "version = 1\n");
    done(&project, &gesture);
}

#[test]
fn a_piece_of_a_model_that_stays_in_the_script_says_what_to_write() {
    let project = project();
    let yard = |asks: &str| {
        format!(
            "local crate = require('./crate.kasset')
local shed = ka.model({{ version = 1, {asks}make = function()
	return ka.part('shed', {{ crate:make():move(1, 0, 0) }})
end }})
return ka.model({{ version = 1, make = function()
	return ka.part('yard', {{ shed:make() }})
end }})
"
        )
    };
    write(&project, "yard.kasset", &yard(""));
    let said = refused(&project, 2, &["yard/shed/crate", "--turn", "5"]);
    let what = "crate is in shed, a model that stays in yard.kasset, so you write its place yourself: put placed = \
                \"./shed.placed.toml\" in the ka.model of shed, and a table for crate in that file, beside \
                yard.kasset";
    assert_eq!(said, format!("error: yard.kasset: {what}\n"));
    // What it says to do is enough.
    let asks = "placed = './shed.placed.toml', ";
    write(&project, "yard.kasset", &yard(asks));
    let table = "[[placed]]\nkey = \"shed/crate\"\nat = [3, 0, 0]\n";
    write(&project, "shed.placed.toml", table);
    assert_pivots(&project, &[("yard/shed/crate", Some([3.0, 0.0, 0.0]))]);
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
        said.ends_with(&format!(
            " put down at 4, 1.6, 0, on {on}, at a height of 1.6 m\n"
        )),
        "{said}"
    );
    let said = done(&project, &["--model", "crate.kasset", "--on", "yard/slab"]);
    assert!(
        said.ends_with(" put down at 0, 0, 0, on yard/slab, at a height of 0 m\n"),
        "{said}"
    );
}

#[test]
fn what_a_model_does_not_take_is_not_written() {
    let project = project();
    write(
        &project,
        "wrong.kasset",
        "return ka.model({ version = 1, make = function() error('no') end })",
    );
    let said = refused(&project, 1, &["--model", "wrong.kasset", "--at", "0,0,0"]);
    assert!(said.starts_with("error: wrong.kasset:1: "), "{said}");
    // Only the run says that a number is too far, and it comes before anything is written: a file that
    // was written and put back is another one. The second name keeps the first from being given again.
    let script = project.path().join("yard.kasset");
    let kept = project.path().join("kept");
    fs::hard_link(&script, &kept).unwrap();
    let too_far = ["yard/crate_2", "--at", "2000000,0,0"];
    let said = refused(&project, 1, &too_far);
    assert!(
        said.contains("`at` holds 2000000") && said.ends_with(". Nothing is written\n"),
        "{said}"
    );
    let number = |path: &Path| fs::metadata(path).unwrap().ino();
    assert_eq!(number(&script), number(&kept));
    // Tried, it says what it would say.
    let tried = refused(&project, 1, &[&too_far[..], &["--try"]].concat());
    assert_eq!(tried, said);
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

#[test]
fn a_model_is_named_from_the_script_that_asks_for_the_places() {
    let project = project();
    fs::create_dir(project.path().join("yards")).unwrap();
    let yard = YARD.replace("of ka\n", &format!("of ka\n{LINE}"));
    write(&project, "yards/yard.kasset", &yard);
    write(&project, "yards/yard.placed.toml", "version = 1\n");
    write(
        &project,
        "main.kasset",
        "return require('./yards/yard.kasset')\n",
    );
    // Two of one name: the one that was asked for is a metre higher.
    write(&project, "yards/crate.kasset", CRATE);
    write(&project, "crate.kasset", &CRATE.replace("0.7,", "1.7,"));
    let args = ["place", "main.kasset", "--model", "crate.kasset", "--at"];
    let output = run(project.path(), &[&args[..], &["0,0,2", "--json"]].concat());
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let said = document(&output);
    assert_eq!(said["file"], json!("yards/yard.placed.toml"));
    assert_eq!(said["model"], json!("../crate.kasset"));
    let model = made(&project, "main.kasset").model;
    let [min, max] = box_of(&model, said["part"].as_str().unwrap());
    assert!((max.y - min.y - 1.7).abs() < 1e-4, "{min} {max}");
}

#[test]
fn the_other_places_of_a_text_that_was_not_asked_for_are_said() {
    let project = project();
    let table = |key: &str| format!("\n[[placed]]\nkey = \"yard/{key}\"\nturn = 5\n");
    // The last one is of no piece: it changes nothing.
    let tables = ["crate_1", "crate_2", "crate_13"].map(table).concat();
    write(
        &project,
        "yard.placed.toml",
        &format!("version = 1\n{tables}"),
    );
    let gesture = ["yard/crate_3", "--away"];
    let tried = done(&project, &[&gesture[..], &["--try", "--json"]].concat());
    let tried: Value = serde_json::from_str(&tried).unwrap();
    assert_eq!((&tried["others"], &tried["pieces"]), (&json!(2), &json!(4)));
    let expected = "\
yard.placed.toml: yard/crate_3 taken away
yard.kasset: placed = \"./yard.placed.toml\" is added to its ka.model
yard.placed.toml: 2 other places were in it already, and are put on too
";
    assert_eq!(done(&project, &gesture), expected);
    // They were on already.
    let said = done(&project, &["yard/crate_4", "--away"]);
    assert_eq!(said, "yard.placed.toml: yard/crate_4 taken away\n");

    // A script that asks for nothing does not ask for a text that is empty.
    write(&project, "yard.kasset", YARD);
    let only = format!("version = 1\n{}", table("crate_1"));
    write(&project, "yard.placed.toml", &only);
    let said = done(&project, &["yard/crate_1", "--as-script"]);
    let expected = "yard.placed.toml: yard/crate_1 is where yard.kasset puts it\n";
    assert_eq!(said, expected);
    assert_eq!(read(&project, "yard.kasset").as_deref(), Some(YARD));
}

#[test]
fn a_text_that_is_a_link_is_written_where_it_leads() {
    let project = project();
    let link = project.path().join("yard.placed.toml");
    symlink("shared.placed.toml", &link).unwrap();
    let gesture = ["yard/crate_3", "--away"];
    let said = refused(&project, 3, &gesture);
    let nowhere = "error: yard.placed.toml: it is a link to a file that is not there\n";
    assert_eq!(said, nowhere);

    write(&project, "shared.placed.toml", "version = 1\n");
    let expected = "\
shared.placed.toml: yard/crate_3 taken away
yard.kasset: placed = \"./yard.placed.toml\" is added to its ka.model
";
    assert_eq!(done(&project, &gesture), expected);
    assert!(link.is_symlink());
    let shared = read(&project, "shared.placed.toml").unwrap();
    assert!(shared.contains("gone = true"), "{shared}");
}

#[test]
fn what_is_in_the_model_that_is_given_back_is_not_moved() {
    let project = project();
    write(
        &project,
        "shed.kasset",
        "local crate = require('./crate.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('shed', { ka.part('door', { ka.box(1, 2, 0.1) }), crate:make() })
end })",
    );
    let yard = "local shed = require('./shed.kasset')
return ka.model({ version = 1, make = function() return shed:make() end })";
    write(&project, "yard.kasset", yard);
    let pieces = ["door", "crate"];
    let what = pieces.map(|it| format!("{it} is in shed.kasset: open it to move it there"));
    for (piece, what) in pieces.iter().zip(&what) {
        let said = refused(&project, 2, &[&format!("shed/{piece}"), "--turn", "5"]);
        assert_eq!(said, format!("error: yard.kasset: {what}\n"));
    }
    // Whoever wrote it in the text reads the same.
    let tables = pieces.map(|it| format!("[[placed]]\nkey = \"shed/{it}\"\nturn = 5\n"));
    write(&project, "yard.placed.toml", &tables.concat());
    let asks = yard.replace("make = f", "placed = './yard.placed.toml', make = f");
    write(&project, "yard.kasset", &asks);
    let found = inspected(&project);
    let findings = found["findings"].as_array().unwrap().iter();
    let found: Vec<&str> = findings.filter_map(|it| it["message"].as_str()).collect();
    assert_eq!(found, what);
}

/// A point of the row is, in the yard, ten metres away on X, with its X and its Z one for the other.
#[test]
fn a_piece_goes_where_it_is_asked_in_a_group_that_is_mirrored_and_turned() {
    let project = project();
    write(
        &project,
        "yard.kasset",
        "\
local crate = require('./crate.kasset')
return ka.model({
	version = 1,
	make = function()
		local row = ka.part('row', {
			crate:make():move(1, 0, 0):named('a'),
			crate:make():move(3, 0, 0.5):named('b'),
		})
		return ka.part('yard', { row:mirror('x'):turn('y', 90):move(10, 0, 0) })
	end,
})
",
    );
    // Its pivot is in the middle of its height, and out of it.
    write(
        &project,
        "drum.kasset",
        "return ka.model({ version = 1, make = function()
	return ka.part('drum', { ka.box(0.4, 0.6, 0.2):move(0.5, 0, 0) })
end })",
    );
    // A triangle that its own node makes twice as large, two metres wide and high.
    let node =
        json!([{ "name": "board", "mesh": 0, "scale": [2, 2, 2], "translation": [5, 0, 0] }]);
    write(&project, "board.gltf", &gltf(node, json!({})));

    done(&project, &["yard/row/a", "--at", "2,0,1"]);
    done(&project, &["yard/row/b", "--by", "1,0,0.25"]);
    let put_down = |model: &str| {
        let args = ["--on", "yard/row/a", "--turn", "90", "--json", "--model"];
        let said = done(&project, &[&args[..], &[model]].concat());
        let said: Value = serde_json::from_str(&said).unwrap();
        said["part"].as_str().unwrap().to_owned()
    };
    let (drum, board) = (put_down("drum.kasset"), put_down("board.gltf"));
    assert!(drum.starts_with("yard/row/drum_"), "{drum}");

    let reading = made(&project, "yard.kasset");
    // Where the script puts them was written as it says it.
    let mut findings = reading.findings.iter();
    assert!(findings.all(|it| it.kind != FindingKind::MovedSince));
    let model = &reading.model;
    let is_at = |found: Vec3, x: f32, y: f32, z: f32| {
        assert!(found.distance(Vec3::new(x, y, z)) < 1e-4, "{found}");
    };
    let pivot = |path: &str| model.parts[model.part_at(path).unwrap()].pivot();
    is_at(pivot("yard/row/a"), 11.0, 0.0, 2.0);
    is_at(pivot("yard/row/b"), 10.75, 0.0, 4.0);
    // Each lies on the crate, which is 80 cm high, its middle over the one of the crate.
    let [min, max] = box_of(model, &drum);
    is_at(min, 10.8, 0.8, 1.9);
    is_at(max, 11.2, 1.4, 2.1);
    let [min, max] = box_of(model, &board);
    is_at(min, 10.0, 0.8, 2.0);
    is_at(max, 12.0, 2.8, 2.0);
}

#[test]
fn what_stands_on_a_piece_goes_with_it() {
    let project = project();
    let more = pile(&project);
    let before = placed(&project);
    let gesture = ["yard/crate_2", "--by", "0,0,1"];
    let said = format!(
        "\
yard.placed.toml: yard/crate_2 moved 1000 mm
yard.placed.toml: yard/crate_3 goes with it, to 4, 0.8, 1
yard.placed.toml: yard/crate_4 goes with it, to 4.2, 1.6, 1
yard.placed.toml: {more} goes with it, to 4.2, 2.4, 1
"
    );
    let tried = done(&project, &[&gesture[..], &["--try"]].concat());
    assert_eq!(tried, format!("{said}nothing is written\n"));
    assert_eq!(placed(&project), before);
    assert_eq!(done(&project, &gesture), said);
    assert_pivots(
        &project,
        &[
            ("yard/crate_2", Some([4.0, 0.0, 1.0])),
            ("yard/crate_3", Some([4.0, 0.8, 1.0])),
            ("yard/crate_4", Some([4.2, 1.6, 1.0])),
            (more.as_str(), Some([4.2, 2.4, 1.0])),
            ("yard/crate_1", Some([2.0, 0.0, 0.0])),
        ],
    );

    // They turn around the pivot of the one that is held.
    let turned = done(&project, &["yard/crate_2", "--turn", "90", "--json"]);
    let turned: Value = serde_json::from_str(&turned).unwrap();
    let other = |part: &str, at: [f64; 3], given: Value| json!({ "part": part, "at": at, "turn": 90.0, "given": given, "model": null });
    let expected = json!([
        other("yard/crate_3", [4.0, 0.8, 1.0], json!([6.0, 0.0, 0.0])),
        other("yard/crate_4", [4.0, 1.6, 0.8], json!([8.0, 0.0, 0.0])),
        other(&more, [4.0, 2.4, 0.8], Value::Null),
    ]);
    assert_eq!(turned["carried"], expected, "{turned:#}");
    assert_eq!(turned["part"], json!("yard/crate_2"));
    assert_pivots(
        &project,
        &[
            ("yard/crate_2", Some([4.0, 0.0, 1.0])),
            ("yard/crate_4", Some([4.0, 1.6, 0.8])),
            (more.as_str(), Some([4.0, 2.4, 0.8])),
        ],
    );
}

#[test]
fn alone_leaves_what_stands_on_it() {
    let project = project();
    let more = pile(&project);
    let gesture = ["yard/crate_2", "--at", "4,0,1.5", "--alone"];
    let said = done(&project, &gesture);
    let expected = format!(
        "\
yard.placed.toml: yard/crate_2 moved 1500 mm
yard.placed.toml: yard/crate_3 stood on it, and now hangs over nothing
yard.placed.toml: yard/crate_4 stood on it, and now hangs over nothing
yard.placed.toml: {more} stood on it, and now hangs over nothing
"
    );
    assert_eq!(said, expected);
    assert_pivots(
        &project,
        &[
            ("yard/crate_2", Some([4.0, 0.0, 1.5])),
            ("yard/crate_3", Some([4.0, 0.8, 0.0])),
            ("yard/crate_4", Some([4.2, 1.6, 0.0])),
        ],
    );
    // The JSON has what it carries, and nothing for one that carries nothing.
    let said = done(
        &project,
        &["yard/crate_3", "--turn", "5", "--try", "--json"],
    );
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(said["carried"][0]["part"], json!("yard/crate_4"));
    let said = done(&project, &["yard/crate_1", "--turn", "5", "--json"]);
    let said: Value = serde_json::from_str(&said).unwrap();
    for name in ["carried", "repeated", "over_nothing", "is_load_unknown"] {
        assert!(said.get(name).is_none(), "{said:#}");
    }
}

#[test]
fn a_try_says_that_a_new_piece_will_have_another_name() {
    let project = project();
    let more = ["--model", "crate.kasset", "--at", "0,0,1"];
    let again = ["yard/crate_2", "--by", "0,0,1.5", "--repeat", "2"];
    for gesture in [&more[..], &again] {
        let said = done(&project, &[gesture, &["--try"]].concat());
        let end = "\nnothing is written, and a new piece will have another name\n";
        assert!(said.ends_with(end), "{said}");
        assert_eq!(placed(&project), None);
        let written = done(&project, gesture);
        assert!(!written.contains("another name"), "{written}");
        fs::remove_file(project.path().join("yard.placed.toml")).unwrap();
        write(&project, "yard.kasset", YARD);
    }
}

#[test]
fn a_piece_taken_away_says_what_stood_on_it() {
    let project = project();
    let more = pile(&project);
    let gesture = ["yard/crate_3", "--away"];
    let tried = done(&project, &[&gesture[..], &["--try", "--json"]].concat());
    let tried: Value = serde_json::from_str(&tried).unwrap();
    assert_eq!(tried["over_nothing"], json!(["yard/crate_4", more]));
    let expected = format!(
        "\
yard.placed.toml: yard/crate_3 taken away
yard.placed.toml: yard/crate_4 stood on it, and now hangs over nothing
yard.placed.toml: {more} stood on it, and now hangs over nothing
"
    );
    assert_eq!(done(&project, &gesture), expected);
    assert_pivots(
        &project,
        &[
            ("yard/crate_3", None),
            ("yard/crate_4", Some([4.2, 1.6, 0.0])),
            (more.as_str(), Some([4.2, 2.4, 0.0])),
        ],
    );
}

#[test]
fn a_repeat_writes_as_many_pieces() {
    let project = project();
    done(&project, &["yard/crate_2", "--turn", "30"]);
    let gesture = ["yard/crate_2", "--by", "0,0,1.2", "--repeat"];
    let said = done(&project, &[&gesture[..], &["3", "--json"]].concat());
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(said["gesture"], json!("repeated"));
    assert_eq!(said["at"], json!([4.0, 0.0, 0.0]));
    assert_eq!(said["pieces"], json!(4));
    let more = said["repeated"].as_array().unwrap();
    let keys: Vec<&str> = more.iter().filter_map(|it| it["part"].as_str()).collect();
    assert_eq!(keys.len(), 3, "{said:#}");
    assert_pivots(
        &project,
        &[
            ("yard/crate_2", Some([4.0, 0.0, 0.0])),
            (keys[0], Some([4.0, 0.0, 1.2])),
            (keys[1], Some([4.0, 0.0, 2.4])),
            (keys[2], Some([4.0, 0.0, 3.6])),
        ],
    );
    // Each is as turned.
    let model = made(&project, "yard.kasset").model;
    let way = |key: &str| model.parts[model.part_at(key).unwrap()].world.x_axis;
    let (first, last) = (way("yard/crate_2"), way(keys[2]));
    assert!(first.abs_diff_eq(last, 1e-5), "{first} {last}");

    // Each key is said, and nothing is tied: one of them is repeated in its turn.
    let said = done(&project, &[keys[2], "--by", "-1.2,0,0", "--repeat", "1"]);
    let lines: Vec<&str> = said.lines().collect();
    let [first, second] = lines[..] else {
        panic!("{said}");
    };
    let repeated = format!("yard.placed.toml: {} repeated once", keys[2]);
    assert_eq!(first, repeated);
    assert!(
        second.starts_with("yard.placed.toml: yard/crate_")
            && second.ends_with(" put down at 2.8, 0, 3.6"),
        "{said}"
    );
}

#[test]
fn a_repeat_whose_pieces_overlap_says_it() {
    let project = project();
    let repeat = |by: &str| {
        done(
            &project,
            &["yard/crate_2", "--by", by, "--repeat", "2", "--try"],
        )
    };
    let what = "yard.placed.toml: two that follow each other overlap: --by goes from pivot to pivot, and not \
                from the end of one to the next\n";
    // A crate is a metre wide.
    assert!(repeat("0,0,0.5").contains(what));
    for by in ["0,0,1", "0,0,1.5", "0,0.8,0"] {
        let said = repeat(by);
        assert!(!said.contains("overlap"), "{said}");
    }
}

#[test]
fn a_turn_and_a_place_that_are_too_large() {
    let project = project();
    let said = done(&project, &["yard/crate_2", "--turn", "400"]);
    let turned = "yard.placed.toml: yard/crate_2 turned 40 degrees\n";
    assert!(said.starts_with(turned), "{said}");
    assert!(placed(&project).unwrap().contains("turn = 40\n"));
    let said = refused(&project, 1, &["yard/crate_2", "--at", "2000000,0,0"]);
    assert!(said.contains("from -1000000 to 1000000 metres"), "{said}");
}

#[test]
fn a_repeat_that_cannot_be_writes_nothing() {
    let project = project();
    let repeat = |key: &str, by: &str, count: &str| {
        refused(&project, 2, &[key, "--by", by, "--repeat", count])
    };
    let said = repeat("yard/crate_2/lid", "0,0,1", "2");
    let inside = "error: yard.kasset: lid is in crate.kasset: open it to move it there\n";
    assert_eq!(said, inside);
    let said = repeat("yard/crate_2", "0,0,1", "10001");
    let too_many = "the text of the places would have 10,001 pieces: 10,000 at most";
    assert_eq!(said, format!("error: yard.kasset: {too_many}\n"));
    // The first of them could be there.
    let said = repeat("yard/crate_2", "600000,0,0", "2");
    assert!(said.contains("1200004"), "{said}");
    let said = repeat("yard/crate_2", "0,0,1", "0");
    assert!(said.contains("a whole number, from 1"), "{said}");

    let gesture = ["yard/crate_2", "--by", "0,0,1", "--repeat", "2"];
    let with = "cannot be used with";
    for more in [
        &["--turn", "5"][..],
        &["--on", "yard/crate_1"],
        &["--alone"],
    ] {
        let said = refused(&project, 2, &[&gesture[..], more].concat());
        assert!(said.contains(with) && said.contains("--repeat"), "{said}");
    }
    // `--by` goes with none of these already.
    for more in [
        &["--at", "0,0,1"][..],
        &["--away"],
        &["--as-script"],
        &["--model", "crate.kasset"],
    ] {
        let said = refused(&project, 2, &[&gesture[..], more].concat());
        assert!(said.contains(with), "{said}");
    }
    let said = refused(&project, 2, &["yard/crate_2", "--repeat", "2"]);
    assert!(
        said.contains("were not provided") && said.contains("--by"),
        "{said}"
    );

    done(&project, &["yard/crate_2", "--away"]);
    let said = repeat("yard/crate_2", "0,0,1", "2");
    assert_eq!(said, "error: yard.kasset: crate_2 is taken away\n");
}

#[test]
fn a_repeat_whose_text_would_be_too_large_is_refused_before_the_run() {
    let project = project();
    let asks = YARD.replace("of ka\n", &format!("of ka\n{LINE}"));
    write(&project, "yard.kasset", &asks);
    // Room for one more piece, and not for five.
    let most = 1 << 20;
    let start = "version = 1\n# ";
    let long = "x".repeat(most - start.len() - 1 - 150);
    write(&project, "yard.placed.toml", &format!("{start}{long}\n"));
    let gesture = ["yard/crate_2", "--by", "0,0,1", "--repeat", "5"];
    let said = refused(&project, 2, &gesture);
    let before = "error: yard.kasset: the text of the places would have ";
    let bytes = said.strip_prefix(before);
    let bytes = bytes.and_then(|it| it.strip_suffix(" bytes: 1,048,576 at most\n"));
    let bytes: usize = bytes
        .and_then(|it| it.replace(',', "").parse().ok())
        .expect(&said);
    assert!(bytes > most, "{said}");
}

/// Six crates in a pile, by the script. The text that it does not ask for yet has the second one elsewhere,
/// turned, and the third one taken away.
#[test]
fn a_text_that_is_not_asked_for_yet_keeps_what_it_says() {
    let pile = YARD.replace(":move(2 * i, 0, 0)", ":move(4, 0.8 * (i - 1), 0)");
    assert_ne!(pile, YARD);
    let tables = "\
version = 1

[[placed]]
key = \"yard/crate_2\"
at = [7, 0, 1]
turn = 30

[[placed]]
key = \"yard/crate_3\"
gone = true
";
    let new = || {
        let project = project();
        write(&project, "yard.kasset", &pile);
        write(&project, "yard.placed.toml", tables);
        project
    };

    // Nothing stands on the lowest one once the text is put on.
    let project = new();
    let expected = "\
yard.placed.toml: yard/crate_1 moved 1000 mm
yard.kasset: placed = \"./yard.placed.toml\" is added to its ka.model
yard.placed.toml: 2 other places were in it already, and are put on too
";
    let said = done(&project, &["yard/crate_1", "--by", "0,0,1"]);
    assert_eq!(said, expected);
    let text = placed(&project).unwrap();
    assert!(text.ends_with(&tables["version = 1\n".len()..]), "{text}");
    assert_pivots(
        &project,
        &[
            ("yard/crate_1", Some([4.0, 0.0, 1.0])),
            ("yard/crate_2", Some([7.0, 0.0, 1.0])),
            ("yard/crate_3", None),
        ],
    );

    // What is said of a piece, and what is repeated of it, is as in the text.
    let project = new();
    let json = |more: &[&str]| -> Value {
        let gesture = ["yard/crate_2", "--by", "0,0,1", "--try", "--json"];
        let said = done(&project, &[&gesture[..], more].concat());
        serde_json::from_str(&said).unwrap()
    };
    let said = json(&[]);
    assert_eq!(said["at"], json!([7.0, 0.0, 2.0]));
    assert_eq!(said["turn"], json!(30.0));
    assert_eq!(said["given"], json!([4.0, 0.8, 0.0]));
    let said = json(&["--repeat", "1"]);
    assert_eq!(said["at"], json!([7.0, 0.0, 1.0]));
    assert_eq!(said["turn"], json!(30.0));
    let more = &said["repeated"][0];
    assert_eq!(more["at"], json!([7.0, 0.0, 2.0]));
    assert_eq!(more["turn"], json!(30.0));
}

/// What `ka validate` says that the pieces put by hand meet.
#[track_caller]
fn warned(project: &TempDir) -> Vec<String> {
    let output = run(project.path(), &["validate", "yard.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let kinds = ["goes_through", "touches_nothing", "in_the_way"];
    let met = findings.filter(|it| kinds.contains(&it["kind"].as_str().unwrap_or_default()));
    met.map(|it| it["message"].as_str().unwrap().to_owned())
        .collect()
}

const NONE: [&str; 0] = [];

#[test]
fn a_warning_about_a_placed_piece_says_the_command_that_accepts_it() {
    let project = project();
    done(&project, &["yard/crate_3", "--at", "6,0.3,0"]);
    done(&project, &["yard/crate_4", "--by", "0,-0.2,0"]);
    let warned = warned(&project);
    let expected = [
        (
            "crate_3 touches nothing: 300 mm over \"yard/slab\"",
            ". If it is right so: ka place yard.kasset yard/crate_3 --meant air",
        ),
        (
            "crate_4 goes through \"yard/slab\" by ",
            ". If it is right so: ka place yard.kasset yard/crate_4 --meant yard/slab",
        ),
    ];
    assert_eq!(warned.len(), expected.len(), "{warned:?}");
    for (said, (start, end)) in warned.iter().zip(expected) {
        assert!(said.starts_with(start) && said.ends_with(end), "{said}");
    }
    // What it says is enough.
    for said in &warned {
        let (_, command) = said.split_once("If it is right so: ka ").unwrap();
        let args: Vec<&str> = command.split(' ').collect();
        let output = run(project.path(), &args);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    }
    assert_eq!(self::warned(&project), NONE);
}

#[test]
fn what_is_meant_is_written_for_that_path_alone() {
    let project = project();
    // Sunk in the slab, and half in the crate beside it.
    let gesture = ["yard/crate_3", "--at", "7.5,-0.2,0", "--meant", "yard/slab"];
    let said = done(&project, &gesture);
    let expected = "\
yard.placed.toml: yard/crate_3 moved 1513 mm, may meet \"yard/slab\"
yard.kasset: placed = \"./yard.placed.toml\" is added to its ka.model
";
    assert_eq!(said, expected);
    let table = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nat = [7.5, -0.2, 0]\n\
                 was = [6, 0, 0]\nmeant = [\"yard/slab\"]\n";
    assert_eq!(placed(&project).as_deref(), Some(table));
    let warned = warned(&project);
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(
        warned[0].starts_with("crate_3 goes through \"yard/crate_4\" by "),
        "{warned:?}"
    );

    // One more, beside the other.
    let said = done(&project, &["yard/crate_3", "--meant", "yard/crate_4"]);
    let expected = "yard.placed.toml: yard/crate_3 may meet \"yard/crate_4\"\n";
    assert_eq!(said, expected);
    let both = table.replace("[\"yard/slab\"]", "[\"yard/slab\", \"yard/crate_4\"]");
    assert_eq!(placed(&project), Some(both.clone()));
    assert_eq!(self::warned(&project), NONE);
    // Twice is once.
    let said = done(&project, &["yard/crate_3", "--meant", "yard/slab"]);
    let expected = "yard.placed.toml: yard/crate_3 is so already, nothing to change\n";
    assert_eq!(said, expected);
    assert_eq!(placed(&project), Some(both));
}

#[test]
fn what_is_not_meant_any_more_is_warned_again() {
    let project = project();
    done(
        &project,
        &["yard/crate_3", "--at", "6,-0.2,0", "--meant", "yard/slab"],
    );
    assert_eq!(warned(&project), NONE);
    let said = done(&project, &["yard/crate_3", "--not-meant", "yard/slab"]);
    let expected = "yard.placed.toml: yard/crate_3 is warned again when it meets \"yard/slab\"\n";
    assert_eq!(said, expected);
    let table = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nat = [6, -0.2, 0]\n\
                 was = [6, 0, 0]\n";
    assert_eq!(placed(&project).as_deref(), Some(table));
    let warned = warned(&project);
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(
        warned[0].starts_with("crate_3 goes through \"yard/slab\" by "),
        "{warned:?}"
    );
    // What is not there is not taken back.
    let said = done(&project, &["yard/crate_3", "--not-meant", "yard/slab"]);
    let expected = "\
yard.placed.toml: yard/crate_3 is so already, nothing to change
yard.placed.toml: \"yard/slab\" is not in what yard/crate_3 is meant to meet
";
    assert_eq!(said, expected);
    // Nor is what is given to both.
    let both = [
        "yard/crate_3",
        "--meant",
        "yard/slab",
        "--not-meant",
        "yard/slab",
    ];
    let said = refused(&project, 2, &both);
    assert!(
        said.contains("is given to both --meant and --not-meant"),
        "{said}"
    );
}

#[test]
fn a_path_that_the_piece_does_not_meet_is_refused() {
    let project = project();
    done(&project, &["yard/crate_3", "--at", "6,-0.2,0"]);
    let said = refused(&project, 2, &["yard/crate_3", "--meant", "yard/crate_4"]);
    let what = "crate_3 neither goes through nor is in the way of \"yard/crate_4\": --meant takes \
                \"yard/slab\" for it. Nothing is written";
    assert!(said.contains(what), "{said}");
    let said = refused(&project, 2, &["yard/crate_3", "--meant", "air"]);
    let what =
        "ka validate does not say that crate_3 touches nothing: --meant takes \"yard/slab\" for it";
    assert!(said.contains(what), "{said}");
    // What holds what is met is not it.
    let said = refused(&project, 2, &["yard/crate_3", "--meant", "yard"]);
    assert!(
        said.contains("in the way of \"yard\": --meant takes \"yard/slab\""),
        "{said}"
    );
    // It is looked for where the piece goes, and nothing is written of the move either.
    let gesture = ["yard/crate_3", "--at", "6,0,0", "--meant", "yard/slab"];
    let said = refused(&project, 2, &gesture);
    let what = "crate_3 neither goes through nor is in the way of \"yard/slab\": --meant takes nothing \
                for it";
    assert!(said.contains(what), "{said}");
    // All of them, or none.
    let gesture = [
        "yard/crate_3",
        "--meant",
        "yard/slab",
        "--meant",
        "yard/crate_4",
    ];
    refused(&project, 2, &gesture);
}

#[test]
fn a_piece_without_a_table_gets_one_that_moves_nothing() {
    let project = project();
    let sunk = YARD.replace(":move(2 * i, 0, 0)", ":move(2 * i, -0.2, 0)");
    assert_ne!(sunk, YARD);
    write(&project, "yard.kasset", &sunk);
    let said = done(&project, &["yard/crate_2", "--meant", "yard/slab"]);
    let expected = "\
yard.placed.toml: yard/crate_2 may meet \"yard/slab\"
yard.kasset: placed = \"./yard.placed.toml\" is added to its ka.model
";
    assert_eq!(said, expected);
    let table =
        "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nturn = 0\nmeant = [\"yard/slab\"]\n";
    assert_eq!(placed(&project).as_deref(), Some(table));
    assert_pivots(&project, &[("yard/crate_2", Some([4.0, -0.2, 0.0]))]);
    assert_eq!(warned(&project), NONE);
}

/// The crate, whose height is a setting, with a variant.
fn with_heights(project: &TempDir) {
    let high = CRATE
        .replace(
            "\tmake = function()",
            "\tsettings = { ka.length('high', 0.7, { min = 0.5, max = 2 }), ka.switch('lid', true) },\n\tmake = function(s)",
        )
        .replace("ka.box(1, 0.7, 1):move(0, 0.35, 0)", "ka.box(1, s.high, 1):move(0, s.high / 2, 0)");
    write(project, "crate.kasset", &high);
    write(project, "kassets.toml", "");
    fs::create_dir_all(project.path().join("kassets/variants")).unwrap();
    let tall = "version = 1\nname = \"Tall\"\nmodel = \"crate.kasset\"\n\n[settings]\nhigh = 2\n";
    write(project, "kassets/variants/tall-2k4p.toml", tall);
}

/// How high the box of a crate is.
#[track_caller]
fn height(project: &TempDir, key: &str) -> f32 {
    let [min, max] = box_of(&made(project, "yard.kasset").model, key);
    max.y - min.y
}

#[test]
fn the_script_gives_its_settings_back() {
    let project = project();
    with_heights(&project);
    let said = done(&project, &["yard/crate_3", "--setting", "high=1.5"]);
    let line = "yard.kasset: placed = \"./yard.placed.toml\" is added to its ka.model\n";
    let made_with = "yard.placed.toml: yard/crate_3 made with";
    assert_eq!(said, format!("{made_with} high = 1.5\n{line}"));
    let table = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nsettings = { high = 1.5 }\n\
                 was = [6, 0, 0]\n";
    assert_eq!(placed(&project).as_deref(), Some(table));
    // It is no move, and the others stay as they are.
    assert_pivots(&project, &[("yard/crate_3", Some([6.0, 0.0, 0.0]))]);
    let heights = ["yard/crate_2", "yard/crate_3"].map(|key| height(&project, key));
    assert_eq!(heights, [0.7, 1.5]);

    // One more setting and a variant, with a place, in one gesture.
    let more = [
        "--at",
        "6,0,1",
        "--setting",
        "lid=false",
        "--variant",
        "tall-2k4p.toml",
    ];
    let said = done(&project, &[&["yard/crate_3"][..], &more].concat());
    let words =
        "yard.placed.toml: yard/crate_3 moved 1000 mm, made with lid = false, variant tall-2k4p\n";
    assert_eq!(said, words);
    assert_pivots(&project, &[("yard/crate_3", Some([6.0, 0.0, 1.0]))]);
    // What was kept goes over the variant.
    assert_eq!(height(&project, "yard/crate_3"), 1.5);
    let found = inspected(&project);
    let of_crate = &found["placed"][0];
    assert_eq!(of_crate["settings"], json!({ "high": 1.5, "lid": false }));
    assert_eq!(of_crate["variant"], json!("tall-2k4p"));
    let output = run(project.path(), &["inspect", "yard.kasset"]);
    let report = text(&output.stdout);
    assert!(
        report.contains("high = 1.5, lid = false, variant tall-2k4p"),
        "{report}"
    );
    assert!(report.contains("made with"), "{report}");

    // The script has them all back.
    let said = done(&project, &["yard/crate_3", "--as-script"]);
    let words = "yard/crate_3 is where yard.kasset puts it, made as the script says\n";
    assert!(
        said.starts_with(&format!("yard.placed.toml: {words}")),
        "{said}"
    );
    assert_eq!(placed(&project).as_deref(), Some("version = 1\n"));
    assert_eq!(height(&project, "yard/crate_3"), 0.7);
    assert_pivots(&project, &[("yard/crate_3", Some([6.0, 0.0, 0.0]))]);
}

/// The same, with its root at half its height, and its foot on the ground.
fn with_roots_at_half(project: &TempDir) {
    with_heights(project);
    let half = read(project, "crate.kasset").unwrap();
    let half = half
        .replace(
            "ka.box(1, s.high, 1):move(0, s.high / 2, 0)",
            "ka.box(1, s.high, 1)",
        )
        .replace("\t\t})\n\tend", "\t\t}):move(0, s.high / 2, 0)\n\tend");
    write(project, "crate.kasset", &half);
}

#[test]
fn a_piece_stays_where_it_is_as_its_settings_are_kept() {
    let project = project();
    with_roots_at_half(&project);
    let foot = |key: &str| box_of(&made(&project, "yard.kasset").model, key)[0].y;
    let is_on_the_ground = |key: &str| foot(key).abs() < 1e-4;
    done(&project, &["yard/crate_3", "--at", "6,0.35,1"]);
    assert!(is_on_the_ground("yard/crate_3"));

    let said = done(&project, &["yard/crate_3", "--setting", "high=2"]);
    assert_eq!(said, "yard.placed.toml: yard/crate_3 made with high = 2\n");
    assert_eq!(height(&project, "yard/crate_3"), 2.0);
    assert!(is_on_the_ground("yard/crate_3"));
    let text = placed(&project).unwrap();
    assert!(
        text.contains("at = [6, 1, 1]\n") && text.contains("was = [6, 0.35, 0]\n"),
        "{text}"
    );
    // So it does with a way that it goes, and not with a place that is asked.
    let more = ["yard/crate_3", "--by", "0,0,1", "--setting", "high=1.5"];
    let said = done(&project, &more);
    assert!(
        said.contains("moved 1000 mm, made with high = 1.5"),
        "{said}"
    );
    assert_pivots(&project, &[("yard/crate_3", Some([6.0, 0.75, 2.0]))]);
    let more = ["yard/crate_3", "--at", "6,1,2", "--setting", "high=1"];
    done(&project, &more);
    assert_pivots(&project, &[("yard/crate_3", Some([6.0, 1.0, 2.0]))]);

    // One that nobody moved goes with its script, and has no place to say.
    done(&project, &["yard/crate_2", "--setting", "high=2"]);
    assert!(is_on_the_ground("yard/crate_2"));
    let text = placed(&project).unwrap();
    assert!(
        text.contains("key = \"yard/crate_2\"\nsettings = { high = 2 }\nwas = [4, 0.35, 0]\n\n"),
        "{text}"
    );
}

#[test]
fn a_piece_that_its_settings_raise_is_not_moved_by_its_script() {
    for after in [&["--away"][..], &["--turn", "15"]] {
        let project = project();
        with_roots_at_half(&project);
        done(&project, &["yard/crate_3", "--setting", "high=2"]);
        assert!(moved_since(&project).is_empty(), "{after:?}");
        done(&project, &["yard/crate_3", "--setting", "high=1.5"]);
        assert!(moved_since(&project).is_empty(), "{after:?}");
        done(&project, &[&["yard/crate_3"][..], after].concat());
        assert!(moved_since(&project).is_empty(), "{after:?}");
        if after[0] == "--turn" {
            done(&project, &["yard/crate_3", "--setting", "high=1"]);
            assert!(moved_since(&project).is_empty(), "{after:?}");
        }
    }
}

/// What `ka validate` says of the pieces that the script moved since.
#[track_caller]
fn validated_moved_since(project: &TempDir) -> Vec<String> {
    let output = run(project.path(), &["validate", "yard.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let moved = findings.filter(|it| it["kind"] == json!("moved_since"));
    moved
        .map(|it| it["message"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_table_of_settings_alone_says_where_the_script_itself_puts_its_piece() {
    let project = project();
    with_roots_at_half(&project);
    done(&project, &["yard/crate_3", "--setting", "high=2"]);
    let text = placed(&project).unwrap();
    let table = "key = \"yard/crate_3\"\nsettings = { high = 2 }\nwas = [6, 0.35, 0]\n";
    assert!(text.contains(table), "{text}");
    // A value typed in the text raises it otherwise, and its script did not move it.
    let typed = text.replace("high = 2", "high = 1.5");
    write(&project, "yard.placed.toml", &typed);
    assert_eq!(height(&project, "yard/crate_3"), 1.5);
    assert!(validated_moved_since(&project).is_empty());
    // A text written before, with where the script put it made so, goes on without a word.
    let before = typed.replace("was = [6, 0.35, 0]", "was = [6, 0.75, 0]");
    write(&project, "yard.placed.toml", &before);
    assert!(validated_moved_since(&project).is_empty());
}

#[test]
fn a_piece_moved_as_its_last_setting_goes_is_not_said_moved_by_its_script() {
    for gesture in [["--at", "6,0,1"], ["--by", "0,0,1"], ["--turn", "15"]] {
        let project = project();
        with_roots_at_half(&project);
        done(&project, &["yard/crate_3", "--setting", "high=2"]);
        let back = [&["yard/crate_3"][..], &gesture, &["--setting", "high="]].concat();
        done(&project, &back);
        let text = placed(&project).unwrap();
        assert!(
            text.contains("was = [6, 0.35, 0]\n") && !text.contains("high"),
            "{gesture:?}: {text}"
        );
        assert!(validated_moved_since(&project).is_empty(), "{gesture:?}");
    }
}

#[test]
fn a_table_with_a_place_or_a_turn_that_loses_its_last_setting_is_not_said_moved_by_its_script() {
    for place in ["at = [6, 1, 1]\n", "turn = 15\n"] {
        let project = project();
        with_roots_at_half(&project);
        let script = YARD.replace(
            "version = 1, -- of ka\n",
            &format!("version = 1, -- of ka\n{LINE}"),
        );
        write(&project, "yard.kasset", &script);
        // As a version before wrote it: where the setting raised it.
        let table = format!("version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\n{place}");
        let before = format!("{table}settings = {{ high = 2 }}\nwas = [6, 1, 0]\n");
        write(&project, "yard.placed.toml", &before);
        assert!(validated_moved_since(&project).is_empty(), "{place}");
        done(&project, &["yard/crate_3", "--setting", "high="]);
        let after = format!("{table}was = [6, 0.35, 0]\n");
        assert_eq!(placed(&project), Some(after), "{place}");
        assert!(validated_moved_since(&project).is_empty(), "{place}");
    }
}

#[test]
fn a_piece_put_somewhere_with_another_setting_is_not_said_moved_by_its_script() {
    let project = project();
    with_roots_at_half(&project);
    done(&project, &["yard/crate_3", "--setting", "high=2"]);
    let at = ["--at", "6,0.75,3", "--setting", "high=1.5"];
    done(&project, &[&["yard/crate_3"][..], &at[..]].concat());
    assert!(moved_since(&project).is_empty());
}

#[test]
fn what_is_kept_on_a_piece_says_where_its_script_had_it() {
    let project = project();
    with_heights(&project);
    let gestures = [
        &["yard/crate_3", "--setting", "high=2"][..],
        &["yard/crate_4", "--variant", "tall-2k4p"],
    ];
    gestures.iter().for_each(|it| drop(done(&project, it)));
    assert!(moved_since(&project).is_empty());

    // Each key is now that of what was the one after it.
    let script = read(&project, "yard.kasset").unwrap();
    write(
        &project,
        "yard.kasset",
        &script.replace("2 * i", "2 * i + 2"),
    );
    let said = ["crate_3", "crate_4"].map(|name| {
        format!("yard.kasset moved {name} since it was changed by hand: it may be another piece")
    });
    assert_eq!(moved_since(&project), said);
    // The same gesture again says that it is right so, and the script has the other one back.
    done(&project, gestures[0]);
    done(&project, &["yard/crate_4", "--as-script"]);
    assert!(moved_since(&project).is_empty());

    // A text of before says nothing of where it was.
    let text = placed(&project).unwrap();
    let without = text.replace("was = [8, 0, 0]\n", "");
    assert_ne!(without, text);
    write(&project, "yard.placed.toml", &without);
    write(&project, "yard.kasset", &script);
    assert!(moved_since(&project).is_empty());
}

#[test]
fn a_piece_that_comes_back_home_with_other_settings_has_no_place() {
    let project = project();
    with_roots_at_half(&project);
    done(&project, &["yard/crate_3", "--by", "0,0,1"]);
    let more = [
        "yard/crate_3",
        "--by",
        "0,0,-1",
        "--setting",
        "high=2",
        "--json",
    ];
    let said: Value = serde_json::from_str(&done(&project, &more)).unwrap();
    assert_eq!(said["at"], json!([6.0, 1.0, 0.0]));
    assert_eq!(said["given"], said["at"]);
    let table = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nwas = [6, 0.35, 0]\n\
                 settings = { high = 2 }\n";
    assert_eq!(placed(&project).as_deref(), Some(table));
}

#[test]
fn a_variant_is_kept_by_its_name_too() {
    let project = project();
    with_heights(&project);
    let said = done(&project, &["yard/crate_3", "--variant", "Tall"]);
    assert!(said.contains("made with variant tall-2k4p\n"), "{said}");
    let text = placed(&project).unwrap();
    assert!(text.contains("variant = \"tall-2k4p\"\n"), "{text}");
    assert_eq!(height(&project, "yard/crate_3"), 2.0);
}

#[test]
fn what_was_kept_of_a_piece_is_said_as_it_goes_away() {
    let project = project();
    with_heights(&project);
    done(&project, &["yard/crate_3", "--setting", "high=2"]);
    let said = done(&project, &["yard/crate_3", "--away"]);
    let words = "yard/crate_3 taken away, with what was kept of its settings\n";
    assert!(
        said.starts_with(&format!("yard.placed.toml: {words}")),
        "{said}"
    );
    // Nothing was kept of this one.
    let said = done(&project, &["yard/crate_2", "--away"]);
    assert!(
        said.starts_with("yard.placed.toml: yard/crate_2 taken away\n"),
        "{said}"
    );
}

#[test]
fn a_setting_that_the_piece_does_not_take_is_not_written() {
    let project = project();
    with_heights(&project);
    for (more, what) in [
        (
            ["--setting", "wide=2"],
            "crate_3: there is no setting \"wide\"",
        ),
        (
            ["--setting", "high=9"],
            "crate_3: the setting \"high\" is 9: ",
        ),
        (
            ["--setting", "lid=maybe"],
            "crate_3: the setting \"lid\" is \"maybe\": ",
        ),
        (
            ["--variant", "gone-1a2b"],
            "yard/crate_3: crate.kasset has no variant \"gone-1a2b\"",
        ),
    ] {
        let said = refused(&project, 2, &[&["yard/crate_3"][..], &more].concat());
        assert!(said.contains(what), "{said}");
    }
    let said = refused(&project, 2, &["yard/slab", "--setting", "high=1"]);
    assert!(
        said.contains("slab is drawn by yard.kasset, not placed"),
        "{said}"
    );
    done(&project, &["yard/crate_3", "--away"]);
    let said = refused(&project, 2, &["yard/crate_3", "--setting", "high=1"]);
    assert!(said.contains("crate_3 is taken away"), "{said}");
}

/// What `ka validate` says of the settings that the pieces are kept with.
#[track_caller]
fn unmet(project: &TempDir) -> Vec<String> {
    let output = run(project.path(), &["validate", "yard.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let unmet = findings.filter(|it| it["kind"] == json!("setting_unmet"));
    unmet
        .map(|it| it["message"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_setting_without_a_value_leaves_the_table() {
    let project = project();
    with_heights(&project);
    done(&project, &["yard/crate_3", "--setting", "high=1.5"]);
    // The script calls it another way since.
    let renamed = read(&project, "crate.kasset")
        .unwrap()
        .replace("'high'", "'height'")
        .replace("s.high", "s.height");
    write(&project, "crate.kasset", &renamed);
    let said = unmet(&project);
    assert_eq!(said.len(), 1, "{said:?}");
    let command = ". ka place yard.kasset yard/crate_3 --setting high= takes it out";
    assert!(
        said[0].starts_with("crate_3: there is no setting \"high\"") && said[0].ends_with(command),
        "{said:?}"
    );

    // Another value of another setting leaves it there.
    done(&project, &["yard/crate_3", "--setting", "height=2"]);
    assert!(placed(&project).unwrap().contains("high = 1.5"));
    let said = done(&project, &["yard/crate_3", "--setting", "high="]);
    assert_eq!(
        said,
        "yard.placed.toml: yard/crate_3 high is as the script says\n"
    );
    let table = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nsettings = { height = 2 }\n\
                 was = [6, 0, 0]\n";
    assert_eq!(placed(&project).as_deref(), Some(table));
    assert!(unmet(&project).is_empty());
    assert_eq!(height(&project, "yard/crate_3"), 2.0);

    // One that its model has goes too, and a table that has nothing left goes, as with --as-script.
    let said = done(
        &project,
        &["yard/crate_3", "--setting", "height=", "--json"],
    );
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(
        (&said["gesture"], &said["action"]),
        (&json!("given_back"), &json!("written"))
    );
    assert_eq!(placed(&project).as_deref(), Some("version = 1\n"));
    assert_eq!(height(&project, "yard/crate_3"), 0.7);
    let said = done(&project, &["yard/crate_3", "--setting", "height="]);
    assert_eq!(
        said,
        "yard.placed.toml: yard/crate_3 is so already, nothing to change\n"
    );
}

/// A name that no setting can have is refused as the text is read: no command is given for it, which a shell
/// would have to take.
#[test]
fn a_setting_that_no_script_can_have_is_said_as_the_text_is_read() {
    let project = project();
    with_heights(&project);
    let script = YARD.replace(
        "version = 1, -- of ka\n",
        &format!("version = 1, -- of ka\n{LINE}"),
    );
    write(&project, "yard.kasset", &script);
    let text = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\n\
                settings = { \"a b\" = 1, \"it's\" = 2, \"-x\" = 3, \"x=y\" = 4 }\n";
    write(&project, "yard.placed.toml", text);
    assert!(unmet(&project).is_empty());
    let found = document(&run(project.path(), &["validate", "yard.kasset", "--json"]));
    let found = found["models"][0]["findings"].as_array().unwrap().clone();
    let not_read: Vec<&str> = found
        .iter()
        .filter(|it| it["kind"] == json!("not_read"))
        .map(|it| it["message"].as_str().unwrap())
        .collect();
    let end = ": no setting has such a name, so it is kept and changes nothing";
    let expected =
        ["\"a b\"", "\"it's\"", "\"-x\"", "\"x=y\""].map(|name| format!("setting {name}{end}"));
    assert_eq!(not_read, expected, "{found:?}");
}

#[test]
fn a_setting_near_another_one_is_asked_about_then_given_its_command() {
    let project = project();
    with_heights(&project);
    let script = YARD.replace(
        "version = 1, -- of ka\n",
        &format!("version = 1, -- of ka\n{LINE}"),
    );
    write(&project, "yard.kasset", &script);
    let text = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nsettings = { hig = 1 }\n";
    write(&project, "yard.placed.toml", text);
    let said = unmet(&project);
    let end = "\"high\"? ka place yard.kasset yard/crate_3 --setting hig= takes it out";
    assert!(said.len() == 1 && said[0].ends_with(end), "{said:?}");
}

#[test]
fn a_setting_given_a_value_and_none_is_refused() {
    let project = project();
    with_heights(&project);
    let both = ["yard/crate_3", "--setting", "high=2", "--setting", "high="];
    let said = refused(&project, 2, &both);
    assert!(
        said.contains("high is given a value and none: one of them"),
        "{said}"
    );
}

#[test]
fn a_table_that_says_more_stays_once_its_settings_go() {
    let project = project();
    with_heights(&project);
    let meant = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nsettings = { high = 1.5 }\n\
                 meant = [\"yard/slab\"]\n";
    write(&project, "yard.placed.toml", meant);
    write(
        &project,
        "yard.kasset",
        &YARD.replace(
            "version = 1, -- of ka\n",
            &format!("version = 1, -- of ka\n{LINE}"),
        ),
    );
    done(&project, &["yard/crate_3", "--setting", "high="]);
    // It is read still, and moves nothing.
    let table = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nmeant = [\"yard/slab\"]\n\
                 turn = 0\n";
    assert_eq!(placed(&project).as_deref(), Some(table));
    // With a place, the place stays.
    let more = ["yard/crate_2", "--at", "4,0,1", "--setting", "high=1.5"];
    done(&project, &more);
    done(&project, &["yard/crate_2", "--setting", "high="]);
    let text = placed(&project).unwrap();
    let is_there = text.contains("at = [4, 0, 1]\n") && text.contains("was = [4, 0, 0]\n");
    assert!(is_there && !text.contains("high"), "{text}");
}

#[test]
fn a_piece_that_a_hand_put_down_keeps_its_settings_in_its_table() {
    let project = project();
    with_heights(&project);
    let more = ["--model", "crate.kasset", "--at", "0,0,1", "--json"];
    let said: Value = serde_json::from_str(&done(&project, &more)).unwrap();
    let key = said["part"].as_str().unwrap();
    let kept = ["--setting", "high=1", "--variant", "tall-2k4p", "--json"];
    let said: Value = serde_json::from_str(&done(&project, &[&[key][..], &kept].concat())).unwrap();
    assert_eq!(
        (&said["gesture"], &said["action"]),
        (&json!("kept"), &json!("written"))
    );
    assert_eq!(said["settings"], json!({ "high": 1 }));
    assert_eq!(said["variant"], json!("tall-2k4p"));
    assert_eq!(height(&project, key), 1.0);
    // Without its variant, nothing is said of one.
    done(&project, &[key, "--variant", "none"]);
    let text = placed(&project).unwrap();
    assert!(
        !text.contains("variant") && text.contains("{ high = 1 }"),
        "{text}"
    );
}

#[test]
fn a_try_writes_nothing() {
    let project = project();
    done(&project, &["yard/crate_3", "--at", "6,-0.2,0"]);
    let before = placed(&project);
    let gesture = ["yard/crate_3", "--meant", "yard/slab", "--try"];
    let said = done(&project, &gesture);
    let expected = "yard.placed.toml: yard/crate_3 may meet \"yard/slab\"\nnothing is written\n";
    assert_eq!(said, expected);
    assert_eq!(placed(&project), before);
    let said = done(&project, &[&gesture[..], &["--json"][..]].concat());
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(said["action"], json!("tried"));
    assert_eq!(said["gesture"], json!("meant"));
    assert_eq!(said["part"], json!("yard/crate_3"));
    assert_eq!(said["at"], json!([6.0, -0.2, 0.0]));
    assert_eq!(said["meant"], json!(["yard/slab"]));
    assert_eq!(placed(&project), before);
}

/// Two crates, a metre from each other, and a plank that lies on both.
const BRIDGE: &str = "\
local crate = require('./crate.kasset')
local plank = require('./plank.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		ka.part('slab', { ka.box(10, 0.1, 8):move(0, -0.05, 0) }),
		crate:make():move(-1, 0, 0):named('left'),
		crate:make():move(1, 0, 0):named('right'),
		plank:make():move(0, 0.8, 0):named('plank'),
	})
end })
";

const PLANK: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('plank', { ka.box(3, 0.1, 0.4):move(0, 0.05, 0) })
end })
";

#[test]
fn several_pieces_go_together() {
    let project = project();
    let more = pile(&project);
    // The third one stands on the second one, and is named too: it moves once.
    let gesture = [
        "yard/crate_3",
        "yard/crate_2",
        "yard/crate_3",
        "--by",
        "0,0,1",
    ];
    let said = format!(
        "\
yard.placed.toml: yard/crate_2 moved 1000 mm
yard.placed.toml: yard/crate_3 moved 1000 mm
yard.placed.toml: yard/crate_4 goes with them, to 4.2, 1.6, 1
yard.placed.toml: {more} goes with them, to 4.2, 2.4, 1
"
    );
    assert_eq!(done(&project, &gesture), said);
    assert_pivots(
        &project,
        &[
            ("yard/crate_2", Some([4.0, 0.0, 1.0])),
            ("yard/crate_3", Some([4.0, 0.8, 1.0])),
            ("yard/crate_4", Some([4.2, 1.6, 1.0])),
            (more.as_str(), Some([4.2, 2.4, 1.0])),
        ],
    );

    // The last one named goes there, and the other keeps its distance to it, whatever stands between.
    let gesture = ["yard/crate_1", "yard/crate_6", "--at", "12,0,-1", "--json"];
    let said: Value = serde_json::from_str(&done(&project, &gesture)).unwrap();
    let parts = said["parts"].as_array().unwrap().iter();
    let parts: Vec<Value> = parts.map(|it| json!([it["part"], it["at"]])).collect();
    let expected = [
        json!(["yard/crate_1", [2.0, 0.0, -1.0]]),
        json!(["yard/crate_6", [12.0, 0.0, -1.0]]),
    ];
    assert_eq!(parts, expected, "{said:#}");
    assert_eq!(said["gesture"], json!("moved"));
    assert_eq!(said["action"], json!("written"));
    assert_eq!(said["parts"][0]["carried_by"], json!([]));
    assert!(said.get("part").is_none(), "{said:#}");

    // With --alone, what stands on them stays.
    let gesture = ["yard/crate_2", "yard/crate_5", "--by", "0,0,1", "--alone"];
    let said = done(&project, &gesture);
    let hangs = "stood on them, and now hangs over nothing";
    let expected = format!(
        "\
yard.placed.toml: yard/crate_2 moved 1000 mm
yard.placed.toml: yard/crate_5 moved 1000 mm
yard.placed.toml: yard/crate_3 {hangs}
yard.placed.toml: yard/crate_4 {hangs}
yard.placed.toml: {more} {hangs}
"
    );
    assert_eq!(said, expected);
    assert_pivots(&project, &[("yard/crate_3", Some([4.0, 0.8, 1.0]))]);

    // What only one piece is given is refused for several.
    for (asked, what) in [
        (&["--meant", "yard/slab"][..], "--meant"),
        (&["--by", "0,0,1", "--repeat", "2"], "--repeat"),
        (&["--setting", "high=1"], "--setting"),
    ] {
        let said = refused(
            &project,
            2,
            &[&["yard/crate_1", "yard/crate_6"][..], asked].concat(),
        );
        let expected =
            format!("error: {what} is for one piece, and 2 are named: name one at a time\n");
        assert_eq!(said, expected);
    }
}

#[test]
fn several_pieces_turn_around_their_middle() {
    let project = project();
    let gesture = ["yard/crate_2", "yard/crate_4", "--turn", "90"];
    let said = "\
yard.placed.toml: yard/crate_2 moved 2828 mm, turned 90 degrees
yard.placed.toml: yard/crate_4 moved 2828 mm, turned 90 degrees
yard.kasset: placed = \"./yard.placed.toml\" is added to its ka.model
";
    assert_eq!(done(&project, &gesture), said);
    assert_pivots(
        &project,
        &[
            ("yard/crate_2", Some([6.0, 0.0, 2.0])),
            ("yard/crate_4", Some([6.0, 0.0, -2.0])),
            ("yard/crate_3", Some([6.0, 0.0, 0.0])),
        ],
    );
    // As for one, it is the turn of the one that leads: the same command again changes nothing.
    let said = done(&project, &gesture);
    let expected =
        "yard.placed.toml: yard/crate_2, yard/crate_4 are so already, nothing to change\n";
    assert_eq!(said, expected);
}

#[test]
fn one_that_cannot_be_moved_stops_them_all() {
    let project = project();
    done(&project, &["yard/crate_5", "--away"]);
    let gesture = [
        "yard/crate_2",
        "yard/slab",
        "yard/crate_5",
        "yard/crate_1/lid",
        "--by",
        "0,0,1",
    ];
    let said = refused(&project, 2, &gesture);
    let expected = "\
error: yard.kasset: slab is drawn by yard.kasset, not placed
error: yard.kasset: crate_5 is taken away: alone, a gesture brings it back, or --as-script
error: yard.kasset: lid is in crate.kasset: open it to move it there
";
    assert_eq!(said, expected);
    let said = refused(&project, 2, &["yard/crate_2", "yard/crate_9", "--away"]);
    assert!(
        said.starts_with("error: yard.kasset: there is no piece \"yard/crate_9\""),
        "{said}"
    );

    // A part of one that is named goes with it.
    let gesture = [
        "yard/crate_1/lid",
        "yard/crate_1",
        "yard/crate_2",
        "--by",
        "0,0,1",
    ];
    let said = done(&project, &gesture);
    assert!(
        said.starts_with("yard.placed.toml: yard/crate_1 moved 1000 mm\n"),
        "{said}"
    );
}

#[test]
fn a_plank_on_two_crates_goes_with_both() {
    let project = project();
    write(&project, "yard.kasset", BRIDGE);
    write(&project, "plank.kasset", PLANK);
    // With one of them, it stays.
    let said = done(&project, &["yard/left", "--by", "0,0,1", "--try"]);
    assert!(!said.contains("plank"), "{said}");

    let gesture = ["yard/left", "yard/right", "--by", "0,0,1"];
    let said = done(&project, &[&gesture[..], &["--try", "--json"]].concat());
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(said["action"], json!("tried"));
    let plank = &said["parts"][2];
    assert_eq!(plank["part"], json!("yard/plank"), "{said:#}");
    assert_eq!(plank["at"], json!([0.0, 0.8, 1.0]));
    assert_eq!(plank["carried_by"], json!(["yard/left", "yard/right"]));
    let said = done(&project, &gesture);
    assert!(
        said.contains("yard.placed.toml: yard/plank goes with them, to 0, 0.8, 1\n"),
        "{said}"
    );
    assert_pivots(
        &project,
        &[
            ("yard/left", Some([-1.0, 0.0, 1.0])),
            ("yard/right", Some([1.0, 0.0, 1.0])),
            ("yard/plank", Some([0.0, 0.8, 1.0])),
        ],
    );

    // Taken away, both leave it over nothing.
    let said = done(&project, &["yard/left", "yard/right", "--away", "--try"]);
    let expected = "\
yard.placed.toml: yard/left taken away
yard.placed.toml: yard/right taken away
yard.placed.toml: yard/plank stood on them, and now hangs over nothing
nothing is written
";
    assert_eq!(said, expected);
}

#[test]
fn nothing_to_place_names_every_way() {
    let said = refused(&project(), 2, &["yard/crate_3"]);
    let ways = [
        "--at",
        "--by",
        "--turn",
        "--setting",
        "--variant",
        "--meant",
        "--not-meant",
        "--away",
        "--as-script",
        "--model",
    ];
    for way in ways {
        let mut words = said.split([' ', ',', '\n']);
        assert!(words.any(|word| word == way), "{way}: {said}");
    }
}

#[test]
fn a_piece_that_comes_back_home_keeps_what_else_its_table_says() {
    let project = project();
    let asks = YARD.replace("of ka\n", &format!("of ka\n{LINE}"));
    write(&project, "yard.kasset", &asks);
    let before = "\
version = 1

# Sunk on purpose, ask before moving.
[[placed]]
key = \"yard/crate_2\"
turn = 0
meant = [\"yard/slab\"]
onto = \"yard/fence\"
";
    write(&project, "yard.placed.toml", before);
    // One that says nothing else loses its table.
    for piece in ["yard/crate_2", "yard/crate_3"] {
        done(&project, &[piece, "--by", "0,0,1"]);
        assert_ne!(placed(&project).as_deref(), Some(before));
        let said = done(&project, &[piece, "--by", "0,0,-1"]);
        let moved = format!("yard.placed.toml: {piece} moved 1000 mm\n");
        assert_eq!(said, moved);
        assert_eq!(placed(&project).as_deref(), Some(before));
    }
    // One that is there already has nothing to write.
    let said = done(&project, &["yard/crate_4", "--turn", "0"]);
    let unchanged = "yard.placed.toml: yard/crate_4 is so already, nothing to change\n";
    assert_eq!(said, unchanged);
}

#[test]
fn a_piece_that_is_meant_where_its_script_puts_it_is_asked_for() {
    let project = project();
    let sunk = YARD.replace(":move(2 * i, 0, 0)", ":move(2 * i, -0.2, 0)");
    write(&project, "yard.kasset", &sunk);
    let gesture = ["yard/crate_2", "--at", "4,-0.2,0", "--meant", "yard/slab"];
    done(&project, &gesture);
    let table =
        "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nturn = 0\nmeant = [\"yard/slab\"]\n";
    assert_eq!(placed(&project).as_deref(), Some(table));
    let script = read(&project, "yard.kasset").unwrap();
    assert!(script.contains(LINE), "{script}");
}

/// What is said of the pieces that the script moved since.
#[track_caller]
fn moved_since(project: &TempDir) -> Vec<String> {
    let found = inspected(project);
    let findings = found["findings"].as_array().unwrap().iter();
    let moved = findings.filter(|it| it["kind"] == json!("moved_since"));
    moved
        .map(|it| it["message"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_piece_taken_away_or_turned_says_where_its_script_had_it() {
    let project = project();
    let gestures = [
        &["yard/crate_3", "--away"][..],
        &["yard/crate_4", "--turn", "15"],
    ];
    let does = || gestures.iter().for_each(|it| drop(done(&project, it)));
    does();
    let expected = "\
version = 1

[[placed]]
key = \"yard/crate_3\"
gone = true
was = [6, 0, 0]

[[placed]]
key = \"yard/crate_4\"
turn = 15
was = [8, 0, 0]
";
    assert_eq!(placed(&project).as_deref(), Some(expected));
    assert!(moved_since(&project).is_empty());

    // Each key is now that of what was the one after it.
    let script = read(&project, "yard.kasset").unwrap();
    let sooner = script.replace("2 * i", "2 * i + 2");
    write(&project, "yard.kasset", &sooner);
    let another = "it may be another piece";
    let said = [
        format!("yard.kasset moved crate_3 since it was taken away: {another}"),
        format!("yard.kasset moved crate_4 since it was turned by hand: {another}"),
    ];
    assert_eq!(moved_since(&project), said);
    // The same gestures again say that it is right so.
    does();
    let expected = expected.replace("[8,", "[10,").replace("[6,", "[8,");
    assert_eq!(placed(&project), Some(expected));
    assert!(moved_since(&project).is_empty());
}

#[test]
fn a_turn_that_is_turned_back_brings_several_back() {
    let project = project();
    done(&project, &["yard/crate_3", "--at", "6,0,2"]);
    let before = placed(&project).unwrap();
    // The box around them has another middle once they are turned.
    let turn = |degrees: &str| {
        let pieces = ["yard/crate_1", "yard/crate_2", "yard/crate_3"];
        done(&project, &[&pieces[..], &["--turn", degrees]].concat());
    };
    for degrees in ["15", "45"] {
        turn(degrees);
        assert_ne!(placed(&project).as_ref(), Some(&before));
        turn("0");
        assert_pivots(
            &project,
            &[
                ("yard/crate_1", Some([2.0, 0.0, 0.0])),
                ("yard/crate_2", Some([4.0, 0.0, 0.0])),
                ("yard/crate_3", Some([6.0, 0.0, 2.0])),
            ],
        );
        // Those that are where their script puts them have no table any more.
        assert_eq!(placed(&project), Some(format!("{before}turn = 0\n")));
    }
}

#[test]
fn what_hangs_over_nothing_is_said_of_a_piece_given_back() {
    let bridge = project();
    write(&bridge, "yard.kasset", BRIDGE);
    write(&bridge, "plank.kasset", PLANK);
    let both = ["yard/left", "yard/right"];
    done(&bridge, &[&both[..], &["--by", "0,0,1"]].concat());
    let gesture = [&both[..], &["--as-script"]].concat();
    let expected = "\
yard.placed.toml: yard/left is where yard.kasset puts it
yard.placed.toml: yard/right is where yard.kasset puts it
yard.placed.toml: yard/plank stood on them, and now hangs over nothing
";
    assert_eq!(done(&bridge, &gesture), expected);
    let said = done(&bridge, &gesture);
    assert!(said.contains("are so already"), "{said}");

    // Under a pile, one alone.
    let project = project();
    let more = pile(&project);
    done(&project, &["yard/crate_2", "--turn", "5", "--alone"]);
    // Turned back where it is, it leaves nothing.
    let said = done(&project, &["yard/crate_2", "--as-script", "--json"]);
    let said: Value = serde_json::from_str(&said).unwrap();
    assert!(said.get("over_nothing").is_none(), "{said:#}");
    done(&project, &["yard/crate_2", "--by", "0,0,1"]);
    let said = done(&project, &["yard/crate_2", "--as-script", "--json"]);
    let said: Value = serde_json::from_str(&said).unwrap();
    let pile = json!(["yard/crate_3", "yard/crate_4", more]);
    assert_eq!(said["over_nothing"], pile);
}

#[test]
fn what_still_rests_on_a_piece_that_went_is_not_said() {
    let project = project();
    done(&project, &["yard/crate_2", "--by", "0.4,0,0"]);
    done(&project, &["yard/crate_3", "--at", "4.4,0.8,0"]);
    let said = done(&project, &["yard/crate_2", "--as-script"]);
    let home = "yard.placed.toml: yard/crate_2 is where yard.kasset puts it\n";
    assert_eq!(said, home);
    assert_eq!(warned(&project), NONE);

    // Nor when it goes alone, until it is out from under it: the check says it then too.
    let said = done(&project, &["yard/crate_2", "--by", "0,0,0.4", "--alone"]);
    assert_eq!(said, "yard.placed.toml: yard/crate_2 moved 400 mm\n");
    let gesture = ["yard/crate_2", "--by", "0,0,1.6", "--alone", "--json"];
    let said: Value = serde_json::from_str(&done(&project, &gesture)).unwrap();
    assert_eq!(said["over_nothing"], json!(["yard/crate_3"]));
    let warned = warned(&project);
    let what = "crate_3 touches nothing: 800 mm over \"yard/slab\"";
    assert!(
        warned.len() == 1 && warned[0].starts_with(what),
        "{warned:?}"
    );
}

#[test]
fn what_still_rests_on_several_that_went_is_not_said() {
    let project = project();
    write(&project, "yard.kasset", BRIDGE);
    write(&project, "plank.kasset", PLANK);
    let gesture = |more: &[&str]| {
        let asked = [&["yard/left", "yard/right"][..], more].concat();
        done(&project, &asked)
    };
    let hangs = "yard.placed.toml: yard/plank stood on them, and now hangs over nothing\n";
    for more in [&["--by", "0,0,0.1", "--alone"][..], &["--as-script"]] {
        let said = gesture(more);
        assert!(!said.contains("stood on them"), "{more:?}: {said}");
    }
    let said = gesture(&["--by", "0,0,1", "--alone"]);
    assert!(said.contains(hangs), "{said}");
}

#[test]
fn a_part_of_a_piece_that_is_named_is_looked_for() {
    let project = project();
    let lost = "error: yard.kasset: there is no piece \"yard/crate_1/lidd\"";
    let pieces = ["yard/crate_1", "yard/crate_1/lidd"];
    let said = refused(&project, 2, &[&pieces[..], &["--away"]].concat());
    assert!(said.starts_with(lost), "{said}");
    // With the others.
    let gesture = [&pieces[..], &["yard/slab", "--by", "0,0,1"]].concat();
    let said = refused(&project, 2, &gesture);
    let lines: Vec<&str> = said.lines().collect();
    let slab = "error: yard.kasset: slab is drawn by yard.kasset, not placed";
    assert!(
        lines.len() == 2 && lines[0] == slab && lines[1].starts_with(lost),
        "{said}"
    );

    // The one whose part is named last leads.
    let pieces = ["yard/crate_1", "yard/crate_2", "yard/crate_1/lid"];
    done(&project, &[&pieces[..], &["--at", "2,0,1"]].concat());
    assert_pivots(
        &project,
        &[
            ("yard/crate_1", Some([2.0, 0.0, 1.0])),
            ("yard/crate_2", Some([4.0, 0.0, 1.0])),
        ],
    );
}

#[test]
fn the_place_of_a_piece_that_is_far_is_read_to_the_millimetre() {
    let project = project();
    let far = YARD.replace("2 * i", "20000.124 + 2 * i");
    write(&project, "yard.kasset", &far);
    let said = done(&project, &["yard/crate_2", "--by", "0,0,1", "--json"]);
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(said["given"], json!([20004.124, 0.0, 0.0]));
    assert_eq!(said["at"], json!([20004.124, 0.0, 1.0]));
    assert!(moved_since(&project).is_empty());
}

#[test]
fn a_file_of_places_that_no_script_asks_for_is_said_once() {
    let project = project();
    write(
        &project,
        "yard.placed.toml",
        "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [4, 0, 1]\n",
    );
    let not_placed = || {
        let output = run(project.path(), &["validate", "yard.kasset", "--json"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let found = document(&output);
        let findings = found["models"][0]["findings"].as_array().unwrap().iter();
        let found = findings.filter(|it| it["kind"] == json!("not_placed"));
        let found = found.map(|it| it["message"].as_str().unwrap().to_owned());
        found.collect::<Vec<_>>()
    };
    let what = "yard.placed.toml is beside it, and yard.kasset does not ask for it: write placed = \
                \"./yard.placed.toml\" in its ka.model";
    assert_eq!(not_placed(), [what]);
    // Another script has them.
    let other = YARD.replace("of ka\n", &format!("of ka\n{LINE}"));
    write(&project, "yard_as_placed.kasset", &other);
    assert_eq!(not_placed(), NONE);
    // And so does this one.
    fs::remove_file(project.path().join("yard_as_placed.kasset")).unwrap();
    write(&project, "yard.kasset", &other);
    assert_eq!(not_placed(), NONE);
}
