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

/// It gives back the gate itself, in a mirror, and has no movement.
const RED_GATE: &str = "\
local gate = require('./gate.kasset')
return ka.model({ version = 1, make = function() return gate:make():mirror('x') end })
";

/// It covers a crate of 0.5 m, with nothing free, and its pivot is on the top of it.
const LID: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('lid', {
		ka.box(0.54, 0.02, 0.54):move(0, 0.01, 0),
		ka.box(0.02, 0.1, 0.54):move(-0.26, -0.05, 0),
		ka.box(0.02, 0.1, 0.54):move(0.26, -0.05, 0),
		ka.box(0.54, 0.1, 0.02):move(0, -0.05, -0.26),
		ka.box(0.54, 0.1, 0.02):move(0, -0.05, 0.26),
	})
end })
";

/// The hole is 204 mm wide, and the ring 96 mm high, around its pivot.
const RING: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('ring', {
		ka.box(0.05, 0.096, 0.304):move(-0.127, 0, 0),
		ka.box(0.05, 0.096, 0.304):move(0.127, 0, 0),
		ka.box(0.304, 0.096, 0.05):move(0, 0, -0.127),
		ka.box(0.304, 0.096, 0.05):move(0, 0, 0.127),
	})
end })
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
        ("block.kasset", BLOCK),
        ("shed.kasset", SHED),
        ("gate.kasset", gate),
        ("red_gate.kasset", RED_GATE),
        ("lid.kasset", LID),
        ("ring.kasset", RING),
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
        .zip(found["models"][0]["findings"].as_array().unwrap())
        .map(|([kind, place, message], it)| [kind, place, without_command(&message, it)])
        .collect()
}

/// What is met ends with the command that says it is right so, of the piece that meets it: it is left out.
#[track_caller]
fn without_command(message: &str, finding: &Value) -> String {
    let kinds = [
        "goes_through",
        "touches_nothing",
        "in_the_way",
        "out_of_motion",
    ];
    let is_met = kinds.contains(&&*word_of(finding, "kind"));
    let Some((what, command)) = message.split_once(". If it is right so: ") else {
        assert!(!is_met, "{message}");
        return message.to_owned();
    };
    assert!(is_met, "{message}");
    let piece = word_of(finding, "object");
    let start = format!("ka place yard.kasset {piece} --meant ");
    assert!(command.starts_with(&start), "{message}");
    let word = &command[start.len()..];
    // As a shell takes it.
    let word = word.strip_prefix('\'').and_then(|it| it.strip_suffix('\''));
    let word = word.unwrap_or(&command[start.len()..]);
    let expected = match word {
        "air" => what.contains(" touches nothing: "),
        word => what.contains(&format!(" {word:?}")),
    };
    assert!(expected, "{message}");
    what.to_owned()
}

fn word_of(finding: &Value, name: &str) -> String {
    finding[name].as_str().unwrap_or_default().to_owned()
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
    // The same crate, once a hand touched it: it is where the script put it.
    let table = "[[placed]]\nkey = \"yard/crate_2\"\nturn = 0\n";
    assert_said(table, &[]);
}

/// The script sinks a crate in the floor of the shed by 10 mm and another in the slab, puts one in the wall and one
/// over nothing. A lid is as much in the slab.
const SUNK_YARD: &str = "\
local crate, shed = require('./crate.kasset'), require('./shed.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {
		ka.part('slab', { ka.box(12, 0.1, 12):move(0, -0.05, 0) }),
		ka.part('wall', { ka.box(4, 2, 0.2):move(0, 1, 0) }),
		shed:make():move(0, 0, -3),
		crate:make():move(0, 0.09, -3):named('in_shed'),
		crate:make():move(-3, -0.01, 2):named('on_slab'),
		crate:make():move(1, 0, 0.11):named('in_wall'),
		crate:make():move(4, 1, 4):named('hung'),
	})
end })
";

/// A table for each piece, with what it says.
fn tables(pieces: &[(&str, &str)]) -> String {
    let tables = pieces
        .iter()
        .map(|(name, does)| format!("[[placed]]\nkey = \"yard/{name}\"\n{does}\n"));
    tables.collect()
}

#[track_caller]
fn assert_said_of_sunk(pieces: &[(&str, &str)], expected: &[[&str; 3]]) {
    let found = said_of(SUNK_YARD, GATE, &tables(pieces));
    assert_eq!(found, expected, "{pieces:?}");
}

#[test]
fn what_the_script_does_already_is_not_said() {
    let pieces = ["in_shed", "on_slab", "in_wall", "hung"];
    assert_said_of_sunk(&pieces.map(|name| (name, "turn = 0")), &[]);
}

#[test]
fn a_piece_that_is_turned_or_pushed_keeps_what_its_script_does() {
    let pieces = [
        ("in_shed", "at = [0.3, 0.09, -3.1]"),
        ("on_slab", "at = [-3, -0.01, 3]\nturn = 30"),
        ("in_wall", "at = [0.5, 0, 0.11]"),
        ("hung", "at = [3, 1, 4]\nturn = 20"),
    ];
    assert_said_of_sunk(&pieces, &[]);
    // 4 mm deeper is what counts as touching, and so is as much higher.
    let pieces = [
        ("on_slab", "at = [-3, -0.014, 2]"),
        ("hung", "at = [4, 1.004, 4]"),
    ];
    assert_said_of_sunk(&pieces, &[]);
}

