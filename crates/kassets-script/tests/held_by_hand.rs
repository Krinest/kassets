//! What the points of an assembly hold once a hand moved its pieces, took some away or put more down, and once
//! other settings are tried on one.

mod common;

use kassets_core::fixings::findings;
use kassets_core::made_of::{Ends, Fixing};
use kassets_core::report::{Finding, FindingKind};
use kassets_script::{Asked, Instead, Made, ScriptError, ScriptErrorKind};

use common::Project;

/// A crate of a metre on the ground, with boards on it, each a part of its own. The first is nailed to the crate.
const CRATE: &str = "\
return ka.model({
	version = 1,
	settings = { ka.whole('boards', 0, { min = 0, max = 3 }) },
	make = function(s)
		local things = { ka.box(1, 1, 1):move(0, 0.5, 0) }
		for i = 1, s.boards do
			table.insert(things, ka.part('board_' .. i, { ka.box(1, 0.1, 0.2) }):move(0, 0.95 + 0.1 * i, 0))
		end
		if s.boards > 0 then
			table.insert(things, ka.point('nail'):move(0, 1, 0):holds('board_1'))
		end
		return ka.part('crate', things)
	end,
})
";

/// Two crates, 2 m from each other, and a post against the first.
const PIECES: &str = "\
crate:make():named('crate_1'),
crate:make():move(2, 0, 0):named('crate_2'),
ka.part('post', { ka.box(0.1, 1, 0.1) }):move(0.55, 0.5, 0),
";

/// Between the first crate and the post, where they touch.
const STRAP: &str = "ka.point('strap'):move(0.5, 0.5, 0):holds('crate_1', 'post'),";

const AWAY: &str = "[[placed]]\nkey = 'yard/crate_1'\ngone = true\n";

/// A yard of these things, and what a hand did to it.
fn project(things: &str, tables: &str) -> Project {
    let yard = format!(
        "local crate = require('./crate.kasset')
return ka.model({{ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {{ {things} }})
end }})"
    );
    Project::new(&[
        ("yard.kasset", &yard),
        ("crate.kasset", CRATE),
        ("yard.placed.toml", &format!("version = 1\n\n{tables}")),
    ])
}

#[track_caller]
fn right(made: Result<Made, ScriptError>) -> Made {
    made.unwrap_or_else(|error| panic!("{error}"))
}

/// The two crates and the post, with these things more.
#[track_caller]
fn yard(more: &str, tables: &str) -> Made {
    right(project(&format!("{PIECES}{more}"), tables).model("yard.kasset"))
}

/// The same with so many boards tried on each of these pieces.
fn try_boards(project: &Project, tried: &[(&str, u32)]) -> Result<Made, ScriptError> {
    let placed = tried.iter().map(|(key, boards)| {
        let instead = Instead {
            typed: [("boards".to_owned(), boards.to_string())].into(),
            ..Instead::default()
        };
        ((*key).to_owned(), instead)
    });
    let asked = Asked {
        placed: placed.collect(),
        ..Asked::default()
    };
    project.model_with("yard.kasset", &asked).0
}

/// The paths of the parts that a fixing holds, and that are there.
fn ends(made: &Made, fixing: &Fixing) -> Vec<String> {
    let all = fixing.ends.all().iter();
    let model = &made.reading.model;
    all.map(|end| model.part_path(end.part)).collect()
}

/// The fixing of this name, by that of its point.
#[track_caller]
fn fixing<'a>(made: &'a Made, path: &str) -> &'a Fixing {
    let model = &made.reading.model;
    let mut all = made.made_of.fixings.iter();
    let found = all.find(|it| model.part_path(it.point) == path);
    found.unwrap_or_else(|| panic!("no fixing {path}: {:?}", made.made_of.fixings))
}

/// What is said of the fixings, in a project that turns `destruction` on or not.
fn said(made: &Made, is_on: bool) -> Vec<Finding> {
    findings(&made.reading.model, &made.made_of, is_on)
}

