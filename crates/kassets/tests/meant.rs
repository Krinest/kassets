//! `ka place --meant` and `--not-meant`: what is written, what is not, and what is said, through the real
//! binary.

// No model of the demo is of use here.
#[allow(dead_code)]
mod common;

use std::fs;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, run, text};

/// A metre wide and 80 cm high. Its pivot is under it.
const CRATE: &str = "\
return ka.model({
	version = 1,
	make = function()
		return ka.part('crate', { ka.box(1, 0.8, 1):move(0, 0.4, 0) })
	end,
})
";

/// A slab, and six crates on it, two metres from each other.
const YARD: &str = "\
local crate = require('./crate.kasset')
return ka.model({
	version = 1, -- of ka
	make = function()
		local things = { ka.part('slab', { ka.box(16, 0.1, 4):move(0, -0.05, 0) }) }
		for i = 1, 6 do
			table.insert(things, crate:make():move(2 * i, 0, 0):named('crate_' .. i))
		end
		return ka.part('yard', things)
	end,
})
";

const LINE: &str = "\tplaced = \"./yard.placed.toml\",\n";

/// The third crate, sunk in the slab.
const SUNK: &str = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\nat = [6, -0.2, 0]\n";

const NONE: [&str; 0] = [];

fn project() -> TempDir {
    let project = TempDir::new().unwrap();
    write(&project, "crate.kasset", CRATE);
    write(&project, "yard.kasset", YARD);
    project
}

/// A yard that asks for its places, with this text of them.
fn placed_by(places: &str) -> TempDir {
    let project = project();
    write(&project, "yard.kasset", &asking(YARD));
    write(&project, "yard.placed.toml", places);
    project
}

fn asking(yard: &str) -> String {
    yard.replace("of ka\n", &format!("of ka\n{LINE}"))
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

/// Its document.
#[track_caller]
fn told(project: &TempDir, more: &[&str]) -> Value {
    let said = done(project, &[more, &["--json"][..]].concat());
    serde_json::from_str(&said).unwrap()
}

/// What it says when it refuses. Nothing is written.
#[track_caller]
fn refused(project: &TempDir, more: &[&str]) -> String {
    let both = || [read(project, "yard.kasset"), placed(project)];
    let before = both();
    let output = run(
        project.path(),
        &[&["place", "yard.kasset"][..], more].concat(),
    );
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{more:?}: {said}");
    assert_eq!(both(), before, "{more:?}");
    said
}

/// What `ka validate` says that the pieces put by hand meet.
#[track_caller]
fn warned_with(project: &TempDir, asked: &[&str]) -> Vec<String> {
    let asked = [&["validate"][..], asked, &["--json"][..]].concat();
    let output = run(project.path(), &asked);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let kinds = ["goes_through", "touches_nothing", "in_the_way"];
    let met = findings.filter(|it| kinds.contains(&it["kind"].as_str().unwrap_or_default()));
    met.map(|it| it["message"].as_str().unwrap().to_owned())
        .collect()
}

#[track_caller]
fn warned(project: &TempDir) -> Vec<String> {
    warned_with(project, &["yard.kasset"])
}

/// Runs the command that ends a warning.
#[track_caller]
fn accept(project: &TempDir, warning: &str) {
    let (_, command) = warning.split_once("If it is right so: ka ").unwrap();
    let args: Vec<&str> = command.split(' ').collect();
    let output = run(project.path(), &args);
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{command}: {said}");
}

#[test]
fn what_is_taken_back_never_writes_in_the_script() {
    // Neither a text nor a line for it: there is nothing to take back.
    let project = project();
    let gesture = ["yard/crate_3", "--not-meant", "yard/slab"];
    let unchanged = "\
yard.placed.toml: yard/crate_3 is so already, nothing to change
yard.placed.toml: \"yard/slab\" is not in what yard/crate_3 is meant to meet
";
    assert_eq!(done(&project, &gesture), unchanged);
    assert_eq!(placed(&project), None);
    assert_eq!(read(&project, "yard.kasset").as_deref(), Some(YARD));

    // A text that is not asked for, to the byte: none of its places is put on.
    let places = "version = 1\r\n\r\n[[placed]]\r\nkey = 'yard/crate_1'\r\nat = [2.0, 0, 1]";
    write(&project, "yard.placed.toml", places);
    assert_eq!(done(&project, &gesture), unchanged);
    assert_eq!(placed(&project).as_deref(), Some(places));
    assert_eq!(read(&project, "yard.kasset").as_deref(), Some(YARD));

    // One that has the word loses it, and is still not asked for.
    write(
        &project,
        "yard.placed.toml",
        &format!("{SUNK}meant = [\"yard/slab\"]\n"),
    );
    let said = done(&project, &gesture);
    let expected = "yard.placed.toml: yard/crate_3 is warned again when it meets \"yard/slab\"\n";
    assert_eq!(said, expected);
    assert_eq!(placed(&project).as_deref(), Some(SUNK));
    assert_eq!(read(&project, "yard.kasset").as_deref(), Some(YARD));
}

#[test]
fn the_place_that_a_text_had_for_the_piece_is_said_when_it_is_put_on() {
    let project = project();
    write(&project, "yard.placed.toml", SUNK);
    let said = done(&project, &["yard/crate_3", "--meant", "yard/slab"]);
    let expected = "\
yard.placed.toml: yard/crate_3 may meet \"yard/slab\"
yard.kasset: placed = \"./yard.placed.toml\" is added to its ka.model
yard.placed.toml: another place was in it already, and is put on too
";
    assert_eq!(said, expected);
}

/// Its leaf is 2 m along X from its hinge, and opens towards +Z.
const GATE: &str = "\
ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1.8 }) },
	make = function(s)
		local leaf = ka.part('leaf', { ka.box(2, 1, 0.1):move(1, 0.5, 0) })
		return ka.part('gate', { leaf:turn('y', -s.open) })
	end,
})
";

