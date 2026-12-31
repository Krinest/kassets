//! `--set yard/lamp_2:high=4` and `--set-variant yard/lamp_2=worn-2k4p`: a setting and the variant of one
//! occurrence of an assembly, through the real binary.

#[allow(dead_code)]
mod common;
#[allow(dead_code)]
#[path = "../../kassets-render/tests/images/compare.rs"]
mod compare;

use std::fs;
use std::path::Path;
use std::process::Output;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, demo, document, run, text};
use compare::Difference;
use kassets_core::changes::{Changes, Choices, Given, PieceTried, TriedVariant};
use kassets_core::trials::Trials;
use kassets_core::{Folder, state};
use kassets_render::Picture;

const LAMP: &str = "\
local red = ka.material('red', { tint = '#cc0000', roughness = 1 })
return ka.model({
	version = 1,
	settings = { ka.length('high', 3, { min = 2, max = 6 }), ka.switch('arm', true) },
	make = function(s)
		if s.high > 5 then error('too high to stand') end
		local things = { ka.box(0.4, s.high, 0.4):move(0, s.high / 2, 0):paint(red) }
		if s.arm then
			table.insert(things, ka.part('arm', { ka.box(1, 0.2, 0.2):paint(red) }):move(0, s.high, 0))
		end
		return ka.part('lamp', things)
	end,
})
";

/// Three lamps on a ground. `lamp_2` is made by `second`.
fn yard(second: &str) -> String {
    format!(
        "\
local lamp = require('./lamp.kasset')
return ka.model({{
	version = 1,
	settings = {{ ka.length('high', 3, {{ min = 2, max = 6 }}), ka.length('slide', 0, {{ min = 0, max = 4 }}) }},
	motions = {{ ka.motion('slide', 'slide', 0, 4, {{ seconds = 2 }}) }},
	make = function(s)
		local one = lamp:make({{ high = s.high }})
		return ka.part('yard', {{
			ka.part('ground', {{ ka.box(8, 0.1, 2) }}),
			one:move(-2, 0, 0):named('lamp_1'),
			{second}:move(s.slide / 4, 0, 0):named('lamp_2'),
			one:move(2, 0, 0):named('lamp_3'),
		}})
	end,
}})
"
    )
}

/// `yard.kasset`, and `written.kasset`, whose script makes `lamp_2` with 4.
fn project() -> TempDir {
    let project = TempDir::new().unwrap();
    let put = |name: &str, text: &str| fs::write(project.path().join(name), text).unwrap();
    put("lamp.kasset", LAMP);
    put("yard.kasset", &yard("one"));
    put("written.kasset", &yard("lamp:make({ high = 4 })"));
    project
}

const HIGHER: [&str; 2] = ["--set", "yard/lamp_2:high=4"];

#[track_caller]
fn ended(output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{}", text(&output.stderr));
}

/// What a command that is wrong says.
#[track_caller]
fn refused(from: &Path, args: &[&str]) -> String {
    let output = run(from, args);
    ended(&output, 2);
    text(&output.stderr)
}

#[test]
fn inspect_says_what_is_tried_on_an_occurrence_and_the_line_to_write() {
    let project = project();
    let from = project.path();
    let inspected = |script: &str, more: &[&str]| {
        let output = run(from, &[&["inspect", script, "--json"][..], more].concat());
        ended(&output, 0);
        document(&output)
    };
    let found = inspected("yard.kasset", &HIGHER);
    let expected = json!([{
        "part": "yard/lamp_2",
        "write": "lamp:make({ high = 4 })",
        "script": "yard.kasset",
        "line": 7,
        "variant": null,
        "settings": [{"name": "high", "value": 4.0, "given": 3.0}],
    }]);
    assert_eq!(found["tried"], expected);
    // The rest is that of the model that would be written so.
    let written = inspected("written.kasset", &[]);
    assert_eq!(found["size_m"], written["size_m"]);
    assert_eq!(found["parts"], written["parts"]);
    // The settings of the yard are as they were.
    assert_eq!(found["settings"], written["settings"]);
    assert_eq!(written["tried"], json!([]));

    let output = run(from, &[&["inspect", "yard.kasset"][..], &HIGHER].concat());
    let report = text(&output.stdout);
    let said = report.split("\n\n").find(|it| it.starts_with("tried"));
    let expected = "\
tried (1)
  part         to write                 in             in place of
  yard/lamp_2  lamp:make({ high = 4 })  yard.kasset:7  high = 3
  only there: yard.kasset does not follow";
    assert_eq!(said, Some(expected), "{report}");
    let report = text(&run(from, &["inspect", "yard.kasset"]).stdout);
    assert!(!report.contains("tried"), "{report}");

    // Several settings of one, and another one: what was given stays in the line.
    let more = [
        "--set",
        "yard/lamp_2:arm=false",
        "--set",
        "yard/lamp_3:arm=false",
    ];
    let found = inspected("yard.kasset", &[&HIGHER[..], &more].concat());
    let lines: Vec<&Value> = found["tried"].as_array().unwrap().iter().collect();
    let lines: Vec<&str> = lines.iter().filter_map(|it| it["write"].as_str()).collect();
    let expected = [
        "lamp:make({ high = 4, arm = false })",
        "lamp:make({ high = 3, arm = false })",
    ];
    assert_eq!(lines, expected);

    // A file has none.
    let output = run(&demo(), &["inspect", "chair.glb", "--json"]);
    assert_eq!(document(&output)["tried"], Value::Null);
}