#[test]
fn a_piece_that_is_moved_keeps_its_fixings() {
    // Along the post, which still touches it.
    let near = "[[placed]]\nkey = 'yard/crate_1'\nat = [0, 0, 0.2]\n";
    let made = yard(STRAP, near);
    let strap = fixing(&made, "yard/strap");
    assert_eq!(ends(&made, strap), ["yard/crate_1", "yard/post"]);
    // The point is where the script put it, which is elsewhere on the crate.
    let at = strap.ends.all()[0].place.at();
    let far = at
        .iter()
        .zip([0.5, 0.5, -0.2])
        .map(|(at, to)| (at - to).abs());
    assert!(far.fold(0.0, f64::max) < 1e-9, "{at:?}");
    let all = said(&made, true);
    assert!(all.is_empty(), "{all:?}");

    let far = "[[placed]]\nkey = 'yard/crate_1'\nat = [-1, 0, 0]\n";
    let made = yard(STRAP, far);
    let all = said(&made, true);
    let [finding] = &all[..] else {
        panic!("{all:?}")
    };
    assert_eq!(finding.kind, FindingKind::FixingLeftOut);
    let what = "the fixing \"strap\" is left out, as a hand moved \"crate_1\": it is 1 m from the part \"crate_1\", 0.01 m at most. Move it in the script, or put it back";
    assert_eq!(finding.what, what);
    assert_eq!(finding.gives_back, ["yard/crate_1"]);
}

/// What the script has wrong is not of the hand.
#[test]
fn a_fixing_that_the_script_puts_too_far_is_an_error_whatever_a_hand_moved() {
    let wrong = STRAP.replace("(0.5, 0.5, 0)", "(0.5, 0.5, 3)");
    let away = "[[placed]]\nkey = 'yard/crate_1'\nat = [-1, 0, 0]\n";
    let other = away.replace("crate_1", "crate_2");
    for tables in ["", away, other.as_str()] {
        let made = yard(&wrong, tables);
        let all = said(&made, true);
        let kinds: Vec<FindingKind> = all.iter().map(|it| it.kind).collect();
        assert_eq!(kinds, [FindingKind::HoldsNothing], "{tables}: {all:?}");
        assert!(
            all[0]
                .what
                .starts_with("the fixing \"strap\" is on neither")
        );
        assert!(all[0].gives_back.is_empty());
    }
}

#[test]
fn a_fixing_that_a_hand_mended_at_one_end_and_undid_at_the_other_is_an_error() {
    // The script puts crate_2 1 m from the point: a hand brings it there, and takes crate_1 away from it.
    let strap = "ka.point('strap'):move(0.5, 0.5, 0):holds('crate_1', 'crate_2'),";
    let tables = "[[placed]]\nkey = 'yard/crate_1'\nat = [-1, 0, 0]\n\n[[placed]]\nkey = 'yard/crate_2'\nat = [1, 0, 0]\n";
    let made = yard(strap, tables);
    let all = said(&made, true);
    let kinds: Vec<FindingKind> = all.iter().map(|it| it.kind).collect();
    assert_eq!(kinds, [FindingKind::HoldsNothing], "{all:?}");
    assert!(all[0].gives_back.is_empty());
}

#[test]
fn only_the_piece_that_leaves_a_fixing_out_is_named_and_given_back() {
    // crate_1 is pushed 2 mm and still holds; crate_2 goes 1 m away.
    let things = "crate:make():named('crate_1'),
crate:make():move(1, 0, 0):named('crate_2'),
ka.point('strap'):move(0.5, 0.5, 0):holds('crate_1', 'crate_2'),";
    let tables = "[[placed]]\nkey = 'yard/crate_1'\nat = [-0.002, 0, 0]\n\n[[placed]]\nkey = 'yard/crate_2'\nat = [2, 0, 0]\n";
    let made = right(project(things, tables).model("yard.kasset"));
    let all = said(&made, true);
    let [finding] = &all[..] else {
        panic!("{all:?}")
    };
    assert_eq!(finding.kind, FindingKind::FixingLeftOut);
    let what = "the fixing \"strap\" is left out, as a hand moved \"crate_2\": it is 1 m from";
    assert!(finding.what.starts_with(what), "{}", finding.what);
    assert_eq!(finding.gives_back, ["yard/crate_2"]);
}