/// Twenty-two carts that pass one after the other through where the crate is.
const TRAIN: &str = "\
ka.model({
	version = 1,
	settings = { ka.length('gone', 0, { min = 0, max = 70 }) },
	motions = { ka.motion('go', 'gone', 0, 70, { seconds = 7 }) },
	make = function(s)
		local carts = {}
		for i = 1, 22 do
			local cart = ka.part('cart_' .. i, { ka.box(1, 0.5, 0.5) })
			table.insert(carts, cart:move(s.gone - 3 * i, 0.5, 1))
		end
		return ka.part('train', carts)
	end,
})
";

/// A yard that has what this gives, and a crate that a hand put in the way of what moves there.
fn with_moving(moving: &str) -> TempDir {
    let project = project();
    let yard = format!(
        "\
local crate = require('./crate.kasset')
local moving = {moving}
return ka.model({{
	version = 1,
	placed = './yard.placed.toml',
	make = function()
		return ka.part('yard', {{
			ka.part('slab', {{ ka.box(12, 0.1, 12):move(0, -0.05, 0) }}),
			crate:make():move(-5, 0, -5):named('crate_1'),
			moving:make(),
		}})
	end,
}})
"
    );
    write(&project, "yard.kasset", &yard);
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_1\"\nat = [1, 0, 1]\n";
    write(&project, "yard.placed.toml", places);
    project
}

/// The same, with a model that has a script of its own.
fn with_script_of(moving: &str) -> TempDir {
    let project = with_moving("require('./moving.kasset')");
    write(&project, "moving.kasset", &format!("return {moving}"));
    project
}

#[test]
fn what_a_movement_moves_is_meant_by_the_command_of_its_warning() {
    let project = with_script_of(GATE);
    let before = warned(&project);
    let [said] = &before[..] else {
        panic!("{before:?}");
    };
    let start = "crate_1 is in the way of \"yard/gate/leaf\", from ";
    assert!(said.starts_with(start), "{said}");
    // The gate is not its leaf.
    let refusal = refused(&project, &["yard/crate_1", "--meant", "yard/gate"]);
    let takes = "--meant takes \"yard/gate/leaf\" for it";
    assert!(refusal.contains(takes), "{refusal}");
    accept(&project, said);
    assert_eq!(warned(&project), NONE);
    done(&project, &["yard/crate_1", "--not-meant", "yard/gate/leaf"]);
    assert_eq!(warned(&project), before);
}