#[test]
fn a_piece_that_is_deeper_or_higher_than_its_script_has_it_is_said() {
    let through = |what: &str| ["goes_through".to_owned(), PLACE.to_owned(), what.to_owned()];
    let said = |name: &str, at: &str| {
        let at = format!("at = {at}");
        said_of(SUNK_YARD, GATE, &tables(&[(name, at.as_str())]))
    };
    let what = "in_shed goes through \"yard/shed\" by 50 mm";
    assert_eq!(said("in_shed", "[0, 0.05, -3]"), [through(what)]);
    // As sunk, and 50 mm in a side of it.
    let what = "in_shed goes through \"yard/shed\" by 51 mm";
    assert_eq!(said("in_shed", "[0.7, 0.09, -3]"), [through(what)]);
    let what = "on_slab goes through \"yard/slab\" by 30 mm";
    assert_eq!(said("on_slab", "[-3, -0.03, 2]"), [through(what)]);
    // Something else than what its script has it in.
    let what = "on_slab goes through \"yard/wall\" by 240 mm";
    assert_eq!(said("on_slab", "[-1, -0.01, 0.11]"), [through(what)]);
    let what = "hung touches nothing: 1,200 mm over \"yard/slab\"";
    let expected = [["touches_nothing", PLACE, what]];
    assert_eq!(said("hung", "[4, 1.2, 4]"), expected);
}

#[test]
fn a_piece_that_loses_what_held_it_is_said() {
    // Neither of the two is where its script puts it with the other.
    let yard = yard_with("crate:make():move(-5, 0.5, -5):named('crate_2'),");
    let pieces = [("crate_1", "at = [0, 0, 0]"), ("crate_2", "turn = 0")];
    let what = "crate_2 touches nothing: 500 mm over \"yard/slab\"";
    let place = "yard.placed.toml:6";
    let expected = [["touches_nothing", place, what]];
    assert_eq!(said_of(&yard, GATE, &tables(&pieces)), expected);
    // Both went together.
    let pieces = [
        ("crate_1", "at = [0, 0, 0]"),
        ("crate_2", "at = [0, 0.5, 0]"),
    ];
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(&yard, GATE, &tables(&pieces)), none);
}

#[test]
fn one_more_piece_that_is_as_deep_as_those_of_the_script_is_not_said() {
    let more = |at: &str| {
        let does = format!("model = \"./crate.kasset\"\nat = {at}");
        said_of(SUNK_YARD, GATE, &tables(&[("more", does.as_str())]))
    };
    let none: [[&str; 3]; 0] = [];
    assert_eq!(more("[3, -0.01, 3]"), none);
    let what = "more goes through \"yard/slab\" by 30 mm";
    assert_eq!(more("[3, -0.03, 3]"), [["goes_through", PLACE, what]]);
    // No crate of the script is in a crate.
    let what = "more goes through \"yard/on_slab\" by 500 mm";
    assert_eq!(more("[-3, -0.01, 2]"), [["goes_through", PLACE, what]]);
    // Its script leaves none where it hangs: a hand put it there.
    let what = "more touches nothing: 1,000 mm over \"yard/slab\"";
    assert_eq!(more("[-4, 1, 4]"), [["touches_nothing", PLACE, what]]);
}

#[test]
fn a_crate_that_its_script_puts_in_the_way_is_not_said() {
    let yard = yard_with("gate:make(), crate:make():move(1, 0, 1):named('crate_2'),");
    let with = |pieces: &[(&str, &str)]| said_of(&yard, GATE, &tables(pieces));
    let none: [[&str; 3]; 0] = [];
    assert_eq!(with(&[("crate_2", "turn = 0")]), none);
    // The word for it is of use all the same.
    let meant = "turn = 0\nmeant = [\"yard/gate/leaf\"]";
    assert_eq!(with(&[("crate_2", meant)]), none);
    // Once the gate is elsewhere, it is a hand that has the crate in its way.
    let what = "crate_2 is in the way of \"yard/gate/leaf\", from ";
    let found = with(&[("crate_2", "turn = 0"), ("gate", "at = [0.2, 0, 0]")]);
    let [[kind, place, said]] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!([kind.as_str(), place.as_str()], ["in_the_way", PLACE]);
    assert!(said.starts_with(what), "{said}");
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

#[test]
fn a_lid_that_fits_its_crate_goes_through_nothing() {
    let lid = |at: &str| {
        let table = "[[placed]]\nkey = \"yard/lid\"\nmodel = \"./lid.kasset\"\n";
        said_of(&yard_with(""), GATE, &format!("{table}at = {at}\n"))
    };
    let none: [[&str; 3]; 0] = [];
    assert_eq!(lid("[-5, 0.5, -5]"), none);
    // Aside, one of its sides is in the crate.
    let what = "lid goes through \"yard/crate_1\" by 20 mm";
    assert_eq!(lid("[-4.98, 0.5, -5]"), [["goes_through", PLACE, what]]);
}

#[test]
fn a_ring_that_is_free_between_two_flanges_goes_through_nothing() {
    // 2 mm are free on each side of the post, and under each flange.
    let spool = "\
ka.part('spool', {
			ka.box(0.4, 0.05, 0.4):move(0, 0.025, 0),
			ka.box(0.2, 0.1, 0.2):move(0, 0.1, 0),
			ka.box(0.4, 0.05, 0.4):move(0, 0.175, 0),
		}),";
    let table = "[[placed]]\nkey = \"yard/ring\"\nmodel = \"./ring.kasset\"\nat = [0, 0.1, 0]\n";
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(&yard_with(spool), GATE, table), none);
}

#[test]
fn what_was_said_by_as_much_still_is() {
    let through = |what: &str| format!("crate_1 goes through {what}");
    let wall = through("\"yard/wall\" by 8 mm");
    assert_said(&put("[-1, 0, 0.342]"), &[["goes_through", PLACE, &wall]]);
    let slab = through("\"yard/slab\" by 250 mm");
    assert_said(&put("[-2, -0.25, 2]"), &[["goes_through", PLACE, &slab]]);
    let same = through("\"yard/crate_2\" by 500 mm");
    let two = "crate:make():move(3, 0, 3):named('crate_2'),";
    assert_said_with(two, "[3, 0, 3]", &[["goes_through", PLACE, &same]]);
}