#[test]
fn a_piece_that_a_yard_moved_is_put_back_there() {
    let project = project(
        &format!("{PIECES}{STRAP}"),
        "[[placed]]\nkey = 'yard/crate_1'\nat = [-1, 0, 0]\n",
    );
    let town = "\
local yard = require('./yard.kasset')
return ka.model({ version = 1, make = function() return ka.part('town', { yard:make():mirror('x') }) end })
";
    project.write("town.kasset", town.as_bytes());
    let made = right(project.model("town.kasset"));
    let all = said(&made, true);
    let [finding] = &all[..] else {
        panic!("{all:?}")
    };
    assert_eq!(finding.kind, FindingKind::FixingLeftOut);
    let what = "the fixing \"strap\" is left out, as a hand moved \"crate_1\": it is 1 m from";
    assert!(finding.what.starts_with(what), "{}", finding.what);
    // The town cannot move it.
    assert!(finding.gives_back.is_empty());
}

#[test]
fn a_piece_that_is_taken_away_takes_its_fixings() {
    let made = yard(STRAP, AWAY);
    let strap = fixing(&made, "yard/strap");
    assert_eq!(ends(&made, strap), ["yard/post"]);
    assert!(matches!(&strap.ends, Ends::Undone { gone, .. } if **gone == *"crate_1"));
    let all = said(&made, true);
    let [finding] = &all[..] else {
        panic!("{all:?}")
    };
    assert_eq!(finding.kind, FindingKind::FixingLeftOut);
    assert_eq!(finding.object.as_deref(), Some("yard/strap"));
    let what = "the fixing \"strap\" is left out: a hand took \"crate_1\" away";
    assert_eq!(finding.what, what);
    // The module is off: nothing of it is in a build.
    assert!(said(&made, false).is_empty());

    // What stays keeps its fixings, though it has another place in the model.
    let tie = "ka.point('tie'):move(2, 0, 0):holds('crate_2', 'post'),";
    let made = yard(tie, AWAY);
    let held = ends(&made, fixing(&made, "yard/tie"));
    assert_eq!(held, ["yard/crate_2", "yard/post"]);

    // Nothing is left to hold: both went, or the only one, or the one that has the point.
    let both = "[[placed]]\nkey = 'yard/crate_2'\ngone = true\n";
    let none = "ka.point('tie'):move(1, 0.5, 0):holds('crate_1', 'crate_2'),
ka.point('foot'):anchors('crate_1'),";
    let made = yard(none, &format!("{AWAY}\n{both}"));
    assert!(made.made_of.fixings.is_empty());
    let boards = "crate:make({ boards = 1 }):move(0, 0, 3):named('nailed'),";
    let nailed = "[[placed]]\nkey = 'yard/nailed'\ngone = true\n";
    assert_eq!(yard(boards, "").made_of.fixings.len(), 1);
    assert!(yard(boards, nailed).made_of.fixings.is_empty());
}

#[test]
fn a_model_that_places_a_yard_says_what_a_hand_took_there() {
    let project = project(&format!("{PIECES}{STRAP}"), AWAY);
    let town = "\
local yard = require('./yard.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('town', {
		yard:make(),
		ka.part('pole', { ka.box(0.1, 1, 0.1) }):move(-0.55, 0.5, 0),
		ka.point('chain'):move(-0.5, 0.5, 0):holds('yard/crate_1', 'pole'),
	})
end })
";
    project.write("town.kasset", town.as_bytes());
    let made = right(project.model("town.kasset"));
    let all = said(&made, true).into_iter().map(|it| it.what);
    let all: Vec<String> = all.collect();
    let wanted = [
        "the fixing \"strap\" is left out: a hand took \"crate_1\" away",
        "the fixing \"chain\" is left out: a hand took \"yard/crate_1\" away",
    ];
    assert_eq!(all, wanted);
}

