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

/// Its leaf is 2 m along X from its hinge, 1 m high and 100 mm thick, and opens towards +Z.
const GATE: &str = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1.8 }) },
	make = function(s)
		local leaf = ka.part('leaf', { ka.box(2, 1, 0.1):move(1, 0.5, 0) })
		return ka.part('gate', { leaf:turn('y', -s.open) })
	end,
})
";

/// A yard with these things beside its ground and a crate, far from all.
fn yard_with(things: &str) -> String {
    format!(
        "\
local crate, gate = require('./crate.kasset'), require('./gate.kasset')
return ka.model({{ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {{
		ka.part('slab', {{ ka.box(12, 0.1, 12):move(0, -0.05, 0) }}),
		crate:make():move(-5, 0, -5):named('crate_1'),
		{things}
	}})
end }})
"
    )
}

fn folder(yard: &str, gate: &str, tables: &str) -> TempDir {
    let folder = TempDir::new().unwrap();
    let places = format!("version = 1\n\n{tables}");
    for (name, content) in [
        ("crate.kasset", CRATE),
        ("shed.kasset", SHED),
        ("gate.kasset", gate),
        ("yard.kasset", yard),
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
    said_of(YARD, GATE, tables)
}

/// The same, of another yard. A finding of no place has an empty one.
fn said_of(yard: &str, gate: &str, tables: &str) -> Vec<[String; 3]> {
    let folder = folder(yard, gate, tables);
    let output = run(folder.path(), &["validate", "yard.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let word = |finding: &Value, name: &str| finding[name].as_str().unwrap_or_default().to_owned();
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
    let what = "`meant` names \"yard/wall\", which crate_1 neither goes through nor is in the way of: it changes nothing";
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

/// What is said of the first crate, put there in a yard with these things.
#[track_caller]
fn assert_said_with(things: &str, at: &str, expected: &[[&str; 3]]) {
    let said = said_of(&yard_with(things), GATE, &put(at));
    assert_eq!(said, expected, "{things} {at}");
}

const PLACE: &str = "yard.placed.toml:3";

/// The leaf comes against the crate at 29 degrees of 90, in 1.8 s.
const IN_THE_WAY: [&str; 3] = [
    "in_the_way",
    PLACE,
    "crate_1 is in the way of \"yard/gate/leaf\", from 0.6 s of open",
];

#[test]
fn a_crate_in_the_way_of_a_gate_is_said_with_the_moment() {
    assert_said_with("gate:make(),", "[1, 0, 1]", &[IN_THE_WAY]);
    // In the leaf before it moves: once, as what it goes through.
    let what = "crate_1 goes through \"yard/gate\" by 100 mm";
    assert_said_with(
        "gate:make(),",
        "[1, 0, 0.2]",
        &[["goes_through", PLACE, what]],
    );
}

#[test]
fn a_gate_that_is_placed_turned_sweeps_where_it_is() {
    // Along -Z, it opens towards +X.
    let turned = "gate:make():turn('y', 90),";
    assert_said_with(turned, "[1, 0, -1]", &[IN_THE_WAY]);
    assert_said_with(turned, "[1, 0, 1]", &[]);
    // Along -X, it still opens towards +Z.
    let mirrored = "gate:make():mirror('x'),";
    assert_said_with(mirrored, "[-1, 0, 1]", &[IN_THE_WAY]);
    assert_said_with(mirrored, "[-1, 0, -1]", &[]);
    // The place of the gate is that of the part that holds it too.
    let held = "ka.part('side', { gate:make():move(0, 0, 2) }):turn('y', 90),";
    let what = "crate_1 is in the way of \"yard/side/gate/leaf\", from 0.6 s of open";
    assert_said_with(held, "[3, 0, -1]", &[["in_the_way", PLACE, what]]);
}

#[test]
fn a_crate_behind_the_gate_is_right() {
    assert_said_with("gate:make(),", "[1, 0, 1]", &[IN_THE_WAY]);
    assert_said_with("gate:make(),", "[1, 0, -1]", &[]);
    // In front, in the box of all that the leaf goes through, and farther than its end.
    assert_said_with("gate:make(),", "[1.8, 0, 1.8]", &[]);
}

#[test]
fn a_movement_that_cannot_be_noted_alone_is_said() {
    // Two gates of one model, that stays in the script of the yard.
    let model = GATE.replacen("return ka.model", "local gate = ka.model", 1);
    let yard = yard_with("gate:make():named('gate_1'), gate:make():move(0, 0, 3):named('gate_2'),");
    let yard = yard.replacen(", gate = ", " = ", 1);
    let yard = yard.replacen(", require('./gate.kasset')", "", 1);
    let yard = format!("{model}{yard}");
    let what = "the movements of \"yard/gate_1\" are not looked at: a model that stays in the script \
                of another one is not run alone. Give it a script of its own";
    let expected = [["not_tried", "", what]];
    assert_eq!(said_of(&yard, GATE, &put("[1, 0, 1]")), expected);
    // What is meant may be for it: nobody knows.
    let meant = format!("{}meant = [\"yard/gate_2/leaf\"]\n", put("[1, 0, 1]"));
    assert_eq!(said_of(&yard, GATE, &meant), expected);
    // Nothing is asked of a yard where a hand put nothing.
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(&yard, GATE, ""), none);

    // A leaf whose shape changes is no movement.
    let shape = GATE.replacen("ka.box(2, 1, 0.1)", "ka.box(2, 1 + s.open / 90, 0.1)", 1);
    let yard = yard_with("gate:make(),");
    let what = "the movements of \"yard/gate\" are not looked at: gate.kasset: the movement open \
                changes the shape of gate/leaf at open = 22.5";
    let expected = [["not_tried", "", what]];
    assert_eq!(said_of(&yard, &shape, &put("[1, 0, 1]")), expected);
}

#[test]
fn what_the_yard_moves_itself_is_looked_at_too() {
    // It comes down by 1.5 m, from 1.9 m over the ground: on a crate of 0.5 m at 1.4 m.
    let yard = "\
local crate = require('./crate.kasset')
return ka.model({
	version = 1,
	placed = './yard.placed.toml',
	settings = { ka.length('low', 0, { min = 0, max = 1.5 }) },
	motions = { ka.motion('lower', 'low', 0, 1.5, { seconds = 1.5 }) },
	make = function(s)
		return ka.part('yard', {
			ka.part('slab', { ka.box(12, 0.1, 12):move(0, -0.05, 0) }),
			ka.part('boom', { ka.box(1, 0.2, 1) }):move(3, 2 - s.low, 3),
			crate:make():move(-5, 0, -5):named('crate_1'),
		})
	end,
})
";
    let what = "crate_1 is in the way of \"yard/boom\", from 1.4 s of lower";
    let expected = [["in_the_way", PLACE, what]];
    assert_eq!(said_of(yard, GATE, &put("[3, 0, 3]")), expected);
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(yard, GATE, &put("[1, 0, 1]")), none);
}

#[test]
fn what_is_meant_on_the_way_is_not_said_again() {
    let yard = yard_with("gate:make(),");
    let with = |at: &str| {
        let meant = "meant = [\"yard/gate/leaf\"]\n";
        said_of(&yard, GATE, &format!("{}{meant}", put(at)))
    };
    let none: [[&str; 3]; 0] = [];
    assert_eq!(with("[1, 0, 1]"), none);
    // Behind it, the word has no effect.
    let what = "`meant` names \"yard/gate/leaf\", which crate_1 neither goes through nor is in the way of: it \
                changes nothing";
    assert_eq!(with("[1, 0, -1]"), [["not_read", PLACE, what]]);
}
