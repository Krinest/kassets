//! What a hand undoes of what holds two parts, as `docs/fixings.md` says it: at once by `ka place`, then by the
//! commands that look at the assembly and by a build.

#[allow(dead_code)]
mod common;

use std::fs;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, run, text};

const ON: &str = "[modules]\ndestruction = true\n";
const OFF: &str = "[modules]\ndestruction = false\n";

const CRATE: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(1, 1, 1):move(0, 0.5, 0) })
end })
";

/// A crate that is strapped to a post, and a cord from it to a pole.
const YARD: &str = "\
local crate = require('./crate.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {
		crate:make():named('crate_1'),
		crate:make():move(0, 0, 4):named('crate_2'),
		ka.part('post', { ka.box(0.1, 1, 0.1) }):move(0.55, 0.5, 0),
		ka.part('pole', { ka.box(0.1, 2, 0.1) }):move(-3.05, 1, 0),
		ka.part('cord', { ka.rope({ { -0.5, 0.9, 0 }, { -3, 0.9, 0 } }, { width = 0.01 }) }),
		ka.point('strap'):move(0.5, 0.5, 0):holds('crate_1', 'post'),
		ka.point('start'):move(-0.5, 0.9, 0):holds('crate_1', 'cord'),
		ka.point('end'):move(-3, 0.9, 0):holds('pole', 'cord'),
	})
end })
";

const STRAP: &str = "the fixing \"strap\" is left out: a hand took \"crate_1\" away";
const START: &str = "the fixing \"start\" is left out: a hand took \"crate_1\" away";

/// A crane whose cable holds a post by its free end, which is the only rope of the yard.
const CRANE: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('crane', {
		ka.part('arm', { ka.box(0.2, 0.2, 2):move(0, 5.1, 0) }),
		ka.part('cable', { ka.rope({ { 0, 5, 0 }, { 0, 1, 0 } }, { width = 0.02 }) }),
		ka.point('top'):move(0, 5, 0):holds('arm', 'cable'),
	})
end })
";

const YARD_OF_CRANE: &str = "\
local crane = require('./crane.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {
		crane:make(),
		ka.part('post', { ka.box(0.1, 1, 0.1):move(0, 0.5, 0) }),
		ka.point('hook'):move(0, 1, 0):holds('crane/cable', 'post'),
	})
end })
";

/// A thousand boxes, one in the other, around each point that holds the first crate to them: no tree spares a ray any
/// of them.
const CROWDED: &str = "\
local crate = require('./crate.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	local boxes = {}
	for i = 1, 1000 do
		local side = 1 + i / 500
		boxes[i] = ka.box(side, side, side)
	end
	local things = { ka.part('stack', boxes), crate:make():move(8, 0, 0):named('crate_1') }
	for i = 1, 5000 do
		table.insert(things, ka.point('pin_' .. i):holds('crate_1', 'stack'))
	end
	return ka.part('yard', things)
end })
";

fn put(project: &TempDir, name: &str, text: &str) {
    fs::write(project.path().join(name), text).unwrap();
}

/// The description of the yard, once it is built.
fn output_of(project: &TempDir) -> Value {
    let output = project.path().join("kassets/build/outputs/yard.json");
    serde_json::from_slice(&fs::read(output).unwrap()).unwrap()
}

fn project(modules: &str, places: &str) -> TempDir {
    let project = TempDir::new().unwrap();
    let places = format!("version = 1\n\n{places}");
    for (name, text) in [
        ("kassets.toml", modules),
        ("crate.kasset", CRATE),
        ("yard.kasset", YARD),
        ("yard.placed.toml", places.as_str()),
    ] {
        fs::write(project.path().join(name), text).unwrap();
    }
    project
}

/// What a command says once it ended with this code.
#[track_caller]
fn says(project: &TempDir, args: &[&str], code: i32) -> String {
    let output = run(project.path(), args);
    let error = text(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{args:?}: {error}");
    text(&output.stdout)
}

#[track_caller]
fn says_json(project: &TempDir, args: &[&str], code: i32) -> Value {
    let output = run(project.path(), args);
    let error = text(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{args:?}: {error}");
    document(&output)
}

/// What moves the first crate.
fn place<'a>(more: &[&'a str]) -> Vec<&'a str> {
    [&["place", "yard.kasset", "yard/crate_1"][..], more].concat()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// The findings of one kind, by their messages.