/// It stands on y = 0, 600 mm each way.
const BLOCK: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('block', { ka.box(0.6, 0.6, 0.6):move(0, 0.3, 0) })
end })
";

/// What is said of these pieces in a yard that has no ground but these things.
fn said_of_blocks(things: &str, pieces: &[(&str, &str)]) -> Vec<String> {
    let yard = format!(
        "\
local block = require('./block.kasset')
return ka.model({{ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {{ {things} }})
end }})
"
    );
    let said = said_of(&yard, GATE, &tables(pieces));
    said.into_iter().map(|[_, _, what]| what).collect()
}

const TWO_BLOCKS: &str = "block:make():named('low'), block:make():move(2, 0, 0):named('other')";

#[track_caller]
fn assert_other(things: &str, at: &str, expected: &[&str]) {
    let at = format!("at = {at}");
    let said = said_of_blocks(things, &[("other", at.as_str())]);
    assert_eq!(said, expected, "{at}");
}

#[test]
fn a_piece_on_the_ground_touches_it() {
    let beside = "other touches nothing: 1,800 mm beside \"yard/low\"";
    for height in ["0", "0.004", "-0.004"] {
        assert_other(TWO_BLOCKS, &format!("[2.4, {height}, 0]"), &[]);
    }
    let over = "other touches nothing: 6 mm over the ground";
    assert_other(TWO_BLOCKS, "[2.4, 0.006, 0]", &[over]);
    // That it is under the ground is not said.
    assert_other(TWO_BLOCKS, "[2.4, -0.006, 0]", &[beside]);
    // To say that it is right in the air is then of no use.
    let meant = "at = [2.4, 0, 0]\nmeant = [\"air\"]";
    let what = "`meant` says \"air\", and other touches something: it changes nothing";
    assert_eq!(said_of_blocks(TWO_BLOCKS, &[("other", meant)]), [what]);
}

#[test]
fn a_piece_beside_a_quay_stands_on_the_ground() {
    // Its top is at 2 m, and nothing is under it.
    let quay = "ka.part('quay', { ka.box(4, 0.1, 4):move(0, 1.95, 0) }),
		block:make():move(0, 2, 0):named('other')";
    assert_other(quay, "[4, 0, 0]", &[]);
    // As low as the quay goes, where the window lets it fall.
    assert_other(quay, "[4, 1.9, 0]", &[]);
    let what = "other touches nothing: 1,000 mm over the ground";
    assert_other(quay, "[4, 1, 0]", &[what]);
}

#[test]
fn a_piece_beside_a_pit_stands_as_low_as_the_pit_goes() {
    let pit = "ka.part('pit', { ka.box(4, 0.1, 4):move(0, -1.05, 0) }),
		block:make():move(0, -1, 0):named('other')";
    for height in ["0", "-1.1"] {
        assert_other(pit, &format!("[4, {height}, 0]"), &[]);
    }
    let what = "other touches nothing: 500 mm over the ground";
    assert_other(pit, "[4, -0.6, 0]", &[what]);
}

#[test]
fn a_pile_whose_lower_piece_is_on_the_ground_hangs_nowhere() {
    let pile = "block:make():named('low'), block:make():move(0, 0.6, 0):named('other')";
    let pieces = [("low", "at = [1, 0, 0]"), ("other", "at = [1, 0.6, 0]")];
    assert!(said_of_blocks(pile, &pieces).is_empty());
}

#[test]
fn a_piece_that_is_far_under_all_the_rest_does_not_stand_on_itself() {
    let what = "touches nothing: 1,400 mm beside \"yard/low\" and 2,400 mm under it";
    assert_other(TWO_BLOCKS, "[2, -3, 0]", &[&format!("other {what}")]);
    // Nor does one more, that no script places.
    let more = "model = \"./block.kasset\"\nat = [2, -3, 0]";
    let low = "block:make():named('low')";
    let said = said_of_blocks(low, &[("more", more)]);
    assert_eq!(said, [format!("more {what}")]);
}

#[test]
fn over_and_under_are_said_of_what_is_over_or_under() {
    let said = |at: &str, what: &str| {
        let what = format!("other touches nothing: {what}");
        assert_other(TWO_BLOCKS, at, &[&what]);
    };
    // Some of it is over some of the other one, or under.
    said("[0.4, 1, 0]", "400 mm over \"yard/low\"");
    said("[0.4, -1, 0]", "400 mm under \"yard/low\"");
    // None is: the slanted length is 500 mm, and lowers it into the ground.
    let both = "300 mm beside \"yard/low\" and 400 mm over it";
    said("[0.9, 1, 0]", both);
    said("[0.7, 0.3, 0]", "100 mm beside \"yard/low\"");
    // The ground is nearer than any other piece.
    said("[2.4, 0.3, 0]", "300 mm over the ground");
}

#[test]
fn a_crate_that_hangs_by_a_side_of_a_shed_is_said_with_how_high() {
    // The side is 50 mm away, and the floor 400 mm lower.
    let what = "crate_1 touches nothing: 400 mm over \"yard/shed\"";
    assert_said(&put("[0.6, 0.5, -3]"), &[["touches_nothing", PLACE, what]]);
}

#[test]
fn what_is_under_a_piece_is_said_before_the_ground() {
    // It is 50 mm lower than y = 0.
    let deck = "ka.part('deck', { ka.box(4, 0.1, 4):move(0, -0.1, 0) }),
		block:make():move(0, -0.05, 0):named('other')";
    let what = "other touches nothing: 850 mm over \"yard/deck\"";
    assert_other(deck, "[1, 0.8, 0]", &[what]);
}

/// The gate, with a post that does not move.
fn gate_with_post() -> String {
    let post = "ka.box(0.1, 1.2, 0.2):move(-0.05, 0.6, 0), leaf:turn";
    GATE.replacen("leaf:turn", post, 1)
}