#[test]
fn a_movement_is_noted_with_what_is_tried() {
    let project = project();
    let args = ["inspect", "yard.kasset", "--json", "--motions"];
    let output = run(project.path(), &[&args[..], &HIGHER].concat());
    ended(&output, 0);
    let noted = &document(&output)["motions"][0]["noted"];
    assert_eq!(noted["error"], Value::Null);
    assert_eq!(noted["parts"], json!(["yard/lamp_2"]));
}

#[test]
fn an_occurrence_is_drawn_with_what_is_tried_on_it() {
    let project = project();
    let from = project.path();
    let drawn = |script: &str, name: &str, more: &[&str]| {
        let mut args = vec!["render", script, "--driver", "software", "--output", name];
        args.extend(["--view", "front", "--size", "128x128"]);
        args.extend(more);
        ended(&run(from, &args), 0);
        compare::read(&from.join(name)).unwrap()
    };
    let is_same = |one: &Picture, other: &Picture| {
        let difference = Difference::between(one, other).expect("two pictures of one size");
        difference.is_tolerated()
    };
    let tried = drawn("yard.kasset", "tried.png", &HIGHER);
    let written = drawn("written.kasset", "written.png", &[]);
    assert!(is_same(&written, &tried));
    let plain = drawn("yard.kasset", "plain.png", &[]);
    assert!(!is_same(&plain, &tried));

    // At a moment of a movement, and on the other model of a picture.
    let end = ["--motion", "slide", "--at", "2"];
    let tried = drawn("yard.kasset", "end.png", &[&HIGHER[..], &end].concat());
    let written = drawn("written.kasset", "written-end.png", &end);
    assert!(is_same(&written, &tried));
    let other = ["--beside", "yard.kasset", "--other-set", HIGHER[1]];
    let tried = drawn("yard.kasset", "beside.png", &other);
    let other = ["--beside", "written.kasset"];
    let written = drawn("yard.kasset", "written-beside.png", &other);
    assert!(is_same(&written, &tried));
}

#[test]
fn what_cannot_be_tried_on_an_occurrence_is_a_wrong_command() {
    let project = project();
    let from = project.path();
    for (set, says) in [
        (
            "yard/lamp_9:high=4",
            "there is no part \"yard/lamp_9\": \"yard/lamp_1\"?",
        ),
        (
            "yard/ground:high=4",
            "\"yard/ground\" was not given by :make: it has no setting",
        ),
        ("yard:high=4", "\"yard\" is the model itself: --set high=4"),
        (
            "yard/lamp_2:hihg=4",
            "yard/lamp_2: there is no setting \"hihg\": \"high\"?",
        ),
        ("yard/lamp_2:high=9", "yard/lamp_2: "),
        ("yard/a=b:high=4", "cannot be named here"),
    ] {
        for command in ["inspect", "render"] {
            let said = refused(from, &[command, "yard.kasset", "--set", set]);
            assert!(said.contains(says), "{command} {set}: {said}");
        }
    }
    let twice = [&["inspect", "yard.kasset"][..], &HIGHER, &HIGHER].concat();
    assert!(refused(from, &twice).contains("twice"));
    let of_file = [&["inspect", "chair.glb"][..], &HIGHER].concat();
    assert!(refused(&demo(), &of_file).contains("goes with a script"));
    assert!(!from.join("yard.png").exists());

    // An error of the script says its line, and the occurrence.
    let args = ["inspect", "yard.kasset", "--set", "yard/lamp_2:high=5.5"];
    let output = run(from, &args);
    ended(&output, 1);
    let said = text(&output.stderr);
    assert!(said.contains("lamp.kasset:6"), "{said}");
    assert!(said.contains("yard/lamp_2: "), "{said}");
}