fn of_kind<'a>(findings: &'a Value, kind: &str) -> Vec<&'a str> {
    let all = list(findings).iter().filter(|it| it["kind"] == kind);
    all.filter_map(|it| it["message"].as_str()).collect()
}

#[test]
fn a_fixing_that_a_hand_put_too_far_is_said_at_once() {
    let far = |name: &str| {
        format!(
            "yard.placed.toml: the fixing \"{name}\" is left out, as a hand moved \"crate_1\": it is 1 m from the part \"crate_1\", 0.01 m at most. Move it in the script, or put it back: ka place yard.kasset yard/crate_1 --as-script"
        )
    };
    let yard = project(ON, "");
    // Along the post and the cord, both still touch it.
    let said = says(&yard, &place(&["--by", "0,0,0.2"]), 0);
    assert_eq!(said, "yard.placed.toml: yard/crate_1 moved 200 mm\n");
    // A trial says it as well, and nothing is refused.
    for more in [&["--at", "0,0,1.5", "--try"][..], &["--at", "0,0,1.5"]] {
        let said = says(&yard, &place(more), 0);
        let held: Vec<&str> = said.lines().filter(|it| it.contains("fixing")).collect();
        let [strap, start] = held[..] else {
            panic!("{said}")
        };
        assert_eq!([strap, start], [far("strap"), far("start")]);
    }
    // They held nothing before this one.
    let said = says_json(&yard, &place(&["--by", "0,0,1", "--json"]), 0);
    assert_eq!(said.get("undone"), None);
    // It is said of no other piece.
    let other = ["place", "yard.kasset", "yard/crate_2", "--by", "0,0,1"];
    let said = says(&yard, &other, 0);
    assert!(!said.contains("fixing"), "{said}");
    // Once it is back, it may be undone again.
    let said = says_json(&yard, &place(&["--as-script", "--json"]), 0);
    assert_eq!(said.get("undone"), None);
    let said = says_json(&yard, &place(&["--at", "0,0,1.5", "--json"]), 0);
    let undone = list(&said["undone"]).iter();
    let undone: Vec<&Value> = undone.map(|it| &it["fixing"]).collect();
    assert_eq!(undone, ["yard/strap", "yard/start"]);
    let what = said["undone"][0]["what"].as_str().unwrap();
    assert!(
        what.starts_with("the fixing \"strap\" is left out, as a hand moved \"crate_1\""),
        "{what}"
    );

    // Of several pieces that go together too.
    let yard = project(ON, "");
    let both = [&["yard/crate_2"][..], &["--by", "0,0,1.5", "--json"]].concat();
    let said = says_json(&yard, &place(&both), 0);
    let undone = list(&said["undone"]).iter();
    let undone: Vec<&Value> = undone.map(|it| &it["fixing"]).collect();
    assert_eq!(undone, ["yard/strap", "yard/start"]);

    // A project that breaks nothing has the ropes alone.
    let yard = project(OFF, "");
    let said = says_json(&yard, &place(&["--at", "0,0,1.5", "--json"]), 0);
    let undone = list(&said["undone"]).iter();
    let undone: Vec<&Value> = undone.map(|it| &it["fixing"]).collect();
    assert_eq!(undone, ["yard/start"]);
}

