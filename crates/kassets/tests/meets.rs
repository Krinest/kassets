//! What a piece that a hand put meets, as `ka validate` says it of a script.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::fs;

use serde_json::Value;
use tempfile::TempDir;

use common::{document, run, text};

const CRATE: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(0.5, 0.5, 0.5):move(0, 0.25, 0) })
end })
";

/// Two metres each way outside, with a floor, and no front.
const SHED: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('shed', {
		ka.box(2, 0.1, 2):move(0, 0.05, 0),
		ka.box(2, 0.1, 2):move(0, 1.95, 0),
		ka.part('sides', {
			ka.box(0.1, 1.8, 2):move(-0.95, 1, 0),
			ka.box(0.1, 1.8, 2):move(0.95, 1, 0),
			ka.box(1.8, 1.8, 0.1):move(0, 1, -0.95),
		}),
	})
end })
";

/// The ground is at 0, and the front of the wall at 0.1 along Z. The script itself puts a crate in the
/// wall, and another over nothing.
const YARD: &str = "\
local crate, shed = require('./crate.kasset'), require('./shed.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {
		ka.part('slab', { ka.box(12, 0.1, 12):move(0, -0.05, 0) }),
		ka.part('wall', { ka.box(4, 2, 0.2):move(0, 1, 0) }),
		shed:make():move(0, 0, -3),
		crate:make():move(-2, 0, 2):named('crate_1'),
		crate:make():move(1, 0, 0.11):named('crate_2'),
		crate:make():move(4, 1, 4):named('crate_3'),
	})
end })
";

fn yard(tables: &str) -> TempDir {
    let folder = TempDir::new().unwrap();
    let places = format!("version = 1\n\n{tables}");
    for (name, content) in [
        ("crate.kasset", CRATE),
        ("shed.kasset", SHED),
        ("yard.kasset", YARD),
        ("yard.placed.toml", &places),
    ] {
        fs::write(folder.path().join(name), content).unwrap();
    }
    folder
}

/// The table of the first crate.
fn put(at: &str) -> String {
    format!("[[placed]]\nkey = \"yard/crate_1\"\nat = {at}\n")
}

/// The kind, the place and the sentence of all that is said of the yard, which is never an error.
fn said(tables: &str) -> Vec<[String; 3]> {
    let folder = yard(tables);
    let output = run(folder.path(), &["validate", "yard.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let word = |finding: &Value, name: &str| finding[name].as_str().unwrap().to_owned();
    findings
        .map(|it| ["kind", "place", "message"].map(|name| word(it, name)))
        .collect()
}

#[track_caller]
fn assert_said(tables: &str, expected: &[[&str; 3]]) {
    assert_eq!(said(tables), expected, "{tables}");
}

#[test]
fn a_crate_in_a_wall_is_said_with_how_deep() {
    let what = "crate_1 goes through \"yard/wall\" by 240 mm";
    let place = "yard.placed.toml:3";
    assert_said(&put("[-1, 0, 0.11]"), &[["goes_through", place, what]]);
}

#[test]
fn a_crate_against_a_wall_is_right() {
    assert_said(&put("[-1, 0, 0.35]"), &[]);
    // 3 mm in the wall, and as many in the ground.
    assert_said(&put("[-1, -0.003, 0.347]"), &[]);
    let what = "crate_1 goes through \"yard/wall\" by 8 mm";
    let place = "yard.placed.toml:3";
    assert_said(&put("[-1, 0, 0.342]"), &[["goes_through", place, what]]);
}

#[test]
fn a_crate_inside_a_shed_goes_through_nothing() {
    assert_said(&put("[0, 0.1, -3]"), &[]);
    // In a corner, 2 mm in both sides and in the floor.
    assert_said(&put("[-0.652, 0.098, -3.652]"), &[]);
    // One that hangs there touches nothing, though the box of the shed is around it.
    let what = "crate_1 touches nothing: 400 mm over \"yard/shed\"";
    let place = "yard.placed.toml:3";
    assert_said(&put("[0, 0.5, -3]"), &[["touches_nothing", place, what]]);
}

#[test]
fn a_crate_over_nothing_is_said_with_how_high() {
    let what = "crate_1 touches nothing: 800 mm over \"yard/slab\"";
    let place = "yard.placed.toml:3";
    assert_said(&put("[-2, 0.8, 2]"), &[["touches_nothing", place, what]]);
}

#[test]
fn what_the_script_places_is_not_judged() {
    assert_said("", &[]);
    assert_said(&put("[-2, 0, 3]"), &[]);
    // The same crate, once a hand touched it.
    let table = "[[placed]]\nkey = \"yard/crate_2\"\nturn = 0\n";
    let what = "crate_2 goes through \"yard/wall\" by 240 mm";
    assert_said(table, &[["goes_through", "yard.placed.toml:3", what]]);
}

#[test]
fn what_is_meant_is_not_said_again() {
    let place = "yard.placed.toml:3";
    let in_the_wall = put("[-1, 0, 0.11]");
    let in_the_air = put("[-2, 0.8, 2]");
    let wall = "meant = [\"yard/wall\"]\n";
    let air = "meant = [\"air\"]\n";
    assert_said(&format!("{in_the_wall}{wall}"), &[]);
    assert_said(&format!("{in_the_air}{air}"), &[]);

    // It says nothing of the rest, and is said once it is of no use.
    let what = "`meant` names \"yard/wall\", which crate_1 does not go through: it changes nothing";
    let of_no_use = ["not_read", place, what];
    let high = "crate_1 touches nothing: 800 mm over \"yard/slab\"";
    let expected = [["touches_nothing", place, high], of_no_use];
    assert_said(&format!("{in_the_air}{wall}"), &expected);
    let expected = [of_no_use];
    assert_said(&format!("{}{wall}", put("[-1, 0, 0.35]")), &expected);
    let what = "`meant` says \"air\", and crate_1 touches something: it changes nothing";
    let expected = [["not_read", place, what]];
    assert_said(&format!("{}{air}", put("[-1, 0, 0.35]")), &expected);
}