#[test]
fn a_path_that_is_not_known_to_be_met_is_written_and_said() {
    // A model that stays in the script of the yard is not run alone.
    let project = with_moving(GATE);
    // What cannot be of that gate is refused all the same.
    for word in ["yard/slab", "yard/slabb", "air", ""] {
        refused(&project, &["yard/crate_1", "--meant", word]);
    }

    let gesture = ["yard/crate_1", "--meant", "yard/gate/leaf"];
    let tried = [&gesture[..], &["--try"][..]].concat();
    let found = told(&project, &tried);
    assert_eq!(found["not_known"], json!(["yard/gate/leaf"]));
    assert_eq!(found["meant"], json!(["yard/gate/leaf"]));
    let expected = "\
yard.placed.toml: yard/crate_1 may meet \"yard/gate/leaf\"
yard.placed.toml: \"yard/gate/leaf\" is meant, and yard/crate_1 is not known to meet it: some of what \
moves was not looked at
";
    let said = done(&project, &tried);
    assert_eq!(said, format!("{expected}nothing is written\n"));
    assert_eq!(done(&project, &gesture), expected);
    let places = placed(&project).unwrap();
    let end = "meant = [\"yard/gate/leaf\"]\n";
    assert!(places.ends_with(end), "{places}");
}

#[test]
fn what_comes_after_many_others_on_the_way_is_known_to_be_met() {
    let project = with_script_of(TRAIN);
    refused(&project, &["yard/crate_1", "--meant", "yard/train/cart_99"]);
    let found = told(
        &project,
        &["yard/crate_1", "--meant", "yard/train/cart_22", "--try"],
    );
    assert_eq!(found["meant"], json!(["yard/train/cart_22"]));
    assert_eq!(found["not_known"], Value::Null);
}