#[test]
fn a_fixing_whose_piece_was_taken_away_is_left_out_of_all() {
    let away = "[[placed]]\nkey = 'yard/crate_1'\ngone = true\n";
    for (modules, wanted) in [(ON, &[STRAP, START][..]), (OFF, &[START][..])] {
        let yard = project(modules, away);
        // The model is made, and it is a warning.
        let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
        let findings = &checked["models"][0]["findings"];
        assert_eq!(of_kind(findings, "fixing_left_out"), wanted, "{modules}");
        assert!(of_kind(findings, "holds_nothing").is_empty());

        let built = says_json(&yard, &["export", "yard.kasset", "--engine", "--json"], 0);
        let lost = list(&built["lost"]).iter().filter_map(Value::as_str);
        let lost: Vec<&str> = lost.filter(|it| it.contains("a hand took")).collect();
        assert_eq!(lost.len(), wanted.len(), "{lost:?}");
        for (lost, wanted) in lost.iter().zip(wanted) {
            assert!(lost.ends_with(wanted), "{lost}");
        }
        let output = output_of(&yard);
        let ties = list(&output["ties"]).iter().map(|it| &it["id"]);
        assert_eq!(ties.collect::<Vec<_>>(), ["end"]);
        let left_out = match modules {
            ON => json!([
                { "id": "strap", "reason": "taken_away", "what": STRAP },
                { "id": "start", "reason": "taken_away", "what": START },
            ]),
            _ => Value::Null,
        };
        assert_eq!(output["fixings_left_out"], left_out);
    }

    let yard = project(ON, away);
    let found = says_json(&yard, &["inspect", "yard.kasset", "--json"], 0);
    let strap = &found["fixings"][0];
    assert_eq!(strap["left_out"], "taken_away");
    assert_eq!(strap["taken_away"], "yard/crate_1");
    assert_eq!(strap["outside"], false);
    assert_eq!(list(&strap["ends"]).len(), 1);
    // That of the rope does not wait for the pieces.
    assert_eq!(of_kind(&found["findings"], "fixing_left_out"), [START]);
    let found = says_json(&yard, &["inspect", "yard.kasset", "--pieces", "--json"], 0);
    let mut all = of_kind(&found["findings"], "fixing_left_out");
    all.sort_unstable();
    assert_eq!(all, [START, STRAP]);
    let said = says(&yard, &["inspect", "yard.kasset"], 0);
    let row = said
        .lines()
        .find(|it| it.contains("yard/crate_1, taken away"));
    assert!(
        row.is_some_and(|row| row.ends_with("holds nothing")),
        "{said}"
    );
}

/// The path and the sentence of each fixing that a gesture undid.
fn undone(said: &Value) -> Vec<(&str, &str)> {
    let all = list(&said["undone"]).iter();
    let all = all.map(|it| (it["fixing"].as_str(), it["what"].as_str()));
    all.map(|(fixing, what)| (fixing.unwrap(), what.unwrap()))
        .collect()
}

/// What a build says that it left out of these fixings, by their sentences.
#[track_caller]
fn assert_lost(yard: &TempDir, wanted: &[&str]) {
    let built = says_json(yard, &["export", "yard.kasset", "--engine", "--json"], 0);
    let lost = list(&built["lost"]).iter().filter_map(Value::as_str);
    // That the module is off is said of others.
    let lost = lost.filter(|it| it.contains("the fixing") && !it.contains("destruction"));
    let lost: Vec<&str> = lost.collect();
    assert_eq!(lost.len(), wanted.len(), "{lost:?}");
    for what in wanted {
        assert!(lost.iter().any(|it| it.ends_with(what)), "{what}: {lost:?}");
    }
}

#[test]
fn a_piece_taken_away_is_said_alike_by_the_gesture_the_check_and_the_build() {
    let (strap, start) = (("yard/strap", STRAP), ("yard/start", START));
    for (modules, wanted) in [(ON, &[strap, start][..]), (OFF, &[start][..])] {
        let yard = project(modules, "");
        let words: Vec<&str> = wanted.iter().map(|(_, what)| *what).collect();
        let said = says(&yard, &place(&["--away", "--try"]), 0);
        let lines = said.lines().filter(|it| it.contains("fixing"));
        let of_file = words.iter().map(|what| format!("yard.placed.toml: {what}"));
        assert!(lines.eq(of_file), "{said}");
        let said = says_json(&yard, &place(&["--away", "--json"]), 0);
        assert_eq!(undone(&said), wanted, "{modules}");
        let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
        let findings = &checked["models"][0]["findings"];
        assert_eq!(of_kind(findings, "fixing_left_out"), words, "{modules}");
        assert_lost(&yard, &words);

        // It is said of the gesture that took it, and of no other one.
        let other = [
            "place",
            "yard.kasset",
            "yard/crate_2",
            "--by",
            "0,0,1",
            "--json",
        ];
        let said = says_json(&yard, &other, 0);
        assert!(undone(&said).is_empty(), "{said:#}");
    }

    // One that held nothing before is not undone.
    let yard = project(ON, "[[placed]]\nkey = 'yard/crate_1'\nat = [0, 0, 1.5]\n");
    let said = says_json(&yard, &place(&["--away", "--json"]), 0);
    assert!(undone(&said).is_empty(), "{said:#}");
}

