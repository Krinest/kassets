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
            "yard.placed.toml: the fixing \"{name}\" is 1 m from the part \"crate_1\": 0.01 m at most"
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
        assert!(strap.starts_with(&far("strap")), "{said}");
        assert!(start.starts_with(&far("start")), "{said}");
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
        what.starts_with("the fixing \"strap\" is 1 m from"),
        "{what}"
    );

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
        let output = yard.path().join("kassets/build/outputs/yard.json");
        let output: Value = serde_json::from_slice(&fs::read(output).unwrap()).unwrap();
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