#[test]
fn a_crate_in_the_post_of_a_gate_is_in_the_way_of_its_leaf_too() {
    let (yard, gate) = (yard_with("gate:make(),"), gate_with_post());
    let at = put("[0.24, 0, 0.34]");
    let post = "crate_1 goes through \"yard/gate\" by 10 mm";
    let post = ["goes_through", PLACE, post];
    let leaf = "crate_1 is in the way of \"yard/gate/leaf\", from 0.1 s of open";
    let leaf = ["in_the_way", PLACE, leaf];
    assert_eq!(said_of(&yard, &gate, &at), [post, leaf]);
    // The post alone is meant.
    let meant = format!("{at}meant = [\"yard/gate\"]\n");
    assert_eq!(said_of(&yard, &gate, &meant), [leaf]);
    let both = format!("{at}meant = [\"yard/gate\", \"yard/gate/leaf\"]\n");
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(&yard, &gate, &both), none);
}

#[test]
fn a_path_beside_the_one_that_is_met_is_said_with_it() {
    let yard = yard_with("gate:make(),");
    let meant = format!("{}meant = [\"yard/gate\"]\n", put("[1, 0, 1]"));
    let what = "`meant` names \"yard/gate\", and crate_1 meets \"yard/gate/leaf\": it changes nothing, as \
                only the path that is met does";
    let expected = [IN_THE_WAY, ["not_read", PLACE, what]];
    assert_eq!(said_of(&yard, GATE, &meant), expected);
}

#[test]
fn a_gate_that_is_given_back_by_another_model_moves_as_it_does() {
    let yard = yard_with("gate:make(),").replacen("./gate.kasset", "./red_gate.kasset", 1);
    let with = |at: &str| said_of(&yard, GATE, &put(at));
    // That model gives it in a mirror: along -X, it opens towards +Z.
    assert_eq!(with("[-1, 0, 1]"), [IN_THE_WAY]);
    let none: [[&str; 3]; 0] = [];
    assert_eq!(with("[-1, 0, -1]"), none);
}

#[test]
fn a_part_that_moves_in_a_part_that_moves_is_followed() {
    // The arm turns as the leaf does, and what slides along it comes 2 m out of it meanwhile.
    let gate = GATE.replacen(
        "local leaf = ka.part('leaf', { ka.box(2, 1, 0.1):move(1, 0.5, 0) })",
        "local slide = ka.part('slide', { ka.box(1, 0.2, 0.1):move(0.5, 0.3, 0) })
		local leaf = ka.part('arm', {
			ka.box(1, 0.2, 0.1):move(0.5, 0.3, 0),
			slide:move(s.open / 45, 0, 0),
		})",
        1,
    );
    let yard = yard_with("gate:make(),");
    // Out of the reach of the arm, and away from the way of a slide that would not turn.
    let what = "crate_1 is in the way of \"yard/gate/arm/slide\", from 1.1 s of open";
    let expected = [["in_the_way", PLACE, what]];
    assert_eq!(said_of(&yard, &gate, &put("[1, 0, 2]")), expected);
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(&yard, &gate, &put("[1, 0, -2]")), none);
}

#[test]
fn a_gate_moves_with_the_settings_that_it_is_placed_with() {
    let gate = GATE.replacen(
        "settings = {",
        "settings = { ka.number('way', 1, { min = -1, max = 1 }),",
        1,
    );
    let gate = gate.replacen("-s.open)", "-s.open * s.way)", 1);
    let gates = "gate:make():move(0, 0, -5):named('other'), gate:make({ way = -1 }),";
    let yard = yard_with(gates);
    // The first one opens towards +Z, and this one towards -Z.
    assert_eq!(said_of(&yard, &gate, &put("[1, 0, -1]")), [IN_THE_WAY]);
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(&yard, &gate, &put("[1, 0, 1]")), none);
}

#[test]
fn a_gate_that_is_not_the_same_alone_is_said() {
    // What comes before it in the yard takes the first number of chance.
    let gate = GATE.replacen("-s.open)", "-s.open):move(math.random(), 0, 0)", 1);
    let post = "ka.part('post', { ka.box(math.random(), 1, 1):move(5, 0.5, 5) }), gate:make(),";
    let what = "the movements of \"yard/gate\" are not looked at: made alone, its parts are not those \
                that are placed here";
    let expected = [["not_tried", "", what]];
    assert_eq!(
        said_of(&yard_with(post), &gate, &put("[1, 0, 1]")),
        expected
    );
}

#[test]
fn what_one_of_two_pieces_means_is_enough() {
    let none: [[&str; 3]; 0] = [];
    let with = |yard: &str, crate_at: &str, other: &str, [one, two]: [&str; 2]| {
        let meant = |path: &str| match path {
            "" => String::new(),
            path => format!("meant = [\"{path}\"]\n"),
        };
        let first = format!("{}{}", put(crate_at), meant(one));
        let second = format!("[[placed]]\nkey = \"{other}\"\nturn = 0\n{}", meant(two));
        said_of(yard, GATE, &format!("{first}\n{second}"))
    };
    // At rest.
    let yard = yard_with("crate:make():move(3, 0, 3):named('crate_2'),");
    let crates = |meant| with(&yard, "[3.2, 0, 3]", "yard/crate_2", meant);
    let what = "crate_1 goes through \"yard/crate_2\" by 300 mm";
    assert_eq!(crates(["", ""]), [["goes_through", PLACE, what]]);
    assert_eq!(crates(["yard/crate_2", ""]), none);
    assert_eq!(crates(["", "yard/crate_1"]), none);
    // On the way.
    let yard = yard_with("gate:make(),");
    let gates = |meant| with(&yard, "[1, 0, 1]", "yard/gate", meant);
    assert_eq!(gates(["", ""]), [IN_THE_WAY]);
    assert_eq!(gates(["yard/gate/leaf", ""]), none);
    assert_eq!(gates(["", "yard/crate_1"]), none);
}