#[test]
fn a_setting_that_takes_a_part_from_its_fixing_is_said_at_once() {
    let yard = project(ON, "");
    let wide = "\
return ka.model({
	version = 1,
	settings = { ka.length('wide', 1, { min = 0.5, max = 2 }) },
	make = function(s)
		return ka.part('crate', { ka.box(s.wide, 1, 1):move(0, 0.5, 0) })
	end,
})
";
    put(&yard, "crate.kasset", wide);
    let said = says_json(&yard, &place(&["--setting", "wide=0.5", "--json"]), 0);
    let undone = undone(&said);
    let paths: Vec<&str> = undone.iter().map(|(path, _)| *path).collect();
    assert_eq!(paths, ["yard/strap", "yard/start"]);
    let words: Vec<&str> = undone.iter().map(|(_, what)| *what).collect();
    let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 1);
    let findings = &checked["models"][0]["findings"];
    assert_eq!(of_kind(findings, "holds_nothing"), words);
}

#[test]
fn a_crate_and_its_post_moved_together_are_said_alike_by_all() {
    let yard = project(ON, "");
    // Only what comes from another script has a place that a hand gives.
    let post = CRATE
        .replace("'crate'", "'post'")
        .replace("ka.box(1, 1, 1)", "ka.box(0.1, 1, 0.1)");
    put(&yard, "post.kasset", &post);
    let text = YARD
        .replace(
            "return ka.model",
            "local post = require('./post.kasset')\nreturn ka.model",
        )
        .replace(
            "ka.part('post', { ka.box(0.1, 1, 0.1) }):move(0.55, 0.5, 0)",
            "post:make():move(0.55, 0, 0):named('post')",
        );
    put(&yard, "yard.kasset", &text);
    // They still touch each other, and neither is where the point is.
    let said = says_json(
        &yard,
        &place(&["yard/post", "--by", "0,0,1.5", "--json"]),
        0,
    );
    let undone = undone(&said);
    let paths: Vec<&str> = undone.iter().map(|(path, _)| *path).collect();
    assert_eq!(paths, ["yard/strap", "yard/start"]);
    let words: Vec<&str> = undone.iter().map(|(_, what)| *what).collect();
    let strap = "the fixing \"strap\" is left out, as a hand moved \"crate_1\" and \"post\": it is on neither of its parts, 1 m from \"crate_1\" and 1.45 m from \"post\", 0.01 m at most. Move them in the script, or put them back: ka place yard.kasset yard/crate_1 yard/post --as-script";
    assert_eq!(words[0], strap);
    let start = "the fixing \"start\" is left out, as a hand moved \"crate_1\": it is 1 m from the part \"crate_1\"";
    assert!(words[1].starts_with(start), "{words:?}");

    let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
    let findings = &checked["models"][0]["findings"];
    assert_eq!(of_kind(findings, "fixing_left_out"), words);
    assert!(of_kind(findings, "holds_nothing").is_empty());
    // A build proposes no command.
    let words: Vec<&str> = words
        .iter()
        .filter_map(|it| Some(it.split_once(": ka place")?.0))
        .collect();
    assert_lost(&yard, &words);
}

#[test]
fn a_piece_that_a_fixing_holds_does_not_touch_nothing() {
    // Brought from afar, over the ground, to 9 mm from the post: a fixing holds it, and it is farther than what touches.
    let yard = project(
        ON,
        "[[placed]]\nkey = 'yard/crate_1'\nat = [-0.009, 0.2, 0]\n",
    );
    let holds = "ka.point('hinge'):move(0.5, 0.5, 0):holds('crate_1', 'post'),";
    let things = |more: &str| {
        format!(
            "local crate = require('./crate.kasset')
return ka.model({{ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {{
		crate:make():move(0, 0, 3):named('crate_1'),
		ka.part('post', {{ ka.box(0.1, 1, 0.1) }}):move(0.55, 0.5, 0),
		{more}
	}})
end }})
"
        )
    };
    let said = |more: &str| {
        put(&yard, "yard.kasset", &things(more));
        let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
        of_kind(&checked["models"][0]["findings"], "touches_nothing").len()
    };
    assert_eq!((said(holds), said("")), (0, 1));
}