/// What a hand took is a piece, whose table is looked for by that path, and not a part of it.
#[test]
fn a_part_that_went_with_its_piece_is_said_by_that_piece() {
    let things = PIECES.replacen("crate:make()", "crate:make({ boards = 1 })", 1);
    for board in ["crate_1/board_1", "board_1"] {
        let clamp = format!("ka.point('clamp'):move(0.5, 1.05, 0):holds('{board}', 'post'),");
        let made = right(project(&format!("{things}{clamp}"), AWAY).model("yard.kasset"));
        let clamp = fixing(&made, "yard/clamp");
        assert!(matches!(&clamp.ends, Ends::Undone { gone, .. } if **gone == *"crate_1"));
        let all = said(&made, true);
        let [finding] = &all[..] else {
            panic!("{all:?}")
        };
        let what = "the fixing \"clamp\" is left out: a hand took \"crate_1\" away";
        assert_eq!(finding.what, what);
    }
}

/// A name of the script is what it was as it was written.
#[test]
fn no_other_part_is_held_in_the_place_of_a_piece() {
    // Two parts have the name, and the one beside the point is meant.
    let shelf = "ka.part('shelf', { ka.part('crate_1', { ka.box(1, 1, 1) }) }):move(0, 3, 0),";
    let made = yard(&format!("{shelf}{STRAP}"), AWAY);
    assert_eq!(ends(&made, fixing(&made, "yard/strap")), ["yard/post"]);

    // One that a hand put down has the name of the one that the script means.
    let deep = "ka.part('shelf', { ka.part('box', { ka.box(1, 1, 1) }) }):move(0, 3, 0),
ka.point('hook'):move(0, 2.5, 0):holds('box', 'post'),";
    let more = "[[placed]]\nkey = 'yard/box'\nmodel = './crate.kasset'\nat = [0, 0, 5]\n";
    let made = yard(deep, more);
    assert!(made.reading.model.part_at("yard/box").is_some());
    let held = ends(&made, fixing(&made, "yard/hook"));
    assert_eq!(held, ["yard/shelf/box", "yard/post"]);
}

#[test]
fn a_fixing_that_names_nothing_is_still_an_error() {
    let wrong = "ka.point('strap'):move(0.5, 0.5, 0):holds('crate_9', 'post'),";
    for tables in ["", AWAY] {
        let project = project(&format!("{PIECES}{wrong}"), tables);
        let error = project.model("yard.kasset").unwrap_err();
        assert_eq!(error.kind, ScriptErrorKind::Failed, "{error}");
        let what =
            "the fixing \"strap\" holds \"crate_9\", and the part \"yard\" has no part \"crate_9\"";
        assert!(error.what.contains(what), "{error}");
    }
}

#[test]
fn the_parts_of_a_fixing_are_the_same_when_another_piece_is_tried() {
    let tie = "ka.point('tie'):move(2, 0, 0):holds('crate_2', 'post'),";
    // More parts than the script gave, then fewer.
    for (given, tried) in [(0, 2), (3, 1)] {
        let boards = format!("crate:make({{ boards = {given} }})");
        let things = PIECES.replacen("crate:make()", &boards, 1);
        let project = project(&format!("{things}{tie}"), "");
        let made = right(try_boards(&project, &[("yard/crate_1", tried)]));
        assert!(made.tried["yard/crate_1"].is_ok());
        let held = ends(&made, fixing(&made, "yard/tie"));
        assert_eq!(held, ["yard/crate_2", "yard/post"], "{given} to {tried}");
    }
    // And when it is in a group, beside one that a hand took away.
    let things = "ka.part('row', { crate:make():named('one'), crate:make():named('two') }),
crate:make():move(2, 0, 0):named('crate_2'),
ka.part('post', { ka.box(0.1, 1, 0.1) }):move(0.55, 0.5, 0),";
    let away = "[[placed]]\nkey = 'yard/row/one'\ngone = true\n";
    let project = project(&format!("{things}{tie}"), away);
    let made = right(try_boards(&project, &[("yard/row/two", 2)]));
    let held = ends(&made, fixing(&made, "yard/tie"));
    assert_eq!(held, ["yard/crate_2", "yard/post"]);
}