#[test]
fn what_is_tried_on_an_occurrence_is_not_exported() {
    let project = project();
    let from = project.path();
    fs::write(from.join("kassets.toml"), "").unwrap();
    let said = refused(from, &[&["export", "yard.kasset"][..], &HIGHER].concat());
    let line = "a piece is tried, and not exported: write lamp:make({ high = 4 }) in yard.kasset:7";
    assert!(said.contains(line), "{said}");
    for command in [&["export", "--engine"][..], &["validate"]] {
        refused(from, &[command, &["yard.kasset"], &HIGHER].concat());
    }
    let mut names: Vec<_> = fs::read_dir(from)
        .unwrap()
        .map(|it| it.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let left = [
        "kassets.toml",
        "lamp.kasset",
        "written.kasset",
        "yard.kasset",
    ];
    assert_eq!(names, left, "nothing is written");
}

#[test]
fn a_trial_has_what_the_window_tries_on_an_occurrence() {
    let (project, home) = (project(), TempDir::new().unwrap());
    let from = fs::canonicalize(project.path()).unwrap();
    let mut changes = Changes::default();
    for (key, high) in [("yard/lamp_2", 4.0), ("yard/lamp_9", 5.0)] {
        let mut choices = Choices::default();
        choices.put("high", Some(Given::Number(high)), &[]);
        changes.put_placed(key, choices.into());
    }
    let state = state::path(Some(home.path().as_os_str()), None).unwrap();
    let folder = Folder::open(&from).unwrap();
    let trial = Trials::beside(&state).open(&folder, &from.join("yard.kasset"));
    let trial = trial.unwrap().file;
    trial.give(changes);
    trial.write().unwrap();

    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let inspected = |more: &[&str]| {
        let args = [&["inspect", "yard.kasset", "--json"][..], more].concat();
        let output = command(binary, &from, &home).args(args).output().unwrap();
        ended(&output, 0);
        (document(&output)["tried"].clone(), text(&output.stderr))
    };
    let (tried, said) = inspected(&["--trial"]);
    let writes = |tried: &Value| tried[0]["write"].as_str().map(str::to_owned);
    assert_eq!(tried.as_array().unwrap().len(), 1);
    assert_eq!(writes(&tried).as_deref(), Some("lamp:make({ high = 4 })"));
    // A piece that is not there any more is said, and stops nothing.
    assert!(said.contains("yard/lamp_9"), "{said}");
    // What is typed comes over it, and without `--trial` there is nothing.
    let (tried, _) = inspected(&["--trial", "--set", "yard/lamp_2:high=4.5"]);
    assert_eq!(writes(&tried).as_deref(), Some("lamp:make({ high = 4.5 })"));
    assert_eq!(inspected(&[]).0, json!([]));
}

const WORN: [&str; 2] = ["--set-variant", "yard/lamp_2=worn-2k4p"];

/// The same project, whose lamp has a variant: higher, with a blue arm. In `written.kasset`, `lamp_2` is
/// made with it.
fn with_variant() -> TempDir {
    let project = project();
    let from = project.path();
    fs::write(from.join("kassets.toml"), "").unwrap();
    fs::create_dir_all(from.join("kassets/variants")).unwrap();
    let worn = "\
version = 1
name = \"Worn\"
model = \"lamp.kasset\"

[settings]
high = 4

[[change]]
on = { object = \"lamp/arm\" }
tint = \"#0000aa\"
";
    fs::write(from.join("kassets/variants/worn-2k4p.toml"), worn).unwrap();
    let written = yard("lamp:make({}, { variant = 'worn-2k4p' })");
    fs::write(from.join("written.kasset"), written).unwrap();
    fs::write(from.join("yard.kasset"), yard("lamp:make()")).unwrap();
    project
}

#[test]
fn another_variant_is_tried_on_one_occurrence() {
    let project = with_variant();
    let from = project.path();
    let inspected = |script: &str, more: &[&str]| {
        let output = run(from, &[&["inspect", script, "--json"][..], more].concat());
        ended(&output, 0);
        document(&output)
    };
    let found = inspected("yard.kasset", &WORN);
    let expected = json!([{
        "part": "yard/lamp_2",
        "write": "lamp:make({}, { variant = \"worn-2k4p\" })",
        "script": "yard.kasset",
        "line": 11,
        "variant": {"value": "worn-2k4p", "given": null},
        "settings": [{"name": "high", "value": 4.0, "given": 3.0}],
    }]);
    assert_eq!(found["tried"], expected);
    let written = inspected("written.kasset", &[]);
    assert_eq!(found["size_m"], written["size_m"]);
    assert_eq!(found["parts"], written["parts"]);
    let output = run(from, &[&["inspect", "yard.kasset"][..], &WORN].concat());
    let report = text(&output.stdout);
    assert!(report.contains("no variant, high = 3"), "{report}");

    // By its name, with a setting over it.
    let more = ["--set-variant", "yard/lamp_2=Worn", HIGHER[0], HIGHER[1]];
    let found = inspected("yard.kasset", &more);
    let line = "lamp:make({ high = 4 }, { variant = \"worn-2k4p\" })";
    assert_eq!(found["tried"][0]["write"], line);
    // None, in the place of the one that the script gives.
    let found = inspected("written.kasset", &["--set-variant", "yard/lamp_2="]);
    assert_eq!(found["tried"][0]["write"], "lamp:make()");
    let variant = json!({"value": null, "given": "worn-2k4p"});
    assert_eq!(found["tried"][0]["variant"], variant);

    // Its look is drawn too, and on the other model of a picture.
    let drawn = |script: &str, name: &str, more: &[&str]| {
        let mut args = vec!["render", script, "--driver", "software", "--output", name];
        args.extend(["--view", "front", "--size", "128x128"]);
        args.extend(more);
        ended(&run(from, &args), 0);
        compare::read(&from.join(name)).unwrap()
    };
    let is_same = |one: &Picture, other: &Picture| {
        let difference = Difference::between(one, other).expect("two pictures of one size");
        difference.is_tolerated()
    };
    let written = drawn("written.kasset", "written.png", &[]);
    assert!(is_same(&written, &drawn("yard.kasset", "tried.png", &WORN)));
    let higher = drawn("yard.kasset", "higher.png", &HIGHER);
    assert!(!is_same(&written, &higher), "the tint is seen");
    let written = ["--beside", "written.kasset"];
    let written = drawn("yard.kasset", "written-beside.png", &written);
    let other = ["--beside", "yard.kasset", "--other-set-variant", WORN[1]];
    assert!(is_same(
        &written,
        &drawn("yard.kasset", "beside.png", &other)
    ));
}

#[test]
fn a_variant_that_cannot_be_tried_on_an_occurrence_is_a_wrong_command() {
    let project = with_variant();
    let from = project.path();
    for (given, says) in [
        (
            "yard/lamp_2=worn-2k4q",
            "yard/lamp_2: lamp.kasset has no variant \"worn-2k4q\": \"worn-2k4p\"?",
        ),
        (
            "yard/lamp_9=worn-2k4p",
            "there is no part \"yard/lamp_9\": \"yard/lamp_1\"?",
        ),
        (
            "yard/ground=worn-2k4p",
            "\"yard/ground\" was not given by :make: it has no variant",
        ),
        (
            "yard=worn-2k4p",
            "\"yard\" is the model itself: --variant worn-2k4p",
        ),
        ("worn-2k4p", "the variant of a part is PART=NAME OR FILE"),
    ] {
        for command in ["inspect", "render"] {
            let said = refused(from, &[command, "yard.kasset", "--set-variant", given]);
            assert!(said.contains(says), "{command} {given}: {said}");
        }
    }
    let twice = [&["inspect", "yard.kasset"][..], &WORN, &WORN].concat();
    assert!(refused(from, &twice).contains("twice"));
    let of_file = [&["inspect", "chair.glb"][..], &WORN].concat();
    assert!(refused(&demo(), &of_file).contains("--set-variant goes with a script"));
    // Nor is it exported, in the words of a setting.
    let said = refused(from, &[&["export", "yard.kasset"][..], &WORN].concat());
    let line = "a piece is tried, and not exported: write \
                lamp:make({}, { variant = \"worn-2k4p\" }) in yard.kasset:11";
    assert!(said.contains(line), "{said}");
    refused(from, &[&["export", "--all"][..], &WORN].concat());
    assert!(!from.join("yard.glb").exists());
}

#[test]
fn a_trial_has_the_variant_that_the_window_tries_on_an_occurrence() {
    let (project, home) = (with_variant(), TempDir::new().unwrap());
    let from = fs::canonicalize(project.path()).unwrap();
    let mut changes = Changes::default();
    for (key, file) in [("yard/lamp_2", "worn-2k4p"), ("yard/lamp_3", "gone-1a2b")] {
        let variant = TriedVariant::Named(file.to_owned());
        changes.put_placed(key, PieceTried::from(variant));
    }
    let state = state::path(Some(home.path().as_os_str()), None).unwrap();
    let folder = Folder::open(&from).unwrap();
    let trial = Trials::beside(&state).open(&folder, &from.join("yard.kasset"));
    let trial = trial.unwrap().file;
    trial.give(changes);
    trial.write().unwrap();

    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let args = ["inspect", "yard.kasset", "--json", "--trial"];
    let output = command(binary, &from, &home).args(args).output().unwrap();
    ended(&output, 0);
    let tried = &document(&output)["tried"];
    let line = "lamp:make({}, { variant = \"worn-2k4p\" })";
    assert_eq!(tried[0]["write"], line);
    // The one that is not there is said, and its piece is as it was placed.
    assert_eq!(tried[1]["variant"], Value::Null);
    let said = text(&output.stderr);
    assert!(
        said.contains("yard/lamp_3: ") && said.contains("\"gone-1a2b\""),
        "{said}"
    );
}