#[test]
fn a_table_that_says_only_what_is_meant_is_made_whole() {
    let project = project();
    let sunk = asking(YARD).replace(":move(2 * i, 0, 0)", ":move(2 * i, -0.2, 0)");
    write(&project, "yard.kasset", &sunk);
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nmeant = [\"yard/slab\"]\n";
    write(&project, "yard.placed.toml", places);
    done(&project, &["yard/crate_2", "--meant", "yard/slab"]);
    assert_eq!(placed(&project), Some(format!("{places}turn = 0\n")));
    assert_eq!(warned(&project), NONE);

    // One that is wrong in another way is not mended, and is not one of a piece that is taken away.
    let wrong = places.replace("meant = [\"yard/slab\"]", "gone = false");
    write(&project, "yard.placed.toml", &wrong);
    let said = refused(&project, &["yard/crate_2", "--meant", "yard/slab"]);
    let what = "the table of crate_2 in yard.placed.toml is not taken: ka validate says why";
    assert!(said.contains(what), "{said}");
    let gone = places.replace("meant = [\"yard/slab\"]", "gone = true");
    write(&project, "yard.placed.toml", &gone);
    let said = refused(&project, &["yard/crate_2", "--meant", "yard/slab"]);
    assert!(said.contains("crate_2 is taken away"), "{said}");
}

#[test]
fn what_is_no_path_is_taken_out_and_said() {
    // Sunk in the slab, and half in the crate beside it.
    let places = SUNK.replace("[6,", "[7.5,");
    let project = placed_by(&format!("{places}meant = [\"yard/slab\", \"\", 3]\n"));
    let gesture = ["yard/crate_3", "--meant", "yard/crate_4"];
    let found = told(&project, &[&gesture[..], &["--try"][..]].concat());
    assert_eq!(found["not_paths"], json!(["\"\"", "3"]));
    let expected = "\
yard.placed.toml: yard/crate_3 may meet \"yard/crate_4\"
yard.placed.toml: taken out of `meant`, as no path: \"\", 3
";
    assert_eq!(done(&project, &gesture), expected);
    let clean = format!("{places}meant = [\"yard/slab\", \"yard/crate_4\"]\n");
    assert_eq!(placed(&project), Some(clean));
    assert_eq!(warned(&project), NONE);
}

#[test]
fn the_command_of_a_warning_keeps_the_folder_that_was_given() {
    // Nothing says that this folder is a project: without it, the script reads its own folder alone.
    let project = project();
    fs::create_dir(project.path().join("yards")).unwrap();
    let yard = asking(YARD).replace("./crate.kasset", "../crate.kasset");
    write(&project, "yards/yard.kasset", &yard);
    write(&project, "yards/yard.placed.toml", SUNK);
    let asked = ["yards/yard.kasset", "--folder", "."];
    let before = warned_with(&project, &asked);
    let [said] = &before[..] else {
        panic!("{before:?}");
    };
    let end = "ka place yards/yard.kasset yard/crate_3 --meant yard/slab --folder .";
    assert!(said.ends_with(end), "{said}");
    accept(&project, said);
    assert_eq!(warned_with(&project, &asked), NONE);
}

#[test]
fn the_command_of_a_warning_takes_a_name_that_begins_with_a_dash() {
    let project = placed_by(&SUNK.replace("yard/", "-yard/"));
    let yard = asking(YARD).replace("ka.part('yard'", "ka.part('-yard'");
    write(&project, "yard.kasset", &yard);
    let before = warned(&project);
    let [said] = &before[..] else {
        panic!("{before:?}");
    };
    let end = "ka place yard.kasset --meant=-yard/slab -- -yard/crate_3";
    assert!(said.ends_with(end), "{said}");
    accept(&project, said);
    assert_eq!(warned(&project), NONE);
}

#[test]
fn a_word_that_was_not_meant_is_not_said_to_be_taken_back() {
    let project = placed_by(SUNK);
    let gesture = [
        "yard/crate_3",
        "--meant",
        "yard/slab",
        "--not-meant",
        "yard/slabb",
    ];
    let expected = "\
yard.placed.toml: yard/crate_3 may meet \"yard/slab\"
yard.placed.toml: \"yard/slabb\" is not in what yard/crate_3 is meant to meet
";
    assert_eq!(done(&project, &gesture), expected);
}

#[test]
fn a_piece_that_is_alone_is_not_said_to_touch_something() {
    let project = placed_by(SUNK);
    let slab = "ka.part('slab', { ka.box(16, 0.1, 4):move(0, -0.05, 0) })";
    let yard = asking(YARD).replace(slab, "").replace("1, 6", "3, 3");
    write(&project, "yard.kasset", &yard);
    let said = refused(&project, &["yard/crate_3", "--meant", "air"]);
    let what =
        "ka validate does not say that crate_3 touches nothing: --meant takes nothing for it";
    assert!(said.contains(what), "{said}");
}

#[test]
fn a_piece_that_is_taken_away_is_nowhere() {
    let project = placed_by(&SUNK.replace("at = [6, -0.2, 0]", "gone = true"));
    let found = told(&project, &["yard/crate_3", "--not-meant", "yard/slab"]);
    assert_eq!(found["action"], json!("unchanged"));
    assert_eq!(found["at"], Value::Null);
    assert_eq!(found["given"], json!([6.0, 0.0, 0.0]));
}

/// The command that a message proposes, run from this folder as it is said.
#[track_caller]
fn pasted(from: &TempDir, message: &str, (start, end): (&str, &str)) -> (Option<i32>, String) {
    let (_, command) = message.split_once(start).expect(message);
    let (command, _) = command.split_once(end).unwrap_or((command, ""));
    let args: Vec<&str> = command.split(' ').collect();
    let output = run(from.path(), &args);
    let said = text(&output.stdout) + &text(&output.stderr);
    (output.status.code(), said)
}

#[test]
fn a_proposed_command_works_from_another_folder() {
    // A yard that nothing says to be of a project, and that asks for a crate beside its own folder.
    let project = project();
    let away = TempDir::new().unwrap();
    fs::create_dir(project.path().join("yards")).unwrap();
    let yard = asking(YARD).replace("./crate.kasset", "../crate.kasset");
    write(&project, "yards/yard.kasset", &yard);
    write(&project, "yards/yard.placed.toml", SUNK);
    let root = fs::canonicalize(project.path()).unwrap();
    let root = root.to_str().unwrap();
    let warned = || -> Vec<String> {
        let output = run(away.path(), &["validate", root, "--trust", "--json"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let found = document(&output);
        let models = found["models"].as_array().unwrap().iter();
        let findings = models.flat_map(|it| it["findings"].as_array().unwrap());
        let said = findings.map(|it| it["message"].as_str().unwrap().to_owned());
        said.filter(|it| it.contains("If it is right so")).collect()
    };
    let before = warned();
    let [said] = &before[..] else {
        panic!("{before:?}");
    };
    assert!(said.ends_with(&format!(" --folder {root}")), "{said}");
    let (code, done) = pasted(&away, said, ("If it is right so: ka ", "\n"));
    assert_eq!(code, Some(0), "{done}");
    assert_eq!(warned(), NONE);

    // A project is found from its script alone: it is not said.
    write(&project, "kassets.toml", "");
    write(&project, "yards/yard.placed.toml", SUNK);
    let before = warned();
    let [said] = &before[..] else {
        panic!("{before:?}");
    };
    assert!(!said.contains("--folder"), "{said}");
    let (code, done) = pasted(&away, said, ("If it is right so: ka ", "\n"));
    assert_eq!(code, Some(0), "{done}");

    // What lists the files of a project is told which one.
    fs::create_dir_all(project.path().join("kassets/views")).unwrap();
    write(&project, "kassets/views/bad.toml", "version = ");
    let asked = ["views", "delete", "none", "--folder", root];
    let said = text(&run(away.path(), &asked).stderr);
    let (_, listed) = pasted(&away, &said, ("`ka ", "`"));
    assert!(listed.contains("bad.toml"), "{said}{listed}");
    // Beside them, it is as short as it was.
    let said = text(&run(project.path(), &["views", "delete", "none"]).stderr);
    assert!(said.contains("and `ka views` says them"), "{said}");
}

/// A crate that a movement carries 2 m along X. Its places are asked for.
const RIDE: &str = "\
local crate = require('./crate.kasset')
return ka.model({
	version = 1,
	placed = './yard.placed.toml',
	settings = { ka.length('roll', 0, { min = 0, max = 2 }) },
	motions = { ka.motion('roll', 'roll', 0, 2, { seconds = 2 }) },
	make = function(s)
		return ka.part('yard', { crate:make():move(s.roll, 0, 0):named('rider') })
	end,
})
";

#[test]
fn meant_of_a_movement_that_a_piece_follows_says_so() {
    let project = project();
    write(&project, "yard.kasset", RIDE);
    write(&project, "yard.placed.toml", "version = 1\n");
    let refusal = refused(&project, &["yard/rider", "--meant", "roll"]);
    assert!(
        refusal.contains("rider goes along the movement \"roll\": --meant takes"),
        "{refusal}"
    );

    // Written by hand, `ka validate` says it in the same words.
    let places = "version = 1\n\n[[placed]]\nkey = \"yard/rider\"\nturn = 0\nmeant = [\"roll\"]\n";
    write(&project, "yard.placed.toml", places);
    let output = run(project.path(), &["validate", "yard.kasset", "--json"]);
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let mut messages = findings.filter_map(|it| it["message"].as_str());
    let what = "`meant` names the movement \"roll\", which rider goes along: it changes nothing";
    assert!(messages.any(|it| it == what), "{found}");
}
