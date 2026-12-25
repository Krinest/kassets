//! `ka.random`: a number that belongs to a name, and that no other call moves.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use common::{Project, assert_error, error_of, value_of};
use kassets_script::{ScriptErrorKind, Value};

/// What a script gives back, when it is a number.
#[track_caller]
fn number(script: &str) -> f64 {
    match value_of(script) {
        Ok(Value::Number(number)) => number,
        other => panic!("{other:?}, from: {script}"),
    }
}

#[test]
fn a_number_does_not_move_when_another_is_asked() {
    let alone = number("return ka.random(1, 'lamp', 0, 1)");
    let after = number(
        "for i = 1, 100 do ka.random(1, 'lamp_' .. i, 0, 1) end
        ka.random(1, 'lamp', 2, 5)
        math.random()
        return ka.random(1, 'lamp', 0, 1)",
    );
    assert_eq!(after, alone);
    // Another seed or another name is another number.
    assert_ne!(number("return ka.random(2, 'lamp', 0, 1)"), alone);
    assert_ne!(number("return ka.random(1, 'lamq', 0, 1)"), alone);
    // The line of `math.random` does not move either.
    let line = number("return math.random()");
    let beside = number("ka.random(1, 'lamp', 0, 1)\nreturn math.random()");
    assert_eq!(beside, line);
}

/// COUNT books on a board, but for the one of the number WITHOUT.
const BOOKS: &str = "\
local book = ka.model({
    version = 1,
    settings = { ka.length('thick', 0.03, { min = 0.01, max = 0.04 }) },
    make = function(s) return ka.part('book', { ka.box(s.thick, 0.21, 0.14) }) end,
})
return ka.model({ version = 1, make = function()
    local things = { ka.part('board', { ka.box(0.8, 0.02, 0.2) }) }
    for i = 1, COUNT do
        if i ~= WITHOUT then
            local key = 'book_' .. i
            local thick = ka.random(7, key .. ' thick', 0.02, 0.04)
            local x = 0.043 * i + ka.random(7, key .. ' place', 0, 0.002)
            table.insert(things, book:make({ thick = thick }):move(x, 0.115, 0):named(key))
        end
    end
    return ka.part('shelf', things)
end })";

/// The thickness and the place of each, by its path.
fn books(count: usize, without: usize) -> BTreeMap<String, [u32; 2]> {
    let script = BOOKS.replace("COUNT", &count.to_string());
    let script = script.replace("WITHOUT", &without.to_string());
    let made = Project::new(&[("main.luau", &script)]).model("main.luau");
    let model = made.unwrap_or_else(|error| panic!("{error}")).reading.model;
    let all = (0..model.parts.len()).filter_map(|part| {
        let thick = model.part_bounds(part)?.size().x;
        let place = model.parts[part].pivot().x;
        Some((model.part_path(part), [thick.to_bits(), place.to_bits()]))
    });
    all.collect()
}

#[test]
fn one_book_less_leaves_the_others() {
    let all = books(12, 0);
    assert_eq!(all.len(), 13);
    let thick: BTreeSet<u32> = all.values().map(|[thick, _]| *thick).collect();
    assert_eq!(thick.len(), 13, "the books are not all alike");
    // The last one, then one between two others.
    for (left, gone) in [(books(11, 0), "book_12"), (books(12, 3), "book_3")] {
        let mut wanted = all.clone();
        assert!(wanted.remove(&format!("shelf/{gone}")).is_some());
        assert_eq!(left, wanted, "without {gone}");
    }
}