#[test]
fn the_second_gate_of_one_name_is_meant_by_its_path() {
    let yard = yard_with("gate:make(), gate:make():move(0, 0, 3),");
    let with = |path: &str| {
        let meant = format!("meant = [\"{path}\"]\n");
        let mut said = said_of(&yard, GATE, &format!("{}{meant}", put("[1, 0, 4]")));
        // That they have one name is said too.
        said.retain(|it| it[0] != "same_name");
        said
    };
    let none: [[&str; 3]; 0] = [];
    assert_eq!(with("yard/gate#2/leaf"), none);
    let second = "crate_1 is in the way of \"yard/gate#2/leaf\", from 0.6 s of open";
    let what = "`meant` names \"yard/gate/leaf\", which crate_1 neither goes through nor is in the way of: it \
                changes nothing";
    let expected = [["in_the_way", PLACE, second], ["not_read", PLACE, what]];
    assert_eq!(with("yard/gate/leaf"), expected);
}

#[test]
fn what_is_meant_does_not_hide_what_comes_after_it() {
    // A second leaf, 30 degrees behind the first.
    let second = "ka.part('second', { ka.box(2, 1, 0.1):move(1, 0.5, 0) }):turn('y', 30 - s.open)";
    let gate = GATE.replacen("leaf:turn", &format!("{second}, leaf:turn"), 1);
    let yard = yard_with("gate:make(),");
    let at = put("[1, 0, 1]");
    assert_eq!(said_of(&yard, &gate, &at), [IN_THE_WAY]);
    let meant = format!("{at}meant = [\"yard/gate/leaf\"]\n");
    let what = "crate_1 is in the way of \"yard/gate/second\", from 1.2 s of open";
    let expected = [["in_the_way", PLACE, what]];
    assert_eq!(said_of(&yard, &gate, &meant), expected);
}

#[test]
fn two_movements_of_one_name_are_told_apart() {
    // The yard opens its gate, which opens by itself too.
    let yard = "\
local crate, gate = require('./crate.kasset'), require('./gate.kasset')
return ka.model({
	version = 1,
	placed = './yard.placed.toml',
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1.8 }) },
	make = function(s)
		return ka.part('yard', {
			ka.part('slab', { ka.box(12, 0.1, 12):move(0, -0.05, 0) }),
			crate:make():move(-5, 0, -5):named('crate_1'),
			gate:make({ open = s.open }),
		})
	end,
})
";
    let of = |whose: &str| format!("{}, a movement of \"{whose}\"", IN_THE_WAY[2]);
    let (yards, gates) = (of("yard"), of("yard/gate"));
    let expected = [&yards, &gates].map(|what| ["in_the_way", PLACE, what.as_str()]);
    assert_eq!(said_of(yard, GATE, &put("[1, 0, 1]")), expected);
}

/// So many crates that the script pushes together, 2 m from each other.
fn pushed(count: usize) -> String {
    format!(
        "\
local crate = require('./crate.kasset')
return ka.model({{
	version = 1,
	placed = './yard.placed.toml',
	settings = {{ ka.length('roll', 0, {{ min = 0, max = 4 }}) }},
	motions = {{ ka.motion('push', 'roll', 0, 4, {{ seconds = 2 }}) }},
	make = function(s)
		local things = {{ ka.part('slab', {{ ka.box(12, 0.1, 12):move(0, -0.05, 0) }}) }}
		for i = 1, {count} do
			table.insert(things, crate:make():move(s.roll - 3, 0, 2 * i - 4):named('crate_' .. i))
		end
		return ka.part('yard', things)
	end,
}})
"
    )
}

const OUT_OF_PUSH: [&str; 3] = [
    "out_of_motion",
    PLACE,
    "crate_1 is placed by hand and does not go along the movement \"push\" any more: the script moves it",
];

#[test]
fn a_piece_put_out_of_a_movement_is_said() {
    let (yard, at) = (pushed(2), put("[-3, 0, -1.5]"));
    assert_eq!(said_of(&yard, GATE, &at), [OUT_OF_PUSH]);
    let none: [[&str; 3]; 0] = [];
    // A person may want it.
    let meant = format!("{at}meant = [\"push\"]\n");
    assert_eq!(said_of(&yard, GATE, &meant), none);
    // One that is only turned still goes with its script.
    let turned = put("[0, 0, 0]").replace("at = [0, 0, 0]", "turn = 20");
    assert_eq!(said_of(&yard, GATE, &turned), none);
    let what = "`meant` names the movement \"push\", which crate_1 goes along: it changes nothing";
    let meant = format!("{turned}meant = [\"push\"]\n");
    assert_eq!(said_of(&yard, GATE, &meant), [["not_read", PLACE, what]]);
}

/// A yard whose setting `roll` places one crate so.
fn rolled(place: &str) -> String {
    format!(
        "\
local crate = require('./crate.kasset')
return ka.model({{
	version = 1,
	placed = './yard.placed.toml',
	settings = {{ ka.angle('roll', 0, {{ min = 0, max = 90 }}) }},
	motions = {{ ka.motion('push', 'roll', 0, 90, {{ seconds = 2 }}) }},
	make = function(s)
		return ka.part('yard', {{
			ka.part('slab', {{ ka.box(90, 0.1, 12):move(0, -0.05, 0) }}),
			crate:make(){place}:named('crate_1'),
		}})
	end,
}})
"
    )
}

#[test]
fn a_crate_on_a_turntable_that_a_hand_put_is_said() {
    // It still turns there, and does not go around any more.
    let yard = rolled(":move(2, 0, 0):turn('y', s.roll)");
    assert_eq!(said_of(&yard, GATE, &put("[-3, 0, -1.5]")), [OUT_OF_PUSH]);
}

#[test]
fn a_door_that_only_turns_on_its_hinge_is_not_said() {
    let yard = rolled(":turn('y', s.roll):move(2, 0, 0)");
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(&yard, GATE, &put("[-3, 0, -1.5]")), none);
}