#[test]
fn two_pieces_that_hold_each_other_in_the_air_both_touch_nothing() {
    // Brought from afar, over the ground, to 8 mm from each other and 9 mm from the post: a strap holds them together,
    // and a hinge the first to the post.
    let yard = project(
        ON,
        "[[placed]]\nkey = 'yard/crate_1'\nat = [-0.009, 0.2, 0]\n\n[[placed]]\nkey = 'yard/crate_2'\nat = [-1.017, 0.2, 0]\n",
    );
    let strap = "ka.point('strap'):move(-0.513, 0.5, 0):holds('crate_1', 'crate_2'),";
    let hinge = "ka.point('hinge'):move(0.5, 0.5, 0):holds('crate_1', 'post'),";
    let things = |more: &str| {
        format!(
            "local crate = require('./crate.kasset')
return ka.model({{ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {{
		crate:make():move(0, 0, 3):named('crate_1'),
		crate:make():move(-1.017, 0, 3):named('crate_2'),
		ka.part('post', {{ ka.box(0.1, 1, 0.1) }}):move(0.55, 0.5, 0),
		{more}
	}})
end }})
"
        )
    };
    let said = |more: &str| {
        put(&yard, "yard.kasset", &things(more));
        let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
        of_kind(&checked["models"][0]["findings"], "touches_nothing").len()
    };
    assert_eq!(said(strap), 2);
    // The post holds the first, which holds the second.
    assert_eq!(said(&format!("{hinge}{strap}")), 0);
}

/// A lamp that hangs from a hook under a bracket, 2 m over the floor, and what more is said.
fn hung(more: &str) -> String {
    format!(
        "local crate = require('./crate.kasset')
return ka.model({{ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {{
		ka.part('floor', {{ ka.box(4, 0.1, 4):move(0, -0.05, 0) }}),
		crate:make():move(0, 2, 0):named('lamp_1'),
		ka.part('bracket', {{ ka.box(0.1, 0.1, 0.1) }}):move(0, 3.05, 0),
		{more}
	}})
end }})
"
    )
}

const HOOK: &str = "ka.point('hook'):move(0, 3, 0):holds('lamp_1', 'bracket'),";

#[test]
fn a_lamp_moved_off_its_hook_is_said_to_hang_no_more() {
    let yard = project(ON, "");
    put(&yard, "yard.kasset", &hung(HOOK));
    let left_out = "the fixing \"hook\" is left out, as a hand moved \"lamp_1\"";
    let lamp = ["place", "yard.kasset", "yard/lamp_1"];
    let said = says(&yard, &[&lamp[..], &["--by", "0.75,0,0"]].concat(), 0);
    assert!(said.contains(left_out), "{said}");
    assert!(!said.contains("touches nothing"), "{said}");
    // The check says the fixing alone, as the place did.
    let findings = |yard: &TempDir| {
        let checked = says_json(yard, &["validate", "yard.kasset", "--json"], 0);
        checked["models"][0]["findings"].clone()
    };
    let found = findings(&yard);
    let fixings = of_kind(&found, "fixing_left_out");
    let [fixing] = fixings[..] else {
        panic!("{found:#}")
    };
    assert!(fixing.starts_with(left_out), "{fixing}");
    assert!(of_kind(&found, "touches_nothing").is_empty(), "{found:#}");
    // Without the hook in the script, it hangs over nothing.
    put(&yard, "yard.kasset", &hung(""));
    let found = findings(&yard);
    assert!(of_kind(&found, "fixing_left_out").is_empty(), "{found:#}");
    assert_eq!(of_kind(&found, "touches_nothing").len(), 1, "{found:#}");
}

#[test]
fn a_lamp_moved_off_its_hook_says_in_one_sentence_that_it_hangs() {
    let yard = project(ON, "");
    put(&yard, "yard.kasset", &hung(HOOK));
    let findings = |at: &str| {
        let places = format!("version = 1\n\n[[placed]]\nkey = 'yard/lamp_1'\nat = [{at}]\n");
        put(&yard, "yard.placed.toml", &places);
        let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
        checked["models"][0]["findings"].clone()
    };
    let hangs = ". It touches nothing there: ";
    // Aside, in the air.
    let found = findings("0.75, 2, 0");
    let fixings = of_kind(&found, "fixing_left_out");
    let [fixing] = fixings[..] else {
        panic!("{found:#}")
    };
    let (said, there) = fixing.split_once(hangs).expect(fixing);
    // The command that gives it back comes before where it hangs.
    assert!(said.contains("or put it back: ka place "), "{fixing}");
    // The bracket is nearer than the floor.
    assert!(there.ends_with(" beside \"yard/bracket\""), "{fixing}");
    assert!(of_kind(&found, "touches_nothing").is_empty(), "{found:#}");
    // On the floor.
    let found = findings("0.75, 0, 0");
    let fixings = of_kind(&found, "fixing_left_out");
    let [fixing] = fixings[..] else {
        panic!("{found:#}")
    };
    assert!(!fixing.contains("touches nothing"), "{fixing}");
}