/// Computed out of Kassets, with `sha256sum` and Python: a script that was written once finds the same
/// for ever.
const NUMBERS: [(&str, f64); 7] = [
    (r#"ka.random(1, "book_1 thick", 0, 1)"#, 0.5277448097681159),
    (r#"ka.random(1, "book_1 thick", 2, 5)"#, 3.5832344293043477),
    (r#"ka.random(1, "book_2 thick", 2, 5)"#, 2.7786512503907423),
    (r#"ka.random(2, "book_1 thick", 2, 5)"#, 4.896717815896824),
    (r#"ka.random(0, "", 0, 1)"#, 0.6021594504285696),
    (r#"ka.random(0, "a", -1, 1)"#, -0.8966212190027252),
    (
        r#"ka.random(9007199254740991, "étagère", -10, 10)"#,
        -9.856275944256456,
    ),
];

#[test]
fn the_numbers_are_those_of_the_document() {
    let document = include_str!("../../../docs/scripts.md");
    for (call, wanted) in NUMBERS {
        assert_eq!(number(&format!("return {call}")), wanted, "{call}");
        let row = format!("| `{call}` | `{wanted}` |");
        assert!(document.lines().any(|line| line == row), "{row}");
    }
}

/// `min + share * (max - min)` can be rounded up to `max`, and `max - min` can be too large.
#[test]
fn the_largest_is_never_given() {
    for (call, wanted) in [
        // Its share is 0.836, and there is no number between these two.
        ("ka.random(1, 'book_3 thick', 1, 1.0000000000000002)", 1.0),
        ("ka.random(1, 'a', 7, 7)", 7.0),
        (
            "ka.random(1, 'book_1 thick', -1.7e308, 1.7e308)",
            9.433235321159405e306,
        ),
        (
            "ka.random(1, 'book_2 thick', -1.7e308, 1.7e308)",
            -8.175285828904918e307,
        ),
    ] {
        assert_eq!(number(&format!("return {call}")), wanted, "{call}");
    }
}

#[test]
fn a_wrong_seed_is_an_error() {
    let letters = "the name of ka.random is one line of 300 letters at most";
    for (given, what) in [
        (
            "1.5, 'a', 0, 1",
            "the seed of ka.random is 1.5: a whole number is asked for",
        ),
        ("-1, 'a', 0, 1", "the seed of ka.random is -1: from 0 to"),
        (
            "9007199254740992, 'a', 0, 1",
            "the seed of ka.random is 9.007199254740992e15: from 0 to 9.007199254740991e15",
        ),
        ("0 / 0, 'a', 0, 1", "the seed of ka.random is not a number"),
        (
            "'1', 'a', 0, 1",
            "the seed of ka.random is a text: a whole number is asked for",
        ),
        ("1, string.rep('a', 301), 0, 1", letters),
        ("1, 'a\\nb', 0, 1", letters),
        (
            "1, 2, 0, 1",
            "the name of ka.random is a number: a text is asked for",
        ),
        (
            "1, 'a', 5, 2",
            "ka.random goes from 5 to 2: \"min\" is the smallest",
        ),
        (
            "1, 'a', -math.huge, 1",
            "the min of ka.random is infinite: from",
        ),
        (
            "1, 'a', 0, math.huge",
            "the max of ka.random is infinite: from",
        ),
        ("1, 'a', 0, 0 / 0", "the max of ka.random is not a number"),
        (
            "1, 'a', 0",
            "the max of ka.random is nothing: a number is asked for",
        ),
        (
            "1, 'a', 0, 1, 2",
            "ka.random takes only (seed, name, min, max)",
        ),
    ] {
        let error = error_of(&format!("\nreturn ka.random({given})"));
        println!("{error}");
        assert_error(&error, ScriptErrorKind::Failed, Some(2), what);
    }
    // The last ones that are right. A letter may be of several bytes.
    number("return ka.random(9007199254740991, string.rep('é', 300), 0, 1)");
}

#[test]
fn a_loop_of_numbers_is_stopped() {
    let script = "while true do ka.random(1, string.rep('a', 300), 0, 1) end";
    let mut project = Project::new(&[("main.luau", script)]);
    project.limits.time = Duration::from_millis(300);
    let error = project.run("main.luau").unwrap_err();
    assert_error(&error, ScriptErrorKind::TooLong, Some(1), "longer");
}