#[test]
fn a_far_piece_whose_place_is_computed_and_does_not_change_is_not_said() {
    // Its place comes from the setting, and what changes in it is less than a hand can write.
    let yard = rolled(":turn('y', s.roll):move(40 + s.roll / 9e6, 0, 0)");
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(&yard, GATE, &put("[-3, 0, -1.5]")), none);
}

#[test]
fn a_movement_whose_only_piece_was_put_by_hand_says_why_it_moves_nothing() {
    let what = "the movement push moves nothing that is written, as crate_1 is placed by hand: no part changes \
                its place with roll";
    let expected = [OUT_OF_PUSH, ["moves_nothing", "", what]];
    assert_eq!(said_of(&pushed(1), GATE, &put("[-3, 0, -1.5]")), expected);
}

#[test]
fn inspect_says_the_piece_that_a_movement_lost() {
    let folder = folder(&pushed(2), GATE, &put("[-3, 0, -1.5]"));
    let args = ["inspect", "yard.kasset", "--motions", "--json"];
    let output = run(folder.path(), &args[..]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let parts = &found["motions"][0]["noted"]["parts"];
    assert_eq!(parts, &serde_json::json!(["yard/crate_2"]));
    let findings = found["findings"].as_array().unwrap().iter();
    let mut lost = findings.filter(|it| it["kind"] == OUT_OF_PUSH[0]);
    let lost = lost.next().expect("it is said");
    assert_eq!(lost["place"], PLACE);
    assert_eq!(lost["object"], "yard/crate_1");
    assert_eq!(lost["message"], OUT_OF_PUSH[2]);
}

/// The same two crates, of which the movement pushes the first alone.
fn first_pushed() -> String {
    pushed(2).replace("move(s.roll - 3,", "move((i == 1 and s.roll or 0) - 3,")
}

/// `ka place` in a folder, which is done.
fn placed(folder: &TempDir, args: &[&str]) -> String {
    let args = [&["place", "yard.kasset"][..], args].concat();
    let output = run(folder.path(), &args[..]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    text(&output.stdout)
}

/// The kinds of what `ka validate` says of a piece.
fn validated(folder: &TempDir, key: &str) -> Vec<String> {
    let output = run(folder.path(), &["validate", "yard.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let of_key = findings.filter(|it| it["object"] == key);
    of_key
        .map(|it| it["kind"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_piece_that_no_movement_moves_is_moved_without_a_word() {
    let folder = folder(&first_pushed(), GATE, "");
    let said = placed(&folder, &["yard/crate_2", "--by", "0,0,0.5"]);
    assert!(!said.contains("movement"), "{said}");
    assert!(validated(&folder, "yard/crate_2").is_empty());
}

#[test]
fn a_copy_of_what_no_movement_moves_says_nothing() {
    let folder = folder(&first_pushed(), GATE, "");
    let said = placed(&folder, &["yard/crate_2", "--by", "0,0,1", "--repeat", "2"]);
    assert!(!said.contains("go along"), "{said}");
}

#[test]
fn a_piece_that_a_movement_moves_is_left_to_validate() {
    // To know it takes a run of the script at each moment, which `ka validate` does, and not the gesture.
    let folder = folder(&pushed(2), GATE, "");
    let said = placed(&folder, &["yard/crate_1", "--by", "0,0,0.5"]);
    assert!(!said.contains("movement"), "{said}");
    assert_eq!(validated(&folder, "yard/crate_1"), [OUT_OF_PUSH[0]]);
    // What the warning says is taken.
    let said = placed(&folder, &["yard/crate_1", "--meant", "push"]);
    let what = "yard.placed.toml: yard/crate_1 may not go along the movement \"push\"\n";
    assert!(said.contains(what), "{said}");
    let places = fs::read_to_string(folder.path().join("yard.placed.toml")).unwrap();
    assert!(places.contains("meant = [\"push\"]"), "{places}");
    assert!(validated(&folder, "yard/crate_1").is_empty());
}

/// A frame of two posts, and a leaf between them that a setting lifts.
const DOOR: &str = "\
return ka.model({ version = 1, settings = { ka.switch('leaf', true), ka.length('lift', 0, { min = 0, max = 2 }) }, make = function(s)
	local t = { ka.part('frame', { ka.box(0.4, 2.2, 0.4):move(-1.3, 1.1, 0), ka.box(0.4, 2.2, 0.4):move(1.3, 1.1, 0) }) }
	if s.leaf then table.insert(t, ka.part('leaf', { ka.box(2, 2, 0.05):move(0, 1 + s.lift, 0) })) end
	return ka.part('door', t)
end })
";

/// The walls of the yard on each side of the door, and over it.
const WALLS: &str = "ka.box(3, 3, 0.4):move(-2.7, 1.5, 0), ka.box(3, 3, 0.4):move(2.7, 1.5, 0), ka.box(2.4, 0.8, 0.4):move(0, 2.6, 0)";

/// A yard with these boxes as its wall and the door, a variant of the door, and nothing placed by hand yet. With
/// [`WALLS`], its script puts the posts of the door 300 mm into the wall on each side, and 400 mm through it.
fn door_yard(wall: &str) -> TempDir {
    let folder = TempDir::new().unwrap();
    let variants = folder.path().join("kassets/variants");
    fs::create_dir_all(&variants).unwrap();
    let open = "version = 1\nname = \"Open\"\nmodel = \"door.kasset\"\n\n[settings]\nlift = 1\n";
    fs::write(variants.join("open-2k4p.toml"), open).unwrap();
    let yard = format!(
        "\
local door = require('./door.kasset')
return ka.model({{ version = 1, placed = './yard.placed.toml', make = function()
	local wall = ka.part('wall', {{ {wall} }})
	return ka.part('yard', {{ wall, door:make({{ leaf = false }}):named('door_1') }})
end }})
"
    );
    for (name, content) in [
        ("kassets.toml", ""),
        ("door.kasset", DOOR),
        ("yard.kasset", yard.as_str()),
        ("yard.placed.toml", "version = 1\n"),
    ] {
        fs::write(folder.path().join(name), content).unwrap();
    }
    folder
}

/// What `ka place` does to the door, then what `ka validate` says of the yard.
fn said_of_door(folder: &TempDir, more: &[&str]) -> Vec<String> {
    let args = [&["place", "yard.kasset", "yard/door_1"][..], more].concat();
    let output = run(folder.path(), &args[..]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let output = run(folder.path(), &["validate", "yard.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    findings.map(|it| word_of(it, "message")).collect()
}

#[test]
fn a_piece_whose_settings_are_kept_is_not_told_what_its_script_does() {
    let folder = door_yard(WALLS);
    assert!(said_of_door(&folder, &["--setting", "lift=1"]).is_empty());
    // What a setting alone adds is not said: the leaf that it brings, lifted into the wall over the door, is as deep
    // there where the script puts the door, made so.
    assert!(said_of_door(&folder, &["--setting", "leaf=true"]).is_empty());
}

#[test]
fn a_piece_whose_variant_alone_is_kept_is_not_told_what_its_script_does() {
    let folder = door_yard(WALLS);
    assert!(said_of_door(&folder, &["--variant", "open-2k4p"]).is_empty());
}

#[test]
fn a_piece_whose_settings_are_kept_is_told_what_its_move_adds() {
    // A wall on one side alone: the left post is 300 mm in it along X, less than through it.
    let folder = door_yard("ka.box(3, 3, 0.4):move(-2.7, 1.5, 0)");
    let without = said_of_door(&folder, &["--setting", "lift=1"]);
    assert!(without.is_empty(), "{without:?}");
    let more = ["--at", "-0.02,0,0", "--setting", "lift=1"];
    let said = said_of_door(&folder, &more);
    let what = "door_1 goes through \"yard/wall\" by 320 mm";
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with(what), "{said:?}");
}

/// A lintel, in the place of the gate.
const LINTEL: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('lintel', { ka.box(2.4, 0.6, 0.4):move(0, 0.3, 0) })
end })
";

/// A gate whose leaf goes up by 2 m in 2 s, under a [lintel](LINTEL) 500 mm over it, and a door that slides by
/// 2 m in 2 s, 3 m behind it.
const LIFTED: &str = "\
local crate = require('./crate.kasset')
local lintel = require('./gate.kasset')
return ka.model({
	version = 1,
	placed = './yard.placed.toml',
	settings = {
		ka.length('lift', 0, { min = 0, max = 2 }),
		ka.length('slide', 0, { min = 0, max = 2 }),
	},
	motions = {
		ka.motion('lift', 'lift', 0, 2, { seconds = 2 }),
		ka.motion('slide', 'slide', 0, 2, { seconds = 2 }),
	},
	make = function(s)
		return ka.part('yard', {
			ka.part('slab', { ka.box(12, 0.1, 12):move(0, -0.05, 0) }),
			ka.part('gate', { ka.part('leaf', { ka.box(2, 2, 0.05):move(0, 1, 0) }):move(0, s.lift, 0) }),
			lintel:make():move(0, 2.5, 0),
			ka.part('door', { ka.box(2, 2, 0.05):move(0, 1, 0) }):move(s.slide, 0, 3),
			crate:make():move(-5, 0, -5):named('crate_1'),
		})
	end,
})
";

/// What is said of the lintel put there.
fn said_of_lintel(at: &str) -> Vec<[String; 3]> {
    let at = format!("at = {at}");
    said_of(LIFTED, LINTEL, &tables(&[("lintel", at.as_str())]))
}

#[test]
fn a_piece_that_its_script_puts_in_the_way_is_not_said_once_barely_moved() {
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of_lintel("[0, 2.5, 0]"), none);
    for at in [
        "[0.002, 2.5, 0]",
        "[-0.002, 2.5, 0]",
        "[0, 2.502, 0]",
        "[0, 2.498, 0]",
        "[0, 2.5, 0.002]",
        "[0, 2.5, -0.002]",
    ] {
        assert_eq!(said_of_lintel(at), none, "{at}");
    }
}

#[test]
fn a_piece_that_its_script_puts_in_the_way_is_not_said_lowered_by_two_centimetres() {
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of_lintel("[0, 2.48, 0]"), none);
}

#[test]
fn a_piece_that_its_script_puts_in_the_way_is_said_lowered_by_thirty_centimetres() {
    let what = "lintel is in the way of \"yard/gate/leaf\", from 0.2 s of lift";
    let expected = [["in_the_way", PLACE, what]];
    assert_eq!(said_of_lintel("[0, 2.2, 0]"), expected);
}

#[test]
fn a_piece_that_its_script_puts_in_the_way_is_said_in_the_way_of_another_movement() {
    // On the slab, where the door comes at 1.3 s: far from the gate.
    let what = "lintel is in the way of \"yard/door\", from 1.3 s of slide";
    let expected = [["in_the_way", PLACE, what]];
    assert_eq!(said_of_lintel("[3.5, 0, 3]"), expected);
}

#[test]
fn a_piece_that_was_not_in_the_way_and_now_is_is_said() {
    let what = "crate_1 is in the way of \"yard/door\", from 1.4 s of slide";
    let expected = [["in_the_way", PLACE, what]];
    assert_eq!(said_of(LIFTED, LINTEL, &put("[2.6, 0, 3]")), expected);
}

/// A cart whose top is 0.4 m high, over the middle of the slab, that rolls 2 m along X. `things` are beside it, and
/// `riding` in it.
fn carted(things: &str, riding: &str) -> String {
    format!(
        "\
local crate = require('./crate.kasset')
return ka.model({{
	version = 1,
	placed = './yard.placed.toml',
	settings = {{ ka.length('roll', 0, {{ min = 0, max = 2 }}) }},
	motions = {{ ka.motion('roll', 'roll', 0, 2, {{ seconds = 2 }}) }},
	make = function(s)
		return ka.part('yard', {{
			ka.part('slab', {{ ka.box(12, 0.1, 12):move(0, -0.05, 0) }}),
			ka.part('cart', {{ ka.box(1.2, 0.1, 0.8):move(0, 0.35, 0), {riding} }}):move(s.roll, 0, 0),
			{things}
		}})
	end,
}})
"
    )
}

#[test]
fn a_piece_that_stands_on_what_a_movement_takes_away_is_said() {
    let yard = carted("crate:make():move(-5, 0, -5):named('crate_1'),", "");
    let said = said_of(&yard, GATE, &put("[0, 0.4, 0]"));
    let [[kind, place, what]] = &said[..] else {
        panic!("{said:?}");
    };
    assert_eq!((kind.as_str(), place.as_str()), ("out_of_motion", PLACE));
    let start = "crate_1 stands on \"yard/cart\", which the movement \"roll\" takes away from under it from ";
    assert!(what.starts_with(start), "{what}");
    assert!(
        what.ends_with(" s: put it in the model of what carries it"),
        "{what}"
    );

    // A person may want it.
    let meant = format!("{}meant = [\"roll\"]\n", put("[0, 0.4, 0]"));
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(&yard, GATE, &meant), none);
    // On the slab, nothing goes away from under it.
    assert_eq!(said_of(&yard, GATE, &put("[3, 0, 3]")), none);
}

#[test]
fn a_crate_on_a_cart_that_pushes_it_is_said_to_be_left_too() {
    let on_cart = "crate_1 stands on \"yard/cart\", which the movement \"roll\" takes away from under it from ";
    // Its back comes against the crate, and makes the box of the cart higher than its deck.
    let back = "ka.box(0.1, 0.8, 0.8):move(-0.55, 0.8, 0)";
    let yard = carted("crate:make():move(-5, 0, -5):named('crate_1'),", back);
    let said = said_of(&yard, GATE, &put("[0, 0.4, 0]"));
    let kinds: Vec<&str> = said.iter().map(|it| it[0].as_str()).collect();
    assert_eq!(kinds, ["in_the_way", "out_of_motion"], "{said:?}");
    assert!(
        said[0][2].starts_with("crate_1 is in the way of \"yard/cart\""),
        "{said:?}"
    );
    assert!(said[1][2].starts_with(on_cart), "{said:?}");
    // Each has its word.
    let meant = |word: &str| format!("{}meant = [\"{word}\"]\n", put("[0, 0.4, 0]"));
    let said = said_of(&yard, GATE, &meant("yard/cart"));
    assert!(
        said.len() == 1 && said[0][2].starts_with(on_cart),
        "{said:?}"
    );
    let said = said_of(&yard, GATE, &meant("roll"));
    assert!(said.len() == 1 && said[0][0] == "in_the_way", "{said:?}");

    // Sunk in the deck by 32 mm, it goes through the cart, which still carries it.
    let yard = carted("crate:make():move(-5, 0, -5):named('crate_1'),", "");
    let said = said_of(&yard, GATE, &put("[0, 0.368, 0]"));
    let kinds: Vec<&str> = said.iter().map(|it| it[0].as_str()).collect();
    assert_eq!(kinds.first(), Some(&"goes_through"), "{said:?}");
    let left = said.iter().filter(|it| it[0] == "out_of_motion");
    assert!(left.clone().count() == 1, "{said:?}");
    assert!(
        left.clone().all(|it| it[2].starts_with(on_cart)),
        "{said:?}"
    );
}

#[test]
fn a_piece_that_rides_with_its_model_is_not_said() {
    let none: [[&str; 3]; 0] = [];
    // In the cart, a hand moved it, and the cart carries it.
    let yard = carted("", "crate:make():move(0, 0.4, 0):named('crate_2')");
    let moved = "[[placed]]\nkey = \"yard/cart/crate_2\"\nat = [0.2, 0.4, 0]\n";
    assert_eq!(said_of(&yard, GATE, moved), none);
    // The script itself leaves it on the cart, and the hand did not move it.
    let yard = carted("crate:make():move(0, 0.4, 0):named('crate_1'),", "");
    let kept = "[[placed]]\nkey = \"yard/crate_1\"\nturn = 0\n";
    assert_eq!(said_of(&yard, GATE, kept), none);
}

/// A table whose top is 0.4 m high and 3 m wide, that turns by 90 degrees round its middle in 2 s.
const TURNTABLE: &str = "\
local crate = require('./crate.kasset')
return ka.model({
	version = 1,
	placed = './yard.placed.toml',
	settings = { ka.angle('turn', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('turn', 'turn', 0, 90, { seconds = 2 }) },
	make = function(s)
		return ka.part('yard', {
			ka.part('slab', { ka.box(12, 0.1, 12):move(0, -0.05, 0) }),
			ka.part('table', { ka.box(3, 0.1, 3):move(0, 0.35, 0) }):turn('y', s.turn),
			crate:make():move(-5, 0, -5):named('crate_1'),
		})
	end,
})
";

#[test]
fn a_floor_that_turns_under_a_piece_is_said() {
    // It stays under the crate, which does not turn with it.
    let what = "crate_1 stands on \"yard/table\", which the movement \"turn\" moves under it from 0.1 s: put it in \
                the model of what carries it";
    let expected = [["out_of_motion", PLACE, what]];
    assert_eq!(said_of(TURNTABLE, GATE, &put("[1, 0.4, 0]")), expected);
    // In its middle, the point under its foot does not go by.
    let none: [[&str; 3]; 0] = [];
    assert_eq!(said_of(TURNTABLE, GATE, &put("[0, 0.4, 0]")), none);
}