const TABLE: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('table', { ka.box(1.2, 1, 1.2):move(0, 0.5, 0) })
end })
";

#[test]
fn the_table_moved_away_from_under_a_strapped_crate() {
    // The crate is put where its script has it, on the table, and the table 3 m away.
    let yard = project(
        ON,
        "[[placed]]\nkey = 'yard/crate_1'\nat = [0, 1, 0]\n\n[[placed]]\nkey = 'yard/table_1'\nat = [3, 0, 0]\n",
    );
    put(&yard, "table.kasset", TABLE);
    let strapped = "local crate = require('./crate.kasset')
local table_of = require('./table.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {
		ka.part('floor', { ka.box(8, 0.1, 8):move(0, -0.05, 0) }),
		table_of:make():named('table_1'),
		crate:make():move(0, 1, 0):named('crate_1'),
		ka.point('strap'):move(0, 1, 0):holds('crate_1', 'table_1'),
	})
end })
";
    put(&yard, "yard.kasset", strapped);
    let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
    let found = &checked["models"][0]["findings"];
    let fixings = of_kind(found, "fixing_left_out");
    let [fixing] = fixings[..] else {
        panic!("{found:#}")
    };
    let left_out = "the fixing \"strap\" is left out, as a hand moved \"table_1\"";
    assert!(fixing.starts_with(left_out), "{fixing}");
    assert!(!fixing.contains("touches nothing"), "{fixing}");
    let hangs = of_kind(found, "touches_nothing");
    let [crate_1] = hangs[..] else {
        panic!("{found:#}")
    };
    assert!(
        crate_1.starts_with("crate_1 touches nothing: "),
        "{crate_1}"
    );
}

/// A boat and its quay, with a rope between them.
const TIED: &str = "\
local crate = require('./crate.kasset')
return ka.model({ version = 1, make = function()
	local quay, boat = crate:make():named('quay'), crate:make():move(3, 0, 0):named('boat')
	local line = ka.rope({ { 0.5, 0.5, 0 }, { 2.5, 0.5, 0 } }, { width = 0.02, length = 2.2 })
	return ka.part('yard', {
		quay, boat,
		ka.part('line', { line }),
		ka.point('tie_quay'):move(0.5, 0.5, 0):holds('quay', 'line'),
		ka.point('tie_boat'):move(2.5, 0.5, 0):holds('boat', 'line'),
	})
end })
";

#[test]
fn what_a_rope_is_tied_to_is_moved_by_hand_and_given_back() {
    let yard = project(ON, "");
    put(&yard, "yard.kasset", TIED);
    let both = ["place", "yard.kasset", "yard/quay", "yard/boat"];
    says(&yard, &[&both[..], &["--by", "0,0,1.5"]].concat(), 0);
    let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
    let findings = &checked["models"][0]["findings"];
    let ties = of_kind(findings, "fixing_left_out");
    let tie = |name: &str| {
        format!(
            "the fixing \"tie_{name}\" is left out, as a hand moved \"{name}\": it is 1 m from the part \"{name}\", 0.01 m at most. Move it in the script, or put it back: ka place yard.kasset yard/{name} --as-script"
        )
    };
    assert_eq!(ties, [tie("quay"), tie("boat")]);

    // The build is made without them, and says it.
    says_json(&yard, &["export", "yard.kasset", "--engine", "--json"], 0);
    let output = output_of(&yard);
    assert!(list(&output["ties"]).is_empty());
    let left_out = list(&output["fixings_left_out"]).iter();
    let left_out: Vec<_> = left_out.map(|it| (&it["id"], &it["reason"])).collect();
    let reason = &json!("moved_by_hand");
    let ids = [&json!("tie_quay"), &json!("tie_boat")];
    assert_eq!(left_out, ids.map(|id| (id, reason)));

    // The command that is said gives it back.
    says(&yard, &[&both[..], &["--as-script"]].concat(), 0);
    let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
    let findings = &checked["models"][0]["findings"];
    assert!(of_kind(findings, "fixing_left_out").is_empty());
}