#[test]
fn a_fixing_in_a_piece_that_is_tried_is_that_of_its_new_shape() {
    // Its own, which the script did not give.
    let made = right(try_boards(&project(PIECES, ""), &[("yard/crate_1", 2)]));
    let held = ends(&made, fixing(&made, "yard/crate_1/nail"));
    assert_eq!(held, ["yard/crate_1/board_1", "yard/crate_1"]);

    // That of the yard on a part of it, which comes after one more.
    let things = PIECES.replacen("crate:make()", "crate:make({ boards = 2 })", 1);
    let clamp = "ka.point('clamp'):move(0.5, 1.1, 0):holds('crate_1/board_2', 'post'),";
    let held = project(&format!("{things}{clamp}"), "");
    let made = right(try_boards(&held, &[("yard/crate_1", 3)]));
    let ends = ends(&made, fixing(&made, "yard/clamp"));
    assert_eq!(ends, ["yard/crate_1/board_2", "yard/post"]);

    // It has no such part any more: that trial is refused, and not the one beside it.
    let tried = [("yard/crate_1", 1), ("yard/crate_2", 1)];
    let error = try_boards(&held, &tried).unwrap_err();
    assert_eq!(error.placed.as_deref(), Some("yard/crate_1"), "{error}");
    let what = "has no part \"crate_1/board_2\"";
    assert!(error.what.contains(what), "{error}");
    right(try_boards(&held, &tried[1..]));

    // Another piece has a part of that name too: the script would not say which.
    let clamp = "ka.point('clamp'):move(0.5, 1.1, 0):holds('board_1', 'post'),";
    let alone = project(&format!("{things}{clamp}"), "");
    let tried = [("yard/crate_1", 3), ("yard/crate_2", 1)];
    let error = try_boards(&alone, &tried).unwrap_err();
    assert_eq!(error.placed.as_deref(), Some("yard/crate_2"), "{error}");
    assert!(error.what.contains("has 2 parts \"board_1\""), "{error}");
    right(try_boards(&alone, &tried[..1]));
}

#[test]
fn a_rope_whose_end_was_moved_is_said() {
    let rope = "\
ka.part('pole', { ka.box(0.1, 2, 0.1) }):move(-3.05, 1, 0),
ka.part('cord', { ka.rope({ { -0.5, 0.9, 0 }, { -3, 0.9, 0 } }, { width = 0.01 }) }),
ka.point('start'):move(-0.5, 0.9, 0):holds('crate_1', 'cord'),
ka.point('end'):move(-3, 0.9, 0):holds('pole', 'cord'),";
    let line = |made: &Made| {
        let cord = made.reading.model.part_at("yard/cord").unwrap();
        made.made_of.ropes[cord].as_ref().unwrap().line.clone()
    };
    let plain = yard(rope, "");
    let all = said(&plain, false);
    assert!(all.is_empty(), "{all:?}");

    // Whatever the module says.
    let moved = yard(rope, "[[placed]]\nkey = 'yard/crate_1'\nat = [0, 0, 1]\n");
    let all = said(&moved, false);
    let [finding] = &all[..] else {
        panic!("{all:?}")
    };
    assert_eq!(finding.object.as_deref(), Some("yard/start"));
    assert_eq!(finding.kind, FindingKind::FixingLeftOut);
    let what = "the fixing \"start\" is left out, as a hand moved \"crate_1\": it is 0.5 m from the part \"crate_1\"";
    assert!(finding.what.starts_with(what), "{}", finding.what);
    // It is as the script made it.
    assert_eq!(line(&moved), line(&plain));

    let away = yard(rope, AWAY);
    let all = said(&away, false);
    let [finding] = &all[..] else {
        panic!("{all:?}")
    };
    let what = "the fixing \"start\" is left out: a hand took \"crate_1\" away";
    assert_eq!(finding.what, what);
    assert_eq!(line(&away), line(&plain));
}