/// What holds a rope waits for no module, and that rope is the only thing that said so.
#[test]
fn a_rope_that_a_hand_took_away_asks_for_no_module() {
    let away = "[[placed]]\nkey = 'yard/crane'\ngone = true\n";
    let hook = "the fixing \"hook\" is left out: a hand took \"crane\" away";
    for modules in ["", OFF, ON] {
        let yard = project(modules, away);
        put(&yard, "crane.kasset", CRANE);
        put(&yard, "yard.kasset", YARD_OF_CRANE);
        let checked = says_json(&yard, &["validate", "yard.kasset", "--json"], 0);
        let findings = &checked["models"][0]["findings"];
        assert_eq!(of_kind(findings, "fixing_left_out"), [hook], "{modules}");
        assert!(of_kind(findings, "module_not_said").is_empty(), "{modules}");
        let found = says_json(&yard, &["inspect", "yard.kasset", "--json"], 0);
        assert_eq!(of_kind(&found["findings"], "fixing_left_out"), [hook]);
        assert_eq!(found["fixings"][0]["taken_away"], "yard/crane");

        // The build is made, and says it once: it is not for the module that it is left out.
        let built = says_json(&yard, &["export", "yard.kasset", "--engine", "--json"], 0);
        let lost = list(&built["lost"]).iter().filter_map(Value::as_str);
        let lost: Vec<&str> = lost.filter(|it| it.contains("left out")).collect();
        let [said] = lost[..] else {
            panic!("{modules}: {lost:?}")
        };
        assert!(said.ends_with(hook), "{said}");
        let index = fs::read(yard.path().join("kassets/build/index.json")).unwrap();
        let index: Value = serde_json::from_slice(&index).unwrap();
        assert_eq!(index["left_out"], Value::Null, "{modules}");
    }
}

/// Nothing is left to hold, so nothing is said: the list still tells that the script has one.
#[test]
fn an_anchor_whose_part_was_taken_away_leaves_an_empty_list() {
    let away = "[[placed]]\nkey = 'yard/crate_1'\ngone = true\n";
    let yard = project(ON, away);
    let anchored = "\
local crate = require('./crate.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {
		crate:make():named('crate_1'),
		ka.part('post', { ka.box(0.1, 1, 0.1) }):move(0.55, 0.5, 0),
		ka.point('foot'):anchors('crate_1'),
	})
end })
";
    put(&yard, "yard.kasset", anchored);
    let built = says_json(&yard, &["export", "yard.kasset", "--engine", "--json"], 0);
    assert_eq!(built["lost"], json!([]));
    let output = output_of(&yard);
    assert_eq!(output["fixings"], json!([]));
    assert_eq!(output["fixings_left_out"], Value::Null);
    // Nor by the gesture that takes it.
    put(&yard, "yard.placed.toml", "version = 1\n");
    let said = says_json(&yard, &place(&["--away", "--json"]), 0);
    assert_eq!(said.get("undone"), None);
}

#[test]
fn fixings_that_a_hand_moves_and_that_take_too_long_are_said() {
    let yard = project(ON, "");
    put(&yard, "yard.kasset", CROWDED);
    let why = "its 5,000 fixings are not looked at, as that takes too long, and a build that has them is refused";
    let by = ["--by", "0,0,1", "--try"];
    let said = says(&yard, &place(&by), 0);
    let all: Vec<&str> = said.lines().filter(|it| it.contains("fixing")).collect();
    let [line] = all[..] else { panic!("{said}") };
    assert!(
        line.starts_with(&format!("yard.placed.toml: {why}")),
        "{said}"
    );
    let said = says_json(&yard, &place(&[&by[..], &["--json"]].concat()), 0);
    assert_eq!(said.get("undone"), None);
    let [what] = list(&said["fixings_not_read"]) else {
        panic!("{said:#}")
    };
    assert!(what.as_str().unwrap().starts_with(why), "{what}");
}

#[test]
fn a_piece_that_stays_where_it_is_undoes_nothing() {
    let yard = project(ON, "");
    // The crate goes through a slab, which is what it is right that it meets.
    let slab = "ka.part('slab', { ka.box(4, 1, 4):move(8, 0, 0) }), crate:make()";
    put(&yard, "yard.kasset", &CROWDED.replace("crate:make()", slab));
    for more in [
        &["--meant", "yard/slab"][..],
        &["--by", "3,0,0", "--repeat", "1"],
    ] {
        let said = says_json(&yard, &place(&[more, &["--try", "--json"]].concat()), 0);
        assert_eq!(said["action"], "tried");
        assert_eq!(said.get("undone"), None);
        assert_eq!(said.get("fixings_not_read"), None, "{more:?}");
    }
}
